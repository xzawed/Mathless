//! An internal function that returns text — the VALUES, measured through a loaded module
//! (`SPEC-text-functions`).
//!
//! What the compiler refuses is in `compiler/tests/text_functions.rs`. Every export here has one
//! signature, and every answer is asked for four times: with no buffer, with one byte too few,
//! with exactly enough, and with room to spare ([`ask`]). So the buffer contract is checked at
//! each case and not in a case of its own.
#![cfg(windows)]

use core::ffi::{c_char, CStr};

use ml_oracle::Module;
use mlc::abi::{ML_ST_INDEX_OUT_OF_RANGE, ML_ST_INSUFFICIENT_BUFFER, ML_ST_OVERFLOW};
use mlc::emit::emit_artifacts;

mod common;

/// `export fn …(s: string, xs: [i32], n: i32) -> string!`
type TextFn = extern "C" fn(*const c_char, *const i32, i32, i32, *mut u8, i32, *mut i32) -> i32;

const E_NEGATIVE: i32 = 1;
const E_THREE: i32 = 2;

const SOURCE: &str = r##"
error E_NEGATIVE = 1
error E_THREE = 2

// ---- A. the module of the SPEC, and every place a call can stand ----
fn two(n: i32) -> string {
  if n < 10 { return "0" + n as string }
  return n as string
}
fn clock(minutes: i32) -> string! {
  if minutes < 0 { fail E_NEGATIVE }
  return two(minutes / 60 % 24) + ":" + two(minutes % 60)
}
export fn opening(s: string, xs: [i32], n: i32) -> string! {
  return s + " " + try clock(n) + "-" + try clock(n + 780)
}
export fn alone(s: string, xs: [i32], n: i32) -> string! { return two(n) }
export fn front(s: string, xs: [i32], n: i32) -> string! { return two(n) + s }
export fn end(s: string, xs: [i32], n: i32) -> string! { return s + two(n) }
export fn middle(s: string, xs: [i32], n: i32) -> string! { return s + two(n) + s }
export fn grouped_by_parens(s: string, xs: [i32], n: i32) -> string! { return s + (two(n) + (s + two(n + 1))) }

fn l1(n: i32) -> string { return two(n) + two(n + 1) }
fn l2(n: i32) -> string { return "(" + l1(n) + ")" + l1(n + 2) }
fn l3(n: i32) -> string { return l2(n) + l2(n + 4) }
export fn deep(s: string, xs: [i32], n: i32) -> string! { return l3(n) + "." }

fn none() -> string { return "" }
fn same(s: string) -> string { return s }
fn literal() -> string { return "lit" }
export fn empty(s: string, xs: [i32], n: i32) -> string! { return none() }
export fn empties(s: string, xs: [i32], n: i32) -> string! { return none() + none() }
export fn echoed(s: string, xs: [i32], n: i32) -> string! { return same(s) }
export fn literals(s: string, xs: [i32], n: i32) -> string! { return literal() + same("x") + none() + literal() }

fn total(xs: [i32]) -> i32 { let mut t = 0 for i in 0..1 { t = t + len(xs) } return t }
fn at(xs: [i32], i: i32) -> string! { return xs[i] as string + "/" + total(xs) as string }
fn first_over(xs: [i32], limit: i32) -> string! {
  for i in 0..len(xs) { if xs[i] > limit { return "#" + i as string } }
  return "none"
}
fn doubled(limit: i32) -> string {
  let mut k = 1
  while k < 1000 { if k > limit { return k as string } k = k * 2 }
  return "many"
}
export fn array_piece(s: string, xs: [i32], n: i32) -> string! { return try at(xs, n) + "," + try first_over(xs, n) }
export fn while_piece(s: string, xs: [i32], n: i32) -> string! { return doubled(n) + s }
// Every other kind of piece, inside a text function and beside one.
fn kinds(s: string, n: i32) -> string! {
  return byte_slice(s, 0, n) + "|" + fixed(n as f64 / 4.0, 2) + "|" + grouped(n as f64 * 1234.5, 1) + "|" + n as string
}
fn span_only(s: string, n: i32) -> string! { return byte_slice(s, n, byte_len(s)) }
export fn all_kinds(s: string, xs: [i32], n: i32) -> string! { return n as string + try kinds(s, n) + fixed(0.5, 1) + try span_only(s, n) }
// `==`, `floor` and a compared span that stand only in a text function.
fn named(s: string, x: f64) -> string! {
  if s == "abc" { return "abc!" }
  if byte_slice(s, 0, 1) == "z" { return "z!" }
  return floor(x) as i32 as string
}
export fn compares(s: string, xs: [i32], n: i32) -> string! { return try named(s, n as f64 / 2.0) }
// The arguments are computed where the call stands, from what the export computed.
export fn after_work(s: string, xs: [i32], n: i32) -> string! {
  let mut sum = 0
  for i in 0..len(xs) { sum = sum + xs[i] }
  if sum > 100 { return "sum " + two(sum - 100) }
  return two(sum) + two(sum + n)
}

// ---- C. failure ----
fn not_three(n: i32) -> string! { if n == 3 { fail E_THREE } return "x" + n as string }
fn outer(n: i32) -> string! { return "written? " + try not_three(1) + try not_three(n) }
fn outermost(n: i32) -> string! { return "really? " + try outer(n) }
export fn fails_late(s: string, xs: [i32], n: i32) -> string! { return s + s + try outermost(n) }
export fn checks_first(s: string, xs: [i32], n: i32) -> string! { if n == 3 { fail E_THREE } return try clock(n) }

// ---- D. overflow without a `!` ----
fn times(n: i32) -> string { return (n * 1000) as string }
fn thousand(n: i32) -> i32 { return n * 1000 }
fn through_helper(n: i32) -> string { return thousand(n) as string }
fn around(n: i32) -> string { return "<" + times(n) + ">" }
export fn over(s: string, xs: [i32], n: i32) -> string! { return s + times(n) }
export fn over_deep(s: string, xs: [i32], n: i32) -> string! { return s + around(n) }
export fn over_helper(s: string, xs: [i32], n: i32) -> string! { return s + through_helper(n) }
export fn over_argument(s: string, xs: [i32], n: i32) -> string! { return s + two(n * 1000) }

// ---- E. an export as a piece ----
export fn from_exports(s: string, xs: [i32], n: i32) -> string! {
  return try opening(s, xs, n) + try fails_late(s, xs, n) + try echoed(s, xs, n)
}
export fn only_an_export(s: string, xs: [i32], n: i32) -> string! { return try fails_late(s, xs, n) }
"##;

fn build(tag: &str, src: &str) -> (common::TempOut, Module) {
    let out = common::TempOut::new(&format!("text_{tag}"));
    let arts = emit_artifacts(src, "text", &out).unwrap_or_else(|e| panic!("emit {tag}: {e}"));
    let m = Module::load(arts.dll.to_str().unwrap()).expect("load text.dll");
    (out, m)
}

const ROOM: usize = 128;
const UNTOUCHED: i32 = -7;

/// One answer, and the whole buffer contract around it.
#[track_caller]
fn ask(m: &Module, name: &str, s: &CStr, xs: &[i32], n: i32) -> Result<String, i32> {
    let f: TextFn =
        unsafe { std::mem::transmute(m.symbol(format!("mlx_{name}\0").as_bytes()).unwrap()) };
    let call = |cap: i32, null: bool| {
        let mut buf = [0xAAu8; ROOM];
        let mut needed = UNTOUCHED;
        let at = if null {
            core::ptr::null_mut()
        } else {
            buf.as_mut_ptr()
        };
        let (p, len) = (xs.as_ptr(), xs.len() as i32);
        let status = f(s.as_ptr(), p, len, n, at, cap, &mut needed);
        (status, buf, needed)
    };
    let pristine = |buf: &[u8]| buf.iter().all(|&b| b == 0xAA);

    let (status, buf, needed) = call(ROOM as i32, false);
    if status != 0 {
        assert!(pristine(&buf), "{name}({n}): a failed call wrote a byte");
        assert_eq!(needed, UNTOUCHED, "{name}({n}): a failed call moved needed");
        // The size of the buffer does not decide which failure it is.
        for (cap, null) in [(0, true), (1, false)] {
            let again = call(cap, null);
            assert_eq!((again.0, again.2), (status, UNTOUCHED), "{name}({n})");
            assert!(pristine(&again.1), "{name}({n})");
        }
        return Err(status);
    }
    let size = needed as usize;
    assert_eq!(buf[size - 1], 0, "{name}({n}): no NUL at `needed`");
    assert!(pristine(&buf[size..]), "{name}({n}): wrote past `needed`");
    let text = CStr::from_bytes_until_nul(&buf).unwrap();
    assert_eq!(text.count_bytes() + 1, size, "{name}({n}): needed is exact");

    for (cap, null) in [(0, true), (0, false), (-1, false), (needed - 1, false)] {
        let short = call(cap, null);
        assert_eq!(short.0, ML_ST_INSUFFICIENT_BUFFER, "{name}({n}) cap {cap}");
        assert_eq!(short.2, needed, "{name}({n}) cap {cap}");
        assert!(pristine(&short.1), "{name}({n}) cap {cap}");
    }
    let exact = call(needed, false);
    assert_eq!((exact.0, exact.2), (0, needed), "{name}({n}) exact fit");
    assert_eq!(exact.1, buf, "{name}({n}) exact fit");
    Ok(text.to_str().unwrap().to_string())
}

/// **Acceptance A and B.**
#[test]
fn a_text_function_is_a_piece_wherever_it_stands() {
    let (_out, m) = build("values", SOURCE);
    let xs = [5, 40, 7];
    let is = |name: &str, s: &CStr, n: i32, want: &str| {
        assert_eq!(ask(&m, name, s, &xs, n).as_deref(), Ok(want), "{name}({n})");
    };
    is("opening", c"Cafe", 540, "Cafe 09:00-22:00");
    is("alone", c"ab", 7, "07");
    is("alone", c"ab", 12, "12");
    is("alone", c"ab", -3, "0-3");
    is("front", c"ab", 7, "07ab");
    is("end", c"ab", 7, "ab07");
    is("middle", c"ab", 7, "ab07ab");
    is("middle", c"", 7, "07");
    is("grouped_by_parens", c"ab", 9, "ab09ab10");
    is("deep", c"", 5, "(0506)0708(0910)1112.");
    is("empty", c"ab", 0, "");
    is("empties", c"ab", 0, "");
    is("echoed", c"abc", 0, "abc");
    is("echoed", c"", 0, "");
    is("literals", c"", 0, "litxlit");
    is("array_piece", c"", 1, "40/3,#0");
    is("array_piece", c"", 2, "7/3,#0");
    is("while_piece", c"!", 5, "8!");
    is("while_piece", c"!", 5000, "many!");
    is("all_kinds", c"abcdef", 3, "3abc|0.75|3,703.5|30.5def");
    is("all_kinds", c"abcdef", 6, "6abcdef|1.50|7,407.0|60.5");
    is("compares", c"abc", 9, "abc!");
    is("compares", c"zed", 9, "z!");
    is("compares", c"m", 9, "4");
    is("after_work", c"", 3, "5255");
    assert_eq!(
        ask(&m, "after_work", c"", &[60, 45], 3).as_deref(),
        Ok("sum 05")
    );
    assert_eq!(
        ask(&m, "array_piece", c"", &[1, 2], 1).as_deref(),
        Ok("2/2,#1")
    );
    assert_eq!(
        ask(&m, "array_piece", c"", &[1], 0).as_deref(),
        Ok("1/1,#0")
    );
    drop(m);
}

/// **Acceptance C and D** — [`ask`] checks that nothing was touched.
#[test]
fn a_failure_deep_inside_a_piece_is_the_status_and_nothing_is_written() {
    let (_out, m) = build("failures", SOURCE);
    let xs = [5, 40, 7];
    let fails = |name: &str, n: i32, want: i32| {
        assert_eq!(ask(&m, name, c"ab", &xs, n), Err(want), "{name}({n})");
    };
    let is = |name: &str, n: i32, want: &str| {
        assert_eq!(ask(&m, name, c"ab", &xs, n).as_deref(), Ok(want));
    };
    fails("opening", -1, E_NEGATIVE);
    fails("fails_late", 3, E_THREE);
    is("fails_late", 4, "ababreally? written? x1x4");
    fails("checks_first", 3, E_THREE);
    fails("checks_first", -1, E_NEGATIVE);
    is("checks_first", 61, "01:01");
    fails("array_piece", 3, ML_ST_INDEX_OUT_OF_RANGE);
    fails("array_piece", -1, ML_ST_INDEX_OUT_OF_RANGE);
    fails("all_kinds", 3, ML_ST_INDEX_OUT_OF_RANGE);
    is("all_kinds", 2, "2ab|0.50|2,469.0|20.5");

    const LIMIT: i32 = i32::MAX / 1000;
    for (name, at_the_limit) in [
        ("over", "ab2147483000"),
        ("over_deep", "ab<2147483000>"),
        ("over_helper", "ab2147483000"),
        ("over_argument", "ab2147483000"),
    ] {
        is(name, LIMIT, at_the_limit);
        fails(name, LIMIT + 1, ML_ST_OVERFLOW);
        fails(name, -LIMIT - 1, ML_ST_OVERFLOW);
    }
    fails("from_exports", 3, E_THREE);
    fails("from_exports", -1, E_NEGATIVE);
    drop(m);
}

/// **Acceptance E** — the text an export gives the host is the text it gives the module.
#[test]
fn an_export_called_inside_gives_what_the_host_receives() {
    let (_out, m) = build("exports", SOURCE);
    let xs = [5];
    for n in [0, 4, 540, 3, -1] {
        let host = |name: &str| ask(&m, name, c"ab", &xs, n);
        let joined = host("opening")
            .and_then(|a| host("fails_late").map(|b| a + &b))
            .and_then(|ab| host("echoed").map(|c| ab + &c));
        assert_eq!(host("from_exports"), joined, "n = {n}");
        assert_eq!(host("only_an_export"), host("fails_late"), "n = {n}");
    }
    drop(m);
}

/// **Acceptance C, the order** — `string_slice.rs::the_leftmost_failing_piece_decides_the_status`
/// with text calls among the pieces: the failure may be the callee's own, its argument's, or a
/// piece's beside it.
#[test]
fn the_leftmost_failing_piece_decides_even_when_it_is_a_call() {
    let overflowing = [
        "(n * 1000) as string",
        "times(n)",
        "times_try(n)",
        "same(n * 1000)",
        "around(n)",
    ];
    let out_of_range = [
        "xs[m] as string",
        "byte_slice(s, 0, m)",
        "at(xs, m)",
        "same(xs[m])",
        "around_at(xs, m)",
        "cut(s, m)",
    ];
    let failing = ["refuse(n)", "around_refuse(n)"];
    let marked = [
        "times_try",
        "at",
        "around_at",
        "cut",
        "refuse",
        "around_refuse",
    ];
    let piece = |text: &str| {
        let name = text.split('(').next().unwrap();
        if marked.contains(&name) {
            format!("try {text}")
        } else {
            text.to_string()
        }
    };
    let kinds: Vec<(&str, i32)> = (overflowing.iter().map(|&t| (t, ML_ST_OVERFLOW)))
        .chain(out_of_range.iter().map(|&t| (t, ML_ST_INDEX_OUT_OF_RANGE)))
        .chain(failing.iter().map(|&t| (t, 9)))
        .collect();
    let mut src = String::from(
        "error E = 9\n\
         fn times(n: i32) -> string { return (n * 1000) as string }\n\
         fn times_try(n: i32) -> string! { return (n * 1000) as string }\n\
         fn same(n: i32) -> string { return n as string }\n\
         fn around(n: i32) -> string { return \"<\" + times(n) + \">\" }\n\
         fn at(xs: [i32], m: i32) -> string! { return xs[m] as string }\n\
         fn around_at(xs: [i32], m: i32) -> string! { return \"<\" + try at(xs, m) + \">\" }\n\
         fn cut(s: string, m: i32) -> string! { return byte_slice(s, 0, m) }\n\
         fn refuse(n: i32) -> string! { if n > 5 { fail E } return \"\" }\n\
         fn around_refuse(n: i32) -> string! { return \"<\" + try refuse(n) + \">\" }\n",
    );
    let mut cases = Vec::new();
    for (left, want) in &kinds {
        for (right, other) in &kinds {
            if want == other {
                continue;
            }
            // Directly in the export, and inside a text function.
            let text = format!("\"a\" + {} + s + {}", piece(left), piece(right));
            let k = cases.len();
            src += &format!(
                "export fn p{k}(s: string, xs: [i32], n: i32, m: i32) -> string! {{ return {text} }}\n\
                 fn t{k}(s: string, xs: [i32], n: i32, m: i32) -> string! {{ return {text} }}\n\
                 export fn q{k}(s: string, xs: [i32], n: i32, m: i32) -> string! {{ return s + try t{k}(s, xs, n, m) }}\n"
            );
            cases.push((text, *want));
        }
    }
    assert_eq!(cases.len(), 13 * 13 - 25 - 36 - 4);
    let (_out, m) = build("order", &src);
    type PairFn =
        extern "C" fn(*const c_char, *const i32, i32, i32, i32, *mut u8, i32, *mut i32) -> i32;
    let xs = [1i32, 2];
    let mut wrong = Vec::new();
    for (k, (text, want)) in cases.iter().enumerate() {
        for form in ["p", "q"] {
            let sym = format!("mlx_{form}{k}\0");
            let f: PairFn = unsafe { std::mem::transmute(m.symbol(sym.as_bytes()).unwrap()) };
            let mut buf = [0xAAu8; 64];
            let mut needed = UNTOUCHED;
            let (n, m) = (2_147_484, 12);
            let status = f(
                c"ab".as_ptr(),
                xs.as_ptr(),
                2,
                n,
                m,
                buf.as_mut_ptr(),
                64,
                &mut needed,
            );
            if status != *want {
                wrong.push(format!("{form}: {text}: want {want}, got {status}"));
            }
            assert!(buf.iter().all(|&b| b == 0xAA), "{form}: {text}");
            assert_eq!(needed, UNTOUCHED, "{form}: {text}");
        }
    }
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.join("\n"));
    drop(m);
}

/// **Acceptance K** — a host that overlaps its input and its output breaks the contract, and a
/// text function reads the input again while the output is being written. The answer may then be
/// anything; what is asserted is where the module writes and how far it reads.
///
/// Reading is the half a text function adds. Before it, everything was read before the first
/// byte was written; now `byte_len(s)` can run after the NUL that ended `s` was overwritten, and
/// would walk on into whatever follows. `far` fails with a status of its own if that happens.
#[test]
fn an_overlapping_buffer_is_never_written_or_read_past_its_end() {
    const E_FAR: i32 = 5;
    const CAP: usize = 24;
    const LEFT: usize = 16;
    let src = "error E_FAR = 5\n\
         fn far(s: string) -> string! { if byte_len(s) > 60 { fail E_FAR } return byte_len(s) as string }\n\
         fn echo(s: string) -> string { return s + s }\n\
         fn width(s: string) -> string { let k = byte_len(s) if k > 6 { return (k * 1000000) as string } return k as string }\n\
         fn cut(s: string) -> string! { return byte_slice(s, byte_len(s) / 2, byte_len(s)) }\n\
         fn money(s: string) -> string! { return grouped(byte_len(s) as f64 * 1000000.5, 2) }\n\
         fn chosen(s: string) -> string { if s == \"abcdef\" { return \"same\" } return \"it is a different string\" }\n\
         export fn a(s: string) -> string! { return s + try far(s) }\n\
         export fn b(s: string) -> string! { return try far(s) + s + try far(s) }\n\
         export fn c(s: string) -> string! { return \"0123\" + echo(s) + try far(s) }\n\
         export fn d(s: string) -> string! { return \"01234567\" + width(s) + try far(s) }\n\
         export fn e(s: string) -> string! { return \"012\" + try cut(s) + try far(s) + try cut(s) }\n\
         export fn g(s: string) -> string! { return \"012\" + try money(s) + try far(s) }\n\
         export fn h(s: string) -> string! { return \"01\" + chosen(s) + try far(s) }\n";
    let (_out, m) = build("overlap", src);
    type Fn1 = extern "C" fn(*const c_char, *mut u8, i32, *mut i32) -> i32;
    let mut answers = 0;
    let mut changed = 0;
    for name in ["a", "b", "c", "d", "e", "g", "h"] {
        let f: Fn1 =
            unsafe { std::mem::transmute(m.symbol(format!("mlx_{name}\0").as_bytes()).unwrap()) };
        // What a host that keeps them apart receives.
        let mut apart = [0xAAu8; CAP];
        let mut needed = UNTOUCHED;
        let status = f(
            c"abcdef".as_ptr(),
            apart.as_mut_ptr(),
            CAP as i32,
            &mut needed,
        );
        // `h` does not fit: then nothing is written, wherever the two buffers lie.
        assert!(status == 0 || status == ML_ST_INSUFFICIENT_BUFFER, "{name}");
        for at in 0..LEFT + CAP {
            // [ LEFT bytes | the output, CAP bytes | 0xAA … | one NUL at the very end ]
            let mut arena = [0xAAu8; 256];
            *arena.last_mut().unwrap() = 0;
            arena[at..at + 7].copy_from_slice(b"abcdef\0");
            let before = arena;
            let base = arena.as_mut_ptr();
            let mut needed = UNTOUCHED;
            let status = f(
                unsafe { base.add(at) } as *const c_char,
                unsafe { base.add(LEFT) },
                CAP as i32,
                &mut needed,
            );
            let end = LEFT + CAP;
            assert_eq!(arena[..LEFT], before[..LEFT], "{name} at {at}: before it");
            assert_eq!(arena[end..], before[end..], "{name} at {at}: past ml_cap");
            assert_ne!(status, E_FAR, "{name} at {at}: read on past the end of `s`");
            answers += 1;
            changed += i32::from(arena[LEFT..end] != apart);
        }
    }
    // The overlap has to matter somewhere, or this measured seven ordinary calls.
    assert!(changed > 0 && changed < answers, "{changed} of {answers}");
    drop(m);
}

/// The example a host links against: its three exports, by name.
#[test]
fn the_parcel_example_answers() {
    let out = common::TempOut::new("text_parcel");
    let arts = emit_artifacts(include_str!("../../../examples/parcel.mls"), "parcel", &out)
        .unwrap_or_else(|e| panic!("emit parcel: {e}"));
    let m = Module::load(arts.dll.to_str().unwrap()).expect("load parcel.dll");
    type Two = extern "C" fn(i32, i32, *mut u8, i32, *mut i32) -> i32;
    type Notice = extern "C" fn(*const c_char, i32, i32, i32, *mut u8, i32, *mut i32) -> i32;
    let window: Two = unsafe { std::mem::transmute(m.symbol(b"mlx_parcel_window\0").unwrap()) };
    let receipt: Two = unsafe { std::mem::transmute(m.symbol(b"mlx_parcel_receipt\0").unwrap()) };
    let notice: Notice = unsafe { std::mem::transmute(m.symbol(b"mlx_parcel_notice\0").unwrap()) };

    let answer = |call: &dyn Fn(*mut u8, i32, *mut i32) -> i32| {
        let mut buf = [0u8; 96];
        let mut needed = UNTOUCHED;
        let status = call(buf.as_mut_ptr(), 96, &mut needed);
        if status != 0 {
            assert_eq!((buf, needed), ([0; 96], UNTOUCHED));
            return Err(status);
        }
        let text = std::str::from_utf8(&buf[..needed as usize - 1]).unwrap();
        Ok(text.to_string())
    };
    let window = |a, b| answer(&|p, cap, n| window(a, b, p, cap, n));
    let receipt = |grams, paid| answer(&|p, cap, n| receipt(grams, paid, p, cap, n));
    let notice = |name: &CStr, grams, a, b| {
        answer(&|p, cap, n| notice(name.as_ptr(), grams, a, b, p, cap, n))
    };
    let ok = |text: &str| Ok(text.to_string());
    const E_BAD_TIME: i32 = 1;
    const E_BAD_SIZE: i32 = 2;

    assert_eq!(window(545, 1110), ok("09:05-18:30"));
    assert_eq!(window(-1, 0), Err(E_BAD_TIME));
    assert_eq!(window(0, 1440), Err(E_BAD_TIME));
    assert_eq!(
        notice(c"Kim", 700, 545, 1110),
        ok("Kim 09:05-18:30 (3,500원)")
    );
    // The weight is looked at first, whatever the pieces are.
    assert_eq!(notice(c"Kim", 0, 545, 1440), Err(E_BAD_SIZE));
    assert_eq!(notice(c"Kim", 700, 545, 1440), Err(E_BAD_TIME));
    assert_eq!(receipt(700, 5000), ok("5,000원 - 3,500원 = 1,500원"));
    assert_eq!(receipt(5001, 5000), ok("1,000원 부족"));
}

/// A text is measured in an i32. One byte past what that holds is `-3`, and the longest one it
/// does hold is still told to the byte.
///
/// The sum used to wrap to a negative number, which is below every capacity: a probe with a NULL
/// buffer then went on to write through it and took the host down. It needs sixty copies of a
/// long string, or thirty functions that each say something twice.
#[test]
fn a_text_longer_than_an_i32_can_count_is_an_overflow() {
    let twenty = ["s"; 20].join(" + ");
    let sixty = format!("({twenty}) + ({twenty}) + ({twenty})");
    let src = format!(
        "fn told(s: string, end: string) -> string {{ return {sixty} + end }}\n\
         export fn chain(s: string, xs: [i32], n: i32) -> string! {{\n\
           if n == 7 {{ return {sixty} + \"1234567\" }}\n\
           return {sixty} + \"123456\"\n\
         }}\n\
         export fn called(s: string, xs: [i32], n: i32) -> string! {{\n\
           if n == 7 {{ return told(s, \"1234567\") }}\n\
           if n == 6 {{ return told(s, \"123456\") }}\n\
           return told(s, \"123\") + told(\"\", \"4567\")\n\
         }}\n"
    );
    let (_out, m) = build("too_long", &src);
    let s = std::ffi::CString::new(vec![b'a'; 35_791_394]).unwrap();
    for (name, n, want) in [
        ("chain", 6, (ML_ST_INSUFFICIENT_BUFFER, i32::MAX)),
        ("chain", 7, (ML_ST_OVERFLOW, UNTOUCHED)),
        ("called", 6, (ML_ST_INSUFFICIENT_BUFFER, i32::MAX)),
        ("called", 7, (ML_ST_OVERFLOW, UNTOUCHED)),
        ("called", 0, (ML_ST_OVERFLOW, UNTOUCHED)),
    ] {
        let f: TextFn =
            unsafe { std::mem::transmute(m.symbol(format!("mlx_{name}\0").as_bytes()).unwrap()) };
        // With room first: a wrapped count writes inside `cap` there, and answers 0.
        let mut buf = [0xAAu8; 16];
        let mut needed = UNTOUCHED;
        let status = f(
            s.as_ptr(),
            [0].as_ptr(),
            1,
            n,
            buf.as_mut_ptr(),
            16,
            &mut needed,
        );
        assert_eq!((status, needed), want, "{name}({n})");
        assert_eq!(buf, [0xAA; 16], "{name}({n})");
        let mut needed = UNTOUCHED;
        let null = core::ptr::null_mut();
        let status = f(s.as_ptr(), [0].as_ptr(), 1, n, null, 0, &mut needed);
        assert_eq!((status, needed), want, "{name}({n}), the probe");
    }
}
