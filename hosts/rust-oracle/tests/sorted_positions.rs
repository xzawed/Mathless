//! `positions_desc(xs, …)` and `positions_asc(xs, …)` — the order, the statuses, the host's
//! buffer and the time, measured through a loaded module (`SPEC-sorted-positions`).
//!
//! What the compiler refuses is in `compiler/tests/sorted_positions.rs`, and the memory is
//! measured with that of every other list in `module_lists.rs`.
#![cfg(windows)]

use std::cmp::Ordering;
use std::time::{Duration, Instant};

use ml_oracle::{pe, Module};
use mlc::abi::{ML_ST_INDEX_OUT_OF_RANGE as OUT_OF_RANGE, ML_ST_INSUFFICIENT_BUFFER as TOO_SMALL};
use mlc::emit::emit_artifacts;

mod common;

/// The keys that each export of [`SRC`] orders by, in turn.
const KEYS: &[&str] = &["a", "c", "ab", "ca", "bc", "acb", "cba", "aa", "cc"];

/// Every export takes `(a: [i32], b: [i32], c: [f64])` and gives an array of i32.
fn source() -> String {
    let mut src = String::from(
        "error BAD = 7\n\
         fn received(a: [i32], b: [i32], c: [f64]) -> (order: [i32], count: i32)! {\n\
           return (positions_desc(a, c), len(b))\n\
         }\n",
    );
    let mut export = |name: &str, body: &str| {
        src.push_str(&format!(
            "export fn {name}(a: [i32], b: [i32], c: [f64]) -> [i32]! {{\n{body}\n}}\n"
        ));
    };
    for keys in KEYS {
        let listed: Vec<String> = keys.chars().map(String::from).collect();
        for way in ["desc", "asc"] {
            export(
                &format!("{way}_{keys}"),
                &format!("return positions_{way}({})", listed.join(", ")),
            );
        }
    }
    // Every other place, all of which give `desc_ab` or `asc_c`.
    export("by_let", "let order = positions_desc(a, b) return order");
    export(
        "by_mut",
        "let mut order = positions_desc(a, b) return order",
    );
    export(
        "by_assign",
        "let mut order = [9; 3] order = positions_desc(a, b) return order",
    );
    export(
        "of_lists",
        "let mine = a let mut yours = [0; 0]\n\
         for i in 0..len(b) { push(yours, b[i]) }\n\
         let order = positions_desc(mine, yours)\n\
         for i in 0..len(mine) { if mine[i] != a[i] || yours[i] != b[i] { fail BAD } }\n\
         return order",
    );
    export(
        "of_grown_floats",
        "let mut mine = [0.0; 0] for i in 0..len(c) { push(mine, c[i]) } return positions_asc(mine)",
    );
    export(
        "of_itself",
        "let mut xs = a for i in 0..1 { xs = positions_desc(xs, b) } return xs",
    );
    export(
        "goes_on",
        "let mut order = positions_desc(a, b)\n\
         push(order, -1) order[len(order) - 1] = -2\n\
         return order[0..len(a)]",
    );
    export(
        "handed_on",
        "let (order, count) = try received(a, b, c)\n\
         if count != len(b) { fail BAD }\n\
         return order",
    );
    export(
        "after_result",
        "result 2 let order = positions_desc(a, b)\n\
         for i in 0..len(order) { result[i] = order[i] }",
    );
    export(
        "before_result",
        "let order = positions_desc(a, b) result len(order)\n\
         for i in 0..len(order) { result[i] = order[i] }",
    );
    // The order of an order is the place of each.
    export(
        "places",
        "let order = positions_desc(a, b) return positions_asc(order)",
    );
    src
}

type F = extern "C" fn(
    *const i32,
    i32,
    *const i32,
    i32,
    *const f64,
    i32,
    *mut i32,
    i32,
    *mut i32,
) -> i32;

struct Host {
    m: Module,
    _out: common::TempOut,
}

impl Host {
    fn new(tag: &str) -> Host {
        let out = common::TempOut::new(tag);
        let arts = emit_artifacts(&source(), tag, &out).unwrap_or_else(|e| panic!("{e}"));
        let m = Module::load(arts.dll.to_str().unwrap()).expect("load the module");
        Host { m, _out: out }
    }

    fn call(
        &self,
        name: &str,
        (a, b, c): (&[i32], &[i32], &[f64]),
        buf: &mut [i32],
        cap: i32,
    ) -> (i32, i32) {
        let p = self
            .m
            .symbol(format!("mlx_{name}\0").as_bytes())
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let f: F = unsafe { std::mem::transmute_copy(&p) };
        let mut needed = -777;
        let status = f(
            a.as_ptr(),
            a.len() as i32,
            b.as_ptr(),
            b.len() as i32,
            c.as_ptr(),
            c.len() as i32,
            if buf.is_empty() {
                core::ptr::null_mut()
            } else {
                buf.as_mut_ptr()
            },
            cap,
            &mut needed,
        );
        (status, needed)
    }

    /// The whole of Q12 on every call (acceptance H), and the host's arrays as they were.
    fn ask(&self, name: &str, given: (&[i32], &[i32], &[f64])) -> Result<Vec<i32>, i32> {
        const SPARE: i32 = -5_555;
        let bits = |c: &[f64]| c.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
        let before = (given.0.to_vec(), given.1.to_vec(), bits(given.2));
        let (status, needed) = self.call(name, given, &mut [], 0);
        if status != 0 && status != TOO_SMALL {
            assert_eq!(needed, -777, "{name} failed and wrote a length");
            let mut buf = [SPARE; 64];
            assert_eq!(self.call(name, given, &mut buf, 64), (status, -777));
            assert_eq!(buf, [SPARE; 64], "{name} failed and wrote elements");
            return Err(status);
        }
        assert_eq!(status == 0, needed == 0, "{name}: {status}, {needed}");
        let mut buf = vec![SPARE; needed as usize + 1];
        for cap in [needed - 1, -1, i32::MIN] {
            let want = if needed == 0 { 0 } else { TOO_SMALL };
            assert_eq!(self.call(name, given, &mut buf, cap), (want, needed));
            assert!(buf.iter().all(|v| *v == SPARE), "{name} wrote at {cap}");
        }
        assert_eq!(self.call(name, given, &mut buf, needed), (0, needed));
        assert_eq!(buf.pop(), Some(SPARE), "{name} wrote past the end");
        assert_eq!(
            before,
            (given.0.to_vec(), given.1.to_vec(), bits(given.2)),
            "{name} changed the host's arrays"
        );
        Ok(buf)
    }
}

/// Every f64 that is a case of its own, in the order that `positions_asc` gives them; equal ones
/// stand together.
const FLOATS: &[&[f64]] = &[
    &[f64::NEG_INFINITY],
    &[f64::MIN],
    &[-1.5],
    &[-f64::MIN_POSITIVE],
    &[-0.0, 0.0],
    &[f64::MIN_POSITIVE],
    &[1.5],
    &[f64::MAX],
    &[f64::INFINITY],
    &[f64::NAN, -f64::NAN],
];

/// Where a value stands in [`FLOATS`], and whether it is a number: the test's own reading of
/// the rule, which compares no floats.
fn float_class(v: f64) -> (usize, bool) {
    let class = FLOATS
        .iter()
        .position(|same| same.iter().any(|w| w.to_bits() == v.to_bits()))
        .unwrap_or_else(|| panic!("{v} is not one of FLOATS"));
    (class, class != FLOATS.len() - 1)
}

/// The answer, by a stable sort of the library.
fn want(way: &str, keys: &str, (a, b, c): (&[i32], &[i32], &[f64])) -> Vec<i32> {
    let desc = way == "desc";
    let mut order: Vec<i32> = (0..a.len() as i32).collect();
    order.sort_by(|&p, &q| {
        let (p, q) = (p as usize, q as usize);
        for key in keys.chars() {
            let ints = |xs: &[i32]| {
                let o = i64::from(xs[p]).cmp(&i64::from(xs[q]));
                if desc {
                    o.reverse()
                } else {
                    o
                }
            };
            let o = match key {
                'a' => ints(a),
                'b' => ints(b),
                _ => match (float_class(c[p]), float_class(c[q])) {
                    ((_, true), (_, false)) => Ordering::Less,
                    ((_, false), (_, true)) => Ordering::Greater,
                    ((x, _), (y, _)) if desc => y.cmp(&x),
                    ((x, _), (y, _)) => x.cmp(&y),
                },
            };
            if o != Ordering::Equal {
                return o;
            }
        }
        Ordering::Equal
    });
    order
}

struct Random(u64);
impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

const INTS: &[i32] = &[i32::MIN, i32::MIN + 1, -2, 0, 1, i32::MAX - 1, i32::MAX];

/// Acceptance B and C: every export against the library, with many ties and every extreme.
#[test]
fn the_positions_are_in_order() {
    let h = Host::new("positions_order");
    let floats: Vec<f64> = FLOATS.concat();
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    let mut moved = 0;
    for round in 0..600 {
        // Every short length more than once, and some past every power of two below 300.
        let n = if round < 240 {
            round / 6
        } else {
            random.below(300)
        };
        let kinds = 1 + random.below(INTS.len());
        let a: Vec<i32> = (0..n).map(|_| INTS[random.below(kinds)]).collect();
        let b: Vec<i32> = (0..n).map(|_| INTS[random.below(INTS.len())]).collect();
        let c: Vec<f64> = (0..n).map(|_| floats[random.below(floats.len())]).collect();
        let given = (&a[..], &b[..], &c[..]);
        for keys in KEYS {
            for way in ["desc", "asc"] {
                let name = format!("{way}_{keys}");
                let got = h.ask(&name, given).unwrap();
                assert_eq!(got, want(way, keys, given), "{name}: {given:?}");
                moved += usize::from(!got.is_sorted());
            }
        }
    }
    assert!(moved > 5_000, "only {moved} answers were not 0, 1, 2, …");
}

/// Acceptance C, written out: what a comparison by subtraction, or by `<` alone, gets wrong.
#[test]
fn the_edges_are_these() {
    let h = Host::new("positions_edges");
    let order = |name: &str, a: &[i32], c: &[f64]| h.ask(name, (a, a, c)).unwrap();
    let ints = [0, i32::MIN, i32::MAX, 0, -1];
    assert_eq!(order("desc_a", &ints, &[]), [2, 0, 3, 4, 1]);
    assert_eq!(order("asc_a", &ints, &[]), [1, 4, 0, 3, 2]);
    let nan = f64::NAN;
    let floats = [nan, 0.0, f64::INFINITY, -0.0, nan, f64::NEG_INFINITY, 2.0];
    assert_eq!(order("desc_c", &[], &floats), [2, 6, 1, 3, 5, 0, 4]);
    assert_eq!(order("asc_c", &[], &floats), [5, 1, 3, 6, 2, 0, 4]);
    assert_eq!(order("desc_c", &[], &[nan; 5]), [0, 1, 2, 3, 4]);
    assert_eq!(order("asc_c", &[], &[1.0, nan]), [0, 1]);
    assert_eq!(order("desc_c", &[], &[nan, 1.0]), [1, 0]);
    // Two that are no number are equal, so the next list decides.
    assert_eq!(order("desc_ca", &[1, 2, 3], &[nan, 5.0, nan]), [1, 2, 0]);
    assert_eq!(order("asc_ca", &[3, 2, 1], &[-0.0, 0.0, -0.0]), [2, 1, 0]);
}

/// Acceptance D: a list that is shorter or longer is a failure in every position.
#[test]
fn lists_of_different_lengths_are_minus_two() {
    let h = Host::new("positions_lengths");
    let (ints, floats) = ([3, 1, 2, 5], [0.5, 1.5, -1.5, 0.0]);
    let mut refused = 0;
    for n in 0..64usize {
        let (la, lb, lc) = (n % 4, n / 4 % 4, n / 16);
        let given = (&ints[..la], &ints[..lb], &floats[..lc]);
        for keys in KEYS {
            let used: Vec<usize> = keys
                .chars()
                .map(|k| match k {
                    'a' => la,
                    'b' => lb,
                    _ => lc,
                })
                .collect();
            let same = used.iter().all(|l| *l == used[0]);
            refused += usize::from(!same);
            for way in ["desc", "asc"] {
                let got = h.ask(&format!("{way}_{keys}"), given);
                if same {
                    assert_eq!(got.map(|o| o.len()), Ok(used[0]), "{way}_{keys} {given:?}");
                } else {
                    assert_eq!(got, Err(OUT_OF_RANGE), "{way}_{keys} {given:?}");
                }
            }
        }
    }
    assert!(refused > 200, "{refused}");
    // Before `result n` the host's buffer is as it was. After it the length is written and the
    // elements are zero, as with every failure there (SPEC-array-return §2.4).
    for (name, needed, left) in [
        ("before_result", -777, [-1; 3]),
        ("after_result", 2, [0, 0, -1]),
    ] {
        let mut buf = [-1; 3];
        let call = |b: &[i32], buf: &mut [i32]| h.call(name, (&[4, 5], b, &[]), buf, 3);
        assert_eq!(call(&[1], &mut buf), (OUT_OF_RANGE, needed), "{name}");
        assert_eq!(buf, left, "{name}");
        assert_eq!(call(&[1, 1], &mut buf), (0, 2), "{name}");
        assert_eq!(buf, [1, 0, -1]);
    }
}

/// Acceptance E: every place, lists as well as parameters, and what is done with the answer.
#[test]
fn every_place_gives_the_same_list() {
    let h = Host::new("positions_places");
    let mut random = Random(77);
    for n in 0..40 {
        let a: Vec<i32> = (0..n).map(|_| random.below(4) as i32).collect();
        let b: Vec<i32> = (0..n).map(|_| random.below(5) as i32).collect();
        let c: Vec<f64> = (0..n)
            .map(|_| FLOATS[random.below(FLOATS.len())][0])
            .collect();
        let given = (&a[..], &b[..], &c[..]);
        let by_two = want("desc", "ab", given);
        for name in [
            "by_let",
            "by_mut",
            "by_assign",
            "of_lists",
            "of_itself",
            "goes_on",
        ] {
            assert_eq!(h.ask(name, given), Ok(by_two.clone()), "{name}: {given:?}");
        }
        let floats = want("asc", "c", given);
        assert_eq!(h.ask("of_grown_floats", given), Ok(floats));
        let handed = want("desc", "ac", given);
        assert_eq!(h.ask("handed_on", given), Ok(handed));
        let mut places = vec![0; n];
        for (place, at) in by_two.iter().enumerate() {
            places[*at as usize] = place as i32;
        }
        assert_eq!(h.ask("places", given), Ok(places));
    }
}

/// Acceptance G: no input is a slow one. The best of several runs, so that the machine's other
/// work does not decide.
#[test]
fn no_input_is_a_slow_one() {
    const N: usize = 100_000;
    let h = Host::new("positions_time");
    let mut random = Random(5);
    let any: Vec<i32> = (0..N).map(|_| random.below(1 << 30) as i32).collect();
    let mut up = any.clone();
    up.sort_unstable();
    let down: Vec<i32> = up.iter().rev().copied().collect();
    let few: Vec<i32> = any.iter().map(|v| v % 5).collect();
    let halves: Vec<i32> = up
        .iter()
        .step_by(2)
        .chain(down.iter().step_by(2))
        .copied()
        .collect();
    let mut buf = vec![0; N];
    let mut best = |a: &[i32]| -> Duration {
        (0..7)
            .map(|_| {
                let from = Instant::now();
                let got = h.call("desc_a", (a, &[], &[]), &mut buf, N as i32);
                let took = from.elapsed();
                assert_eq!(got, (0, N as i32));
                took
            })
            .min()
            .unwrap()
    };
    let usual = best(&any);
    for (what, a) in [
        ("in order", &up),
        ("in reverse", &down),
        ("all equal", &vec![7; N]),
        ("five values", &few),
        ("up and down", &halves),
    ] {
        let took = best(a);
        println!("{what}: {took:?}, any order: {usual:?}");
        assert!(took < usual * 3, "{what}: {took:?}, any order: {usual:?}");
    }
}

/// Acceptance K: ordering takes nothing from Windows that making a list does not.
#[test]
fn positions_add_no_import() {
    let imports = |tag: &str, from: &str| {
        let out = common::TempOut::new(tag);
        let src = format!("export fn f(xs: [i32]) -> [i32]! {{ return {from} }}");
        let arts = emit_artifacts(&src, tag, &out).expect("emit");
        let mut found = pe::read_imports(&arts.dll).expect("read the imports");
        found.sort();
        found
    };
    assert_eq!(
        imports("positions_with", "positions_desc(xs, xs)"),
        imports("positions_without", "xs[0..1]")
    );
}
