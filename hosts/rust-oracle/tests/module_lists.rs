//! Lists that live inside the module — the VALUES, the memory and the statuses, measured through a
//! loaded module (`SPEC-module-lists`).
//!
//! What the compiler refuses is in `compiler/tests/module_lists.rs`. A host sees no list: each
//! case is an export that makes some and reports what is in them.
//!
//! The memory is measured in a child process, because the heap a module takes a list from is the
//! process's own and the other tests of this binary use it at the same time.
#![cfg(windows)]

use core::ffi::c_void;
use std::time::Duration;

use ml_oracle::{pe, Module};
use mlc::abi::{
    ML_ST_INDEX_OUT_OF_RANGE as OUT_OF_RANGE, ML_ST_INSUFFICIENT_BUFFER as TOO_SMALL,
    ML_ST_OUT_OF_MEMORY as OUT_OF_MEMORY, ML_ST_OVERFLOW as OVERFLOW,
};
use mlc::emit::emit_artifacts;

mod common;

const BAD: i32 = 7;

/// Every export here takes `(xs, xs_len, a, b)`, so one Rust type calls them all.
const VALUES: &str = r#"
error BAD = 7
fn sum(xs: [i32]) -> i32! { let mut t = 0 for i in 0..len(xs) { t = t + xs[i] } return t }
fn last(xs: [i32]) -> i32! { return xs[len(xs) - 1] }

// ---- B. making, writing, copying, replacing ----
export fn made(xs: [i32], a: i32, b: i32) -> i32! {
  let ys = [a; b]
  let t = try sum(ys)
  return len(ys) * 1000 + t
}
export fn floats(xs: [i32], a: i32, b: i32) -> i32! {
  let mut ys = [0.5; 4]
  ys[2] = ys[2] + a as f64
  return ((ys[0] + ys[1] + ys[2] + ys[3]) * 10.0) as i32
}
export fn bools(xs: [i32], a: i32, b: i32) -> i32! {
  let mut on = [true; 5]
  on[a] = false
  let mut n = 0
  for i in 0..len(on) { if on[i] { n = n * 10 + i } }
  return n
}
export fn copied(xs: [i32], a: i32, b: i32) -> i32! {
  let mut ys = xs
  let zs = ys
  ys[0] = a
  return (xs[0] * 100 + ys[0]) * 100 + zs[0]
}
export fn replaced(xs: [i32], a: i32, b: i32) -> i32! {
  let mut ys = [1; 3]
  let t = try sum(ys)
  ys = [a; b]
  let filled = try sum(ys)
  ys = xs
  ys[0] = 9
  let copied = try sum(ys)
  ys = ys
  let same = try sum(ys)
  return ((t * 100 + filled) * 100 + copied) * 100 + same
}
// A list is the caller's to change; whoever is given it only reads.
export fn passed(xs: [i32], a: i32, b: i32) -> i32! {
  let mut ys = [a; 3]
  let before = try last(ys)
  ys[2] = b
  let after = try last(ys)
  return before * 100 + after
}
export fn sieve(xs: [i32], a: i32, b: i32) -> i32! {
  let mut composite = [false; a]
  let mut n = 0
  for i in 2..a {
    if !composite[i] {
      n = n + 1
      let mut k = i * 2
      while k < a { composite[k] = true k = k + i }
    }
  }
  return n
}
// Each pass has a list of its own.
export fn fresh_each_pass(xs: [i32], a: i32, b: i32) -> i32! {
  let mut t = 0
  for i in 0..a { let mut ys = [i; 2] ys[0] = ys[0] + 1 t = t * 10 + ys[0] + ys[1] }
  return t
}

// ---- C. out of range ----
export fn read_at(xs: [i32], a: i32, b: i32) -> i32! { let ys = [5; a] return ys[b] }
export fn write_at(xs: [i32], a: i32, b: i32) -> i32! {
  let mut ys = [5; a]
  ys[b] = 6
  return try sum(ys)
}
// The index is computed and judged before the value: `xs[99]` never runs, nor does the overflow.
export fn index_first(xs: [i32], a: i32, b: i32) -> i32! {
  let mut ys = [5; 3]
  ys[a] = b * b
  return ys[a]
}
export fn index_overflows(xs: [i32], a: i32, b: i32) -> i32! {
  let mut ys = [5; 3]
  ys[a * a] = xs[99]
  return 0
}
// The first value is computed before the length.
export fn value_then_length(xs: [i32], a: i32, b: i32) -> i32! {
  let ys = [xs[a]; b * b]
  return len(ys)
}
export fn exact(xs: [i32], a: i32, b: i32) -> i32! { let ys = [a; 2] return ys[1] * b / a }

// ---- K. names, and what else stands beside a list ----
export fn names(xs: [i32], a: i32, b: i32) -> i32! {
  let ys = [a; 2]
  let ys_len = 40
  let mut result = [b; 1]
  result[0] = result[0] + 1
  return ys_len * 100 + len(ys) * 10 + result[0]
}
export fn two_meanings(xs: [i32], a: i32, b: i32) -> i32! {
  if a > 0 { let ys = [a; 3] return try sum(ys) }
  let ys = a - 1
  return ys
}
fn split(xs: [i32]) -> (low: i32, high: i32)! {
  let mut ys = xs
  if ys[0] > ys[1] { let t = ys[0] ys[0] = ys[1] ys[1] = t }
  return (ys[0], ys[1])
}
fn has(xs: [i32], v: i32)! {
  let ys = xs
  for i in 0..len(ys) { if ys[i] == v { return } }
  fail BAD
}
export fn receivers(xs: [i32], a: i32, b: i32) -> i32! {
  let ys = xs
  try has(ys, a)
  let (low, high) = try split(ys)
  return low * 100 + high
}

// ---- J. what stands only in a list ----
fn thousand(n: i32) -> i32 { return n * 1000 }
export fn halves(xs: [i32], a: i32, b: i32) -> i32! {
  let mut ys = [ceil(a as f64 / 2.0) as i32; floor(b as f64 / 2.0) as i32]
  ys[round(0.4) as i32] = 1
  let t = try sum(ys)
  return len(ys) * 100 + t
}
export fn helper_length(xs: [i32], a: i32, b: i32) -> i32! { let ys = [1; thousand(a)] return len(ys) }
"#;

type F = extern "C" fn(*const i32, i32, i32, i32, *mut i32) -> i32;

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

/// `(status, value)`; the value is -777 when the module did not write one.
fn ask(m: &Module, name: &str, xs: &[i32], a: i32, b: i32) -> (i32, i32) {
    let f: F = sym(m, name);
    let before = xs.to_vec();
    let mut v = -777;
    let status = f(xs.as_ptr(), xs.len() as i32, a, b, &mut v);
    assert_eq!(xs, before, "{name} changed the host's array");
    (status, v)
}

/// Acceptance B, J and K. `ask` also compares the host's array with what it was: a copy that
/// shared its elements would show there.
#[test]
fn lists_hold_what_was_put_in_them() {
    let (_out, m) = load(VALUES, "lists_values");
    let xs = [3, 1, 4];
    for (name, a, b, want) in [
        ("made", 5, 3, 3015),
        ("made", 5, 0, 0),
        ("made", 5, -4, 0),
        ("floats", 2, 0, 40),
        ("bools", 0, 0, 1234),
        ("bools", 3, 0, 124),
        ("copied", 8, 0, 30803),
        ("replaced", 2, 5, 3_10_14_14),
        ("passed", 6, 2, 602),
        ("sieve", 100, 0, 25),
        ("sieve", 0, 0, 0),
        ("fresh_each_pass", 4, 0, 1357),
        ("exact", 1_000_000, 1_000_000, 1_000_000),
        ("names", 1, 3, 4024),
        ("two_meanings", 4, 0, 12),
        ("two_meanings", 0, 0, -1),
        ("receivers", 4, 0, 103),
        ("halves", 5, 7, 307),
        ("helper_length", 2, 0, 2000),
    ] {
        assert_eq!(ask(&m, name, &xs, a, b), (0, want), "{name}({a}, {b})");
    }
    assert_eq!(ask(&m, "receivers", &xs, 5, 0), (BAD, -777));
    assert_eq!(
        ask(&m, "helper_length", &xs, 3_000_000, 0),
        (OVERFLOW, -777)
    );
    // An array of nothing, by NULL: a copy of it is an empty list.
    let f: F = sym(&m, "copied");
    let mut v = -777;
    assert_eq!(f(core::ptr::null(), 0, 1, 1, &mut v), OUT_OF_RANGE);
    drop(m);
}

/// Acceptance C.
#[test]
fn an_index_outside_a_list_is_minus_two() {
    let (_out, m) = load(VALUES, "lists_range");
    let xs = [3, 1, 4];
    for (name, a, b, want) in [
        ("read_at", 3, 0, Ok(5)),
        ("read_at", 3, 2, Ok(5)),
        ("read_at", 3, 3, Err(OUT_OF_RANGE)),
        ("read_at", 3, -1, Err(OUT_OF_RANGE)),
        ("read_at", 0, 0, Err(OUT_OF_RANGE)),
        ("read_at", -5, 0, Err(OUT_OF_RANGE)),
        ("read_at", 3, i32::MIN, Err(OUT_OF_RANGE)),
        ("write_at", 3, 0, Ok(16)),
        ("write_at", 3, 2, Ok(16)),
        ("write_at", 3, 3, Err(OUT_OF_RANGE)),
        ("write_at", 3, -1, Err(OUT_OF_RANGE)),
        ("write_at", 0, 0, Err(OUT_OF_RANGE)),
        ("write_at", -5, 0, Err(OUT_OF_RANGE)),
        ("index_first", 1, 9, Ok(81)),
        ("index_first", 1, 1 << 20, Err(OVERFLOW)),
        ("index_first", 3, 1 << 20, Err(OUT_OF_RANGE)),
        ("index_overflows", 1 << 20, 0, Err(OVERFLOW)),
        ("index_overflows", 1, 0, Err(OUT_OF_RANGE)),
        ("value_then_length", 0, 3, Ok(9)),
        ("value_then_length", 9, 1 << 20, Err(OUT_OF_RANGE)),
        ("value_then_length", 0, 1 << 20, Err(OVERFLOW)),
    ] {
        let want = match want {
            Ok(v) => (0, v),
            Err(status) => (status, -777),
        };
        assert_eq!(ask(&m, name, &xs, a, b), want, "{name}({a}, {b})");
    }
    drop(m);
}

/// Acceptance M: a list adds three functions to what a module imports, and nothing else.
#[test]
fn a_list_adds_three_imports() {
    let out = common::TempOut::new("lists_imports");
    let imports = |src: &str, name: &str| {
        let arts = emit_artifacts(src, name, &out).expect("emit");
        pe::read_imports(&arts.dll).expect("imports")
    };
    let without = imports(
        "export fn f(x: i32) -> i32! { return x * 2 }",
        "scalar_only",
    );
    let with = imports(VALUES, "with_lists");
    let mut added: Vec<String> = with
        .iter()
        .filter(|i| !without.contains(i))
        .map(|i| i.to_ascii_lowercase())
        .collect();
    added.sort();
    assert_eq!(
        added,
        [
            "kernel32.dll!getprocessheap",
            "kernel32.dll!heapalloc",
            "kernel32.dll!heapfree"
        ]
    );
    assert!(without.iter().all(|i| with.contains(i)), "{without:?}");
}

// ---- D and E, in a child process ----

/// Every way out of a body with lists alive: `how` picks one, and `n` is the size.
const LEAVING: &str = r#"
error BAD = 7
fn may_fail(n: i32) -> i32! { let xs = [n; 4] if xs[3] < 0 { fail BAD } return xs[0] }
fn check(n: i32)! { let xs = [n; 4] if xs[3] < 0 { fail BAD } if n == 0 { return } }
fn label(n: i32) -> string! { let xs = [n; 4] if n < 0 { fail BAD } return xs[1] as string }

export fn leave(xs: [i32], how: i32, n: i32) -> i32! {
  let mut a = [1; n]
  let kept = xs
  let mut total = 0
  for i in 0..3 {
    let mut b = [0.5; n]
    let c = a
    if how == 1 { return total }
    if how == 2 { let d = [true; n] fail BAD }
    if how == 3 { total = try may_fail(-1) }
    if how == 4 { try check(-1) }
    if how == 5 { total = c[n] }
    if how == 6 { b[n] = 1.0 }
    if how == 7 { let far = 2147483647 + n }
    if how == 8 { a = [i; n] a = c a = a }
    if how == 9 { let e = [0; n] let huge = [0.0; 2147483647] }
    if how == 10 { a = [0; 2147483647] }
    if how == 11 { let g = [try_length(n); n] total = total + g[0] }
    if how == 12 { try check(0) total = total + try_length(n) }
    total = total + len(b) + len(c)
  }
  return total
}
fn try_length(n: i32) -> i32 { return n + 1 }

export fn text(xs: [i32], how: i32, n: i32) -> string! {
  let a = [how; n]
  if how == 1 { return "early" }
  if how == 2 { return try label(-1) }
  if how == 3 { return try label(a[n]) }
  return try label(n) + "/" + a[0] as string + "/" + try label(len(a))
}
export fn array(xs: [i32], how: i32, n: i32) -> [i32]! {
  let mut a = [how; n]
  if how == 1 { fail BAD }
  result n
  for i in 0..n { let b = a result[i] = b[i] }
  if how == 2 { result[n] = 1 }
  if how == 3 { result[0] = a[n] }
}

// Lists that leave the function that made them.
fn hands(xs: [i32], n: i32) -> [i32]! {
  let a = [n; 50]
  for i in 0..2 { let b = a if n < 0 { fail BAD } if n == 1 { return xs } }
  return a
}
fn fills(how: i32, n: i32) -> [i32]! {
  let a = [how; n]
  result n
  for i in 0..n { let b = a result[i] = b[i] }
  if how == 5 { result[n] = 1 }
  if how == 6 { result[0] = 2147483647 + n }
}
fn huge() -> [f64]! { let a = [1; 50] result 2147483647 }
export fn gives(xs: [i32], how: i32, n: i32) -> [i32]! {
  let mut kept = try hands(xs, n)
  for i in 0..3 {
    let b = try hands(kept, 1)
    if how == 1 { return kept }
    if how == 2 { return xs }
    if how == 3 { return try hands(b, n) }
    if how == 4 { return try hands(b, -1) }
    if how >= 5 && how <= 7 { return try fills(how, n) }
    if how == 8 { let c = try huge() }
    if how == 9 { kept = try hands(xs, -1) }
    if how == 10 { kept = [kept[n]; n] }
    kept = try hands(b, n)
  }
  return kept
}

// `SPEC-growing-lists` F: lists that grow, on every way out. 50 elements are past two moves.
fn longer(xs: [i32], n: i32) -> [i32]! {
  let mut a = xs
  for i in 0..n { push(a, i) }
  if n < 0 { fail BAD }
  return a
}
export fn grows(xs: [i32], how: i32, n: i32) -> [i32]! {
  let mut a = [0; 0]
  let mut b = xs
  for i in 0..n {
    push(a, i)
    push(b, i)
    let mut own = [0.5; 7]
    push(own, 1.5)
    push(own, 2.5)
    if i == 40 {
      if how == 1 { return b }
      if how == 2 { fail BAD }
      if how == 3 { push(a, a[len(a)]) }
      if how == 4 { push(a, 2147483647 + n) }
      if how == 5 { return try longer(a, -1) }
      if how == 6 { let huge = [0.0; 2147483647] }
      if how == 7 { a = try longer(b, 9) }
      if how == 8 { a = b push(a, 1) a = a push(a, 2) }
      if how == 9 { break }
    }
  }
  return a
}
// F and G: grows until there is no memory, holding what it has.
export fn endless(xs: [i32], how: i32, n: i32) -> i32! {
  let mut a = [1.5; 1]
  let kept = [n; 1000]
  while how > 0 { push(a, a[0]) }
  return len(a) + len(kept)
}
// The same for parts: every pass makes three, and each way out holds some of them.
export fn parts(xs: [i32], how: i32, n: i32) -> [i32]! {
  let mut a = xs[0..len(xs)]
  for i in 0..n {
    push(a, i)
    a = a[0..len(a)]
    let own = a[1..len(a)]
    let none = a[len(a)..len(a)]
    if i == 40 {
      if how == 1 { return own[1..3] }
      if how == 2 { return own[1..2147483647] }
      if how == 3 { a = a[len(a)..i] }
      if how == 4 { a = own[0..2147483647 + n] }
      if how == 5 { fail BAD }
      if how == 6 { a = none[0..0] }
      if how == 7 { break }
      if how == 8 { let b = a[2..n - 10] return try longer(b, 9) }
      if how == 9 { let b = a[a[len(a)]..n] }
    }
  }
  return a[1..len(a)]
}
// G and C: a part there is no memory for, and one that is out of range before it is large.
export fn part_of(xs: [i32], how: i32, n: i32) -> i32! {
  let a = xs
  let b = a[how..n]
  return len(b)
}

// `SPEC-lists-among-results` E: lists among several results, on every way out of both functions.
fn both(xs: [i32], how: i32, n: i32) -> (own: [i32], count: i32, whole: [i32], again: [i32], halves: [f64])! {
  let mut a = [n; n]
  let hs = [0.5; n]
  push(a, 1)
  if how == 1 { return (a, 2147483647 + n, xs, a, hs) }
  if how == 2 { return (a, 1, a[2..len(a) + 1], a, hs) }
  if how == 3 { return ([n; n], 1, xs, [a[n + 1]; n], hs) }
  if how == 4 { return ([n; n], 1, xs, a, [0.0; 2147483647]) }
  if how == 5 { fail BAD }
  if how == 6 { return (a[1..n], 1, [n; n], xs[0..2], [1.5; n]) }
  return (a, len(a), xs, a, hs)
}
fn on(xs: [i32], how: i32, n: i32) -> (own: [i32], count: i32, whole: [i32], again: [i32], halves: [f64])! {
  let kept = [n; n]
  return try both(kept, how, n)
}
export fn among(xs: [i32], how: i32, n: i32) -> [i32]! {
  let mut all = [0; 0]
  for i in 0..3 {
    let (a, k, w, b, hs) = try on(xs, how, n)
    let (_, _, u, _, _) = try both(a, how, n)
    let (_, k2, _, _, _) = try both(u, 0, n)
    if how == 7 { return b }
    if how == 8 { fail BAD }
    if how == 9 { let huge = [a[0]; 2147483647] }
    if how == 10 { let (_, _, _, _, x) = try both(w, 4, n) }
    if how == 11 { break }
    push(all, k + k2 + len(hs))
    all = b
  }
  return all
}
// F: the first list fits and the second does not.
fn two_lists(xs: [i32], how: i32) -> (one: [i32], other: [i32])! {
  if how == 0 { return (xs, xs) }
  let ys = xs
  return (ys, ys)
}
export fn second(xs: [i32], how: i32, n: i32) -> i32! {
  let (a, b) = try two_lists(xs, how)
  return len(a) + len(b)
}
export fn at_once(xs: [i32], how: i32, n: i32) -> [i32]! {
  if how == 1 { return [xs[n]; n] }
  if how == 2 { return [n; 2147483647] }
  return [n; n]
}

// Positions in order, in every place, and every way to leave while there are some.
fn same_length(xs: [i32], ys: [i32]) -> [i32]! { return positions_asc(xs, ys) }
export fn orders(xs: [i32], how: i32, n: i32) -> [i32]! {
  let mut a = [n; n]
  let half = a[0..n / 2]
  if how == 1 { return positions_desc(a) }
  if how == 2 { return positions_desc(a, half) }
  if how == 3 { let b = positions_desc(half, a) return b }
  if how == 4 { a = positions_asc(a, half) }
  if how == 5 { let b = try same_length(half, a) return b }
  if how == 6 { a = positions_desc(a) push(a, 1) a = positions_asc(a, a) return a }
  if how == 7 { for i in 0..5 { a = positions_desc(a) let b = positions_asc(a) if b[0] < 0 { fail BAD } } }
  if how == 8 { let b = positions_desc(a) fail BAD }
  let order = positions_desc(a)
  return order
}
// The list that is ordered fits in what the test leaves, and its positions beside it do not.
export fn order_of_many(xs: [i32], how: i32, n: i32) -> i32! {
  let many = [how; n]
  let order = positions_desc(many)
  return len(order)
}

// One call that makes many lists. If a pass kept its memory, the last one would find none.
export fn passes(xs: [i32], count: i32, n: i32) -> i32! {
  let mut a = [0; n]
  for i in 0..count {
    let b = [i; n]
    a = b
    a = try grown(b, i)
  }
  return a[n - 1]
}
fn grown(xs: [i32], i: i32) -> [i32]! {
  let ys = xs
  result len(ys)
  result[len(ys) - 1] = i + 1
}
export fn takes(xs: [i32], how: i32, n: i32) -> i32! {
  let a = [1; 1000]
  if how == 1 { let b = xs return len(b) }
  let b = [1.0; n]
  return len(a) + len(b)
}
"#;

#[link(name = "kernel32")]
extern "system" {
    fn GetProcessHeap() -> *mut c_void;
    fn GetProcessHeaps(count: u32, heaps: *mut *mut c_void) -> u32;
    fn HeapWalk(heap: *mut c_void, entry: *mut HeapEntry) -> i32;
    fn HeapLock(heap: *mut c_void) -> i32;
    fn HeapUnlock(heap: *mut c_void) -> i32;
    fn CreateJobObjectW(attributes: *mut c_void, name: *const u16) -> *mut c_void;
    fn SetInformationJobObject(job: *mut c_void, class: i32, info: *const c_void, n: u32) -> i32;
    fn AssignProcessToJobObject(job: *mut c_void, process: *mut c_void) -> i32;
    fn GetCurrentProcess() -> *mut c_void;
}

/// `PROCESS_HEAP_ENTRY`, 64-bit.
#[repr(C)]
struct HeapEntry {
    data: *mut c_void,
    size: u32,
    overhead: u8,
    region: u8,
    flags: u16,
    block: [u64; 3],
}
const BUSY: u16 = 4;

/// How many blocks, and bytes, of the process heap are taken.
fn taken() -> (usize, usize) {
    assert_eq!(size_of::<HeapEntry>(), 40);
    let mut e = HeapEntry {
        data: core::ptr::null_mut(),
        size: 0,
        overhead: 0,
        region: 0,
        flags: 0,
        block: [0; 3],
    };
    let (mut blocks, mut bytes) = (0, 0);
    unsafe {
        let heap = GetProcessHeap();
        assert_ne!(HeapLock(heap), 0);
        while HeapWalk(heap, &mut e) != 0 {
            if e.flags & BUSY != 0 {
                blocks += 1;
                bytes += e.size as usize;
            }
        }
        HeapUnlock(heap);
    }
    (blocks, bytes)
}

/// `JOBOBJECT_EXTENDED_LIMIT_INFORMATION`, 64-bit, as words: `LimitFlags` is in the third and
/// `ProcessMemoryLimit` is the fifteenth.
fn limit_this_process(bytes: u64) {
    const PROCESS_MEMORY: u64 = 0x100;
    let mut info = [0u64; 18];
    info[2] = PROCESS_MEMORY;
    info[14] = bytes;
    unsafe {
        let job = CreateJobObjectW(core::ptr::null_mut(), core::ptr::null());
        assert!(!job.is_null());
        let size = size_of_val(&info) as u32;
        assert_ne!(
            SetInformationJobObject(job, 9, info.as_ptr().cast(), size),
            0
        );
        assert_ne!(AssignProcessToJobObject(job, GetCurrentProcess()), 0);
    }
}

const CHILD_ENV: &str = "MATHLESS_LISTS_CHILD_DLL";
const FINISHED: &str = "every measurement was made";

#[test]
fn no_way_out_leaks_and_no_memory_is_minus_four() {
    let out = common::TempOut::new("lists_memory");
    let arts = emit_artifacts(LEAVING, "leaving", &out).expect("emit");
    let mut cmd = std::process::Command::new(std::env::current_exe().expect("current_exe"));
    cmd.args([
        "the_child_measures_the_memory",
        "--exact",
        "--ignored",
        "--nocapture",
    ])
    .env(CHILD_ENV, &arts.dll);
    let ran = common::output_with_deadline(cmd, Duration::from_secs(120), "the memory of lists");
    let said = String::from_utf8_lossy(&ran.stdout);
    assert!(
        ran.status.success() && said.contains(FINISHED),
        "{said}\n{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    println!("{said}");
}

/// Not a test: the body of the child process.
#[test]
#[ignore = "started by no_way_out_leaks_and_no_memory_is_minus_four"]
fn the_child_measures_the_memory() {
    let dll = std::env::var(CHILD_ENV).expect("set by the parent");
    let m = Module::load(&dll).expect("load");
    let leave: F = sym(&m, "leave");
    let passes: F = sym(&m, "passes");
    let takes: F = sym(&m, "takes");
    type Text = extern "C" fn(*const i32, i32, i32, i32, *mut u8, i32, *mut i32) -> i32;
    let text: Text = sym(&m, "text");
    type Array = extern "C" fn(*const i32, i32, i32, i32, *mut i32, i32, *mut i32) -> i32;
    let array: Array = sym(&m, "array");
    let gives: Array = sym(&m, "gives");
    let grows: Array = sym(&m, "grows");
    let endless: F = sym(&m, "endless");
    let parts: Array = sym(&m, "parts");
    let part_of: F = sym(&m, "part_of");
    let among: Array = sym(&m, "among");
    let at_once: Array = sym(&m, "at_once");
    let second: F = sym(&m, "second");
    let orders: Array = sym(&m, "orders");
    let order_of_many: F = sym(&m, "order_of_many");

    // The largest request below is 16 GB. What a test machine has must not decide the answer.
    limit_this_process(256 << 20);

    let xs = [1i32, 2, 3];
    let (p, n) = (xs.as_ptr(), xs.len() as i32);
    const TIMES: usize = 100;
    /// One block a call would be `TIMES`; what the harness itself may take is far less.
    #[track_caller]
    fn steady(what: &str, call: &mut dyn FnMut()) {
        call();
        let before = taken();
        for _ in 0..TIMES {
            call();
        }
        let after = taken();
        assert!(
            after.0 < before.0 + TIMES / 2 && after.1 < before.1 + 16 * 1024,
            "{what}: {before:?} became {after:?} (blocks, bytes)"
        );
    }

    // The instrument first: it sees one block a call, and it sees it go.
    let mut kept: Vec<Box<[i32; 50]>> = Vec::with_capacity(TIMES);
    let before = taken();
    for _ in 0..TIMES {
        kept.push(Box::new([1; 50]));
    }
    let with = taken();
    assert!(with.0 >= before.0 + TIMES && with.1 >= before.1 + TIMES * 200);
    drop(kept);
    assert!(taken().0 < with.0);

    // D, a number. 50 elements are 200 bytes: a leak would show in both counts.
    for (how, status) in [
        (0, 0),
        (1, 0),
        (2, BAD),
        (3, BAD),
        (4, BAD),
        (5, OUT_OF_RANGE),
        (6, OUT_OF_RANGE),
        (7, OVERFLOW),
        (8, 0),
        (9, OUT_OF_MEMORY),
        (10, OUT_OF_MEMORY),
        (11, 0),
        (12, 0),
    ] {
        steady(&format!("leave {how}"), &mut || {
            let mut v = -777;
            assert_eq!(leave(p, n, how, 50, &mut v), status, "leave {how}");
            assert_eq!(v == -777, status != 0, "leave {how} wrote {v}");
        });
    }
    // Text and arrays, with room for the answer and without.
    for (how, cap, status) in [
        (0, 32, 0),
        (0, 0, TOO_SMALL),
        (0, 5, TOO_SMALL),
        (1, 32, 0),
        (1, 2, TOO_SMALL),
        (2, 32, BAD),
        (3, 32, OUT_OF_RANGE),
    ] {
        steady(&format!("text {how}, {cap}"), &mut || {
            let (mut buf, mut needed) = ([0xAAu8; 32], -777);
            assert_eq!(
                text(p, n, how, 50, buf.as_mut_ptr(), cap, &mut needed),
                status
            );
            if status == 0 && how == 0 {
                assert_eq!(&buf[..9], b"50/0/50\0\xAA");
            }
            if status == TOO_SMALL {
                assert_eq!(buf, [0xAA; 32]);
            }
        });
    }
    for (how, cap, status) in [
        (0, 60, 0),
        (0, 0, TOO_SMALL),
        (0, 49, TOO_SMALL),
        (1, 60, BAD),
        (2, 60, OUT_OF_RANGE),
        (3, 60, OUT_OF_RANGE),
    ] {
        steady(&format!("array {how}, {cap}"), &mut || {
            let (mut buf, mut needed) = ([-1i32; 60], -777);
            assert_eq!(
                array(p, n, how, 50, buf.as_mut_ptr(), cap, &mut needed),
                status
            );
            if status == TOO_SMALL {
                assert_eq!((buf, needed), ([-1; 60], 50));
            }
        });
    }

    // A list that is returned: moved, copied from a parameter, handed on, or lost on the way.
    for (how, status, len) in [
        (0, 0, 50),
        (1, 0, 50),
        (2, 0, 3),
        (3, 0, 50),
        (4, BAD, 0),
        (5, OUT_OF_RANGE, 0),
        (6, OVERFLOW, 0),
        (7, 0, 50),
        (8, OUT_OF_MEMORY, 0),
        (9, BAD, 0),
        (10, OUT_OF_RANGE, 0),
    ] {
        for cap in [60, 0, 2] {
            steady(&format!("gives {how}, {cap}"), &mut || {
                let (mut buf, mut needed) = ([-1i32; 60], -777);
                let got = gives(p, n, how, 50, buf.as_mut_ptr(), cap, &mut needed);
                if status != 0 {
                    assert_eq!((got, needed), (status, -777), "gives {how}");
                    assert_eq!(buf, [-1; 60]);
                } else if cap < len {
                    assert_eq!((got, needed), (TOO_SMALL, len), "gives {how}");
                    assert_eq!(buf, [-1; 60]);
                } else {
                    assert_eq!((got, needed), (0, len), "gives {how}");
                }
            });
        }
    }

    for (how, status, len) in [
        (0, 0, 50),
        (1, 0, 44),
        (2, BAD, 0),
        (3, OUT_OF_RANGE, 0),
        (4, OVERFLOW, 0),
        (5, BAD, 0),
        (6, OUT_OF_MEMORY, 0),
        (7, 0, 62),
        (8, 0, 55),
        (9, 0, 41),
    ] {
        for cap in [70, 0, 2] {
            steady(&format!("grows {how}, {cap}"), &mut || {
                let (mut buf, mut needed) = ([-1i32; 70], -777);
                let got = grows(p, n, how, 50, buf.as_mut_ptr(), cap, &mut needed);
                let want = match status {
                    0 if cap < len => (TOO_SMALL, len),
                    0 => (0, len),
                    _ => (status, -777),
                };
                assert_eq!((got, needed), want, "grows {how}");
                assert_eq!(buf == [-1; 70], got != 0, "grows {how}");
            });
        }
    }
    for (how, status, len) in [
        (0, 0, 52),
        (1, 0, 2),
        (2, OUT_OF_RANGE, 0),
        (3, OUT_OF_RANGE, 0),
        (4, OVERFLOW, 0),
        (5, BAD, 0),
        (6, 0, 8),
        (7, 0, 43),
        (8, 0, 47),
        (9, OUT_OF_RANGE, 0),
    ] {
        for cap in [70, 0, 1] {
            steady(&format!("parts {how}, {cap}"), &mut || {
                let (mut buf, mut needed) = ([-1i32; 70], -777);
                let got = parts(p, n, how, 50, buf.as_mut_ptr(), cap, &mut needed);
                let want = match status {
                    0 if cap < len => (TOO_SMALL, len),
                    0 => (0, len),
                    _ => (status, -777),
                };
                assert_eq!((got, needed), want, "parts {how}");
                assert_eq!(buf == [-1; 70], got != 0, "parts {how}");
            });
        }
    }
    for (name, f, how, status, len) in [
        ("among", among, 0, 0, 51),
        ("among", among, 1, OVERFLOW, 0),
        ("among", among, 2, OUT_OF_RANGE, 0),
        ("among", among, 3, OUT_OF_RANGE, 0),
        ("among", among, 4, OUT_OF_MEMORY, 0),
        ("among", among, 5, BAD, 0),
        ("among", among, 6, 0, 2),
        ("among", among, 7, 0, 51),
        ("among", among, 8, BAD, 0),
        ("among", among, 9, OUT_OF_MEMORY, 0),
        ("among", among, 10, OUT_OF_MEMORY, 0),
        ("among", among, 11, 0, 0),
        ("at_once", at_once, 0, 0, 50),
        ("at_once", at_once, 1, OUT_OF_RANGE, 0),
        ("at_once", at_once, 2, OUT_OF_MEMORY, 0),
        ("orders", orders, 0, 0, 50),
        ("orders", orders, 1, 0, 50),
        ("orders", orders, 2, OUT_OF_RANGE, 0),
        ("orders", orders, 3, OUT_OF_RANGE, 0),
        ("orders", orders, 4, OUT_OF_RANGE, 0),
        ("orders", orders, 5, OUT_OF_RANGE, 0),
        ("orders", orders, 6, 0, 51),
        ("orders", orders, 7, 0, 50),
        ("orders", orders, 8, BAD, 0),
    ] {
        for cap in [70, 0, 1] {
            steady(&format!("{name} {how}, {cap}"), &mut || {
                let (mut buf, mut needed) = ([-1i32; 70], -777);
                let got = f(p, n, how, 50, buf.as_mut_ptr(), cap, &mut needed);
                let want = match status {
                    0 if cap < len => (TOO_SMALL, len),
                    0 => (0, len),
                    _ => (status, -777),
                };
                assert_eq!((got, needed), want, "{name} {how}");
                assert_eq!(buf == [-1; 70], got != 0 || len == 0, "{name} {how}");
            });
        }
    }
    // 160 MB, and as much again for the positions: more than the limit allows.
    let before = taken();
    for (n_, want) in [(40_000_000, (OUT_OF_MEMORY, -777)), (1_000, (0, 1_000))] {
        for _ in 0..3 {
            let mut v = -777;
            assert_eq!((order_of_many(p, n, 7, n_, &mut v), v), want, "{n_}");
        }
    }
    let after = taken();
    assert!(
        after.0 < before.0 + 3 && after.1 < before.1 + 16 * 1024,
        "order_of_many: {before:?} became {after:?} (blocks, bytes)"
    );
    // The limit stops it at some power of two, with 64 MB or more in hand. One call that kept
    // its list would leave too little for the next to come as far, and would show here.
    let before = taken();
    for _ in 0..5 {
        let mut v = -777;
        assert_eq!((endless(p, n, 1, 1, &mut v), v), (OUT_OF_MEMORY, -777));
    }
    let after = taken();
    assert!(
        after.0 < before.0 + 5 && after.1 < before.1 + 16 * 1024,
        "endless: {before:?} became {after:?} (blocks, bytes)"
    );
    let mut v = -777;
    assert_eq!((endless(p, n, 0, 1, &mut v), v), (0, 1001));

    // D, one call: 300 passes over lists of 8 MB are 7 GB if any of them stays, and the limit
    // is 256 MB.
    let mut v = -777;
    assert_eq!((passes(p, n, 300, 2 << 20, &mut v), v), (0, 300));

    // E, a copy and a fill that do not fit, and the same call when they do.
    let big = vec![1i32; 25 << 20];
    let mut v = -777;
    let status = takes(big.as_ptr(), big.len() as i32, 1, 0, &mut v);
    assert_eq!((status, v), (0, 25 << 20));
    let more = vec![1i32; 20 << 20];
    let mut v = -777;
    let status = takes(big.as_ptr(), big.len() as i32, 1, 0, &mut v);
    assert_eq!((status, v), (OUT_OF_MEMORY, -777));
    drop(more);
    let len = big.len() as i32;
    for (from, to, want) in [
        (0, len, (OUT_OF_MEMORY, -777)),
        (len - 5, len, (0, 5)),
        // Asking for this much would be -4.
        (0, i32::MAX, (OUT_OF_RANGE, -777)),
        (len, len + 1, (OUT_OF_RANGE, -777)),
    ] {
        steady(&format!("part_of {from}..{to}"), &mut || {
            let mut v = -777;
            let status = part_of(big.as_ptr(), len, from, to, &mut v);
            assert_eq!((status, v), want, "part_of {from}..{to}");
        });
    }
    // `SPEC-lists-among-results` F. The host holds 100 MB of the 256, so there is room for one
    // copy of it and not for two. The first is back each time, or the last call finds no room.
    for how in [0, 1] {
        for _ in 0..5 {
            let mut v = -777;
            let status = second(big.as_ptr(), len, how, 0, &mut v);
            assert_eq!((status, v), (OUT_OF_MEMORY, -777), "second {how}");
        }
        let mut v = -777;
        let status = takes(big.as_ptr(), len, 1, 0, &mut v);
        assert_eq!((status, v), (0, len), "after second {how}");
        let mut v = -777;
        let status = second(big.as_ptr(), len / 4, how, 0, &mut v);
        assert_eq!((status, v), (0, len / 4 * 2), "second {how}, a quarter");
    }
    drop(big);
    let mut v = -777;
    assert_eq!((takes(p, n, 0, i32::MAX, &mut v), v), (OUT_OF_MEMORY, -777));
    assert_eq!((takes(p, n, 0, 10, &mut v), v), (0, 1010));
    drop(m);

    // D, a module that comes and goes a thousand times leaves no heap behind.
    let heaps = || unsafe { GetProcessHeaps(0, core::ptr::null_mut()) };
    let before = heaps();
    for _ in 0..1000 {
        let m = Module::load(&dll).expect("load");
        let leave: F = sym(&m, "leave");
        let mut v = -777;
        assert_eq!(leave(p, n, 8, 50, &mut v), 0);
        drop(m);
    }
    assert_eq!(heaps(), before);
    println!("{FINISHED}");
}
