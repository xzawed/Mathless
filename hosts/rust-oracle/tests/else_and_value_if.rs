//! `else`, and an `if` that gives a value — the VALUES, measured through a loaded module
//! (`SPEC-else-min-max`, AD-1).
//!
//! What the compiler refuses is in `compiler/tests/else_and_value_if.rs`.
#![cfg(windows)]

use core::ffi::{c_char, CStr};

use ml_oracle::Module;
use mlc::abi::{ML_ST_INDEX_OUT_OF_RANGE, ML_ST_OVERFLOW};
use mlc::emit::emit_artifacts;

mod common;

const RANGE: i32 = ML_ST_INDEX_OUT_OF_RANGE;
const OVER: i32 = ML_ST_OVERFLOW;
const E_LOW: i32 = 1;
const E_HIGH: i32 = 2;

fn build(tag: &str, src: &str) -> (common::TempOut, Module) {
    let out = common::TempOut::new(&format!("else_{tag}"));
    let arts = emit_artifacts(src, "choose", &out).unwrap_or_else(|e| panic!("emit {tag}: {e}"));
    let m = Module::load(arts.dll.to_str().unwrap()).expect("load choose.dll");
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

/// `(a: i32, b: i32, s: string) -> string!`
#[track_caller]
fn text(m: &Module, name: &str, a: i32, b: i32, s: &CStr) -> Result<String, i32> {
    let f: extern "C" fn(i32, i32, *const c_char, *mut u8, i32, *mut i32) -> i32 =
        unsafe { std::mem::transmute(symbol(m, name)) };
    let (mut buf, mut needed) = ([0xAAu8; 64], UNTOUCHED);
    let status = f(a, b, s.as_ptr(), buf.as_mut_ptr(), 64, &mut needed);
    if status != 0 {
        assert_eq!((needed, buf), (UNTOUCHED, [0xAA; 64]), "{name}");
        return Err(status);
    }
    assert_eq!(buf[needed as usize - 1], 0, "{name}");
    assert!(buf[needed as usize..].iter().all(|b| *b == 0xAA), "{name}");
    let got = &buf[..needed as usize - 1];
    Ok(std::str::from_utf8(got).expect("utf-8").to_string())
}

// ---- A. the module of the SPEC, without `min` and `max` ----

const SPEC_MODULE: &str = r#"
const FREE_FROM = 50000
const BASIC = 3000

export fn shipping(goods: i32, coupon: string, island: bool) -> i32 {
  let basic = if goods >= FREE_FROM || coupon == "FREESHIP" { 0 } else { BASIC }
  return if island { basic + 4000 } else { basic }
}

export fn pieces(n: i32, k: i32, s: string) -> string! {
  return n as string + if n == 1 { " piece" } else { " pieces" }
}

export fn longest_run(a: i32, b: i32, marks: [i32]) -> i32! {
  let mut run = 0
  let mut best = 0
  for i in 0..len(marks) {
    if marks[i] == 1 {
      run = run + 1
      if run > best { best = run }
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
    let shipping: extern "C" fn(i32, *const c_char, bool) -> i32 =
        unsafe { std::mem::transmute(symbol(&m, "shipping")) };
    for (goods, coupon, island, want) in [
        (49_999, c"", false, 3000),
        (50_000, c"", false, 0),
        (50_001, c"", true, 4000),
        (49_999, c"", true, 7000),
        (0, c"FREESHIP", false, 0),
        (0, c"FREESHI", false, 3000),
        (0, c"FREESHIPS", true, 7000),
    ] {
        let got = shipping(goods, coupon.as_ptr(), island);
        assert_eq!(got, want, "shipping({goods}, {coupon:?}, {island})");
    }
    for (n, want) in [(0, "0 pieces"), (1, "1 piece"), (2, "2 pieces")] {
        assert_eq!(text(&m, "pieces", n, 0, c"").as_deref(), Ok(want));
    }
    for (marks, want) in [
        (&[][..], 0),
        (&[1][..], 1),
        (&[0][..], 0),
        (&[1, 1, 0, 1][..], 2),
        (&[1, 0, 1, 1, 1][..], 3),
        (&[0, 2, 0][..], 0),
    ] {
        assert_eq!(three(&m, "longest_run", 0, 0, marks), Ok(want), "{marks:?}");
    }
}

// ---- B, C. the statement ----

const STATEMENTS: &str = r#"
error E_LOW = 1
error E_HIGH = 2

export fn tier(a: i32, b: i32) -> i32 {
  let mut t = 0
  if a < 10 { t = 1 } else if a < 20 { t = 2 } else if a < 30 { t = 3 } else { t = 4 }
  return t * 10 + b
}
// No `else` at the end of the chain: none of the blocks may run.
export fn maybe(a: i32, b: i32) -> i32 {
  let mut t = 0
  if a == 1 { t = t + 1 } else if a == 2 { t = t + 20 } else if a > 0 { t = t + 300 }
  return t + b
}
// The second condition reads `xs[b]`.
export fn stops(a: i32, b: i32, xs: [i32]) -> i32! {
  if a > 0 { return 1 } else if xs[b] > 0 { return 2 } else { return 3 }
}
export fn inner(a: i32, b: i32) -> i32 {
  if a > 0 {
    if b > 0 { return 1 } else { return 2 }
  } else {
    let c = 0 - b
    if c > 0 { return c } else if c == 0 { return 0 }
  }
  return 99
}
// ---- every branch leaves ----
export fn leaves(a: i32, b: i32, xs: [i32]) -> i32! {
  if a < 0 { fail E_LOW } else if a > b { fail E_HIGH } else { return a }
}
export fn word(a: i32, b: i32, s: string) -> string! {
  if a < 0 { fail E_LOW } else if a == 0 { return s } else { return "n" + a as string }
}
export fn listed(a: i32, xs: [i32]) -> [i32]! {
  if a > 0 { let made = [a; a] return made } else { return xs }
}
fn check(a: i32)! {
  if a < 0 { fail E_LOW } else { return }
}
fn pair(a: i32) -> (x: i32, y: i32) {
  if a < 0 { return (0 - a, 1) } else { return (a, 0) }
}
export fn uses_both(a: i32, b: i32, xs: [i32]) -> i32! {
  try check(b)
  let (x, y) = pair(a)
  return x * 10 + y
}
// ---- `out` ----
export fn outs(a: i32, out o: i32, b: i32) -> i32 {
  if a > 0 { o = 1 } else if a == 0 { o = 2 } else { o = 3 }
  return b
}
// The branch that leaves assigned it too; the one that goes on is the only one that counts below.
export fn outs_or_leaves(a: i32, out o: i32, b: i32) -> i32! {
  if a > 0 { o = 1 } else { fail E_LOW }
  return b
}
export fn in_a_loop(a: i32, b: i32) -> i32 {
  let mut odd = 0
  let mut even = 0
  for i in 0..a { if i % 2 == 0 { even = even + i } else { odd = odd + i } }
  return even * 1000 + odd + b
}
export fn nothing_else(a: i32, b: i32) -> i32 {
  if a > 0 { return 1 } else { }
  return b
}
"#;

/// **Acceptance B.**
#[test]
fn conditions_are_tried_from_the_top_until_one_holds() {
    let (_out, m) = build("chain", STATEMENTS);
    for a in -5..40 {
        let t = 1 + (a >= 10) as i32 + (a >= 20) as i32 + (a >= 30) as i32;
        assert_eq!(plain(&m, "tier", a, 7), t * 10 + 7, "tier({a})");
        let want = match a {
            1 => 1,
            2 => 20,
            3.. => 300,
            _ => 0,
        };
        assert_eq!(plain(&m, "maybe", a, 5), want + 5, "maybe({a})");
    }
    assert_eq!(three(&m, "stops", 1, 9, &[1]), Ok(1), "`xs[9]` is not read");
    assert_eq!(three(&m, "stops", 0, 9, &[1]), Err(RANGE));
    assert_eq!(three(&m, "stops", 0, 0, &[1]), Ok(2));
    assert_eq!(three(&m, "stops", 0, 0, &[0]), Ok(3));
    for (a, b, want) in [(1, 1, 1), (1, 0, 2), (0, -4, 4), (0, 0, 0), (0, 4, 99)] {
        assert_eq!(plain(&m, "inner", a, b), want, "inner({a}, {b})");
    }
    assert_eq!(plain(&m, "in_a_loop", 6, 0), 6009);
    assert_eq!(plain(&m, "nothing_else", 1, 8), 1);
    assert_eq!(plain(&m, "nothing_else", 0, 8), 8);
}

/// **Acceptance C.**
#[test]
fn a_function_may_end_in_an_if_whose_every_branch_leaves() {
    let (_out, m) = build("leaves", STATEMENTS);
    assert_eq!(three(&m, "leaves", -1, 5, &[]), Err(E_LOW));
    assert_eq!(three(&m, "leaves", 6, 5, &[]), Err(E_HIGH));
    assert_eq!(three(&m, "leaves", 5, 5, &[]), Ok(5));
    assert_eq!(text(&m, "word", -1, 0, c"zero"), Err(E_LOW));
    assert_eq!(text(&m, "word", 0, 0, c"zero").as_deref(), Ok("zero"));
    assert_eq!(text(&m, "word", 12, 0, c"zero").as_deref(), Ok("n12"));
    assert_eq!(three(&m, "uses_both", -4, 0, &[]), Ok(41));
    assert_eq!(three(&m, "uses_both", 4, 0, &[]), Ok(40));
    assert_eq!(three(&m, "uses_both", 4, -1, &[]), Err(E_LOW));

    let listed: extern "C" fn(i32, *const i32, i32, *mut i32, i32, *mut i32) -> i32 =
        unsafe { std::mem::transmute(symbol(&m, "listed")) };
    for (a, want) in [(2, &[2, 2][..]), (0, &[7, 8, 9][..])] {
        let (xs, mut buf, mut needed) = ([7, 8, 9], [0; 8], UNTOUCHED);
        let status = listed(a, xs.as_ptr(), 3, buf.as_mut_ptr(), 8, &mut needed);
        assert_eq!((status, &buf[..needed as usize]), (0, want));
    }

    let outs: extern "C" fn(i32, *mut i32, i32) -> i32 =
        unsafe { std::mem::transmute(symbol(&m, "outs")) };
    for (a, want) in [(1, 1), (0, 2), (-1, 3)] {
        let mut o = UNTOUCHED;
        assert_eq!((outs(a, &mut o, 6), o), (6, want), "outs({a})");
    }
    let or_leaves: extern "C" fn(i32, *mut i32, i32, *mut i32) -> i32 =
        unsafe { std::mem::transmute(symbol(&m, "outs_or_leaves")) };
    let (mut o, mut v) = (UNTOUCHED, UNTOUCHED);
    assert_eq!((or_leaves(1, &mut o, 6, &mut v), o, v), (0, 1, 6));
    assert_eq!(or_leaves(0, &mut o, 6, &mut v), E_LOW);
}

// ---- D. the value, wherever one stands ----

const PLACES: &str = r#"
fn twice(n: i32) -> i32 { return n * 2 }
fn yes(b: bool) -> i32 { return if b { 1 } else { 0 } }
fn is(s: string, t: string) -> bool { return s == t }
fn tag(s: string, n: i32) -> string { return s + n as string }

export fn in_let(a: i32, b: i32, xs: [i32]) -> i32! {
  let x = if a > b { a } else { b }
  let mut y = if a > b { b } else { a }
  y = if y < 0 { 0 } else { y }
  return x * 100 + y
}
export fn in_argument(a: i32, b: i32, xs: [i32]) -> i32! {
  return twice(if a > b { a } else { b }) + yes(if a == b { true } else { a > 10 })
}
export fn in_index(a: i32, b: i32, xs: [i32]) -> i32! { return xs[if a > 0 { a } else { 0 }] }
export fn in_element(a: i32, b: i32, xs: [i32]) -> i32! {
  let mut ys = [0; if a > 1 { a } else { 1 }]
  ys[if b > 0 { b } else { 0 }] = if b > 0 { 50 } else { 60 }
  let mut sum = 0
  for i in 0..if a > 1 { a } else { 1 } { sum = sum * 100 + ys[i] }
  return sum
}
export fn in_operands(a: i32, b: i32, xs: [i32]) -> i32! {
  return if a > 0 { 1 } else { 2 } * 10 + if b > 0 { 3 } else { 4 }
}
export fn in_condition(a: i32, b: i32, xs: [i32]) -> i32! {
  if if a > 0 { b > 0 } else { b < 0 } { return 1 } else { return 0 }
}
export fn in_while(a: i32, b: i32, xs: [i32]) -> i32! {
  let mut i = 0
  while i < if a > b { a } else { b } { i = i + 1 }
  return i
}
export fn chain(a: i32, b: i32, xs: [i32]) -> i32! {
  return if a < 10 { 1 } else if a < 20 { 2 } else if a < 30 { b } else { 4 }
}
export fn nested(a: i32, b: i32, xs: [i32]) -> i32! {
  return if a > 0 { if b > 0 { 1 } else { 2 } } else { if b > 0 { 3 } else { 4 } }
}
export fn guarded(a: i32, b: i32, xs: [i32]) -> i32! {
  return if a < len(xs) { xs[a] } else { b }
}
export fn not_overflowing(a: i32, b: i32, xs: [i32]) -> i32! {
  let x = if a > 1000 { 0 - 1 } else { a * a * a }
  return x
}
export fn later_condition(a: i32, b: i32, xs: [i32]) -> i32! {
  return if a > 0 { 1 } else if xs[b] > 0 { 2 } else { 3 }
}
export fn halves(a: i32, b: i32, xs: [i32]) -> i32! {
  let f = if a > 0 { a as f64 / 2.0 } else { floor(b as f64 / 2.0) }
  return (f * 10.0) as i32
}
export fn wraps(a: i32, b: i32) -> i32 { return (if a > 0 { a * 2 } else { a }) + b }

// ---- whole strings ----
export fn whole(a: i32, b: i32, s: string) -> string! {
  return if a == 0 { s } else if a == 1 { "one" } else { "many" }
}
export fn piece(a: i32, b: i32, s: string) -> string! {
  return "<" + if a > b { s } else { "-" } + ">" + if a > 0 { "+" } else { "" }
}
export fn passed(a: i32, b: i32, s: string) -> string! {
  return tag(if a > 0 { s } else { "none" }, a)
}
export fn compared(a: i32, b: i32, s: string) -> string! {
  let same = if a > 0 { s } else { "x" } == "x"
  let other = is(if a > 0 { s } else { "y" }, s)
  return yes(same) as string + yes(other) as string
}
export fn cut(a: i32, b: i32, s: string) -> string! {
  return byte_slice(s, 0, if byte_len(s) < b { byte_len(s) } else { b })
}
export fn cut_of(a: i32, b: i32, s: string) -> string! {
  if byte_slice(if a > 0 { s } else { "wxyz" }, 0, 2) == "wx" { return "wx" } else { return "?" }
}
export fn korean(a: i32, b: i32, s: string) -> string! {
  return a as string + if a > 0 { "원" } else { " won" }
}
"#;

/// **Acceptance D.**
#[test]
fn a_value_if_stands_wherever_a_value_does() {
    let (_out, m) = build("places", PLACES);
    let xs = [10, 20, 30];
    let ok = |name: &str, a: i32, b: i32, want: i32| {
        assert_eq!(three(&m, name, a, b, &xs), Ok(want), "{name}({a}, {b})");
    };
    ok("in_let", 3, 7, 703);
    ok("in_let", 7, 3, 703);
    ok("in_let", 7, -3, 700);
    ok("in_argument", 3, 7, 14);
    ok("in_argument", 7, 7, 15);
    ok("in_argument", 11, 7, 23);
    ok("in_index", 2, 0, 30);
    ok("in_index", -9, 0, 10);
    assert_eq!(three(&m, "in_index", 3, 0, &xs), Err(RANGE));
    ok("in_element", 3, 1, 5000);
    ok("in_element", 0, 0, 60);
    for (a, b, want) in [(1, 1, 13), (1, 0, 14), (0, 1, 23), (0, 0, 24)] {
        ok("in_operands", a, b, want);
    }
    for (a, b, want) in [(1, 1, 1), (1, -1, 0), (0, -1, 1), (0, 1, 0)] {
        ok("in_condition", a, b, want);
    }
    ok("in_while", 4, 9, 9);
    ok("in_while", 9, 4, 9);
    for (a, want) in [(9, 1), (10, 2), (19, 2), (20, 77), (29, 77), (30, 4)] {
        ok("chain", a, 77, want);
    }
    for (a, b, want) in [(1, 1, 1), (1, 0, 2), (0, 1, 3), (0, 0, 4)] {
        ok("nested", a, b, want);
    }
    ok("halves", 3, 0, 15);
    ok("halves", 0, 5, 20);
    assert_eq!(plain(&m, "wraps", i32::MAX, 5), 3);
    assert_eq!(plain(&m, "wraps", -1, 5), 4);
}

/// **Acceptance D**, the other half: what is not chosen does not happen.
#[test]
fn only_the_chosen_branch_is_computed() {
    let (_out, m) = build("chosen", PLACES);
    let xs = [10, 20, 30];
    assert_eq!(three(&m, "guarded", 2, 5, &xs), Ok(30));
    assert_eq!(three(&m, "guarded", 3, 5, &xs), Ok(5));
    assert_eq!(three(&m, "guarded", i32::MAX, 5, &xs), Ok(5));
    assert_eq!(three(&m, "guarded", -1, 5, &xs), Err(RANGE), "chosen");
    assert_eq!(
        three(&m, "not_overflowing", 1000, 0, &xs),
        Ok(1_000_000_000)
    );
    assert_eq!(three(&m, "not_overflowing", 1001, 0, &xs), Ok(-1));
    assert_eq!(three(&m, "not_overflowing", -5000, 0, &xs), Err(OVER));
    assert_eq!(three(&m, "later_condition", 1, 99, &xs), Ok(1));
    assert_eq!(three(&m, "later_condition", 0, 99, &xs), Err(RANGE));
    assert_eq!(three(&m, "later_condition", 0, 1, &xs), Ok(2));
}

/// **Acceptance D**, for whole strings.
#[test]
fn a_whole_string_can_be_chosen() {
    let (_out, m) = build("strings", PLACES);
    let ok = |name: &str, a: i32, b: i32, s: &CStr, want: &str| {
        assert_eq!(
            text(&m, name, a, b, s).as_deref(),
            Ok(want),
            "{name}({a}, {b}, {s:?})"
        );
    };
    ok("whole", 0, 0, c"host", "host");
    ok("whole", 0, 0, c"", "");
    ok("whole", 1, 0, c"host", "one");
    ok("whole", 2, 0, c"host", "many");
    ok("piece", 2, 1, c"host", "<host>+");
    ok("piece", 1, 2, c"host", "<->+");
    ok("piece", 0, 2, c"host", "<->");
    ok("passed", 5, 0, c"host", "host5");
    ok("passed", 0, 0, c"host", "none0");
    ok("compared", 1, 0, c"x", "11");
    ok("compared", 1, 0, c"z", "01");
    ok("compared", 0, 0, c"z", "10");
    ok("compared", 0, 0, c"y", "11");
    ok("cut", 0, 2, c"host", "ho");
    ok("cut", 0, 9, c"host", "host");
    ok("cut_of", 1, 0, c"wxx", "wx");
    ok("cut_of", 1, 0, c"host", "?");
    ok("cut_of", 0, 0, c"host", "wx");
    assert_eq!(text(&m, "cut_of", 1, 0, c"h"), Err(RANGE));
    ok("korean", 3, 0, c"", "3원");
    ok("korean", 0, 0, c"", "0 won");
}

// ---- E. exact values, and the order of `-3` and `-2` ----

const EXACT: &str = r#"
fn slow(n: i32) -> bool { let mut i = 0 while i < n { i = i + 1 } return i > 2 }
fn quick(n: i32) -> bool { return n > 2 }

export fn percent(a: i32, b: i32, xs: [i32]) -> i32! {
  return a * (if b > 0 { 90 } else { 100 }) / 100
}
export fn inside(a: i32, b: i32, xs: [i32]) -> i32! {
  return (if b > 0 { a * b } else { a - b }) / 4
}
export fn twice_over(a: i32, b: i32, xs: [i32]) -> i32! {
  return (if a > b { a * 2 } else { b * 3 }) - (if b > 0 { a } else { 0 - b }) - a
}
export fn compared(a: i32, b: i32, xs: [i32]) -> i32! {
  if (if a > 0 { a * 4 } else { a }) > b { return 1 } else { return 0 }
}
export fn by_helper(a: i32, b: i32, xs: [i32]) -> i32! {
  return a * (if quick(b) { 90 } else { 100 }) / 100
}
export fn by_loop(a: i32, b: i32, xs: [i32]) -> i32! {
  return a * (if slow(b) { 90 } else { 100 }) / 100
}
// Inside a branch the arithmetic is exact, whatever the condition is.
export fn branch_of_loop(a: i32, b: i32, xs: [i32]) -> i32! {
  return 1 + if slow(b) { a * 90 / 100 } else { a }
}
export fn by_word(a: i32, b: i32, s: string) -> string! {
  return (a * (if s == "vip" { 90 } else { 100 }) / 100) as string
}
export fn by_two_words(a: i32, b: i32, s: string) -> string! {
  return (a * (if s == s { 90 } else { 100 }) / 100) as string
}
export fn by_length(a: i32, b: i32, s: string) -> string! {
  return (a * (if byte_len(s) == 3 { 90 } else { 100 }) / 100) as string
}
fn is_vip(s: string) -> bool { return s == "vip" }
export fn by_call(a: i32, b: i32, s: string) -> string! {
  return (a * (if is_vip(s) { 90 } else { 100 }) / 100) as string
}
export fn by_cut(a: i32, b: i32, s: string) -> string! {
  return (a * b + (if byte_slice(s, 0, 3) == "vip" { 90 } else { 100 })) as string
}

// ---- `a * b` waits on the left ----
export fn wait_condition(a: i32, b: i32, xs: [i32]) -> i32! {
  return a * b + if xs[2] > 0 { 1 } else { 2 }
}
export fn wait_branch(a: i32, b: i32, xs: [i32]) -> i32! {
  return a * b + if a > 0 { xs[2] } else { 2 }
}
export fn wait_later(a: i32, b: i32, xs: [i32]) -> i32! {
  return a * b + if a < 0 { 1 } else if xs[2] > 0 { 2 } else { 3 }
}
export fn wait_on_the_left(a: i32, b: i32, xs: [i32]) -> i32! {
  return (if a > 0 { a * b } else { 0 }) + xs[2]
}
export fn wait_in_comparison(a: i32, b: i32, xs: [i32]) -> i32! {
  if a * b > if xs[2] > 0 { 1 } else { 2 } { return 1 } else { return 0 }
}
// Nothing waits for a condition once it is decided, nor from one condition to the next.
export fn decided(a: i32, b: i32, xs: [i32]) -> i32! {
  return if a * b > 5 { xs[2] } else { 0 }
}
export fn decided_twice(a: i32, b: i32, xs: [i32]) -> i32! {
  return if a * b < 5 { 0 } else if xs[2] > 0 { 1 } else { 2 }
}
"#;

/// **Acceptance E**, the row of the SPEC and its relatives, against 128-bit arithmetic.
#[test]
fn arithmetic_around_a_value_if_is_exact() {
    let (_out, m) = build("exact", EXACT);
    assert_eq!(three(&m, "percent", 30_000_000, 1, &[]), Ok(27_000_000));

    let edges = [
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
    let narrow = |exact: i128| i32::try_from(exact).map_err(|_| OVER);
    for a in edges {
        for b in edges {
            let (x, y) = (i128::from(a), i128::from(b));
            let percent = narrow(x * if b > 0 { 90 } else { 100 } / 100);
            let quick = narrow(x * if b > 2 { 90 } else { 100 } / 100);
            let inside = narrow((if b > 0 { x * y } else { x - y }) / 4);
            let one = if a > b { x * 2 } else { y * 3 };
            let twice = narrow(one - if b > 0 { x } else { -y } - x);
            let compared = Ok(((if a > 0 { x * 4 } else { x }) > y) as i32);
            for (name, want) in [
                ("percent", percent),
                ("by_helper", quick),
                ("inside", inside),
                ("twice_over", twice),
                ("compared", compared),
            ] {
                assert_eq!(three(&m, name, a, b, &[]), want, "{name}({a}, {b})");
            }
        }
    }
}

/// **Acceptance E**: a condition that may run long is no part of the tree around it, and a
/// branch of it still is one of its own.
#[test]
fn a_condition_that_may_run_long_ends_the_tree() {
    let (_out, m) = build("long", EXACT);
    assert_eq!(three(&m, "by_loop", 100, 3, &[]), Ok(90));
    assert_eq!(three(&m, "by_loop", 100, 2, &[]), Ok(100));
    assert_eq!(three(&m, "by_loop", 30_000_000, 3, &[]), Err(OVER));
    assert_eq!(
        three(&m, "branch_of_loop", 30_000_000, 3, &[]),
        Ok(27_000_001)
    );
    let word = |name: &str, a: i32, s: &CStr| text(&m, name, a, 2, s);
    // Against a literal the length is known.
    assert_eq!(
        word("by_word", 30_000_000, c"vip").as_deref(),
        Ok("27000000")
    );
    assert_eq!(word("by_word", 30, c"vi").as_deref(), Ok("30"));
    for name in ["by_two_words", "by_length", "by_call"] {
        assert_eq!(word(name, 30, c"vip").as_deref(), Ok("27"), "{name}");
        assert_eq!(word(name, 30_000_000, c"vip"), Err(OVER), "{name}");
    }
    assert_eq!(word("by_cut", 30, c"vip").as_deref(), Ok("150"));
    assert_eq!(word("by_cut", 30, c"vi"), Err(RANGE));
    assert_eq!(word("by_cut", i32::MAX, c"vi"), Err(OVER), "left first");
}

/// **Acceptance E**: `-3` where a value to the left had already left i32, as in `a * b + xs[i]`.
#[test]
fn a_waiting_overflow_is_reported_before_a_read_out_of_range() {
    let (_out, m) = build("order", EXACT);
    let big = 100_000;
    let waiting = [
        ("wait_condition", 7),
        ("wait_branch", 15),
        ("wait_later", 8),
        ("wait_on_the_left", 15),
    ];
    for (name, with_nine) in waiting {
        assert_eq!(three(&m, name, 2, 3, &[0, 0, 9]), Ok(with_nine), "{name}");
        assert_eq!(three(&m, name, 2, 3, &[]), Err(RANGE), "{name}");
        assert_eq!(three(&m, name, big, big, &[]), Err(OVER), "{name}");
        assert_eq!(three(&m, name, big, big, &[0, 0, 9]), Err(OVER), "{name}");
    }
    assert_eq!(three(&m, "wait_in_comparison", big, big, &[]), Err(OVER));
    assert_eq!(three(&m, "wait_in_comparison", 2, 3, &[]), Err(RANGE));
    assert_eq!(
        three(&m, "wait_in_comparison", big, big, &[0, 0, 9]),
        Ok(1),
        "a comparison narrows nothing"
    );
    for name in ["decided", "decided_twice"] {
        assert_eq!(three(&m, name, big, big, &[]), Err(RANGE), "{name}");
    }
    assert_eq!(three(&m, "decided", big, big, &[0, 0, 9]), Ok(9));
    assert_eq!(three(&m, "decided_twice", big, big, &[0, 0, 9]), Ok(1));
}

// ---- H. what stands only in a branch ----

/// **Acceptance H.** Each of these needs something the module declares or emits only when a walk
/// finds it, and here it is found nowhere but in an `else` or in a part of a value `if`.
#[test]
fn what_stands_only_in_a_branch_is_found() {
    let bodies = [
        (
            "floor",
            "if a > 0 { return 1 } else { return floor(a as f64 / 2.0) as i32 }",
            -3,
            -2,
        ),
        (
            "ceil",
            "return if a > 0 { 1 } else { ceil(a as f64 / 2.0) as i32 }",
            -3,
            -1,
        ),
        (
            "round",
            "return if round(a as f64 / 2.0) > 1.0 { 1 } else { 0 }",
            3,
            1,
        ),
        (
            "equal",
            "if a > 0 { return 1 } else { if \"ab\" == \"ab\" { return 5 } return 6 }",
            0,
            5,
        ),
        (
            "chosen",
            "return if (if a > 0 { \"x\" } else { \"y\" }) == \"y\" { 5 } else { 6 }",
            0,
            5,
        ),
        (
            "length",
            "return if a > 0 { 1 } else { byte_len(\"abc\") }",
            0,
            3,
        ),
        (
            "counted",
            "if a > 0 { return 1 } else { return byte_len(\"abcd\") }",
            0,
            4,
        ),
        (
            "sliced",
            "return if a > 0 { 1 } else if byte_slice(\"abc\", 1, 2) == \"b\" { 7 } else { 8 }",
            0,
            7,
        ),
        (
            "made",
            "if a > 0 { return 1 } else { let ys = [4; 2] return ys[1] }",
            0,
            4,
        ),
        ("divided", "return if b == 0 { 0 } else { a / b }", 9, 4),
    ];
    for (name, body, a, want) in bodies {
        let src = format!("export fn f(a: i32, b: i32, xs: [i32]) -> i32! {{ {body} }}");
        let (_out, m) = build(name, &src);
        assert_eq!(three(&m, "f", a, 2, &[]), Ok(want), "{name}");
    }
    let texts = [
        (
            "t_digits",
            "if a > 0 { return s } else { return a as string }",
            "0",
        ),
        (
            "t_fixed",
            "if a > 0 { return s } else { return fixed(1.5, 2) }",
            "1.50",
        ),
        (
            "t_grouped",
            "if a > 0 { return s } else { return grouped(1234.0, 0) }",
            "1,234",
        ),
        (
            "t_slice",
            "if a > 0 { return s } else { return byte_slice(s, 1, 3) }",
            "bc",
        ),
        ("t_borrowed", "return if a > 0 { \"x\" } else { s }", "abcd"),
    ];
    for (name, body, want) in texts {
        let src = format!("export fn f(a: i32, b: i32, s: string) -> string! {{ {body} }}");
        let (_out, m) = build(name, &src);
        assert_eq!(text(&m, "f", 0, 0, c"abcd").as_deref(), Ok(want), "{name}");
    }
}
