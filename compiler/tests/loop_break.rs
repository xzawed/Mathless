//! `break` — what is refused, and what to write instead (`SPEC-break`).
//!
//! The values are measured through a loaded module in `hosts/rust-oracle/tests/loop_break.rs`. A
//! message that recommends a form is paired with that form compiling.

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

/// `f(a: i32, xs: [i32]) -> i32!`, ending in `return a`.
fn body(stmts: &str) -> String {
    format!("export fn f(a: i32, xs: [i32]) -> i32! {{\n{stmts}\nreturn a }}")
}

// ---- E. where it stands ----

#[test]
fn a_break_needs_a_loop_around_it() {
    for stmts in [
        "break",
        "if a > 1 { break }",
        "if a > 1 { a2() } else { break }",
        // The loop is over, or has not begun.
        "while a > 1 { return 1 } break",
        "for i in 0..a { let b = i } if a > 1 { break }",
        "if a > 1 { break } while a > 1 { break }",
    ] {
        let msg = refusal(&body(stmts));
        says(&msg, &["`break` ends a loop", "none around", "`return`"]);
    }
    // A loop in one function is not around the next one.
    let msg = refusal(
        "fn g(a: i32) -> i32 { while a > 1 { break } return a }\n\
         export fn f(a: i32) -> i32 { break return a }",
    );
    says(&msg, &["2:", "none around"]);
    accepted(&body("if a > 1 { return 1 }"));
}

#[test]
fn a_break_stands_in_every_branch_of_every_loop() {
    for stmts in [
        "while true { break }",
        "for i in 0..a { break }",
        "while a > 1 { if xs[0] > a { break } }",
        "for i in 0..a { if xs[i] > 1 { let b = 2 } else { break } }",
        "for i in 0..a { if xs[i] > 1 { let b = 2 } else if a > 3 { break } else { let c = 1 } }",
        "for i in 0..a { while true { break } if i > 2 { break } }",
        "while a > 1 { for i in 0..a { let b = i } break }",
    ] {
        accepted(&body(stmts));
    }
}

#[test]
fn nothing_follows_a_break() {
    for (after, stmts) in [
        ("a number", "for i in 0..a { break 2 }"),
        ("a label", "for i in 0..a { for j in 0..a { break outer } }"),
        ("a statement", "for i in 0..a { break let b = i }"),
        (
            "an assignment",
            "let mut t = 0 while t < a { break\n t = 1 }",
        ),
        ("a second one", "while true { break break }"),
        ("a value", "for i in 0..a { break (i) }"),
        ("a `return`", "for i in 0..a { break return i }"),
    ] {
        let msg = refusal(&body(stmts));
        says(
            &msg,
            &[
                "last statement of its block",
                "number",
                "innermost loop",
                "function",
                "`return`",
            ],
        );
        assert!(!msg.contains("unreachable"), "{after}: {msg}");
    }
    says(
        &refusal(&body("while true { break; }")),
        &["`;` has no place here"],
    );
    says(
        &refusal("export fn f(a: i32) -> i32 { while true { break"),
        &["unexpected end of input"],
    );
    // What the message recommends for leaving several loops.
    accepted(
        "fn find(xs: [i32], v: i32) -> i32! {\n\
           for i in 0..len(xs) { for j in 0..len(xs) { if xs[i] + xs[j] == v { return i } } }\n\
           return -1\n\
         }\n\
         export fn f(xs: [i32], v: i32) -> i32! { return try find(xs, v) }",
    );
}

#[test]
fn a_break_is_no_value() {
    for stmts in [
        "for i in 0..a { let b = if i > 2 { break } else { 1 } }",
        "for i in 0..a { let b = if i > 2 { 1 } else { break } }",
        "for i in 0..a { let b = if i > 2 { 1 } else if i > 1 { break } else { 2 } }",
    ] {
        says(
            &refusal(&body(stmts)),
            &["`break` is a statement", "one expression", "`else`"],
        );
    }
    accepted(&body(
        "let mut b = 0 for i in 0..a { if i > 2 { break } else { b = 1 } }",
    ));
}

#[test]
fn continue_is_told_what_to_write() {
    for stmts in [
        "for i in 0..a { if xs[i] < 0 { continue } }",
        "while a > 1 { continue }",
        "continue",
    ] {
        says(
            &refusal(&body(stmts)),
            &[
                "`continue`",
                "not in Mathless",
                "rest of the loop body",
                "`if`",
            ],
        );
    }
    accepted(&body(
        "let mut t = 0 for i in 0..len(xs) { if !(xs[i] < 0) { t = t + xs[i] } }",
    ));
}

/// §2.4: every source that compiled keeps its meaning. It is no keyword.
#[test]
fn the_word_stays_a_function_name_and_no_local() {
    accepted(
        "fn break(a: i32) -> i32 { return a + 1 }\n\
         export fn f(a: i32) -> i32 { let b = break(a) return break(b) }",
    );
    accepted(
        "const break = 7\nexport fn f(a: i32) -> i32 { return if a > 1 { break } else { 0 } }",
    );
    accepted("error break = 3\nexport fn f(a: i32) -> i32! { fail break }");
    for src in [
        "export fn f(a: i32) -> i32 { let break = 1 return a }",
        "export fn f(break: i32) -> i32 { return 1 }",
        "export fn f(a: i32) -> i32 { for break in 0..a { let b = 1 } return a }",
    ] {
        says(&refusal(src), &["'break' is a reserved word"]);
    }
}

// ---- D. what follows a loop or an `if` with one ----

#[test]
fn what_follows_branches_that_all_leave_is_dead() {
    for stmts in [
        "for i in 0..a { if i > 1 { break } else { return i } let b = 1 }",
        "for i in 0..a { if i > 1 { break } else if i > 0 { fail E } else { break } let b = 1 }",
        "while true { if a > 1 { break } else { break } let b = 1 }",
    ] {
        let msg = refusal(&format!("error E = 1\n{}", body(stmts)));
        says(&msg, &["unreachable statement after an `if`"]);
        // A `break` leaves the loop and not the function.
        assert!(!msg.contains("the function"), "{msg}");
    }
    accepted(&body(
        "for i in 0..a { if i > 1 { break } else { let c = 1 } let b = 1 }",
    ));
}

/// `SPEC-while` DP-W2: with a `break` or without one, a loop ends no function.
#[test]
fn a_loop_does_not_end_a_function() {
    for loops in [
        "while true { break }",
        "while true { if a > 1 { break } else { return 1 } }",
        "for i in 0..a { if a > 1 { break } else { return 1 } }",
        "while true { return 1 }",
    ] {
        says(
            &refusal(&format!("export fn f(a: i32) -> i32 {{ {loops} }}")),
            &["may not return on all paths"],
        );
        accepted(&format!(
            "export fn f(a: i32) -> i32 {{ {loops} return a }}"
        ));
    }
}

/// A branch that breaks is not asked whether every `out` is assigned, and has no say in what
/// holds after its `if`. What a loop assigned still does not count after the loop.
#[test]
fn an_out_is_judged_by_the_paths_that_go_on() {
    let f = |stmts: &str| {
        format!("export fn f(a: i32, xs: [i32], out t: i32) -> i32! {{ {stmts} return a }}")
    };
    accepted(&f(
        "for i in 0..a { if xs[i] > 0 { t = 1 } else { break } if i > 5 { return 1 } } t = 0",
    ));
    accepted(&f(
        "while true { if a > 0 { break } else { t = 1 } return 1 } t = 0",
    ));
    accepted(&f("t = 0 while true { break }"));
    for stmts in [
        // After the loop: the first pass may break before it assigns.
        "for i in 0..a { if xs[i] > 0 { t = 1 } else { break } }",
        "while true { t = 1 break }",
        // The branch that goes on did not assign it.
        "for i in 0..a { if xs[i] > 0 { t = 1 break } if i > 5 { return 1 } } t = 0",
    ] {
        says(
            &refusal(&f(stmts)),
            &["`out` parameter 't' is not assigned"],
        );
    }
}
