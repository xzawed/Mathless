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
//! The generator is seeded and deterministic: a failure names the expression and the inputs.
#![cfg(windows)]

use ml_oracle::Module;
use mlc::emit::emit_artifacts;

mod common;

const OVERFLOW: i32 = mlc::abi::ML_ST_OVERFLOW;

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
        E::Neg(x) => format!("(-{})", render(x)),
        E::Bin(op, l, r) => format!("({} {op} {})", render(l), render(r)),
    }
}

/// `-> i32`: each operator wraps, and a zero divisor gives 0.
fn wrapping(e: &E, v: [i32; 3]) -> i32 {
    match e {
        E::Var(i) => v[*i],
        E::Const(k) => *k,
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

/// `-> i32!`: the exact value, or `None` once even an i64 cannot hold it.
fn exact(e: &E, v: [i32; 3]) -> Option<i64> {
    Some(match e {
        E::Var(i) => i64::from(v[*i]),
        E::Const(k) => i64::from(*k),
        E::Neg(x) => exact(x, v)?.checked_neg()?,
        E::Bin(op, l, r) => {
            let (l, r) = (exact(l, v)?, exact(r, v)?);
            match op {
                '+' => l.checked_add(r)?,
                '-' => l.checked_sub(r)?,
                '*' => l.checked_mul(r)?,
                '/' if r == 0 => 0,
                '/' => l.checked_div(r)?,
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
                    match exact(e, v).and_then(|x| i32::try_from(x).ok()) {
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
