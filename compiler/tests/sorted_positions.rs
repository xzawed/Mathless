//! `positions_desc(xs, …)` and `positions_asc(xs, …)` — what is refused, what the analyses see
//! and what a module carries for them (`SPEC-sorted-positions`).
//!
//! The order, the statuses and the time are measured through a loaded module in
//! `hosts/rust-oracle/tests/sorted_positions.rs`, and the memory in `module_lists.rs`. A message
//! that recommends a form is paired with that form compiling.

use mlc::header::{emit_c_header, emit_delphi_unit};
use mlc::{compile_to_ir, compile_to_rust, parse};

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

/// `f(points: [i32], rates: [f64], late: [bool], s: string, n: i32) -> [i32]!`
fn body(stmts: &str) -> String {
    format!(
        "error BAD = 1\n\
         fn sum(xs: [i32]) -> i32! {{\n\
           let mut t = 0 for i in 0..len(xs) {{ t = t + xs[i] }} return t\n\
         }}\n\
         fn both(xs: [i32]) -> (order: [i32], count: i32)! {{\n\
           return (positions_desc(xs), len(xs))\n\
         }}\n\
         export fn f(points: [i32], rates: [f64], late: [bool], s: string, n: i32) -> [i32]! {{\n\
           {stmts}\n\
         }}"
    )
}

#[test]
fn positions_stand_where_a_part_does() {
    for call in [
        "positions_desc(points)",
        "positions_asc(points)",
        "positions_desc(rates)",
        "positions_asc(points, rates)",
        "positions_desc(rates, points, rates)",
        "positions_asc(points, points)",
    ] {
        for stmts in [
            format!("return {call}"),
            format!("let order = {call} return order"),
            format!("let mut order = {call} push(order, 1) order[0] = 2 return order"),
            format!("let mut order = [0; 0] order = {call} return order"),
            format!("let order = {call} return order[0..min(n, len(order))]"),
            format!("if n > 1 {{ return {call} }} else {{ return points }}"),
            format!("while n > 0 {{ let order = {call} return order }} return points"),
        ] {
            accepted(&body(&stmts));
        }
    }
    // Lists as well as parameters, and the name that is assigned.
    for stmts in [
        "let ys = points return positions_desc(ys)",
        "let mut ys = points ys = positions_asc(ys) return ys",
        "let mut rs = [0.5; 0] push(rs, rates[0]) return positions_asc(rs, points)",
        "let (order, count) = try both(points) return positions_asc(order)",
        // A name is a name.
        "let positions_desc = points return positions_desc(positions_desc)",
    ] {
        accepted(&body(stmts));
    }
    // After `result n`, where making a list is allowed too.
    accepted(
        "export fn g(xs: [i32]) -> [i32]! {\n\
           result len(xs) let order = positions_asc(xs)\n\
           for i in 0..len(xs) { result[i] = xs[order[i]] }\n\
         }",
    );
}

#[test]
fn what_is_refused_says_what_to_write() {
    let alone = &["is a list of its own", "`let xs =`", "name first"][..];
    for (stmts, want) in [
        // Not a value inside another.
        (
            "let t = try sum(positions_desc(points)) return points",
            alone,
        ),
        ("let n2 = len(positions_asc(points)) return points", alone),
        (
            "return positions_desc(positions_desc(points))",
            &["the name of", "name first"],
        ),
        (
            "let mut ys = points ys[0] = positions_desc(points) return ys",
            alone,
        ),
        (
            "let mut ys = points push(ys, positions_desc(points)) return ys",
            alone,
        ),
        (
            "let b = positions_desc(points) == points return points",
            alone,
        ),
        (
            "let ys = if n > 1 { positions_desc(points) } else { points } return points",
            &["a branch of an `if`", "an array"],
        ),
        // It is no function of the file.
        ("return try positions_desc(points)", &["Drop the `try`"]),
        (
            "let o = try positions_asc(points) return o",
            &["Drop the `try`"],
        ),
        (
            "try positions_asc(points) return points",
            &["changes no list", "`let order = positions_asc(…)`"],
        ),
        // Nor does it change the list.
        (
            "let mut ys = points positions_desc(ys) return ys",
            &["changes no list", "`let order = positions_desc(…)`"],
        ),
        (
            "let (a, b) = positions_asc(points) return a",
            &["has one result", "`let a = positions_asc(…)`"],
        ),
        // What it takes.
        ("return positions_desc()", &["at least one"]),
        (
            "return positions_desc(late)",
            &["'late' is [bool]", "[i32] or [f64]"],
        ),
        ("return positions_desc(points, late)", &["'late' is [bool]"]),
        (
            "return positions_desc(n)",
            &["'n' is i32", "[i32] or [f64]"],
        ),
        (
            "return positions_desc(s)",
            &["'s' is string", "[i32] or [f64]"],
        ),
        ("return positions_desc(nope)", &["unknown name 'nope'"]),
        (
            "return positions_asc(points[0..n])",
            &["the name of", "name first"],
        ),
        (
            "return positions_asc([0; 3])",
            &["the name of", "name first"],
        ),
        ("return positions_asc(points[0])", &["the name of"]),
        ("return positions_asc(3)", &["the name of"]),
        // Another language's words.
        (
            "return sort(points)",
            &[
                "positions_asc(xs)`",
                "positions_desc(xs)`",
                "`xs[order[i]]`",
            ],
        ),
        (
            "return sorted(points)",
            &["positions_asc(xs)`", "`xs[order[i]]`"],
        ),
        (
            "let mut ys = points sort(ys) return ys",
            &["positions_asc(xs)`"],
        ),
        ("return try sort(points)", &["positions_asc(xs)`"]),
    ] {
        says(&refusal(&body(stmts)), want);
    }
    // The list of every built-in has them.
    says(
        &refusal(&body("return order_by(points)")),
        &["`positions_desc`", "`positions_asc`"],
    );
    // It gives positions, whatever it orders.
    says(
        &refusal("export fn f(xs: [f64]) -> [f64]! { return positions_desc(xs) }"),
        &["[f64]", "[i32]"],
    );
    says(
        &refusal("export fn f(xs: [i32]) -> i32! { return positions_desc(xs) }"),
        &["i32", "[i32]"],
    );
    says(
        &refusal("fn check(xs: [i32])! { return positions_desc(xs) }"),
        &["'check'"],
    );
    says(
        &refusal("export fn f(n: i32) -> [i32]! { result n return positions_desc(result) }"),
        &["`result"],
    );
}

/// What those messages say to write.
#[test]
fn the_recommended_forms_compile() {
    for stmts in [
        "let order = positions_desc(points) let t = try sum(order) return points",
        "let ys = points[0..n] return positions_asc(ys)",
        "let order = positions_asc(points) let mut xs = points\n\
         for i in 0..len(xs) { xs[i] = points[order[i]] } return xs",
    ] {
        accepted(&body(stmts));
    }
}

/// A method that another language has, and only that word.
#[test]
fn a_sort_after_a_dot_is_answered() {
    let msg = |e: &str| match parse(&body(&format!("let mut ys = points ys.{e} return ys"))) {
        Ok(_) => panic!("{e} must be refused"),
        Err(e) => e.to_string(),
    };
    for e in ["sort()", "sorted()", "sort(1)", "sort"] {
        says(
            &msg(e),
            &["no methods", "positions_asc(xs)`", "`xs[order[i]]`"],
        );
    }
    for e in ["sort_key", "sorts", "tier"] {
        says(&msg(e), &["field access"]);
    }
}

/// Taking the first few straight from the call is what someone who wants the best three writes.
#[test]
fn an_index_after_a_call_asks_for_a_name() {
    let msg = |stmts: &str| match parse(&body(stmts)) {
        Ok(_) => panic!("{stmts} must be refused"),
        Err(e) => e.to_string(),
    };
    for stmts in [
        "return positions_desc(points)[0..n]",
        "let best = positions_desc(points)[0] return points",
        "let best = (points)[0] return points",
        "return points[0..n][0..1]",
    ] {
        says(&msg(stmts), &["only a name", "`let xs = …`", "`xs[…]`"]);
    }
    // One that follows anything else is no index.
    says(&msg("let a = 1 [2] return points"), &["expected statement"]);
    accepted(&body("let xs = positions_desc(points) return xs[0..n]"));
}

#[test]
fn a_function_that_orders_needs_the_mark() {
    says(
        &refusal("export fn f(xs: [i32]) -> i32 { let order = positions_desc(xs) return 0 }"),
        &["'f'", "'order'", "`-> i32!`"],
    );
    says(
        &refusal("fn f(xs: [i32]) -> [i32] { return positions_desc(xs) }"),
        &["'f'", "`-> [i32]!`"],
    );
    says(
        &refusal("fn f(xs: [i32], ys: [i32]) -> [i32] { return positions_desc(xs, ys) }"),
        &["'f'", "`-> [i32]!`"],
    );
}

/// `return positions_desc(xs)` ends a function as `return xs` does.
#[test]
fn returned_positions_are_a_return() {
    says(
        &refusal(&body("return positions_desc(points) fail BAD")),
        &["unreachable"],
    );
    says(
        &refusal(&body("if n > 1 { return positions_desc(points) }")),
        &["not on every path"],
    );
    says(
        &refusal(
            "export fn f(xs: [i32], out k: i32) -> [i32]! {\n\
               if len(xs) > 3 { return positions_desc(xs) } k = 1 return xs\n\
             }",
        ),
        &["'k'", "not assigned"],
    );
}

/// The module's own function is the one that is called, as with `min` and `push`.
#[test]
fn a_module_with_its_own_function_keeps_it() {
    let own = "fn positions_desc(a: i32) -> i32 { return a - 1 }";
    let src = |stmts: &str| format!("{own}\nexport fn f(xs: [i32], n: i32) -> i32! {{ {stmts} }}");
    accepted(&src("return positions_desc(n) + positions_desc(3)"));
    says(
        &refusal(&src("let o = positions_desc(xs) return 0")),
        &["'positions_desc' argument 1 expects i32"],
    );
    // The other one is not theirs.
    accepted(&src(
        "let o = positions_asc(xs) return positions_desc(o[0])",
    ));
    accepted(
        "fn sort(xs: [i32]) -> [i32]! { return positions_asc(xs) }\n\
         export fn f(xs: [i32]) -> [i32]! { return try sort(xs) }",
    );
}

/// A status is declared where it can be answered: `-2` needs two lists.
#[test]
fn only_several_lists_can_differ_in_length() {
    let declares = |src: &str, name: &str| {
        let ir = compile_to_ir(src).unwrap_or_else(|e| panic!("{e}\n{src}"));
        (
            emit_c_header(&ir, "m").contains(&format!("#define {name} ")),
            emit_delphi_unit(&ir, "m").contains(&format!("  {name} = ")),
        )
    };
    for (keys, several) in [("a", false), ("a, b", true), ("b, a, b", true)] {
        for stmts in [
            format!("return positions_desc({keys})"),
            format!("let o = positions_desc({keys}) return o"),
            format!("let mut o = [0; 0] o = positions_desc({keys}) return o"),
        ] {
            let src = format!("export fn f(a: [i32], b: [f64]) -> [i32]! {{ {stmts} }}");
            for (name, want) in [
                ("ML_ST_OUT_OF_MEMORY", true),
                ("ML_ST_INDEX_OUT_OF_RANGE", several),
                ("ML_ST_OVERFLOW", false),
            ] {
                assert_eq!(declares(&src, name), (want, want), "{name}: {src}");
            }
        }
    }
}

/// The code that puts positions in order is only in a module that asks for it. (The bytes of
/// every golden are compared elsewhere.)
#[test]
fn a_module_that_orders_nothing_carries_nothing_for_it() {
    let rust = |from: &str| {
        compile_to_rust(&format!(
            "export fn f(xs: [i32]) -> [i32]! {{ let ys = {from} return ys }}"
        ))
        .unwrap()
    };
    assert!(!rust("xs").contains("ml_positions"));
    let once = rust("positions_desc(xs)");
    assert_eq!(once.matches("fn ml_positions").count(), 1, "{once}");
    let nested = compile_to_rust(
        "export fn f(xs: [i32]) -> i32! {\n\
           for i in 0..3 { if i > 1 { let a = positions_asc(xs) let b = positions_desc(xs) } }\n\
           return 0\n\
         }",
    )
    .unwrap();
    assert_eq!(nested.matches("fn ml_positions").count(), 1, "{nested}");
}
