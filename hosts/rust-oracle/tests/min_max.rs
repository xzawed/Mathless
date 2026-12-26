//! `min(a, b)` and `max(a, b)` — the VALUES, measured through a loaded module
//! (`SPEC-else-min-max`, AD-2).
//!
//! What the compiler refuses is in `compiler/tests/min_max.rs`.
#![cfg(windows)]

use ml_oracle::Module;
use mlc::abi::{ML_ST_INDEX_OUT_OF_RANGE, ML_ST_OVERFLOW};
use mlc::emit::emit_artifacts;

mod common;

const RANGE: i32 = ML_ST_INDEX_OUT_OF_RANGE;
const OVER: i32 = ML_ST_OVERFLOW;

fn build(tag: &str, src: &str) -> (common::TempOut, Module) {
    let out = common::TempOut::new(&format!("minmax_{tag}"));
    let arts = emit_artifacts(src, "bounds", &out).unwrap_or_else(|e| panic!("emit {tag}: {e}"));
    let m = Module::load(arts.dll.to_str().unwrap()).expect("load bounds.dll");
    (out, m)
}

fn symbol(m: &Module, name: &str) -> *mut core::ffi::c_void {
    m.symbol(format!("mlx_{name}\0").as_bytes()).unwrap()
}

const UNTOUCHED: i32 = -777;

/// `(a: i32, b: i32, xs: [i32]) -> i32!`: the value, or the status with the out-param alone.
#[track_caller]
fn three(m: &Module, name: &str, a: i32, b: i32, xs: &[i32]) -> Result<i32, i32> {
    let f: extern "C" fn(i32, i32, *const i32, i32, *mut i32) -> i32 =
        unsafe { std::mem::transmute(symbol(m, name)) };
    let mut v = UNTOUCHED;
    let status = f(a, b, xs.as_ptr(), xs.len() as i32, &mut v);
    if status == 0 {
        return Ok(v);
    }
    assert_eq!(v, UNTOUCHED, "{name} wrote its value and failed");
    Err(status)
}

/// `(a: i32, b: i32) -> i32`
fn plain(m: &Module, name: &str, a: i32, b: i32) -> i32 {
    let f: extern "C" fn(i32, i32) -> i32 = unsafe { std::mem::transmute(symbol(m, name)) };
    f(a, b)
}

/// `(x: f64, y: f64) -> f64`
fn float(m: &Module, name: &str, x: f64, y: f64) -> f64 {
    let f: extern "C" fn(f64, f64) -> f64 = unsafe { std::mem::transmute(symbol(m, name)) };
    f(x, y)
}

const EDGES: [i32; 14] = [
    i32::MIN,
    i32::MIN + 1,
    -2_000_000_000,
    -65536,
    -7,
    -1,
    0,
    1,
    3,
    46341,
    30_000_000,
    1 << 30,
    i32::MAX - 1,
    i32::MAX,
];

// ---- A. the two functions of the SPEC that need them ----

const SPEC_MODULE: &str = r#"
const CUT_CAP = 20000

export fn cut(price: i32, qty: i32, xs: [i32]) -> i32! {
  return min(price * qty / 10, CUT_CAP)
}

export fn longest_run(a: i32, b: i32, marks: [i32]) -> i32! {
  let mut run = 0
  let mut best = 0
  for i in 0..len(marks) {
    if marks[i] == 1 {
      run = run + 1
      best = max(best, run)
    } else {
      run = 0
    }
  }
  return best
}
"#;

/// **Acceptance A.**
#[test]
fn the_module_of_the_spec_answers() {
    let (_out, m) = build("spec", SPEC_MODULE);
    for (price, qty, want) in [
        (1000, 199, 19_900),
        (1000, 200, 20_000),
        (1000, 201, 20_000),
        (0, 5, 0),
        (-1000, 201, -20_100),
        // `price * qty` is far outside i32, and the answer is not.
        (2_000_000_000, 2_000_000_000, 20_000),
    ] {
        assert_eq!(three(&m, "cut", price, qty, &[]), Ok(want), "{price} {qty}");
    }
    assert_eq!(three(&m, "cut", i32::MIN, i32::MAX, &[]), Err(OVER));
    for (marks, want) in [
        (&[][..], 0),
        (&[1][..], 1),
        (&[1, 1, 0, 1][..], 2),
        (&[1, 0, 1, 1, 1][..], 3),
        (&[0, 2, 0][..], 0),
    ] {
        assert_eq!(three(&m, "longest_run", 0, 0, marks), Ok(want), "{marks:?}");
    }
}

// ---- F. the values ----

const VALUES: &str = r#"
export fn low(a: i32, b: i32) -> i32 { return min(a, b) }
export fn high(a: i32, b: i32) -> i32 { return max(a, b) }
export fn wraps(a: i32, b: i32) -> i32 { return min(a * 2, b) }
export fn clamped(a: i32, b: i32) -> i32 { return min(max(a, 0), max(b, 0)) }
export fn low_checked(a: i32, b: i32, xs: [i32]) -> i32! { return min(a, b) }
export fn high_checked(a: i32, b: i32, xs: [i32]) -> i32! { return max(a, b) }
export fn lowf(x: f64, y: f64) -> f64 { return min(x, y) }
export fn highf(x: f64, y: f64) -> f64 { return max(x, y) }
export fn nested(x: f64, y: f64) -> f64 { return max(min(x, 1.0), y * 0.5) }
"#;

/// **Acceptance F**, i32: against Rust's own, at both ends, in both kinds of function.
#[test]
fn the_smaller_and_the_larger_of_two_i32() {
    let (_out, m) = build("values", VALUES);
    for a in EDGES {
        for b in EDGES {
            assert_eq!(plain(&m, "low", a, b), a.min(b), "min({a}, {b})");
            assert_eq!(plain(&m, "high", a, b), a.max(b), "max({a}, {b})");
            assert_eq!(three(&m, "low_checked", a, b, &[]), Ok(a.min(b)));
            assert_eq!(three(&m, "high_checked", a, b, &[]), Ok(a.max(b)));
            assert_eq!(plain(&m, "clamped", a, b), a.max(0).min(b.max(0)));
            // Without `!` the argument wraps before it is compared, as it always has.
            assert_eq!(plain(&m, "wraps", a, b), a.wrapping_mul(2).min(b));
        }
    }
}

/// **Acceptance F**, f64: a NaN on either side comes out, and the first of two equals is given.
#[test]
fn a_nan_comes_out_of_either_side() {
    let (_out, m) = build("floats", VALUES);
    let numbers = [
        f64::NEG_INFINITY,
        f64::MIN,
        -1.5,
        -0.0,
        0.0,
        f64::MIN_POSITIVE,
        1.0,
        f64::MAX,
        f64::INFINITY,
    ];
    for x in numbers {
        for y in numbers {
            let (low, high) = (if y < x { y } else { x }, if y > x { y } else { x });
            // The bits, so that `-0.0` and `0.0` are told apart.
            let got = float(&m, "lowf", x, y).to_bits();
            assert_eq!(got, low.to_bits(), "min({x:?}, {y:?})");
            let got = float(&m, "highf", x, y).to_bits();
            assert_eq!(got, high.to_bits(), "max({x:?}, {y:?})");
        }
        for name in ["lowf", "highf", "nested"] {
            assert!(float(&m, name, f64::NAN, x).is_nan(), "{name}(NaN, {x:?})");
            assert!(float(&m, name, x, f64::NAN).is_nan(), "{name}({x:?}, NaN)");
        }
    }
    for name in ["lowf", "highf"] {
        assert!(float(&m, name, f64::NAN, f64::NAN).is_nan(), "{name}");
    }
    assert_eq!(float(&m, "nested", 7.0, 1.0), 1.0);
    assert_eq!(float(&m, "nested", 7.0, 4.0), 2.0);
}

const OWN: &str = r#"
fn min(a: i32, b: i32) -> i32 { return a * 100 + b }
export fn max(a: i32, b: i32) -> i32 { return a - b }
export fn both(a: i32, b: i32) -> i32 { return min(a, b) + max(a, b) }
"#;

/// **Acceptance F** (DP-AD4): the function the module declares is the one that runs.
#[test]
fn the_function_of_the_module_wins() {
    let (_out, m) = build("own", OWN);
    assert_eq!(plain(&m, "both", 2, 5), 205 - 3);
    assert_eq!(plain(&m, "max", 2, 5), -3);
}

// ---- E. exact arithmetic and the order of failures ----

const EXACT: &str = r#"
fn slow(n: i32) -> i32 { let mut i = 0 while i < n { i = i + 1 } return i }
fn quick(n: i32) -> i32 { return max(n, 2) }

export fn doubled(a: i32, b: i32, xs: [i32]) -> i32! { return min(a * 2, b) }
export fn on_the_right(a: i32, b: i32, xs: [i32]) -> i32! { return min(b, a * 2) }
export fn above(a: i32, b: i32, xs: [i32]) -> i32! { return max(a * b, a - b) / 4 }
export fn difference(a: i32, b: i32, xs: [i32]) -> i32! {
  return max(a * 3, b) - min(a * 3, b)
}
export fn compared(a: i32, b: i32, xs: [i32]) -> i32! {
  if max(a * 4, b) > min(b * 4, a) { return 1 } else { return 0 }
}
export fn chosen(a: i32, b: i32, xs: [i32]) -> i32! {
  return min(if a > 0 { a * b } else { b }, a) - max(0 - a, if b > a { b * 2 } else { b })
}
export fn negated(a: i32, b: i32, xs: [i32]) -> i32! { return -min(a, b) }
export fn by_helper(a: i32, b: i32, xs: [i32]) -> i32! { return min(a * quick(b), a) }
export fn by_loop(a: i32, b: i32, xs: [i32]) -> i32! { return min(a * 2, slow(b)) }

// ---- `a * b` waits on the left ----
export fn wait_inside(a: i32, b: i32, xs: [i32]) -> i32! { return min(a * b, xs[2]) }
export fn wait_outside(a: i32, b: i32, xs: [i32]) -> i32! { return a * b + max(xs[2], 0) }
export fn wait_for_max(a: i32, b: i32, xs: [i32]) -> i32! { return max(a * b, 0) + xs[2] }
export fn wait_on_its_right(a: i32, b: i32, xs: [i32]) -> i32! { return max(0, a * b) + xs[2] }
// What `min` gives is inside i32, so nothing is left to wait: the read answers.
export fn settled(a: i32, b: i32, xs: [i32]) -> i32! { return min(a * b, 9) + xs[2] }
// The loop ends the tree, so each argument is checked where it stands, the left one first.
export fn left_first(a: i32, b: i32, xs: [i32]) -> i32! { return min(xs[2], a * slow(b)) }
export fn read_first(a: i32, b: i32, xs: [i32]) -> i32! { return min(xs[2], a * b) }
"#;

/// **Acceptance E**: the row of the SPEC, and every tree against 128-bit arithmetic.
#[test]
fn arithmetic_around_them_is_exact() {
    let (_out, m) = build("exact", EXACT);
    assert_eq!(
        three(&m, "doubled", 1 << 30, 2_000_000_000, &[]),
        Ok(2_000_000_000)
    );
    let narrow = |exact: i128| i32::try_from(exact).map_err(|_| OVER);
    for a in EDGES {
        for b in EDGES {
            let (x, y) = (i128::from(a), i128::from(b));
            let one = (if a > 0 { x * y } else { y }).min(x);
            let two = (-x).max(if b > a { y * 2 } else { y });
            for (name, want) in [
                ("doubled", narrow((x * 2).min(y))),
                ("on_the_right", narrow((x * 2).min(y))),
                ("above", narrow((x * y).max(x - y) / 4)),
                ("difference", narrow((x * 3).max(y) - (x * 3).min(y))),
                ("compared", Ok(((x * 4).max(y) > (y * 4).min(x)) as i32)),
                ("chosen", narrow(one - two)),
                ("negated", narrow(-x.min(y))),
                ("by_helper", narrow((x * y.max(2)).min(x))),
            ] {
                assert_eq!(three(&m, name, a, b, &[]), want, "{name}({a}, {b})");
            }
        }
    }
    // A call that may run long ends the tree, as it does beside `+`.
    assert_eq!(three(&m, "by_loop", 5, 3, &[]), Ok(3));
    assert_eq!(three(&m, "by_loop", 1 << 30, 3, &[]), Err(OVER));
}

/// **Acceptance E**: `-3` where a value to the left had already left i32, as in `a * b + xs[i]`.
#[test]
fn a_waiting_overflow_is_reported_before_a_read_out_of_range() {
    let (_out, m) = build("order", EXACT);
    let (big, nine) = (100_000, &[0, 0, 9][..]);
    for (name, small, large) in [
        ("wait_inside", Ok(6), Ok(9)),
        ("wait_outside", Ok(15), Err(OVER)),
        ("wait_for_max", Ok(15), Err(OVER)),
        ("wait_on_its_right", Ok(15), Err(OVER)),
    ] {
        assert_eq!(three(&m, name, 2, 3, nine), small, "{name}");
        assert_eq!(three(&m, name, big, big, nine), large, "{name}");
        assert_eq!(three(&m, name, 2, 3, &[]), Err(RANGE), "{name}");
        assert_eq!(three(&m, name, big, big, &[]), Err(OVER), "{name}");
    }
    assert_eq!(three(&m, "settled", big, big, nine), Ok(18));
    assert_eq!(three(&m, "settled", big, big, &[]), Err(RANGE));
    assert_eq!(three(&m, "read_first", big, big, &[]), Err(RANGE));
    assert_eq!(three(&m, "left_first", 1 << 30, 3, &[]), Err(RANGE));
    assert_eq!(three(&m, "left_first", 1 << 30, 3, nine), Err(OVER));
    assert_eq!(three(&m, "left_first", 2, 3, nine), Ok(6));
}

// ---- D, H. where they stand, and what stands in them ----

const PLACES: &str = r#"
error E_NONE = 1

fn at_least(n: i32, floor_at: i32) -> i32 { return max(n, floor_at) }
fn first(n: i32) -> i32! { if n < 0 { fail E_NONE } return n }

export fn index(a: i32, b: i32, xs: [i32]) -> i32! {
  if len(xs) == 0 { fail E_NONE }
  return xs[min(max(a, 0), len(xs) - 1)]
}
export fn argument(a: i32, b: i32, xs: [i32]) -> i32! { return at_least(min(a, b), 0) }
export fn tried(a: i32, b: i32, xs: [i32]) -> i32! { return try first(max(a, b)) }
export fn range(a: i32, b: i32, xs: [i32]) -> i32! {
  let mut sum = 0
  for i in 0..min(a, len(xs)) { sum = sum + xs[i] }
  return sum
}
export fn rounded(a: i32, b: i32, xs: [i32]) -> i32! {
  return max(floor(a as f64 / 2.0), ceil(b as f64 / 2.0)) as i32
}
export fn made(a: i32, b: i32, xs: [i32]) -> i32! {
  let ys = [min(a, b); max(a, 1)]
  return ys[0] * 100 + len(ys)
}
// Both arguments are computed, left to right, whichever is given.
export fn second_too(a: i32, b: i32, xs: [i32]) -> i32! { return min(0, xs[a]) }
export fn divided(a: i32, b: i32, xs: [i32]) -> i32! { return min(a / b, 5) }
"#;

#[test]
fn they_stand_wherever_a_value_does() {
    let (_out, m) = build("places", PLACES);
    let xs = [10, 20, 30];
    for (name, a, b, want) in [
        ("index", -5, 0, Ok(10)),
        ("index", 1, 0, Ok(20)),
        ("index", 99, 0, Ok(30)),
        ("argument", 4, 7, Ok(4)),
        ("argument", 4, -7, Ok(0)),
        ("tried", -1, 3, Ok(3)),
        ("tried", -1, -3, Err(1)),
        ("range", 2, 0, Ok(30)),
        ("range", 99, 0, Ok(60)),
        ("range", -1, 0, Ok(0)),
        ("rounded", 7, 1, Ok(3)),
        ("rounded", 1, 7, Ok(4)),
        ("made", 3, 2, Ok(203)),
        ("made", -3, 2, Ok(-299)),
        ("second_too", 2, 0, Ok(0)),
        ("second_too", 3, 0, Err(RANGE)),
        ("divided", 12, 3, Ok(4)),
        ("divided", 99, 3, Ok(5)),
        ("divided", 99, 0, Ok(0)),
        // 2^31 is not an i32, and the smaller of it and 5 is.
        ("divided", i32::MIN, -1, Ok(5)),
    ] {
        assert_eq!(three(&m, name, a, b, &xs), want, "{name}({a}, {b})");
    }
    assert_eq!(three(&m, "index", 0, 0, &[]), Err(1));
}

// ---- L. the example ----

/// **Acceptance L**, the values. The C host calls the same exports in `c_host.rs`.
#[test]
fn the_parking_example_answers_as_a_model_written_on_its_own() {
    let (_out, m) = build("parking", include_str!("../../../examples/parking.mls"));
    let fee: extern "C" fn(i32, bool, *mut i32) -> i32 =
        unsafe { std::mem::transmute(m.symbol(b"mlx_fee\0").unwrap()) };
    // The day's price, one minute at a time: 500 when a ten minutes begins, up to the limit.
    let mut day = vec![0i64; 1440];
    for minute in 1..1440 {
        let begins = minute > 30 && (minute - 31) % 10 == 0;
        day[minute] = (day[minute - 1] + if begins { 500 } else { 0 }).min(18_000);
    }
    let long = [i32::MAX, 180_000_000, 171_798_691, 171_798_700, 343_597_384];
    for minutes in (0..5000).chain(long) {
        let whole = i64::from(minutes / 1440) * 18_000 + day[(minutes % 1440) as usize];
        for (resident, exact) in [(false, whole), (true, whole / 2)] {
            let mut v = UNTOUCHED;
            let got = match fee(minutes, resident, &mut v) {
                0 => Ok(v),
                status => Err(status),
            };
            let want = i32::try_from(exact).map_err(|_| OVER);
            assert_eq!(got, want, "fee({minutes}, {resident})");
        }
    }
    let stay: extern "C" fn(i32, *mut u8, i32, *mut i32) -> i32 =
        unsafe { std::mem::transmute(m.symbol(b"mlx_stay\0").unwrap()) };
    for (minutes, want) in [
        (0, "0 minutes"),
        (1, "1 minute"),
        (59, "59 minutes"),
        (60, "1 hour"),
        (119, "1 hour"),
        (120, "2 hours"),
        (i32::MAX, "35791394 hours"),
    ] {
        let (mut buf, mut needed) = ([0u8; 32], UNTOUCHED);
        assert_eq!(stay(minutes, buf.as_mut_ptr(), 32, &mut needed), 0);
        assert_eq!(&buf[..needed as usize - 1], want.as_bytes(), "{minutes}");
    }
    assert_eq!(stay(-1, core::ptr::null_mut(), 0, &mut 0), 1);
    let longest: extern "C" fn(*const i32, i32, i32, *mut i32) -> i32 =
        unsafe { std::mem::transmute(m.symbol(b"mlx_longest_full\0").unwrap()) };
    // Every pattern of eight hours, full or not.
    for pattern in 0u32..256 {
        let cars: Vec<i32> = (0..8).map(|h| 9 + (pattern >> h & 1) as i32).collect();
        let want = (0..=8)
            .rev()
            .find(|n| (0..=8 - n).any(|from| (from..from + n).all(|h| cars[h] == 10)));
        let mut v = UNTOUCHED;
        assert_eq!(longest(cars.as_ptr(), 8, 10, &mut v), 0);
        assert_eq!(Some(v as usize), want, "{cars:?}");
    }
}
