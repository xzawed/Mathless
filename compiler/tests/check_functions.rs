//! An internal function without a result, and `try check(x)` as a statement — what is refused, and
//! what the analyses see (`SPEC-check-functions`).
//!
//! The values are measured through a loaded module in
//! `hosts/rust-oracle/tests/check_functions.rs`. A message that recommends a form is paired with
//! that form compiling.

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

/// `check` has no result. The others have one of every kind.
const CALLEES: &str = "error BAD = 1\n\
     fn check(x: i32)! { if x < 0 { fail BAD } }\n\
     fn price(x: i32) -> i32! { if x < 0 { fail BAD } return x * 2 }\n\
     fn sure(x: i32) -> bool { return x > 0 }\n\
     fn pair(x: i32) -> (a: i32, b: i32)! { if x < 0 { fail BAD } return (x, x) }\n\
     fn pair_sure(x: i32) -> (a: i32, b: i32) { return (x, x) }\n\
     fn text(x: i32) -> string! { if x < 0 { fail BAD } return x as string }\n\
     export fn listed(x: i32) -> [i32]! { result 1 result[0] = x }\n\
     export fn valid(x: i32) -> bool! { if x < 0 { fail BAD } return true }\n\
     export fn with_out(x: i32, out y: i32) -> i32! { y = x return x }\n";

/// `f(x: i32, s: string) -> <ret>`, after [`CALLEES`].
fn body(ret: &str, stmts: &str) -> String {
    format!("{CALLEES}export fn f(x: i32, s: string) -> {ret} {{ {stmts} }}")
}

/// A function without a result whose body is `stmts`, and an export that calls it.
fn checker(stmts: &str) -> String {
    format!(
        "{CALLEES}fn own(x: i32, s: string, xs: [i32])! {{ {stmts} }}\n\
         export fn f(x: i32, s: string, xs: [i32]) -> i32! {{ try own(x, s, xs) return x }}"
    )
}

#[test]
fn the_module_of_the_spec_compiles() {
    accepted(
        r#"
error BAD_QTY = 1
error BAD_COUPON = 2

fn check_qty(qty: i32)! {
  if qty < 1 || qty > 999 { fail BAD_QTY }
}

fn check_coupon(coupon: string)! {
  if coupon == "" { return }
  if coupon != "WELCOME10" { fail BAD_COUPON }
}

export fn total(price: i32, qty: i32, coupon: string) -> i32! {
  try check_qty(qty)
  try check_coupon(coupon)
  return price * qty
}
"#,
    );
}

#[test]
fn a_body_may_end_in_any_way() {
    for stmts in [
        "",
        "return",
        "fail BAD",
        "try check(x)",
        "if x < 0 { fail BAD }",
        "if x < 0 { return } fail BAD",
        "if x < 0 { if x < -5 { return } fail BAD } try check(x) return",
        "for i in 0..x { if i == 3 { return } try check(i) }",
        "while x > 3 { return }",
        "let y = try price(x) if y > 9 { fail BAD }",
        "let (a, _) = try pair(x) if a > 9 { fail BAD } return",
        "if s == \"a\" { return } if xs[0] > 1 { fail BAD }",
    ] {
        accepted(&checker(stmts));
    }
}

#[test]
fn a_call_stands_where_a_statement_does() {
    for (ret, stmts) in [
        ("i32!", "try check(x) return x"),
        ("i32!", "if x > 0 { try check(x) } return x"),
        ("i32!", "for i in 0..x { try check(i) } return x"),
        (
            "i32!",
            "let mut i = 0 while i < x { try check(i) i = i + 1 } return x",
        ),
        // The line before ends in a name, a call or a number: still two statements.
        ("i32!", "let y = x\ntry check(y)\nreturn y"),
        ("i32!", "let mut y = 1\ny = 2\ntry check(y)\nreturn y"),
        ("i32!", "let y = try price(x)\ntry check(y)\nreturn y"),
        ("string!", "try check(x) return s"),
        ("[i32]!", "try check(x) result 1 result[0] = x"),
        ("i32!", "try check(try_me(x)) return x"),
    ] {
        let src = body(ret, stmts);
        accepted(&format!("fn try_me(x: i32) -> i32 {{ return x }}\n{src}"));
    }
}

/// Names that became part of the grammar nowhere: a source that uses them keeps compiling, and a
/// function that returns a value it does not need is still received by name.
#[test]
fn what_compiled_before_still_does() {
    accepted(
        "error BAD = 1\n\
         fn check(x: i32) -> bool! { if x < 0 { fail BAD } return true }\n\
         export fn f(x: i32) -> i32! { let ok = try check(x) return x }",
    );
    accepted("export fn f(x: i32) -> i32 { let nothing = x let check = x return nothing + check }");
}

// ---- a call that leaves a result behind ----

#[test]
fn a_statement_call_needs_a_function_without_a_result() {
    let msg = refusal(&body("i32!", "try price(x) return x"));
    says(
        &msg,
        &[
            "'price' returns i32",
            "`let value = try price(…)`",
            "`fn price(…)!`",
        ],
    );
    accepted(&body("i32!", "let value = try price(x) return x"));

    // The name it shows is one that is free here.
    let msg = refusal(&body("i32!", "let value = 1 try price(x) return value"));
    says(&msg, &["`let value2 = try price(…)`"]);

    // An export keeps its result, so its declaration is not the thing to change.
    let msg = refusal(&body("i32!", "try valid(x) return x"));
    says(
        &msg,
        &["'valid' returns bool", "`let value = try valid(…)`"],
    );
    assert!(!msg.contains("fn valid(…)!"), "an export cannot: {msg}");

    // One that cannot fail takes no `try`, and checks nothing.
    let msg = refusal(&body("i32!", "try sure(x) return x"));
    says(&msg, &["'sure' returns bool", "`let value = sure(…)`"]);
    assert!(!msg.contains("fn sure(…)!"), "it cannot fail: {msg}");

    let msg = refusal(&body("i32!", "try pair(x) return x"));
    says(&msg, &["`let (a, b) = try pair(…)`"]);
    let msg = refusal(&body("i32!", "try with_out(x) return x"));
    says(&msg, &["`let (value, y) = try with_out(…)`"]);
    let msg = refusal(&body("string!", "try text(x) return s"));
    says(&msg, &["'text' returns text", "`return try text(…)`"]);
    let msg = refusal(&body("i32!", "try listed(x) return x"));
    says(&msg, &["'listed' returns an array"]);
}

#[test]
fn a_call_without_try_is_told_which_form_it_needs() {
    let msg = refusal(&body("i32!", "check(x) return x"));
    says(&msg, &["'check' can fail", "write `try check(…)`"]);

    let msg = refusal(&body("i32!", "price(x) return x"));
    says(&msg, &["'price' returns i32", "`let value = try price(…)`"]);
    let msg = refusal(&body("i32!", "sure(x) return x"));
    says(&msg, &["'sure' returns bool", "`let value = sure(…)`"]);
    let msg = refusal(&body("i32!", "pair_sure(x) return x"));
    says(&msg, &["`let (a, b) = pair_sure(…)`"]);
    let msg = refusal(&body("string!", "text(x) return s"));
    says(&msg, &["`return try text(…)`"]);

    // The first word of a line another language would have.
    let msg = refusal(&body("i32!", "print(x) return x"));
    says(&msg, &["unknown function 'print'"]);
    // A built-in is known, and gives a value.
    for (call, form) in [
        ("round(1.5)", "`let value = round(…)`"),
        ("byte_len(s)", "`let value = byte_len(…)`"),
        ("fixed(1.5, 1)", "`return fixed(…)`"),
        ("byte_slice(s, 0, 1)", "`return byte_slice(…)`"),
    ] {
        let msg = refusal(&body("string!", &format!("{call} return s")));
        says(&msg, &[form]);
        assert!(!msg.contains("unknown function"), "{msg}");
    }

    // A caller that cannot fail is told both things at once.
    let msg = refusal(&body("i32", "check(x) return x"));
    says(&msg, &["write `try check(…)`", "declare 'f' `-> i32!`"]);
    let msg = refusal(&body("i32", "try check(x) return x"));
    says(&msg, &["`-> i32!`"]);

    // Words that start a block in another language are no call.
    let msg = refusal(&body("i32!", "unless (x > 1) { return 1 } return x"));
    says(&msg, &["expected statement"]);
    let msg = refusal(&body("i32!", "switch (x) { } return x"));
    says(&msg, &["`switch`/`match` statements"]);
}

// ---- a call where a value belongs ----

#[test]
fn a_function_without_a_result_is_not_a_value() {
    for (ret, stmts) in [
        ("i32!", "let ok = try check(x) return x"),
        ("i32!", "let mut ok = try check(x) return x"),
        ("i32!", "let mut y = 1 y = try check(x) return y"),
        ("i32!", "let (a, b) = try check(x) return a"),
        ("i32!", "let (a, b) = check(x) return a"),
        ("i32!", "return try check(x)"),
        ("i32!", "return check(x)"),
        ("i32!", "return 1 + try check(x)"),
        ("i32!", "if try check(x) { return 1 } return x"),
        ("i32!", "if check(x) { return 1 } return x"),
        ("i32!", "for i in 0..try check(x) { } return x"),
        ("i32!", "let y = try price(try check(x)) return x"),
        ("i32!", "let y = sure(check(x)) return x"),
        ("i32!", "let y = (try check(x)) as f64 return x"),
        ("string!", "return try check(x)"),
        ("string!", "return s + try check(x)"),
        ("string!", "return s + check(x)"),
        ("[i32]!", "result try check(x)"),
        ("[i32]!", "result 1 result[0] = try check(x)"),
    ] {
        let msg = refusal(&body(ret, stmts));
        // The placement rule of an array return is about the word `try`, and comes first.
        if stmts.starts_with("result 1") {
            continue;
        }
        says(
            &msg,
            &[
                "'check' has no result",
                "`try check(…)` on a line of its own",
            ],
        );
    }
    let msg = refusal(&body("i32", "let ok = try check(x) return x"));
    says(&msg, &["declare 'f' `-> i32!`"]);

    // Handed on by one checking function to another.
    let msg = refusal(&checker("return try check(x)"));
    says(&msg, &["'check' has no result", "`try check(…)` on a line"]);
}

// ---- `return` ----

#[test]
fn a_return_says_what_the_declaration_says() {
    for (given, declared) in [
        ("return 1", "-> i32!"),
        ("return true", "-> bool!"),
        ("return x > 1", "-> bool!"),
        ("return 1.5", "-> f64!"),
        ("return s", "-> string!"),
        ("return \"ok\"", "-> string!"),
        ("return try price(x)", "-> i32!"),
        ("return sure(x)", "-> bool!"),
        ("return try text(x)", "-> string!"),
        ("return try pair(x)", "-> (a: i32, b: i32)!"),
        ("return pair_sure(x)", "-> (a: i32, b: i32)!"),
        ("return (x, true)", "-> (name: i32, name: bool)!"),
    ] {
        let msg = refusal(&checker(given));
        says(
            &msg,
            &[
                "'own' has no result",
                "`return` alone",
                &format!("`{declared}`"),
            ],
        );
    }
    // An internal function cannot return an array, so that is not offered.
    let msg = refusal(&checker("return xs"));
    says(&msg, &["'own' has no result", "`return` alone"]);
    assert!(!msg.contains("[i32]"), "{msg}");

    for (ret, wants) in [
        ("i32!", "returns i32"),
        ("bool", "returns bool"),
        ("string!", "returns string"),
    ] {
        let msg = refusal(&body(ret, "if x > 1 { return } return x"));
        says(&msg, &["'f'", wants, "`return` needs a value"]);
    }
    let msg = refusal(&format!(
        "{CALLEES}fn two(x: i32) -> (a: i32, b: i32) {{ return }}"
    ));
    says(&msg, &["returns (a: i32, b: i32)", "`return (a, b)`"]);
    let msg = refusal(&body(
        "[i32]!",
        "result 1 if x > 1 { return } result[0] = x",
    ));
    says(&msg, &["returns an array", "when its body ends"]);
}

/// Only the end of the block says that no value follows: what comes after a `return` is read as
/// its value, as it always was.
#[test]
fn a_return_without_a_value_ends_its_block() {
    for after in [
        "return let y = 1",
        "return if x > 1 { fail BAD }",
        "return while x > 1 { }",
        "return fail BAD",
        "return return",
    ] {
        let msg = refusal(&checker(after));
        says(&msg, &["parse error"]);
    }
    let msg = refusal(&checker("return\ntry check(x)"));
    says(&msg, &["'check' has no result", "on a line of its own"]);
}

// ---- the declaration ----

#[test]
fn a_declaration_without_a_result_carries_the_mark() {
    let after = |decl: &str| format!("error BAD = 1\n{decl} {{ if x < 0 {{ fail BAD }} }}");

    let msg = refusal(&after("fn check(x: i32)"));
    says(&msg, &["'check'", "`fn check(…)!`", "`-> i32`"]);
    let msg = refusal(&after("fn check(x: i32) -> !"));
    says(&msg, &["`fn check(…)!`", "without `->`"]);
    let msg = refusal(&after("fn check(x: i32)! -> bool"));
    says(&msg, &["`!` comes after the type", "`-> bool!`"]);
    let msg = refusal(&after("fn check(x: i32)! -> bool!"));
    says(&msg, &["`-> bool!`"]);
    let msg = refusal(&after("fn check(x: i32)! -> [i32]"));
    says(&msg, &["`-> [i32]!`"]);
    let msg = refusal(&after("fn check(x: i32)! -> (a: i32, b: bool)"));
    says(&msg, &["`-> (a: i32, b: bool)!`"]);
    // What other languages write there.
    for nothing in ["()", "void", "unit"] {
        let msg = refusal(&after(&format!("fn check(x: i32) -> {nothing}")));
        says(&msg, &["`fn check(…)!`"]);
    }

    // An export gives the host a value.
    for decl in [
        "export fn check(x: i32)!",
        "export fn check(x: i32)",
        "export fn check(x: i32) -> !",
        "export fn check(x: i32) -> void",
    ] {
        let msg = refusal(&after(decl));
        says(&msg, &["`export fn`", "`-> bool!`", "`return true`"]);
        assert!(
            !msg.contains("fn check(…)!"),
            "refused for an export: {msg}"
        );
    }
    accepted(
        "error BAD = 1\nexport fn check(x: i32) -> bool! { if x < 0 { fail BAD } return true }",
    );
}

// ---- what walks the statements ----

#[test]
fn a_cycle_through_the_statement_is_a_cycle() {
    let msg = refusal(
        "fn a(x: i32)! { try b(x) }\n\
         fn b(x: i32)! { if x > 0 { try a(x - 1) } }\n\
         export fn f(x: i32) -> i32! { try a(x) return x }",
    );
    says(&msg, &["recursion is not supported"]);
    let msg = refusal("fn a(x: i32)! { try a(x) }");
    says(&msg, &["recursion is not supported"]);
}

#[test]
fn constants_are_folded_in_a_check_and_in_its_arguments() {
    let rust = compile_to_rust(
        "error BAD = 1\nconst LIMIT = 41\nconst FIRST = 17\n\
         fn check(x: i32)! { if x > LIMIT { fail BAD } }\n\
         export fn f(x: i32) -> i32! { try check(FIRST) return x }",
    )
    .expect("compiles");
    assert!(!rust.contains("LIMIT") && !rust.contains("FIRST"), "{rust}");
}

/// The helpers a module needs are found by walking it. Each of these stands only in a check, or
/// only in what is given to one.
#[test]
fn what_only_a_check_needs_is_emitted() {
    for (what, src) in [
        (
            "fn ml_floor",
            "fn check(x: f64)! { if floor(x) != x { fail BAD } }\n\
             export fn f(x: f64) -> f64! { try check(x) return x }",
        ),
        (
            "fn ml_floor",
            "fn check(x: f64)! { if x < 0.0 { fail BAD } }\n\
             export fn f(x: f64) -> f64! { try check(floor(x)) return x }",
        ),
        (
            "fn ml_streq",
            "fn check(s: string)! { if s == \"a\" { fail BAD } }\n\
             export fn f(s: string) -> i32! { try check(s) return 1 }",
        ),
        (
            "fn ml_slen",
            "fn check(n: i32)! { if n > 4 { fail BAD } }\n\
             export fn f(s: string) -> i32! { try check(byte_len(s)) return 1 }",
        ),
    ] {
        let src = format!("error BAD = 1\n{src}");
        let rust = compile_to_rust(&src).unwrap_or_else(|e| panic!("{e}\n{src}"));
        assert!(rust.contains(what), "no `{what}` for:\n{src}\n{rust}");
    }
}

/// A host reads which errors an export can give. They come through the statement too, and
/// nothing else of a function without a result reaches a binding.
#[test]
fn the_bindings_name_the_errors_of_a_check() {
    let ir = compile_to_ir(
        "error DEEP = 7\nerror NEAR = 8\nerror UNUSED = 9\n\
         fn inner(x: i32)! { if x < 0 { fail DEEP } }\n\
         fn outer(x: i32)! { try inner(x) if x > 9 { fail NEAR } }\n\
         export fn f(x: i32) -> i32! { try outer(x) return x }",
    )
    .expect("compiles");
    let h = emit_c_header(&ir, "m");
    let line = |text: &str, near: &str| -> String {
        let at = text
            .find(near)
            .unwrap_or_else(|| panic!("no {near} in\n{text}"));
        text[..at]
            .lines()
            .rev()
            .take(6)
            .collect::<Vec<_>>()
            .join("\n")
    };
    let above = line(&h, "int32_t mlx_f(");
    says(&above, &["ML_M_ERR_DEEP", "ML_M_ERR_NEAR"]);
    assert!(!above.contains("UNUSED"), "{above}");
    let pas = emit_delphi_unit(&ir, "m");
    for text in [&h, &pas] {
        assert!(!text.contains("inner") && !text.contains("outer"), "{text}");
    }
}
