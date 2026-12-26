//! An internal function without a result, called by `try check(x)` as a statement — the VALUES,
//! measured through a loaded module (`SPEC-check-functions`).
//!
//! What the compiler refuses is in `compiler/tests/check_functions.rs`. A host sees only exports,
//! so each case is an export that runs a check and reports how far it came.
#![cfg(windows)]

use core::ffi::{c_char, CStr};

use ml_oracle::Module;
use mlc::abi::{ML_ST_INDEX_OUT_OF_RANGE, ML_ST_INSUFFICIENT_BUFFER, ML_ST_OVERFLOW};
use mlc::emit::emit_artifacts;

mod common;

const BAD_QTY: i32 = 1;
const BAD_COUPON: i32 = 2;
const E_NEGATIVE: i32 = 3;
const E_THREE: i32 = 4;
const E_BIG: i32 = 5;

const SOURCE: &str = r#"
error BAD_QTY = 1
error BAD_COUPON = 2
error E_NEGATIVE = 3
error E_THREE = 4
error E_BIG = 5

// ---- A. the module of the SPEC, and checks that call checks ----
fn check_qty(qty: i32)! {
  if qty < 1 || qty > 999 { fail BAD_QTY }
}
fn check_coupon(coupon: string)! {
  if coupon == "" { return }
  if coupon != "WELCOME10" { fail BAD_COUPON }
}
export fn total(price: i32, qty: i32, coupon: string) -> i32! {
  try check_qty(qty)
  try check_coupon(coupon)
  return price * qty
}
fn not_negative(n: i32)! { if n < 0 { fail E_NEGATIVE } }
fn not_three(n: i32)! { try not_negative(n) if n == 3 { fail E_THREE } }
fn small(n: i32)! { try not_three(n) if n > 1000000 { fail E_BIG } return }
export fn deep(n: i32, k: i32) -> i32! { try small(n) return n + k }

// A body that ends in `fail`, with the success in the middle; one that is empty; one that ends
// in the call itself.
fn only_even(n: i32)! { if n % 2 == 0 { return } fail E_THREE }
fn anything(n: i32)! { }
fn last_call(n: i32)! { try only_even(n) }
export fn even(n: i32, k: i32) -> i32! { try only_even(n) return 1 }
export fn any(n: i32, k: i32) -> i32! { try anything(n) return 1 }
export fn even_again(n: i32, k: i32) -> i32! { try last_call(n) return 1 }
// Success out of the middle of two loops; what follows them would refuse everything.
fn has_multiple(n: i32, k: i32)! {
  for i in 1..10 {
    let mut j = 0
    while j < 10 { if i * j == n { return } j = j + 1 }
  }
  fail E_BIG
}
export fn in_table(n: i32, k: i32) -> i32! { try has_multiple(n, k) return 1 }

// ---- B. where the statement stands ----
export fn in_if(n: i32, k: i32) -> i32! { if k > 0 { try not_three(n) } return n }
export fn in_while(n: i32, k: i32) -> i32! {
  let mut i = 0
  while i < n { try not_three(i * k) i = i + 1 }
  return i
}
export fn in_for(n: i32, k: i32) -> i32! {
  let mut seen = 0
  for i in 0..n { if i > k { try not_three(i) } seen = seen + 1 }
  return seen
}
export fn after_a_name(n: i32, k: i32) -> i32! {
  let x = n
  try not_three(x)
  let mut y = k
  y = x
  try not_three(y + 1)
  let z = try deep(x, k)
  try not_three(z)
  return z
}
export fn into_text(n: i32, k: i32) -> string! {
  try not_three(n)
  if n > 9 { try not_negative(k) return "many" }
  return "n=" + n as string
}
export fn into_array(n: i32, k: i32) -> [i32]! {
  try not_negative(n)
  for i in 0..n { try not_three(i * k) }
  result n
  for i in 0..n { result[i] = i * k }
}
// A piece of a text, and one of several results, may rest on a check.
fn label(n: i32) -> string! { try not_three(n) return "<" + n as string + ">" }
fn halves(n: i32) -> (half: i32, rest: i32)! { try not_three(n) return (n / 2, n % 2) }
export fn as_piece(n: i32, k: i32) -> string! { return try label(n) + try label(k) }
export fn as_several(n: i32, k: i32) -> i32! { let (h, r) = try halves(n) return h * 10 + r }

// ---- C. what a failure leaves alone ----
export fn how_far(n: i32, out step: i32, k: i32) -> i32! {
  step = 1
  try not_three(n)
  step = 2
  try not_negative(k)
  step = 3
  return n
}
export fn first_of_two(n: i32, k: i32) -> i32! { try not_negative(n) try not_three(k) return 0 }
export fn second_first(n: i32, k: i32) -> i32! { try not_three(k) try not_negative(n) return 0 }

// ---- D. overflow and bounds ----
fn thousand(n: i32) -> i32 { return n * 1000 }
fn over_itself(n: i32)! { let t = n * 1000 if t < 0 { fail E_NEGATIVE } }
// A comparison is computed exactly, here as anywhere (SPEC-wide-intermediates).
fn exact(n: i32)! { if n * 1000 < 0 { fail E_NEGATIVE } }
fn over_helper(n: i32)! { if thousand(n) < 0 { fail E_NEGATIVE } }
fn over_dropped(n: i32)! { let unread = n * 1000 }
export fn overflow_itself(n: i32, k: i32) -> i32! { try over_itself(n) return 1 }
export fn compared_exactly(n: i32, k: i32) -> i32! { try exact(n) return 1 }
export fn overflow_helper(n: i32, k: i32) -> i32! { try over_helper(n) return 1 }
export fn overflow_dropped(n: i32, k: i32) -> i32! { try over_dropped(n) return 1 }
export fn overflow_argument(n: i32, k: i32) -> i32! { try anything(n * 1000) return 1 }
export fn overflow_helper_argument(n: i32, k: i32) -> i32! { try anything(thousand(n)) return 1 }
fn ascending(xs: [i32], upto: i32)! {
  for i in 1..upto { if xs[i] < xs[i - 1] { fail E_THREE } }
}
export fn sorted(xs: [i32], upto: i32) -> i32! { try ascending(xs, upto) return len(xs) }
export fn read_argument(xs: [i32], k: i32) -> i32! { try not_three(xs[k]) return xs[k] }

// ---- F. what stands only in a check ----
fn whole(x: f64)! { if floor(x) != x { fail E_THREE } }
fn tagged(s: string)! { if byte_len(s) < 2 { fail E_NEGATIVE } if byte_slice(s, 0, 2) != "A-" { fail E_THREE } }
export fn quarter(n: i32, k: i32) -> i32! { try whole(n as f64 / 4.0) return n / 4 }
export fn tag(price: i32, qty: i32, s: string) -> i32! { try tagged(s) return price + qty }
"#;

fn build(tag: &str, src: &str) -> (common::TempOut, Module, String) {
    let out = common::TempOut::new(&format!("check_{tag}"));
    let arts = emit_artifacts(src, "check", &out).unwrap_or_else(|e| panic!("emit {tag}: {e}"));
    let header = std::fs::read_to_string(&arts.header).expect("read check.h");
    let m = Module::load(arts.dll.to_str().unwrap()).expect("load check.dll");
    (out, m, header)
}

fn symbol(m: &Module, name: &str) -> *mut core::ffi::c_void {
    m.symbol(format!("mlx_{name}\0").as_bytes()).unwrap()
}

const UNTOUCHED: i32 = -777;

/// `Ok(value)`, or the status — after checking that a failure left the out-param alone.
#[track_caller]
fn answer(name: &str, status: i32, value: i32) -> Result<i32, i32> {
    if status == 0 {
        return Ok(value);
    }
    assert_eq!(value, UNTOUCHED, "{name} wrote its value and failed");
    Err(status)
}

#[track_caller]
fn two(m: &Module, name: &str, a: i32, b: i32) -> Result<i32, i32> {
    let f: extern "C" fn(i32, i32, *mut i32) -> i32 =
        unsafe { std::mem::transmute(symbol(m, name)) };
    let mut v = UNTOUCHED;
    answer(name, f(a, b, &mut v), v)
}

#[track_caller]
fn with_text(m: &Module, name: &str, a: i32, b: i32, s: &CStr) -> Result<i32, i32> {
    let f: extern "C" fn(i32, i32, *const c_char, *mut i32) -> i32 =
        unsafe { std::mem::transmute(symbol(m, name)) };
    let mut v = UNTOUCHED;
    answer(name, f(a, b, s.as_ptr(), &mut v), v)
}

#[track_caller]
fn over(m: &Module, name: &str, xs: &[i32], k: i32) -> Result<i32, i32> {
    let f: extern "C" fn(*const i32, i32, i32, *mut i32) -> i32 =
        unsafe { std::mem::transmute(symbol(m, name)) };
    let mut v = UNTOUCHED;
    answer(name, f(xs.as_ptr(), xs.len() as i32, k, &mut v), v)
}

/// **Acceptance A.**
#[test]
fn a_check_lets_through_or_leaves_with_its_status() {
    let (_out, m, _) = build("a", SOURCE);
    let total = |price, qty, s| with_text(&m, "total", price, qty, s);
    assert_eq!(total(1200, 3, c""), Ok(3600));
    assert_eq!(total(1200, 3, c"WELCOME10"), Ok(3600));
    assert_eq!(total(1200, 3, c"welcome10"), Err(BAD_COUPON));
    assert_eq!(total(1200, 0, c""), Err(BAD_QTY));
    assert_eq!(total(1200, 1000, c"nope"), Err(BAD_QTY), "the first one");
    assert_eq!(total(1200, 999, c""), Ok(1_198_800));

    assert_eq!(two(&m, "deep", 5, 100), Ok(105));
    assert_eq!(two(&m, "deep", -1, 100), Err(E_NEGATIVE));
    assert_eq!(two(&m, "deep", 3, 100), Err(E_THREE));
    assert_eq!(two(&m, "deep", 1_000_001, 100), Err(E_BIG));

    for (n, want) in [
        (4, Ok(1)),
        (7, Err(E_THREE)),
        (0, Ok(1)),
        (-3, Err(E_THREE)),
    ] {
        assert_eq!(two(&m, "even", n, 0), want, "even({n})");
        assert_eq!(two(&m, "even_again", n, 0), want, "even_again({n})");
        assert_eq!(two(&m, "any", n, 0), Ok(1), "any({n})");
    }
    for n in -3..100 {
        let there = (1..10).any(|i| (0..10).any(|j| i * j == n));
        let want = if there { Ok(1) } else { Err(E_BIG) };
        assert_eq!(two(&m, "in_table", n, 0), want, "in_table({n})");
    }
}

/// **Acceptance B.**
#[test]
fn a_check_stands_wherever_a_statement_does() {
    let (_out, m, _) = build("b", SOURCE);
    assert_eq!(two(&m, "in_if", 3, 1), Err(E_THREE));
    assert_eq!(two(&m, "in_if", 3, 0), Ok(3), "the block did not run");
    assert_eq!(two(&m, "in_while", 9, 2), Ok(9), "0, 2, 4, … has no 3");
    assert_eq!(two(&m, "in_while", 9, 1), Err(E_THREE));
    assert_eq!(two(&m, "in_while", 3, 1), Ok(3), "3 is not reached");
    assert_eq!(two(&m, "in_while", 0, 1), Ok(0));
    assert_eq!(two(&m, "in_for", 9, 3), Ok(9));
    assert_eq!(two(&m, "in_for", 9, 2), Err(E_THREE));
    assert_eq!(two(&m, "after_a_name", 1, 1), Ok(2));
    assert_eq!(two(&m, "after_a_name", 5, 1), Ok(6));
    assert_eq!(two(&m, "after_a_name", 2, 9), Err(E_THREE), "y + 1");
    assert_eq!(two(&m, "after_a_name", 1, 2), Err(E_THREE), "z");
    assert_eq!(two(&m, "as_several", 9, 0), Ok(41));
    assert_eq!(two(&m, "as_several", 3, 0), Err(E_THREE));
}

/// **Acceptance B and C** for the results that go into the host's buffer: a check that fails
/// leaves the buffer and `ml_needed` as they were, whatever the capacity.
#[test]
fn a_failed_check_leaves_the_buffer_alone() {
    let (_out, m, _) = build("c", SOURCE);
    let text = |name: &str, n: i32, k: i32, cap: i32| -> (i32, i32, [u8; 32]) {
        let f: extern "C" fn(i32, i32, *mut u8, i32, *mut i32) -> i32 =
            unsafe { std::mem::transmute(symbol(&m, name)) };
        let (mut buf, mut needed) = ([0xAA; 32], UNTOUCHED);
        let status = f(n, k, buf.as_mut_ptr(), cap, &mut needed);
        (status, needed, buf)
    };
    for cap in [0, 1, 32] {
        for (name, n, k, status) in [
            ("into_text", 3, 0, E_THREE),
            ("into_text", 10, -1, E_NEGATIVE),
            ("as_piece", 3, 1, E_THREE),
            ("as_piece", 1, 3, E_THREE),
            ("as_piece", 1, -4, E_NEGATIVE),
        ] {
            let got = text(name, n, k, cap);
            assert_eq!(got, (status, UNTOUCHED, [0xAA; 32]), "{name} cap {cap}");
        }
    }
    let read = |(status, needed, buf): (i32, i32, [u8; 32])| {
        assert_eq!(status, 0);
        assert!(buf[needed as usize..].iter().all(|b| *b == 0xAA));
        CStr::from_bytes_until_nul(&buf)
            .unwrap()
            .to_str()
            .unwrap()
            .to_string()
    };
    assert_eq!(read(text("into_text", 4, 0, 32)), "n=4");
    assert_eq!(read(text("into_text", 10, 0, 32)), "many");
    assert_eq!(read(text("as_piece", 1, 4, 32)), "<1><4>");
    let short = text("as_piece", 1, 4, 6);
    assert_eq!(short, (ML_ST_INSUFFICIENT_BUFFER, 7, [0xAA; 32]));

    let array = |n: i32, k: i32, cap: i32| -> (i32, i32, [i32; 8]) {
        let f: extern "C" fn(i32, i32, *mut i32, i32, *mut i32) -> i32 =
            unsafe { std::mem::transmute(symbol(&m, "into_array")) };
        let (mut buf, mut needed) = ([-9; 8], UNTOUCHED);
        let status = f(n, k, buf.as_mut_ptr(), cap, &mut needed);
        (status, needed, buf)
    };
    for cap in [0, 8] {
        assert_eq!(array(-1, 1, cap), (E_NEGATIVE, UNTOUCHED, [-9; 8]));
        assert_eq!(array(4, 1, cap), (E_THREE, UNTOUCHED, [-9; 8]));
    }
    assert_eq!(array(3, 2, 8), (0, 3, [0, 2, 4, -9, -9, -9, -9, -9]));
}

/// **Acceptance C.** `step` says which statement was the last to run.
#[test]
fn nothing_runs_after_a_failed_check() {
    let (_out, m, _) = build("step", SOURCE);
    let how_far: extern "C" fn(i32, *mut i32, i32, *mut i32) -> i32 =
        unsafe { std::mem::transmute(symbol(&m, "how_far")) };
    for (n, k, status, step) in [
        (5, 5, 0, 3),
        (3, 5, E_THREE, 1),
        (3, -5, E_THREE, 1),
        (-1, 5, E_NEGATIVE, 1),
        (5, -5, E_NEGATIVE, 2),
    ] {
        let (mut s, mut v) = (UNTOUCHED, UNTOUCHED);
        assert_eq!(how_far(n, &mut s, k, &mut v), status, "how_far({n}, {k})");
        assert_eq!(s, step, "how_far({n}, {k})");
        assert_eq!(v, if status == 0 { n } else { UNTOUCHED });
    }
    assert_eq!(two(&m, "first_of_two", -1, 3), Err(E_NEGATIVE));
    assert_eq!(two(&m, "second_first", -1, 3), Err(E_THREE));
    assert_eq!(two(&m, "first_of_two", 1, 3), Err(E_THREE));
    assert_eq!(two(&m, "second_first", 1, 1), Ok(0));
}

/// **Acceptance D and F.**
#[test]
fn a_check_fails_as_any_other_function_does() {
    let (_out, m, header) = build("d", SOURCE);
    let big = 3_000_000;
    for name in [
        "overflow_itself",
        "overflow_helper",
        "overflow_dropped",
        "overflow_argument",
        "overflow_helper_argument",
    ] {
        assert_eq!(two(&m, name, 7, 0), Ok(1), "{name}");
        assert_eq!(two(&m, name, big, 0), Err(ML_ST_OVERFLOW), "{name}");
    }
    assert_eq!(two(&m, "compared_exactly", big, 0), Ok(1));
    assert_eq!(two(&m, "compared_exactly", -big, 0), Err(E_NEGATIVE));
    assert_eq!(over(&m, "sorted", &[1, 2, 2, 9], 4), Ok(4));
    assert_eq!(over(&m, "sorted", &[1, 2, 1, 9], 4), Err(E_THREE));
    assert_eq!(over(&m, "sorted", &[1, 2, 1, 9], 2), Ok(4));
    assert_eq!(
        over(&m, "sorted", &[1, 2, 3], 4),
        Err(ML_ST_INDEX_OUT_OF_RANGE)
    );
    assert_eq!(over(&m, "read_argument", &[1, 2, 3], 1), Ok(2));
    assert_eq!(over(&m, "read_argument", &[1, 2, 3], 2), Err(E_THREE));
    assert_eq!(
        over(&m, "read_argument", &[1, 2, 3], -1),
        Err(ML_ST_INDEX_OUT_OF_RANGE)
    );
    assert!(header.contains("ML_ST_OVERFLOW (-3)"), "{header}");
    assert!(header.contains("ML_ST_INDEX_OUT_OF_RANGE (-2)"), "{header}");

    assert_eq!(two(&m, "quarter", 12, 0), Ok(3));
    assert_eq!(two(&m, "quarter", 13, 0), Err(E_THREE));
    let tag = |s| with_text(&m, "tag", 4, 5, s);
    assert_eq!(tag(c"A-17"), Ok(9));
    assert_eq!(tag(c"B-17"), Err(E_THREE));
    assert_eq!(tag(c"A"), Err(E_NEGATIVE));
}

/// **Acceptance D.** The bindings declare a reserved status only when the module can give it, so
/// one that comes from nowhere but a check has to be seen there.
#[test]
fn a_status_only_a_check_can_give_is_declared() {
    let (_out, _m, header) = build(
        "status",
        "error BAD = 1\n\
         fn within(xs: [i32], k: i32)! { if xs[k] < 0 { fail BAD } }\n\
         fn product(a: i32, b: i32)! { if a * b < 0 { fail BAD } }\n\
         export fn at(xs: [i32], k: i32) -> bool! { try within(xs, k) return true }\n\
         export fn area(a: i32, b: i32) -> bool! { try product(a, b) return true }\n",
    );
    for name in ["ML_ST_OVERFLOW", "ML_ST_INDEX_OUT_OF_RANGE", "ERR_BAD"] {
        assert!(header.contains(name), "no {name} in\n{header}");
    }
}

/// The example a host links against: two exports that share their checks, by name.
#[test]
fn the_voucher_example_answers() {
    let (_out, m, _header) = build("voucher", include_str!("../../../examples/voucher.mls"));
    type Price = extern "C" fn(i32, i32, *const c_char, i32, *mut i32) -> i32;
    type Note = extern "C" fn(i32, i32, *const c_char, i32, *mut u8, i32, *mut i32) -> i32;
    let price: Price = unsafe { std::mem::transmute(m.symbol(b"mlx_voucher_price\0").unwrap()) };
    let note: Note = unsafe { std::mem::transmute(m.symbol(b"mlx_voucher_note\0").unwrap()) };

    let both = |qty: i32, code: &CStr, day: i32| {
        let mut value = -7;
        let status = price(1200, qty, code.as_ptr(), day, &mut value);
        let mut buf = [0u8; 64];
        let mut needed = -7;
        let told = note(
            1200,
            qty,
            code.as_ptr(),
            day,
            buf.as_mut_ptr(),
            64,
            &mut needed,
        );
        assert_eq!(status, told, "the two exports share their checks");
        if status != 0 {
            assert_eq!((value, needed, buf), (-7, -7, [0; 64]));
            return Err(status);
        }
        let text = std::str::from_utf8(&buf[..needed as usize - 1]).unwrap();
        Ok((value, text.to_string()))
    };
    let ok = |value: i32, text: &str| Ok((value, text.to_string()));

    assert_eq!(both(3, c"V-2026", 1231), ok(3240, "3 x 1200 -10% (V-2026)"));
    // Without a code nothing else is checked, the day included.
    assert_eq!(both(3, c"", 9999), ok(3600, "3 x 1200"));
    // The quantity is checked first, whatever the code is.
    assert_eq!(both(0, c"nope", 9999), Err(1));
    assert_eq!(both(100, c"V-2026", 1231), Err(1));
    assert_eq!(both(1, c"V-20260", 1231), Err(2));
    assert_eq!(both(1, c"X-2026", 1231), Err(2));
    assert_eq!(both(1, c"V-2026", 1232), Err(3));
}
