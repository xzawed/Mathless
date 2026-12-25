//! `for i in a..b { … }` — the VALUES, measured through a loaded module (`SPEC-for-range`).
//!
//! What makes this more than a shorter `while` is at the edges: the step cannot overflow, the
//! bounds are read once, and the loop ends. A host sees all three only by calling.
#![cfg(windows)]

use ml_oracle::{pe, Module};
use mlc::emit::emit_artifacts;

mod common;

const OUT_OF_RANGE: i32 = -2;
const OVERFLOW: i32 = -3;

type Plain = extern "C" fn(i32, i32) -> i32;
type Fallible = extern "C" fn(i32, i32, *mut i32) -> i32;
type OverArray = extern "C" fn(*const i32, i32, i32, *mut i32) -> i32;
type Text = extern "C" fn(*const u8, i32, *mut u8, i32, *mut i32) -> i32;

const SOURCE: &str = r#"
error E_ODD = 4

export fn count(a: i32, b: i32) -> i32 {
  let mut c = 0
  for i in a..b { c = c + 1 }
  return c
}
// The visited values in order, as digits.
export fn digits(a: i32, b: i32) -> i32 {
  let mut d = 0
  for i in a..b { d = d * 10 + i }
  return d
}
export fn last(a: i32, b: i32) -> i32 {
  let mut seen = -1
  for i in a..b { seen = i }
  return seen
}
export fn triangle(n: i32, k: i32) -> i32 {
  let mut c = 0
  for i in 0..n {
    for j in 0..i { c = c + k }
  }
  return c
}
export fn twice(n: i32, k: i32) -> i32 {
  let mut c = 0
  for i in 0..n { c = c + 1 }
  for i in 0..k { c = c + 100 }
  return c
}
export fn first_square_over(n: i32, limit: i32) -> i32 {
  for i in 0..n {
    if i * i > limit { return i }
  }
  return -1
}
// The body moves the names the bounds were computed from.
export fn moved(a: i32, b: i32) -> i32 {
  let mut lo = a
  let mut hi = b
  let mut c = 0
  for i in lo..hi {
    lo = lo + 5
    hi = hi - 1
    c = c + 1
  }
  return c
}
export fn one_past(n: i32, k: i32) -> i32 {
  let mut c = 0
  for i in k..n + 1 { c = c + 1 }
  return c
}
export fn checked_one_past(n: i32, k: i32) -> i32! {
  let mut c = 0
  for i in k..n + 1 { c = c + 1 }
  return c
}
export fn checked_count(a: i32, b: i32) -> i32! {
  let mut c = 0
  for i in a..b { c = c + 1 }
  return c
}
export fn wide_bound(n: i32, k: i32) -> i32! {
  let mut c = 0
  for i in 0..n * k / k { c = c + 1 }
  return c
}
export fn fails_inside(n: i32, k: i32) -> i32! {
  for i in 0..n {
    if i == k { fail E_ODD }
  }
  return n
}
export fn tries_inside(n: i32, k: i32) -> i32! {
  let mut t = 0
  for i in 0..n {
    let v = try fails_inside(i, k)
    t = t + v
  }
  return t
}
export fn sum(xs: [i32], n: i32) -> i32! {
  let mut t = 0
  for i in 0..n { t = t + xs[i] }
  return t
}
// The second bound fails; the first is fine and the body would have failed with a code.
export fn bound_first(xs: [i32], k: i32) -> i32! {
  for i in 0..xs[k] { fail E_ODD }
  return 0
}
// Both bounds fail, differently: which one the host hears about is the order.
export fn bound_order(xs: [i32], k: i32) -> i32! {
  for i in xs[k]..k * 2 { }
  return 0
}
// Each of these is used ONLY inside the loop, so its support code is emitted only if the
// emitter looked there.
export fn slice_inside(s: string, n: i32) -> string! {
  for i in 0..n { return byte_slice(s, i, i + 2) }
  return ""
}
export fn fixed_inside(s: string, n: i32) -> string! {
  for i in 0..n { return fixed(n as f64, 2) + "/" + grouped(12345.0, 0) }
  return ""
}
export fn find(s: string, n: i32) -> i32! {
  for i in 0..n {
    if byte_slice(s, i, i + 1) == "-" { return i }
  }
  return -1
}
export fn floors(n: i32, k: i32) -> i32 {
  let mut t = 0
  for i in 0..n { t = t + floor(i as f64 / 2.0) as i32 }
  return t
}
"#;

fn build(tag: &str, src: &str) -> (common::TempOut, Module) {
    let out = common::TempOut::new(&format!("for_{tag}"));
    let arts = emit_artifacts(src, "ranges", &out).unwrap_or_else(|e| panic!("emit {tag}: {e}"));
    let m = Module::load(arts.dll.to_str().unwrap()).expect("load ranges.dll");
    (out, m)
}

/// The raw address of an export; each caller names the type it was declared with.
fn symbol(m: &Module, name: &str) -> *mut core::ffi::c_void {
    unsafe { std::mem::transmute(m.symbol(format!("mlx_{name}\0").as_bytes()).unwrap()) }
}

fn plain(m: &Module, name: &str) -> Plain {
    unsafe { std::mem::transmute(symbol(m, name)) }
}

/// `Ok(value)`, or the status — after checking that a failure left the out-param alone.
fn fallible(m: &Module, name: &str, a: i32, b: i32) -> Result<i32, i32> {
    let f: Fallible = unsafe { std::mem::transmute(symbol(m, name)) };
    let mut v = -777;
    match f(a, b, &mut v) {
        0 => Ok(v),
        status => {
            assert_eq!(v, -777, "{name}({a}, {b}) wrote its value and failed");
            Err(status)
        }
    }
}

fn over(m: &Module, name: &str, xs: &[i32], n: i32) -> Result<i32, i32> {
    let f: OverArray = unsafe { std::mem::transmute(symbol(m, name)) };
    let mut v = -777;
    match f(xs.as_ptr(), xs.len() as i32, n, &mut v) {
        0 => Ok(v),
        status => Err(status),
    }
}

fn text(m: &Module, name: &str, s: &str, n: i32) -> Result<String, i32> {
    let f: Text = unsafe { std::mem::transmute(symbol(m, name)) };
    let s = format!("{s}\0");
    let (mut buf, mut needed) = ([0u8; 64], 0);
    match f(s.as_ptr(), n, buf.as_mut_ptr(), 64, &mut needed) {
        0 => Ok(std::str::from_utf8(&buf[..needed as usize - 1])
            .unwrap()
            .into()),
        status => Err(status),
    }
}

/// **Acceptance A, B, C, E** — one module, because each build costs seconds.
#[test]
fn what_a_range_loop_does() {
    let (_out, m) = build("values", SOURCE);
    let (max, min) = (i32::MAX, i32::MIN);

    // A. Zero, one, several; a negative start; a range that runs backwards at run time.
    let count = plain(&m, "count");
    for (a, b, want) in [
        (0, 0, 0),
        (0, 1, 1),
        (0, 7, 7),
        (-3, 2, 5),
        (5, 2, 0),
        (max, min, 0),
        (min, min, 0),
        (max, max, 0),
    ] {
        assert_eq!(count(a, b), want, "{a}..{b}");
    }
    assert_eq!(plain(&m, "digits")(1, 6), 12345, "ascending, end excluded");
    assert_eq!(plain(&m, "triangle")(5, 3), 30);
    assert_eq!(plain(&m, "twice")(3, 4), 403, "the name is free again");
    let square = plain(&m, "first_square_over");
    assert_eq!((square(100, 50), square(5, 50)), (8, -1), "`return` leaves");

    // B. The edges. The step past the last value is where a hand-written counter wraps.
    assert_eq!(count(max - 7, max), 7);
    assert_eq!(count(min, min + 4), 4);
    let last = plain(&m, "last");
    assert_eq!(last(max - 1, max), max - 1);
    assert_eq!(fallible(&m, "checked_count", max - 7, max), Ok(7));
    assert_eq!(fallible(&m, "checked_one_past", max - 1, max - 9), Ok(9));
    assert_eq!(
        fallible(&m, "checked_one_past", max, max - 9),
        Err(OVERFLOW)
    );
    // The documented price of having no `..=` (DP-J2): the bound itself wraps.
    assert_eq!(plain(&m, "one_past")(max, max - 9), 0);
    assert_eq!(fallible(&m, "wide_bound", 50_000, 50_000), Ok(50_000));

    // C. The bounds are read once, first, left to right.
    assert_eq!(plain(&m, "moved")(0, 10), 10);
    assert_eq!(over(&m, "bound_first", &[1, 2], 0), Err(4), "the body runs");
    assert_eq!(over(&m, "bound_first", &[1, 2], 2), Err(OUT_OF_RANGE));
    assert_eq!(over(&m, "bound_order", &[1, 2], max), Err(OUT_OF_RANGE));
    let negative = plain(&m, "count");
    assert_eq!(negative(-1, 0), 1);

    // Failures from inside.
    assert_eq!(fallible(&m, "fails_inside", 5, 3), Err(4));
    assert_eq!(fallible(&m, "fails_inside", 3, 3), Ok(3));
    assert_eq!(fallible(&m, "tries_inside", 4, 9), Ok(6));
    assert_eq!(fallible(&m, "tries_inside", 5, 3), Err(4));
    assert_eq!(over(&m, "sum", &[1, 2, 3], 3), Ok(6));
    assert_eq!(over(&m, "sum", &[1, 2, 3], 4), Err(OUT_OF_RANGE));
    assert_eq!(over(&m, "sum", &[max, 1], 2), Err(OVERFLOW));

    // E. Support code used only inside the loop.
    assert_eq!(text(&m, "slice_inside", "abcdef", 1), Ok("ab".into()));
    assert_eq!(text(&m, "slice_inside", "abcdef", 0), Ok(String::new()));
    assert_eq!(text(&m, "fixed_inside", "", 3), Ok("3.00/12,345".into()));
    let find: extern "C" fn(*const u8, i32, *mut i32) -> i32 =
        unsafe { std::mem::transmute(symbol(&m, "find")) };
    let mut at = -777;
    assert_eq!((find(c"ab-c".as_ptr().cast(), 4, &mut at), at), (0, 2));
    assert_eq!(plain(&m, "floors")(6, 0), 6, "0+0+1+1+2+2");
}

/// **Acceptance E, one helper per module.** In the module above another function could have
/// asked for the helper too; alone, a missed walk leaves the generated crate without it.
#[test]
fn a_helper_used_only_inside_a_loop_is_emitted() {
    let sources = [
        ("slice", "export fn f(s: string, n: i32) -> string! { for i in 0..n { return byte_slice(s, 0, 1) } return \"\" }"),
        ("compare", "export fn f(s: string, n: i32) -> bool { for i in 0..n { if s == \"a\" { return true } } return false }"),
        ("span", "export fn f(s: string, n: i32) -> bool! { for i in 0..n { if byte_slice(s, 0, 1) == \"a\" { return true } } return false }"),
        ("floor", "export fn f(x: f64, n: i32) -> f64 { for i in 0..n { return floor(x) } return x }"),
        ("fixed", "export fn f(x: f64, n: i32) -> string! { for i in 0..n { return fixed(x, 2) } return \"\" }"),
        ("bound", "export fn f(x: f64, n: i32) -> i32 { let mut t = 0 for i in 0..ceil(x) as i32 { t = t + n } return t }"),
    ];
    std::thread::scope(|s| {
        for (tag, src) in sources {
            s.spawn(move || drop(build(&format!("helper_{tag}"), src)));
        }
    });
}

/// **Acceptance H.** The loop brings nothing in: same imports as the `while` that does the
/// same work.
#[test]
fn a_range_loop_adds_no_import() {
    let imports = |tag: &str, body: &str| {
        let out = common::TempOut::new(&format!("for_imports_{tag}"));
        let src = format!("export fn f(xs: [f64]) -> f64! {{ let mut t = 0.0 {body} return t }}");
        let arts = emit_artifacts(&src, "ranges", &out).expect("emit");
        pe::read_imports(&arts.dll).expect("imports")
    };
    let with_while = imports(
        "while",
        "let mut i = 0 while i < len(xs) { t = t + xs[i] i = i + 1 }",
    );
    let with_for = imports("for", "for i in 0..len(xs) { t = t + xs[i] }");
    assert!(!with_while.is_empty());
    assert_eq!(with_for, with_while);
}
