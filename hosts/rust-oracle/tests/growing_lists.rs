//! `push(xs, v)` — the VALUES, the order and the statuses, measured through a loaded module
//! (`SPEC-growing-lists`).
//!
//! What the compiler refuses is in `compiler/tests/growing_lists.rs`, and the memory is measured
//! with that of every other list in `module_lists.rs`.
#![cfg(windows)]

use core::ffi::c_void;

use ml_oracle::{pe, Module};
use mlc::abi::{
    ML_ST_INDEX_OUT_OF_RANGE as OUT_OF_RANGE, ML_ST_INSUFFICIENT_BUFFER as TOO_SMALL,
    ML_ST_OVERFLOW as OVERFLOW,
};
use mlc::emit::emit_artifacts;

mod common;

/// Every export here takes `(xs, xs_len, a, b)` and gives an array of i32.
const SRC: &str = r#"
error BAD = 7
fn upto(n: i32) -> [i32]! { let mut ys = [0; 0] for i in 0..n { push(ys, i) } return ys }
fn filled(n: i32) -> [i32]! { result n for i in 0..n { result[i] = 10 + i } }
fn sum(xs: [i32]) -> i32! { let mut t = 0 for i in 0..len(xs) { t = t + xs[i] } return t }

// ---- B. where a list can come from, and the three types ----
export fn from_none(xs: [i32], a: i32, b: i32) -> [i32]! {
  let mut ys = [0; 0]
  for i in 0..a { push(ys, i * b) }
  return ys
}
export fn from_length(xs: [i32], a: i32, b: i32) -> [i32]! {
  let mut ys = [-1; a]
  for i in 0..b { push(ys, i) }
  return ys
}
export fn from_copy(xs: [i32], a: i32, b: i32) -> [i32]! {
  let mut ys = xs
  let zs = ys
  let mut other = ys
  for i in 0..a { push(ys, i) }
  push(other, b)
  if len(ys) > 0 { ys[0] = 99 }
  for i in 0..len(zs) { push(ys, zs[i]) }
  for i in 0..len(other) { push(ys, other[i]) }
  return ys
}
export fn from_call(xs: [i32], a: i32, b: i32) -> [i32]! {
  let mut ys = try upto(a)
  push(ys, -1)
  let mut zs = try filled(b)
  push(zs, -2)
  for i in 0..len(zs) { push(ys, zs[i]) }
  return ys
}
export fn floats(xs: [i32], a: i32, b: i32) -> [f64]! {
  let mut ys = [0.0; 0]
  for i in 0..a { push(ys, i as f64 / 4.0) }
  return ys
}
export fn bools(xs: [i32], a: i32, b: i32) -> [bool]! {
  let mut ys = [false; 0]
  for i in 0..a { push(ys, i % b == 0) }
  return ys
}
export fn given_away(xs: [i32], a: i32, b: i32) -> [i32]! {
  let mut ys = [1; a]
  push(ys, 2)
  ys = xs
  push(ys, 3)
  ys = [4; b]
  push(ys, 5)
  return ys
}

// ---- C. order ----
export fn reads_before(xs: [i32], a: i32, b: i32) -> [i32]! {
  let mut ys = xs
  for i in 0..a { push(ys, ys[i]) push(ys, len(ys)) }
  return ys
}
export fn value_fails(xs: [i32], a: i32, b: i32) -> [i32]! {
  let mut ys = xs
  push(ys, ys[a] * b)
  return ys
}
export fn after_result(xs: [i32], a: i32, b: i32) -> [i32]! {
  result a
  let mut ys = [0; 0]
  for i in 0..b { push(ys, i * i) }
  for i in 0..a { result[i] = ys[i] }
}

// ---- D. the length that changes ----
export fn for_ends(xs: [i32], a: i32, b: i32) -> [i32]! {
  let mut ys = xs
  for i in 0..len(ys) { push(ys, ys[i] * 10) }
  for i in len(ys) - 1..len(ys) { push(ys, i) }
  return ys
}
export fn while_asks(xs: [i32], a: i32, b: i32) -> [i32]! {
  let mut ys = [1; 1]
  while len(ys) < a { push(ys, ys[len(ys) - 1] * 2) }
  return ys
}
export fn new_length(xs: [i32], a: i32, b: i32) -> [i32]! {
  let mut ys = [0; 0]
  for i in 0..a {
    push(ys, 0)
    ys[len(ys) - 1] = len(ys) * 100 + i
    ys[i] = ys[i] + 1
    let t = try sum(ys)
    if t < 0 { fail BAD }
  }
  return ys
}
export fn at_the_edge(xs: [i32], a: i32, b: i32) -> [i32]! {
  let mut ys = [0; 0]
  for i in 0..a { push(ys, i) }
  let v = ys[b]
  ys[b] = v + 1
  return ys
}
// Two lists that grow by turns, and one that starts again on each pass.
export fn by_turns(xs: [i32], a: i32, b: i32) -> [i32]! {
  let mut even = [0; 0]
  let mut odd = [0; 0]
  for i in 0..a {
    if i % 2 == 0 { push(even, i) } else { push(odd, i) }
    let mut own = [i; 1]
    push(own, i)
    if len(own) != 2 { fail BAD }
  }
  for i in 0..len(odd) { push(even, odd[i]) }
  return even
}
"#;

type F<T> = extern "C" fn(*const i32, i32, i32, i32, *mut T, i32, *mut i32) -> i32;

struct Host {
    m: Module,
    _out: common::TempOut,
}

impl Host {
    fn new(tag: &str) -> Host {
        let out = common::TempOut::new(tag);
        let arts = emit_artifacts(SRC, tag, &out).unwrap_or_else(|e| panic!("{e}"));
        let m = Module::load(arts.dll.to_str().unwrap()).expect("load the module");
        Host { m, _out: out }
    }

    fn f<T>(&self, name: &str) -> F<T> {
        let p = self
            .m
            .symbol(format!("mlx_{name}\0").as_bytes())
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(size_of::<F<T>>(), size_of::<*mut c_void>());
        unsafe { std::mem::transmute_copy(&p) }
    }

    /// Acceptance H on every call: the length first, then a buffer one too short, a negative
    /// capacity, and one that fits, with a spare element that nobody may touch.
    fn ask<T: Copy + PartialEq + core::fmt::Debug>(
        &self,
        name: &str,
        xs: &[i32],
        a: i32,
        b: i32,
        spare: T,
    ) -> Result<Vec<T>, i32> {
        let f = self.f::<T>(name);
        let before = xs.to_vec();
        let call = |buf: *mut T, cap: i32| {
            let mut needed = -777;
            let status = f(xs.as_ptr(), xs.len() as i32, a, b, buf, cap, &mut needed);
            assert_eq!(xs, before, "{name} changed the host's array");
            (status, needed)
        };
        let (status, needed) = call(core::ptr::null_mut(), 0);
        if status != 0 && status != TOO_SMALL {
            assert_eq!(needed, -777, "{name} failed and wrote a length");
            let mut buf = [spare; 64];
            assert_eq!(call(buf.as_mut_ptr(), 64), (status, -777), "{name}");
            assert_eq!(buf, [spare; 64], "{name} failed and wrote elements");
            return Err(status);
        }
        assert_eq!(status == 0, needed == 0, "{name}: {status}, {needed}");
        let mut buf = vec![spare; needed as usize + 1];
        for cap in [needed - 1, -1, i32::MIN] {
            let want = if needed == 0 { 0 } else { TOO_SMALL };
            assert_eq!(call(buf.as_mut_ptr(), cap), (want, needed), "{name}");
            assert!(buf.iter().all(|v| *v == spare), "{name} wrote at {cap}");
        }
        assert_eq!(call(buf.as_mut_ptr(), needed), (0, needed), "{name}");
        assert_eq!(buf.pop(), Some(spare), "{name} wrote past the end");
        Ok(buf)
    }

    #[track_caller]
    fn same(&self, name: &str, xs: &[i32], a: i32, b: i32, want: Result<Vec<i32>, i32>) {
        let got = self.ask::<i32>(name, xs, a, b, -5_555);
        assert_eq!(got, want, "{name}({xs:?}, {a}, {b})");
    }
}

/// The lengths around which a list has to move: each capacity it may have had, and its
/// neighbours. The last is past every one below a thousand.
fn lengths() -> impl Iterator<Item = i32> {
    (0..=40).chain([
        63, 64, 65, 127, 128, 129, 255, 256, 257, 511, 512, 513, 1000,
    ])
}

/// Acceptance B.
#[test]
fn a_list_grows_from_wherever_it_came() {
    let h = Host::new("push_from");
    let xs = [3, 1, 4];
    for n in lengths() {
        h.same("from_none", &xs, n, 3, Ok((0..n).map(|i| i * 3).collect()));
        for start in [0, 1, 7, 8, 9, 16] {
            let mut want = vec![-1; start as usize];
            want.extend(0..n);
            h.same("from_length", &xs, start, n, Ok(want));
        }
        for xs in [&[][..], &[5], &xs] {
            let mut want: Vec<i32> = xs.iter().copied().chain(0..n).collect();
            if let Some(first) = want.first_mut() {
                *first = 99;
            }
            want.extend(xs);
            want.extend(xs);
            want.push(6);
            h.same("from_copy", xs, n, 6, Ok(want));
        }
        let mut want: Vec<i32> = (0..n).chain([-1]).collect();
        want.extend((0..4).map(|i| 10 + i).chain([-2]));
        h.same("from_call", &xs, n, 4, Ok(want));
        let want: Vec<f64> = (0..n).map(|i| f64::from(i) / 4.0).collect();
        assert_eq!(h.ask("floats", &xs, n, 0, -0.5), Ok(want));
        let want: Vec<u8> = (0..n).map(|i| u8::from(i % 3 == 0)).collect();
        assert_eq!(h.ask("bools", &xs, n, 3, 0xAAu8), Ok(want));
        let want: Vec<i32> = [4].repeat(n as usize).into_iter().chain([5]).collect();
        h.same("given_away", &xs, n, n, Ok(want));
    }
    // A negative length is none, as in `[v; n]`.
    h.same("from_length", &xs, -3, 2, Ok(vec![0, 1]));
}

/// Acceptance C: the value is computed from the list as it was, and a value that fails leaves
/// nothing behind.
#[test]
fn the_value_comes_before_the_growing() {
    let h = Host::new("push_order");
    for n in lengths() {
        let xs = [7, 8];
        let mut want = xs.to_vec();
        for i in 0..n as usize {
            want.push(want[i]);
            want.push(want.len() as i32);
        }
        h.same("reads_before", &xs, n, 0, Ok(want));
    }
    // One element, and eight: with and without room for another.
    for len in [1usize, 8] {
        let xs = vec![1 << 20; len];
        let n = len as i32;
        for (a, b, want) in [
            (n, 1, Err(OUT_OF_RANGE)),
            (-1, 1, Err(OUT_OF_RANGE)),
            (0, 1 << 20, Err(OVERFLOW)),
        ] {
            h.same("value_fails", &xs, a, b, want);
        }
        let want = xs.iter().copied().chain([2 << 20]).collect();
        h.same("value_fails", &xs, 0, 2, Ok(want));
    }
}

/// Acceptance D.
#[test]
fn everything_after_a_push_sees_the_new_length() {
    let h = Host::new("push_length");
    for n in lengths() {
        let xs: Vec<i32> = (1..=n).collect();
        if n > 0 {
            let mut want: Vec<i32> = xs
                .iter()
                .copied()
                .chain(xs.iter().map(|x| x * 10))
                .collect();
            want.push(2 * n - 1);
            h.same("for_ends", &xs, 0, 0, Ok(want));
        }
        let want = (0..n).map(|i| (i + 1) * 100 + i + 1).collect();
        h.same("new_length", &xs, n, 0, Ok(want));
        let want = (0..n).step_by(2).chain((1..n).step_by(2)).collect();
        h.same("by_turns", &xs, n, 0, Ok(want));
        // The last element is there and the next is not, although there is room for it.
        let mut want: Vec<i32> = (0..n).collect();
        if let Some(last) = want.last_mut() {
            *last += 1;
            h.same("at_the_edge", &xs, n, n - 1, Ok(want));
        }
        h.same("at_the_edge", &xs, n, n, Err(OUT_OF_RANGE));
        h.same("at_the_edge", &xs, n, -1, Err(OUT_OF_RANGE));
    }
    for n in 0..=31 {
        let want = (0..n.max(1)).map(|i| 1 << i).collect();
        h.same("while_asks", &[], n, 0, Ok(want));
    }
    h.same("while_asks", &[], 32, 0, Err(OVERFLOW));
}

/// A list that grows after `result n` is not the one the host gets. `ask` is not for this: with
/// no room the call returns before the loop, and a failure after it has written the length.
#[test]
fn a_push_after_result_leaves_the_declared_length() {
    let h = Host::new("push_after_result");
    let f = h.f::<i32>("after_result");
    for (a, b, cap, status) in [
        (3, 3, 5, 0),
        (3, 20, 5, 0),
        (0, 20, 5, 0),
        (3, 2, 5, OUT_OF_RANGE),
        (3, 20, 2, TOO_SMALL),
        (3, 50_000, 5, OVERFLOW),
    ] {
        let (mut buf, mut needed) = ([-1; 6], -777);
        let got = f([].as_ptr(), 0, a, b, buf.as_mut_ptr(), cap, &mut needed);
        assert_eq!((got, needed), (status, a), "after_result({a}, {b}), {cap}");
        if status == 0 {
            let want: Vec<i32> = (0..a).map(|i| i * i).chain([-1; 6]).take(6).collect();
            assert_eq!(buf[..], want);
        }
    }
}

/// Acceptance K: growing takes nothing from Windows that making a list does not.
#[test]
fn a_push_adds_no_import() {
    let imports = |tag: &str, stmts: &str| {
        let out = common::TempOut::new(tag);
        let src =
            format!("export fn f(xs: [i32]) -> i32! {{ let mut ys = xs {stmts} return len(ys) }}");
        let arts = emit_artifacts(&src, tag, &out).expect("emit");
        let mut found = pe::read_imports(&arts.dll).expect("read the imports");
        found.sort();
        found
    };
    assert_eq!(
        imports("push_with", "push(ys, 1)"),
        imports("push_without", "ys[0] = 1")
    );
}
