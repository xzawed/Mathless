//! `min(a, b)` and `max(a, b)` — what is refused, and whose `min` a call means
//! (`SPEC-else-min-max`, AD-2).
//!
//! The values are measured through a loaded module in `hosts/rust-oracle/tests/min_max.rs`. A
//! message that recommends a form is paired with that form compiling.

use mlc::header::{emit_c_header, emit_delphi_unit};
use mlc::{compile_to_ir, compile_to_rust};

/// The message `src` is refused with.
#[track_caller]
fn refusal(src: &str) -> String {
    match compile_to_ir(src) {
        Ok(_) => panic!("this must be refused:\n{src}"),
        Err(e) => e.to_string(),
    }
}

#[track_caller]
fn accepted(src: &str) {
    if let Err(e) = compile_to_rust(src) {
        panic!("this must compile: {e}\n{src}");
    }
}

#[track_caller]
fn says(msg: &str, parts: &[&str]) {
    for part in parts {
        assert!(msg.contains(part), "missing `{part}` in: {msg}");
    }
}

/// `f(a: i32, b: i32, x: f64, c: bool, s: string, xs: [i32]) -> <ret>`
fn body(ret: &str, stmts: &str) -> String {
    format!(
        "export fn f(a: i32, b: i32, x: f64, c: bool, s: string, xs: [i32]) -> {ret} {{ {stmts} }}"
    )
}

// ---- G. what is refused, and what to write instead ----

#[test]
fn two_numbers_of_one_type() {
    for (call, parts) in [
        ("min(a, x)", ["`min`", "i32 and f64", "as f64"]),
        ("max(1, 2.0)", ["`max`", "i32 and f64", "as f64"]),
        ("max(x, 1)", ["`max`", "f64 and i32", "as f64"]),
        (
            "min(c, c)",
            ["`min`", "bool and bool", "two i32 or two f64"],
        ),
        ("min(s, \"a\")", ["`min`", "string and string", "two i32"]),
        ("max(xs, xs)", ["`max`", "[i32] and [i32]", "two i32"]),
        ("max(a, s)", ["`max`", "i32 and string", "two i32"]),
    ] {
        let msg = refusal(&body("i32!", &format!("let y = {call} return a")));
        says(&msg, &parts);
        let hint = msg.contains("as f64");
        assert_eq!(
            hint,
            parts[2] == "as f64",
            "a conversion that exists: {msg}"
        );
    }
    accepted(&body("f64!", "return min(a as f64, x)"));
    accepted(&body("f64!", "return max(1 as f64, 2.0)"));
}

#[test]
fn two_arguments_exactly() {
    for (args, count) in [("", "found 0"), ("a", "found 1"), ("xs", "found 1")] {
        let msg = refusal(&body("i32!", &format!("return min({args})")));
        says(&msg, &["`min`", "two arguments", count]);
        assert!(!msg.contains("min(min("), "nothing to nest: {msg}");
    }
    let msg = refusal(&body("i32!", "return max(a, b, 3)"));
    says(&msg, &["`max`", "found 3", "`max(max(a, b), c)`"]);
    accepted(&body("i32!", "return max(max(a, b), 3)"));
}

/// The places where a name with no declaration is looked up apart from an expression.
#[test]
fn a_built_in_is_never_called_unknown() {
    for (ret, stmts, parts) in [
        ("i32!", "let y = try min(a, b) return y", "Drop the `try`"),
        ("i32!", "return 1 + try max(a, b)", "Drop the `try`"),
        ("i32!", "return try max(a, b)", "Drop the `try`"),
        ("i32!", "min(a, b) return a", "`let value = min(…)`"),
        (
            "i32!",
            "let (p, q) = max(a, b) return p",
            "`let p = max(…)`",
        ),
    ] {
        let msg = refusal(&body(ret, stmts));
        says(
            &msg,
            &["built-in", parts][usize::from(!stmts.contains("try"))..],
        );
        assert!(!msg.contains("unknown function"), "{msg}");
    }
    // The list of built-ins an unknown name is answered with.
    let msg = refusal(&body("i32!", "return abs(a)"));
    says(&msg, &["unknown function 'abs'", "`min`", "`max`"]);
}

#[test]
fn what_stands_in_an_argument_is_checked() {
    for (call, needle) in [
        ("min(a, nope)", "nope"),
        ("max(nope(a), b)", "nope"),
        ("min(a, b / 0)", "literal 0"),
        ("max(xs[-1], b)", "negative"),
    ] {
        says(
            &refusal(&body("i32!", &format!("return {call}"))),
            &[needle],
        );
    }
    // An array read needs a function that can fail, wherever it stands.
    let msg = refusal(&body("i32", "return min(xs[0], b)"));
    says(&msg, &["i32!"]);
    // Recursion through an argument.
    let msg = refusal(
        "fn g(n: i32) -> i32 { return min(n, g(n)) }\nexport fn f() -> i32 { return g(1) }",
    );
    says(&msg, &["recurs"]);
    // A constant is folded in both places.
    accepted("const CAP = 3\nexport fn f(a: i32) -> i32 { return max(min(a, CAP), CAP) }");
}

// ---- F. the module's own `min` ----

#[test]
fn a_function_of_the_module_is_the_one_called() {
    // Two parameters of another type, one parameter, and three: the built-in is not consulted.
    accepted(
        "fn min(a: string, b: string) -> bool { return a == b }\n\
         export fn f(s: string) -> bool { return min(s, \"x\") }",
    );
    accepted("fn max(a: i32) -> i32 { return a }\nexport fn f(a: i32) -> i32 { return max(a) }");
    let msg = refusal(
        "fn min(a: i32) -> i32 { return a }\nexport fn f(a: i32) -> i32 { return min(a, a) }",
    );
    says(&msg, &["'min' expects 1 argument(s), found 2"]);
    // Declared below the call, exported, and able to fail.
    accepted(
        "export fn f(a: i32, b: i32) -> i32! { return try max(a, b) }\n\
         error E = 1\n\
         export fn max(a: i32, b: i32) -> i32! { if a > b { fail E } return b }",
    );
    let msg = refusal(
        "error E = 1\n\
         fn max(a: i32, b: i32) -> i32! { if a > b { fail E } return b }\n\
         export fn f(a: i32, b: i32) -> i32! { return 1 + max(a, b) }",
    );
    says(&msg, &["'max'", "try"]);
    // The other name stays the built-in.
    accepted(
        "fn min(a: i32) -> i32 { return a }\n\
         export fn f(a: i32, b: i32) -> i32 { return max(min(a), b) }",
    );
    // Neither is a keyword.
    accepted("export fn f(min: i32, a: i32) -> i32 { let max = 3 return min(max, min) + a }");
}

// ---- H. what the bindings say ----

/// Choosing cannot leave i32: a module that only chooses names no overflow, and one that
/// computes inside an argument does.
#[test]
fn choosing_alone_names_no_overflow() {
    let bindings = |src: &str| {
        let ir = compile_to_ir(src).expect("compiles");
        emit_c_header(&ir, "m") + &emit_delphi_unit(&ir, "m")
    };
    let chooses = bindings("export fn f(a: i32, b: i32) -> i32! { return min(max(a, 0), b) }");
    let computes = bindings("export fn f(a: i32, b: i32) -> i32! { return min(a * 2, b) }");
    let named = |bindings: &str| bindings.contains("#define ML_ST_OVERFLOW");
    assert!(!named(&chooses), "{chooses}");
    assert!(named(&computes), "{computes}");
}
