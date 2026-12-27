//! Lists beside the other results of a function, and `return [value; length]` — the VALUES, the
//! order and the statuses, measured through a loaded module (`SPEC-lists-among-results`).
//!
//! What the compiler refuses is in `compiler/tests/lists_among_results.rs`, and the memory is
//! measured with that of every other list in `module_lists.rs`.
#![cfg(windows)]

use mlc::abi::{ML_ST_INDEX_OUT_OF_RANGE as OUT_OF_RANGE, ML_ST_OVERFLOW as OVERFLOW};

#[path = "common/array_host.rs"]
mod array_host;
mod common;
use array_host::Host;

const BAD: i32 = 7;

/// Every export takes `(xs, xs_len, a, b)`. `which` picks the result that goes to the host.
const SRC: &str = r#"
error BAD = 7
fn thousand(n: i32) -> i32 { return n * 1000 }

// ---- B. how many, of what, and where the numbers stand ----
fn mixed(xs: [i32], a: i32) -> (n: i32, whole: [i32], half: [f64], big: bool, odd: [bool], last: f64)! {
  let mut hs = [0.0; 0]
  let mut os = [false; 0]
  for i in 0..len(xs) { push(hs, xs[i] as f64 / 2.0) push(os, xs[i] % 2 != 0) }
  return (len(xs) + a, xs, hs, a > 5, os, a as f64 / 4.0)
}
fn handed_on(xs: [i32], a: i32) -> (m: i32, ws: [i32], hs: [f64], b: bool, os: [bool], l: f64)! {
  return try mixed(xs, a)
}
export fn mixed_whole(xs: [i32], a: i32, b: i32) -> [i32]! {
  let (_, ws, _, _, _, _) = try handed_on(xs, a)
  return ws
}
export fn mixed_half(xs: [i32], a: i32, b: i32) -> [f64]! {
  let (_, _, hs, _, _, _) = try handed_on(xs, a)
  return hs
}
export fn mixed_odd(xs: [i32], a: i32, b: i32) -> [bool]! {
  let (_, _, _, _, os, _) = try mixed(xs, a)
  return os
}
export fn mixed_numbers(xs: [i32], a: i32, b: i32) -> [i32]! {
  let (n, ws, hs, big, os, last) = try mixed(xs, a)
  let more = if big { 1 } else { 0 }
  let mut out4 = [n; 1]
  push(out4, len(ws) + len(hs) + len(os))
  push(out4, more)
  push(out4, (last * 4.0) as i32)
  return out4
}

// ---- C. what may stand in the place of a list ----
fn given(xs: [i32], a: i32, b: i32) -> (own: [i32], whole: [i32], part: [i32], fresh: [i32], grown: [i32])! {
  let mut ys = [a; 2]
  let zs = xs
  push(ys, b)
  let (_, got, _, _, _, _) = try mixed(xs, a)
  let mut gs = got
  push(gs, b)
  return (ys, zs, xs[a..b], [a; b], gs)
}
export fn pick(xs: [i32], a: i32, b: i32) -> [i32]! {
  let (p, q, r, s, t) = try given(xs, a, b)
  let mut out5 = [len(p); 1]
  for i in 0..len(p) { push(out5, p[i]) }
  push(out5, len(q))
  for i in 0..len(q) { push(out5, q[i]) }
  push(out5, len(r))
  for i in 0..len(r) { push(out5, r[i]) }
  push(out5, len(s))
  for i in 0..len(s) { push(out5, s[i]) }
  push(out5, len(t))
  for i in 0..len(t) { push(out5, t[i]) }
  return out5
}
// One list in three places, and a parameter in two: five lists, and none is another.
fn repeated(xs: [i32]) -> (p: [i32], q: [i32], r: [i32], s: [i32], t: [i32])! {
  let mut ys = xs
  push(ys, 5)
  return (ys, xs, ys, xs, ys)
}
export fn apart(xs: [i32], a: i32, b: i32) -> [i32]! {
  let (p, q, r, s, t) = try repeated(xs)
  let mut p2 = p
  let mut q2 = q
  let mut r2 = r
  p2[0] = 100
  q2[0] = 200
  r2[0] = 300
  push(r2, 6)
  let all = [xs[0]; 1]
  let mut out6 = all
  push(out6, p2[0]) push(out6, q2[0]) push(out6, r2[0]) push(out6, s[0]) push(out6, t[0])
  push(out6, p[0]) push(out6, q[0]) push(out6, r[0])
  push(out6, len(p)) push(out6, len(q)) push(out6, len(r)) push(out6, len(r2)) push(out6, len(s)) push(out6, len(t))
  return out6
}
// The very list that is handed over, read beside it and on both sides of it.
fn beside(xs: [i32]) -> (n: i32, ys: [i32], m: i32, first: i32)! {
  let mut zs = xs
  push(zs, 8)
  return (len(zs), zs, len(zs) * 10, zs[0])
}
export fn read_beside(xs: [i32], a: i32, b: i32) -> [i32]! {
  let (n, ys, m, first) = try beside(xs)
  let mut o = ys
  push(o, n) push(o, m) push(o, first)
  return o
}
// In a branch and in a loop, and received again on every pass.
fn early(xs: [i32], a: i32) -> (ys: [i32], n: i32)! {
  let mut zs = [0; 0]
  for i in 0..len(xs) {
    if xs[i] == a { return (zs, i) }
    push(zs, xs[i])
  }
  if a < 0 { fail BAD }
  return ([a; 2], -1)
}
export fn passes(xs: [i32], a: i32, b: i32) -> [i32]! {
  let mut all = [0; 0]
  for i in a..b {
    let (ys, n) = try early(xs, i)
    push(all, n)
    for j in 0..len(ys) { push(all, ys[j]) }
  }
  return all
}

// ---- D. which failure speaks ----
fn part_then_sum(xs: [i32], a: i32, b: i32) -> (p: [i32], n: i32)! { return (xs[a..len(xs)], 2147483647 + b) }
fn sum_then_part(xs: [i32], a: i32, b: i32) -> (n: i32, p: [i32])! { return (2147483647 + b, xs[a..len(xs)]) }
fn own_then_sum(xs: [i32], a: i32, b: i32) -> (p: [i32], n: i32)! { let ys = xs return (ys, thousand(b) + xs[a]) }
fn length_then_read(xs: [i32], a: i32, b: i32) -> (p: [i32], q: [i32])! { return ([1; 2147483647 + b], [xs[a]; 1]) }
export fn part_first(xs: [i32], a: i32, b: i32) -> [i32]! { let (p, _) = try part_then_sum(xs, a, b) return p }
export fn sum_first(xs: [i32], a: i32, b: i32) -> [i32]! { let (_, p) = try sum_then_part(xs, a, b) return p }
export fn own_first(xs: [i32], a: i32, b: i32) -> [i32]! { let (p, _) = try own_then_sum(xs, a, b) return p }
export fn length_first(xs: [i32], a: i32, b: i32) -> [i32]! { let (_, q) = try length_then_read(xs, a, b) return q }

// ---- G. a new list that is returned at once ----
fn new_inside(a: i32, b: i32) -> [i32]! { return [a; b] }
export fn new_ints(xs: [i32], a: i32, b: i32) -> [i32]! { if a < 0 { return [0; 0] } return [a; b] }
export fn new_floats(xs: [i32], a: i32, b: i32) -> [f64]! { return [a as f64 / 8.0; b] }
export fn new_bools(xs: [i32], a: i32, b: i32) -> [bool]! { return [a > 0; b] }
export fn new_received(xs: [i32], a: i32, b: i32) -> [i32]! { let mut ys = try new_inside(a, b) push(ys, -1) return ys }
export fn new_read(xs: [i32], a: i32, b: i32) -> [i32]! { return [xs[a]; b + 2147483647] }
"#;

/// Acceptance B.
#[test]
fn every_result_arrives_in_its_place() {
    let h = Host::new(SRC, "among_places");
    for xs in [&[][..], &[3], &[3, 8, -5, 0, 7]] {
        for a in [0, 5, 6] {
            let n = xs.len() as i32;
            h.same("mixed_whole", xs, a, 0, Ok(xs.to_vec()));
            let halves = xs.iter().map(|x| f64::from(*x) / 2.0).collect();
            assert_eq!(h.ask("mixed_half", xs, a, 0, -0.25), Ok(halves));
            let odd = xs.iter().map(|x| u8::from(x % 2 != 0)).collect();
            assert_eq!(h.ask("mixed_odd", xs, a, 0, 0xAAu8), Ok(odd));
            let numbers = vec![n + a, 3 * n, i32::from(a > 5), a];
            h.same("mixed_numbers", xs, a, 0, Ok(numbers));
        }
    }
}

/// Acceptance C.
#[test]
fn a_list_comes_from_wherever_a_return_takes_one() {
    let h = Host::new(SRC, "among_sources");
    let xs = [10, 20, 30, 40];
    for (a, b) in [(0, 0), (0, 4), (1, 3), (4, 4)] {
        let mut want = vec![3, a, a, b, 4];
        want.extend(xs);
        want.push(b - a);
        want.extend(&xs[a as usize..b as usize]);
        want.push(b);
        want.extend(vec![a; b as usize]);
        want.push(5);
        want.extend(xs);
        want.push(b);
        h.same("pick", &xs, a, b, Ok(want));
    }
    h.same("pick", &xs, 3, 2, Err(OUT_OF_RANGE));
    h.same("pick", &xs, 0, 5, Err(OUT_OF_RANGE));

    let want = vec![1, 100, 200, 300, 1, 1, 1, 1, 1, 3, 2, 3, 4, 2, 3];
    h.same("apart", &[1, 2], 0, 0, Ok(want));
    h.same("read_beside", &[4, 6], 0, 0, Ok(vec![4, 6, 8, 3, 30, 4]));
    h.same("read_beside", &[], 0, 0, Ok(vec![8, 1, 10, 8]));

    let xs = [2, 1, 0];
    let want = vec![2, 2, 1, 1, 2, 0, -1, 3, 3];
    h.same("passes", &xs, 0, 4, Ok(want));
    h.same("passes", &xs, -1, 4, Err(BAD));
}

/// Acceptance D: left to right, and the first that fails is the one that is told.
#[test]
fn the_first_failure_is_the_one_that_is_told() {
    let h = Host::new(SRC, "among_order");
    let xs = [5, 6, 7];
    for (name, a, b, want) in [
        ("part_first", 1, 0, Ok(vec![6, 7])),
        ("part_first", 1, 1, Err(OVERFLOW)),
        ("part_first", 4, 1, Err(OUT_OF_RANGE)),
        ("part_first", 4, 0, Err(OUT_OF_RANGE)),
        ("sum_first", 1, 0, Ok(vec![6, 7])),
        ("sum_first", 1, 1, Err(OVERFLOW)),
        ("sum_first", 4, 1, Err(OVERFLOW)),
        ("sum_first", 4, 0, Err(OUT_OF_RANGE)),
        // The one that fails is dropped, and the call fails all the same.
        ("own_first", 2, 1, Ok(vec![5, 6, 7])),
        ("own_first", 3, 1, Err(OUT_OF_RANGE)),
        ("own_first", 2, 3_000_000, Err(OVERFLOW)),
        ("length_first", 0, -2147483647, Ok(vec![5])),
        ("length_first", 9, 1, Err(OVERFLOW)),
        ("length_first", 9, -2147483647, Err(OUT_OF_RANGE)),
    ] {
        h.same(name, &xs, a, b, want);
    }
}

/// Acceptance G.
#[test]
fn a_new_list_can_be_returned_at_once() {
    let h = Host::new(SRC, "among_new");
    let xs = [5, 6, 7];
    for b in [i32::MIN, -1, 0, 1, 2, 9, 40] {
        let n = b.max(0) as usize;
        h.same("new_ints", &xs, 3, b, Ok(vec![3; n]));
        h.same("new_ints", &xs, -3, b, Ok(vec![]));
        assert_eq!(h.ask("new_floats", &xs, 3, b, -0.5), Ok(vec![0.375; n]));
        assert_eq!(h.ask("new_bools", &xs, 3, b, 0xAAu8), Ok(vec![1; n]));
        let mut want = vec![3; n];
        want.push(-1);
        h.same("new_received", &xs, 3, b, Ok(want));
    }
    for (a, b, want) in [
        (1, -2147483647, Ok(vec![])),
        (1, -2147483645, Ok(vec![6, 6])),
        (1, 1, Err(OVERFLOW)),
        (3, 1, Err(OUT_OF_RANGE)),
    ] {
        h.same("new_read", &xs, a, b, want);
    }
}

/// The type of the list is there because the declaration names it: no statement here makes one.
/// What `LANGUAGE.md` advises: a sum that can leave i32 is handed on as `f64`, and only the export
/// that answers with it converts. An export that wants the other list is then left alone. Two of
/// five new authors shared an i32 sum and lost the other answer with it (HISTORY 9-103).
#[test]
fn a_sum_kept_as_f64_does_not_take_the_other_list_with_it() {
    let host = Host::new(
        r#"
fn whole(xs: [i32]) -> (signs: [i32], sums: [i32])! {
  let mut signs = [0; 0]
  let mut sums = [0; 0]
  let mut sum = 0
  for i in 0..len(xs) {
    sum = sum + xs[i]
    push(signs, if xs[i] < 0 { -1 } else { 1 })
    push(sums, sum)
  }
  return (signs, sums)
}
fn wide(xs: [i32]) -> (signs: [i32], sums: [f64])! {
  let mut signs = [0; 0]
  let mut sums = [0.0; 0]
  let mut sum = 0.0
  for i in 0..len(xs) {
    sum = sum + xs[i] as f64
    push(signs, if xs[i] < 0 { -1 } else { 1 })
    push(sums, sum)
  }
  return (signs, sums)
}
export fn whole_signs(xs: [i32], a: i32, b: i32) -> [i32]! {
  let (signs, _) = try whole(xs)
  return signs
}
export fn wide_signs(xs: [i32], a: i32, b: i32) -> [i32]! {
  let (signs, _) = try wide(xs)
  return signs
}
export fn wide_sums(xs: [i32], a: i32, b: i32) -> [i32]! {
  let (_, sums) = try wide(xs)
  let mut answer = [0; len(sums)]
  for i in 0..len(sums) { answer[i] = sums[i] as i32 }
  return answer
}
"#,
        "sum_as_f64",
    );
    let far = [i32::MAX, 1, -5];
    host.same("whole_signs", &far, 0, 0, Err(OVERFLOW));
    host.same("wide_signs", &far, 0, 0, Ok(vec![1, 1, -1]));
    host.same("wide_sums", &far, 0, 0, Err(OVERFLOW));
    let near = [i32::MAX, -1, 1];
    host.same("whole_signs", &near, 0, 0, Ok(vec![1, -1, 1]));
    host.same(
        "wide_sums",
        &near,
        0,
        0,
        Ok(vec![i32::MAX, i32::MAX - 1, i32::MAX]),
    );
}

#[test]
fn a_module_that_only_declares_a_list_builds() {
    let src = "error BAD = 7
fn never(n: i32) -> (ys: [i32], n: i32)! { fail BAD }
export fn asks(xs: [i32], a: i32, b: i32) -> i32! { let (_, n) = try never(a) return n }";
    let h = Host::new(src, "among_never");
    let f: extern "C" fn(*const i32, i32, i32, i32, *mut i32) -> i32 =
        unsafe { std::mem::transmute(h.m.symbol(b"mlx_asks\0").unwrap()) };
    let mut v = -777;
    assert_eq!((f([1].as_ptr(), 1, 0, 0, &mut v), v), (BAD, -777));
}

/// Acceptance A: the module of the SPEC's §1, which is an example.
#[test]
fn the_vans_example_answers() {
    let h = Host::new(include_str!("../../../examples/vans.mls"), "vans");
    type Two = extern "C" fn(*const i32, i32, i32, *mut i32, i32, *mut i32) -> i32;
    let two = |name: &[u8], weights: &[i32], limit: i32| {
        let f: Two = unsafe { std::mem::transmute(h.m.symbol(name).unwrap()) };
        let (mut buf, mut needed) = ([-1; 9], -777);
        let n = weights.len() as i32;
        let status = f(weights.as_ptr(), n, limit, buf.as_mut_ptr(), 9, &mut needed);
        if status != 0 {
            assert_eq!((buf, needed), ([-1; 9], -777));
            return Err(status);
        }
        assert!(buf[needed as usize..].iter().all(|v| *v == -1));
        Ok(buf[..needed as usize].to_vec())
    };
    for (weights, limit, vans, loads) in [
        (&[4, 3, 3, 6, 1][..], 7, vec![0, 0, 1, 2, 1], vec![7, 4, 6]),
        (&[], 7, vec![], vec![]),
        (&[7], 7, vec![0], vec![7]),
        (&[7, 7], 7, vec![0, 1], vec![7, 7]),
    ] {
        assert_eq!(two(b"mlx_van_of\0", weights, limit), Ok(vans));
        assert_eq!(two(b"mlx_van_loads\0", weights, limit), Ok(loads));
    }
    for (weights, limit) in [(&[8][..], 7), (&[7, 0], 7), (&[], 0)] {
        assert_eq!(two(b"mlx_van_of\0", weights, limit), Err(1));
        assert_eq!(two(b"mlx_van_loads\0", weights, limit), Err(1));
    }

    assert!(h.m.symbol(b"mlx_page\0").is_ok());
    let rows = [1, 2, 3, 4, 5];
    for (number, size, want) in [
        (0, 2, Ok(vec![1, 2])),
        (2, 2, Ok(vec![5])),
        (3, 2, Ok(vec![])),
        (1, 5, Ok(vec![])),
        (0, i32::MAX, Ok(rows.to_vec())),
        (i32::MAX, i32::MAX, Ok(vec![])),
        (-1, 2, Err(1)),
        (0, 0, Err(1)),
    ] {
        h.same("page", &rows, number, size, want);
    }
}
