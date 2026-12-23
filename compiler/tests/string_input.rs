//! String INPUT parameters and comparison (SPEC docs/slices/SPEC-string-input.md).
//!
//! DP-S1 = NUL-terminated `const char*`. DP-S2 = opaque bytes; `==` is byte equality.
//! The values are measured against a loaded module in `hosts/rust-oracle/tests/string_input.rs`;
//! this file pins the frontend, the scope restriction, and the emitted shape.
//!
//! The scope restriction is the load-bearing part. A string can only be a PARAMETER — never a
//! return type, a local, or an `out`. All three would ask where the bytes live, and returning
//! one is the first user of the Q12 protocol, which is a separate slice (SPEC section 5.1).

use mlc::{compile_to_ir, compile_to_rust};

fn err_of(src: &str) -> String {
    format!("{:?}", compile_to_ir(src).unwrap_err()).to_lowercase()
}

#[test]
fn a_string_parameter_can_be_compared_against_a_literal() {
    // The measured business rule: the host supplies a code and the module branches on it.
    compile_to_rust(
        "export fn vat_rate(country: string) -> f64 {\n\
           if country == \"KR\" { return 0.1 }\n\
           if country == \"JP\" { return 0.08 }\n\
           return 0.0\n\
         }",
    )
    .expect("the rule from SPEC section 1.1 must compile");
}

#[test]
fn two_string_parameters_can_be_compared() {
    compile_to_rust("export fn same(a: string, b: string) -> bool { return a == b }")
        .expect("string == string");
    compile_to_rust("export fn diff(a: string, b: string) -> bool { return a != b }")
        .expect("string != string");
}

#[test]
fn a_string_lowers_to_a_borrowed_byte_pointer() {
    // DP-S1. The parameter is borrowed for the call (D16 rule 1) — no allocation anywhere.
    let rust =
        compile_to_rust("export fn f(s: string) -> bool { return s == \"x\" }").expect("compile");
    assert!(rust.contains("s: *const u8"), "{rust}");
    assert!(
        !rust.contains("String"),
        "nothing owned may appear:\n{rust}"
    );
    assert!(!rust.contains("alloc"), "no allocation:\n{rust}");
}

#[test]
fn a_literal_lowers_to_a_static_nul_terminated_array() {
    let rust =
        compile_to_rust("export fn f(s: string) -> bool { return s == \"KR\" }").expect("compile");
    // `b"KR\0"` — static storage, NUL-terminated so the comparison agrees with the C side.
    assert!(rust.contains(r#"b"KR\0""#), "{rust}");
}

#[test]
fn the_comparison_does_not_call_the_c_runtime() {
    // SPEC section 2.3: calling `strcmp` would add an import, and the import set is a
    // protection proxy (D04/D05). A byte loop costs nothing at the boundary.
    let rust =
        compile_to_rust("export fn f(s: string) -> bool { return s == \"x\" }").expect("compile");
    assert!(!rust.contains("strcmp"), "{rust}");
    assert!(!rust.contains("memcmp"), "{rust}");
    assert!(
        rust.contains("ml_streq"),
        "the emitted helper is used:\n{rust}"
    );
}

#[test]
fn the_helper_is_only_emitted_when_a_comparison_exists() {
    let plain = compile_to_rust("export fn f(s: string) -> bool { return true }")
        .expect("a string parameter that is never compared still compiles");
    assert!(
        !plain.contains("ml_streq"),
        "unused helper emitted:\n{plain}"
    );

    // The gate learned to look inside `Concat` (see `compares_strings`), and a widened gate
    // can over-emit as easily as a narrow one under-emits. A module that concatenates but
    // never compares must still not carry the helper — otherwise every string-building module
    // grows dead code, and dead code in the module is dead code in the shipped `.dll`.
    let concat = compile_to_rust("export fn f(a: string, b: string) -> string! { return a + b }")
        .expect("a concatenation without a comparison compiles");
    assert!(
        !concat.contains("ml_streq"),
        "the widened gate emitted the comparison helper for a module that never compares:\n\
         {concat}"
    );
}

#[test]
fn a_string_may_only_be_a_parameter() {
    // SPEC section 2.5. Each of these asks where the bytes live, and a return is the first
    // user of the Q12 protocol — a separate slice.
    for src in [
        "export fn f(s: string) -> string { return s }",
        "export fn f(s: string) -> bool { let t = s return t == s }",
        "export fn f(s: string, out t: string) -> bool { return true }",
    ] {
        let msg = err_of(src);
        assert!(
            msg.contains("string"),
            "{src} must be rejected naming the type: {msg}"
        );
    }
    // An INTERNAL function may take one. SPEC section 2.5 restricts the POSITION (parameter),
    // not the visibility — a borrowed pointer passed to a helper raises no new question.
    compile_to_rust(
        "fn is_kr(s: string) -> bool { return s == \"KR\" }\n\
         export fn f(c: string) -> bool { return is_kr(c) }",
    )
    .expect("an internal helper may take a string parameter");
}

#[test]
fn only_equality_is_defined_on_strings() {
    // DP-S3: the three measured rules needed `==` and nothing else.
    for src in [
        "export fn f(a: string, b: string) -> bool { return a < b }",
        "export fn f(a: string, b: string) -> bool { return a > b }",
        "export fn f(a: string) -> f64 { return a + a }",
    ] {
        assert!(compile_to_ir(src).is_err(), "{src} must be rejected");
    }
}

#[test]
fn a_string_may_not_be_compared_with_another_type() {
    // DP-I2's stance is unchanged: no implicit anything.
    for src in [
        "export fn f(a: string, b: i32) -> bool { return a == b }",
        "export fn f(a: string) -> bool { return a == 1 }",
        "export fn f(a: string) -> bool { return a == true }",
        "export fn f(a: i32) -> bool { return a == \"x\" }",
    ] {
        assert!(compile_to_ir(src).is_err(), "{src} must be rejected");
    }
}

/// **What a literal may CONTAIN** — escapes and control characters, still refused by the lexer.
///
/// This test used to be called `a_literal_must_be_plain_ascii_and_unescaped` and asserted that
/// a non-ASCII literal is refused with a message containing "ascii". Half of that claim stopped
/// being true (`SPEC-non-ascii-literals`): a non-ASCII literal is now legal where its bytes are
/// written OUT, and refused only where they would be inspected — which is about POSITION and
/// belongs to `a_non_ascii_literal_may_not_be_compared_or_passed`.
///
/// **It kept passing anyway**, and that is the point of renaming it rather than deleting it:
/// the new diagnostic says "the non-ASCII literal … may only be RETURNED", which lower-cased
/// contains "ascii". A needle satisfied by a different message is the failure STATUS §7-3
/// records, and it caught nothing here for exactly that reason.
#[test]
fn a_literal_may_not_contain_an_escape_or_a_control_character() {
    let escaped = err_of("export fn f(s: string) -> bool { return s == \"a\\nb\" }");
    assert!(
        escaped.contains("escape") || escaped.contains("\\"),
        "{escaped}"
    );
    let unterminated = format!(
        "{:?}",
        mlc::parse("export fn f(s: string) -> bool { return s == \"oops }").unwrap_err()
    )
    .to_lowercase();
    assert!(
        unterminated.contains("string") || unterminated.contains("unterminated"),
        "{unterminated}"
    );
}

#[test]
fn the_bindings_say_const_char_and_pansichar() {
    // Section 3-F. The Delphi side carries the warning too — a UnicodeString passed here
    // compiles, does not crash, and matches nothing (SPEC section 5.2).
    let ir = compile_to_ir("export fn vat_rate(country: string) -> f64 { return 0.0 }")
        .expect("compile");
    let h = mlc::header::emit_c_header(&ir, "vat");
    let pas = mlc::header::emit_delphi_unit(&ir, "vat");
    assert!(h.contains("const char* /* country */"), "{h}");
    assert!(pas.contains("country: PAnsiChar"), "{pas}");
    assert!(
        pas.to_lowercase().contains("unicodestring"),
        "the Delphi unit must warn about UnicodeString:\n{pas}"
    );
}

/// Every `ml_*` helper the generated crate CALLS must also be DEFINED in it.
///
/// Each helper is emitted behind a gate that walks the IR looking for a reason to emit it, and
/// two of those walkers (`compares_strings`, `builds_strings`) ended their `match` with
/// `_ => false`. A variant nobody thought about therefore reads as "no reason found" instead
/// of failing to compile — and `IrExprKind::Concat` was exactly that variant for
/// `compares_strings`.
///
/// Measured before the fix, with `mlc build` on
///
///     fn score(b: bool) -> i32 { if b { return 1 }  return 0 }
///     export fn label(a: string, b: string) -> string! { return "eq=" + score(a == b) as string }
///
///     mlc: codegen error: cargo build of generated crate failed ...
///     error[E0425]: cannot find function `ml_streq` in this scope
///       --> src\lib.rs:87:32
///        |
///     87 |     __n += ml_ilen(ml_fn_score(ml_streq(a, b)));
///
/// A valid program, rejected with a rustc error inside code the user never wrote.
///
/// This test is deliberately not "does `ml_streq` appear for this one input" — that is the
/// assertion that was already there, and it passed throughout. It asserts the invariant the
/// gates exist to keep, so a future helper with a future gate is covered without editing it.
#[test]
fn every_helper_the_generated_crate_calls_is_also_defined_in_it() {
    let corpus = [
        // The reproduction: the comparison is reachable only through a concat piece.
        "fn score(b: bool) -> i32 { if b { return 1 }  return 0 }\n\
         export fn label(a: string, b: string) -> string! { return \"eq=\" + score(a == b) as string }",
        // The same shape one level deeper, through a cast as well as a call.
        "fn score(b: bool) -> i32 { if b { return 1 }  return 0 }\n\
         export fn label(a: string, b: string) -> string! { return \"n=\" + (score(a == b) + 1) as string }",
        // A rounder reachable only through a concat piece — the walker that already got
        // this right, kept here so the three stay tested as one class.
        "export fn label(x: f64) -> string! { return \"n=\" + round(x) as i32 as string }",
        // A comparison in the ordinary place, so the test still fails if emission breaks
        // outright rather than only in the nested case.
        "export fn f(s: string) -> bool { return s == \"x\" }",
    ];
    for src in corpus {
        let rust = compile_to_rust(src).expect("should compile");
        // Call sites look like `ml_name(`; definitions like `fn ml_name(`.
        let mut missing = Vec::new();
        for (i, _) in rust.match_indices("ml_") {
            let rest = &rust[i..];
            let Some(open) = rest.find('(') else { continue };
            let name = &rest[..open];
            if !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                continue;
            }
            // `ml_fn_*` and `mlx_*` are the user's own functions, emitted with their bodies.
            if name.starts_with("ml_fn_") || rust.contains(&format!("fn {name}(")) {
                continue;
            }
            if !missing.contains(&name.to_string()) {
                missing.push(name.to_string());
            }
        }
        assert!(
            missing.is_empty(),
            "the generated crate calls {missing:?} but defines none of them — \
             a helper gate did not see the use.\nsource:\n{src}\n\ngenerated:\n{rust}"
        );
    }
}

/// **`byte_len(s)` — the string's length in bytes, NUL excluded** (`SPEC-string-length`).
///
/// DP-S3 closed string operations at `==`/`!=` and named length as out of scope; the user
/// reopened it on 2026-09-13 for length alone (substring drags the whole Q12 protocol along,
/// so it is a separate slice — DP-L5).
///
/// **The name is the design.** DP-L4 first recommended `len(s)`, sharing the array builtin's
/// name, and the pre-implementation review reversed it: bytes-are-not-characters (§2.2) is
/// this slice's only new risk and **the name is its only compiler-visible defence** —
/// everything else is a comment, and `SPEC-array-return` §5.2-1 already records that comments
/// are not enforced. This repository has made the same-name-different-unit trade once
/// already: `ml_cap` counts bytes for a string return and elements for an array return, and
/// §2.2 there describes the resulting overrun as possibly silent.
#[test]
fn byte_len_reads_a_string_parameter() {
    let rust = compile_to_rust(
        "export fn valid_bizno(bizno: string) -> bool { return byte_len(bizno) == 10 }",
    )
    .expect("byte_len on a string must compile");
    assert!(
        rust.contains("ml_slen"),
        "the emitted code must reuse the existing NUL-exclusive counter:\n{rust}"
    );
}

/// Acceptance H — the wrong name is refused, and the diagnostic names the right one.
///
/// This is not politeness. DP-L4's whole justification is "the name is the only
/// compiler-visible defence", so a guard has to show that the defence actually SPEAKS.
#[test]
fn the_wrong_length_builtin_names_the_right_one() {
    let err = compile_to_rust("export fn f(s: string) -> i32 { return len(s) }")
        .expect_err("`len` is the ARRAY builtin — a string must be refused")
        .to_string();
    assert!(
        err.contains("byte_len"),
        "refusing `len(s)` must point at `byte_len`, or the name is not a defence: {err}"
    );

    let err = compile_to_rust("export fn f(xs: [i32]) -> i32! { return byte_len(xs) }")
        .expect_err("`byte_len` is the STRING builtin — an array must be refused")
        .to_string();
    assert!(
        err.contains("len"),
        "refusing `byte_len(xs)` must point at `len`: {err}"
    );
}

/// A user function may not shadow `byte_len` — SPEC-string-length §3.1.
///
/// **This was missed on the first pass.** `byte_len` was added as a builtin and not added to
/// the collision check beside `len`, so `export fn byte_len(x: i32) -> i32` compiled and
/// quietly shadowed it. Found by running the SPEC's own §3.1 row rather than by reading the
/// code — which is the argument for writing that row down before implementing.
#[test]
fn a_user_function_may_not_shadow_byte_len() {
    let err = compile_to_rust("export fn byte_len(x: i32) -> i32 { return x }")
        .expect_err("`byte_len` is a builtin — a user function must not take the name")
        .to_string();
    assert!(
        err.contains("byte_len") && err.contains("built-in"),
        "the refusal must name the builtin it collides with: {err}"
    );
    // The array builtin has had this since #200; both must keep it.
    let err = compile_to_rust("export fn len(x: i32) -> i32 { return x }")
        .expect_err("`len` is a builtin too")
        .to_string();
    assert!(err.contains("built-in"), "{err}");
}

/// **`byte_len` refuses a BUILT string** — the memory-safety half of DP-K3.
///
/// A built string (`n as string`, or a concatenation) is bytes this module produces into the
/// caller's buffer at `return` time; it is not a pointer to bytes that exist yet. Every other
/// string-consuming position calls `reject_built_string` for that reason — arguments and
/// comparisons both do.
///
/// **The first implementation of `byte_len` did not**, and the consequence was measured, not
/// imagined: `byte_len(x as string)` COMPILED, all the way to a `.dll`. Review found it after
/// the three claims I had asked about all came back CONFIRMED — the answer to "what did you
/// not ask about".
#[test]
fn byte_len_refuses_a_built_string() {
    let err = compile_to_rust("export fn n(x: i32) -> i32 { return byte_len(x as string) }")
        .expect_err("a built string is not a pointer to bytes that exist — it must be refused")
        .to_string();
    assert!(
        err.contains("byte_len"),
        "the refusal must name the position: {err}"
    );

    let err =
        compile_to_rust("export fn n(a: string, b: string) -> i32 { return byte_len(a + b) }")
            .expect_err("a concatenation is a built string too")
            .to_string();
    assert!(err.contains("byte_len"), "{err}");

    // A BORROWED string is still fine — that is the whole point of the distinction.
    compile_to_rust("export fn n(s: string) -> i32 { return byte_len(s) }")
        .expect("a borrowed parameter is a real pointer and must still work");
}

/// **`byte_slice(s, from, to)` — a span of a borrowed string** (`SPEC-string-slice`).
///
/// Half-open on purpose (DP-B2, confirmed): `to` is an end OFFSET, not a length, so
/// `byte_len(s)` drops straight in as "to the end". The two builtins then measure the same
/// space — which is the repository's answer to its own three-times-measured trap of one name
/// carrying two units (`ml_cap` bytes vs elements, `ml_needed` NUL-inclusive vs `byte_len`
/// NUL-exclusive).
#[test]
fn byte_slice_takes_a_string_and_two_offsets() {
    compile_to_rust(
        "export fn bank_prefix(acct: string) -> string! { return byte_slice(acct, 0, 3) }",
    )
    .expect("a literal span of a borrowed parameter must compile");

    // `byte_len(s)` as the end is the composition DP-B2 was chosen for.
    compile_to_rust(
        "export fn tail(s: string) -> string! { return byte_slice(s, 2, byte_len(s)) }",
    )
    .expect("`byte_len(s)` must be usable as the end offset");
}

/// A user function may not shadow `byte_slice` — `SPEC-string-slice` §3.1.
///
/// `byte_len` was added as a builtin and NOT added to the collision check beside `len`, so
/// `export fn byte_len(...)` compiled and shadowed it until review found it. That is one
/// slice old; this test exists so the third builtin does not repeat the second's omission.
#[test]
fn a_user_function_may_not_shadow_byte_slice() {
    let err = compile_to_rust("export fn byte_slice(x: i32) -> i32 { return x }")
        .expect_err("`byte_slice` is a builtin — a user function must not take the name")
        .to_string();
    assert!(
        err.contains("byte_slice") && err.contains("built-in"),
        "the refusal must name the builtin it collides with: {err}"
    );
}

/// **`byte_slice` refuses a BUILT string** — `SPEC-string-slice` §2.6, the memory-safety half.
///
/// `is_built_string` is an exhaustive match whose arms are all spelled out, and a new IR kind
/// that answers `false` there silently opens every position `reject_built_string` guards.
/// That is not hypothetical: it is exactly how `byte_len(x as string)` compiled to a `.dll`
/// one slice ago.
#[test]
fn byte_slice_refuses_a_built_string() {
    for src in [
        "export fn f(x: i32) -> string! { return byte_slice(x as string, 0, 1) }",
        "export fn f(a: string, b: string) -> string! { return byte_slice(a + b, 0, 1) }",
    ] {
        let err = compile_to_rust(src)
            .expect_err("a built string has no bytes to point at yet — it must be refused")
            .to_string();
        // `contains("byte_slice")` alone is NOT enough, and this was measured on the first
        // Red: before the builtin existed, every one of these refusals read "unknown function
        // 'byte_slice'" — which satisfies that needle while enforcing nothing (STATUS §7-3).
        assert!(
            !err.contains("unknown function"),
            "the builtin is not wired up; this test would pass on the wrong diagnostic: {err}"
        );
        assert!(
            err.contains("built string") && err.contains("byte_slice"),
            "must name the rule AND the position: {err}"
        );
    }

    // …and the result of a slice is itself built, so it cannot be read back as borrowed bytes.
    let err =
        compile_to_rust("export fn f(s: string) -> i32 { return byte_len(byte_slice(s, 0, 3)) }")
            .expect_err("a slice is bytes this module writes at `return`, not a pointer")
            .to_string();
    assert!(err.contains("byte_len"), "must name the position: {err}");
}

/// The refusals in `SPEC-string-slice` §3.1 that are about the SHAPE of the call.
///
/// Each message is read, not just counted: a diagnostic that merely echoes the source token
/// can satisfy a `contains` needle while enforcing nothing (STATUS §7-3).
#[test]
fn byte_slice_refuses_the_wrong_shapes() {
    // An array is not a string, and the diagnostic says which builtin the caller wanted.
    let err = compile_to_rust("export fn f(xs: [i32]) -> string! { return byte_slice(xs, 0, 1) }")
        .expect_err("`byte_slice` is the STRING builtin")
        .to_string();
    assert!(!err.contains("unknown function"), "{err}");
    assert!(err.contains("string"), "{err}");

    // Wrong arity, both directions. The needle is the WORD, not the name: "unknown function
    // 'byte_slice'" carries the name and would otherwise pass this with nothing implemented.
    for src in [
        "export fn f(s: string) -> string! { return byte_slice(s, 0) }",
        "export fn f(s: string) -> string! { return byte_slice(s, 0, 1, 2) }",
    ] {
        let err = compile_to_rust(src)
            .expect_err("`byte_slice` takes exactly three arguments")
            .to_string();
        assert!(!err.contains("unknown function"), "{err}");
        assert!(
            err.contains("three") && err.contains("byte_slice"),
            "the refusal must say how many arguments it wanted: {err}"
        );
    }

    // A string local stays refused — the slice does not invent a place for one to live.
    let err = compile_to_rust(
        "export fn f(s: string) -> string! { let t = byte_slice(s, 0, 3) return t }",
    )
    .expect_err("a `string` local has nowhere to live: the module has no allocator")
    .to_string();
    assert!(err.contains("local"), "{err}");
}

/// **`to < from` is refused at COMPILE time when both are literals** — `SPEC-string-slice` §2.2.
///
/// This is the mitigation half-open indexing was accepted with (DP-B2). The trap is real —
/// `byte_slice(s, 2, 3)` is one byte, not three — so the cheap half of it is caught where the
/// diagnostic is good, and the rest becomes a runtime status.
#[test]
fn a_literal_backwards_span_is_refused_before_it_runs() {
    let err = compile_to_rust("export fn f(s: string) -> string! { return byte_slice(s, 3, 2) }")
        .expect_err("a backwards literal span cannot be anything but a mistake")
        .to_string();
    assert!(
        err.contains('3') && err.contains('2'),
        "the diagnostic must show BOTH offsets, or it does not teach the unit: {err}"
    );

    // The hint adds the two offsets, and `2147483647 + 5` is not an i32: the compiler itself
    // panicked here (`attempt to add with overflow`, exit 101) instead of reporting the span.
    let err = compile_to_rust(
        "export fn f(s: string) -> string! { return byte_slice(s, 2147483647, 5) }",
    )
    .expect_err("a backwards span at the top of the range is still a diagnostic")
    .to_string();
    assert!(err.contains("backwards"), "{err}");
    assert!(
        !err.contains("write `"),
        "no rewrite to offer: the end offset would not fit in an i32: {err}"
    );

    // The rewrite reads the end as a length. `3, 2` gets it, spelled out; a negative end is
    // not a length, and "for -1 bytes … write `byte_slice(s, 3, 2)`" was what it used to say.
    let err = compile_to_rust("export fn f(s: string) -> string! { return byte_slice(s, 3, 2) }")
        .expect_err("backwards")
        .to_string();
    assert!(err.contains("write `byte_slice(s, 3, 5)`"), "{err}");
    let err = compile_to_rust("export fn f(s: string) -> string! { return byte_slice(s, 3, -1) }")
        .expect_err("backwards")
        .to_string();
    assert!(
        err.contains("backwards") && !err.contains("write `"),
        "{err}"
    );

    let err = compile_to_rust("export fn f(s: string) -> string! { return byte_slice(s, -1, 2) }")
        .expect_err("a negative start cannot be anything but a mistake")
        .to_string();
    assert!(!err.contains("unknown function"), "{err}");
    assert!(
        err.contains("byte_slice") && err.contains("negative"),
        "{err}"
    );

    // An empty span is legal — it is the empty string, not an error (acceptance F).
    compile_to_rust("export fn f(s: string) -> string! { return byte_slice(s, 2, 2) }")
        .expect("`from == to` is the empty string, which is a value");
}

/// **A span can be compared** — `SPEC-string-slice-compare` §2.1/§2.2.
///
/// `byte_slice` and `==` both existed and did not compose: the §7 sample's claim-code rule
/// (`byte_slice(code, 0, 2) == "AB"`) was refused, and there was no in-module workaround, so
/// the prefix check went to the host.
#[test]
fn a_span_can_be_compared_against_a_borrowed_string() {
    compile_to_rust(
        "export fn valid_claim(code: string) -> bool! { return byte_slice(code, 0, 2) == \"AB\" }",
    )
    .expect("the rule that motivated this slice must compile");

    // Both sides, and the negated form.
    compile_to_rust("export fn f(c: string) -> bool! { return \"AB\" == byte_slice(c, 0, 2) }")
        .expect("the span may be on the right");
    compile_to_rust("export fn f(c: string) -> bool! { return byte_slice(c, 0, 2) != \"AB\" }")
        .expect("`!=` is the negated comparison, not a different rule");

    // Against another `string` PARAMETER, not only a literal.
    compile_to_rust(
        "export fn f(c: string, want: string) -> bool! { return byte_slice(c, 0, 2) == want }",
    )
    .expect("a borrowed parameter is a real pointer, same as a literal");
}

/// **Comparing a span makes the function fallible** — §2.4 (DP-C2, confirmed).
///
/// The same rule array indexing already has, and the diagnostic says so in the same shape.
/// An out-of-range span is `ML_ST_INDEX_OUT_OF_RANGE`, not `false`: answering `false` would
/// make "the span was out of range" indistinguishable from "the bytes differ", which is the
/// silent wrong answer D17's negative statuses exist to avoid.
#[test]
fn a_span_comparison_needs_the_bang() {
    let err =
        compile_to_rust("export fn f(c: string) -> bool { return byte_slice(c, 0, 2) == \"AB\" }")
            .expect_err("a span can go out of range, so the function can fail")
            .to_string();
    assert!(
        !err.contains("unknown function"),
        "the builtin is not wired up; this would pass on the wrong diagnostic: {err}"
    );
    assert!(
        err.contains("bool!"),
        "the diagnostic must name the signature the author should write: {err}"
    );
}

/// **Only `ByteSlice` is unlocked** — §2.1 (DP-C3).
///
/// The other two built strings name bytes that do not exist yet: a concatenation and an
/// `i32 as string` only become bytes while they are written into the caller's buffer at
/// `return`. A span points into a string that is already there. That difference is the whole
/// reason this relaxation does not weaken the rule.
#[test]
fn the_other_built_strings_are_still_refused_in_a_comparison() {
    for src in [
        "export fn f(a: string, b: string) -> bool! { return (a + b) == \"x\" }",
        "export fn f(n: i32) -> bool! { return (n as string) == \"1\" }",
    ] {
        let err = compile_to_rust(src)
            .expect_err("these name bytes the module has not produced yet")
            .to_string();
        assert!(
            err.contains("built string"),
            "the refusal must still name the rule: {err}"
        );
    }

    // Span-to-span is out of scope for this slice (DP-C5), and the diagnostic says so rather
    // than falling through to a confusing message about built strings in general.
    //
    // Pinned in the TYPECHECKER on purpose. The comparison lowering peels ONE operand, so a
    // second span would reach `emit_expr`'s `ByteSlice` arm and hit its `unreachable!` — a
    // compiler panic instead of a diagnostic. This refusal is what keeps that arm out of
    // reach, which is why the test asserts the message and not merely that it failed.
    let err = compile_to_rust(
        "export fn f(a: string, b: string) -> bool! { return byte_slice(a,0,1) == byte_slice(b,0,1) }",
    )
    .expect_err("two spans is a separate decision")
    .to_string();
    assert!(!err.contains("unknown function"), "{err}");
    assert!(
        err.contains("byte_slice") && err.contains("DP-C5"),
        "the refusal must name the decision, not fall through to the built-string message: {err}"
    );
}

/// **Each span helper reaches only the modules that call it** — the rule `emit_slen_helper`
/// was split out for (§9-40), applied to the two the span slices added.
///
/// A widened gate over-emits as easily as a narrow one under-emits, and dead code in the
/// module is dead code in the shipped `.dll`. Measured rather than assumed: the first version
/// of the comparison emitted `ml_streq` into every module that compared a span, where nothing
/// ever called it.
#[test]
fn the_span_helpers_are_only_emitted_where_they_are_called() {
    // Compares a span: needs `ml_subeq` and `ml_sublen`, never `ml_wsub` or `ml_streq`.
    let cmp =
        compile_to_rust("export fn f(s: string) -> bool! { return byte_slice(s,0,2) == \"AB\" }")
            .expect("compile");
    assert!(cmp.contains("fn ml_subeq"), "the comparison helper:\n{cmp}");
    assert!(cmp.contains("fn ml_sublen"), "the range check:\n{cmp}");
    assert!(
        !cmp.contains("fn ml_wsub"),
        "the WRITER is never called here:\n{cmp}"
    );
    assert!(
        !cmp.contains("fn ml_streq"),
        "a span comparison lowers to ml_subeq, so ml_streq is dead:\n{cmp}"
    );

    // Returns a span: the mirror image.
    let cut = compile_to_rust("export fn f(s: string) -> string! { return byte_slice(s,0,2) }")
        .expect("compile");
    assert!(cut.contains("fn ml_wsub"), "{cut}");
    assert!(
        !cut.contains("fn ml_subeq"),
        "nothing compares here:\n{cut}"
    );

    // Both, plus an ordinary string comparison — every helper is legitimately present.
    let both = compile_to_rust(
        "export fn f(s: string) -> bool! { return byte_slice(s,0,2) == \"AB\" }\n\
         export fn g(s: string) -> string! { return byte_slice(s,0,2) }\n\
         export fn h(s: string) -> bool { return s == \"x\" }",
    )
    .expect("compile");
    for helper in ["fn ml_subeq", "fn ml_wsub", "fn ml_streq", "fn ml_sublen"] {
        assert!(both.contains(helper), "{helper} missing:\n{both}");
    }
}

/// **Every status a function can return has a NAME in its bindings.**
///
/// The C header's own comment sets this rule: *"A host that had to retype `-2` is a host
/// holding a number the header never promised."* Both the header and the Delphi unit gate
/// `ML_ST_INDEX_OUT_OF_RANGE` on whether the module INDEXES AN ARRAY — which was the only way
/// to produce `-2` until the span-comparison slice added a second.
///
/// Measured, not supposed: a module whose only `-2` comes from a span comparison shipped a
/// `.h` and a `.pas` that never named the constant, while `mlprobe` showed the function
/// answering `status = -2`. That is the header promising less than the module does.
#[test]
fn a_span_comparison_makes_the_bindings_name_the_status_it_can_return() {
    let ir =
        compile_to_ir("export fn is_ab(c: string) -> bool! { return byte_slice(c,0,2) == \"AB\" }")
            .expect("compile");
    let h = mlc::header::emit_c_header(&ir, "spanonly");
    let pas = mlc::header::emit_delphi_unit(&ir, "spanonly");
    assert!(
        h.contains("ML_ST_INDEX_OUT_OF_RANGE"),
        "this function can return -2 and the header must say so:\n{h}"
    );
    assert!(
        pas.contains("ML_ST_INDEX_OUT_OF_RANGE"),
        "…and so must the Delphi unit:\n{pas}"
    );

    // …and the two the first fix still missed, found by asking review what I had not asked
    // about. Both were measured by building the module and reading its `.h`: zero mentions of
    // a constant the function can return.
    for (src, why) in [
        (
            "export fn head(s: string) -> string! { return byte_slice(s, 0, 3) }",
            "a span in a RETURN bails through emit_concat_return's ml_sublen check",
        ),
        (
            "export fn f() -> [i32]! {\n  result 2\n  result[9] = 1\n}",
            "`result[i]` is bounds-checked against the DECLARED length — the case \
             SPEC-array-return named as THE example, and the gate missed it",
        ),
    ] {
        let ir = compile_to_ir(src).expect("compile");
        assert!(
            mlc::header::emit_c_header(&ir, "m").contains("ML_ST_INDEX_OUT_OF_RANGE"),
            "{why}:\n{src}"
        );
        assert!(
            mlc::header::emit_delphi_unit(&ir, "m").contains("ML_ST_INDEX_OUT_OF_RANGE"),
            "{why} (Delphi):\n{src}"
        );
    }

    // The gate stays a gate: a module that can NOT produce -2 must not carry the constant,
    // for the reason the export-surface tests give — a binding that declares what the module
    // cannot do is as wrong as one that hides what it can.
    let plain = compile_to_ir("export fn f(x: f64) -> f64 { return x * 2.0 }").expect("compile");
    assert!(
        !mlc::header::emit_c_header(&plain, "plain").contains("ML_ST_INDEX_OUT_OF_RANGE"),
        "nothing here can go out of range"
    );
    let strings =
        compile_to_ir("export fn f(s: string) -> bool { return s == \"x\" }").expect("compile");
    assert!(
        !mlc::header::emit_c_header(&strings, "s").contains("ML_ST_INDEX_OUT_OF_RANGE"),
        "an ordinary string comparison has no range to leave"
    );
}

/// **A non-ASCII literal may be RETURNED, and nothing else** (`SPEC-non-ascii-literals`).
///
/// DP-S4 refused every non-ASCII literal, and the reason it gave was measured wrong: a
/// literal's text reaches neither binding, so MSVC's C4819 — which is about what MSVC
/// compiles — was never why (STATUS §9-51). What is true is narrower and sharper, and review
/// named it: a UTF-8 literal would silently fail to match the same glyphs a C or Delphi host
/// sends in its ANSI code page. That is a hazard of COMPARING, not of producing.
#[test]
fn a_non_ascii_literal_may_be_returned() {
    compile_to_rust(
        "export fn status_label(code: string) -> string! {\n\
         \x20 if code == \"AP\" { return \"승인\" }\n\
         \x20 return \"심사중\"\n\
         }",
    )
    .expect("the rule that motivated this slice must compile");

    // The other output positions from §2.1: a concat piece, and the two that MEASURE the
    // module's own bytes rather than a host's.
    compile_to_rust("export fn f(s: string) -> string! { return s + \"원\" }")
        .expect("a concatenation piece is written into the caller's buffer too");
    compile_to_rust("export fn f() -> i32 { return byte_len(\"승인\") }")
        .expect("counting the module's OWN bytes is not a host-encoding question");
    compile_to_rust("export fn f() -> string! { return byte_slice(\"승인\", 0, 3) }")
        .expect("slicing the module's own bytes writes them out; DP-B1 already prices that");
}

/// …and the two positions that consume it as bytes to inspect.
#[test]
fn a_non_ascii_literal_may_not_be_compared_or_passed() {
    let err = compile_to_ir("export fn f(c: string) -> bool { return c == \"승인\" }")
        .expect_err("a host sending ANSI bytes would not match, silently")
        .to_string();
    assert!(
        !err.contains("ascii") && !err.contains("ASCII") || err.contains("code page"),
        "the diagnostic must give the REAL reason, not C4819: {err}"
    );
    assert!(
        err.contains("code page"),
        "…and name what actually goes wrong: {err}"
    );

    // `!=` is the same comparison.
    assert!(compile_to_ir("export fn f(c: string) -> bool { return c != \"승인\" }").is_err());

    // An argument: the callee may compare it, and transitive reach is not tracked.
    let arg = compile_to_ir(
        "fn g(s: string) -> bool { return s == \"x\" }\n\
         export fn f() -> bool { return g(\"승인\") }",
    )
    .expect_err("a literal handed to a function may be compared inside it")
    .to_string();
    assert!(arg.contains("code page"), "{arg}");

    // An ASCII literal is untouched in every one of those positions.
    compile_to_rust("export fn f(c: string) -> bool { return c == \"AP\" }").expect("ASCII");
    compile_to_rust(
        "fn g(s: string) -> bool { return s == \"x\" }\n\
         export fn f() -> bool { return g(\"AP\") }",
    )
    .expect("ASCII");
}

/// **The artifacts stay ASCII** — which is what DP-S4's reason was actually protecting.
#[test]
fn a_non_ascii_literal_leaves_every_artifact_ascii() {
    let src = "export fn label() -> string! { return \"승인\" }";
    let rust = compile_to_rust(src).expect("compile");
    // The claim is about the LITERAL's bytes, not about the whole file: some emitted helper
    // comments carry an em dash and always have, so `rust.is_ascii()` would be true here by
    // luck and false for a module that happens to pull `ml_wstr` in. Assert the escape is
    // present AND the raw bytes are not — that is the property, and it does not depend on
    // which helpers a given module needs.
    assert!(
        rust.contains(r"\xEC\x8A\xB9\xEC\x9D\xB8"),
        "the literal must be escaped byte by byte:\n{rust}"
    );
    assert!(
        !rust.contains("승인"),
        "…and the raw bytes must not appear, which is what keeps rustc's byte-string rule \
         satisfied:\n{rust}"
    );

    let ir = compile_to_ir(src).expect("compile");
    let h = mlc::header::emit_c_header(&ir, "lab");
    let pas = mlc::header::emit_delphi_unit(&ir, "lab");
    assert!(h.is_ascii(), "{h}");
    assert!(pas.is_ascii(), "{pas}");

    // …and both SAY the module produces UTF-8, because a host reading only the header would
    // otherwise have to guess (#238's lesson: a binding names what the module can do).
    assert!(h.contains("UTF-8"), "the header must say so:\n{h}");
    assert!(pas.contains("UTF-8"), "and the unit:\n{pas}");

    // Conditional: a module with no non-ASCII literal is unchanged.
    let plain = compile_to_ir("export fn f() -> string! { return \"ok\" }").expect("compile");
    assert!(
        !mlc::header::emit_c_header(&plain, "p").contains("UTF-8"),
        "an ASCII-only module must not grow the notice"
    );
}
