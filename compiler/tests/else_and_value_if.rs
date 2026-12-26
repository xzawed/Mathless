//! `else`, and an `if` that gives a value — what is refused, and what the analyses see
//! (`SPEC-else-min-max`, AD-1).
//!
//! The values are measured through a loaded module in
//! `hosts/rust-oracle/tests/else_and_value_if.rs`. A message that recommends a form is paired
//! with that form compiling.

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

const HELPERS: &str = "error BAD = 1\n\
     fn price(n: i32) -> i32! { if n < 0 { fail BAD } return n * 2 }\n\
     fn label(n: i32) -> string { return \"n\" + n as string }\n\
     fn made(n: i32) -> [i32]! { let ys = [0; n] return ys }\n\
     fn same(s: string) -> bool { return s == \"x\" }\n";

/// `f(a: i32, b: i32, x: f64, s: string, xs: [i32]) -> <ret>`, after [`HELPERS`].
fn body(ret: &str, stmts: &str) -> String {
    format!(
        "{HELPERS}export fn f(a: i32, b: i32, x: f64, s: string, xs: [i32]) -> {ret} {{ {stmts} }}"
    )
}

// ---- G. what is refused, and what to write instead ----

#[test]
fn a_value_if_needs_an_else() {
    for (ret, stmts) in [
        ("i32!", "let y = if a > 0 { 1 } return y"),
        ("i32!", "let mut y = 0 y = if a > 0 { 1 } return y"),
        ("i32!", "return a + if a > 0 { 1 }"),
        ("i32!", "return if a > 0 { 1 } else if b > 0 { 2 }"),
        ("string!", "return a as string + if a > 1 { \"s\" }"),
    ] {
        let msg = refusal(&body(ret, stmts));
        says(
            &msg,
            &["no value when its condition is false", "`else { … }`"],
        );
    }
    accepted(&body("i32!", "let y = if a > 0 { 1 } else { 0 } return y"));
    accepted(&body(
        "string!",
        "return a as string + if a > 1 { \"s\" } else { \"\" }",
    ));
}

#[test]
fn the_branches_of_a_value_if_have_one_type() {
    let msg = refusal(&body("i32!", "return if a > 0 { 1 } else { a > 1 }"));
    says(&msg, &["i32", "bool", "one type"]);
    let msg = refusal(&body("string!", "return if a > 0 { \"x\" } else { a }"));
    says(&msg, &["string", "i32", "one type"]);
    // The fix for two numbers is one word, on the branch that is an i32.
    for stmts in [
        "let y = if a > 0 { x } else { 0 } return a",
        "let y = if a > 0 { 0 } else { x } return a",
        "let y = if a > 0 { x } else if a < 0 { x } else { 0 } return a",
    ] {
        let msg = refusal(&body("i32!", stmts));
        says(&msg, &["i32", "f64", "`as f64`"]);
    }
    accepted(&body(
        "i32!",
        "let y = if a > 0 { x } else { a as f64 } return a",
    ));
    // The value is of that type and no other.
    let msg = refusal(&body("i32!", "return if a > 0 { x } else { 1.0 }"));
    says(&msg, &["i32", "f64"]);
    let msg = refusal(&body("i32!", "return if a { 1 } else { 2 }"));
    says(&msg, &["condition", "bool", "i32"]);
}

#[test]
fn a_branch_of_a_value_if_is_one_expression() {
    for stmts in [
        "return if a > 0 { let y = 1 y } else { 2 }",
        "return if a > 0 { 1 } else { let y = 1 y }",
        "return if a > 0 { return 1 } else { 2 }",
        "return if a > 0 { fail BAD } else { 2 }",
        "return if a > 0 { while a > 0 { } } else { 2 }",
        "return if a > 0 { for i in 0..a { } } else { 2 }",
        "let mut y = 0 y = if a > 0 { y = 1 } else { 2 } return y",
        "return if a > 0 { 1 2 } else { 2 }",
        "return if a > 0 { a b } else { 2 }",
        "return if a > 0 { } else { 2 }",
        "return if a > 0 { 1 } else { }",
    ] {
        let msg = refusal(&body("i32!", stmts));
        says(&msg, &["one expression", "`else` statement"]);
    }
    accepted(&body(
        "i32!",
        "let mut y = 0 if a > 0 { let z = 1 y = z } else { y = 2 } return y",
    ));
}

#[test]
fn what_a_branch_cannot_hold_belongs_in_an_else_statement() {
    let cases = [
        (
            "i32!",
            "return if a > 0 { try price(a) } else { 0 }",
            "`try`",
        ),
        (
            "i32!",
            "let y = if a > 0 { 0 } else { try price(a) } return y",
            "`try`",
        ),
        (
            "i32!",
            "let ys = if a > 0 { xs } else { xs } return a",
            "an array",
        ),
        (
            "i32!",
            "let ys = if a > 0 { [0; 3] } else { xs } return a",
            "an array",
        ),
        ("[i32]!", "return if a > 0 { xs } else { xs }", "an array"),
        (
            "string!",
            "return if a > 0 { s + \"x\" } else { s }",
            "built",
        ),
        (
            "string!",
            "return if a > 0 { s } else { a as string }",
            "built",
        ),
        (
            "string!",
            "return if a > 0 { byte_slice(s, 0, 1) } else { s }",
            "built",
        ),
        (
            "string!",
            "return if a > 0 { fixed(x, 2) } else { s }",
            "built",
        ),
        (
            "string!",
            "return if a > 0 { grouped(x, 0) } else { s }",
            "built",
        ),
        (
            "string!",
            "return if a > 0 { label(a) } else { s }",
            "built",
        ),
        (
            "string!",
            "return s + if a > 0 { label(a) } else { s }",
            "built",
        ),
        (
            "string!",
            "return if a > 0 { s } else if b > 0 { s + s } else { s }",
            "built",
        ),
    ];
    for (ret, stmts, what) in cases {
        let msg = refusal(&body(ret, stmts));
        says(&msg, &[what, "`if c { … } else { … }`", "statement"]);
    }
    // The statement takes every one of them.
    accepted(&body(
        "i32!",
        "if a > 0 { return try price(a) } else { return 0 }",
    ));
    accepted(&body(
        "i32!",
        "let mut ys = [0; 3] if a > 0 { ys = try made(a) } else { ys = xs } return len(ys)",
    ));
    accepted(&body(
        "[i32]!",
        "if a > 0 { return xs } else { return try made(a) }",
    ));
    accepted(&body(
        "string!",
        "if a > 0 { return s + \"x\" } else if b > 0 { return label(a) } else { return a as string }",
    ));
    // `try` and built text stay out of the condition too, by the rules they always had.
    refusal(&body("i32!", "return if try price(a) > 0 { 1 } else { 0 }"));
    refusal(&body(
        "i32!",
        "return if label(a) == \"n1\" { 1 } else { 0 }",
    ));
}

#[test]
fn a_chosen_string_is_a_string_and_no_more() {
    // There is still no string local.
    let msg = refusal(&body(
        "i32!",
        "let day = if a > 0 { s } else { \"x\" } return a",
    ));
    says(&msg, &["string"]);
    // A literal the host's encoding could differ on is returned, and never compared or passed.
    for stmts in [
        "return if (if a > 0 { \"승인\" } else { \"x\" }) == s { \"y\" } else { \"n\" }",
        "if s == if a > 0 { \"x\" } else { \"승인\" } { return s } return \"n\"",
        "if same(if a > 0 { \"x\" } else { \"승인\" }) { return s } return \"n\"",
    ] {
        let msg = refusal(&body("string!", stmts));
        says(&msg, &["ASCII"]);
    }
    accepted(&body(
        "string!",
        "return if a > 0 { \"승인\" } else { \"거절\" }",
    ));
    // The condition is not what is returned.
    let msg = refusal(&body(
        "string!",
        "return if s == \"승인\" { \"y\" } else { \"n\" }",
    ));
    says(&msg, &["ASCII"]);
    // A string is still not an ordered thing.
    refusal(&body(
        "i32!",
        "return if (if a > 0 { s } else { \"x\" }) < s { 1 } else { 0 }",
    ));
}

#[test]
fn an_else_without_its_if_says_so() {
    for stmts in [
        "else { return 1 } return 0",
        "if a > 0 { return 1 } let y = 1 else { return y } return 0",
        "while a > 0 { return 1 } else { return 2 } return 0",
        "if a > 0 { return 1 } else { return 2 } else { return 3 }",
    ] {
        let msg = refusal(&body("i32!", stmts));
        says(&msg, &["`else`", "right after", "`if`"]);
    }
    // `else c {`, in the statement and in the value.
    for stmts in [
        "if a > 0 { return 1 } else a < 0 { return 2 } return 0",
        "return if a > 0 { 1 } else a < 0 { 2 } else { 0 }",
        "if a > 0 { return 1 } else return 2",
    ] {
        let msg = refusal(&body("i32!", stmts));
        says(&msg, &["`else if", "`else { … }`"]);
    }
    accepted(&body(
        "i32!",
        "if a > 0 { return 1 } else if a < 0 { return 2 } return 0",
    ));
}

#[test]
fn the_spellings_of_other_languages_are_answered() {
    for word in ["elif", "elsif", "elseif"] {
        for cond in ["a < 0", "(a < 0)"] {
            let msg = refusal(&body(
                "i32!",
                &format!("if a > 0 {{ return 1 }} {word} {cond} {{ return 2 }} return 0"),
            ));
            says(&msg, &[&format!("`{word}`"), "`else if"]);
            let msg = refusal(&body(
                "i32!",
                &format!("return if a > 0 {{ 1 }} {word} {cond} {{ 2 }} else {{ 0 }}"),
            ));
            says(&msg, &[&format!("`{word}`"), "`else if"]);
        }
        // They are ordinary names.
        accepted(&format!(
            "fn {word}(a: i32) -> i32 {{ return a }}\n\
             export fn f(a: i32) -> i32 {{ let {word} = {word}(a) return {word} }}"
        ));
    }
    let msg = refusal(&body("i32!", "return a > 0 ? 1 : 2"));
    says(&msg, &["`?`", "if c { a } else { b }"]);
    accepted(&body("i32!", "return if a > 0 { 1 } else { 2 }"));
}

#[test]
fn an_if_ends_a_function_only_when_every_branch_does() {
    let dead = refusal(&body(
        "i32!",
        "if a > 0 { return 1 } else { return 2 } return 3",
    ));
    says(&dead, &["unreachable", "`if`", "every branch"]);
    let dead = refusal(&body(
        "i32!",
        "if a > 0 { return 1 } else if a < 0 { fail BAD } else { return try price(a) } let y = 1 return y",
    ));
    says(&dead, &["unreachable", "`if`", "every branch"]);
    // Inside a branch as anywhere.
    let dead = refusal(&body(
        "i32!",
        "if a > 0 { return 1 return 2 } else { return 3 }",
    ));
    says(&dead, &["unreachable", "`return`"]);
    let dead = refusal(&body(
        "i32!",
        "if a > 0 { return 1 } else { return 2 return 3 }",
    ));
    says(&dead, &["unreachable", "`return`"]);

    for stmts in [
        "if a > 0 { return 1 } else { }",
        "if a > 0 { } else { return 1 }",
        "if a > 0 { return 1 } else if a < 0 { return 2 }",
        "if a > 0 { return 1 } else { if a < 0 { return 2 } }",
        "if a > 0 { return 1 } else { while true { return 2 } }",
    ] {
        let msg = refusal(&body("i32!", stmts));
        says(&msg, &["may not return on all paths"]);
    }
    for stmts in [
        "if a > 0 { return 1 } else { return 2 }",
        "if a > 0 { return 1 } else { } return 2",
        "if a > 0 { if b > 0 { return 1 } else { return 2 } } else if b > 0 { fail BAD } else { return try price(a) }",
    ] {
        accepted(&body("i32!", stmts));
    }
    // The body of a loop may never run.
    let msg = refusal(&body(
        "i32!",
        "while a > 0 { if b > 0 { return 1 } else { return 2 } }",
    ));
    says(&msg, &["may not return on all paths"]);
}

#[test]
fn an_out_parameter_is_assigned_when_every_branch_that_goes_on_assigns_it() {
    let f = |stmts: &str| {
        format!("error BAD = 1\nexport fn f(a: i32, out o: i32, out p: i32) -> i32! {{ {stmts} }}")
    };
    for stmts in [
        "p = 0 if a > 0 { o = 1 } else { o = 2 } return a",
        "p = 0 if a > 0 { o = 1 } else if a < 0 { o = 2 } else { o = 3 } return a",
        "p = 0 if a > 0 { o = 1 } else { fail BAD } return a",
        "p = 0 if a > 0 { fail BAD } else if a == 0 { o = 1 return 1 } else { o = 3 } return a",
        "if a > 0 { o = 1 p = 1 } else { o = 2 p = 2 } return a",
        "if a > 0 { o = 1 } else { o = 2 } if a > 1 { p = 1 } else { p = 2 } return a",
        "p = 0 if a > 0 { if a > 1 { o = 1 } else { o = 2 } } else { o = 3 } return a",
        "if a > 0 { o = 1 p = 1 return a } else { o = 2 p = 2 return a }",
    ] {
        accepted(&f(stmts));
    }
    for (stmts, missing) in [
        ("p = 0 if a > 0 { o = 1 } return a", "o"),
        ("p = 0 if a > 0 { o = 1 } else { } return a", "o"),
        ("p = 0 if a > 0 { } else { o = 1 } return a", "o"),
        (
            "p = 0 if a > 0 { o = 1 } else if a < 0 { o = 2 } return a",
            "o",
        ),
        ("if a > 0 { o = 1 } else { p = 2 } return a", "o"),
        (
            "o = 0 if a > 0 { p = 1 } else { while a > 0 { p = 2 } } return a",
            "p",
        ),
        // What a branch returns with is its own question.
        ("p = 0 if a > 0 { return 1 } else { o = 2 } return a", "o"),
        ("p = 0 if a > 0 { o = 1 } else { return 1 } return a", "o"),
        // A name assigned only where the function leaves does not reach the end.
        ("p = 0 if a > 0 { o = 1 return 1 } else { } return a", "o"),
    ] {
        let msg = refusal(&f(stmts));
        says(&msg, &[&format!("'{missing}'"), "out"]);
    }
}

#[test]
fn a_branch_is_a_block_like_the_body_of_an_if() {
    // Its names end with it, and two branches do not see each other's.
    refusal(&body(
        "i32!",
        "if a > 0 { let y = 1 } else { return y } return a",
    ));
    refusal(&body("i32!", "if a > 0 { } else { let y = 1 } return y"));
    accepted(&body(
        "i32!",
        "if a > 0 { let y = 1 return y } else { let y = 2 return y }",
    ));
    refusal(&body(
        "i32!",
        "let y = 1 if a > 0 { } else { y = 2 } return y",
    ));
    // The length of a returned array is declared on every path.
    let msg = refusal(&body(
        "[i32]!",
        "if a > 0 { result 1 } else { result 2 } result[0] = 1",
    ));
    says(&msg, &["result"]);
    let msg = refusal(&body(
        "[i32]!",
        "result 1 if a > 0 { result[0] = 1 } else { return xs }",
    ));
    says(&msg, &["return"]);
    let msg = refusal(&body(
        "[i32]!",
        "result 1 if a > 0 { result[0] = 1 } else { fail BAD }",
    ));
    says(&msg, &["fail"]);
    accepted(&body(
        "[i32]!",
        "result 1 if a > 0 { result[0] = 1 } else { result[0] = 2 }",
    ));
    // Each of these stands only in the `else`, where a walk over the first block alone would
    // miss it, and the module would then write into the host's buffer before asking its size.
    for (stmts, parts) in [
        (
            "result 1 if a > 0 { result[0] = 1 } else { result 2 }",
            ["`result <n>`", "top level"],
        ),
        (
            "if a > 0 { let q = 1 } else { result[0] = 1 } result 1",
            ["`result[i] = …`", "before `result <n>`"],
        ),
        (
            "if a > 0 { fail BAD } else { result[0] = 1 }",
            ["`result <n>`", "never declares its length"],
        ),
        (
            "if a > 0 { let q = 1 } else { let mut result = [0; 2] result[0] = 1 } return xs",
            ["local 'result'", "taken"],
        ),
    ] {
        says(&refusal(&body("[i32]!", stmts)), &parts);
    }
    // `else` is a keyword.
    let msg = refusal("export fn f(else: i32) -> i32 { return 1 }");
    says(&msg, &["`else`", "keyword"]);
}

#[test]
fn a_long_chain_says_that_it_is_the_chain() {
    let chain = |links: usize| {
        let each: String = (0..links)
            .map(|n| format!(" else if a == {n} {{ return {n} }}"))
            .collect();
        body(
            "i32!",
            &format!("if a < 0 {{ return 0 }}{each} else {{ return 1 }}"),
        )
    };
    accepted(&chain(50));
    let msg = refusal(&chain(70));
    says(&msg, &["`else if`", "64"]);
    let value = |links: usize| {
        let each: String = (0..links)
            .map(|n| format!(" else if a == {n} {{ {n} }}"))
            .collect();
        body(
            "i32!",
            &format!("return if a < 0 {{ 0 }}{each} else {{ 1 }}"),
        )
    };
    accepted(&value(50));
    let msg = refusal(&value(70));
    says(&msg, &["`else if`", "64"]);
    // And far past the limit it is still a message.
    says(&refusal(&chain(20_000)), &["`else if`"]);
    says(&refusal(&value(20_000)), &["`else if`"]);
}

/// The parser looks for a comma of the list itself before it reads any of the values. The braces
/// of a value `if` are inside the list, and what is in them belongs to it.
#[test]
fn a_value_if_is_one_of_several_results() {
    let pair = |values: &str| {
        format!(
            "fn two(a: i32, b: i32) -> (x: i32, y: i32) {{ return {values} }}\n\
             export fn f(a: i32, b: i32) -> i32 {{ let (x, y) = two(a, b) return x - y }}"
        )
    };
    accepted(&pair("(if a > b { a } else { b }, b)"));
    accepted(&pair("(a, if a > b { a } else { b })"));
    accepted(&pair(
        "(if a > b { (a) } else if a < 0 { 0 } else { b }, if a > b { b } else { a })",
    ));
    // One value in parentheses is still one value.
    accepted("export fn f(a: i32) -> i32 { return (if a > 0 { a } else { 0 }) }");
    // Inside a branch, two values are what they are anywhere else.
    let msg = refusal("export fn f(a: i32) -> i32 { return (if a > 0 { (a, 1) } else { 0 }) }");
    says(&msg, &["`(a, b)` is not a value"]);
    // Without a value `if` a list ends at a brace, as it always did.
    let msg = refusal("export fn f(a: i32) -> i32 { while (a, 1 { } return a }");
    says(&msg, &["`(a, b)` is not a value"]);
}

// ---- H. what the walks see ----

/// `(what stands in the branch, what the compiler says about it anywhere)`
#[test]
fn a_refusal_reaches_into_every_branch() {
    for (stmts, needle) in [
        ("if a > 0 { return 1 } else { return a / 0 }", "zero"),
        ("return if a > 0 { a % 0 } else { 1 }", "zero"),
        ("return if a > 0 { 1 } else { a / 0 }", "zero"),
        ("return if a / 0 > 0 { 1 } else { 2 }", "zero"),
        ("return if a > 0 { xs[-1] } else { 2 }", "negative"),
        ("return if a > 0 { 1 } else { nope }", "nope"),
        ("return if a > 0 { 1 } else { nope(1) }", "nope"),
        ("if a > 0 { return 1 } else { fail NOPE }", "NOPE"),
        ("return if a > 0 { 1 } else { price(a) }", "try"),
    ] {
        let msg = refusal(&body("i32!", stmts));
        says(&msg, &[needle]);
    }
    // A constant is folded in each place.
    accepted(&format!(
        "const K = 3\n{}",
        body("i32!", "return if a > K { K } else { K + a }")
    ));
    accepted(&format!(
        "const K = 3\n{}",
        body("i32!", "if a > 0 { return 1 } else { return K }")
    ));
    // Recursion, through an `else` and through each part of a value.
    for body in [
        "if n > 0 { return 1 } else { return g(n) }",
        "return if n > 0 { g(n) } else { 1 }",
        "return if n > 0 { 1 } else { g(n) }",
        "return if g(n) > 0 { 1 } else { 2 }",
    ] {
        let msg = refusal(&format!(
            "fn g(n: i32) -> i32 {{ return f(n) }}\nexport fn f(n: i32) -> i32 {{ {body} }}"
        ));
        says(&msg, &["recurs"]);
    }
    // Reading an array needs a function that can fail, and so does cutting a string.
    for stmts in [
        "return if a > 0 { xs[0] } else { 1 }",
        "return if a > 0 { 1 } else { xs[0] }",
        "return if xs[0] > 0 { 1 } else { 2 }",
        "if a > 0 { return 1 } else { return xs[0] }",
        "return if a > 0 { 1 } else if byte_slice(s, 0, 1) == \"x\" { 2 } else { 3 }",
    ] {
        let msg = refusal(&body("i32", stmts));
        says(&msg, &["-> i32!"]);
    }
}

/// The reserved statuses are named in the header exactly when a function can answer them.
#[test]
fn the_header_names_what_only_a_branch_can_answer() {
    let seen = |stmts: &str| {
        let ir = compile_to_ir(&format!(
            "export fn f(a: i32, b: i32, xs: [i32]) -> i32! {{ {stmts} }}"
        ))
        .unwrap_or_else(|e| panic!("{e}\n{stmts}"));
        let (h, pas) = (emit_c_header(&ir, "m"), emit_delphi_unit(&ir, "m"));
        let of = |name: &str| {
            // The definition: the unit's prose about an array names the status in any case.
            let c = h.contains(&format!("#define {name} "));
            let p = pas.contains(&format!("  {name} = "));
            assert_eq!(c, p, "{name}: {stmts}");
            c
        };
        (of("ML_ST_OVERFLOW"), of("ML_ST_INDEX_OUT_OF_RANGE"))
    };
    for (stmts, overflow, range) in [
        ("return if a > 0 { a } else { b }", false, false),
        ("if a > 0 { return a } else { return b }", false, false),
        ("return if a > 0 { a } else { b + 1 }", true, false),
        ("return if a > 0 { a + 1 } else { b }", true, false),
        ("if a > 0 { return a } else { return b + 1 }", true, false),
        ("return if a > 0 { a } else { xs[0] }", false, true),
        ("return if xs[0] > 0 { a } else { b }", false, true),
        ("if a > 0 { return a } else { return xs[0] }", false, true),
    ] {
        assert_eq!(seen(stmts), (overflow, range), "{stmts}");
    }
}

/// The codes a function can fail with stand above its declaration, and one of these is raised,
/// and the other received, only in an `else`.
#[test]
fn the_header_lists_a_failure_of_an_else() {
    let ir = compile_to_ir(
        "error OWN = 1\nerror HANDED = 2\n\
         fn g(n: i32) -> i32! { if n > 0 { return n } else { fail HANDED } }\n\
         export fn f(n: i32) -> i32! {\n\
           if n > 9 { return 1 } else if n > 5 { fail OWN } else { return try g(n) }\n\
         }",
    )
    .expect("compiles");
    let h = emit_c_header(&ir, "m");
    let list = h
        .lines()
        .find(|l| l.contains("may fail with"))
        .expect("the list");
    says(list, &["OWN", "HANDED"]);
}

// ---- J. a module that does not use them ----

/// `if` alone is emitted as it always was: no `else`, nothing added.
#[test]
fn an_if_without_else_is_emitted_without_one() {
    let rust = compile_to_rust("export fn f(a: i32) -> i32 { if a > 0 { return 1 } return 0 }")
        .expect("compiles");
    assert!(!rust.contains("} else {\n"), "{rust}");
}
