//! An internal function with several results — the VALUES, measured through a loaded module
//! (`SPEC-several-results`).
//!
//! What the compiler refuses is in `compiler/tests/several_results.rs`. Here a host sees only
//! exports, so each case is an export that calls a helper and reports what came back.
#![cfg(windows)]

use ml_oracle::{pe, Module};
use mlc::emit::emit_artifacts;

mod common;

const OUT_OF_RANGE: i32 = -2;
const OVERFLOW: i32 = -3;
const E_NEGATIVE: i32 = 4;
const E_ODD: i32 = 5;

type Plain = extern "C" fn(i32, i32) -> i32;
type Fallible = extern "C" fn(i32, i32, *mut i32) -> i32;

const SOURCE: &str = r#"
error E_NEGATIVE = 4
error E_ODD = 5

// ---- A. shapes ----
fn div(a: i32, b: i32) -> (quot: i32, rest: i32) { return (a / b, a % b) }
fn seven(n: i32) -> (a: i32, b: f64, c: bool, d: i32, e: f64, f: bool, g: i32) {
  return (n, n as f64 / 4.0, n > 0, n + 1, -1.5, !(n > 0), n * 100)
}
fn picked(b: bool, v: i32) -> i32 { if b { return v } return 0 }
export fn quotient(a: i32, b: i32) -> i32 { let (quot, _) = div(a, b) return quot }
export fn remainder(a: i32, b: i32) -> i32 { let (_, rest) = div(a, b) return rest }
export fn both(a: i32, b: i32) -> i32 { let (q, r) = div(a, b) return q * 1000 + r }
export fn all_seven(n: i32, k: i32) -> i32 {
  let (a, b, c, d, e, f, g) = seven(n)
  if k == 0 { return a }
  if k == 1 { return (b * 100.0) as i32 }
  if k == 2 { return picked(c, 1) }
  if k == 3 { return d }
  if k == 4 { return (e * 10.0) as i32 }
  if k == 5 { return picked(f, 1) }
  return g
}
// Two levels, one of them checked, and both ways of handing the results on.
fn checked_div(a: i32, b: i32) -> (quot: i32, rest: i32)! {
  if a < 0 { fail E_NEGATIVE }
  return div(a, b)
}
fn again(a: i32, b: i32) -> (quot: i32, rest: i32)! { return try checked_div(a, b) }
fn halves(a: i32, b: i32) -> (quot: i32, rest: i32)! {
  let (q, r) = try again(a, b)
  if r != 0 { fail E_ODD }
  return (q / 2, q % 2)
}
export fn checked_both(a: i32, b: i32) -> i32! { let (q, r) = try again(a, b) return q * 1000 + r }
export fn halved(a: i32, b: i32) -> i32! { let (q, r) = try halves(a, b) return q * 1000 + r }
// Results collected in a loop, and a call inside a block.
export fn collected(n: i32, k: i32) -> i32 {
  let mut qs = 0
  let mut rs = 0
  for i in 0..n {
    let (q, r) = div(i, k)
    qs = qs + q
    if r > 0 { let (_, r2) = div(r, 2) rs = rs + r2 }
  }
  return qs * 1000 + rs
}

// ---- B. `_` ----
export fn dropped(a: i32, b: i32) -> i32! { let (_, _) = try checked_div(a, b) return 1 }
export fn only_rest(a: i32, b: i32) -> i32! { let (_, r) = try checked_div(a, b) return r }

// ---- C. an export with `out`, called by the host and by the module ----
export fn before(out hi: i32, n: i32, out lo: f64) -> i32 { hi = n + 1 lo = n as f64 / 2.0 return n * 3 }
export fn middle(a: i32, out sum: i32, out big: bool, b: i32) -> f64! {
  if a < 0 { fail E_NEGATIVE }
  sum = a + b
  big = a + b > 10
  return a as f64 / 4.0
}
export fn over_array(xs: [i32], out last: i32, k: i32) -> i32! { last = xs[k] return len(xs) }
export fn before_value(n: i32, k: i32) -> i32 { let (v, _, _) = before(n) return v }
export fn before_hi(n: i32, k: i32) -> i32 { let (_, hi, _) = before(n) return hi }
export fn before_lo(n: i32, k: i32) -> i32 { let (_, _, lo) = before(n) return (lo * 100.0) as i32 }
export fn middle_value(a: i32, b: i32) -> i32! { let (v, _, _) = try middle(a, b) return (v * 100.0) as i32 }
export fn middle_sum(a: i32, b: i32) -> i32! { let (_, sum, _) = try middle(a, b) return sum }
export fn middle_big(a: i32, b: i32) -> i32! { let (_, _, big) = try middle(a, b) return picked(big, 1) }
fn passed_on(a: i32, b: i32) -> (quarter: f64, sum: i32, big: bool)! { return try middle(a, b) }
fn passed_on_plain(n: i32) -> (triple: i32, hi: i32, lo: f64) { return before(n) }
export fn middle_twice_removed(a: i32, b: i32) -> i32! { let (_, sum, _) = try passed_on(a, b) return sum }
export fn before_twice_removed(n: i32, k: i32) -> i32 { let (t, hi, lo) = passed_on_plain(n) return t * 10000 + hi * 100 + lo as i32 }
export fn array_last(xs: [i32], k: i32) -> i32! { let (n, last) = try over_array(xs, k) return n * 1000 + last }

// ---- D. failure and overflow ----
fn grows(n: i32) -> (small: i32, large: i32) { return (n, n * 1000) }
fn grows_checked(n: i32) -> (small: i32, large: i32)! { return (n, n * 1000) }
fn wide(n: i32) -> (small: i32, large: f64) {
  let mut x = n as f64
  for i in 0..400 { x = x * 10.0 }
  return (1, x)
}
export fn grow_out(n: i32, out large: i32) -> i32 { large = n * 1000 return n }
export fn unused_wraps(n: i32, k: i32) -> i32 { let (small, _) = grows(n) return small }
export fn used_wraps(n: i32, k: i32) -> i32 { let (_, large) = grows(n) return large }
export fn unused_fails(n: i32, k: i32) -> i32! { let (small, _) = grows(n) return small }
export fn unused_fails_try(n: i32, k: i32) -> i32! { let (small, _) = try grows_checked(n) return small }
export fn unused_f64_does_not_fail(n: i32, k: i32) -> i32! { let (small, _) = wide(n) return small }
export fn it_was_infinite(n: i32, k: i32) -> i32! { let (_, large) = wide(n) return picked(large > 1.0 && large == large * 2.0, 1) }
export fn unused_out_wraps(n: i32, k: i32) -> i32 { let (small, _) = grow_out(n) return small }
export fn unused_out_fails(n: i32, k: i32) -> i32! { let (small, _) = grow_out(n) return small }
// The first failure in order is the one the host hears about.
fn index_then_overflow(xs: [i32], k: i32) -> (a: i32, b: i32)! { return (xs[k], xs[0] * 2147483647) }
fn overflow_then_index(xs: [i32], k: i32) -> (a: i32, b: i32)! { return (xs[0] * 2147483647, xs[k]) }
export fn index_first(xs: [i32], k: i32) -> i32! { let (_, _) = try index_then_overflow(xs, k) return 0 }
export fn overflow_first(xs: [i32], k: i32) -> i32! { let (_, _) = try overflow_then_index(xs, k) return 0 }
// Exact inside one result, narrowed at its end.
fn averaged(a: i32, b: i32) -> (mean: i32, twice: i32) { return ((a + b) / 2, 2) }
export fn mean(a: i32, b: i32) -> i32! { let (m, _) = averaged(a, b) return m }
// A failure before `result n` leaves the host's buffer alone.
export fn into_array(n: i32, k: i32) -> [i32]! {
  let (q, r) = try checked_div(n, k)
  result 2
  result[0] = q
  result[1] = r
}
export fn into_text(n: i32, k: i32) -> string! {
  let (q, r) = try checked_div(n, k)
  return q as string + "/" + r as string
}
"#;

fn build(tag: &str, src: &str) -> (common::TempOut, Module) {
    let out = common::TempOut::new(&format!("several_{tag}"));
    let arts = emit_artifacts(src, "several", &out).unwrap_or_else(|e| panic!("emit {tag}: {e}"));
    let m = Module::load(arts.dll.to_str().unwrap()).expect("load several.dll");
    (out, m)
}

fn symbol(m: &Module, name: &str) -> *mut core::ffi::c_void {
    m.symbol(format!("mlx_{name}\0").as_bytes()).unwrap()
}

fn plain(m: &Module, name: &str, a: i32, b: i32) -> i32 {
    let f: Plain = unsafe { std::mem::transmute(symbol(m, name)) };
    f(a, b)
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

fn over(m: &Module, name: &str, xs: &[i32], k: i32) -> Result<i32, i32> {
    let f: extern "C" fn(*const i32, i32, i32, *mut i32) -> i32 =
        unsafe { std::mem::transmute(symbol(m, name)) };
    let mut v = -777;
    match f(xs.as_ptr(), xs.len() as i32, k, &mut v) {
        0 => Ok(v),
        status => Err(status),
    }
}

/// **Acceptance A, B, C, D** — one module, because each build costs seconds.
#[test]
fn what_several_results_do() {
    let (_out, m) = build("values", SOURCE);
    let max = i32::MAX;

    // A.
    assert_eq!(plain(&m, "quotient", 17, 5), 3);
    assert_eq!(plain(&m, "remainder", 17, 5), 2);
    assert_eq!(plain(&m, "both", 17, 5), 3002);
    let seven: Vec<i32> = (0..7).map(|k| plain(&m, "all_seven", 3, k)).collect();
    assert_eq!(seven, [3, 75, 1, 4, -15, 0, 300]);
    let seven: Vec<i32> = (0..7).map(|k| plain(&m, "all_seven", -2, k)).collect();
    assert_eq!(seven, [-2, -50, 0, -1, -15, 1, -200]);
    assert_eq!(fallible(&m, "checked_both", 17, 5), Ok(3002));
    assert_eq!(fallible(&m, "checked_both", -1, 5), Err(E_NEGATIVE));
    assert_eq!(fallible(&m, "halved", 35, 5), Ok(3001));
    assert_eq!(fallible(&m, "halved", 36, 5), Err(E_ODD));
    assert_eq!(fallible(&m, "halved", -5, 5), Err(E_NEGATIVE));
    // i = 0..7 by 3: quotients 0+0+0+1+1+1+2, and the rests 1, 2, 1, 2 modulo 2.
    assert_eq!(plain(&m, "collected", 7, 3), 5002);

    // B.
    for (a, b) in [(17, 5), (9, 3), (0, 4), (max, 10), (-3, 2)] {
        let named = fallible(&m, "checked_both", a, b).map(|v| v % 1000);
        if a < 1_000_000 {
            assert_eq!(fallible(&m, "only_rest", a, b), named, "{a}, {b}");
        }
        assert_eq!(
            fallible(&m, "dropped", a, b),
            if a < 0 { Err(E_NEGATIVE) } else { Ok(1) }
        );
    }

    // C. What the module received against what the host is given.
    let before: extern "C" fn(*mut i32, i32, *mut f64) -> i32 =
        unsafe { std::mem::transmute(symbol(&m, "before")) };
    for n in [0, 7, -9, 1000] {
        let (mut hi, mut lo) = (0, 0.0);
        let v = before(&mut hi, n, &mut lo);
        assert_eq!((v, hi, lo), (n * 3, n + 1, n as f64 / 2.0));
        assert_eq!(plain(&m, "before_value", n, 0), v);
        assert_eq!(plain(&m, "before_hi", n, 0), hi);
        assert_eq!(plain(&m, "before_lo", n, 0), (lo * 100.0) as i32);
        assert_eq!(
            plain(&m, "before_twice_removed", n, 0),
            v * 10000 + hi * 100 + lo as i32
        );
    }
    let middle: extern "C" fn(i32, *mut i32, *mut bool, i32, *mut f64) -> i32 =
        unsafe { std::mem::transmute(symbol(&m, "middle")) };
    for (a, b) in [(3, 4), (8, 9), (-1, 5), (max, 1)] {
        let (mut sum, mut big, mut v) = (0, false, 0.0);
        let host = match middle(a, &mut sum, &mut big, b, &mut v) {
            0 => Ok(()),
            status => Err(status),
        };
        assert_eq!(
            fallible(&m, "middle_value", a, b),
            host.map(|()| (v * 100.0) as i32)
        );
        assert_eq!(fallible(&m, "middle_sum", a, b), host.map(|()| sum));
        assert_eq!(fallible(&m, "middle_big", a, b), host.map(|()| big as i32));
        assert_eq!(
            fallible(&m, "middle_twice_removed", a, b),
            host.map(|()| sum)
        );
    }
    assert_eq!(fallible(&m, "middle_sum", -1, 5), Err(E_NEGATIVE));
    assert_eq!(fallible(&m, "middle_sum", max, 1), Err(OVERFLOW));
    assert_eq!(over(&m, "array_last", &[5, 6, 7], 2), Ok(3007));
    assert_eq!(over(&m, "array_last", &[5, 6, 7], 3), Err(OUT_OF_RANGE));

    // D.
    let big: i32 = 3_000_000;
    let wrapped = big.wrapping_mul(1000);
    assert_eq!(plain(&m, "unused_wraps", big, 0), big);
    assert_eq!(plain(&m, "used_wraps", big, 0), wrapped);
    assert_eq!(plain(&m, "unused_out_wraps", big, 0), big);
    for name in ["unused_fails", "unused_fails_try", "unused_out_fails"] {
        assert_eq!(fallible(&m, name, 2, 0), Ok(2), "{name}");
        assert_eq!(fallible(&m, name, big, 0), Err(OVERFLOW), "{name}");
    }
    assert_eq!(fallible(&m, "it_was_infinite", 9, 0), Ok(1));
    assert_eq!(fallible(&m, "unused_f64_does_not_fail", 9, 0), Ok(1));
    assert_eq!(over(&m, "index_first", &[2], 5), Err(OUT_OF_RANGE));
    assert_eq!(over(&m, "overflow_first", &[2], 5), Err(OVERFLOW));
    assert_eq!(over(&m, "index_first", &[2], 0), Err(OVERFLOW));
    assert_eq!(over(&m, "overflow_first", &[1], 5), Err(OUT_OF_RANGE));
    assert_eq!(over(&m, "index_first", &[1], 0), Ok(0));
    assert_eq!(fallible(&m, "mean", max, max), Ok(max));

    let into_array: extern "C" fn(i32, i32, *mut i32, i32, *mut i32) -> i32 =
        unsafe { std::mem::transmute(symbol(&m, "into_array")) };
    let (mut buf, mut needed) = ([-777; 3], -777);
    assert_eq!(
        into_array(-1, 5, buf.as_mut_ptr(), 3, &mut needed),
        E_NEGATIVE
    );
    assert_eq!((buf, needed), ([-777; 3], -777), "a failure writes nothing");
    assert_eq!(into_array(17, 5, buf.as_mut_ptr(), 3, &mut needed), 0);
    assert_eq!((buf, needed), ([3, 2, -777], 2));

    let into_text: extern "C" fn(i32, i32, *mut u8, i32, *mut i32) -> i32 =
        unsafe { std::mem::transmute(symbol(&m, "into_text")) };
    let (mut text, mut needed) = ([b'#'; 8], -777);
    assert_eq!(
        into_text(-1, 5, text.as_mut_ptr(), 8, &mut needed),
        E_NEGATIVE
    );
    assert_eq!((text, needed), ([b'#'; 8], -777));
    assert_eq!(into_text(17, 5, text.as_mut_ptr(), 8, &mut needed), 0);
    assert_eq!((&text[..4], needed), (&b"3/2\0"[..], 4));
}

/// **Acceptance G, one helper per module.** In the module above another function could have
/// asked for the support code too; alone, a missed walk leaves the generated crate without it.
#[test]
fn support_code_used_only_by_a_new_statement_is_emitted() {
    let end = "export fn f(s: string, x: f64, xs: [i32]) -> i32! { let (_, b) = try g(s, x, xs) return b }";
    let sources: Vec<(&str, String)> = [
        ("floor", "(1, floor(x) as i32)"),
        ("compare", "(1, whole(s == \"a\"))"),
        ("span", "(1, whole(byte_slice(s, 0, 1) == \"a\"))"),
        ("byte_len", "(1, byte_len(s))"),
        ("index", "(1, xs[0])"),
    ]
    .into_iter()
    .map(|(tag, ret)| {
        let g = format!(
            "fn whole(b: bool) -> i32 {{ if b {{ return 1 }} return 0 }}\n\
             fn g(s: string, x: f64, xs: [i32]) -> (a: i32, b: i32)! {{ return {ret} }}\n{end}"
        );
        (tag, g)
    })
    .collect();
    std::thread::scope(|s| {
        for (tag, src) in &sources {
            s.spawn(move || {
                let (_out, m) = build(&format!("support_{tag}"), src);
                let f: extern "C" fn(*const u8, f64, *const i32, i32, *mut i32) -> i32 =
                    unsafe { std::mem::transmute(symbol(&m, "f")) };
                let mut v = -777;
                let status = f(c"a".as_ptr().cast(), 1.5, [1].as_ptr(), 1, &mut v);
                assert_eq!((status, v), (0, 1), "{tag}");
            });
        }
    });
}

/// §2.6: the feature brings nothing in and exports nothing.
#[test]
fn several_results_add_no_import_and_no_export() {
    let tables = |tag: &str, src: &str| {
        let out = common::TempOut::new(&format!("several_tables_{tag}"));
        let arts = emit_artifacts(src, "several", &out).expect("emit");
        (
            pe::read_imports(&arts.dll).expect("imports"),
            pe::read_exports(&arts.dll).expect("exports"),
        )
    };
    let with = tables(
        "with",
        "fn g(n: i32) -> (a: i32, b: i32)! { return (n + 1, n) }\n\
         export fn f(n: i32) -> i32! { let (a, _) = try g(n) return a }",
    );
    let without = tables(
        "without",
        "fn g(n: i32) -> i32! { return n + 1 }\n\
         export fn f(n: i32) -> i32! { let a = try g(n) return a }",
    );
    assert!(!with.0.is_empty() && !with.1.is_empty());
    assert_eq!(with, without);
}

/// The example a host links against: its four exports, by name.
#[test]
fn the_cart_example_answers() {
    let out = common::TempOut::new("several_cart");
    let arts = emit_artifacts(include_str!("../../../examples/cart.mls"), "cart", &out)
        .unwrap_or_else(|e| panic!("emit cart: {e}"));
    let m = Module::load(arts.dll.to_str().unwrap()).expect("load cart.dll");
    type Label = extern "C" fn(i32, i32, *mut u8, i32, *mut i32) -> i32;
    type Parts = extern "C" fn(i32, i32, *mut i32, *mut i32) -> i32;
    let total: Fallible = unsafe { std::mem::transmute(m.symbol(b"mlx_cart_total\0").unwrap()) };
    let points: Fallible = unsafe { std::mem::transmute(m.symbol(b"mlx_cart_points\0").unwrap()) };
    let label: Label = unsafe { std::mem::transmute(m.symbol(b"mlx_cart_label\0").unwrap()) };
    let parts: Parts = unsafe { std::mem::transmute(m.symbol(b"mlx_cart_parts\0").unwrap()) };

    for (each, qty, goods, ship, text) in [
        (10_000, 2, 20_000, 3_000, "20,000원 + 배송비 3,000원"),
        (49_999, 1, 49_999, 3_000, "49,999원 + 배송비 3,000원"),
        (25_000, 2, 50_000, 0, "50,000원 (무료배송)"),
    ] {
        let (mut v, mut s, mut needed) = (-7, -7, -7);
        assert_eq!((total(each, qty, &mut v), v), (0, goods + ship));
        assert_eq!((points(each, qty, &mut v), v), (0, goods / 100));
        assert_eq!((parts(each, qty, &mut s, &mut v), v, s), (0, goods, ship));
        let mut buf = [0u8; 64];
        assert_eq!(label(each, qty, buf.as_mut_ptr(), 64, &mut needed), 0);
        assert_eq!(needed as usize, text.len() + 1);
        assert_eq!(&buf[..text.len()], text.as_bytes());
    }
    let mut v = -7;
    assert_eq!((total(10_000, 0, &mut v), v), (1, -7));
    assert_eq!((points(10_000, 0, &mut v), v), (1, -7));
}
