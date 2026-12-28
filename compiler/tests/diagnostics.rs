//! Diagnostics (STATUS 3b-#5): a failed `mlc build` must report a source-position message,
//! not a `Debug` dump of the error enum. `ParseError`/`TypeError`/`CodegenError` already
//! carry `Display`; `CompileError` and the CLI have to stop discarding it.

use std::process::Command;

use mlc::{compile_to_ir, compile_to_rust, CompileError};

mod common;

#[test]
fn compile_error_display_keeps_the_parse_position() {
    let err = compile_to_ir("export fn f(mut: f64) -> f64 { return 0.0 }").unwrap_err();
    let shown = err.to_string();
    assert!(
        shown.contains("parse error at 1:13"),
        "should keep line:col — {shown}"
    );
    assert!(
        shown.contains("keyword `mut`"),
        "should keep the message — {shown}"
    );
    assert!(
        !shown.contains("ParseError {"),
        "must not be a Debug dump — {shown}"
    );
}

#[test]
fn compile_error_display_reports_type_errors() {
    let err = compile_to_ir("export fn f(a: f64) -> f64 { return a < 1.0 }").unwrap_err();
    let shown = err.to_string();
    assert!(shown.starts_with("type error:"), "{shown}");
    assert!(!shown.contains("TypeError {"), "{shown}");
}

#[test]
fn type_errors_quote_the_surface_type_names() {
    // The user wrote `f64`, not `F64` — diagnostics must not leak Rust variant names.
    let err = compile_to_ir("export fn f(a: f64) -> f64 { return a < 1.0 }").unwrap_err();
    let shown = err.to_string();
    assert!(
        shown.contains("expected f64, found bool"),
        "surface spelling — {shown}"
    );
    assert!(!shown.contains("F64") && !shown.contains("Bool"), "{shown}");

    let err = compile_to_ir("export fn f() -> i32 { let mut x = 1 x = 1.0 return x }").unwrap_err();
    let shown = err.to_string();
    assert!(
        shown.contains("cannot assign f64 to 'x' of type i32"),
        "{shown}"
    );
}

#[test]
fn compile_error_display_reports_codegen_errors() {
    // `block_always_leaves` is enforced in typeck now, so reach codegen's own error by
    // constructing the case it still guards: build the IR directly.
    use mlc::codegen;
    use mlc::ir::*;
    let ir = IrModule {
        functions: vec![IrFunction {
            name: "f".into(),
            params: vec![],
            ret: IrType::F64,
            results: vec![],
            fallible: false,
            exported: true,
            body: vec![], // falls off the end
        }],
        errors: vec![],
        consts: vec![],
    };
    let err = CompileError::Codegen(codegen::emit(&ir, "diag").unwrap_err());
    let shown = err.to_string();
    assert!(shown.starts_with("codegen error:"), "{shown}");
    assert!(!shown.contains("CodegenError {"), "{shown}");
}

#[test]
fn compile_error_is_a_std_error_with_a_source() {
    let err = compile_to_rust("export fn f() -> f64 { return }").unwrap_err();
    let dyn_err: &dyn std::error::Error = &err;
    assert!(
        dyn_err.source().is_some(),
        "the inner error should be reachable as the source"
    );
}

#[test]
fn emit_error_does_not_wrap_the_message_in_debug() {
    let out = std::env::temp_dir().join(format!("mlc_diag_{}", std::process::id()));
    let err = mlc::emit::emit_artifacts("export fn f(mut: f64) -> f64 { return 0.0 }", "f", &out)
        .unwrap_err();
    let shown = err.to_string();
    assert!(shown.contains("parse error at 1:13"), "{shown}");
    assert!(
        !shown.contains("Parse("),
        "no enum variant leakage — {shown}"
    );
}

/// Run the real `mlc build` on `source` and return its stderr, asserting it failed.
fn cli_stderr_for(tag: &str, source: &str) -> String {
    let dir = common::TempOut::new(&format!("diag_cli_{tag}"));
    let src = dir.join("bad.mls");
    std::fs::write(&src, source).unwrap();

    let out = Command::new(env!("CARGO_BIN_EXE_mlc"))
        .args(["build".as_ref(), src.as_os_str()])
        .arg("-o")
        .arg(dir.path())
        .output()
        .expect("run mlc");
    assert!(!out.status.success(), "the build should fail");
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();

    stderr
}

#[test]
fn the_cli_prints_a_type_error_message_on_stderr() {
    // The whole point of 3b-#5: what a user actually sees from `mlc build`.
    let stderr = cli_stderr_for("type", "export fn f(a: f64) -> f64 { return a < 1.0 }");
    assert!(
        stderr.contains("type error:") && stderr.contains("expected f64, found bool"),
        "stderr should carry the real message — {stderr}"
    );
    assert!(
        !stderr.contains("TypeError {") && !stderr.contains("Type("),
        "stderr must not be a Debug dump — {stderr}"
    );
}

#[test]
fn the_cli_prints_the_parse_position_on_stderr() {
    // The position must survive all the way to the binary's stderr, not just the library
    // (Grok review: the type-error fixture alone never proves line:col reaches the CLI).
    let stderr = cli_stderr_for("parse", "export fn f(mut: f64) -> f64 { return 0.0 }");
    assert!(
        stderr.contains("parse error at 1:13:"),
        "stderr should carry line:col — {stderr}"
    );
    assert!(
        stderr.contains("keyword `mut`"),
        "…and the message — {stderr}"
    );
    assert!(
        !stderr.contains("ParseError {") && !stderr.contains("Parse("),
        "stderr must not be a Debug dump — {stderr}"
    );
}

/// **The usage line answers "how do I invoke this?", so only an invocation error earns it.**
///
/// `main.rs` printed it after EVERY error: after a type error, after an unreadable input, and
/// after the one message that tells a user to move files back by hand (`RollbackIncomplete`),
/// where it sat below an instruction the user has to act on. None of those is a question
/// about the command line.
#[test]
fn a_build_that_fails_does_not_end_with_the_usage_line() {
    let stderr = cli_stderr_for("nousage", "export fn f(a: f64) -> f64 { return a < 1.0 }");
    assert!(stderr.contains("type error:"), "{stderr}");
    assert!(
        !stderr.contains("usage:"),
        "a source error is not a usage error — {stderr}"
    );

    // An input that cannot be read: the command line was well formed.
    let dir = common::TempOut::new("diag_cli_unreadable");
    let out = Command::new(env!("CARGO_BIN_EXE_mlc"))
        .args(["build".as_ref(), dir.join("missing.mls").as_os_str()])
        .output()
        .expect("run mlc");
    assert!(!out.status.success(), "reading a missing file should fail");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("cannot read"), "{stderr}");
    assert!(
        !stderr.contains("usage:"),
        "an unreadable input is not a usage error — {stderr}"
    );
}

#[test]
fn an_invocation_error_still_prints_the_usage_line() {
    let invocations: [&[&str]; 6] = [
        &[],
        &["frobnicate"],
        &["build"],
        &["build", "--frob"],
        &["build", "a.mls", "-o"],
        &["build", "a.mls", "b.mls"],
    ];
    for args in invocations {
        let out = Command::new(env!("CARGO_BIN_EXE_mlc"))
            .args(args)
            .output()
            .expect("run mlc");
        assert!(!out.status.success(), "{args:?} should fail");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("usage: mlc build"),
            "{args:?} is a mistake in the command line, so it must show how to invoke — {stderr}"
        );
    }
}

#[test]
fn dead_code_after_return_says_so_instead_of_blaming_the_return() {
    // The function DOES return on every path — the problem is the statement after it. Saying
    // "may not return on all paths" sends the reader looking for a missing `return`.
    for src in [
        "export fn f() -> i32 { return 1 let x = 2 }",
        "export fn f() -> i32 { return 1 while true { } }",
        "export fn f(b: bool) -> i32 { return 1 if b { return 2 } }",
    ] {
        let shown = compile_to_ir(src).unwrap_err().to_string();
        assert!(
            shown.contains("unreachable"),
            "should name the dead code — got: {shown}"
        );
        assert!(
            !shown.contains("may not return on all paths"),
            "and must not blame the return: {shown}"
        );
    }
}

/// The compiler holds two views of "this statement ends the block", and they disagreed.
///
/// `ir::block_always_leaves` counts `TryCall { dest: IrTryDest::Return, .. }` as a terminator
/// "exactly as a plain `return` does" — which is why `return try g(n)` satisfies the
/// all-paths-return check. The dead-code scan in `check_block` matched only `Return` and
/// `Fail`, so it did not.
///
/// Measured: this compiled, exit 0, and wrote a `.dll`,
///
/// ```text
/// export fn g(n: i32) -> i32! {
///   return try half(n)
///   return 999
/// }
/// ```
///
/// while the same shape with a plain `return` was rejected. The dead statement is dead either
/// way; only the report went missing.
#[test]
fn dead_code_after_a_try_return_is_reported_like_any_other() {
    let shown = compile_to_ir(
        "error E = 1\n\
         fn half(n: i32) -> i32! { if n < 0 { fail E }  return n / 2 }\n\
         export fn g(n: i32) -> i32! { return try half(n)  return 999 }\n",
    )
    .map(|_| String::from("<it compiled>"))
    .unwrap_or_else(|e| e.to_string());
    assert!(
        shown.contains("unreachable"),
        "a `return try …` ends the block, so what follows is dead: {shown}"
    );
    assert!(
        !shown.contains("may not return on all paths"),
        "and it must not be reported as a missing return: {shown}"
    );

    // The other three `try` destinations do NOT end the block — they bind or assign and then
    // fall through — so a statement after one of them is ordinary live code.
    compile_to_ir(
        "error E = 1\n\
         fn half(n: i32) -> i32! { if n < 0 { fail E }  return n / 2 }\n\
         export fn g(n: i32) -> i32! { let h = try half(n)  return h + 1 }\n",
    )
    .expect("a try-let is not a terminator");
}

#[test]
fn a_fallible_fn_reports_dead_code_after_fail_too() {
    let shown = compile_to_ir("error E = 1\nexport fn f() -> i32! { fail E let x = 2 }")
        .unwrap_err()
        .to_string();
    assert!(shown.contains("unreachable"), "{shown}");
}

#[test]
fn a_genuinely_missing_return_still_says_so() {
    // The other message must survive — this function really can fall off the end.
    let shown = compile_to_ir("export fn f(b: bool) -> i32 { if b { return 1 } }")
        .unwrap_err()
        .to_string();
    assert!(shown.contains("may not return on all paths"), "{shown}");
    assert!(!shown.contains("unreachable"), "{shown}");
}

/// Every diagnostic must reach the console as ONE line.
///
/// The messages are written as multi-line Rust string literals, which only stay single-line
/// because each continued line ends in a `\`. Drop that backslash and the literal keeps the
/// newline AND the 13-21 columns of source indentation that follow it — so the user sees the
/// compiler's own formatting bleeding into their terminal. It compiles, it looks plausible in
/// a `contains(...)` assertion, and it is wrong: the same shape this repo has now met six times.
///
/// Two messages shipped that way in #89 (the `out string` and `-> string` rejections) because
/// every test that touched them only asserted `contains("string")`. This asserts the property
/// itself, over one source per diagnostic family, so the whole class cannot regress.
#[test]
fn no_diagnostic_leaks_a_newline_or_source_indentation() {
    // One invalid source per diagnostic family. Add a row whenever a message is added.
    const BAD: &[&str] = &[
        // parse
        "export fn f(mut: f64) -> f64 { return 0.0 }",
        "export fn f(s: string) -> bool { return s == \"oops }",
        "export fn f(s: string) -> bool { return s == \"a\nb\" }",
        "export fn f(s: string) -> bool { return s == \"한글\" }",
        // types and operators
        "export fn f(a: f64) -> f64 { return a < 1.0 }",
        "export fn f(a: f64, b: i32) -> f64 { return a + b }",
        "export fn f(a: f64, b: f64) -> f64 { return a % b }",
        "export fn f(a: i32) -> i32 { return a / 0 }",
        "export fn f(a: string, b: string) -> bool { return a < b }",
        "export fn f(a: string, b: i32) -> bool { return a == b }",
        // string scope — the three rejections, including the two that shipped mangled
        "export fn f(s: string) -> string { return s }",
        "export fn f(s: string) -> bool { let t = s return t == s }",
        "export fn f(s: string, out t: string) -> bool { return true }",
        // out params
        "fn f(a: f64, out t: i32) -> f64 { return a }",
        "export fn f(a: f64, out t: i32) -> f64 { return t as f64 }",
        "export fn f(a: f64, out t: i32) -> f64 { return a }",
        // names and scopes
        "export fn f(__d: i32) -> i32 { return __d }",
        "export fn f(mlx_x: i32) -> i32 { return mlx_x }",
        "export fn f(a: i32) -> i32 { return b }",
        "export fn f(a: i32) -> i32 { a = 1 return a }",
        // functions, calls, recursion, fallibility
        // An internal `-> T!` is legal since SPEC-fallible-calls. These are the five rules
        // that replaced that one rejection, so the family stays covered as it grew.
        "error E = 1\nfn g(x: i32) -> i32! { fail E }\nexport fn f(x: i32) -> i32 { let y = try g(x) return y }",
        "fn g(x: i32) -> i32 { return x }\nexport fn f(x: i32) -> i32! { let y = try g(x) return y }",
        // (Calling an EXPORTED fallible callee is legal since the wrapper refactor; these two
        // are the rules that still reject a try call.)
        "error E = 1
fn g(x: i32, out t: i32) -> i32! { t = 1 fail E }
export fn f(x: i32) -> i32! { let y = try g(x) return y }",
        "fn g(s: string) -> string! { return byte_slice(s, 0, 1) }
export fn f(s: string) -> bool! { return try g(s) == \"a\" }",
        "export fn f(s: string) -> string! { return s + try byte_slice(s, 0, 1) }",
        "error E = 1\nfn g(x: i32) -> i32! { fail E }\nexport fn f(x: i32) -> i32! { let y = g(x) return y }",
        "error E = 1\nfn g(x: i32) -> i32! { fail E }\nexport fn f(x: i32) -> i32! { let y = try g(x, 1) return y }",
        "fn g() -> i32 { return g() }\nexport fn f() -> i32 { return 0 }",
        "export fn floor(x: f64) -> f64 { return x }",
        "export fn f() -> i32 { return 1 }\nexport fn F() -> i32 { return 2 }",
        // control flow
        "export fn f(b: bool) -> i32 { if b { return 1 } }",
        "export fn f() -> i32 { return 1 let x = 2 }",
    ];

    for src in BAD {
        let shown = compile_to_ir(src)
            .map(|_| String::new())
            .unwrap_or_else(|e| e.to_string());
        assert!(!shown.is_empty(), "expected a diagnostic for: {src}");
        assert!(
            !shown.contains('\n'),
            "diagnostic spans lines (a missing line-continuation in the format literal)\n\
             source: {src}\nmessage: {shown:?}"
        );
        // Leaked source indentation shows up as a run of spaces; real prose never has one.
        assert!(
            !shown.contains("   "),
            "diagnostic carries the compiler's own indentation\n\
             source: {src}\nmessage: {shown:?}"
        );
    }
}

/// The gaps a user actually hits, and whether the message names the gap.
///
/// Measured 2026-09-05 by writing twelve business rules in today's surface: nine compiled,
/// and all three failures were reported as a stray CHARACTER rather than a missing feature.
///
///   xs: f64[]            -> "unexpected character '['"
///   c.tier               -> "unexpected character '.'"
///   struct P { x: i32 }  -> "expected 'fn', found Ident(\"struct\")"
///
/// None of those contains the words "array", "field" or "struct declaration", so a user is
/// told a character is wrong when a FEATURE is missing. The lexer already does better for
/// `&` and `|` ("did you mean `&&`?"); this extends the same idea to the gaps.
///
/// **A floor, not a freeze.** These assert that the message NAMES the thing — not its exact
/// wording — because `language_gaps.rs` deliberately prints diagnostics instead of pinning
/// them, so that an improvement never reads as a failure.
#[test]
fn a_missing_feature_is_reported_as_a_missing_feature() {
    for (src, want, what) in [
        (
            "export fn total(lines: f64[]) -> f64 { return 0.0 }",
            "array",
            "an array type",
        ),
        (
            "export fn f(xs: f64) -> f64 { return xs[0] }",
            "array",
            "an index expression",
        ),
        (
            "export fn f(a: f64) -> f64 { return a.x }",
            "field",
            "a field access",
        ),
        (
            "struct P { x: i32 }\nexport fn f(a: i32) -> i32 { return a }",
            "struct",
            "a struct declaration",
        ),
        (
            "export fn f(a: f64?) -> f64 { return 0.0 }",
            "option",
            "an option type",
        ),
    ] {
        let shown = compile_to_ir(src)
            .map(|_| String::from("<it compiled>"))
            .unwrap_or_else(|e| e.to_string());
        assert!(
            shown.to_lowercase().contains(want),
            "the diagnostic for {what} never says {want:?} — a user is told a character is \
             wrong when a feature is missing.\n  source:  {src}\n  message: {shown}"
        );
    }
}

/// The two ways the change above nearly gave a confident WRONG answer. Both were found by
/// Grok verify and are pinned here because both would regress silently.
#[test]
fn naming_the_gap_does_not_name_the_wrong_gap() {
    // `eat()` is shared. Before scoping, an `Ident("struct")` anywhere a token was expected
    // claimed "the top level takes `export fn`…", which is nonsense inside a parameter list.
    let shown = compile_to_ir("export fn f(a: f64 struct) -> f64 { return a }")
        .map(|_| String::new())
        .unwrap_or_else(|e| e.to_string());
    assert!(
        shown.contains("expected ')'"),
        "a struct-shaped token mid-declaration must still report the token that was \
         expected, not the top-level rule: {shown}"
    );

    // A range outside a loop's header, spelled both ways the lexer could mistake: the first
    // dot of `0..3` could be read as the end of the number `0.`.
    for src in [
        "export fn f(a: f64) -> f64 { let x = 0..3  return a }",
        "export fn f(a: i32, b: i32) -> i32 { let x = a..b  return a }",
    ] {
        let shown = compile_to_ir(src)
            .map(|_| String::new())
            .unwrap_or_else(|e| e.to_string());
        assert!(
            shown.contains("range"),
            "a range must be reported as a range, not as field access: {src}\n  {shown}"
        );
    }

    // And none of these words became reserved: #101 made function names unrestricted.
    compile_to_ir(
        "fn struct_ok(a: i32) -> i32 { return a }\n\
         export fn f(a: i32) -> i32 { return struct_ok(a) }",
    )
    .expect("naming a function after a gap keyword must still compile");
}

/// The ordering §9-2 measured and #144 deliberately left: lexing runs to completion before the
/// parser sees a token, so a bad CHARACTER late in the file hides a real error early in it.
///
///   struct P { x: i32 }          <- the actual mistake, line 1
///   export fn f(p: P) -> i32 { return p.x }   <- reported instead, because `.` fails lexing
///
/// Both messages are true after #144, so the user was told *something* real either way — but
/// not the first thing wrong with their program, which is the one they can act on.
#[test]
fn the_earlier_error_wins_even_when_the_later_one_is_a_lex_error() {
    let shown = compile_to_ir("struct P { x: i32 }\nexport fn f(p: P) -> i32 { return p.x }")
        .map(|_| String::new())
        .unwrap_or_else(|e| e.to_string());
    assert!(
        shown.contains("1:1"),
        "the struct on line 1 is the first thing wrong; the `.` on line 2 only fails later: \
         {shown}"
    );
    assert!(
        shown.contains("struct"),
        "and it should still name the gap, not the token: {shown}"
    );
}

/// Statement position gets the same treatment as the top level (#144 did declarations only).
#[test]
fn control_flow_that_does_not_exist_is_named_in_statement_position() {
    for (src, want) in [
        (
            "export fn f(a: f64, b: f64) -> f64 { while a > b { continue } return a }",
            "continue",
        ),
        (
            "export fn f(a: f64) -> f64 { switch a { } return a }",
            "switch",
        ),
    ] {
        let shown = compile_to_ir(src)
            .map(|_| String::new())
            .unwrap_or_else(|e| e.to_string());
        assert!(
            shown.contains(want) && shown.contains("not in Mathless yet"),
            "`{want}` should be reported as a missing feature: {shown}"
        );
    }
}

/// The other half of the earlier-error rule: truncation must not INVENT an earlier error.
///
/// Parsing a prefix could in principle fail before the point where lexing stopped, and then
/// a truncation artefact would hide the real reason (Grok verify raised it). It cannot here —
/// this parser is single pass, so a failure at token k is decided by tokens up to k, which are
/// identical in the prefix and in the whole file — but that is an argument, and the repository's
/// standing rule is to measure instead.
#[test]
fn a_late_bad_character_is_still_reported_when_nothing_earlier_is_wrong() {
    let shown = compile_to_ir(
        "export fn f(a: f64) -> f64 { return a }\n\
         export fn g(a: f64) -> f64 { return a @ }",
    )
    .map(|_| String::new())
    .unwrap_or_else(|e| e.to_string());
    assert!(
        shown.contains("unexpected character '@'"),
        "everything before the `@` is valid, so the lex error must survive: {shown}"
    );
    assert!(
        shown.contains("2:"),
        "and keep its own position rather than the truncation's: {shown}"
    );
}

/// Identifiers must be ASCII, because they are emitted RAW into every backend.
///
/// The lexer already rejects a non-ASCII byte inside a string literal, and says why:
/// "generated artifacts stay ASCII (non-ASCII trips MSVC C4819 under `/WX`)". `emit.rs`
/// rejects a non-ASCII module name for the same reason. Identifiers were the hole in the
/// middle — and they are the ones that reach the generated header verbatim.
///
/// Measured before this check existed, on the real compiler:
///   export fn café(x: f64) -> f64 { return x }          -> accepted; header not ASCII
///   export fn f(가격: f64) -> f64 { return 가격 }        -> accepted; header not ASCII
///   export fn f(gebühr: f64) -> f64 { return gebühr }   -> accepted; header not ASCII
///
/// Downstream that produced either a rustc error inside generated code the user never wrote
/// (`#[no_mangle] requires ASCII identifier`) or a `.h` whose meaning depends on the reader's
/// code page — MSVC read one of them as a valid identifier under CP949 and rejected it under
/// CP1252. A header that compiles or not depending on the locale is the worst of the three.
#[test]
fn a_non_ascii_identifier_is_rejected_in_the_frontend() {
    for (what, src) in [
        ("an exported function name", "export fn caf\u{e9}(x: f64) -> f64 { return x }"),
        (
            "a parameter name",
            "export fn f(geb\u{fc}hr: f64) -> f64 { return geb\u{fc}hr }",
        ),
        (
            "a local name",
            "export fn f(x: f64) -> f64 { let \u{ac00}\u{aca9} = x  return \u{ac00}\u{aca9} }",
        ),
        (
            "an internal function name",
            "fn \u{e9}t(x: f64) -> f64 { return x }\nexport fn f(x: f64) -> f64 { return \u{e9}t(x) }",
        ),
    ] {
        let shown = compile_to_ir(src)
            .map(|_| String::from("<it compiled>"))
            .unwrap_or_else(|e| e.to_string());
        assert!(
            shown.to_lowercase().contains("ascii"),
            "{what} must be rejected with a reason mentioning ASCII, because it is emitted raw \
             into the .h and .pas.\n  source:  {src}\n  message: {shown}"
        );
    }

    // And the ordinary case still works — this must not become "identifiers must be letters".
    compile_to_ir("export fn f(_x: f64) -> f64 { let y2 = _x  return y2 }")
        .expect("plain ASCII identifiers, including `_` and digits, must still compile");
}

/// Four edge cases the code audit measured, all of which the frontend accepted or misreported.
///
/// The first is the one that matters: a NUL inside a string literal is ASCII, so the
/// non-ASCII guard misses it, and codegen lowers the literal to `b"…\0"` — a C string that
/// ENDS at the embedded NUL. Measured: `s == "a\0b"` emitted `b"a<NUL>b\0"`, so the module
/// compares one byte where the user wrote three. A silent wrong answer at the ABI.
#[test]
fn a_control_character_in_a_string_literal_is_rejected() {
    for (what, src) in [
        (
            "NUL, which truncates the C string",
            "export fn f(s: string) -> bool { return s == \"a\u{0}b\" }",
        ),
        (
            "BEL",
            "export fn f(s: string) -> bool { return s == \"a\u{7}b\" }",
        ),
    ] {
        let shown = compile_to_ir(src)
            .map(|_| String::from("<it compiled>"))
            .unwrap_or_else(|e| e.to_string());
        assert!(
            shown.to_lowercase().contains("control"),
            "a control character ({what}) must be rejected in a string literal: {shown}"
        );
    }
    // Ordinary literals keep working — this must not become "letters and digits only".
    compile_to_ir("export fn f(s: string) -> bool { return s == \"KR-01 (x)\" }")
        .expect("printable ASCII must still be accepted in a literal");
}

/// Error names are emitted as constants into the Delphi unit, where Pascal is
/// case-INSENSITIVE — so two names differing only in case are one identifier declared twice.
///
/// Measured before this check: `error E_Neg = 1` + `error E_NEG = 2` compiled and emitted
///   ML_M_ERR_E_Neg = 1;
///   ML_M_ERR_E_NEG = 2;
/// into the same `.pas`. Function names (typeck) and parameter names both already dedup
/// case-insensitively, with the comment "(Delphi binding)"; error names land in the same unit
/// and were the one kind that did not.
#[test]
fn error_names_are_unique_case_insensitively_like_every_other_emitted_name() {
    let shown = compile_to_ir(
        "error E_Neg = 1\nerror E_NEG = 2\n\
         export fn f(x: f64) -> f64! { if x < 0.0 { fail E_Neg }  return x }\n",
    )
    .map(|_| String::from("<it compiled>"))
    .unwrap_or_else(|e| e.to_string());
    assert!(
        shown.contains("case-insensitively"),
        "two error names differing only in case become one Pascal identifier declared twice: \
         {shown}"
    );
}

/// A byte-order mark and a non-breaking space are invisible, so quoting them helps nobody.
#[test]
fn invisible_characters_are_handled_or_named() {
    // A BOM is what a Windows editor writes by default. It is not an error in the source.
    compile_to_ir("\u{feff}export fn f(x: f64) -> f64 { return x }")
        .expect("a leading UTF-8 BOM must be skipped, not reported as a stray character");

    // A non-breaking space IS an error, but the message has to say WHICH character, because
    // the user's editor shows a space and the old message quoted one too.
    let shown = compile_to_ir("export fn f(x: f64)\u{a0}-> f64 { return x }")
        .map(|_| String::new())
        .unwrap_or_else(|e| e.to_string());
    assert!(
        shown.contains("U+00A0"),
        "an invisible character must be named by codepoint, not quoted: {shown}"
    );
}

/// A message must not assert the opposite of the input.
///
/// `return .5` was reported as `field access is not in Mathless yet — `.` is only part of a
/// number literal`, which says the dot can only be part of a number while refusing a dot that
/// is trying to be exactly that. The user's mistake is that Mathless has no leading-dot float,
/// and the message now says so — and says what to write instead.
///
/// The field-access message stays for the case it was written for: a dot that follows a name.
#[test]
fn a_leading_dot_number_is_not_reported_as_field_access() {
    let shown = compile_to_ir("export fn f() -> f64 { return .5 }")
        .map(|_| String::from("<it compiled>"))
        .unwrap_or_else(|e| e.to_string());
    assert!(
        shown.contains("0.5"),
        "the message must say what to write instead: {shown}"
    );
    assert!(
        !shown.contains("field access"),
        "and must not blame a feature the user was not reaching for: {shown}"
    );

    // Unchanged: a dot after a name really is field access.
    let field = compile_to_ir("export fn f(c: f64) -> f64 { return c.tier }")
        .map(|_| String::from("<it compiled>"))
        .unwrap_or_else(|e| e.to_string());
    assert!(field.contains("field access"), "{field}");
}

/// Naming the gap is half of the message; the other half is what to write instead.
///
/// Measured 2026-12-25: an author with two example programs and only these messages rewrote 24
/// business rules, and gave up on eight of them as impossible in the language. All eight can be
/// written (two other authors did, from the documentation). Each message below is one that
/// author met; it said what was refused and not what does the job.
#[test]
fn a_refusal_says_what_to_write_instead() {
    for (src, wants, met) in [
        (
            "export fn f(s: string) -> bool! { return s[0] == \"1\" }",
            &["byte_slice(s, "][..],
            "indexing a string",
        ),
        (
            "fn pad(n: i32) -> string { return n as string }\n\
             export fn f(n: i32) -> string! { let t = pad(n) return \"#\" + t }",
            &["`return pad(…)`", "`+`"][..],
            "a local for the text of a helper",
        ),
        (
            "export fn f(s: string) -> string! { let t = byte_slice(s, 0, 2) return t + t }",
            &["`return`", "`+`", "`fn … -> string`"][..],
            "a local for a piece that is needed twice",
        ),
        (
            "export fn f(s: string) -> string! { let t = s + \"x\" return t }",
            &["`return`", "`+`"][..],
            "a string local",
        ),
        (
            "export fn f(n: i32) -> [i32]! { let mut out_list = [] return out_list }",
            &["`result n`", "`result[i] = "][..],
            "building a list to return",
        ),
        (
            "export fn f(n: i32) -> string! { return to_text(n) }",
            &["`n as string`", "byte_slice", "fixed"][..],
            "a conversion function that does not exist",
        ),
        (
            "export fn f(s: string) -> string! { return s[0..2] }",
            &["'s' is a string", "byte_slice(s, from, to)"][..],
            "a range used to cut a string",
        ),
        (
            "export fn f(n: i32) -> i32 { let x: i32 = n return x }",
            &["`let x = "][..],
            "a typed local",
        ),
        (
            "export fn f(n: i32) -> i32 { let mut x: i32 = n return x }",
            &["`let mut x = "][..],
            "a typed mutable local",
        ),
        (
            "const N: i32 = 8\nexport fn f(n: i32) -> i32 { return N }",
            &["`const N = "][..],
            "a typed constant",
        ),
        (
            "export fn f(s: text) -> i32 { return 1 }",
            &["`text`", "string"][..],
            "a type name from another language",
        ),
        (
            "export fn f(n: i64) -> i32 { return 1 }",
            &["`i64`", "f64", "2^53"][..],
            "a 64-bit integer",
        ),
        (
            "export fn f(xs: [i64]) -> i32 { return 1 }",
            &["`i64`", "2^53"][..],
            "a list of 64-bit integers",
        ),
        (
            "export fn f(n: i32) -> i32 { return n > 1 ? 1 : 2 }",
            &["`?`", "`if c { a } else { b }`"][..],
            "a conditional expression",
        ),
        (
            // Dropping the annotation is half the advice: `[]` has to become a length as well.
            "export fn f(n: i32) -> [i32]! { let mut result: [i32] = [] return result }",
            &[
                "takes no type",
                "`[value; length]`",
                "`result n`",
                "`result[i] = ",
            ][..],
            "a typed list local",
        ),
        (
            "export fn f(s: string) -> bool! { return byte_slice(s, 0, 1) >= \"0\" }",
            &["`>=`", "`==`", "`!=`"][..],
            "ordering two strings",
        ),
        (
            "export fn f(a: f64, b: i32) -> f64 { return a * b }",
            &["`*`", "`… as f64`", "`… as i32`"][..],
            "mixing two numeric types",
        ),
        (
            "export fn f(a: f64, b: i32) -> f64 { return a / b }",
            &["`/`", "`… as f64`"][..],
            "dividing two numeric types",
        ),
        (
            "export fn f(a: f64, b: i32) -> bool { return a >= b }",
            &["`>=`", "`… as f64`"][..],
            "ordering two numeric types",
        ),
        (
            "export fn f(a: f64, b: i32) -> bool { return a == b }",
            &["`==`", "`… as f64`"][..],
            "equating two numeric types",
        ),
        (
            "export fn f(n: i32) -> string! { return \"x\" + n }",
            &["`… as string`"][..],
            "joining text and a whole number",
        ),
        (
            // It used to recommend `<f64 expression> as string`, which does not exist.
            "export fn f(x: f64) -> string! { return \"x\" + x }",
            &["`fixed(x, places)`"][..],
            "joining text and a decimal",
        ),
        (
            "export fn f(b: bool) -> string! { return \"x\" + b }",
            &["no conversion from bool"][..],
            "joining text and a bool",
        ),
        (
            "export fn f(xs: [i32]) -> string! { return \"x\" + xs }",
            &["one element", "`…[i] as string`"][..],
            "joining text and whole numbers",
        ),
        (
            "export fn f(xs: [f64]) -> string! { return \"x\" + xs }",
            &["one element", "`fixed(…[i], places)`"][..],
            "joining text and decimals",
        ),
        (
            "export fn f(xs: [bool]) -> string! { return \"x\" + xs }",
            &["no conversion from [bool]"][..],
            "joining text and bools",
        ),
    ] {
        let shown = compile_to_ir(src)
            .map(|_| String::from("<it compiled>"))
            .unwrap_or_else(|e| e.to_string());
        println!("{met}\n    {shown}");
        for want in wants {
            assert!(
                shown.contains(want),
                "{met}: the message never says {want:?}\n  source:  {src}\n  message: {shown}"
            );
        }
        // `Ident("text")` and `Ge` are this compiler's names, not the user's.
        for leak in ["Ident(", "Colon", " Ge ", " Mul "] {
            assert!(
                !shown.contains(leak),
                "{met}: the message leaks a variant name: {shown}"
            );
        }
    }
}

/// The forms those messages recommend, compiled. Advice that does not compile is worse than a
/// refusal that gives none.
#[test]
fn what_the_refusals_recommend_compiles() {
    for src in [
        "export fn f(s: string, i: i32) -> bool! { return byte_slice(s, i, i + 1) == \"0\" }",
        "export fn f(s: string, n: i32) -> string! { return s + \"-\" + n as string }",
        "export fn f(n: i32) -> string! { if n < 10 { return \"0\" + n as string } \
         return n as string }",
        "export fn f(n: i32) -> [i32]! { result n let mut i = 0 \
         while i < n { result[i] = i i = i + 1 } }",
        "export fn f(c: bool, a: i32, b: i32) -> i32 { let mut x = b if c { x = a } return x }",
        "const N = 8\nexport fn f(a: i32) -> i32 { let x = 1 let mut y = 1 return x + y + N }",
        "export fn f(a: i32) -> f64 { return floor(a as f64) }",
        "export fn f(x: f64) -> string! { return \"x\" + fixed(x, 2) }",
        "export fn f(xs: [i32]) -> string! { return \"x\" + xs[0] as string }",
        "export fn f(xs: [f64]) -> string! { return \"x\" + fixed(xs[0], 2) }",
        "export fn f(xs: [bool]) -> string! { if xs[0] { return \"yes\" } return \"no\" }",
        "export fn f(a: f64, b: i32) -> bool { return a / b as f64 >= b as f64 }",
        "export fn f(b: bool) -> string! { if b { return \"yes\" } return \"no\" }",
    ] {
        compile_to_ir(src).unwrap_or_else(|e| panic!("{e}\n{src}"));
    }
}

/// **"found …" quotes the author's own text**, wherever the parser stops and whatever it stops
/// on. `found RBrace` is the name of a variant in this compiler (history 9-84.6).
///
/// Programs that reach every place a token is expected are broken at each token in turn: the
/// token is replaced by every spelling the lexer knows, and the program is cut off there. What
/// the message says it found has to be what stands at the position the message gives.
#[test]
fn what_the_parser_found_is_quoted_from_the_source() {
    let programs = [
        "error BAD = 3 const N = - 4 export const R = 0.5",
        "export fn f ( a : f64 , xs : [ i32 ] , out t : i32 ) -> i32 ! { \
         let mut i = 0 while i < len ( xs ) { i = i + xs [ i ] * 2 } \
         for k in 0 .. i { t = k as i32 } let y = try g ( a , - 1 ) try h ( ) \
         if ! ( a > 1.5 ) && true { fail BAD } return y }",
        "export fn r ( n : i32 ) -> [ i32 ] ! { result n result [ 0 ] = 7 }",
        "fn s ( ) -> string ! { return \"a\" + 5 as string }",
    ];
    let spellings = [
        "export", "fn", "if", "return", "true", "false", "error", "fail", "try", "let", "mut",
        "out", "while", "as", "name", "0.25", "2.0", "12", "\"text\"", "->", "(", ")", "{", "}",
        ",", ":", "[", "]", "=", "!", "+", "-", "*", "/", "%", "..", "<", ">", "<=", ">=", "==",
        "!=", "&&", "||",
    ];
    let mut quoted = std::collections::BTreeSet::new();
    for program in programs {
        let tokens: Vec<&str> = program.split_whitespace().collect();
        for at in 0..tokens.len() {
            let mut broken = vec![tokens[..at].join(" ")];
            for with in spellings {
                let mut changed = tokens.clone();
                changed[at] = with;
                broken.push(changed.join(" "));
            }
            for src in broken {
                let Err(e) = mlc::parse(&src) else { continue };
                let Some((_, found)) = e.message.split_once("found ") else {
                    continue;
                };
                let rest = src.get(e.col - 1..).unwrap_or("").trim_start();
                let shown = found
                    .strip_prefix("keyword ")
                    .unwrap_or(found)
                    .strip_prefix('`')
                    .and_then(|f| f.split_once('`'));
                let honest = match shown {
                    Some((text, _)) => {
                        quoted.insert(text.to_string());
                        rest.split_whitespace().next() == Some(text)
                    }
                    None if found.starts_with("a string literal") => rest.starts_with('"'),
                    None => found.starts_with("the end of the file") && rest.is_empty(),
                };
                assert!(honest, "{}:{} {}\n{src}", e.line, e.col, e.message);
            }
        }
    }
    // Everything but the string literal, or a spelling was never the token that was found. `..`
    // has a message of its own wherever it stands.
    for s in spellings {
        assert!(
            quoted.contains(s) || s == ".." || s.starts_with('"'),
            "no message ever quoted {s}: {quoted:?}"
        );
    }
}

/// **A long chain is refused as a long chain.** Two limits refuse one, at different lengths and
/// from different places, and one of them called a flat `a + b + c` nested (history 9-85.4).
/// Both have to say that an operator adds a level, and what they recommend has to work: naming a
/// part with `let`, which one of them used to say, is refused for text.
#[test]
fn a_long_chain_is_told_that_its_operators_count() {
    let number = |e: &str| format!("export fn f(x: i32) -> i32 {{ return {e} }}");
    let text = |e: &str| format!("export fn f(x: i32) -> string! {{ return {e} }}");
    let logic = |e: &str| format!("export fn f(x: bool) -> bool {{ return {e} }}");
    type Wrap<'a> = &'a dyn Fn(&str) -> String;
    let cases: [(&str, &str, Wrap); 5] = [
        ("x", " + ", &number),
        // The argument is what reaches the second limit: it is gone from the parser's own count
        // by the time the chain is, and still in the tree.
        ("grouped(1.5, 0)", " + ", &text),
        ("\"a\"", " + ", &text),
        ("x as string", " + ", &text),
        ("x", " && ", &logic),
    ];
    let mut messages = std::collections::BTreeSet::new();
    for (piece, op, program) in cases {
        let chain = |n: usize| vec![piece; n].join(op);
        let longest = (1..200)
            .take_while(|n| compile_to_ir(&program(&chain(*n))).is_ok())
            .last()
            .expect("one piece compiles");
        for n in [longest + 1, longest + 2, longest + 40] {
            let shown = compile_to_ir(&program(&chain(n)))
                .expect_err(piece)
                .to_string();
            for want in [
                "64",
                "levels deep",
                "every operator in a chain",
                "`(…) + (…)`",
            ] {
                assert!(
                    shown.contains(want),
                    "{n} × {piece}: no {want:?} in {shown}"
                );
            }
            assert!(!shown.contains("`let`"), "{n} × {piece}: {shown}");
            messages.insert(shown.contains("function 'f'"));
        }
        let half = chain(longest / 2 + 1);
        compile_to_ir(&program(&format!("({half}){op}({half})")))
            .unwrap_or_else(|e| panic!("the advice does not work for {piece}: {e}"));
    }
    assert_eq!(messages.len(), 2, "only one of the two limits was reached");
}

/// **A piece of a chain costs what it adds to the depth, not what it holds.** `a as string` in
/// every piece used to be charged in every piece, so 32 of them were refused as 65 levels deep
/// where the tree had 34 (history 9-85.4). Each chain here is accepted exactly when the depth
/// worked out beside it is at most 64, whichever piece is the deep one.
#[test]
fn a_chain_is_as_deep_as_its_deepest_piece() {
    let text = |e: &str| format!("export fn f(x: i32) -> string! {{ return {e} }}");
    let number = |e: &str| format!("export fn f(x: i32) -> f64 {{ return {e} }}");
    let logic = |e: &str| format!("export fn f(x: i32) -> bool {{ return {e} }}");
    type Wrap<'a> = &'a dyn Fn(&str) -> String;
    // A piece, how many levels stand under its own node, and a plain piece beside it.
    let cases: [(&str, u32, &str, &str, Wrap); 8] = [
        ("x as string", 1, "\"a\"", " + ", &text),
        ("grouped(x as f64, 0)", 2, "\"a\"", " + ", &text),
        (
            "if x > 0 { \"a\" } else { \"b\" }",
            2,
            "\"a\"",
            " + ",
            &text,
        ),
        ("x as f64", 1, "1.5", " + ", &number),
        ("x as f64 * 2.0", 2, "1.5", " - ", &number),
        ("-x as f64", 2, "1.5", " * ", &number),
        ("x > 0", 1, "true", " && ", &logic),
        ("!!!(x > 0)", 4, "true", " || ", &logic),
    ];
    for (deep, under, plain, op, program) in cases {
        // `return` is level 1. Of n pieces the first two stand n levels below it, and each
        // later one a level higher.
        let below = |n: u32, k: u32| n + 2 - k.max(1);
        for n in 2..70u32 {
            for at in [0, 1, n / 2, n - 1] {
                let pieces: Vec<&str> =
                    (0..n).map(|k| if k == at { deep } else { plain }).collect();
                let levels = below(n, 0).max(below(n, at) + under);
                assert_eq!(
                    compile_to_ir(&program(&pieces.join(op))).is_ok(),
                    levels <= 64,
                    "{n} pieces, {deep} at {at}: {levels} levels"
                );
            }
            let all = vec![deep; n as usize].join(op);
            let levels = below(n, 0) + under;
            assert_eq!(
                compile_to_ir(&program(&all)).is_ok(),
                levels <= 64,
                "{n} × {deep}: {levels} levels"
            );
        }
    }
}
