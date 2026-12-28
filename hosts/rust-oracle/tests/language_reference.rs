//! `docs/LANGUAGE.md`'s examples, values and rules, compiled and called (E2).
//!
//! **Why this file exists.** Two authors who had never seen the language wrote 24 business
//! rules from `LANGUAGE.md` alone (2026-12-25). One of them copied the document's
//! `result <n>` literally, angle brackets included, and the module did not parse. Both listed
//! rules the document never stated: which way `/` rounds, whether `as` binds tighter than `+`,
//! whether `byte_slice`'s third argument is included. The document that states them is only
//! worth having while it is true, so this test reads the code blocks and the value table out of
//! the document and runs them, instead of holding a second copy.
#![cfg(windows)]

use ml_oracle::Module;
use mlc::emit::emit_artifacts;

mod common;

/// Everything the document says the language has: all of it but the last section, the gaps.
fn section() -> String {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/LANGUAGE.md");
    let doc = std::fs::read_to_string(path)
        .expect("docs/LANGUAGE.md")
        .replace("\r\n", "\n");
    let gaps = doc.find("\n## 아직 아님").expect("the section of gaps");
    doc[..gaps].to_string()
}

fn load(tag: &str, src: &str) -> (common::TempOut, Module) {
    let out = common::TempOut::new(tag);
    let arts = emit_artifacts(src, "langref", &out).unwrap_or_else(|e| panic!("{e}\n{src}"));
    let m = Module::load(arts.dll.to_str().unwrap()).unwrap_or_else(|e| panic!("load: {e}"));
    (out, m)
}

/// The complete modules the document shows, each found by a function only it has.
const EXAMPLES: [&str; 14] = [
    "safe_div",
    "check_qty",
    "order_parts",
    "shipping(goods",
    "months_to_pay",
    "clock",
    "left_after",
    "running",
    "check_hours",
    "stops",
    "last_days",
    "standing",
    "placed",
    "window_sums",
];

fn blocks() -> Vec<String> {
    let block = |b: &str| b.split("```").next().expect("a closing fence").to_string();
    section().split("```mls\n").skip(1).map(block).collect()
}

fn example(function: &str) -> String {
    let found: Vec<String> = blocks()
        .into_iter()
        .filter(|b| b.contains(&format!("fn {function}")))
        .collect();
    assert_eq!(found.len(), 1, "one ```mls block declares `fn {function}`");
    found[0].clone()
}

/// A block no test calls would be an example nobody checked.
#[test]
fn every_example_of_the_document_is_one_a_test_calls() {
    assert_eq!(blocks().len(), EXAMPLES.len());
    for function in EXAMPLES {
        example(function);
    }
}

/// The first module of the document, and what the text under it says of `!`.
#[test]
fn the_documented_first_module_compiles_and_answers() {
    let (_out, m) = load("langref_first", &example("safe_div"));
    let discount: extern "C" fn(f64, bool) -> f64 =
        unsafe { std::mem::transmute(m.symbol(b"mlx_discount\0").unwrap()) };
    assert_eq!(discount(100.0, true), 90.0);
    assert_eq!(discount(100.0, false), 100.0);
    let safe_div: unsafe extern "C" fn(f64, f64, *mut f64) -> i32 =
        unsafe { std::mem::transmute(m.symbol(b"mlx_safe_div\0").unwrap()) };
    let mut out = 7.0;
    assert_eq!((unsafe { safe_div(1.0, 0.0, &mut out) }, out), (1, 7.0));
    assert_eq!((unsafe { safe_div(1.0, 4.0, &mut out) }, out), (0, 0.25));
}

/// The module that chooses with `if`, and what the bullets under it say.
#[test]
fn the_documented_choices_compile_and_answer() {
    let example = &example("shipping(goods");
    let (_out, m) = load("langref_choices", example);
    let shipping = |goods: i32, coupon: &core::ffi::CStr, island: bool| {
        let f: unsafe extern "C" fn(i32, *const core::ffi::c_char, bool) -> i32 =
            unsafe { std::mem::transmute(m.symbol(b"mlx_shipping\0").unwrap()) };
        unsafe { f(goods, coupon.as_ptr(), island) }
    };
    assert_eq!(shipping(49_999, c"", false), 3000);
    assert_eq!(shipping(50_000, c"", false), 0);
    assert_eq!(shipping(1, c"FREESHIP", true), 4000);
    assert_eq!(shipping(1, c"", true), 7000);
    let pieces = |n: i32| {
        let f: unsafe extern "C" fn(i32, *mut u8, i32, *mut i32) -> i32 =
            unsafe { std::mem::transmute(m.symbol(b"mlx_pieces\0").unwrap()) };
        let (mut buf, mut needed) = ([0; 32], 0);
        match unsafe { f(n, buf.as_mut_ptr(), 32, &mut needed) } {
            0 => Ok(String::from_utf8(buf[..needed as usize - 1].to_vec()).unwrap()),
            failed => Err(failed),
        }
    };
    assert_eq!(pieces(-1), Err(1));
    assert_eq!(pieces(0).as_deref(), Ok("none"));
    assert_eq!(pieces(1).as_deref(), Ok("1 piece"));
    assert_eq!(pieces(2).as_deref(), Ok("2 pieces"));
    let cut = |price: i32, percent: i32| {
        let f: unsafe extern "C" fn(i32, i32, *mut i32) -> i32 =
            unsafe { std::mem::transmute(m.symbol(b"mlx_cut\0").unwrap()) };
        let mut v = 0;
        assert_eq!(unsafe { f(price, percent, &mut v) }, 0);
        v
    };
    assert_eq!(cut(30_000, 10), 3000);
    assert_eq!(cut(300_000, 10), 20_000);
    assert_eq!(cut(2_000_000_000, 90), 20_000, "exact inside");
    assert_eq!(cut(-5, 100), 0);

    let helpers = "error E = 1\n\
                   fn g(n: i32) -> i32! { if n < 0 { fail E } return n }\n\
                   fn t(n: i32) -> string { return n as string }\n";
    let with = |f: &str| mlc::compile_to_ir(&format!("{helpers}export fn {f}"));
    for allowed in [
        "f(n: i32, out k: i32) -> i32! { if n > 0 { k = 1 } else if n < 0 { fail E } else { k = 2 } return k_of(n) }\n\
         fn k_of(n: i32) -> i32 { return n }",
        "f(n: i32) -> i32! { let mut x = 0 if n > 0 { x = try g(n) } else { x = 1 } return x }",
        "f(n: i32) -> string! { if n > 0 { return t(n) } else { return \"-\" } }",
        "f(xs: [i32], i: i32) -> i32! { return if i < len(xs) { xs[i] } else { 0 } }",
        "f(xs: [i32], n: i32) -> i32! { return xs[if n > 0 { 1 } else { 0 }] }",
        "f(n: i32) -> bool { return if n > 0 { n } else { 0 - n } > 5 }",
        "f(n: i32) -> i32! { return n * (if n > 0 { 90 } else { 100 }) / 100 }",
        "f(x: f64) -> f64 { return max(min(x, 1.0), 0.0) }",
        "f(a: i32, b: i32) -> i32 { let min = 3 return min(min(a, b), min) }",
        "f(a: i32, b: i32) -> i32 { return max(a, b, 0) }\n\
         fn max(a: i32, b: i32, c: i32) -> i32 { return a + b + c }",
        // What the gap block gives for `abs`.
        "f(x: i32) -> i32! { return max(x, 0 - x) }",
    ] {
        with(allowed).unwrap_or_else(|e| panic!("LANGUAGE.md allows this: {e}\n{allowed}"));
    }
    for refused in [
        "f(n: i32) -> i32 { if n > 0 return 1 else return 2 }",
        "f(n: i32) -> i32 { if n > 0 { return 1 } else { return 2 } return 3 }",
        "f(n: i32) -> i32 { return if n > 0 { 1 } }",
        "f(n: i32) -> i32 { return if n > 0 { let x = 1 x } else { 2 } }",
        "f(n: i32) -> f64 { return if n > 0 { 1 } else { 2.0 } }",
        "f(n: i32) -> i32! { return if n > 0 { try g(n) } else { 1 } }",
        "f(xs: [i32], ys: [i32]) -> [i32]! { return if len(xs) > 0 { xs } else { ys } }",
        "f(n: i32) -> string! { return if n > 0 { n as string } else { \"-\" } }",
        "f(n: i32) -> string! { return if n > 0 { t(n) } else { \"-\" } }",
        "f(n: i32) -> i32 { return min(n, 1, 2) }",
        "f(n: i32) -> f64 { return max(n, 2.0) }",
        "floor(n: f64) -> f64 { return n }",
        "f(n: i32) -> i32 { return n > 0 ? 1 : 2 }",
        "f(n: i32) -> i32 { if n > 0 { return 1 } elif n < 0 { return 2 } return 3 }",
    ] {
        assert!(
            with(refused).is_err(),
            "LANGUAGE.md refuses this: {refused}"
        );
    }
}

/// The module with `break`, and what the bullets under it say.
#[test]
fn the_documented_breaks_compile_and_answer() {
    let example = &example("months_to_pay");
    let (_out, m) = load("langref_breaks", example);
    let months = |debt: i32, payment: i32| {
        let f: unsafe extern "C" fn(i32, i32, *mut i32) -> i32 =
            unsafe { std::mem::transmute(m.symbol(b"mlx_months_to_pay\0").unwrap()) };
        let mut v = 0;
        assert_eq!(unsafe { f(debt, payment, &mut v) }, 0);
        v
    };
    assert_eq!(months(0, 10), 0);
    assert_eq!(months(1000, 1000), 2, "1010 is owed after the first month");
    assert_eq!(months(1000, 500), 3);
    assert_eq!(months(1000, 10), -1, "it only pays the interest");
    let loaded = |weights: &[i32], limit: i32| {
        let f: unsafe extern "C" fn(*const i32, i32, i32, *mut i32) -> i32 =
            unsafe { std::mem::transmute(m.symbol(b"mlx_loaded\0").unwrap()) };
        let mut v = 0;
        let st = unsafe { f(weights.as_ptr(), weights.len() as i32, limit, &mut v) };
        assert_eq!(st, 0);
        v
    };
    assert_eq!(loaded(&[4, 5, 6, 1], 10), 2, "not the 1 behind the 6");
    assert_eq!(loaded(&[4, 5], 10), 2);
    assert_eq!(loaded(&[11], 10), 0);

    for allowed in [
        "f(n: i32) -> i32 { for i in 0..n { while true { break } if i > 3 { break } } return n }",
        "f(n: i32) -> i32! { let mut at_most = 0 for i in 0..n { at_most = i if i * i > n { break } } return at_most }",
        "f(n: i32) -> i32 { for i in 0..n { if i > 3 { let k = i } } return n }",
    ] {
        mlc::compile_to_ir(&format!("export fn {allowed}"))
            .unwrap_or_else(|e| panic!("LANGUAGE.md allows this: {e}\n{allowed}"));
    }
    for refused in [
        "f(n: i32) -> i32 { break return n }",
        "f(n: i32) -> i32 { for i in 0..n { break let k = i } return n }",
        "f(n: i32) -> i32 { for i in 0..n { for j in 0..n { break 2 } } return n }",
        "f(n: i32) -> i32 { while true { if n > 0 { break } else { return 1 } } }",
        "f(n: i32) -> i32 { for i in 0..n { if i > 3 { break } } return i }",
        "f(n: i32, out k: i32) -> i32 { while true { k = 1 break } return n }",
        "f(n: i32) -> i32 { for i in 0..n { if i > 3 { continue } } return n }",
    ] {
        assert!(
            mlc::compile_to_ir(&format!("export fn {refused}")).is_err(),
            "LANGUAGE.md refuses this: {refused}"
        );
    }
}

/// The document's one complete array-returning function answers what its own rules say.
#[test]
fn the_documented_array_example_compiles_and_answers() {
    let (_out, m) = load("langref_example", &example("window_sums"));

    type WindowSums = unsafe extern "C" fn(*const i32, i32, i32, *mut i32, i32, *mut i32) -> i32;
    let f: WindowSums = unsafe { std::mem::transmute(m.symbol(b"mlx_window_sums\0").unwrap()) };
    let xs = [1, 2, 3, 4];
    let mut buf = [-1; 4];
    let mut needed = -1;
    let st = unsafe { f(xs.as_ptr(), 4, 2, buf.as_mut_ptr(), 4, &mut needed) };
    assert_eq!((st, needed), (0, 3));
    assert_eq!(buf, [3, 5, 7, -1]);
    let st = unsafe { f(xs.as_ptr(), 4, 5, buf.as_mut_ptr(), 4, &mut needed) };
    assert_eq!(st, 1, "a window longer than the list is the declared error");
}

/// The module with lists, and what the bullets under it say.
#[test]
fn the_documented_lists_compile_and_answer() {
    let example = &example("left_after");
    let (_out, m) = load("langref_lists", example);
    type Left = unsafe extern "C" fn(
        *const i32,
        i32,
        *const i32,
        i32,
        *const i32,
        i32,
        *mut i32,
        i32,
        *mut i32,
    ) -> i32;
    let left: Left = unsafe { std::mem::transmute(m.symbol(b"mlx_left_after\0").unwrap()) };
    let left_after = |items: &[i32], wanted: &[i32]| {
        let stock = [5, 1, 2];
        let (mut buf, mut needed) = ([-1; 4], -1);
        let status = unsafe {
            left(
                stock.as_ptr(),
                3,
                items.as_ptr(),
                items.len() as i32,
                wanted.as_ptr(),
                wanted.len() as i32,
                buf.as_mut_ptr(),
                4,
                &mut needed,
            )
        };
        assert_eq!(stock, [5, 1, 2], "the host's array is only read");
        (status, needed, buf)
    };
    assert_eq!(left_after(&[0, 2, 0], &[2, 2, 3]), (0, 3, [0, 1, 0, -1]));
    assert_eq!(left_after(&[1, 1], &[1, 1]), (2, -1, [-1; 4]));
    assert_eq!(left_after(&[3], &[1]).0, 1);

    type Kinds = unsafe extern "C" fn(*const i32, i32, i32, *mut i32) -> i32;
    let kinds: Kinds = unsafe { std::mem::transmute(m.symbol(b"mlx_different_items\0").unwrap()) };
    let different = |items: &[i32], n: i32| {
        let mut v = -7;
        let status = unsafe { kinds(items.as_ptr(), items.len() as i32, n, &mut v) };
        (status, v)
    };
    assert_eq!(different(&[2, 0, 2, 2], 3), (0, 2));
    assert_eq!(
        different(&[], -1),
        (0, 0),
        "a negative length is an empty list"
    );
    assert_eq!(different(&[0], -1), (1, -7));

    let with = |function: &str| mlc::compile_to_ir(&format!("{example}\n{function}"));
    for allowed in [
        "export fn f(xs: [i32]) -> i32! { let mut ys = xs ys[0] = 1 ys = xs return ys[0] }",
        "fn check(n: i32)! { let xs = [1.5; n] if xs[0] > 1.0 { return } }",
        "fn first(xs: [i32]) -> i32! { return xs[0] }\n\
         export fn f(n: i32) -> i32! { let xs = [n; 1] return try first(xs) }",
    ] {
        with(allowed).unwrap_or_else(|e| panic!("LANGUAGE.md allows this: {e}\n{allowed}"));
    }
    for refused in [
        "export fn f(n: i32) -> i32! { let xs = [1, 2, 3] return n }",
        "export fn f(n: i32) -> i32! { return len([0; n]) }",
        "export fn f(n: i32) -> i32! { let xs = [0; n] xs[0] = 1 return n }",
        "export fn f(xs: [i32]) -> i32! { xs[0] = 1 return 0 }",
        "export fn f(n: i32) -> i32 { let xs = [0; n] return n }",
        "export fn f(xs: [i32]) -> i32 { let ys = xs return 0 }",
    ] {
        assert!(
            with(refused).is_err(),
            "LANGUAGE.md refuses this: {refused}"
        );
    }
}

/// The module whose functions return lists, and what the bullets under it say.
#[test]
fn the_documented_returned_lists_compile_and_answer() {
    let example = &example("running");
    let (_out, m) = load("langref_returned", example);
    type Balances = unsafe extern "C" fn(*const i32, i32, *mut i32, i32, *mut i32) -> i32;
    type Lowest = unsafe extern "C" fn(*const i32, i32, *mut i32) -> i32;
    let balances: Balances = unsafe { std::mem::transmute(m.symbol(b"mlx_balances\0").unwrap()) };
    let lowest: Lowest = unsafe { std::mem::transmute(m.symbol(b"mlx_lowest_balance\0").unwrap()) };
    let values = [3, -9, 2, 9];
    let (mut buf, mut needed) = ([-1; 5], -1);
    let status = unsafe { balances(values.as_ptr(), 4, buf.as_mut_ptr(), 5, &mut needed) };
    assert_eq!((status, needed, buf), (0, 4, [3, -6, -4, 5, -1]));
    let mut v = -7;
    let status = unsafe { lowest(values.as_ptr(), 4, &mut v) };
    assert_eq!((status, v), (0, -6));

    let with = |function: &str| mlc::compile_to_ir(&format!("{example}\n{function}"));
    for allowed in [
        "export fn f(xs: [i32]) -> [i32]! { let mut ys = try running(xs) ys[0] = 1 \
         ys = try running(ys) return ys }",
        "export fn f(xs: [i32]) -> [i32]! { return xs }",
        "export fn f(xs: [i32]) -> i32! { let ys = try balances(xs) return len(ys) }",
        "fn counted(n: i32) -> [i32]! { result n }\n\
         export fn f(n: i32) -> i32! { let ys = try counted(n) return len(ys) }",
        "export fn f(n: i32) -> [i32]! { return [0; 0] }",
        "export fn f(xs: [i32]) -> [i32]! { return xs[0..0] }",
        "export fn f(n: i32) -> [f64]! { let ys = [0.5; n] return ys }",
        "export fn f(n: i32) -> [bool]! { let ys = [true; n] return ys }",
    ] {
        with(allowed).unwrap_or_else(|e| panic!("LANGUAGE.md allows this: {e}\n{allowed}"));
    }
    for refused in [
        "export fn f(xs: [i32]) -> [i32] { return xs }",
        "fn f(xs: [i32]) -> [i32] { return xs }",
        "export fn f(xs: [i32]) -> i32! { return len(try running(xs)) }",
        "export fn f(xs: [i32]) -> i32! { return (try running(xs))[0] }",
        "export fn f(xs: [i32]) -> [i32]! { return try running(try running(xs)) }",
        "export fn f(xs: [i32]) -> i32! { let ys = try running(xs) ys[0] = 1 return 0 }",
        "export fn f(s: string) -> [string]! { result 1 }",
        "export fn f(xs: [i32]) -> [i32]! { if len(xs) == 0 { return xs } result 1 }",
        "export fn f(xs: [i32]) -> [i32]! { result 1 return xs }",
        "export fn f(n: i32) -> [i32]! { let out = [0; n] return out }",
        "export fn f(n: i32) -> [i32]! { let result = [0; n] return result }",
    ] {
        assert!(
            with(refused).is_err(),
            "LANGUAGE.md refuses this: {refused}"
        );
    }
}

/// The module that adds to a list, and what the bullets under it say.
#[test]
fn the_documented_pushes_compile_and_answer() {
    let example = &example("stops");
    let more = "
export fn before(n: i32) -> [i32]! {
  let mut xs = [7; n]
  push(xs, len(xs))
  push(xs, xs[len(xs) - 1] + 1)
  return xs
}
export fn asks_once(n: i32) -> [i32]! {
  let mut xs = [1; n]
  for i in 0..len(xs) { push(xs, 2) }
  return xs
}
export fn asks_again(n: i32) -> [i32]! {
  let mut xs = [1; 1]
  let mut i = 0
  while i < len(xs) { if len(xs) < n { push(xs, i) } i = i + 1 }
  push(xs, i)
  return xs
}";
    let (_out, m) = load("langref_push", &format!("{example}{more}"));
    type Stops = unsafe extern "C" fn(*const i32, i32, i32, i32, *mut i32, i32, *mut i32) -> i32;
    let stops: Stops = unsafe { std::mem::transmute(m.symbol(b"mlx_stops\0").unwrap()) };
    let at = |distance: i32, reach: i32| {
        let stations = [100, 180, 350];
        let (mut buf, mut needed) = ([-1; 4], -1);
        let status = unsafe {
            stops(
                stations.as_ptr(),
                3,
                distance,
                reach,
                buf.as_mut_ptr(),
                4,
                &mut needed,
            )
        };
        (status, needed, buf)
    };
    assert_eq!(at(500, 200), (0, 2, [1, 2, -1, -1]));
    assert_eq!(at(200, 200), (0, 0, [-1; 4]));
    assert_eq!(at(500, 160), (1, -1, [-1; 4]));

    type Given = unsafe extern "C" fn(i32, *mut i32, i32, *mut i32) -> i32;
    let given = |name: &[u8], n: i32| {
        let f: Given = unsafe { std::mem::transmute(m.symbol(name).unwrap()) };
        let (mut buf, mut needed) = ([-1; 9], -1);
        assert_eq!(unsafe { f(n, buf.as_mut_ptr(), 9, &mut needed) }, 0);
        buf[..needed as usize].to_vec()
    };
    assert_eq!(given(b"mlx_before\0", 2), [7, 7, 2, 3]);
    assert_eq!(given(b"mlx_asks_once\0", 3), [1, 1, 1, 2, 2, 2]);
    assert_eq!(given(b"mlx_asks_again\0", 4), [1, 0, 1, 2, 4]);

    let with = |function: &str| mlc::compile_to_ir(&format!("{example}\n{function}"));
    for allowed in [
        "export fn f(n: f64) -> f64! { let mut a = [0.0; 0] push(a, n) return a[0] }",
        "export fn f(n: i32) -> i32! { let mut a = [false; 0] push(a, n > 1) return len(a) }",
        "export fn f(n: i32) -> i32! { let mut a = [0; 3] push(a, n) return len(a) }",
        "export fn f(xs: [i32]) -> [i32]! { let mut a = xs push(a, 1) return a }",
        "export fn f(xs: [i32]) -> [i32]! { let mut a = try stops(xs, 1, 1) push(a, 1) return a }",
    ] {
        with(allowed).unwrap_or_else(|e| panic!("LANGUAGE.md allows this: {e}\n{allowed}"));
    }
    let own = "fn push(a: i32, b: i32) -> i32 { return a - b }
export fn f(n: i32) -> i32 { return push(n, 1) }";
    mlc::compile_to_ir(own).unwrap_or_else(|e| panic!("LANGUAGE.md allows this: {e}"));
    for refused in [
        "export fn f(n: i32) -> i32! { let mut xs = [0; 0] try push(xs, n) return n }",
        "export fn f(n: i32) -> i32! { let mut xs = [0; 0] let k = push(xs, n) return n }",
        "export fn f(n: i32) -> i32! { let mut xs = [0; 0] xs.push(n) return n }",
        "export fn f(n: i32) -> i32! { let mut xs = [0; 0] xs = xs + [n] return n }",
        "export fn f(n: i32) -> i32! { let xs = [0; 0] push(xs, n) return n }",
        "export fn f(xs: [i32]) -> i32! { push(xs, 1) return 0 }",
    ] {
        assert!(
            with(refused).is_err(),
            "LANGUAGE.md refuses this: {refused}"
        );
    }
}

/// The module that takes parts of arrays, and what the bullets under it say.
#[test]
fn the_documented_parts_compile_and_answer() {
    let example = &example("last_days");
    let more = "
export fn mine(xs: [i32], n: i32) -> [i32]! {
  let mut ys = xs
  ys = ys[1..len(ys)]
  let zs = ys[0..n]
  ys[0] = 99
  return zs
}
export fn ends(xs: [i32], n: i32) -> [i32]! { return xs[xs[n]..n + 2147483647] }
export fn guarded(xs: [i32], n: i32) -> [i32]! { return xs[0..min(n, len(xs))] }";
    let (_out, m) = load("langref_part", &format!("{example}{more}"));
    type Part = unsafe extern "C" fn(*const i32, i32, i32, *mut i32, i32, *mut i32) -> i32;
    let part = |name: &[u8], n: i32| {
        let f: Part = unsafe { std::mem::transmute(m.symbol(name).unwrap()) };
        let xs = [4, 5, 6, 7];
        let (mut buf, mut needed) = ([-1; 6], -1);
        match unsafe { f(xs.as_ptr(), 4, n, buf.as_mut_ptr(), 6, &mut needed) } {
            0 => Ok(buf[..needed as usize].to_vec()),
            status => Err(status),
        }
    };
    let last_days = b"mlx_last_days\0";
    assert_eq!(part(last_days, 2), Ok(vec![6, 7]));
    assert_eq!(part(last_days, 9), Ok(vec![4, 5, 6, 7]));
    assert_eq!(part(last_days, 0), Ok(vec![]));
    assert_eq!(part(last_days, -1), Err(1));
    assert_eq!(part(b"mlx_mine\0", 2), Ok(vec![5, 6]));
    // Not as many as there are.
    assert_eq!(part(b"mlx_mine\0", 4), Err(-2));
    assert_eq!(part(b"mlx_mine\0", -1), Err(-2));
    // The start is computed first, and then the end.
    assert_eq!(part(b"mlx_ends\0", 4), Err(-2));
    assert_eq!(part(b"mlx_ends\0", 1), Err(-3));
    assert_eq!(part(b"mlx_guarded\0", 9), Ok(vec![4, 5, 6, 7]));

    let ends: unsafe extern "C" fn(*const i32, i32, *mut i32) -> i32 =
        unsafe { std::mem::transmute(m.symbol(b"mlx_without_ends\0").unwrap()) };
    let without_ends = |scores: &[i32]| {
        let mut v = -7;
        let status = unsafe { ends(scores.as_ptr(), scores.len() as i32, &mut v) };
        (status, v)
    };
    assert_eq!(without_ends(&[100, 4, 6, 0]), (0, 5));
    assert_eq!(without_ends(&[1, 2]), (2, -7));

    let body = |stmts: &str| {
        mlc::compile_to_ir(&format!(
            "fn sum(xs: [i32]) -> i32! {{ return xs[0] }}\n\
             export fn f(xs: [i32], s: string, n: i32) -> [i32]! {{ {stmts} }}"
        ))
    };
    for allowed in [
        "return xs[n..n]",
        "let ys = xs[0..n] return ys",
        "let mut ys = xs[0..n] push(ys, 1) return ys",
        "let mut ys = xs ys = ys[1..len(ys)] return ys",
        "let ys = xs[0..n] let k = try sum(ys) return ys[0..len(ys)]",
        "if byte_slice(s, 0, 3) == \"abc\" { return xs[1..2] } return xs",
    ] {
        body(allowed).unwrap_or_else(|e| panic!("LANGUAGE.md allows this: {e}\n{allowed}"));
    }
    for refused in [
        "let k = try sum(xs[0..n]) return xs",
        "let k = len(xs[0..n]) return xs",
        "return xs[..n]",
        "return xs[n..]",
        "return xs[0..=n]",
        "return xs[-1..n]",
        "return xs[2..1]",
        "let mut ys = xs ys[0..n] = 1 return ys",
        "if s[0..3] == \"abc\" { return xs } return xs",
    ] {
        assert!(
            body(refused).is_err(),
            "LANGUAGE.md refuses this: {refused}"
        );
    }
    let unmarked = "export fn f(xs: [i32]) -> i32 { let ys = xs[0..1] return len(ys) }";
    assert!(mlc::compile_to_ir(unmarked).is_err());
    let marked = unmarked.replace("-> i32", "-> i32!");
    mlc::compile_to_ir(&marked).unwrap_or_else(|e| panic!("{e}\n{marked}"));
}

/// The module that puts positions in order, and what the bullets under it say.
#[test]
fn the_documented_positions_compile_and_answer() {
    let example = &example("standing");
    let more = "
export fn numbers_first(points: [i32], differences: [i32]) -> [i32]! {
  let mut xs = [0.0; 0]
  for i in 0..len(points) { push(xs, points[i] as f64 / differences[i] as f64) }
  return positions_asc(xs)
}
export fn unequal(points: [i32], differences: [i32]) -> [i32]! {
  return positions_asc(points, differences)
}
export fn queue(urgency: [i32], arrived: [i32]) -> [i32]! {
  let mut rank = [0; len(urgency)]
  for i in 0..len(rank) { rank[i] = 5 - urgency[i] }
  return positions_asc(rank, arrived)
}
export fn best_paid(pay: [i32], minutes: [i32]) -> [i32]! {
  let mut rate = [0.0; len(pay)]
  for i in 0..len(rate) { rate[i] = pay[i] as f64 / minutes[i] as f64 }
  return positions_desc(rate)
}
export fn best_paid_first_short(pay: [i32], minutes: [i32]) -> [i32]! {
  let mut rate = [0.0; len(pay)]
  for i in 0..len(rate) { rate[i] = 0.0 - pay[i] as f64 / minutes[i] as f64 }
  return positions_asc(rate, minutes)
}";
    let (_out, m) = load("langref_positions", &format!("{example}{more}"));
    type Two =
        unsafe extern "C" fn(*const i32, i32, *const i32, i32, *mut i32, i32, *mut i32) -> i32;
    let two = |name: &[u8], a: &[i32], b: &[i32]| {
        let f: Two = unsafe { std::mem::transmute(m.symbol(name).unwrap()) };
        let (mut buf, mut needed) = ([-1; 8], -1);
        let (la, lb) = (a.len() as i32, b.len() as i32);
        let to = buf.as_mut_ptr();
        match unsafe { f(a.as_ptr(), la, b.as_ptr(), lb, to, 8, &mut needed) } {
            0 => Ok(buf[..needed as usize].to_vec()),
            status => Err(status),
        }
    };
    // Points, then the difference, then the lower number.
    assert_eq!(
        two(b"mlx_standing\0", &[6, 9, 6, 6, 9], &[1, -2, 4, 4, 3]),
        Ok(vec![4, 1, 2, 3, 0])
    );
    assert_eq!(two(b"mlx_standing\0", &[6], &[]), Err(1));
    assert_eq!(two(b"mlx_unequal\0", &[6], &[]), Err(-2));
    // 0 / 0 is no number and comes last; 0 / -1 and 0 / 1 are the two zeros.
    assert_eq!(
        two(b"mlx_numbers_first\0", &[0, 0, 5, 0, -5], &[0, 1, 1, -1, 1]),
        Ok(vec![4, 1, 3, 2, 0])
    );
    // The most urgent first and then the earliest: one key is turned around.
    assert_eq!(
        two(b"mlx_queue\0", &[3, 5, 3, 5, 1], &[20, 40, 10, 30, 0]),
        Ok(vec![3, 1, 2, 0, 4])
    );
    // Two neighbouring fractions at the documented limit, and one ratio written three ways.
    let (pay, minutes) = (
        [9_999_998, 1, 9_999_999, 3, 3_333_333],
        [9_999_999, 3, 10_000_000, 9, 9_999_999],
    );
    assert_eq!(
        two(b"mlx_best_paid\0", &pay, &minutes),
        Ok(vec![2, 0, 1, 3, 4])
    );
    // A list of f64 decides here, and a list of i32 where it is equal.
    assert_eq!(
        two(
            b"mlx_best_paid_first_short\0",
            &[3, 1, 9, 3_333_333],
            &[9, 3, 9, 9_999_999]
        ),
        Ok(vec![2, 1, 0, 3])
    );
    type Days = unsafe extern "C" fn(*const i32, i32, i32, *mut i32, i32, *mut i32) -> i32;
    let days: Days = unsafe { std::mem::transmute(m.symbol(b"mlx_best_days\0").unwrap()) };
    let sales = [30, 50, 10, 50];
    for (count, want) in [(3, &[1, 3, 0][..]), (0, &[]), (9, &[1, 3, 0, 2])] {
        let (mut buf, mut needed) = ([-1; 8], -1);
        let status = unsafe { days(sales.as_ptr(), 4, count, buf.as_mut_ptr(), 8, &mut needed) };
        assert_eq!((status, &buf[..needed as usize]), (0, want), "{count}");
    }
    type Middle = unsafe extern "C" fn(*const i32, i32, *mut i32) -> i32;
    let middle: Middle = unsafe { std::mem::transmute(m.symbol(b"mlx_middle\0").unwrap()) };
    let mut v = -7;
    let status = unsafe { middle([70, 10, 40].as_ptr(), 3, &mut v) };
    assert_eq!((status, v), (0, 40));

    let body = |stmts: &str| {
        mlc::compile_to_ir(&format!(
            "fn sum(xs: [i32]) -> i32! {{ return xs[0] }}\n\
             export fn f(xs: [i32], fs: [f64], late: [bool], n: i32) -> [i32]! {{ {stmts} }}"
        ))
    };
    for allowed in [
        "return positions_asc(fs, xs, xs)",
        "let mut ys = xs ys = positions_desc(ys) push(ys, 1) return ys",
        "let ys = positions_desc(xs) let k = try sum(ys) return ys[0..k]",
    ] {
        body(allowed).unwrap_or_else(|e| panic!("LANGUAGE.md allows this: {e}\n{allowed}"));
    }
    for refused in [
        "return positions_desc(late)",
        "return positions_desc(xs[0..n])",
        "return positions_desc(xs)[0..n]",
        "return try positions_desc(xs)",
        "let k = try sum(positions_desc(xs)) return xs",
        "let k = len(positions_desc(xs)) return xs",
        "let mut ys = xs sort(ys) return ys",
    ] {
        assert!(
            body(refused).is_err(),
            "LANGUAGE.md refuses this: {refused}"
        );
    }
    let unmarked = "export fn f(xs: [i32]) -> i32 { let ys = positions_asc(xs) return 0 }";
    assert!(mlc::compile_to_ir(unmarked).is_err());
    mlc::compile_to_ir(
        "fn positions_asc(n: i32) -> i32 { return n }\n\
         export fn f(n: i32) -> i32 { return positions_asc(n) }",
    )
    .expect("the module's own function");
}

/// The module with functions that only check, and what the bullets under it say.
#[test]
fn the_documented_checks_compile_and_answer() {
    let example = &example("check_qty");
    let (_out, m) = load("langref_checks", example);
    let total = |price: i32, qty: i32, coupon: &core::ffi::CStr| {
        let f: unsafe extern "C" fn(i32, i32, *const core::ffi::c_char, *mut i32) -> i32 =
            unsafe { std::mem::transmute(m.symbol(b"mlx_total\0").unwrap()) };
        let mut v = -7;
        let status = unsafe { f(price, qty, coupon.as_ptr(), &mut v) };
        (status, v)
    };
    assert_eq!(total(1200, 3, c""), (0, 3600));
    assert_eq!(total(1200, 3, c"WELCOME10"), (0, 3600));
    assert_eq!(total(1200, 0, c"WELCOME10"), (1, -7));
    assert_eq!(total(1200, 3, c"nope"), (2, -7));

    let with = |function: &str| mlc::compile_to_ir(&format!("{example}\n{function}"));
    for allowed in [
        "fn both(qty: i32, coupon: string)! { try check_qty(qty) try check_coupon(coupon) }",
        "export fn f(xs: [i32]) -> i32! { for i in 0..len(xs) { try check_qty(xs[i]) } return 0 }",
        "fn price(n: i32) -> i32! { try check_qty(n) return n }\n\
         export fn f(n: i32) -> i32! { let fee = try price(n) return fee }",
        "export fn valid(n: i32) -> bool! { try check_qty(n) return true }",
    ] {
        with(allowed).unwrap_or_else(|e| panic!("LANGUAGE.md allows this: {e}\n{allowed}"));
    }
    for refused in [
        "export fn f(n: i32) -> i32! { let ok = try check_qty(n) return n }",
        "export fn f(n: i32) -> i32! { if try check_qty(n) { return n } return 0 }",
        "export fn f(n: i32) -> i32! { return try check_qty(n) }",
        "export fn f(n: i32) -> i32! { check_qty(n) return n }",
        "export fn f(n: i32) -> i32 { try check_qty(n) return n }",
        "fn price(n: i32) -> i32! { try check_qty(n) return n }\n\
         export fn f(n: i32) -> i32! { try price(n) return n }",
        "fn check(n: i32) { }",
        "fn check(n: i32)! { return true }",
        "export fn check(n: i32)! { try check_qty(n) }",
    ] {
        assert!(
            with(refused).is_err(),
            "LANGUAGE.md refuses this: {refused}"
        );
    }
}

/// The module with several results, and what the bullets under it say.
#[test]
fn the_documented_several_results_compile_and_answer() {
    let example = &example("order_parts");
    let (_out, m) = load("langref_several", example);
    let call = |name: &str, prices: &[i32], island: bool| {
        let f: unsafe extern "C" fn(*const i32, i32, bool, *mut i32) -> i32 =
            unsafe { std::mem::transmute(m.symbol(format!("mlx_{name}\0").as_bytes()).unwrap()) };
        let mut v = -7;
        let status = unsafe { f(prices.as_ptr(), prices.len() as i32, island, &mut v) };
        (status, v)
    };
    assert_eq!(call("total", &[1000, 200], true), (0, 4200));
    assert_eq!(call("shipping", &[1000, 200], true), (0, 3000));
    assert_eq!(call("points", &[1000, 200], true), (0, 12));
    assert_eq!(call("total", &[], true), (1, -7));
    // `shipping` does not use the goods, and their overflow is its failure all the same.
    assert_eq!(call("shipping", &[i32::MAX, 1], true), (-3, -7));

    let with = |body: &str| {
        mlc::compile_to_ir(&format!(
            "{example}\nexport fn f(prices: [i32], island: bool) -> i32! {{ {body} }}"
        ))
        .map(|_| ())
        .map_err(|e| e.to_string())
    };
    let priced = "try priced(prices, island)";
    for allowed in [
        format!("let (goods, ship) = {priced} let mut x = goods x = x + ship return x"),
        // Names that are no result's are not checked, exchanged or not.
        format!("let (fee, won) = {priced} return won"),
        "let (_, ship) = try order_parts(prices, island) return ship".to_string(),
    ] {
        with(&allowed).unwrap_or_else(|e| panic!("LANGUAGE.md allows this: {e}\n{allowed}"));
    }
    for refused in [
        format!("let (ship, goods) = {priced} return ship"),
        format!("let (goods) = {priced} return goods"),
        format!("let (goods, ship) = {priced} goods = 1 return goods"),
        format!("let (mut goods, ship) = {priced} return goods"),
        format!("let mut a = 0 let mut b = 0 (a, b) = {priced} return a"),
        format!("let both = {priced} return 0"),
        "return total(priced(prices, island), island)".to_string(),
    ] {
        assert!(
            with(&refused).is_err(),
            "LANGUAGE.md refuses this: {refused}"
        );
    }
    let exchanged = "\nfn g() -> (goods: i32, ship: i32) \
                     { let goods = 1 let ship = 2 return (ship, goods) }";
    assert!(mlc::compile_to_ir(&format!("{example}{exchanged}")).is_err());
    assert!(mlc::compile_to_ir("export fn g() -> (a: i32, b: i32) { return (1, 2) }").is_err());
}

/// The module with lists among several results, and what the bullets under it say.
#[test]
fn the_documented_lists_among_results_compile_and_answer() {
    let example = &example("placed");
    let more = "
fn twice(xs: [i32], k: i32) -> (whole: [i32], again: [i32], some: [i32], n: i32)! {
  let ys = xs
  return (ys, ys, ys[0..k], len(ys))
}
export fn apart(xs: [i32], k: i32) -> i32! {
  let (whole, again, some, n) = try twice(xs, k)
  let mut mine = whole
  mine[0] = 100
  return mine[0] + whole[0] + again[0] + len(some) + n
}
fn traced(xs: [i32]) -> (states: [i32], sum: i32)! {
  let mut sum = 0
  for i in 0..len(xs) { sum = sum + xs[i] }
  return (xs, sum)
}
export fn states(xs: [i32], k: i32) -> i32! { let (all, _) = try traced(xs) return len(all) }";
    let (_out, m) = load("langref_among", &format!("{example}{more}"));
    let of = |name: &[u8], xs: &[i32], n: i32| {
        let f: unsafe extern "C" fn(*const i32, i32, i32, *mut i32) -> i32 =
            unsafe { std::mem::transmute(m.symbol(name).unwrap()) };
        let mut v = -7;
        let status = unsafe { f(xs.as_ptr(), xs.len() as i32, n, &mut v) };
        (status, v)
    };
    let weights = [4, 3, 3, 6, 1];
    assert_eq!(of(b"mlx_heaviest\0", &weights, 7), (0, 7));
    assert_eq!(of(b"mlx_heaviest\0", &weights, 5), (1, -7));
    type VanOf = unsafe extern "C" fn(*const i32, i32, i32, *mut i32, i32, *mut i32) -> i32;
    let van_of: VanOf = unsafe { std::mem::transmute(m.symbol(b"mlx_van_of\0").unwrap()) };
    let (mut buf, mut needed) = ([-1; 6], -1);
    let status = unsafe { van_of(weights.as_ptr(), 5, 7, buf.as_mut_ptr(), 6, &mut needed) };
    assert_eq!((status, needed, buf), (0, 5, [0, 0, 1, 2, 1, -1]));
    assert_eq!(of(b"mlx_apart\0", &[1, 2, 3], 2), (0, 100 + 1 + 1 + 2 + 3));
    // The first that fails: the part, before anything after it.
    assert_eq!(of(b"mlx_apart\0", &[1, 2, 3], 4), (-2, -7));
    // Only the list is used, and the sum's overflow is its failure all the same.
    assert_eq!(of(b"mlx_states\0", &[i32::MAX, 0], 0), (0, 2));
    assert_eq!(of(b"mlx_states\0", &[i32::MAX, 1], 0), (-3, -7));

    let with = |function: &str| mlc::compile_to_ir(&format!("{example}\n{function}"));
    for allowed in [
        "fn f(vans: [i32], k: i32) -> (a: [i32], b: [i32], c: i32)! { return (vans[0..k], [0; 0], k) }",
        "export fn f(xs: [i32]) -> i32! { let (vans, _) = try placed(xs, 9) let mut mine = vans push(mine, 1) return len(mine) }",
    ] {
        with(allowed).unwrap_or_else(|e| panic!("LANGUAGE.md allows this: {e}\n{allowed}"));
    }
    for refused in [
        "fn f(xs: [i32]) -> (a: [i32], b: i32) { return (xs, 1) }",
        "fn f(xs: [i32], s: string) -> (a: [i32], b: string)! { return (xs, s) }",
        "export fn f(xs: [i32]) -> (a: [i32], b: i32)! { return (xs, 1) }",
        "export fn f(xs: [i32]) -> i32! { let (vans, _) = try placed(xs, 9) push(vans, 1) return 0 }",
    ] {
        assert!(
            with(refused).is_err(),
            "LANGUAGE.md refuses this: {refused}"
        );
    }
}

/// The module with text functions, and what the bullets under it say. That a called one runs
/// twice is counted in `compiler/tests/text_functions.rs`.
#[test]
fn the_documented_text_functions_compile_and_answer() {
    let example = &example("clock");
    let more = "\nfn big(n: i32) -> string { return (n * 2) as string }\n\
                export fn doubled(n: i32, m: i32) -> string! { return \"#\" + big(n) }\n";
    let (_out, m) = load("langref_text", &format!("{example}{more}"));
    let text = |status: i32, buf: [u8; 32], needed: i32| match status {
        0 => Ok(String::from_utf8(buf[..needed as usize - 1].to_vec()).unwrap()),
        failed => Err(failed),
    };
    let two = |name: &str, a: i32, b: i32| {
        let f: unsafe extern "C" fn(i32, i32, *mut u8, i32, *mut i32) -> i32 =
            unsafe { std::mem::transmute(m.symbol(format!("mlx_{name}\0").as_bytes()).unwrap()) };
        let (mut buf, mut needed) = ([0; 32], 0);
        let status = unsafe { f(a, b, buf.as_mut_ptr(), 32, &mut needed) };
        text(status, buf, needed)
    };
    let sign = |a: i32, b: i32| {
        let f: unsafe extern "C" fn(*const u8, i32, i32, *mut u8, i32, *mut i32) -> i32 =
            unsafe { std::mem::transmute(m.symbol(b"mlx_sign\0").unwrap()) };
        let (mut buf, mut needed) = ([0; 32], 0);
        let name = c"Cafe".as_ptr().cast();
        let status = unsafe { f(name, a, b, buf.as_mut_ptr(), 32, &mut needed) };
        text(status, buf, needed)
    };
    assert_eq!(two("window", 540, 1325).as_deref(), Ok("09:00-22:05"));
    assert_eq!(sign(540, 1325).as_deref(), Ok("Cafe 09:00-22:05"));
    assert_eq!(sign(540, 540).as_deref(), Ok("Cafe (closed)"));
    assert_eq!(sign(540, 1440), Err(1));
    assert_eq!(two("doubled", 21, 0).as_deref(), Ok("#42"));
    assert_eq!(two("doubled", i32::MAX, 0), Err(-3));

    let with = |function: &str| mlc::compile_to_ir(&format!("{example}\n{function}"));
    for allowed in [
        "export fn f(n: i32) -> string! { return two(n) }",
        "fn f(n: i32) -> string { return \"#\" + two(n) }",
        "fn f(s: string) -> string! { return \"#\" + byte_slice(s, 0, 1) }",
    ] {
        with(allowed).unwrap_or_else(|e| panic!("LANGUAGE.md allows this: {e}\n{allowed}"));
    }
    for refused in [
        "export fn f(n: i32) -> string! { let t = two(n) return \"#\" }",
        "export fn f(n: i32) -> string! { return \"#\" + clock(n) }",
        "fn f(n: i32) -> string { return \"#\" + try clock(n) }",
        "export fn f(n: i32) -> bool { return two(n) == \"07\" }",
        "fn g(s: string) -> i32 { return byte_len(s) }\n\
         export fn f(n: i32) -> i32 { return g(two(n)) }",
        "fn f(s: string) -> string! { return \"#\" + try byte_slice(s, 0, 1) }",
        "fn f(s: string) -> string { return \"#\" + byte_slice(s, 0, 1) }",
        "fn f(xs: [i32]) -> string { return xs[0] as string }",
        "fn f(n: i32) -> string { return grouped(n as f64, 0) }",
        "export fn f(n: i32) -> string { return two(n) }",
        "export fn g(n: i32, out k: i32) -> string! { k = n return \"a\" }\n\
         export fn f(n: i32) -> string! { return try g(n) }",
    ] {
        assert!(
            with(refused).is_err(),
            "LANGUAGE.md refuses this: {refused}"
        );
    }
}

/// Every row of the value table: the expression, built as a function body and called.
#[test]
fn every_row_of_the_value_table_is_what_a_host_gets() {
    let section = section();
    let rows: Vec<Vec<String>> = section
        .lines()
        .filter(|l| l.starts_with("| `"))
        .map(|l| {
            l.trim_matches('|')
                .split(" | ")
                .map(|c| {
                    let c = c.trim();
                    c.strip_prefix('`')
                        .and_then(|c| c.strip_suffix('`'))
                        .unwrap_or(c)
                        .to_string()
                })
                .collect()
        })
        .filter(|r: &Vec<String>| r.len() == 4)
        .collect();
    assert!(rows.len() >= 18, "the value table is gone: {rows:?}");

    let src: String = rows
        .iter()
        .enumerate()
        .map(|(i, r)| format!("export fn r{i}() -> {}! {{ return {} }}\n", r[1], r[0]))
        .collect();
    let (_out, m) = load("langref_table", &src);

    for (i, r) in rows.iter().enumerate() {
        let sym = m.symbol(format!("mlx_r{i}\0").as_bytes()).unwrap();
        let got = match r[1].as_str() {
            "i32" => {
                let f: unsafe extern "C" fn(*mut i32) -> i32 = unsafe { std::mem::transmute(sym) };
                let mut v = 0;
                assert_eq!(unsafe { f(&mut v) }, 0, "{}", r[0]);
                v.to_string()
            }
            "f64" => {
                let f: unsafe extern "C" fn(*mut f64) -> i32 = unsafe { std::mem::transmute(sym) };
                let mut v = 0.0;
                assert_eq!(unsafe { f(&mut v) }, 0, "{}", r[0]);
                v.to_string()
            }
            "string" => {
                let f: unsafe extern "C" fn(*mut u8, i32, *mut i32) -> i32 =
                    unsafe { std::mem::transmute(sym) };
                let mut buf = [0xAAu8; 64];
                let mut needed = 0;
                assert_eq!(
                    unsafe { f(buf.as_mut_ptr(), 64, &mut needed) },
                    0,
                    "{}",
                    r[0]
                );
                let end = buf.iter().position(|&b| b == 0).expect("NUL");
                String::from_utf8(buf[..end].to_vec()).expect("ASCII")
            }
            other => panic!("the table has a type this test does not call: {other}"),
        };
        assert_eq!(got, r[2], "LANGUAGE.md says `{}` is `{}`", r[0], r[2]);
    }
}

/// The spellings the section says are, and are not, the language.
#[test]
fn the_notation_the_section_describes_is_what_the_compiler_accepts() {
    let ok = |src: &str| {
        mlc::compile_to_ir(src).unwrap_or_else(|e| panic!("LANGUAGE.md allows this: {e}\n{src}"))
    };
    let refused = |src: &str| {
        assert!(
            mlc::compile_to_ir(src).is_err(),
            "LANGUAGE.md says this is refused, and it compiles:\n{src}"
        )
    };

    ok("export fn f(n: i32) -> i32 { let a = n let b = a return a + b }");
    refused("export fn f(n: i32) -> i32 { let a = n; return a }");
    ok("// a comment\nexport fn f(n: i32) -> i32 { return n // another\n}");
    refused("/* a comment */ export fn f(n: i32) -> i32 { return n }");
    ok("export fn f(n: i32) -> i32 { if n > 0 { return 1 } return 0 }");
    refused("export fn f(n: i32) -> i32 { if (n > 0) return 1 return 0 }");
    refused("export fn f(n: i32) -> i32 { let x: i32 = 1 return x }");
    refused("const N: i32 = 8\nexport fn f(n: i32) -> i32 { return N }");
    ok("export fn f(x: f64) -> f64 { return x * 2.0 }");
    refused("export fn f(x: f64) -> f64 { return x * 2 }");
    refused("export fn f(n: i32) -> string! { return n / 10 as string }");
    refused("export fn f(n: i32) -> i32 { let a = 1 if n > 0 { let a = 2 return a } return a }");
    ok(
        "export fn f(n: i32) -> i32! { if n > 0 { return g(n) } fail E }\n\
        fn g(n: i32) -> i32 { return n }\nerror E = 1",
    );
    ok("error E = 1\nexport fn f(n: i32, out t: i32) -> i32! { if n < 0 { fail E } t = n return n }");
    refused("export fn f(x: f64) -> bool { return x > 2e-13 }");
    ok("export fn f(n: i32) -> i32 { let mut s = 0 for i in 0..n { let d = i s = s + d } let d = s return d }");
    let halves = |body: &str| {
        format!(
            "fn half(n: i32) -> i32! {{ if n < 0 {{ fail E }} return n / 2 }}\nerror E = 1\n\
             export fn f(n: i32) -> i32! {{ let mut xs = [0; 3] {body} return xs[0] }}"
        )
    };
    refused(&halves("xs[0] = try half(n)"));
    refused(&halves("if try half(n) > 0 { return 1 }"));
    ok(&halves("let y = try half(n) xs[0] = y"));
    ok("export fn f(s: string, n: i32) -> string! { return if n > 0 { s } else { \"none\" } }");
    refused("export fn f(n: i32) -> string! { return if n > 0 { n as string } else { \"none\" } }");
    let names = ["to", "until", "at", "type", "unit"];
    let listed = names.map(|n| format!("`{n}`")).join(" · ");
    assert!(section().contains(&listed), "{listed}");
    for name in names {
        refused(&format!(
            "export fn f({name}: i32) -> i32 {{ return {name} }}"
        ));
        let inside = [
            format!("fn g({name}: i32) -> i32 {{ return {name} }}\nexport fn f(n: i32) -> i32 {{ return g(n) }}"),
            format!("export fn f(n: i32) -> i32 {{ let {name} = n return {name} }}"),
        ];
        for src in &inside {
            // `type` is a Rust word too, so it is refused everywhere.
            if name == "type" {
                refused(src)
            } else {
                ok(src);
            }
        }
    }
    let sized = |before: &str, after: &str| {
        format!(
            "fn half(n: i32) -> i32! {{ if n < 0 {{ fail E }} return n / 2 }}\nerror E = 1\n\
             export fn f(n: i32) -> [i32]! {{ let mut k = 0 {before} result k {after} }}"
        )
    };
    ok(&sized("for i in 0..n { k = k + 1 }", ""));
    ok(&sized("k = try half(n)", ""));
    refused(&sized("", "let y = try half(n)"));
    refused(&sized("", "if n < 0 { fail E }"));
    refused("export fn f(s: string) -> string! { return byte_slice(s, 3, 1) }");
    refused("export fn f(s: string) -> string! { return byte_slice(s, -1, 1) }");
    refused("export fn f(n: i32) -> string! { return byte_slice(n as string, 0, 1) }");
    refused("export fn f(s: string) -> string! { return byte_slice(s + s, 0, 1) }");

    // A receipt line with three grouped amounts reached this limit (2026-12-25).
    let joined = |piece: &str, n: usize| vec![piece; n].join(" + ");
    // The document gives one budget and three prices; read them, then check that they predict
    // the compiler at every depth. Two earlier wordings each missed one combination.
    let price = |before: &str| -> usize {
        let section = section();
        let at = section
            .find(before)
            .unwrap_or_else(|| panic!("LANGUAGE.md no longer says {before:?}"));
        let digits: String = section[at + before.len()..]
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        digits.parse().unwrap()
    };
    let budget = price("한도는 ");
    let plain = price("이름이나 리터럴 조각이 ");
    let cast = price("`이름 as string` 조각이 ");
    let level = price("감싼 `if` 한 겹이 ");
    let own = "fn told(n: i32) -> string { return n as string }\n\
               fn part(a: i32, b: i32) -> string! { return byte_slice(\"abc\", a, b) }\n";
    let nested = |ifs: usize, e: &str| {
        let open = "if n > 0 { ".repeat(ifs);
        let close = "} ".repeat(ifs);
        let last = if ifs > 0 { "return \"z\" " } else { "" };
        format!("{own}export fn f(n: i32) -> string! {{ {open}return {e} {close}{last}}}")
    };
    for ifs in 0..4 {
        for (piece, each) in [("\"a\"", plain), ("n as string", cast)] {
            let most = (budget - ifs * level) / each;
            ok(&nested(ifs, &joined(piece, most)));
            refused(&nested(ifs, &joined(piece, most + 1)));
        }
        let rest = budget - ifs * level - cast;
        let mixed = |n: usize| format!("{} + n as string", joined("\"a\"", n));
        ok(&nested(ifs, &mixed(rest / plain)));
        refused(&nested(ifs, &mixed(rest / plain + 1)));
    }
    // A call is a plain piece, and its argument is paid for once in the whole chain. Two authors
    // asked for this when they first used `grouped` (2026-12-25), and one asked again, three
    // times, about functions of its own (2026-12-26).
    let call = price("부르는 조각도 ");
    let name = price("한 번 더 든다: 이름이면 ");
    let converted = price("칸, `n as f64`면 ");
    for ifs in [0, 2] {
        for (piece, argument) in [
            ("grouped(1.5, 0)", name),
            ("fixed(1.5, 1)", name),
            ("byte_slice(\"ab\", 0, 1)", name),
            ("grouped(n as f64, 0)", converted),
            ("told(n)", name),
            ("try part(n, n)", name),
        ] {
            let most = (budget - ifs * level - argument) / call;
            ok(&nested(ifs, &joined(piece, most)));
            refused(&nested(ifs, &joined(piece, most + 1)));
        }
    }
    let chosen = price("값 `if`로 고르는 조각은 ");
    let condition = price("한 번 더 든다: `n > 0`이면 ");
    for ifs in [0, 2] {
        let most = (budget - ifs * level - condition) / chosen;
        let piece = "if n > 0 { \"a\" } else { \"b\" }";
        ok(&nested(ifs, &joined(piece, most)));
        refused(&nested(ifs, &joined(piece, most + 1)));
        // The odd one out: plain pieces up to the last level, and one more.
        let rest = budget - ifs * level - condition - chosen;
        let mixed = |n: usize| format!("{} + {piece}", joined("\"a\"", n));
        ok(&nested(ifs, &mixed(rest / plain)));
        refused(&nested(ifs, &mixed(rest / plain + 1)));
    }
    // Each `else if` is a level, as an `if` around the `return` is.
    for links in 0..4 {
        let chain = "else if n < 0 { return \"z\" } ".repeat(links);
        let most = (budget - (links + 1) * level) / plain;
        for (n, fits) in [(most, true), (most + 1, false)] {
            let last = joined("\"a\"", n);
            let src = format!(
                "export fn f(n: i32) -> string! {{ if n > 0 {{ return \"z\" }} {chain}\
                 else {{ return {last} }} }}"
            );
            assert_eq!(mlc::compile_to_ir(&src).is_ok(), fits, "{links} {n}");
        }
    }
    let half = joined("n as string", budget / cast);
    ok(&nested(0, &format!("({half}) + ({half})")));
}

/// Five new authors found the rule for intermediate values hard to find or to read, or guessed it
/// (2026-12-27): where a product may leave i32, and where a value becomes one.
#[test]
fn a_product_that_is_divided_is_written_as_one_expression() {
    let whole = "amount * rate / 1000";
    let running = "total = total + x";
    for said in [whole, running] {
        assert!(section().contains(&format!("`{said}`")), "{said}");
    }
    let (_out, m) = load(
        "langref_one_expression",
        &format!(
            "export fn whole(amount: i32, rate: i32) -> i32! {{ return {whole} }}\n\
             export fn split(amount: i32, rate: i32) -> i32! {{ let p = amount * rate return p / 1000 }}\n\
             export fn summed(x: i32, n: i32) -> i32! {{\n\
               let mut total = 0 for i in 0..n {{ {running} }} return total / n }}\n"
        ),
    );
    let call = |name: &[u8], a: i32, b: i32| {
        let f: unsafe extern "C" fn(i32, i32, *mut i32) -> i32 =
            unsafe { std::mem::transmute(m.symbol(name).unwrap()) };
        let mut v = 7;
        match unsafe { f(a, b, &mut v) } {
            0 => Ok(v),
            status => Err(status),
        }
    };
    assert_eq!(call(b"mlx_whole\0", 3_000_000, 45_000), Ok(135_000_000));
    assert_eq!(call(b"mlx_split\0", 3_000_000, 45_000), Err(-3));
    assert_eq!(call(b"mlx_split\0", 3_000, 45_000), Ok(135_000));
    assert_eq!(call(b"mlx_summed\0", 1_500_000_000, 1), Ok(1_500_000_000));
    assert_eq!(call(b"mlx_summed\0", 1_500_000_000, 2), Err(-3));
}

/// Three authors of large modules asked whether a helper without `!` computes exactly when a
/// `!` function calls it (2026-12-25). One guessed no and reported a defect that is not there.
#[test]
fn a_helper_computes_the_way_its_caller_does() {
    let share = "fn share(a: i32, b: i32) -> i32 { return a * b / 1000 }";
    assert!(
        section().contains(share),
        "LANGUAGE.md no longer shows this helper: {share}"
    );
    let (_out, m) = load(
        "langref_helper",
        &format!(
            "{share}\n\
             export fn checked(a: i32, b: i32) -> i32! {{ return share(a, b) }}\n\
             export fn plain(a: i32, b: i32) -> i32 {{ return share(a, b) }}\n"
        ),
    );
    let checked: unsafe extern "C" fn(i32, i32, *mut i32) -> i32 =
        unsafe { std::mem::transmute(m.symbol(b"mlx_checked\0").unwrap()) };
    let plain: extern "C" fn(i32, i32) -> i32 =
        unsafe { std::mem::transmute(m.symbol(b"mlx_plain\0").unwrap()) };
    let mut out = 7;
    assert_eq!(unsafe { checked(100_000, 100_000, &mut out) }, 0);
    assert_eq!(out, 10_000_000);
    let wrapped = plain(100_000, 100_000);
    assert_eq!(wrapped, 1_410_065);
    for said in [out, wrapped] {
        assert!(
            section().contains(&format!("`{said}`")),
            "LANGUAGE.md does not give the measured {said}"
        );
    }
    let mut out = 7;
    assert_eq!(unsafe { checked(i32::MAX, i32::MAX, &mut out) }, -3);
}

/// The sentences a compile check cannot see: a line that starts with an operator belongs to the
/// line above it, a negative length is an empty result, and a span outside the string is `-2`.
#[test]
fn a_leading_operator_joins_a_negative_length_is_empty_and_a_bad_span_fails() {
    let (_out, m) = load(
        "langref_values",
        "export fn joined(n: i32) -> i32 {\n  let a = n\n  -1\n  return a\n}\n\
         export fn sized(n: i32) -> [i32]! { result n }\n\
         export fn cut(a: i32, b: i32) -> string! { return byte_slice(\"abc\", a, b) }\n",
    );
    let cut: unsafe extern "C" fn(i32, i32, *mut u8, i32, *mut i32) -> i32 =
        unsafe { std::mem::transmute(m.symbol(b"mlx_cut\0").unwrap()) };
    for (a, b, want) in [(0, 3, 0), (3, 3, 0), (0, 4, -2), (2, 1, -2), (-1, 1, -2)] {
        let (mut buf, mut needed) = ([0u8; 8], 0);
        let st = unsafe { cut(a, b, buf.as_mut_ptr(), 8, &mut needed) };
        assert_eq!(st, want, "byte_slice(\"abc\", {a}, {b})");
    }
    let joined: extern "C" fn(i32) -> i32 =
        unsafe { std::mem::transmute(m.symbol(b"mlx_joined\0").unwrap()) };
    assert_eq!(joined(3), 2);
    let sized: unsafe extern "C" fn(i32, *mut i32, i32, *mut i32) -> i32 =
        unsafe { std::mem::transmute(m.symbol(b"mlx_sized\0").unwrap()) };
    let (mut buf, mut needed) = ([7; 2], -1);
    let st = unsafe { sized(-1, buf.as_mut_ptr(), 2, &mut needed) };
    assert_eq!((st, needed, buf), (0, 0, [7; 2]));
}

/// A list checked whole before anything is computed, and what comes out without
/// that loop: the overflow of an earlier element, not the refusal of a later one.
#[test]
fn the_documented_check_before_computing_decides_which_failure_comes_out() {
    let example = &example("check_hours");
    let first = "  for i in 0..len(hours) { try check_hours(hours[i]) }\n";
    assert_eq!(example.matches(first).count(), 1);
    type Pays = unsafe extern "C" fn(*const i32, i32, i32, *mut i32, i32, *mut i32) -> i32;
    for (tag, src, both) in [
        ("langref_checked", example.clone(), 1),
        ("langref_unchecked", example.replace(first, ""), -3),
    ] {
        let (_out, m) = load(tag, &src);
        let pays: Pays = unsafe { std::mem::transmute(m.symbol(b"mlx_pays\0").unwrap()) };
        let call = |hours: [i32; 2], rate: i32| {
            let (mut buf, mut needed) = ([-1; 2], -1);
            let status = unsafe { pays(hours.as_ptr(), 2, rate, buf.as_mut_ptr(), 2, &mut needed) };
            (status, buf)
        };
        assert_eq!(call([8, 3], 10_001), (0, [120_012, 45_004]), "{tag}");
        assert_eq!(
            call([2, 0], 1_000_000_000).0,
            -3,
            "{tag}: 3000000000 is no i32"
        );
        assert_eq!(
            call([1, 0], 1_400_000_000),
            (0, [2_100_000_000, 0]),
            "{tag}"
        );
        assert_eq!(call([0, 25], 1).0, 1, "{tag}");
        assert_eq!(call([2, 25], 1_000_000_000).0, both, "{tag}");
    }
}

/// The table that says how to write what may leave `i32`, each row as it stands,
/// and beside it the form the row warns of. The first row is
/// `a_product_that_is_divided_is_written_as_one_expression`.
#[test]
fn the_documented_ways_past_i32_answer_where_the_plain_ones_fail() {
    let rows = [
        "if now + now * rate / 100 >= goal",
        "sum = sum + xs[i] as f64",
        "let all = a as f64 * b as f64",
    ];
    for row in rows {
        assert!(section().contains(&format!("`{row}`")), "{row}");
    }
    let src = format!(
        "export fn there(now: i32, rate: i32) -> i32! {{\n\
           let goal = 2000000000 {} {{ return 1 }} return 0 }}\n\
         export fn there_kept(now: i32, rate: i32) -> i32! {{\n\
           let goal = 2000000000 let next = now + now * rate / 100\n\
           if next >= goal {{ return 1 }} return 0 }}\n\
         export fn summed(a: i32, b: i32) -> i32! {{\n\
           let mut xs = [a; 2] push(xs, b) let mut sum = 0.0\n\
           for i in 0..len(xs) {{ {} }} return sum as i32 }}\n\
         export fn summed_kept(a: i32, b: i32) -> i32! {{\n\
           let mut xs = [a; 2] push(xs, b) let mut sum = 0\n\
           for i in 0..len(xs) {{ sum = sum + xs[i] }} return sum }}\n\
         export fn named(a: i32, b: i32) -> i32! {{\n\
           {} return trunc(all / 1000.0) as i32 }}\n",
        rows[0], rows[1], rows[2]
    );
    let (_out, m) = load("langref_past_i32", &src);
    let call = |name: &[u8], a: i32, b: i32| {
        let f: unsafe extern "C" fn(i32, i32, *mut i32) -> i32 =
            unsafe { std::mem::transmute(m.symbol(name).unwrap()) };
        let mut v = 7;
        match unsafe { f(a, b, &mut v) } {
            0 => Ok(v),
            status => Err(status),
        }
    };
    let (big, back) = (2_000_000_000, -1_900_000_000);
    assert_eq!(call(b"mlx_there\0", big, 50), Ok(1));
    assert_eq!(call(b"mlx_there_kept\0", big, 50), Err(-3));
    assert_eq!(call(b"mlx_summed\0", big, back), Ok(2_100_000_000));
    assert_eq!(call(b"mlx_summed_kept\0", big, back), Err(-3));
    assert_eq!(call(b"mlx_named\0", 100_000, 100_000), Ok(10_000_000));
}

/// The numbers the section on numbers gives, each from a loaded module.
#[test]
fn the_numbers_the_document_gives_are_what_a_host_gets() {
    let (_out, m) = load(
        "langref_numbers",
        "fn sq(x: i32) -> i32 { return x * x }\n\
         export fn wrapped(a: i32, b: i32) -> i32 { return a + b }\n\
         export fn saturated(a: f64, b: f64) -> i32 { return (a / b) as i32 }\n\
         export fn over(a: i32, b: i32) -> i32! { return a / b }\n\
         export fn rest(a: i32, b: i32) -> i32! { return a % b }\n\
         export fn squared(a: i32, b: i32) -> i32! { return sq(a) / b }\n\
         export fn above(a: i32, b: i32) -> i32! { return if a + b > 0 { 1 } else { 0 } }\n\
         export fn detour(a: i32, b: i32) -> i32! {\n\
           let p = a as f64 * b as f64 return trunc(p / 1000.0) as i32 }\n\
         export fn first(a: i32, b: i32) -> i32! { let xs = [0; 1] return a * b + xs[5] }\n\
         export fn turns(n: i32, b: i32) -> i32 {\n\
           let mut c = 0 for i in n..n + b { c = c + 1 } return c }\n\
         export fn nan(a: f64, b: f64, out v: i32) -> i32! { v = 0 return (a / b) as i32 }\n\
         export fn bytes(s: string) -> i32 { return byte_len(s) }\n",
    );
    let plain = |name: &[u8], a: i32, b: i32| {
        let f: extern "C" fn(i32, i32) -> i32 =
            unsafe { std::mem::transmute(m.symbol(name).unwrap()) };
        f(a, b)
    };
    let call = |name: &[u8], a: i32, b: i32| {
        let f: unsafe extern "C" fn(i32, i32, *mut i32) -> i32 =
            unsafe { std::mem::transmute(m.symbol(name).unwrap()) };
        let mut v = 7;
        match unsafe { f(a, b, &mut v) } {
            0 => Ok(v),
            status => Err(status),
        }
    };
    let quoted = [plain(b"mlx_wrapped\0", 2_000_000_000, 2_000_000_000)];
    assert_eq!(quoted, [-294_967_296]);
    assert_eq!(plain(b"mlx_turns\0", i32::MAX, 1), 0);
    let saturated: extern "C" fn(f64, f64) -> i32 =
        unsafe { std::mem::transmute(m.symbol(b"mlx_saturated\0").unwrap()) };
    assert_eq!([saturated(1.0, 0.0), saturated(0.0, 0.0)], [i32::MAX, 0]);
    let nan: unsafe extern "C" fn(f64, f64, *mut i32, *mut i32) -> i32 =
        unsafe { std::mem::transmute(m.symbol(b"mlx_nan\0").unwrap()) };
    let (mut v, mut out) = (7, 7);
    for (a, b, status) in [(0.0, 0.0, -3), (1.0, 0.0, -3), (2_147_483_647.9, 1.0, 0)] {
        assert_eq!(unsafe { nan(a, b, &mut v, &mut out) }, status, "{a} / {b}");
    }
    assert_eq!(
        [call(b"mlx_over\0", 7, 0), call(b"mlx_rest\0", 7, 0)],
        [Ok(0); 2]
    );
    assert_eq!(call(b"mlx_squared\0", 46_341, 46_341), Err(-3));
    assert_eq!(call(b"mlx_squared\0", 46_340, 46_340), Ok(46_340));
    assert_eq!(call(b"mlx_above\0", i32::MAX, 1), Ok(1));
    assert_eq!(call(b"mlx_detour\0", 100_000, 100_000), Ok(10_000_000));
    assert_eq!(call(b"mlx_first\0", 100_000, 100_000), Err(-3));
    assert_eq!(call(b"mlx_first\0", 2, 3), Err(-2));
    let bytes: unsafe extern "C" fn(*const core::ffi::c_char) -> i32 =
        unsafe { std::mem::transmute(m.symbol(b"mlx_bytes\0").unwrap()) };
    assert_eq!(unsafe { bytes(c"한글".as_ptr()) }, 6);
    for said in ["`-294967296`", "`sq(46341) / 46341`", "두 글자는 6이다"] {
        assert!(section().contains(said), "{said}");
    }
}
