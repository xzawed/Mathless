//! Functions that return a list — the VALUES and the statuses, measured through a loaded module
//! (`SPEC-module-lists` §2.3, acceptance A, F and G).
//!
//! What the compiler refuses is in `compiler/tests/list_returns.rs`; the memory of these exits is
//! measured with that of the others in `module_lists.rs`.
#![cfg(windows)]

use core::ffi::c_void;

use ml_oracle::Module;
use mlc::abi::{
    ML_ST_INDEX_OUT_OF_RANGE as OUT_OF_RANGE, ML_ST_INSUFFICIENT_BUFFER as TOO_SMALL,
    ML_ST_OVERFLOW as OVERFLOW,
};
use mlc::emit::emit_artifacts;

mod common;

const BAD: i32 = 7;

fn sym<T: Copy>(m: &Module, name: &str) -> T {
    let p = m
        .symbol(format!("mlx_{name}\0").as_bytes())
        .unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!(size_of::<T>(), size_of::<*mut c_void>());
    unsafe { std::mem::transmute_copy(&p) }
}

fn load(src: &str, tag: &str) -> (common::TempOut, Module) {
    let out = common::TempOut::new(tag);
    let arts = emit_artifacts(src, tag, &out).unwrap_or_else(|e| panic!("{e}\n{src}"));
    let m = Module::load(arts.dll.to_str().unwrap()).expect("load the module");
    (out, m)
}

// ---- A. the module of §1, copied from the SPEC ----

fn module_of_the_spec() -> String {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/slices/SPEC-module-lists.md"
    );
    let text = std::fs::read_to_string(path).expect(path);
    let goal = text.split("## 1. ").nth(1).expect("section 1");
    let block = goal.split("```mls").nth(1).expect("its module");
    block.split("```").next().unwrap().to_string()
}

type Ranking = extern "C" fn(*const i32, i32, *mut i32, i32, *mut i32) -> i32;
type LeftAfter = extern "C" fn(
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
type BestShare = extern "C" fn(*const i32, i32, i32, *mut i32) -> i32;

/// `(status, needed, what the buffer of `cap` now holds)`; the buffer was full of -5.
fn into_buffer(cap: usize, call: impl Fn(*mut i32, i32, *mut i32) -> i32) -> (i32, i32, Vec<i32>) {
    let (mut buf, mut needed) = (vec![-5; cap], -777);
    let status = call(buf.as_mut_ptr(), cap as i32, &mut needed);
    (status, needed, buf)
}

#[test]
fn the_module_of_the_spec_does_what_it_says() {
    let (_out, m) = load(&module_of_the_spec(), "spec_module");
    let ranking: Ranking = sym(&m, "ranking");
    for (values, want) in [
        (&[][..], &[][..]),
        (&[9], &[0]),
        (&[4, 4, 4], &[0, 1, 2]),
        (&[3, 9, -2, 9, 5], &[1, 3, 4, 0, 2]),
        (&[i32::MIN, i32::MAX, 0], &[1, 2, 0]),
    ] {
        let got = into_buffer(want.len(), |buf, cap, needed| {
            ranking(values.as_ptr(), values.len() as i32, buf, cap, needed)
        });
        assert_eq!(got, (0, want.len() as i32, want.to_vec()), "{values:?}");
    }

    let left_after: LeftAfter = sym(&m, "left_after");
    let stock = [5, 0, 7];
    for (items, wanted, want) in [
        (&[][..], &[][..], Ok([5, 0, 7])),
        (&[0, 0, 2, 1], &[3, 3, 7, 1], Ok([2, 0, 0])),
        (&[0, 3], &[1, 1], Err(1)),
        (&[-1], &[1], Err(1)),
    ] {
        let got = into_buffer(3, |buf, cap, needed| {
            left_after(
                stock.as_ptr(),
                3,
                items.as_ptr(),
                items.len() as i32,
                wanted.as_ptr(),
                wanted.len() as i32,
                buf,
                cap,
                needed,
            )
        });
        let want = match want {
            Ok(left) => (0, 3, left.to_vec()),
            // Neither the buffer nor the length is written by a call that fails.
            Err(code) => (code, -777, vec![-5; 3]),
        };
        assert_eq!(got, want, "{items:?} {wanted:?}");
    }
    assert_eq!(stock, [5, 0, 7]);

    let best_share: BestShare = sym(&m, "best_share");
    let share = |values: &[i32], total: i32| {
        let mut v = -777;
        let status = best_share(values.as_ptr(), values.len() as i32, total, &mut v);
        (status, v)
    };
    assert_eq!(share(&[30, 50, 20], 100), (0, 50));
    // The product is exact: 2,000,000,000 * 100 is no i32, and the answer is one.
    assert_eq!(share(&[2_000_000_000, 5], 2_000_000_000), (0, 100));
    assert_eq!(share(&[], 100), (OUT_OF_RANGE, -777));
    assert_eq!(share(&[1], 0), (0, 0));
    drop(m);
}

// ---- F and G ----

/// Every array export takes `(xs, xs_len, a, b, ml_buf, ml_cap, ml_needed)`, and every other one
/// `(xs, xs_len, a, b, out_value)`.
const RETURNS: &str = r#"
error BAD = 7
fn made(n: i32, v: i32) -> [i32]! { let ys = [v; n] return ys }
fn counted(n: i32) -> [i32]! { result n for i in 0..n { result[i] = i } }
fn same(xs: [i32]) -> [i32]! { return xs }
fn sum(xs: [i32]) -> i32! { let mut t = 0 for i in 0..len(xs) { t = t + xs[i] } return t }

// ---- F. what a host sees of `return xs` ----
export fn list(xs: [i32], a: i32, b: i32) -> [i32]! {
  let mut ys = [b; a]
  if a > 2 { ys[1] = 0 }
  return ys
}
export fn itself(xs: [i32], a: i32, b: i32) -> [i32]! { return xs }
export fn handed_on(xs: [i32], a: i32, b: i32) -> [i32]! { return try made(a, b) }
export fn fails(xs: [i32], a: i32, b: i32) -> [i32]! {
  let mut ys = xs
  if a == 1 { fail BAD }
  if a == 2 { ys[len(ys)] = 1 }
  if a == 3 { ys[0] = b * b }
  if a == 4 { ys = try made(ys[len(ys)], 1) }
  if a == 5 { ys = try same_or_bad(ys) }
  return ys
}
fn same_or_bad(xs: [i32]) -> [i32]! { if xs[0] == 3 { fail BAD } return xs }

// ---- G. the two forms, and what calls them ----
export fn filled(xs: [i32], a: i32, b: i32) -> [i32]! { result a result[b] = 1 }
export fn from_filled(xs: [i32], a: i32, b: i32) -> [i32]! {
  let mut ys = try filled(xs, a, b)
  ys[b] = ys[b] + 1
  return ys
}
fn two_down(n: i32) -> [i32]! { let mut ys = try counted(n) ys[0] = 100 return ys }
export fn one_down(xs: [i32], a: i32, b: i32) -> [i32]! {
  let mut ys = try two_down(a)
  let zs = try counted(b)
  ys[len(zs)] = -1
  return ys
}
export fn four_forms(xs: [i32], a: i32, b: i32) -> [i32]! {
  let first = try counted(a)
  let mut ys = try made(b, 1)
  ys[0] = first[a - 1]
  if len(xs) == 0 { return try same(ys) }
  ys = try same(first)
  ys = try same(ys)
  return ys
}
// The list that came back is this function's own, though the callee returned its parameter.
export fn own_copy(xs: [i32], a: i32, b: i32) -> [i32]! {
  let first = [a; 2]
  let mut ys = try same(first)
  let mut zs = try same(xs)
  ys[0] = b
  zs[0] = 40
  let t = try sum(first)
  result 4
  result[0] = t
  result[1] = ys[0]
  result[2] = zs[0]
  result[3] = xs[0]
}
export fn number(xs: [i32], a: i32, b: i32) -> i32! {
  let mut t = 0
  for i in 0..a { let ys = try made(i, b) t = t + try_sum(len(ys)) }
  let ys = try counted(a)
  return t * 100 + try_sum(len(ys))
}
fn try_sum(n: i32) -> i32 { return n }
fn has(n: i32, v: i32)! {
  let ys = try counted(n)
  for i in 0..len(ys) { if ys[i] == v { return } }
  fail BAD
}
export fn checked(xs: [i32], a: i32, b: i32) -> i32! { try has(a, b) return a }
fn ends(n: i32) -> (first: i32, last: i32)! { let ys = try two_down(n) return (ys[0], ys[n - 1]) }
export fn pair(xs: [i32], a: i32, b: i32) -> i32! {
  let (first, last) = try ends(a)
  return first * 10 + last
}

// Text runs its body twice, and the list with it.
export fn text(xs: [i32], a: i32, b: i32) -> string! {
  let ys = try counted(a)
  return ys[b] as string + "/" + try label(ys)
}
fn label(xs: [i32]) -> string! { let ys = try same(xs) return len(ys) as string }

export fn with_out(xs: [i32], a: i32, out k: i32) -> [i32]! {
  k = -1
  let mut ys = try same(xs)
  if a < 0 { fail BAD }
  if a > 0 { ys = try counted(a) }
  k = len(ys)
  return ys
}
export fn floats(xs: [f64], a: f64) -> [f64]! {
  let mut ys = xs
  for i in 0..len(ys) { ys[i] = ys[i] * a }
  return ys
}
export fn bools(xs: [bool]) -> [bool]! {
  let mut ys = xs
  for i in 0..len(ys) { ys[i] = !xs[i] }
  return ys
}
"#;

type Arr = extern "C" fn(*const i32, i32, i32, i32, *mut i32, i32, *mut i32) -> i32;

/// The array `name` gives for `(xs, a, b)`, asked for as a host does: the length, then a buffer
/// of that length with a guard on each side. A call that fails must fail the same way twice.
fn listed(m: &Module, name: &str, xs: &[i32], a: i32, b: i32) -> Result<Vec<i32>, i32> {
    const GUARD: i32 = -0x55;
    let f: Arr = sym(m, name);
    let (before, n) = (xs.to_vec(), xs.len() as i32);
    let mut needed = -777;
    let probe = f(xs.as_ptr(), n, a, b, core::ptr::null_mut(), 0, &mut needed);
    let room = if probe == TOO_SMALL { needed } else { 0 };
    let mut buf = vec![GUARD; room as usize + 2];
    let mut again = -777;
    let status = f(
        xs.as_ptr(),
        n,
        a,
        b,
        buf[1..].as_mut_ptr(),
        room,
        &mut again,
    );
    assert_eq!(xs, before, "{name} changed the host's array");
    assert_eq!((buf[0], buf[room as usize + 1]), (GUARD, GUARD), "{name}");
    if probe == TOO_SMALL {
        assert_eq!((status, again), (0, needed), "{name}: the second call fits");
        return Ok(buf[1..=room as usize].to_vec());
    }
    assert_eq!((status, again), (probe, needed), "{name}: twice the same");
    if probe != 0 {
        assert_eq!(needed, -777, "{name}: a call that fails writes no length");
        return Err(probe);
    }
    assert_eq!(needed, 0, "{name}");
    Ok(Vec::new())
}

/// Acceptance F: the table of Q12, for each way of returning a list.
#[test]
fn a_returned_list_keeps_the_promises_of_the_buffer() {
    let (_out, m) = load(RETURNS, "returned_lists");
    let xs = [3, 1, 4, 1];
    let n = xs.len() as i32;
    for (name, want) in [
        ("list", vec![9, 0, 9, 9]),
        ("itself", xs.to_vec()),
        ("handed_on", vec![9; 4]),
        ("from_filled", vec![]),
        // The other form beside them: the promises are the same.
        ("filled", vec![]),
    ] {
        let f: Arr = sym(&m, name);
        let (b, want) = if want.is_empty() {
            (2, vec![0, 0, if name == "filled" { 1 } else { 2 }, 0])
        } else {
            (9, want)
        };
        for (cap, status) in [
            (0, TOO_SMALL),
            (3, TOO_SMALL),
            (4, 0),
            (6, 0),
            (-1, TOO_SMALL),
            (i32::MIN, TOO_SMALL),
        ] {
            let (mut buf, mut needed) = ([-5; 6], -777);
            let got = f(xs.as_ptr(), n, 4, b, buf.as_mut_ptr(), cap, &mut needed);
            assert_eq!((got, needed), (status, 4), "{name}, {cap}");
            let (written, rest) = buf.split_at(if status == 0 { 4 } else { 0 });
            assert!(
                written.is_empty() || written == want,
                "{name}, {cap}: {buf:?}"
            );
            assert!(rest.iter().all(|v| *v == -5), "{name}, {cap}: {buf:?}");
        }
        // No buffer at all, as the first call of a host has it.
        let mut needed = -777;
        let null = core::ptr::null_mut();
        assert_eq!(f(xs.as_ptr(), n, 4, b, null, 0, &mut needed), TOO_SMALL);
        assert_eq!(needed, 4, "{name}");
    }
    // A list of nothing succeeds at once, with nothing to write into and a capacity below zero.
    for (name, a) in [("list", 0), ("list", -3), ("handed_on", 0), ("itself", 0)] {
        let f: Arr = sym(&m, name);
        for cap in [0, -1, i32::MIN] {
            let mut needed = -777;
            let null = core::ptr::null_mut();
            let got = f(core::ptr::null(), 0, a, 9, null, cap, &mut needed);
            assert_eq!((got, needed), (0, 0), "{name}({a}), {cap}");
        }
    }
    // A failure comes first, whatever room there is, and writes neither the length nor an element.
    let fails: Arr = sym(&m, "fails");
    for (a, b, status) in [
        (0, 0, 0),
        (1, 0, BAD),
        (2, 0, OUT_OF_RANGE),
        (3, 1 << 20, OVERFLOW),
        (4, 0, OUT_OF_RANGE),
        (5, 0, BAD),
    ] {
        for cap in [0, 4, 6] {
            let (mut buf, mut needed) = ([-5; 6], -777);
            let got = fails(xs.as_ptr(), n, a, b, buf.as_mut_ptr(), cap, &mut needed);
            if status == 0 {
                assert_eq!((got, needed), (if cap < 4 { TOO_SMALL } else { 0 }, 4));
            } else {
                assert_eq!((got, needed, buf), (status, -777, [-5; 6]), "{a}, {cap}");
            }
        }
    }
    drop(m);
}

/// A host may hand the same memory in and out: a list is read before it is written there.
#[test]
fn a_returned_list_may_go_where_the_input_was() {
    let src = "export fn turned(xs: [i32], a: i32, b: i32) -> [i32]! {\n\
               let n = len(xs) let mut ys = xs\n\
               for i in 0..n { ys[i] = xs[n - 1 - i] }\n\
               return ys }";
    let (_out, m) = load(src, "same_memory");
    let f: Arr = sym(&m, "turned");
    let (mut both, mut needed) = ([1, 2, 3, 4], -777);
    let p = both.as_mut_ptr();
    assert_eq!(f(p.cast_const(), 4, 0, 0, p, 4, &mut needed), 0);
    assert_eq!((both, needed), ([4, 3, 2, 1], 4));
    drop(m);
}

/// Acceptance G.
#[test]
fn a_returned_list_belongs_to_whoever_receives_it() {
    let (_out, m) = load(RETURNS, "received_lists");
    let xs = [3, 1, 4];
    for (name, a, b, want) in [
        ("filled", 3, 1, Ok(vec![0, 1, 0])),
        ("from_filled", 3, 1, Ok(vec![0, 2, 0])),
        ("from_filled", 3, 3, Err(OUT_OF_RANGE)),
        ("from_filled", 3, -1, Err(OUT_OF_RANGE)),
        ("from_filled", -2, 0, Err(OUT_OF_RANGE)),
        ("one_down", 4, 2, Ok(vec![100, 1, -1, 3])),
        ("one_down", 2, 2, Err(OUT_OF_RANGE)),
        ("one_down", 0, 2, Err(OUT_OF_RANGE)),
        ("four_forms", 3, 2, Ok(vec![0, 1, 2])),
        ("four_forms", 3, 0, Err(OUT_OF_RANGE)),
        ("own_copy", 5, 9, Ok(vec![10, 9, 40, 3])),
    ] {
        assert_eq!(listed(&m, name, &xs, a, b), want, "{name}({a}, {b})");
    }
    assert_eq!(listed(&m, "four_forms", &[], 3, 2), Ok(vec![2, 1]));
    assert_eq!(listed(&m, "own_copy", &[], 3, 2), Err(OUT_OF_RANGE));

    type F = extern "C" fn(*const i32, i32, i32, i32, *mut i32) -> i32;
    for (name, a, b, want) in [
        ("number", 5, 1, (0, 1005)),
        ("number", 0, 1, (0, 0)),
        ("checked", 5, 4, (0, 5)),
        ("checked", 5, 5, (BAD, -777)),
        ("pair", 4, 0, (0, 1003)),
        ("pair", 0, 0, (OUT_OF_RANGE, -777)),
    ] {
        let f: F = sym(&m, name);
        let mut v = -777;
        let status = f(xs.as_ptr(), 3, a, b, &mut v);
        assert_eq!((status, v), want, "{name}({a}, {b})");
    }

    type Text = extern "C" fn(*const i32, i32, i32, i32, *mut u8, i32, *mut i32) -> i32;
    let text: Text = sym(&m, "text");
    let (mut buf, mut needed) = ([0xAAu8; 8], -777);
    let p = buf.as_mut_ptr();
    assert_eq!(text(xs.as_ptr(), 3, 12, 11, p, 8, &mut needed), 0);
    assert_eq!((&buf[..6], needed), (&b"11/12\0"[..], 6));
    drop(m);
}

/// Acceptance G, `return xs` beside an `out`, and the two element types that are not i32.
#[test]
fn an_out_and_the_other_element_types() {
    let (_out, m) = load(RETURNS, "typed_lists");
    type WithOut = extern "C" fn(*const i32, i32, i32, *mut i32, *mut i32, i32, *mut i32) -> i32;
    let with_out: WithOut = sym(&m, "with_out");
    let xs = [3, 1, 4];
    for (a, want, list) in [
        (0, (0, 3, 3), [3, 1, 4, -5]),
        (2, (0, 2, 2), [0, 1, -5, -5]),
    ] {
        let (mut buf, mut k, mut needed) = ([-5; 4], -777, -777);
        let status = with_out(xs.as_ptr(), 3, a, &mut k, buf.as_mut_ptr(), 4, &mut needed);
        assert_eq!(((status, k, needed), buf), (want, list), "{a}");
    }
    let (mut buf, mut k, mut needed) = ([-5; 4], -777, -777);
    let p = buf.as_mut_ptr();
    let status = with_out(xs.as_ptr(), 3, -1, &mut k, p, 4, &mut needed);
    assert_eq!((status, needed, buf), (BAD, -777, [-5; 4]));

    type Floats = extern "C" fn(*const f64, i32, f64, *mut f64, i32, *mut i32) -> i32;
    let floats: Floats = sym(&m, "floats");
    let (mut buf, mut needed) = ([-5.0; 4], -777);
    let p = buf.as_mut_ptr();
    let status = floats([0.5, 1e300, -0.0].as_ptr(), 3, 2.0, p, 3, &mut needed);
    assert_eq!((status, needed, buf), (0, 3, [1.0, 2e300, -0.0, -5.0]));
    assert!(buf[2].is_sign_negative());

    type Bools = extern "C" fn(*const bool, i32, *mut u8, i32, *mut i32) -> i32;
    let bools: Bools = sym(&m, "bools");
    let (mut buf, mut needed) = ([0xAAu8; 4], -777);
    let p = buf.as_mut_ptr();
    let status = bools([true, false, true].as_ptr(), 3, p, 4, &mut needed);
    assert_eq!((status, needed, buf), (0, 3, [0, 1, 0, 0xAA]));
    drop(m);
}

// ---- N. the example, against a model written on its own ----

type Orders<T> = extern "C" fn(
    *const i32,
    i32,
    *const i32,
    i32,
    *const i32,
    i32,
    *const i32,
    i32,
    *mut T,
    i32,
    *mut i32,
) -> i32;

/// Which orders are filled, by sorting; the module selects the largest again and again.
fn model_of_picking(
    stock: &[i32],
    items: &[i32],
    wanted: &[i32],
    urgency: &[i32],
) -> (Vec<bool>, Vec<i32>) {
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by_key(|&at| std::cmp::Reverse(urgency[at]));
    let (mut done, mut left) = (vec![false; items.len()], stock.to_vec());
    for at in order {
        let there = &mut left[items[at] as usize];
        if *there >= wanted[at] {
            *there -= wanted[at];
            done[at] = true;
        }
    }
    (done, left)
}

#[test]
fn the_picking_example_answers_as_a_model_written_on_its_own() {
    let (_out, m) = load(include_str!("../../../examples/picking.mls"), "picking");
    let picked: Orders<u8> = unsafe { std::mem::transmute(m.symbol(b"mlx_picked\0").unwrap()) };
    let stock_left: Orders<i32> =
        unsafe { std::mem::transmute(m.symbol(b"mlx_stock_left\0").unwrap()) };
    let ask = |stock: &[i32], items: &[i32], wanted: &[i32], urgency: &[i32]| {
        let len = |xs: &[i32]| xs.len() as i32;
        let (mut done, mut left) = (vec![9u8; items.len()], vec![-5; stock.len()]);
        let (mut many, mut kinds) = (-777, -777);
        let first = picked(
            stock.as_ptr(),
            len(stock),
            items.as_ptr(),
            len(items),
            wanted.as_ptr(),
            len(wanted),
            urgency.as_ptr(),
            len(urgency),
            done.as_mut_ptr(),
            len(items),
            &mut many,
        );
        let second = stock_left(
            stock.as_ptr(),
            len(stock),
            items.as_ptr(),
            len(items),
            wanted.as_ptr(),
            len(wanted),
            urgency.as_ptr(),
            len(urgency),
            left.as_mut_ptr(),
            len(stock),
            &mut kinds,
        );
        assert_eq!(first, second, "both ask the same function");
        if first == 0 {
            assert_eq!((many, kinds), (len(items), len(stock)));
            assert!(done.iter().all(|b| *b < 2), "{done:?}");
            Ok((done.iter().map(|b| *b == 1).collect::<Vec<_>>(), left))
        } else {
            assert_eq!((many, kinds), (-777, -777));
            assert!(done.iter().all(|b| *b == 9) && left.iter().all(|v| *v == -5));
            Err(first)
        }
    };

    // A fixed sequence, so that a failure can be repeated: 300 stocks of up to 4 items and up to
    // 12 orders, with few urgencies, so that equal ones are common.
    let mut state = 20_261_226u64;
    let mut below = |n: u64| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        ((state >> 33) % n) as i32
    };
    let (mut filled, mut refused) = (0, 0);
    for _ in 0..300 {
        let stock: Vec<i32> = (0..1 + below(4)).map(|_| below(12)).collect();
        let n = below(13);
        let items: Vec<i32> = (0..n).map(|_| below(stock.len() as u64)).collect();
        let wanted: Vec<i32> = (0..n).map(|_| 1 + below(5)).collect();
        let urgency: Vec<i32> = (0..n).map(|_| below(4) - 1).collect();
        let want = model_of_picking(&stock, &items, &wanted, &urgency);
        filled += want.0.iter().filter(|d| **d).count();
        refused += want.0.iter().filter(|d| !**d).count();
        assert_eq!(
            ask(&stock, &items, &wanted, &urgency),
            Ok(want),
            "{stock:?} {items:?} {wanted:?} {urgency:?}"
        );
    }
    println!("300 stocks: {filled} orders filled, {refused} not");
    assert!(filled > 100 && refused > 100, "{filled} {refused}");

    assert_eq!(ask(&[5], &[0], &[1, 1], &[1]), Err(1), "lengths");
    assert_eq!(ask(&[5], &[1], &[1], &[1]), Err(2), "no such item");
    assert_eq!(ask(&[5], &[-1], &[1], &[1]), Err(2), "no such item");
    assert_eq!(ask(&[5], &[0], &[0], &[1]), Err(3), "nothing wanted");
    drop(m);
}
