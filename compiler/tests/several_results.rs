//! An internal function with several results — what is refused, and what the analyses see
//! (`SPEC-several-results`).
//!
//! The values are measured through a loaded module in
//! `hosts/rust-oracle/tests/several_results.rs`. A message that recommends a form is paired with
//! that form compiling.

use mlc::header::{emit_c_header, emit_delphi_unit};
use mlc::{compile_to_ir, compile_to_rust};

/// The message `src` is refused with.
fn refusal(src: &str) -> String {
    match compile_to_ir(src) {
        Ok(_) => panic!("this must be refused:\n{src}"),
        Err(e) => e.to_string(),
    }
}

fn accepted(src: &str) {
    if let Err(e) = compile_to_ir(src) {
        panic!("this must compile: {e}\n{src}");
    }
}

#[track_caller]
fn says(msg: &str, parts: &[&str]) {
    for part in parts {
        assert!(msg.contains(part), "missing `{part}` in: {msg}");
    }
}

/// Two callees every body below may use: `split` cannot fail and `priced` can. `quote` is an
/// export with two `out` parameters, `checked_quote` the same with `!`.
const CALLEES: &str = "error E_EMPTY = 3\n\
     fn split(n: i32) -> (goods: i32, ship: i32) { return (n, n + 1) }\n\
     fn priced(n: i32) -> (goods: i32, ship: i32)! { if n < 0 { fail E_EMPTY } return (n, 7) }\n\
     fn one(n: i32) -> i32 { return n }\n\
     fn one_checked(n: i32) -> i32! { return n }\n\
     export fn quote(out fee: i32, n: i32, out tax: f64) -> i32 { fee = n tax = 0.5 return n }\n\
     export fn checked_quote(n: i32, out fee: i32) -> i32! { fee = n return n }\n";

/// A body of `f(n: i32) -> i32!`, after [`CALLEES`].
fn body(stmts: &str) -> String {
    format!("{CALLEES}export fn f(n: i32) -> i32! {{ {stmts} }}")
}

#[test]
fn the_forms_of_the_contract_compile() {
    for stmts in [
        "let (goods, ship) = split(n) return goods + ship",
        "let (goods, ship) = try priced(n) return goods + ship",
        "let (_, ship) = try priced(n) return ship",
        "let (_, _) = try priced(n) return n",
        // Neither name is a result of `split`, so nothing is asked.
        "let (won, fee) = split(n) return won + fee",
        "let (pay, fee, tax) = quote(n) return pay + fee + tax as i32",
        "let (pay, fee) = try checked_quote(n) return pay + fee",
        // A second call under other names.
        "let (goods, ship) = split(n) let (g, s) = split(ship) return goods + g + s",
        // `return (` is still an expression when no comma stands in its own parentheses.
        "return (n + 1) * 2",
        "return (one(n) + 1)",
    ] {
        accepted(&body(stmts));
    }
    accepted(
        "fn f(n: i32) -> (a: i32, b: f64, c: bool) { return (n, n as f64 / 2.0, n > 0) }\n\
         fn g(n: i32) -> (a: i32, b: f64, c: bool) { return f(n) }\n\
         fn h(n: i32) -> (a: i32, b: f64, c: bool)! { return g(n) }\n\
         fn k(n: i32) -> (a: i32, b: f64, c: bool)! { return try h(n) }\n\
         export fn e(n: i32) -> f64! { let (_, b, _) = try k(n) return b }",
    );
    // The names of the results make no variable: a local may have one of them, and so may a
    // parameter.
    accepted(
        "fn f(goods: i32) -> (goods: i32, ship: i32) { let mut ship = 1 ship = ship + goods \
         return (goods, ship) }",
    );
    // A function may end in `fail`, like any other.
    accepted(
        "error E = 1\nfn f(n: i32) -> (a: i32, b: i32)! { if n > 0 { return (n, n) } fail E }",
    );
}

/// **Acceptance F**, the declaration.
#[test]
fn a_declaration_that_cannot_work_is_refused_with_the_one_that_does() {
    let f = |ret: &str| refusal(&format!("fn f(n: i32) -> {ret} {{ return (n, n) }}"));

    says(&f("(i32, i32)"), &["name", "(name: i32, name: i32)"]);
    says(&f("(i32, a: f64)"), &["name", "(name: i32, a: f64)"]);
    says(&f("(a: i32)"), &["one result", "`-> i32`"]);
    says(&f("(i32)"), &["one result", "`-> i32`"]);
    says(&f("()"), &["`-> i32`"]);
    says(&f("(a: i32, a: i32)"), &["'a'", "twice"]);
    says(&f("(_: i32, a: i32)"), &["`_`", "name"]);
    says(
        &f("(a: string, b: i32)"),
        &["'a'", "string", "host's buffer"],
    );
    says(&f("(a: i32, b: [i32])"), &["'b'", "array", "host's buffer"]);

    let msg = refusal("export fn f(n: i32) -> (a: i32, b: i32) { return (n, n) }");
    says(&msg, &["export", "`out`", "out b: i32", "-> i32"]);
    // The recommendation, followed.
    accepted("export fn f(n: i32, out b: i32) -> i32 { b = n return n }");
}

/// **Acceptance F**, the call.
#[test]
fn a_call_anywhere_else_is_told_how_the_results_are_received() {
    for (stmts, form) in [
        ("let x = split(n) return x", "let (goods, ship) = split(…)"),
        ("return split(n) + 1", "let (goods, ship) = split(…)"),
        ("return one(split(n))", "let (goods, ship) = split(…)"),
        (
            "let mut x = 0 x = split(n) return x",
            "let (goods, ship) = split(…)",
        ),
        (
            "if split(n) { return 1 } return 2",
            "let (goods, ship) = split(…)",
        ),
        ("return split(n)", "let (goods, ship) = split(…)"),
        (
            "let x = priced(n) return x",
            "let (goods, ship) = try priced(…)",
        ),
        (
            "let x = try priced(n) return x",
            "let (goods, ship) = try priced(…)",
        ),
        (
            "let mut x = 0 x = try priced(n) return x",
            "let (goods, ship) = try priced(…)",
        ),
        ("return try priced(n)", "let (goods, ship) = try priced(…)"),
        // An export with `out`: its return value has no name of its own.
        (
            "let x = quote(n) return x",
            "let (value, fee, tax) = quote(…)",
        ),
        ("return quote(n)", "let (value, fee, tax) = quote(…)"),
        (
            "let x = try checked_quote(n) return x",
            "let (value, fee) = try checked_quote(…)",
        ),
        // Declared names already used here would be refused again, so others are offered.
        (
            "let goods = 1 let x = split(n) return x + goods",
            "let (goods2, ship) = split(…)",
        ),
    ] {
        let msg = refusal(&body(stmts));
        assert!(msg.contains(form), "{stmts}\nmissing `{form}` in: {msg}");
        let prefix = if stmts.starts_with("let goods") {
            "let goods = 1 "
        } else {
            ""
        };
        accepted(&body(&format!(
            "{prefix}{} return n",
            form.replace('…', "n")
        )));
    }
}

#[test]
fn the_offered_names_never_collide_with_what_the_callee_declares() {
    let msg = refusal(
        "export fn q(n: i32, out value: i32) -> i32 { value = n return n }\n\
         export fn f(n: i32) -> i32 { return q(n) }",
    );
    says(&msg, &["let (value2, value) = q(…)"]);
    accepted(
        "export fn q(n: i32, out value: i32) -> i32 { value = n return n }\n\
         export fn f(n: i32) -> i32 { let (value2, value) = q(n) return value2 + value }",
    );
    // `match` is a fine name for a result and no name for a local.
    let msg = refusal(
        "fn q(n: i32) -> (match: i32, b: i32) { return (n, n) }\n\
         export fn f(n: i32) -> i32 { return q(n) + 1 }",
    );
    says(&msg, &["let (match2, b) = q(…)"]);
}

#[test]
fn a_wrong_number_of_names_is_told_the_number_and_the_names() {
    for (stmts, parts) in [
        (
            "let (a, b, c) = split(n) return a",
            ["2 results", "(goods, ship)", "3", "`_`"],
        ),
        (
            "let (a, b) = quote(n) return a",
            ["3 results", "(the return value, fee, tax)", "2", "`_`"],
        ),
        (
            "let (a, b, c) = try checked_quote(n) return a",
            ["2 results", "(the return value, fee)", "3", "`_`"],
        ),
    ] {
        says(&refusal(&body(stmts)), &parts);
    }
    for stmts in [
        "let (a, b) = one(n) return a",
        "let (a, b) = try one_checked(n) return a",
        "let (a, b) = floor(1.5) return 1",
        "let (a, b) = byte_len(\"x\") return 1",
    ] {
        says(&refusal(&body(stmts)), &["one result", "let a = "]);
    }
    // A string has no local to go to, so `let a = …` is not the advice here.
    let msg = refusal(&body("let (a, b) = fixed(1.5, 1) return 1"));
    says(&msg, &["one result", "string", "`return`"]);
    assert!(!msg.contains("let a ="), "{msg}");
    says(
        &refusal(&body("let (a, b) = nowhere(n) return a")),
        &["unknown function 'nowhere'"],
    );
    // One name in parentheses, and none.
    says(
        &refusal(&body("let (a) = one(n) return a")),
        &["`let a = …`"],
    );
    says(
        &refusal(&body("let () = one(n) return n")),
        &["let (a, b) = f(…)"],
    );
}

#[test]
fn the_marker_of_a_call_that_can_fail_is_checked_both_ways() {
    says(
        &refusal(&body("let (a, b) = priced(n) return a")),
        &["'priced'", "`try`", "let (a, b) = try priced(…)"],
    );
    says(
        &refusal(&body("let (a, b) = try split(n) return a")),
        &["'split'", "not fallible", "Drop the `try`"],
    );
    let msg = refusal(&format!(
        "{CALLEES}export fn f(n: i32) -> i32 {{ let (a, b) = try priced(n) return a }}"
    ));
    says(&msg, &["`-> i32!`"]);
    // The same message in a function with several results names them.
    let msg = refusal(&format!(
        "{CALLEES}fn f(n: i32) -> (x: i32, y: i32) {{ let (a, b) = try priced(n) return (a, b) }}"
    ));
    says(&msg, &["`-> (x: i32, y: i32)!`"]);
    let msg = refusal("fn f(xs: [i32]) -> (x: i32, y: i32) { return (1, xs[0]) }");
    says(&msg, &["'xs'", "`-> (x: i32, y: i32)!`"]);
}

#[test]
fn a_function_that_returns_text_or_an_array_is_still_not_called() {
    let callee = "export fn t(n: i32, out k: i32) -> string! { k = n return \"a\" }\n\
                  export fn r(n: i32, out k: i32) -> [i32]! { result n k = n }\n";
    for call in ["t(n)", "r(n)"] {
        for stmt in [
            format!("let (a, b) = try {call}"),
            format!("let a = try {call}"),
            format!("return try {call}"),
        ] {
            let msg = refusal(&format!(
                "{callee}export fn f(n: i32) -> i32! {{ {stmt} return 1 }}"
            ));
            says(&msg, &["host's buffer"]);
            // It must not send the author to a form that is refused as well.
            assert!(!msg.contains("let ("), "{stmt}: {msg}");
        }
    }
}

#[test]
fn an_argument_is_checked_like_any_argument() {
    says(
        &refusal(&body("let (a, b) = split(1.5) return a")),
        &["'split' argument 1 expects i32, found f64"],
    );
    says(
        &refusal(&body("let (a, b) = split(n, n) return a")),
        &["'split' expects 1 argument(s), found 2"],
    );
    // The habit of passing the `out`s, as the host does.
    let msg = refusal(&body(
        "let mut fee = 0 let (a, b, c) = quote(fee, n, 0.5) return a",
    ));
    says(
        &msg,
        &["expects 1 argument(s), found 3", "`out`", "received"],
    );
    let msg = refusal(
        "fn g(s: string) -> (a: i32, b: i32) { return (byte_len(s), 1) }\n\
         export fn f(s: string) -> i32 { let (a, b) = g(s + \"x\") return a }",
    );
    says(&msg, &["argument 1 to 'g'"]);
}

/// **Acceptance F**, assignment: refused in both places the parser can meet it (DP-Z3).
#[test]
fn receiving_by_assignment_is_told_to_receive_first() {
    for stmts in [
        "let mut a = 0 let mut b = 0 (a, b) = split(n) return a",
        // The line before ends in a name, so this is read as the call `n(a, b)`.
        "let mut a = 0 let mut b = n (a, b) = split(n) return a",
        "let mut a = 0 let mut b = 0 a = n (a, b) = try priced(n) return a",
        "let mut a = 0 let mut b = 0 if n > 0 { b = n\n (a, _) = split(n) } return a",
    ] {
        says(&refusal(&body(stmts)), &["let (x, y) = f(…)", "a = x"]);
    }
    accepted(&body(
        "let mut a = 0 let mut b = 0 let (x, y) = split(n) a = x b = y return a + b",
    ));
}

#[test]
fn a_received_name_is_not_mutable() {
    for stmts in [
        "let (mut a, b) = split(n) return a",
        "let (a, mut b) = split(n) return a",
        "let mut (a, b) = split(n) return a",
    ] {
        says(&refusal(&body(stmts)), &["`mut`", "let mut x = a"]);
    }
    accepted(&body(
        "let (a, b) = split(n) let mut x = a x = x + b return x",
    ));
    says(
        &refusal(&body("let (a, b) = split(n) a = 1 return a")),
        &["'a'", "immutable"],
    );
}

#[test]
fn several_values_in_parentheses_are_not_a_value() {
    for stmts in [
        "let x = (n, n) return 1",
        "return one((n, n))",
        "if (n, n) { return 1 } return 2",
        "return 1 + (n, n)",
        "(n, n)",
        "return (n, n) + 1",
    ] {
        says(
            &refusal(&body(stmts)),
            &["not a value", "`return`", "`let`"],
        );
    }
    for stmts in [
        "let (a, b) = (n, n) return a",
        "let (a, b) = n return a",
        "let (a, b) = split(n) + 1 return a",
    ] {
        says(&refusal(&body(stmts)), &["let (a, b) = f(…)", "call"]);
    }
    says(
        &refusal(&body("let (a: i32, b: i32) = split(n) return a")),
        &["no type"],
    );
}

/// The list as other languages write it.
#[test]
fn a_list_without_its_parentheses_is_told_to_have_them() {
    for stmts in [
        "let goods, ship = split(n) return goods",
        "let goods, ship = try priced(n) return goods",
    ] {
        says(
            &refusal(&body(stmts)),
            &["in parentheses", "`let (goods, b) = f(…)`"],
        );
    }
    for ret in ["return n, n", "return n + 1, 2"] {
        says(
            &refusal(&format!(
                "{CALLEES}fn f(n: i32) -> (a: i32, b: i32) {{ {ret} }}"
            )),
            &["in parentheses", "`return (a, b)`"],
        );
    }
}

#[test]
fn a_return_must_match_the_declaration() {
    let two = |ret: &str| {
        refusal(&format!(
            "{CALLEES}fn f(n: i32) -> (a: i32, b: f64)! {{ {ret} }}"
        ))
    };
    says(&two("return n"), &["2 results", "return (a, b)"]);
    says(&two("return one(n)"), &["2 results", "return (a, b)"]);
    says(
        &two("return try one_checked(n)"),
        &["2 results", "return (a, b)"],
    );
    says(&two("return (n, 1.0, n)"), &["2 results", "(a, b)", "3"]);
    says(&two("return (n, n)"), &["result 2 ('b')", "f64", "i32"]);
    // Forwarding compares types as well as the count.
    says(&two("return split(n)"), &["result 2 ('b')", "f64", "i32"]);
    says(
        &two("return try priced(n)"),
        &["result 2 ('b')", "f64", "i32"],
    );
    says(&two("return priced(n)"), &["`try`", "return try priced(…)"]);
    let msg = refusal(&format!(
        "{CALLEES}fn f(n: i32) -> (a: i32, b: i32, c: i32) {{ return split(n) }}"
    ));
    says(&msg, &["'split' has 2 results", "3 results"]);

    // Several values from a function that declares one.
    says(
        &refusal("fn f(n: i32) -> i32 { return (n, n) }"),
        &["one result", "-> (name: i32, name: i32)"],
    );
    says(
        &refusal("export fn f(n: i32) -> i32 { return (n, n) }"),
        &["one result", "`out`"],
    );
    says(
        &refusal("export fn f(n: i32) -> [i32]! { result n return (n, n) }"),
        &["array", "no `return"],
    );
}

/// **Acceptance E** — §2.3.
#[test]
fn a_name_received_in_another_position_is_refused() {
    for (stmts, parts) in [
        (
            "let (ship, goods) = split(n) return ship",
            vec![
                "'ship' is result 2 of 'split' and is received as result 1",
                "(goods, ship)",
            ],
        ),
        (
            "let (_, goods) = try priced(n) return goods",
            vec!["'goods' is result 1 of 'priced' and is received as result 2"],
        ),
        (
            "let (fee, tax, pay) = quote(n) return fee",
            vec![
                "'fee' is result 2 of 'quote' and is received as result 1",
                "(the return value, fee, tax)",
            ],
        ),
        (
            "let (fee, n2) = try checked_quote(n) return fee",
            vec!["'fee' is result 2 of 'checked_quote' and is received as result 1"],
        ),
    ] {
        says(&refusal(&body(stmts)), &parts);
    }

    let returning = |ret: &str| {
        format!("{CALLEES}fn f(goods: i32, ship: i32) -> (goods: i32, ship: i32)! {{ {ret} }}")
    };
    says(
        &refusal(&returning("return (ship, goods)")),
        &[
            "'ship' is result 2 of 'f' and is returned as result 1",
            "(goods, ship)",
        ],
    );
    says(
        &refusal(&returning("return (1, goods)")),
        &["'goods' is result 1 of 'f' and is returned as result 2"],
    );
    for ret in [
        "return (goods, ship)",
        "return (ship, ship)",
        "return (goods + ship, goods - ship)",
        "let x = ship let y = goods return (x, y)",
        "return split(goods)",
        "return try priced(ship)",
    ] {
        // Only a bare name says which result the author meant, and `ship` is misplaced once.
        if ret == "return (ship, ship)" {
            says(&refusal(&returning(ret)), &["'ship' is result 2"]);
        } else {
            accepted(&returning(ret));
        }
    }

    // Forwarding: both declarations are compared.
    let forward = |names: &str, call: &str| {
        format!("{CALLEES}fn f(n: i32) -> ({names})! {{ return {call} }}")
    };
    says(
        &refusal(&forward("ship: i32, goods: i32", "split(n)")),
        &["'goods'", "result 1 of 'split'", "result 2 of 'f'"],
    );
    says(
        &refusal(&forward("ship: i32, other: i32", "try priced(n)")),
        &["'ship'", "result 2 of 'priced'", "result 1 of 'f'"],
    );
    says(
        &refusal(&forward("fee: i32, rest: i32", "try checked_quote(n)")),
        &["'fee'", "result 2 of 'checked_quote'", "result 1 of 'f'"],
    );
    accepted(&forward("total: i32, fee: i32", "try checked_quote(n)"));
    accepted(&forward("won: i32, fee: i32", "split(n)"));
    // The way to mean the other order.
    accepted(&format!(
        "{CALLEES}fn f(n: i32) -> (ship: i32, goods: i32) {{ let (a, b) = split(n) return (a, b) }}"
    ));
}

/// **Acceptance F**: whatever `let` refuses as a name, this refuses. Measured side by side, so
/// a rule added to one form and not the other shows here.
#[test]
fn a_received_name_obeys_every_rule_a_let_obeys() {
    let plain = "export fn f(n: i32) -> i32";
    let fallible = "export fn f(n: i32) -> i32!";
    let array_in = "export fn f(n: i32, xs: [i32]) -> i32";
    for (prologue, head, name) in [
        ("", plain, "match"),
        ("", plain, "ml_x"),
        ("", plain, "__x"),
        ("", plain, "Ok"),
        ("", plain, "n"),
        ("", fallible, "out_value"),
        ("", array_in, "xs_len"),
        ("const LIMIT = 3\n", plain, "LIMIT"),
        ("export const LIMIT = 3\n", plain, "LIMIT"),
    ] {
        let callee = "fn g(a: i32) -> (p: i32, q: i32) { return (a, a) }\n";
        let by_let = format!("{prologue}{callee}{head} {{ let {name} = 1 return 0 }}");
        refusal(&by_let);
        for names in [format!("({name}, b)"), format!("(b, {name})")] {
            let msg = refusal(&format!(
                "{prologue}{callee}{head} {{ let {names} = g(1) return 0 }}"
            ));
            assert!(msg.contains(name), "{name}: {msg}");
        }
    }
    // `result` in a function that returns an array.
    let array_out = |stmt: &str| {
        refusal(&format!(
            "fn g(a: i32) -> (p: i32, q: i32) {{ return (a, a) }}\n\
             export fn f(n: i32) -> [i32]! {{ {stmt} result n }}"
        ))
    };
    array_out("let result = 1");
    says(&array_out("let (result, b) = g(n)"), &["'result'"]);
    // Twice in one list.
    says(
        &refusal(&body("let (a, a) = split(n) return a")),
        &["'a' is already in scope"],
    );
}

#[test]
fn an_underscore_is_not_a_name() {
    says(
        &refusal(&body("let (_, ship) = split(n) return _")),
        &["`_`", "cannot be read"],
    );
    says(&refusal(&body("let _ = one(n) return n")), &["'_'"]);
    // What is received dies with its block, and a failed name is nowhere.
    says(
        &refusal(&body("if n > 0 { let (a, b) = split(n) } return a")),
        &["'a'"],
    );
}

/// **Acceptance G.** One statement at a time, so nothing else in the module can ask for the
/// same thing.
#[test]
fn recursion_through_the_new_statements_is_still_recursion() {
    for src in [
        "fn f(n: i32) -> (a: i32, b: i32) { let (x, y) = f(n) return (x, y) }",
        "fn f(n: i32) -> (a: i32, b: i32) { return f(n) }",
        "fn f(n: i32) -> (a: i32, b: i32)! { return try f(n) }",
        "fn g(n: i32) -> i32 { let (x, y) = f(n) return x }\n\
         fn f(n: i32) -> (a: i32, b: i32) { return (1, g(n)) }",
        "fn g(n: i32) -> i32 { let (x, y) = f(n) return x }\n\
         fn f(n: i32) -> (a: i32, b: i32) { let (x, y) = h(g(n)) return (x, y) }\n\
         fn h(n: i32) -> (a: i32, b: i32) { return (n, n) }",
        "export fn f(n: i32, out o: i32) -> i32 { let (x, y) = f(n) o = x return y }",
    ] {
        says(&refusal(src), &["recursion"]);
    }
}

#[test]
fn constants_are_folded_inside_the_new_statements() {
    let src = "const K = 41\n\
         fn g(a: i32) -> (p: i32, q: i32) { return (a, K) }\n\
         export fn f() -> i32 { let (_, q) = g(K) return q }";
    let rust = compile_to_rust(src).expect("compile");
    assert_eq!(rust.matches("41i32").count(), 2, "{rust}");
    // And a rule about a literal meets the constant (DP-K5).
    says(
        &refusal("const ZERO = 0\nfn g(a: i32) -> (p: i32, q: i32) { return (a, a / ZERO) }"),
        &["zero"],
    );
}

#[test]
fn the_all_paths_and_dead_code_rules_see_the_new_statements() {
    says(
        &refusal("fn f(n: i32) -> (a: i32, b: i32) { if n > 0 { return (n, n) } }"),
        &["may not return on all paths"],
    );
    for (ret, word) in [
        ("return (n, n)", "`return`"),
        ("return g(n)", "`return`"),
        ("return try h(n)", "`return try`"),
    ] {
        let msg = refusal(&format!(
            "fn g(n: i32) -> (a: i32, b: i32) {{ return (n, n) }}\n\
             fn h(n: i32) -> (a: i32, b: i32)! {{ return (n, n) }}\n\
             fn f(n: i32) -> (a: i32, b: i32)! {{ {ret} let x = 1 }}"
        ));
        says(&msg, &["unreachable statement", word]);
    }
    // After `result n`, a call that can fail is refused in this form too (SPEC-array-return).
    let after = |call: &str| {
        format!("{CALLEES}export fn f(n: i32) -> [i32]! {{ result 1 {call} result[0] = a }}")
    };
    says(
        &refusal(&after("let (a, b) = try priced(n)")),
        &["after `result <n>`"],
    );
    accepted(&after("let (a, b) = split(n)"));
}

/// Support code asked for only from inside `return (…)`, or from an argument.
#[test]
fn an_expression_brings_the_same_support_code_as_in_a_plain_return() {
    let helpers = |src: &str| -> Vec<String> {
        compile_to_rust(src)
            .unwrap_or_else(|e| panic!("{e}\n{src}"))
            .lines()
            // Neither a user function nor the export whose name carries the fingerprint.
            .filter(|l| l.contains("fn ml_") && !l.contains("fn ml_fn_"))
            .filter(|l| !l.contains("ml_iface_hash"))
            .map(str::to_string)
            .collect()
    };
    let ints = "fn whole(b: bool) -> i32 { if b { return 1 } return 0 }\n";
    for (expr, needs) in [
        ("floor(x) as i32", true),
        ("whole(s == \"a\")", true),
        ("whole(byte_slice(s, 0, 1) == \"a\")", true),
        ("byte_len(s)", true),
        ("n", false),
    ] {
        let plain = helpers(&format!(
            "{ints}fn g(s: string, x: f64, n: i32) -> i32! {{ return {expr} }}\n\
             export fn f(s: string, x: f64, n: i32) -> i32! {{ let a = try g(s, x, n) return a }}"
        ));
        let nothing = helpers("export fn f(n: i32) -> i32 { return n }");
        assert_eq!(plain != nothing, needs, "{expr}");
        for pair in [format!("(1, {expr})"), format!("({expr}, 1)")] {
            let several = helpers(&format!(
                "{ints}fn g(s: string, x: f64, n: i32) -> (a: i32, b: i32)! {{ return {pair} }}\n\
                 export fn f(s: string, x: f64, n: i32) -> i32! {{ let (a, _) = try g(s, x, n) return a }}"
            ));
            assert_eq!(several, plain, "return {pair}");
        }
        for stmt in [
            format!("let (a, _) = g({expr}) return a"),
            format!("let (a, _) = try h({expr}) return a"),
        ] {
            let as_argument = helpers(&format!(
                "{ints}fn g(k: i32) -> (a: i32, b: i32) {{ return (k, k) }}\n\
                 fn h(k: i32) -> (a: i32, b: i32)! {{ return (k, k) }}\n\
                 export fn f(s: string, x: f64, n: i32) -> i32! {{ {stmt} }}"
            ));
            assert_eq!(as_argument, plain, "{stmt}");
        }
    }
}

/// What a host is told a function can answer, when the only cause is a new statement.
#[test]
fn the_bindings_name_a_failure_that_comes_from_several_results() {
    /// Whether both bindings DECLARE `-2`, and `-3`. Their comments name `-2` either way.
    fn declared(src: &str) -> (bool, bool) {
        let ir = compile_to_ir(src).unwrap_or_else(|e| panic!("{e}\n{src}"));
        let (h, pas) = (emit_c_header(&ir, "m"), emit_delphi_unit(&ir, "m"));
        let both = |name: &str| {
            let (h, pas) = (
                h.contains(&format!("#define {name} (")),
                pas.contains(&format!("  {name} = ")),
            );
            assert_eq!(h, pas, "{name}: the header and the unit disagree\n{src}");
            h
        };
        (both("ML_ST_INDEX_OUT_OF_RANGE"), both("ML_ST_OVERFLOW"))
    }
    let host = "export fn f(n: i32, xs: [i32]) -> i32! { let (a, _) = try g(n, xs) return a }";
    let g = |ret: &str| {
        format!("fn g(n: i32, xs: [i32]) -> (a: i32, b: i32)! {{ return {ret} }}\n{host}")
    };
    assert_eq!(declared(&g("(n, 1)")), (false, false));
    assert_eq!(declared(&g("(1, xs[n])")), (true, false));
    assert_eq!(declared(&g("(1, n + 1)")), (false, true));

    // Through an infallible callee, received or forwarded, in either order of declaration.
    for call in [
        "let (a, b) = k(n) return (a, b)",
        "return k(n)",
        "let (a, b, c) = o(n) return (a, c)",
        "return p(n)",
    ] {
        let src = format!(
            "{host}\nfn g(n: i32, xs: [i32]) -> (a: i32, b: i32)! {{ {call} }}\n\
             fn k(n: i32) -> (a: i32, b: i32) {{ return (1, n * 2) }}\n\
             export fn o(n: i32, out b: i32, out c: i32) -> i32 {{ b = 1 c = n * 2 return 1 }}\n\
             export fn p(n: i32, out b: i32) -> i32 {{ b = n * 2 return 1 }}"
        );
        assert_eq!(declared(&src), (false, true), "{call}");
    }

    // A domain code two calls down is named above the export that can answer it.
    for (g, h) in [
        ("let (a, b) = try h(n) return (a, b)", "fail E_DEEP"),
        ("return try h(n)", "fail E_DEEP"),
    ] {
        let src = format!(
            "error E_DEEP = 7\n\
             fn h(n: i32) -> (a: i32, b: i32)! {{ if n > 0 {{ {h} }} return (n, 1) }}\n\
             fn g(n: i32, xs: [i32]) -> (a: i32, b: i32)! {{ {g} }}\n{host}"
        );
        let ir = compile_to_ir(&src).unwrap();
        let header = emit_c_header(&ir, "m");
        let at = header.find("mlx_f(").expect("the export");
        let above = header[..at].rfind("/* may fail with:").expect("the list");
        assert!(header[above..at].contains("E_DEEP"), "{header}");
    }
}

/// §2.6: nothing about the feature reaches a binding.
#[test]
fn a_helper_with_several_results_leaves_no_trace_in_the_bindings() {
    let with = "fn g(n: i32) -> (aa: i32, bb: i32) { return (n, 1) }\n\
                export fn f(n: i32) -> i32 { let (v, _) = g(n) return v }";
    let without = "export fn f(n: i32) -> i32 { return n }";
    let (a, b) = (
        compile_to_ir(with).unwrap(),
        compile_to_ir(without).unwrap(),
    );
    assert_eq!(emit_c_header(&a, "m"), emit_c_header(&b, "m"));
    assert_eq!(emit_delphi_unit(&a, "m"), emit_delphi_unit(&b, "m"));
}
