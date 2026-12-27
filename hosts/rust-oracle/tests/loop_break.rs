//! `break` — the VALUES, measured through a loaded module (`SPEC-break`).
//!
//! What the compiler refuses is in `compiler/tests/loop_break.rs`.
#![cfg(windows)]

use ml_oracle::Module;
use mlc::abi::{ML_ST_INDEX_OUT_OF_RANGE, ML_ST_OVERFLOW};
use mlc::emit::emit_artifacts;

mod common;

const RANGE: i32 = ML_ST_INDEX_OUT_OF_RANGE;
const OVER: i32 = ML_ST_OVERFLOW;

fn build(tag: &str, src: &str) -> (common::TempOut, Module) {
    let out = common::TempOut::new(&format!("break_{tag}"));
    let arts = emit_artifacts(src, "leaving", &out).unwrap_or_else(|e| panic!("emit {tag}: {e}"));
    let m = Module::load(arts.dll.to_str().unwrap()).expect("load leaving.dll");
    (out, m)
}

fn symbol(m: &Module, name: &str) -> *mut core::ffi::c_void {
    m.symbol(format!("mlx_{name}\0").as_bytes()).unwrap()
}

const UNTOUCHED: i32 = -777;

/// `(xs: [i32], a: i32) -> i32!`: the value, or the status with the out-param alone.
#[track_caller]
fn call(m: &Module, name: &str, xs: &[i32], a: i32) -> Result<i32, i32> {
    let f: extern "C" fn(*const i32, i32, i32, *mut i32) -> i32 =
        unsafe { std::mem::transmute(symbol(m, name)) };
    let mut v = UNTOUCHED;
    let status = f(xs.as_ptr(), xs.len() as i32, a, &mut v);
    if status == 0 {
        return Ok(v);
    }
    assert_eq!(v, UNTOUCHED, "{name} wrote its value and failed");
    Err(status)
}

// ---- A. the module of the SPEC ----

const SPEC_MODULE: &str = r#"
export fn settle_count(balances: [i32], unused: i32) -> i32! {
  let n = len(balances)
  let mut open = balances
  let mut count = 0
  while n > 0 {
    let mut debtor = 0
    let mut creditor = 0
    for i in 1..n {
      if open[i] < open[debtor] { debtor = i }
      if open[i] > open[creditor] { creditor = i }
    }
    if open[debtor] >= 0 || open[creditor] <= 0 { break }
    let paid = min(-open[debtor], open[creditor])
    open[debtor] = open[debtor] + paid
    open[creditor] = open[creditor] - paid
    count = count + 1
  }
  return count
}
"#;

/// The same rule, written here on its own: the largest debt pays the largest credit.
fn payments(balances: &[i32]) -> i32 {
    let mut open = balances.to_vec();
    let mut count = 0;
    while open.iter().any(|v| *v < 0) && open.iter().any(|v| *v > 0) {
        let (low, high) = (*open.iter().min().unwrap(), *open.iter().max().unwrap());
        let debtor = open.iter().position(|v| *v == low).unwrap();
        let creditor = open.iter().position(|v| *v == high).unwrap();
        let paid = (-low).min(high);
        open[debtor] += paid;
        open[creditor] -= paid;
        count += 1;
    }
    count
}

#[test]
fn the_module_of_the_spec_answers() {
    let (_out, m) = build("spec", SPEC_MODULE);
    let mut seen = std::collections::BTreeSet::new();
    for case in [
        &[][..],
        &[0],
        &[0, 0, 0],
        &[5, -5],
        &[30, -50, 20],
        &[-10, 40, -30],
        &[7, 7, 7, -21],
        &[1, 2, 3, -4, -1, -1],
        // All on one side: nobody to pay, or nobody to be paid.
        &[4, 9],
        &[-4, -9],
    ] {
        let want = payments(case);
        assert_eq!(call(&m, "settle_count", case, 0), Ok(want), "{case:?}");
        seen.insert(want);
    }
    assert!(seen.len() >= 4, "too few different answers: {seen:?}");
}

// ---- the example ----

#[test]
fn the_settlement_example_answers() {
    let (_out, m) = build("example", include_str!("../../../examples/settlement.mls"));
    let settle: extern "C" fn(*const i32, i32, *mut i32, i32, *mut i32) -> i32 =
        unsafe { std::mem::transmute(m.symbol(b"mlx_settle\0").unwrap()) };
    for (balances, status) in [
        (&[30, -50, 45, -25][..], 0),
        (&[0, 0][..], 0),
        (&[1, 1, 1, 1, -4][..], 0),
        (&[-4, 1, 1, 1, 1][..], 0),
        // The sum of these is outside i32 on the way.
        (&[i32::MAX, i32::MAX, -i32::MAX, -i32::MAX][..], 0),
        (&[][..], 1),
        (&[5, -4][..], 2),
    ] {
        let (mut buf, mut needed) = ([UNTOUCHED; 16], UNTOUCHED);
        let n = balances.len() as i32;
        let got = settle(balances.as_ptr(), n, buf.as_mut_ptr(), 16, &mut needed);
        assert_eq!(got, status, "{balances:?}");
        if status != 0 {
            assert_eq!((needed, buf), (UNTOUCHED, [UNTOUCHED; 16]));
            continue;
        }
        // Whoever pays whom, everybody ends at 0, in as many payments as the rule takes.
        let mut open: Vec<i64> = balances.iter().map(|v| i64::from(*v)).collect();
        let paid = buf[..needed as usize].chunks(3);
        assert_eq!(paid.len() as i32, payments(balances), "{balances:?}");
        for p in paid {
            assert!(p[2] > 0, "{balances:?} {p:?}");
            open[p[0] as usize] += i64::from(p[2]);
            open[p[1] as usize] -= i64::from(p[2]);
        }
        assert!(open.iter().all(|v| *v == 0), "{balances:?} {open:?}");
    }

    for (bills, money, want) in [
        (&[30, 50, 40, 5][..], 100, 2),
        (&[30, 50, 40, 5][..], 29, 0),
        (&[30, 50, 40, 5][..], 125, 4),
        (&[][..], 9, 0),
        (&[0, 0][..], -1, 0),
    ] {
        let covered: extern "C" fn(*const i32, i32, i32, *mut i32) -> i32 =
            unsafe { std::mem::transmute(m.symbol(b"mlx_covered\0").unwrap()) };
        let mut v = UNTOUCHED;
        let status = covered(bills.as_ptr(), bills.len() as i32, money, &mut v);
        assert_eq!((status, v), (0, want), "{bills:?}");
    }
}

// ---- A. every pass a loop can end on, in every branch ----

const PASSES: &str = r#"
// The passes that ran to their end, then the ones that began.
export fn in_for(xs: [i32], stop: i32) -> i32! {
  let mut began = 0
  let mut ended = 0
  for i in 0..len(xs) {
    began = began + 1
    if xs[i] == stop { break }
    ended = ended + 1
  }
  return ended * 100 + began
}

export fn in_while(xs: [i32], stop: i32) -> i32! {
  let mut began = 0
  let mut ended = 0
  while ended < len(xs) {
    began = began + 1
    if xs[ended] == stop { break }
    ended = ended + 1
  }
  return ended * 100 + began
}

export fn in_while_true(xs: [i32], stop: i32) -> i32! {
  let mut began = 0
  let mut ended = 0
  while true {
    if ended == len(xs) { break }
    began = began + 1
    if xs[ended] == stop { break }
    ended = ended + 1
  }
  return ended * 100 + began
}

// 1, 2 and 3 end it, each in a branch of its own, and leave their mark.
export fn by_branch(xs: [i32], a: i32) -> i32! {
  let mut mark = 0
  for i in 0..len(xs) {
    if xs[i] == 1 {
      mark = mark + 1000
      break
    } else if xs[i] == 2 {
      mark = mark + 2000
      break
    } else {
      if xs[i] != 3 { mark = mark + 1 } else {
        mark = mark + 3000
        break
      }
    }
    mark = mark + 10
  }
  return mark
}

// The end of i32: the range is not finished by a step that wraps.
export fn at_the_edge(xs: [i32], a: i32) -> i32! {
  let mut last = 0
  for i in 2147483640..2147483647 {
    last = i
    if i == a { break }
  }
  return last
}
"#;

#[test]
fn a_loop_ends_on_the_pass_that_breaks() {
    let (_out, m) = build("passes", PASSES);
    let xs = [4, 5, 6, 7];
    for f in ["in_for", "in_while", "in_while_true"] {
        for (stop, want) in [(4, 1), (5, 102), (6, 203), (7, 304), (9, 404)] {
            assert_eq!(call(&m, f, &xs, stop), Ok(want), "{f} {stop}");
        }
        assert_eq!(call(&m, f, &[], 4), Ok(0), "{f}, no pass at all");
    }
    for (xs, want) in [
        (&[0, 0, 1, 0][..], 1022),
        (&[0, 2, 1][..], 2011),
        (&[3, 1][..], 3000),
        (&[0, 0][..], 22),
    ] {
        assert_eq!(call(&m, "by_branch", xs, 0), Ok(want), "{xs:?}");
    }
    for (a, want) in [
        (2147483640, 2147483640),
        (2147483646, 2147483646),
        (0, 2147483646),
    ] {
        assert_eq!(call(&m, "at_the_edge", &[], a), Ok(want));
    }
}

// ---- B. the innermost loop, and no other ----

const NESTED: &str = r#"
// Each inner loop is a digit: how far it got. What follows it runs, and so does the outer loop.
export fn while_in_for(xs: [i32], stop: i32) -> i32! {
  let mut t = 0
  for i in 0..3 {
    let mut j = 0
    while j < len(xs) {
      if xs[j] == stop + i { break }
      j = j + 1
    }
    t = t * 10 + j
  }
  return t
}

export fn for_in_while(xs: [i32], stop: i32) -> i32! {
  let mut t = 0
  let mut i = 0
  while i < 3 {
    let mut n = 0
    for j in 0..len(xs) {
      if xs[j] == stop + i { break }
      n = n + 1
    }
    t = t * 10 + n
    i = i + 1
  }
  return t
}

// The outer one breaks after an inner loop that is over.
export fn outer(xs: [i32], stop: i32) -> i32! {
  let mut t = 0
  for i in 0..9 {
    for j in 0..5 {
      if j == 2 { break }
      t = t + 1
    }
    if i == stop { break }
    t = t + 100
  }
  return t
}
"#;

#[test]
fn only_the_innermost_loop_ends() {
    let (_out, m) = build("nested", NESTED);
    let xs = [4, 5, 6, 7];
    for f in ["while_in_for", "for_in_while"] {
        for (stop, want) in [(4, 12), (5, 123), (6, 234), (3, 401), (20, 444)] {
            assert_eq!(call(&m, f, &xs, stop), Ok(want), "{f} {stop}");
        }
    }
    for (stop, want) in [(0, 2), (1, 104), (8, 818), (9, 918)] {
        assert_eq!(call(&m, "outer", &[], stop), Ok(want), "{stop}");
    }
}

// ---- C. what a loop that ended does not compute ----

const NOTHING_AFTER: &str = r#"
// The rest of the pass reads xs[a] and the condition reads xs[i].
export fn reads(xs: [i32], a: i32) -> i32! {
  let mut i = 0
  while xs[i] != 99 {
    i = i + 1
    if i == len(xs) { break }
    let far = xs[a]
  }
  return i
}

export fn overflows(xs: [i32], a: i32) -> i32! {
  let mut i = 0
  while a * xs[i] != 7 {
    i = 1
    if xs[0] == 1 { break }
    let far = a * 2
  }
  return i
}

// The next pass of a `for` would read past the end.
export fn next_pass(xs: [i32], a: i32) -> i32! {
  let mut t = 0
  for i in 0..a {
    t = t + xs[i]
    if i + 1 == len(xs) { break }
  }
  return t
}
"#;

#[test]
fn nothing_of_a_loop_is_computed_after_its_break() {
    let (_out, m) = build("after", NOTHING_AFTER);
    // One element: the first pass breaks, before `xs[a]` and before the condition's `xs[1]`.
    assert_eq!(call(&m, "reads", &[5], 1000), Ok(1));
    // The same function does fail when it goes on, so the reads are there.
    assert_eq!(call(&m, "reads", &[5, 6], 1000), Err(RANGE));
    assert_eq!(call(&m, "reads", &[], 0), Err(RANGE));

    let big = i32::MAX;
    assert_eq!(call(&m, "overflows", &[1, 1], big), Ok(1));
    assert_eq!(call(&m, "overflows", &[0, 0], big), Err(OVER));
    // The condition is not asked again: xs[1] does not exist.
    assert_eq!(call(&m, "overflows", &[1], big), Ok(1));

    assert_eq!(call(&m, "next_pass", &[3, 4, 5], big), Ok(12));
    assert_eq!(call(&m, "next_pass", &[], 1), Err(RANGE));
}

// ---- D. an `out`, a list and a text around a loop that breaks ----

const AROUND: &str = r#"
export fn first_above(xs: [i32], a: i32, out place: i32) -> i32! {
  let mut found = -1
  for i in 0..len(xs) {
    if xs[i] > a {
      place = i
      if i > 2 { return 9 }
      found = i
    } else { break }
  }
  place = found
  return len(xs)
}

// A list made in the pass that breaks is given back, and the elements written before it stay.
export fn until(xs: [i32], a: i32) -> [i32]! {
  let mut kept = [0; len(xs)]
  let mut n = 0
  for i in 0..len(xs) {
    let mut copy = xs
    copy[i] = copy[i] * 2
    if xs[i] == a { break }
    kept[i] = copy[i]
    n = n + 1
  }
  result n
  for i in 0..n {
    result[i] = kept[i]
    if i == 2 { break }
  }
}

export fn word(xs: [i32], a: i32) -> string! {
  while true {
    if len(xs) == a { break }
    return "other"
  }
  return "as many as " + a as string
}
"#;

#[test]
fn an_out_a_list_and_a_text_around_a_break() {
    let (_out, m) = build("around", AROUND);
    let f: extern "C" fn(*const i32, i32, i32, *mut i32, *mut i32) -> i32 =
        unsafe { std::mem::transmute(symbol(&m, "first_above")) };
    for (xs, want) in [
        (&[5, 6, 1, 7][..], (1, 4)),
        (&[1, 6][..], (-1, 2)),
        (&[5, 6, 7, 8, 9][..], (3, 9)),
        (&[][..], (-1, 0)),
    ] {
        let (mut at, mut v) = (UNTOUCHED, UNTOUCHED);
        assert_eq!(f(xs.as_ptr(), xs.len() as i32, 2, &mut at, &mut v), 0);
        assert_eq!((at, v), want, "{xs:?}");
    }

    let f: extern "C" fn(*const i32, i32, i32, *mut i32, i32, *mut i32) -> i32 =
        unsafe { std::mem::transmute(symbol(&m, "until")) };
    for (xs, a, want) in [
        (&[1, 2, 3, 9, 5][..], 9, &[2, 4, 6][..]),
        (&[9, 1][..], 9, &[][..]),
        (&[1, 2][..], 9, &[2, 4][..]),
        // The loop that fills the result breaks too, and what it did not write is 0.
        (&[1, 2, 3, 4, 5][..], 9, &[2, 4, 6, 0, 0][..]),
    ] {
        let (mut buf, mut needed) = ([UNTOUCHED; 8], UNTOUCHED);
        assert_eq!(
            f(
                xs.as_ptr(),
                xs.len() as i32,
                a,
                buf.as_mut_ptr(),
                8,
                &mut needed
            ),
            0
        );
        assert_eq!(&buf[..needed as usize], want, "{xs:?} {a}");
    }

    let f: extern "C" fn(*const i32, i32, i32, *mut u8, i32, *mut i32) -> i32 =
        unsafe { std::mem::transmute(symbol(&m, "word")) };
    for (a, want) in [(2, &b"as many as 2\0"[..]), (3, &b"other\0"[..])] {
        let (mut buf, mut needed) = ([0u8; 32], UNTOUCHED);
        let status = f([1, 1].as_ptr(), 2, a, buf.as_mut_ptr(), 32, &mut needed);
        assert_eq!((status, &buf[..needed as usize]), (0, want));
    }
}

/// A list made in a pass that breaks is freed: this would hold 8 GB if each stayed.
#[test]
fn a_list_of_the_pass_that_breaks_is_given_back() {
    let (_out, m) = build(
        "memory",
        "export fn f(xs: [i32], a: i32) -> i32! {\n\
           let mut t = 0\n\
           for i in 0..a {\n\
             while true {\n\
               let mut big = [i; 1000000]\n\
               t = t + big[999999] - i + 1\n\
               break\n\
             }\n\
           }\n\
           return t\n\
         }",
    );
    assert_eq!(call(&m, "f", &[], 2000), Ok(2000));
}
