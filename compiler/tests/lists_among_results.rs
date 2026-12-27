//! Lists beside the other results of a function, and `return [value; length]` — what is accepted,
//! what is refused, and what the analyses see (`SPEC-lists-among-results`).
//!
//! The values, the order and the statuses are measured through a loaded module in
//! `hosts/rust-oracle/tests/lists_among_results.rs`. A message that recommends a form is paired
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

/// `f` gives a list, a number and another list; `one` gives one list. Then an export with `body`.
fn caller(ret: &str, body: &str) -> String {
    format!(
        "error BAD = 1\n\
         fn f(xs: [i32]) -> (first: [i32], n: i32, rates: [f64])! {{\n\
           let rs = [0.5; 2] return (xs, len(xs), rs)\n\
         }}\n\
         fn one(xs: [i32]) -> [i32]! {{ return xs }}\n\
         export fn g(xs: [i32], k: i32) -> {ret} {{ {body} }}"
    )
}

/// §2.1 to §2.4.
#[test]
fn the_forms_of_the_contract_compile() {
    for value in ["ys", "xs", "zs", "ys[0..1]", "xs[k..len(xs)]", "[k; 3]"] {
        for ret in [
            format!("-> (a: [i32], b: i32)! {{ BODY return ({value}, k) }}"),
            format!("-> (a: i32, b: [i32])! {{ BODY return (len(ys), {value}) }}"),
            format!("-> (a: [i32], b: bool, c: [i32])! {{ BODY return ({value}, k > 0, {value}) }}"),
            format!("-> (a: [i32], b: [f64], c: [bool])! {{ BODY return ({value}, [0.5; k], [true; 1]) }}"),
        ] {
            let ret = ret.replace("BODY", "let ys = [1; k] let zs = try one(xs)");
            accepted(&format!(
                "fn one(xs: [i32]) -> [i32]! {{ return xs }}\nfn f(xs: [i32], k: i32) {ret}"
            ));
        }
        accepted(&format!(
            "fn one(xs: [i32]) -> [i32]! {{ return xs }}\n\
             export fn f(xs: [i32], k: i32) -> [i32]! {{ let ys = [1; k] let zs = try one(xs) return {value} }}"
        ));
    }
    for body in [
        "let (first, n, _) = try f(xs) return n + len(first)",
        "let (_, n, _) = try f(xs) return n",
        "let (a, _, _) = try f(xs) let mut mine = a push(mine, k) mine[0] = k return mine[k]",
        "let (a, _, _) = try f(xs) let (b, _, _) = try f(a) return b[0]",
    ] {
        accepted(&caller("i32!", body));
    }
    accepted(
        "fn f(xs: [i32]) -> (a: [i32], b: [i32])! { return (xs, xs) }\n\
         fn g(xs: [i32]) -> (c: [i32], d: [i32])! { return try f(xs) }",
    );
    for value in ["[0; 0]", "[0.5; 2]", "[false; n]", "[n; n * 2]"] {
        let ty = match &value[..2] {
            "[f" => "bool",
            _ if value.contains('.') => "f64",
            _ => "i32",
        };
        for kind in ["fn", "export fn"] {
            accepted(&format!("{kind} f(n: i32) -> [{ty}]! {{ return {value} }}"));
        }
    }
}

/// Returning a list needs memory, and only a `!` can say that there was none.
#[test]
fn a_function_with_a_list_among_its_results_needs_the_mark() {
    let src = |mark: &str| {
        format!("fn f(xs: [i32], n: i32) -> (a: i32, b: [i32]){mark} {{ return (n, xs) }}")
    };
    let msg = refusal(&src(""));
    says(&msg, &["'f'", "'b'", "memory", "`-> (a: i32, b: [i32])!`"]);
    assert!(!msg.contains("alone"), "{msg}");
    accepted(&src("!"));
}

#[test]
fn a_string_is_still_returned_alone() {
    let msg = refusal("fn f(xs: [i32], s: string) -> (a: [i32], b: string)! { return (xs, s) }");
    says(
        &msg,
        &["'b'", "string", "alone", "`fn … -> string`", "array"],
    );
}

/// An `out` cannot be an array or a string, so a message that offered one would send the author
/// from one refusal to the next.
#[test]
fn an_export_is_told_a_form_that_compiles() {
    let export = |ret: &str| refusal(&format!("export fn f(n: i32) -> {ret} {{ return n }}"));
    for (ret, form) in [
        ("(a: i32, b: i32)", "`export fn f(…, out b: i32) -> i32`"),
        (
            "(a: [i32], b: i32)!",
            "`export fn f(…, out b: i32) -> [i32]!`",
        ),
        (
            "(a: i32, b: [i32], c: bool)!",
            "`export fn f(…, out a: i32, out c: bool) -> [i32]!`",
        ),
        (
            "(a: i32, b: string)",
            "`export fn f(…, out a: i32) -> string!`",
        ),
    ] {
        says(&export(ret), &["`export fn`", "`out`", form]);
    }
    accepted(
        "export fn f(n: i32, out a: i32, out c: bool) -> [i32]! { a = n c = true return [n; 2] }",
    );
    accepted("export fn f(n: i32, out a: i32) -> string! { a = n return \"x\" }");
    for ret in ["(a: [i32], b: [i32])!", "(a: [i32], b: i32, c: string)!"] {
        let msg = export(ret);
        says(&msg, &["`export fn`", "one", "internal function", "each"]);
        assert!(!msg.contains("out "), "{msg}");
    }
    accepted(
        "fn both(n: i32) -> (a: [i32], b: [i32])! { return ([n; 1], [n; 2]) }\n\
         export fn a(n: i32) -> [i32]! { let (xs, _) = try both(n) return xs }\n\
         export fn b(n: i32) -> [i32]! { let (_, xs) = try both(n) return xs }",
    );
}

/// `let mut a = …` is no place where `a` is received, so it is not what is offered.
#[test]
fn a_received_name_is_changed_through_a_copy() {
    let take = "let (a, n, rs) = try f(xs)";
    for change in [
        "a[0] = 1",
        "push(a, 1)",
        "a = xs",
        "a = [0; 1]",
        "a = try one(xs)",
        "n = 1",
        "n = n + 1",
    ] {
        let msg = refusal(&caller("i32!", &format!("{take} {change} return 0")));
        let name = &change.trim_start_matches("push(")[..1];
        let copy = format!("`let mut mine = {name}`");
        says(&msg, &[&format!("'{name}'"), "received", &copy]);
        assert!(!msg.contains("= …`"), "{msg}");
    }
    let msg = refusal(&caller(
        "i32!",
        "let (mine, _, _) = try f(xs) push(mine, 1) return 0",
    ));
    says(&msg, &["`let mut left = mine`"]);
    accepted(&caller(
        "i32!",
        "let (a, n, _) = try f(xs) let mut mine = a mine[0] = 1 push(mine, 1) mine = xs return n",
    ));
}

#[test]
fn a_result_that_does_not_match_is_refused() {
    let f = |ret: &str, value: &str| {
        refusal(&format!(
            "fn f(xs: [i32], rs: [f64], k: i32) -> ({ret})! {{ let ys = xs return ({value}) }}"
        ))
    };
    for (ret, value, parts) in [
        (
            "a: i32, b: [f64]",
            "k, xs",
            ["result 2 ('b')", "[f64]", "[i32]"],
        ),
        (
            "a: i32, b: [f64]",
            "k, xs[0..1]",
            ["result 2 ('b')", "[f64]", "[i32]"],
        ),
        (
            "a: i32, b: [f64]",
            "k, [0; 1]",
            ["result 2 ('b')", "[f64]", "[i32]"],
        ),
        (
            "a: i32, b: [i32]",
            "k, k",
            ["result 2 ('b')", "[i32]", "found i32"],
        ),
        (
            "a: i32, b: [i32]",
            "xs, xs",
            ["result 1 ('a')", "i32", "found [i32]"],
        ),
        (
            "a: i32, b: [i32]",
            "[0; 1], xs",
            ["result 1 ('a')", "i32", "found [i32]"],
        ),
        (
            "a: i32, b: [i32]",
            "xs[0..1], xs",
            ["result 1 ('a')", "i32", "found [i32]"],
        ),
        (
            "a: i32, b: [i32]",
            "k, xs, xs",
            ["2 results", "(a, b)", "returns 3"],
        ),
        (
            "ys: [i32], xs: [i32]",
            "xs, ys",
            ["'xs' is result 2", "result 1", "(ys, xs)"],
        ),
        (
            "a: i32, b: [i32]",
            "k, [xs; 1]",
            ["a list holds", "i32, f64 or bool", "[i32]"],
        ),
    ] {
        says(&f(ret, value), &parts);
    }
    let msg = refusal(&caller("i32!", "let (n, first, _) = try f(xs) return 0"));
    says(&msg, &["'n' is result 2 of 'f'", "(first, n, rates)"]);
    let msg = refusal(&caller("i32!", "let a = try f(xs) return 0"));
    says(&msg, &["3 results", "`let (first, n, rates) = try f(…)`"]);
}

/// Several values, a list among them, from a function that declares one result.
#[test]
fn several_values_from_a_function_with_one_result_are_told_the_declaration() {
    for (ret, value, form) in [
        ("[i32]!", "xs, 1", "`-> (name: [i32], name: i32)!`"),
        (
            "[i32]!",
            "xs[0..1], [0.5; 1]",
            "`-> (name: [i32], name: [f64])!`",
        ),
        ("i32!", "1, xs", "`-> (name: i32, name: [i32])!`"),
        ("i32", "1, 2", "`-> (name: i32, name: i32)`"),
        ("i32", "1, xs", "`-> (name: i32, name: [i32])!`"),
    ] {
        let msg = refusal(&format!("fn f(xs: [i32]) -> {ret} {{ return ({value}) }}"));
        says(&msg, &["'f'", "one", form]);
    }
}

/// `return [value; length]` stands where `let xs = [value; length]` does, and nowhere else is new.
#[test]
fn a_new_list_stands_after_return_and_not_inside_an_expression() {
    for (ret, body) in [
        ("i32!", "return try h([0; k])"),
        ("i32!", "return len([0; k])"),
        ("i32!", "return 1 + [0; k]"),
        ("[i32]!", "return try same([0; k])"),
    ] {
        let msg = refusal(&format!(
            "fn h(xs: [i32]) -> i32! {{ return len(xs) }}\n\
             fn same(xs: [i32]) -> [i32]! {{ return xs }}\n\
             export fn g(k: i32) -> {ret} {{ {body} }}"
        ));
        says(
            &msg,
            &["`[value; length]`", "`return`", "`let xs =`", "name first"],
        );
    }
    for (ret, value, parts) in [
        ("i32!", "[0; 2]", ["i32", "[i32]"]),
        ("[f64]!", "[0; 2]", ["[f64]", "[i32]"]),
        ("[i32]!", "[0; 2.0]", ["length of a list", "f64"]),
    ] {
        let msg = refusal(&format!("fn f(n: i32) -> {ret} {{ return {value} }}"));
        says(&msg, &parts);
    }
    // One of the two ways to return an array, and never both.
    let msg = refusal("export fn f(n: i32) -> [i32]! { result n return [0; n] }");
    says(&msg, &["`result", "return"]);
}

/// What walks a body sees a list that stands only in a `return`.
#[test]
fn the_analyses_see_a_list_inside_a_return() {
    for src in [
        "fn f(n: i32) -> (a: [i32], b: i32)! { let (xs, k) = try f(n) return (xs, k) }",
        "fn f(n: i32) -> (a: [i32], b: i32)! { return ([g(n); 1], n) }\n\
         fn g(n: i32) -> i32 { return h(n) }\nfn h(n: i32) -> i32 { return g(n) }",
        "fn f(n: i32) -> (a: [i32], b: i32)! { return try g(n) }\n\
         fn g(n: i32) -> (a: [i32], b: i32)! { return try f(n) }",
    ] {
        says(&refusal(src), &["recursion"]);
    }
    let dead = "fn f(xs: [i32]) -> (a: [i32], b: i32)! { return (xs[0..1], 1) return (xs, 2) }";
    says(&refusal(dead), &["unreachable", "`return`"]);
    let open = "fn f(xs: [i32], n: i32) -> (a: [i32], b: i32)! { if n > 0 { return (xs, 1) } }";
    says(&refusal(open), &["all paths"]);
    accepted(
        "const N = 3\n\
         fn f(xs: [i32]) -> (a: [i32], b: [i32], c: i32)! { return ([N; N], xs[0..N], N) }",
    );
    let backwards = "const N = 3\nfn f(xs: [i32]) -> (a: [i32], b: i32)! { return (xs[N..1], N) }";
    refusal(backwards);
}

/// Whether the two bindings declare `name`.
fn declares(src: &str, name: &str) -> (bool, bool) {
    let ir = compile_to_ir(src).unwrap_or_else(|e| panic!("{e}\n{src}"));
    (
        emit_c_header(&ir, "m").contains(&format!("#define {name} ")),
        emit_delphi_unit(&ir, "m").contains(&format!("  {name} = ")),
    )
}

/// Acceptance I.
#[test]
fn the_bindings_declare_what_a_list_among_the_results_can_fail_with() {
    let (index, overflow) = ("ML_ST_INDEX_OUT_OF_RANGE", "ML_ST_OVERFLOW");
    for (value, reads, overflows) in [
        ("xs, 1", false, false),
        ("[1; 2], 1", false, false),
        ("xs[0..1], 1", true, false),
        ("[xs[0]; 1], 1", true, false),
        ("[1; k + 1], 1", false, true),
        ("[thousand(k); 1], 1", false, true),
        ("xs, thousand(k)", false, true),
    ] {
        // The caller takes no list, and nothing else in the module makes one.
        let src = format!(
            "fn thousand(n: i32) -> i32 {{ return n * 1000 }}\n\
             fn f(xs: [i32], k: i32) -> (a: [i32], b: i32)! {{ return ({value}) }}\n\
             export fn g(xs: [i32], k: i32) -> i32! {{ let (_, b) = try f(xs, k) return b }}"
        );
        assert_eq!(
            declares(&src, "ML_ST_OUT_OF_MEMORY"),
            (true, true),
            "{value}"
        );
        assert_eq!(declares(&src, index), (reads, reads), "{value}");
        assert_eq!(declares(&src, overflow), (overflows, overflows), "{value}");
        let rust = compile_to_rust(&src).unwrap();
        says(&rust, &["HeapAlloc"]);
        if value.contains("thousand") {
            says(&rust, &["match ml_ck_thousand("]);
        }
    }
    let floor = "fn f(x: f64) -> (a: [f64], b: i32)! { return ([floor(x); 1], 1) }";
    says(&compile_to_rust(floor).unwrap(), &["fn ml_floor("]);
}

/// Acceptance K: the host sees the same module, whichever way its author wrote the inside.
#[test]
fn the_bindings_do_not_show_how_a_list_came_out() {
    let exports = |helper: &str, a: &str, b: &str| {
        let src = format!(
            "error BAD = 1\n{helper}\n\
             export fn first(xs: [i32], k: i32) -> [i32]! {{ if k < 0 {{ fail BAD }} {a} }}\n\
             export fn second(xs: [i32], k: i32, out n: i32) -> i32! {{ {b} }}"
        );
        let ir = compile_to_ir(&src).unwrap_or_else(|e| panic!("{e}\n{src}"));
        (emit_c_header(&ir, "m"), emit_delphi_unit(&ir, "m"))
    };
    assert_eq!(
        exports(
            "fn f(xs: [i32], k: i32) -> (a: [i32], b: i32)! { return (xs[0..k], k) }",
            "let (a, _) = try f(xs, k) return a",
            "let (_, b) = try f(xs, k) n = b return b",
        ),
        exports(
            "fn f(xs: [i32], k: i32) -> [i32]! { return xs[0..k] }",
            "return try f(xs, k)",
            "let a = try f(xs, k) n = len(a) return len(a)",
        ),
    );
}
