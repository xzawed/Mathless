//! Mutated examples never panic the frontend (SPEC-input-exploration §2.5, acceptance C).
//!
//! `extreme_literals.rs` sweeps the forms somebody wrote down. This file does not choose the
//! form: it takes `examples/*.mls`, changes one to three tokens, and asks only that
//! `compile_to_rust` answers with `Ok` or a diagnostic. Whether a mutant is legal is not
//! checked and not claimed — there is no expected value here, only "no panic".
//!
//! Half of the mutants come from a fixed seed and half from a seed computed from
//! `compiler/src` (DP-X5), so a change to the compiler is met with inputs it has not seen.
//! A compiler that never returns would hang this test, not fail it: there is no deadline here.

use std::path::Path;

use mlc::compile_to_rust;

mod common;
use common::Rng;

/// Mutants per seed; there are two seeds, so 20,000 in all (DP-X10).
const PER_SEED: usize = 10_000;

const FIXED_SEED: u64 = 0x4D41_5448_4C45_5353;

/// What a number token can become. The i32 edges, one past them, and the values rules
/// special-case.
const NUMBERS: [&str; 10] = [
    "0",
    "1",
    "2",
    "9",
    "10",
    "2147483646",
    "2147483647",
    "2147483648",
    "0.0",
    "0.5",
];

/// Split a source into tokens, dropping comments and whitespace (the lexer skips both).
///
/// Written here rather than borrowed from `mlc::lexer`, so a source the lexer cannot read
/// still has tokens to mutate.
fn tokens(src: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in src.lines() {
        let line = line.split_once("//").map_or(line, |(code, _)| code);
        let chars: Vec<char> = line.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let start = i;
            let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
            if chars[i].is_whitespace() {
                i += 1;
                continue;
            } else if chars[i] == '"' {
                i += 1;
                while i < chars.len() && chars[i] != '"' {
                    i += 1;
                }
                i = (i + 1).min(chars.len());
            } else if chars[i].is_ascii_digit() {
                while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                    i += 1;
                }
            } else if word(chars[i]) {
                while i < chars.len() && word(chars[i]) {
                    i += 1;
                }
            } else {
                let two: String = chars[i..].iter().take(2).collect();
                let pair = ["->", "==", "!=", "<=", ">=", "&&", "||", ".."].contains(&two.as_str());
                i += if pair { 2 } else { 1 };
            }
            out.push(chars[start..i].iter().collect());
        }
    }
    out
}

/// One example's tokens with one to three changes. `pool` is every token of every example, so
/// a replacement is something the language uses somewhere.
fn mutate(rng: &mut Rng, example: &[String], pool: &[String]) -> String {
    let mut toks = example.to_vec();
    for _ in 0..=rng.below(3) {
        let at = rng.below(toks.len());
        match rng.below(4) {
            0 if toks.len() > 1 => {
                toks.remove(at);
            }
            1 => toks.insert(at, rng.pick(pool).clone()),
            2 => toks[at] = rng.pick(pool).clone(),
            _ => {
                let numbers: Vec<usize> = (0..toks.len())
                    .filter(|&i| toks[i].starts_with(|c: char| c.is_ascii_digit()))
                    .collect();
                if !numbers.is_empty() {
                    let n = *rng.pick(&numbers);
                    toks[n] = rng.pick(&NUMBERS).to_string();
                }
            }
        }
    }
    toks.join(" ")
}

fn examples() -> Vec<(String, Vec<String>)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples");
    let mut found: Vec<(String, Vec<String>)> = std::fs::read_dir(&dir)
        .expect("read examples/")
        .map(|e| e.expect("directory entry").path())
        .filter(|p| p.extension().is_some_and(|x| x == "mls"))
        .map(|p| {
            let src = std::fs::read_to_string(&p).expect("read example");
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            (name, tokens(&src))
        })
        .collect();
    // `read_dir` promises no order, and the order decides which example a seed picks.
    found.sort();
    found
}

/// The mutants are only worth something if the splitter keeps the programs intact: every
/// example, split and joined with no mutation, still compiles.
#[test]
fn an_example_survives_being_split_into_tokens() {
    let examples = examples();
    assert!(examples.len() > 20, "found {} examples", examples.len());
    for (name, toks) in examples {
        let src = toks.join(" ");
        assert!(compile_to_rust(&src).is_ok(), "{name} no longer compiles");
    }
}

#[test]
fn no_mutated_example_panics_the_frontend() {
    // `attempt to add with overflow` only exists where overflow is checked. Without that this
    // test would be green on the very defect it was written after (#362).
    if !cfg!(debug_assertions) {
        panic!("run this in the default test profile: a release build does not check overflow");
    }

    let examples = examples();
    let pool: Vec<String> = examples.iter().flat_map(|(_, t)| t.clone()).collect();

    let mut accepted = 0usize;
    let mut panicked: Vec<(u64, usize, String)> = Vec::new();
    for seed in [FIXED_SEED, common::compiler_source_seed()] {
        let mut rng = Rng::new(seed);
        for n in 0..PER_SEED {
            let (_, example) = rng.pick(&examples);
            let src = mutate(&mut rng, example, &pool);
            match std::panic::catch_unwind(|| compile_to_rust(&src)) {
                Ok(Ok(_)) => accepted += 1,
                Ok(Err(_)) => {}
                Err(_) => panicked.push((seed, n, src)),
            }
        }
    }

    let ran = PER_SEED * 2;
    if let Some((seed, n, src)) = panicked.iter().min_by_key(|(_, _, src)| src.len()) {
        panic!(
            "{} of {ran} mutants panicked the compiler instead of getting a diagnostic. \
             The shortest is number {n} of seed {seed:#x}:\n{src}",
            panicked.len()
        );
    }
    // A mutator that always broke the first token would leave this green while reaching only
    // the parser: enough mutants have to get through typecheck and codegen.
    assert!(
        accepted >= 1_000 && accepted < ran,
        "{accepted} of {ran} mutants compiled — both outcomes have to be reached"
    );
    println!("  {ran} mutants, {accepted} accepted, no panic");
}
