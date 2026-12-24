//! Array-return slice — acceptance B and C (E2).
//!
//! The frontend is pinned in `compiler/tests/array_return.rs` and the emitted signature with
//! it. This file asks the only question that matters afterwards: does a real host, holding
//! real memory, get the right answers across the C ABI — and does Q12's hardest promise
//! survive?
//!
//! **That promise is the reason this slice was hard.** Q12 says a truncated call writes
//! nothing. String return kept it with a two-pass count-then-copy, which array elements
//! cannot have: they must be computed. The `result <n>` statement is what replaces the second
//! pass — it declares the length, and the capacity check happens there, before any element is
//! written. `truncation_writes_not_one_byte` is the test that says whether that worked, and it
//! compares the whole buffer byte by byte rather than trusting a status code.
#![cfg(windows)]

use ml_oracle::{pe, Module};
use mlc::abi::ML_ST_INSUFFICIENT_BUFFER;
use mlc::emit::emit_artifacts;

mod common;

/// A byte that is neither NUL nor plausible data, so "written" and "not written" are both
/// visible. The string-return slice built this habit and it is reused verbatim here.
const CANARY: u8 = 0xAA;

/// Build an example into a temp tree that **removes itself**.
///
/// `common::TempOut` rather than a bare `temp_dir()` path, and that is not style. This helper
/// used to clear its directory on ENTRY only, and the name carries the process id — so the
/// next run picked a different name and the old tree stayed forever. Measured 2026-09-12:
/// 72 leftover `mlc_arr_ret_*` directories from six hours of work, and **every leaked tree on
/// this machine came from this one file**; its siblings (`array_input.rs`, `rounding.rs`,
/// `out_params.rs`) remove at the end of each test and leaked nothing.
///
/// That entry-only pattern is exactly what `STATUS.md` §5-5.7 diagnosed and fixed across four
/// files. This file was written afterwards and reintroduced it, which is why the fix here is
/// the RAII guard nine other test files already use: a convention that cannot be forgotten
/// at the end of a test, because there is no end-of-test step to forget.
fn build(name: &str, tag: &str) -> (common::TempOut, Module) {
    let src = match name {
        "schedule" => include_str!("../../../examples/schedule.mls"),
        "allocate" => include_str!("../../../examples/allocate.mls"),
        other => panic!("no such example: {other}"),
    };
    let out = common::TempOut::new(&format!("arr_ret_{tag}"));
    let arts = emit_artifacts(src, name, &out).unwrap_or_else(|e| panic!("emit {name}: {e}"));
    let m = Module::load(arts.dll.to_str().unwrap()).unwrap_or_else(|e| panic!("load: {e}"));
    (out, m)
}

/// `int32_t mlx_schedule(int32_t, int32_t, int32_t*, int32_t, int32_t*)`
type Schedule = unsafe extern "C" fn(i32, i32, *mut i32, i32, *mut i32) -> i32;
/// `int32_t mlx_allocate(const int32_t*, int32_t, int32_t, int32_t*, int32_t, int32_t*)`
type Allocate = unsafe extern "C" fn(*const i32, i32, i32, *mut i32, i32, *mut i32) -> i32;
/// `int32_t mlx_in_stock(const int32_t*, int32_t, bool*, int32_t, int32_t*)`
type InStock = unsafe extern "C" fn(*const i32, i32, *mut bool, i32, *mut i32) -> i32;
/// `int32_t mlx_one_payment(int32_t, int32_t, int32_t, int32_t*)` — the D17 shape, unchanged.
type OnePayment = unsafe extern "C" fn(i32, i32, i32, *mut i32) -> i32;

/// B1 — the values, and `*ml_needed` in ELEMENTS.
#[test]
fn a_host_gets_the_whole_schedule_from_one_call() {
    let (_d, m) = build("schedule", "b1");
    let schedule: Schedule = unsafe { std::mem::transmute(m.symbol(b"mlx_schedule\0").unwrap()) };

    let mut buf = [0i32; 16];
    let mut needed = -999i32;
    let st = unsafe { schedule(100_000, 7, buf.as_mut_ptr(), 16, &mut needed) };

    assert_eq!(st, 0, "a fitting call succeeds");
    assert_eq!(
        needed, 7,
        "*ml_needed counts ELEMENTS, not bytes (SPEC §2.2)"
    );
    // 100000 / 7 is 14285 with 5 left over; the example folds nothing, so the parts are equal
    // and the host can see the remainder for itself. Asserting the sum rather than each
    // element is deliberate: it would catch an off-by-one in the loop that equal elements hide.
    assert_eq!(buf[..7], [14_285; 7], "every element written");
    assert_eq!(buf[..7].iter().sum::<i32>(), 99_995);
}

/// B5 — elements the author's loop never assigns come back as zero, not as whatever the host
/// left in its buffer (SPEC §2.5).
///
/// The buffer is filled with canary first, so "the module zeroed it" and "the host's bytes
/// survived" are distinguishable. Without the fill this test would pass on a zeroed stack.
#[test]
fn unwritten_elements_are_zero_and_not_the_hosts_bytes() {
    let (_d, m) = build("allocate", "b5");
    let allocate: Allocate = unsafe { std::mem::transmute(m.symbol(b"mlx_allocate\0").unwrap()) };

    let stock = [10i32, 20, 5];
    let mut buf = [0i32; 8];
    for b in buf.iter_mut() {
        *b = i32::from_ne_bytes([CANARY; 4]);
    }
    let mut needed = -999i32;
    // `want` of 10 is satisfied by the first warehouse, so the loop writes 10 then 0 then 0 —
    // the zeros here come from the fill, and the test cannot tell them apart from written
    // zeros. That is fine: what it CAN tell is that no canary survives.
    let st = unsafe { allocate(stock.as_ptr(), 3, 10, buf.as_mut_ptr(), 8, &mut needed) };

    assert_eq!(st, 0);
    assert_eq!(needed, 3);
    assert_eq!(buf[..3], [10, 0, 0]);
    assert!(
        buf[..3]
            .iter()
            .all(|&v| v != i32::from_ne_bytes([CANARY; 4])),
        "an element the module did not write must be ZERO, not the host's leftover bytes"
    );
}

/// **B2 — the promise this slice exists to keep.** Truncation is a failure, and not one byte
/// of the host's buffer is touched.
///
/// Compared byte by byte rather than element by element: a partial write of three elements
/// out of seven would leave the tail intact and an element-wise check on the tail would pass.
#[test]
fn truncation_writes_not_one_byte() {
    let (_d, m) = build("schedule", "b2");
    let schedule: Schedule = unsafe { std::mem::transmute(m.symbol(b"mlx_schedule\0").unwrap()) };

    let mut buf = [0u8; 3 * 4];
    buf.fill(CANARY);
    let mut needed = -999i32;
    let st = unsafe {
        schedule(
            100_000,
            7,
            buf.as_mut_ptr().cast::<i32>(),
            3, // room for three elements; the answer needs seven
            &mut needed,
        )
    };

    assert_eq!(
        st, ML_ST_INSUFFICIENT_BUFFER,
        "truncation is a FAILURE, not a short success"
    );
    assert_eq!(needed, 7, "and the host is told the exact size it needs");
    assert!(
        buf.iter().all(|&b| b == CANARY),
        "the module wrote into a buffer it had already decided was too small: {buf:?}"
    );
}

/// B3 — the probe idiom, and that it converges in exactly two calls.
///
/// `ml_buf` is NULL here, which SPEC §2.7 permits only when `ml_cap` is 0. The allocation
/// deliberately uses `n * size_of::<i32>()`, because the unit trap this slice adds is a host
/// that allocates `*ml_needed` BYTES and then promises that many ELEMENTS.
#[test]
fn the_probe_converges_in_two_calls() {
    let (_d, m) = build("schedule", "b3");
    let schedule: Schedule = unsafe { std::mem::transmute(m.symbol(b"mlx_schedule\0").unwrap()) };

    let mut needed = -999i32;
    let st = unsafe { schedule(100_000, 7, std::ptr::null_mut(), 0, &mut needed) };
    assert_eq!(st, ML_ST_INSUFFICIENT_BUFFER, "a probe reports truncation");
    assert_eq!(needed, 7);

    let mut heap = vec![0i32; needed as usize];
    let mut again = -999i32;
    let st = unsafe { schedule(100_000, 7, heap.as_mut_ptr(), needed, &mut again) };
    assert_eq!(st, 0, "the second call fits, always");
    assert_eq!(again, needed);
}

/// B4 and B8 — an exact fit succeeds, and a negative capacity is read as zero rather than as
/// a huge unsigned number (SPEC §2.7, the `_snprintf(count < 0)` hazard).
#[test]
fn an_exact_fit_succeeds_and_a_negative_capacity_is_zero() {
    let (_d, m) = build("schedule", "b4");
    let schedule: Schedule = unsafe { std::mem::transmute(m.symbol(b"mlx_schedule\0").unwrap()) };

    let mut buf = [0i32; 7];
    let mut needed = -999i32;
    let st = unsafe { schedule(100_000, 7, buf.as_mut_ptr(), 7, &mut needed) };
    assert_eq!(st, 0, "cap == needed is a SUCCESS");
    assert_eq!(needed, 7);

    let mut canary = [0u8; 7 * 4];
    canary.fill(CANARY);
    let mut needed = -999i32;
    let st = unsafe {
        schedule(
            100_000,
            7,
            canary.as_mut_ptr().cast::<i32>(),
            -5,
            &mut needed,
        )
    };
    assert_eq!(
        st, ML_ST_INSUFFICIENT_BUFFER,
        "a negative cap holds nothing"
    );
    assert_eq!(needed, 7);
    assert!(
        canary.iter().all(|&b| b == CANARY),
        "a negative capacity must not be read as an enormous one"
    );
}

/// **C — the slice's actual argument, measured.**
///
/// Warehouse allocation is sequentially dependent: what warehouse `w` gives depends on what
/// the earlier ones took. Before this slice the host called once per warehouse and the module
/// re-walked the prefix each time, so the rule was cut into n pieces the host reassembled.
/// One call now answers all of it.
#[test]
fn the_sequential_rule_answers_in_one_call() {
    let (_d, m) = build("allocate", "c");
    let allocate: Allocate = unsafe { std::mem::transmute(m.symbol(b"mlx_allocate\0").unwrap()) };

    let stock = [10i32, 20, 5];
    let mut got = [0i32; 3];
    let mut needed = -999i32;
    let st = unsafe { allocate(stock.as_ptr(), 3, 25, got.as_mut_ptr(), 3, &mut needed) };

    assert_eq!(st, 0);
    assert_eq!(needed, 3);
    assert_eq!(got, [10, 15, 0], "fill in order until the order is met");
    assert_eq!(
        got.iter().sum::<i32>(),
        25,
        "and the parts sum to the order"
    );
}

/// An empty result is an ordinary success, not a truncation — even through a NULL buffer.
///
/// It is the one case where `ml_cap == 0` and the call still succeeds, so it is also the case
/// that proves the zero fill never dereferences a NULL it was told holds nothing.
#[test]
fn an_empty_result_with_a_null_buffer_is_a_success() {
    let (_d, m) = build("allocate", "empty");
    let allocate: Allocate = unsafe { std::mem::transmute(m.symbol(b"mlx_allocate\0").unwrap()) };

    let mut needed = -999i32;
    let st = unsafe {
        allocate(
            std::ptr::null(),
            0,
            25,
            std::ptr::null_mut(),
            0,
            &mut needed,
        )
    };
    assert_eq!(st, 0, "nothing to write is not a failure to write");
    assert_eq!(needed, 0);
}

/// §2.6 — a `[bool]` result is ONE BYTE per element, which is the width the generated Delphi
/// unit's `PBoolean` promises.
///
/// Read back through a `[u8]` rather than a `[bool]`, so a module writing four-byte booleans
/// would show up as a stride error here instead of as undefined behaviour in a host.
#[test]
fn a_bool_result_is_one_byte_per_element() {
    let (_d, m) = build("allocate", "bool");
    let in_stock: InStock = unsafe { std::mem::transmute(m.symbol(b"mlx_in_stock\0").unwrap()) };

    let stock = [3i32, 0, 7, 0];
    let mut raw = [CANARY; 8];
    let mut needed = -999i32;
    let st = unsafe {
        in_stock(
            stock.as_ptr(),
            4,
            raw.as_mut_ptr().cast::<bool>(),
            8,
            &mut needed,
        )
    };

    assert_eq!(st, 0);
    assert_eq!(needed, 4);
    assert_eq!(
        raw[..4],
        [1, 0, 1, 0],
        "one byte per element, in order — a four-byte bool would spread these out"
    );
    assert_eq!(
        raw[4], CANARY,
        "and it must not write past the elements it declared"
    );
}

/// A NON-array export in the same module still has the plain D17 shape.
///
/// This is the test that says the buffer triple is added per FUNCTION, not per module. A
/// backend that decided "this module returns an array" rather than "this function does" would
/// pass every other test in this file and break every scalar export beside it -- and the
/// generated header would agree with the mistake, because both come from the same place.
///
/// `one_payment` is also the workaround the slice replaced: one call per month. Keeping it
/// callable is deliberate; a host that wants a single month should not have to take the whole
/// schedule. Since SPEC-wide-intermediates it spreads the remainder (the difference of two
/// cumulative shares) instead of folding it into the first month.
#[test]
fn a_scalar_export_beside_an_array_one_keeps_the_plain_d17_shape() {
    let (_d, m) = build("schedule", "scalar");
    let one: OnePayment = unsafe { std::mem::transmute(m.symbol(b"mlx_one_payment\0").unwrap()) };

    // floor(100000·(m+1)/7) − floor(100000·m/7): the five left over land one each on months
    // 1, 2, 4, 5 and 6.
    let mut months = [0i32; 7];
    for (month, v) in months.iter_mut().enumerate() {
        assert_eq!(unsafe { one(100_000, 7, month as i32, v) }, 0);
    }
    assert_eq!(
        months,
        [14_285, 14_286, 14_286, 14_285, 14_286, 14_286, 14_286]
    );

    // And the whole schedule still sums to the principal, which the array return alone cannot
    // show: its elements are equal, so an off-by-one in the spread would be invisible there.
    assert_eq!(
        months.iter().sum::<i32>(),
        100_000,
        "the parts sum to the principal exactly"
    );

    // The input of acceptance F, which the C host asserts too: 1e9 · 3 has no i32 value, the
    // payment does (SPEC-wide-intermediates).
    let mut big = -999i32;
    assert_eq!(unsafe { one(1_000_000_000, 12, 2, &mut big) }, 0);
    assert_eq!(big, 83_333_334);

    // The domain error is untouched by this slice, and a failed call writes no out-param.
    let mut canary = 0x5A5A_5A5Ai32;
    assert!(
        unsafe { one(100_000, 7, 7, &mut canary) } > 0,
        "month 7 of 7"
    );
    assert_eq!(canary, 0x5A5A_5A5A);
}

/// **D16 and Q12's core promise: the module does not allocate.** Measured, not assumed.
///
/// This slice writes into the host's buffer — a zero fill over `n` elements and then the
/// author's own writes. Either could have lowered to a CRT call, and a `malloc` or a heap
/// entry appearing here would mean the module had started owning memory it hands back, which
/// is the exact thing D16 forbids and Q12 was designed around.
///
/// It was NOT measured when the slice landed. The string slice has the equivalent test
/// (`string_input.rs`), and the array one simply did not — found by auditing the session's
/// own output rather than by a guard (STATUS §7-3 (5): a guard's scope is a claim too).
///
/// **Stated as a COMPARISON, never as an absolute.** §7 records why: every cdylib carries the
/// same DllMain scaffolding, so the baseline already imports `memcpy` and `memset` whether or
/// not anything uses them. "This module imports no memset" would be false and "this feature
/// adds no import" is what is true — so the baseline is a scalar module built the same way,
/// and the two sets must be identical.
#[test]
fn an_array_return_adds_no_import_over_a_scalar_baseline() {
    // `TempOut` here too, for the reason the helper above records. This one DID remove at the
    // end, so it never leaked on a green run — but an end-of-test line is skipped by a panic,
    // and this file now says the RAII guard is the convention. Leaving one raw `temp_dir()`
    // behind would make that sentence false in its own file (review raised it).
    let out = common::TempOut::new("arr_imports");

    let base = emit_artifacts(
        "export fn f(x: f64) -> f64 { return x * 2.0 }",
        "baseline",
        &out,
    )
    .expect("baseline");
    let baseline = pe::read_imports(&base.dll).expect("baseline imports");

    // Both examples, because they exercise different element widths: `schedule` writes i32,
    // `allocate` writes i32 AND the one-byte bool path.
    for (src, name) in [
        (include_str!("../../../examples/schedule.mls"), "schedule"),
        (include_str!("../../../examples/allocate.mls"), "allocate"),
    ] {
        let arts = emit_artifacts(src, name, &out).unwrap_or_else(|e| panic!("emit {name}: {e}"));
        let imports = pe::read_imports(&arts.dll).expect("imports");
        println!("{name} imports = {imports:?}");
        assert_eq!(
            imports, baseline,
            "{name} adds an import a scalar module does not have. The module must not \
             allocate (D16), and the buffer protocol exists precisely so it never has to"
        );
        // Belt and braces, the way string_input.rs does it: name what is forbidden, so a
        // change that moved the BASELINE too would still be caught.
        for banned in ["malloc", "free", "calloc", "realloc", "HeapAlloc"] {
            assert!(
                !imports.iter().any(|i| i.ends_with(&format!("!{banned}"))),
                "{name} imports {banned}: {imports:?}"
            );
        }
    }
}

/// **`-2` after `result n` is NOT truncation, and a `*needed`-sized retry does not fix it.**
///
/// `HOST_ABI.md`'s DP-R9 footnote used to name one way to reach this — writing outside the
/// length the author declared — and that enumeration was narrow from the start. Measured
/// 2026-09-14: an INPUT array read out of range does it too and always could, and a span
/// comparison does it since 2026-09-13. The rule is a property, not a list: any
/// bounds-checked operation evaluated after `result n` can answer `-2`.
///
/// The part that bites a host is what review named: the status table labels every negative as
/// truncation with `*ml_needed` as the retry size, so a host branching on `status < 0` reads
/// `-2` as "your buffer is small, allocate `*ml_needed` and call again" — and gets the same
/// answer every time. That is a loop that does not converge, and this test is what stops the
/// documents from quietly going back to the narrow story.
#[test]
fn an_out_of_range_after_result_is_not_a_short_buffer() {
    let out = common::TempOut::new("arr_ret_after");
    let src = "export fn tag(s: string, xs: [i32]) -> [i32]! {\n\
               \x20 result 2\n\
               \x20 if byte_slice(s, 0, 2) == \"AB\" { result[0] = 1 }\n\
               \x20 result[1] = xs[0]\n\
               }";
    let arts = emit_artifacts(src, "after", &out).expect("emit");
    let m = Module::load(arts.dll.to_str().unwrap()).expect("load");
    let tag: extern "C" fn(
        *const core::ffi::c_char,
        *const i32,
        i32,
        *mut i32,
        i32,
        *mut i32,
    ) -> i32 = unsafe { std::mem::transmute(m.symbol(b"mlx_tag\0").unwrap()) };

    let xs = [7i32];
    let mut buf = [0i32; 8];
    let mut needed = -7i32;

    // The span is out of range: the string is one byte and the span asks for two.
    let st = tag(
        c"A".as_ptr(),
        xs.as_ptr(),
        1,
        buf.as_mut_ptr(),
        buf.len() as i32,
        &mut needed,
    );
    assert_eq!(
        st,
        mlc::abi::ML_ST_INDEX_OUT_OF_RANGE,
        "a span comparison after `result` reaches the same bail as an index"
    );
    assert_ne!(
        st, ML_ST_INSUFFICIENT_BUFFER,
        "…and it is NOT the truncation status, which is the whole hazard"
    );
    assert_eq!(
        needed, 2,
        "`*ml_needed` was already written by `result 2`, which is what makes -2 look like a \
         short buffer to a host that only checks the sign"
    );

    // The retry a `status < 0` host would make: allocate exactly `needed` and call again.
    // It returns the same thing, so that loop never converges.
    let mut retry = vec![0i32; needed as usize];
    let mut needed2 = -7i32;
    let st2 = tag(
        c"A".as_ptr(),
        xs.as_ptr(),
        1,
        retry.as_mut_ptr(),
        retry.len() as i32,
        &mut needed2,
    );
    assert_eq!(
        (st2, needed2),
        (st, needed),
        "the `*needed`-sized retry gives the identical answer — branch on \
         ML_ST_INSUFFICIENT_BUFFER, never on `status < 0`"
    );

    // …and what the footnote actually promises about the buffer: NOT that it is untouched.
    // `result n` zero-fills before the statements after it run, so a later `-2` leaves the
    // caller looking at zeros rather than at what it passed in. That is why the contract says
    // "undefined" and not "unwritten" — measured here rather than left to the word.
    assert_eq!(
        &buf[..2],
        &[0, 0],
        "`result n` zero-filled before the bail, so this is NOT the caller's data"
    );

    // The INPUT-array path, which was reachable before either string slice existed.
    let empty: [i32; 0] = [];
    let mut needed3 = -7i32;
    assert_eq!(
        tag(
            c"AB".as_ptr(),
            empty.as_ptr(),
            0,
            buf.as_mut_ptr(),
            buf.len() as i32,
            &mut needed3
        ),
        mlc::abi::ML_ST_INDEX_OUT_OF_RANGE,
        "reading an input array out of range after `result` is the oldest of the three"
    );

    drop(m);
}

/// `result[i] = e` evaluates the index, checks it, and only then evaluates `e`
/// (SPEC-generated-outputs DP-Y5). When both would fail, that order is the status the host gets.
#[test]
fn an_element_write_checks_its_index_before_it_computes_the_value() {
    let out = common::TempOut::new("arr_ret_order");
    let src = "export fn put(i: i32, x: i32) -> [i32]! {\n\
               \x20 result 1\n\
               \x20 result[i] = x + 1\n\
               }\n\
               export fn put_at_sum(i: i32, xs: [i32]) -> [i32]! {\n\
               \x20 result 1\n\
               \x20 result[i + 1] = xs[5]\n\
               }";
    let arts = emit_artifacts(src, "order", &out).expect("emit");
    let m = Module::load(arts.dll.to_str().unwrap()).expect("load");
    let put: extern "C" fn(i32, i32, *mut i32, i32, *mut i32) -> i32 =
        unsafe { std::mem::transmute(m.symbol(b"mlx_put\0").unwrap()) };
    let put_at_sum: extern "C" fn(i32, *const i32, i32, *mut i32, i32, *mut i32) -> i32 =
        unsafe { std::mem::transmute(m.symbol(b"mlx_put_at_sum\0").unwrap()) };

    let mut buf = [0i32; 1];
    let mut needed = 0i32;
    let mut call = |i, x| put(i, x, buf.as_mut_ptr(), 1, &mut needed);
    assert_eq!(call(0, 1), 0, "neither fails");
    assert_eq!(call(0, i32::MAX), mlc::abi::ML_ST_OVERFLOW, "the value");
    assert_eq!(call(9, 1), mlc::abi::ML_ST_INDEX_OUT_OF_RANGE, "the index");
    assert_eq!(
        call(9, i32::MAX),
        mlc::abi::ML_ST_INDEX_OUT_OF_RANGE,
        "both would fail, and the index is checked first"
    );

    // The index expression itself comes first too: its overflow wins over the value's bad read.
    assert_eq!(
        put_at_sum(i32::MAX, [7].as_ptr(), 1, buf.as_mut_ptr(), 1, &mut needed),
        mlc::abi::ML_ST_OVERFLOW
    );

    drop(m);
}

/// The two clamps in `result <n>`, called rather than read.
///
/// `emit_stmt`'s `ResultLen` arm carries two of them, both with a reason written above it:
/// `if __n < 0 { 0 }` (a negative LENGTH is an empty result, `SPEC-array-return` §5.2-3) and
/// `if ml_cap < 0 { 0 }` (§2.7, for the reason MSVC documents on `_snprintf(count < 0)` —
/// read as unsigned, a negative count is an enormous one).
///
/// Neither had been called with a negative. `compiler/tests/array_input.rs` pins that
/// `result -1` COMPILES — that crate has no loader, so it cannot ask more — and
/// `string_return.rs` passes `ml_cap = -1` to a STRING function, which is the other emitter.
/// So a decision recorded in a SPEC (§5.2-3) had never been checked against a running module,
/// which is the gap `STATUS.md` §9-56.1 is a table of.
///
/// What a host gets is written out as numbers rather than derived, for the reason §9-55 gives:
/// a computed expectation agrees with whatever the code does.
#[test]
fn a_negative_length_and_a_negative_capacity_are_both_clamped() {
    let out = common::TempOut::new("arr_ret_negclamp");
    let arts = emit_artifacts(
        "export fn nothing() -> [i32]! { result -1 }\n\
         export fn three() -> [i32]! {\n\
         \x20 result 3\n\
         \x20 result[0] = 7\n\
         \x20 result[1] = 8\n\
         \x20 result[2] = 9\n\
         }",
        "negclamp",
        &out,
    )
    .expect("emit negclamp");
    let m = Module::load(arts.dll.to_str().unwrap()).expect("load negclamp.dll");

    type NoArgs = unsafe extern "C" fn(*mut i32, i32, *mut i32) -> i32;
    let nothing: NoArgs = unsafe { std::mem::transmute(m.symbol(b"mlx_nothing\0").unwrap()) };
    let three: NoArgs = unsafe { std::mem::transmute(m.symbol(b"mlx_three\0").unwrap()) };

    // `result -1` — an empty result, not an error and not an enormous one.
    let mut buf = [CANARY as i32; 8];
    let mut needed = -999i32;
    let st = unsafe { nothing(buf.as_mut_ptr(), 8, &mut needed) };
    assert_eq!(st, 0, "a negative length is a value, not a failure");
    assert_eq!(needed, 0, "clamped to zero elements");
    assert!(
        buf.iter().all(|v| *v == CANARY as i32),
        "an empty result writes nothing, not even the zero fill: {buf:?}"
    );

    // …and `*ml_needed == 0` is legal HERE, unlike a string return, where it is deliberately
    // impossible (#92: the NUL makes the minimum 1, so a host cannot confuse "empty" with
    // "not written"). An array has no terminator, so zero elements really is zero — measured
    // rather than assumed, because the two ABIs use the same out-param name.
    assert_eq!(needed, 0);

    // A negative capacity with a result that needs room. This is a Q12 property, NOT a test of
    // the clamp: `__n > __cap` is a signed comparison, so `3 > -1` refuses whether or not the
    // clamp is there. Review pointed that out and it is right — the clamp's own measurement is
    // the `nothing(cap = -1)` call further down, which is where deleting it actually shows.
    let mut buf = [CANARY as i32; 8];
    let mut needed = -999i32;
    let st = unsafe { three(buf.as_mut_ptr(), -1, &mut needed) };
    assert_eq!(
        st, ML_ST_INSUFFICIENT_BUFFER,
        "a negative cap must not be read as unsigned room"
    );
    assert_eq!(needed, 3, "and the host still learns the size it needs");
    assert!(
        buf.iter().all(|v| *v == CANARY as i32),
        "a refused call writes nothing: {buf:?}"
    );

    // Both clamps at once, and **the only call in this test that the `ml_cap` clamp changes**:
    // an empty result into a negative capacity succeeds, because zero elements fit in zero
    // room. Without the clamp `0 > -1` is true and the host is refused a result that fits.
    // Measured by deleting the clamp — this is the assertion that goes red.
    let mut buf = [CANARY as i32; 8];
    let mut needed = -999i32;
    let st = unsafe { nothing(buf.as_mut_ptr(), -1, &mut needed) };
    assert_eq!(st, 0, "zero elements fit in zero room");
    assert_eq!(needed, 0);
    assert!(buf.iter().all(|v| *v == CANARY as i32), "{buf:?}");

    // The ordinary call still works, so none of the above is a module that refuses everything.
    let mut buf = [CANARY as i32; 8];
    let mut needed = -999i32;
    assert_eq!(unsafe { three(buf.as_mut_ptr(), 8, &mut needed) }, 0);
    assert_eq!(needed, 3);
    assert_eq!(&buf[..3], &[7, 8, 9]);

    drop(m);
}
