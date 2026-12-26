//! Generated arithmetic, checked against a second implementation of the rules.
//!
//! Every other arithmetic test pins inputs somebody thought of. This one does not choose: it
//! generates expression trees over `a`, `b`, `c` and i32 constants, builds each one twice into
//! a single module — as `-> i32` and as `-> i32!` — and compares what the loaded DLL returns
//! with an evaluator written here from `LANGUAGE.md`, not from the compiler.
//!
//! The two rules it re-implements:
//!
//! - `-> i32`: every operator wraps; `/` and `%` by zero are `0`.
//! - `-> i32!`: the tree is pure (variables and constants only), so it is computed exactly and
//!   checked once at the `return` — a value outside i32 is `ML_ST_OVERFLOW` and the out-param
//!   is not written (SPEC-wide-intermediates).
//!
//! A second sweep puts array reads in the `-> i32!` trees and compares two of them
//! (SPEC-module-lists §2.5): a read is a leaf too, and one out of range answers -2 unless a
//! value computed before it already left i32 — then the overflow came first and answers -3.
//!
//! The generator is seeded and deterministic: a failure names the expression and the inputs.
#![cfg(windows)]

use ml_oracle::Module;
use mlc::emit::emit_artifacts;

mod common;

const OVERFLOW: i32 = mlc::abi::ML_ST_OVERFLOW;
const OUT_OF_RANGE: i32 = mlc::abi::ML_ST_INDEX_OUT_OF_RANGE;

/// How many expressions, and how deep. One module holds all of them: one cargo build.
const EXPRS: usize = 80;
const MAX_DEPTH: u32 = 3;

/// Inputs at the edges of i32 and at the values the rules special-case.
const INPUTS: [i32; 9] = [0, 1, -1, 2, 7, 46341, 65536, i32::MAX, i32::MIN];

/// Constants a source can spell (`-2147483648` cannot be — SPEC-unary U2 — so no `i32::MIN`).
const CONSTS: [i32; 8] = [1, 2, 3, 7, 100, 46341, 65536, i32::MAX];

#[derive(Debug, Clone)]
enum E {
    Var(usize),
    Const(i32),
    /// `xs[<e>]`.
    Read(Box<E>),
    Neg(Box<E>),
    Bin(char, Box<E>, Box<E>),
}

/// A fixed linear congruential generator: no dependency, and the same trees on every machine.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self, bound: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) % bound
    }
}

fn generate(rng: &mut Lcg, depth: u32) -> E {
    if depth == 0 || rng.next(5) == 0 {
        return if rng.next(3) == 0 {
            E::Const(CONSTS[rng.next(CONSTS.len() as u64) as usize])
        } else {
            E::Var(rng.next(3) as usize)
        };
    }
    if rng.next(8) == 0 {
        return E::Neg(Box::new(generate(rng, depth - 1)));
    }
    let op = ['+', '-', '*', '/', '%'][rng.next(5) as usize];
    E::Bin(
        op,
        Box::new(generate(rng, depth - 1)),
        Box::new(generate(rng, depth - 1)),
    )
}

/// Fully parenthesised, so the tree this file evaluates is the tree the parser builds.
fn render(e: &E) -> String {
    match e {
        E::Var(i) => ["a", "b", "c"][*i].to_string(),
        E::Const(k) => k.to_string(),
        E::Read(i) => format!("xs[{}]", render(i)),
        E::Neg(x) => format!("(-{})", render(x)),
        E::Bin(op, l, r) => format!("({} {op} {})", render(l), render(r)),
    }
}

/// `-> i32`: each operator wraps, and a zero divisor gives 0.
fn wrapping(e: &E, v: [i32; 3]) -> i32 {
    match e {
        E::Var(i) => v[*i],
        E::Const(k) => *k,
        E::Read(_) => unreachable!("an infallible function cannot read an array"),
        E::Neg(x) => wrapping(x, v).wrapping_neg(),
        E::Bin(op, l, r) => {
            let (l, r) = (wrapping(l, v), wrapping(r, v));
            match op {
                '+' => l.wrapping_add(r),
                '-' => l.wrapping_sub(r),
                '*' => l.wrapping_mul(r),
                '/' if r == 0 => 0,
                '/' => l.wrapping_div(r),
                '%' if r == 0 => 0,
                '%' => l.wrapping_rem(r),
                other => unreachable!("operator {other}"),
            }
        }
    }
}

fn fits(x: i64) -> bool {
    i32::try_from(x).is_ok()
}

/// `-> i32!`: the exact value, or the status — -3 once even an i64 cannot hold it, and what the
/// module header says for a read out of range. `before` holds the left operands already
/// computed whose operator is still waiting for its right one.
fn exact(e: &E, v: [i32; 3], xs: &[i32], before: &mut Vec<i64>) -> Result<i64, i32> {
    Ok(match e {
        E::Var(i) => i64::from(v[*i]),
        E::Const(k) => i64::from(*k),
        E::Read(i) => {
            // The index has to be an i32 of its own.
            let at = exact(i, v, xs, before)?;
            if !fits(at) {
                return Err(OVERFLOW);
            }
            match usize::try_from(at).ok().and_then(|at| xs.get(at)) {
                Some(x) => i64::from(*x),
                None if before.iter().all(|x| fits(*x)) => return Err(OUT_OF_RANGE),
                None => return Err(OVERFLOW),
            }
        }
        E::Neg(x) => exact(x, v, xs, before)?.checked_neg().ok_or(OVERFLOW)?,
        E::Bin(op, l, r) => {
            let l = exact(l, v, xs, before)?;
            before.push(l);
            let r = exact(r, v, xs, before);
            before.pop();
            let r = r?;
            match op {
                '+' => l.checked_add(r).ok_or(OVERFLOW)?,
                '-' => l.checked_sub(r).ok_or(OVERFLOW)?,
                '*' => l.checked_mul(r).ok_or(OVERFLOW)?,
                '/' if r == 0 => 0,
                '/' => l.checked_div(r).ok_or(OVERFLOW)?,
                '%' if r == 0 => 0,
                // A remainder always fits: `i64::MIN % -1` is exactly 0, where the quotient
                // one line up is the single i64 division with no value.
                '%' => l.wrapping_rem(r),
                other => unreachable!("operator {other}"),
            }
        }
    })
}

/// The one place the two i64 rules part: `a * a * -2` is `i64::MIN` at `a = i32::MIN`, and
/// with `b = -1` its remainder is 0 while its quotient does not exist. The generator can reach
/// this shape but is not guaranteed to, so both are pinned.
fn i64_min_edges() -> Vec<E> {
    let var = |i| Box::new(E::Var(i));
    let i64_min = || {
        Box::new(E::Bin(
            '*',
            Box::new(E::Bin('*', var(0), var(0))),
            Box::new(E::Neg(Box::new(E::Const(2)))),
        ))
    };
    vec![
        E::Bin('%', i64_min(), var(1)),
        E::Bin('/', i64_min(), var(1)),
    ]
}

type Wrap = extern "C" fn(i32, i32, i32) -> i32;
type Checked = extern "C" fn(i32, i32, i32, *mut i32) -> i32;

/// A literal `0` divisor is a compile error by design, and no constant here is 0, so every
/// generated source is legal. Kept as a function so the claim is checked, not assumed.
fn source(exprs: &[E]) -> String {
    let mut src = String::new();
    for (i, e) in exprs.iter().enumerate() {
        let body = render(e);
        src.push_str(&format!(
            "export fn w{i}(a: i32, b: i32, c: i32) -> i32 {{ return {body} }}\n\
             export fn k{i}(a: i32, b: i32, c: i32) -> i32! {{ return {body} }}\n"
        ));
    }
    src
}

#[test]
fn generated_arithmetic_matches_the_documented_rules() {
    let mut rng = Lcg(0x4D41_5448_4C45_5353);
    let mut exprs: Vec<E> = (0..EXPRS).map(|_| generate(&mut rng, MAX_DEPTH)).collect();
    exprs.extend(i64_min_edges());
    let src = source(&exprs);

    let out = common::TempOut::new("arith_diff");
    let arts = emit_artifacts(&src, "arith", &out)
        .unwrap_or_else(|e| panic!("a generated source did not build: {e}\n{src}"));
    let m = Module::load(arts.dll.to_str().unwrap()).expect("load arith.dll");

    let mut calls = 0usize;
    let mut overflowed = 0usize;
    let mut wrapped = 0usize;
    for (i, e) in exprs.iter().enumerate() {
        let w: Wrap =
            unsafe { std::mem::transmute(m.symbol(format!("mlx_w{i}\0").as_bytes()).unwrap()) };
        let k: Checked =
            unsafe { std::mem::transmute(m.symbol(format!("mlx_k{i}\0").as_bytes()).unwrap()) };
        for a in INPUTS {
            for b in INPUTS {
                for c in INPUTS {
                    let v = [a, b, c];
                    let at = || format!("`{}` at a={a}, b={b}, c={c}", render(e));
                    calls += 2;

                    let want_wrap = wrapping(e, v);
                    assert_eq!(w(a, b, c), want_wrap, "-> i32 of {}", at());

                    // The canary proves a failure leaves the out-param alone (D17 DP-E3).
                    let mut got = -777i32;
                    let st = k(a, b, c, &mut got);
                    let want = exact(e, v, &[], &mut Vec::new());
                    match want.ok().and_then(|x| i32::try_from(x).ok()) {
                        Some(want) => {
                            assert_eq!((st, got), (0, want), "-> i32! of {}", at());
                            if want != want_wrap {
                                wrapped += 1;
                            }
                        }
                        None => {
                            assert_eq!((st, got), (OVERFLOW, -777), "-> i32! of {}", at());
                            overflowed += 1;
                        }
                    }
                }
            }
        }
    }
    // The sweep has to reach all three outcomes, or it is only testing small numbers.
    assert!(
        overflowed > 0 && wrapped > 0 && overflowed < calls / 2,
        "{calls} calls: {overflowed} overflowed, {wrapped} gave an exact value the wrap misses"
    );
    println!(
        "  {} expressions, {calls} calls: {overflowed} overflowed, \
         {wrapped} exact where `-> i32` wrapped",
        exprs.len()
    );
}

/// The same trees with about a third of the leaves replaced by a read: mostly `xs[<constant>]`
/// and `xs[c]`, and now and then an index that is a tree of its own.
fn with_reads(e: E, rng: &mut Lcg) -> E {
    match e {
        E::Var(_) | E::Const(_) | E::Read(_) => match rng.next(9) {
            0 => E::Read(Box::new(E::Const(1 + rng.next(3) as i32))),
            1 => E::Read(Box::new(E::Var(2))),
            2 => E::Read(Box::new(E::Read(Box::new(E::Var(2))))),
            // `c + …`, because an index that is a negative literal does not compile.
            3 => E::Read(Box::new(E::Bin(
                '+',
                Box::new(E::Var(2)),
                Box::new(generate(rng, 1)),
            ))),
            _ => e,
        },
        E::Neg(x) => E::Neg(Box::new(with_reads(*x, rng))),
        E::Bin(op, l, r) => {
            let l = with_reads(*l, rng);
            E::Bin(op, Box::new(l), Box::new(with_reads(*r, rng)))
        }
    }
}

type Reads = extern "C" fn(i32, i32, i32, *const i32, i32, *mut i32) -> i32;
type Compares = extern "C" fn(i32, i32, i32, *const i32, i32, *mut bool) -> i32;

#[test]
fn generated_arithmetic_over_array_reads_matches_the_documented_rules() {
    /// Small values reach the index, the rest reach past i32.
    const C: [i32; 7] = [0, 1, 2, 3, -1, 46341, i32::MIN];
    let xs = [1i32, 100000, i32::MAX, -2];

    let mut rng = Lcg(0x4C49_5354_5F4C_4541);
    let exprs: Vec<E> = (0..EXPRS)
        .map(|_| {
            let e = generate(&mut rng, MAX_DEPTH);
            with_reads(e, &mut rng)
        })
        .collect();
    let next = |i: usize| &exprs[(i + 1) % EXPRS];
    let mut src = String::new();
    for (i, e) in exprs.iter().enumerate() {
        let (l, r) = (render(e), render(next(i)));
        src.push_str(&format!(
            "export fn k{i}(a: i32, b: i32, c: i32, xs: [i32]) -> i32! {{ return {l} }}\n\
             export fn c{i}(a: i32, b: i32, c: i32, xs: [i32]) -> bool! {{ return {l} < {r} }}\n"
        ));
    }
    let out = common::TempOut::new("arith_reads");
    let arts = emit_artifacts(&src, "reads", &out)
        .unwrap_or_else(|e| panic!("a generated source did not build: {e}\n{src}"));
    let m = Module::load(arts.dll.to_str().unwrap()).expect("load reads.dll");

    // value, -3, -2 — and the calls where the first two rules meet: the index is out of range
    // AND something before it left i32.
    let (mut values, mut overflowed, mut out_of_range, mut met) = (0usize, 0usize, 0usize, 0usize);
    for (i, e) in exprs.iter().enumerate() {
        let k: Reads =
            unsafe { std::mem::transmute(m.symbol(format!("mlx_k{i}\0").as_bytes()).unwrap()) };
        let less: Compares =
            unsafe { std::mem::transmute(m.symbol(format!("mlx_c{i}\0").as_bytes()).unwrap()) };
        for a in INPUTS {
            for b in INPUTS {
                for c in C {
                    let v = [a, b, c];
                    let at = || format!("`{}` at a={a}, b={b}, c={c}, xs={xs:?}", render(e));
                    let want = exact(e, v, &xs, &mut Vec::new());
                    let narrowed = want.and_then(|x| i32::try_from(x).map_err(|_| OVERFLOW));
                    let mut got = -777i32;
                    let st = k(a, b, c, xs.as_ptr(), xs.len() as i32, &mut got);
                    let seen = if st == 0 { Ok(got) } else { Err(st) };
                    assert_eq!(seen, narrowed, "{}", at());
                    if st != 0 {
                        assert_eq!(got, -777, "a failure wrote the result: {}", at());
                    }
                    match narrowed {
                        Ok(_) => values += 1,
                        Err(OVERFLOW) => overflowed += 1,
                        Err(_) => out_of_range += 1,
                    }

                    // Both sides are compared as they are; the left one waits for the right.
                    let less_want = want.and_then(|l| {
                        let r = exact(next(i), v, &xs, &mut vec![l]);
                        if r == Err(OVERFLOW)
                            && exact(next(i), v, &xs, &mut Vec::new()) == Err(OUT_OF_RANGE)
                        {
                            met += 1;
                        }
                        Ok(l < r?)
                    });
                    let mut got = false;
                    let st = less(a, b, c, xs.as_ptr(), xs.len() as i32, &mut got);
                    let seen = if st == 0 { Ok(got) } else { Err(st) };
                    assert_eq!(seen, less_want, "`<` {} and {}", at(), render(next(i)));
                }
            }
        }
    }
    println!(
        "  {values} values, {overflowed} of -3, {out_of_range} of -2, {met} where -3 came first"
    );
    assert!(
        values > 5000 && overflowed > 1000 && out_of_range > 1000 && met > 100,
        "the sweep misses an outcome: {values} values, {overflowed} of -3, {out_of_range} of -2, \
         {met} where both apply"
    );
    drop(m);
}
