//! An internal function that returns text — what is refused, and what the analyses see
//! (`SPEC-text-functions`).
//!
//! The values are measured through a loaded module in
//! `hosts/rust-oracle/tests/text_functions.rs`. A message that recommends a form is paired with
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

/// `two` cannot fail and `clock` can. `line` is an export whose text a module may use, and
/// `line_and_size` one whose text it may not.
const CALLEES: &str = "error BAD_TIME = 1\n\
     fn two(n: i32) -> string { if n < 10 { return \"0\" + n as string } return n as string }\n\
     fn clock(m: i32) -> string! { if m < 0 { fail BAD_TIME } return two(m / 60) + \":\" + two(m % 60) }\n\
     fn one(n: i32) -> i32 { return n }\n\
     fn one_checked(n: i32) -> i32! { return n }\n\
     fn split(n: i32) -> (a: i32, b: i32) { return (n, n) }\n\
     export fn line(n: i32) -> string! { return \"n=\" + n as string }\n\
     export fn line_and_size(n: i32, out size: i32) -> string! { size = 1 return n as string }\n";

/// `f(s: string, n: i32) -> <ret>`, after [`CALLEES`].
fn body(ret: &str, stmts: &str) -> String {
    format!("{CALLEES}export fn f(s: string, n: i32) -> {ret} {{ {stmts} }}")
}

#[test]
fn the_forms_of_the_contract_compile() {
    for stmts in [
        "return two(n)",
        "return try clock(n)",
        "return two(n) + s",
        "return s + two(n)",
        "return s + \" \" + try clock(n) + \"-\" + try clock(n + 1)",
        "return \"a\" + (two(n) + (s + try clock(n)))",
        // An export without `out` parameters is a piece like any other.
        "return try line(n)",
        "return \"[\" + try line(n) + \"]\"",
        // Numbers still come through their own forms, beside a text call.
        "let k = try one_checked(n) return two(k) + fixed(1.5, 1) + one(k) as string",
        "for i in 0..n { if i == 3 { return two(i) } } return \"\"",
    ] {
        accepted(&body("string!", stmts));
    }
    // Text functions of every shape: no pieces of their own, a parameter handed back, arrays,
    // and one calling another that is declared later.
    accepted(
        "fn none() -> string { return \"\" }\n\
         fn same(s: string) -> string { return s }\n\
         fn first(s: string, xs: [i32]) -> string! { return same(s) + none() + try at(xs, 0) }\n\
         fn at(xs: [i32], i: i32) -> string! { return xs[i] as string }\n\
         export fn f(s: string, xs: [i32]) -> string! { return try first(s, xs) }",
    );
}

#[test]
fn a_text_function_nobody_calls_still_compiles() {
    accepted(
        "fn none() -> string { return \"\" }\n\
         fn same(s: string) -> string { return s }\n\
         export fn f(n: i32) -> i32 { return n }",
    );
}

/// §2.5, the first row: the call stands somewhere other than a `return`.
#[test]
fn a_text_call_is_only_a_piece_of_a_return() {
    for (stmts, name) in [
        ("let a = two(n) return n", "two"),
        ("let mut a = two(n) return n", "two"),
        ("let a = try clock(n) return n", "clock"),
        ("let (a, b) = two(n) return n", "two"),
        ("if two(n) == \"07\" { return 1 } return n", "two"),
        ("if s != two(n) { return 1 } return n", "two"),
        ("if try clock(n) == \"07\" { return 1 } return n", "clock"),
        ("return byte_len(two(n))", "two"),
        ("let a = byte_len(try clock(n)) return a", "clock"),
        ("return try one_checked(byte_len(two(n)))", "two"),
    ] {
        let msg = refusal(&body("i32!", stmts));
        says(&msg, &[&format!("'{name}'"), "text", "`return", "`+`"]);
        let form = if name == "clock" {
            "try clock(…)"
        } else {
            "two(…)"
        };
        says(&msg, &[form]);
    }
    for stmts in [
        "return byte_slice(two(n), 0, 1)",
        "return s + byte_slice(two(n), 0, 1)",
        "return \"a\" + byte_len(two(n)) as string",
    ] {
        says(
            &refusal(&body("string!", stmts)),
            &["'two'", "text", "`return", "`+`"],
        );
    }
    // As an argument, to a function that does take a string.
    let msg = refusal(&format!(
        "{CALLEES}fn same(s: string) -> string {{ return s }}\n\
         export fn f(n: i32) -> string! {{ return same(two(n)) }}"
    ));
    says(&msg, &["'two'", "text", "`return", "`+`"]);
}

#[test]
fn the_marker_of_a_text_call_is_checked_both_ways() {
    for stmts in [
        "return clock(n)",
        "return s + clock(n)",
        "return try clock(n) + clock(n)",
    ] {
        says(
            &refusal(&body("string!", stmts)),
            &["'clock'", "can fail", "`try clock(…)`"],
        );
    }
    for stmts in ["return try two(n)", "return s + try two(n)"] {
        says(
            &refusal(&body("string!", stmts)),
            &["'two'", "not fallible", "Drop the `try`"],
        );
    }
}

/// The caller has to be `!` too — and a caller that wrote neither mark is told both at once.
#[test]
fn a_function_that_passes_a_failure_on_must_be_fallible() {
    for piece in ["try clock(n)", "s + try clock(n)", "clock(n)"] {
        let msg = refusal(&format!(
            "{CALLEES}fn g(s: string, n: i32) -> string {{ return {piece} }}\n\
             export fn f(s: string, n: i32) -> string! {{ return g(s, n) }}"
        ));
        says(&msg, &["'g'", "`-> string!`"]);
        if piece == "clock(n)" {
            says(&msg, &["`try clock(…)`"]);
        }
    }
    for (expr, why) in [
        ("byte_slice(s, 0, n)", "`byte_slice`"),
        ("\"a\" + byte_slice(s, 0, n)", "`byte_slice`"),
        ("fixed(1.5, n)", "`fixed`"),
        ("s + grouped(1.5, n)", "`grouped`"),
    ] {
        let of = |mark: &str, call: &str| {
            format!(
                "fn g(s: string, n: i32) -> string{mark} {{ if n == 0 {{ return {expr} }} return s }}\n\
                 export fn f(s: string, n: i32) -> string! {{ return {call}g(s, n) }}"
            )
        };
        says(&refusal(&of("", "")), &["'g'", why, "`-> string!`"]);
        accepted(&of("!", "try "));
    }
    // The three rules that were there: an array read, a compared span, and `fail`.
    for (stmts, why) in [
        ("return xs[0] as string", "'xs'"),
        (
            "if byte_slice(s, 0, 1) == \"a\" { return s } return \"\"",
            "byte_slice",
        ),
        ("fail E", "`fail`"),
    ] {
        let msg = refusal(&format!(
            "error E = 1\nfn g(s: string, xs: [i32]) -> string {{ {stmts} }}\n\
             export fn f(s: string, xs: [i32]) -> string! {{ return g(s, xs) }}"
        ));
        says(&msg, &["'g'", why, "`-> string!`"]);
    }
    // An overflow asks for no mark: it is the rule an `-> i32` helper has.
    accepted(
        "fn g(n: i32) -> string { return (n * 1000) as string }\n\
         export fn f(n: i32) -> string! { return g(n) }",
    );
}

/// `try` in front of something that is not text, inside a larger expression.
#[test]
fn try_of_a_number_inside_an_expression_says_how_to_receive_it() {
    for (ret, stmts) in [
        ("string!", "return s + try one_checked(n) as string"),
        ("string!", "return s + try one_checked(n)"),
        ("string!", "return try one_checked(n) as string"),
        ("string!", "return two(try one_checked(n))"),
        ("i32!", "return 1 + try one_checked(n)"),
        ("i32!", "let a = 1 + try one_checked(n) return a"),
        ("i32!", "let a = try one_checked(n) + 1 return a"),
        ("i32!", "if try one_checked(n) > 0 { return 1 } return 0"),
        (
            "i32!",
            "while !(try one_checked(n) > 0) { return 1 } return 0",
        ),
        ("i32!", "return try one_checked(try one_checked(n))"),
    ] {
        says(
            &refusal(&body(ret, stmts)),
            &["'one_checked'", "`let x = try one_checked(…)`"],
        );
    }
    accepted(&body(
        "string!",
        "let x = try one_checked(n) return s + x as string",
    ));
    // The other mistakes keep their own words there.
    says(
        &refusal(&body("string!", "return s + try one(n) as string")),
        &["'one'", "not fallible", "Drop the `try`"],
    );
    says(
        &refusal(&body("string!", "return s + try nowhere(n)")),
        &["unknown function 'nowhere'"],
    );
    says(
        &refusal(&body("string!", "return s + try split(n)")),
        &["'split' has 2 results"],
    );
}

/// `byte_slice`, `fixed` and `grouped` can fail and are written without a mark. An author who
/// has just learned `try clock(…)` writes it here too, and used to be told that the function is
/// unknown.
#[test]
fn a_built_in_takes_no_try() {
    for call in ["byte_slice(s, 0, n)", "fixed(1.5, n)", "grouped(1.5, n)"] {
        let name = call.split('(').next().unwrap();
        for stmts in [
            format!("return try {call}"),
            format!("return s + try {call}"),
        ] {
            says(
                &refusal(&body("string!", &stmts)),
                &[&format!("`{name}`"), "built-in", "Drop the `try`"],
            );
        }
        accepted(&body("string!", &format!("return s + {call}")));
    }
}

#[test]
fn an_export_with_out_parameters_is_no_piece() {
    for stmts in [
        "return try line_and_size(n)",
        "return s + try line_and_size(n)",
        "return line_and_size(n)",
    ] {
        says(
            &refusal(&body("string!", stmts)),
            &["'line_and_size'", "`out`", "nowhere"],
        );
    }
    for stmts in [
        "let (a, b) = try line_and_size(n) return 1",
        "let a = try line_and_size(n) return 1",
    ] {
        let msg = refusal(&body("i32!", stmts));
        says(&msg, &["'line_and_size'", "`out`", "nowhere"]);
        assert!(!msg.contains("let ("), "{stmts}: {msg}");
    }
}

#[test]
fn text_returned_from_a_function_that_returns_something_else() {
    for (ret, stmts, wanted) in [
        ("i32!", "return two(n)", "i32"),
        ("i32!", "return try clock(n)", "i32"),
        ("f64!", "return try line(n)", "f64"),
        ("bool", "return two(n)", "bool"),
    ] {
        says(&refusal(&body(ret, stmts)), &[wanted, "string"]);
    }
    // And the other way round.
    says(
        &refusal(&body("string!", "return try one_checked(n)")),
        &["string", "i32"],
    );
}

#[test]
fn an_export_still_needs_the_mark_and_arguments_are_checked() {
    says(
        &refusal("export fn f(n: i32) -> string { return n as string }"),
        &["`-> string!`", "buffer"],
    );
    says(
        &refusal(&body("string!", "return two(1.5)")),
        &["'two' argument 1 expects i32, found f64"],
    );
    says(
        &refusal(&body("string!", "return s + two()")),
        &["'two' expects 1 argument(s), found 0"],
    );
    says(
        &refusal(&body("string!", "return n + two(n)")),
        &["cannot concatenate string and i32", "as string"],
    );
    // Bytes outside ASCII are still only written out, never handed to a function that may
    // compare them.
    accepted(
        "fn unit() -> string { return \"원\" }\n\
         export fn f(n: i32) -> string! { return n as string + unit() }",
    );
    says(
        &refusal(
            "fn same(s: string) -> string { return s }\n\
             export fn f(n: i32) -> string! { return same(\"원\") }",
        ),
        &["non-ASCII"],
    );
}

// ------------------------------------------------------------------ G. what the analyses see

#[test]
fn recursion_through_a_piece_is_refused() {
    for src in [
        "fn a(n: i32) -> string { return \"x\" + a(n) }\n\
         export fn f(n: i32) -> string! { return a(n) }",
        "fn a(n: i32) -> string! { return \"x\" + try b(n) }\n\
         fn b(n: i32) -> string! { return try a(n) + \"y\" }\n\
         export fn f(n: i32) -> string! { return try a(n) }",
        "export fn f(n: i32) -> string! { return \"x\" + try f(n) }",
    ] {
        says(&refusal(src), &["recursion is not supported", " -> "]);
    }
}

#[test]
fn a_constant_is_folded_in_the_arguments_of_a_piece() {
    let rust = compile_to_rust(
        "const DAY = 1440\n\
         fn two(n: i32) -> string { return n as string }\n\
         fn clock(n: i32) -> string! { return n as string }\n\
         export fn f(n: i32) -> string! { return two(DAY) + try clock(n % DAY) }",
    )
    .expect("compile");
    assert!(rust.contains("1440"), "{rust}");
    assert!(!rust.contains("DAY"), "{rust}");
}

/// The `.h` and the `.pas` name what a call can answer, however deep the text function that
/// answers it.
#[test]
fn the_bindings_name_the_failures_of_a_text_function() {
    let both = |src: &str| {
        let ir = compile_to_ir(src).expect("compile");
        (emit_c_header(&ir, "m"), emit_delphi_unit(&ir, "m"))
    };
    let (h, pas) = both(
        "error BAD_TIME = 1\nerror UNUSED = 2\n\
         fn clock(m: i32) -> string! { if m < 0 { fail BAD_TIME } return m as string }\n\
         fn span(m: i32) -> string! { return try clock(m) + \"-\" }\n\
         export fn f(m: i32) -> string! { return \"a\" + try span(m) }\n\
         export fn g(m: i32) -> string! { return \"a\" }",
    );
    // Which export fails with which name is said by the header alone; the unit has the names.
    let lines: Vec<&str> = h.lines().collect();
    let comment_of = |name: &str| {
        let declares = |l: &&str| l.contains(&format!("mlx_{name}("));
        let at = lines.iter().position(declares).expect("declared");
        lines[at - 1]
    };
    assert_eq!(comment_of("f"), "/* may fail with: ML_M_ERR_BAD_TIME */");
    assert_eq!(comment_of("g"), "/* may fail with: (no domain error) */");
    for text in [&h, &pas] {
        assert!(text.contains("ERR_BAD_TIME"), "{text}");
    }
    // `-2` and `-3` that only the text function can produce, and neither where none can.
    let names = |src: &str, status: &str| {
        let (h, pas) = both(src);
        assert_eq!(h.contains(status), pas.contains(status), "{src}");
        h.contains(status)
    };
    let with = |mark: &str, of_text: &str, call: &str| {
        format!(
            "fn t(s: string, n: i32) -> string{mark} {{ return {of_text} }}\n\
             export fn f(s: string, n: i32) -> string! {{ return {call}t(s, n) }}"
        )
    };
    let span = with("!", "byte_slice(s, 0, n)", "try ");
    let over = with("", "(n * 1000) as string", "");
    let neither = with("", "s + n as string", "");
    assert!(names(&span, "ML_ST_INDEX_OUT_OF_RANGE"));
    assert!(!names(&span, "ML_ST_OVERFLOW"));
    assert!(names(&over, "ML_ST_OVERFLOW"));
    assert!(!names(&over, "ML_ST_INDEX_OUT_OF_RANGE"));
    assert!(!names(&neither, "ML_ST_OVERFLOW"));
    assert!(!names(&neither, "ML_ST_INDEX_OUT_OF_RANGE"));
    // Text outside ASCII that only the text function writes.
    let (h, _) = both(
        "fn unit() -> string { return \"원\" }\n\
         export fn f(n: i32) -> string! { return n as string + unit() }",
    );
    assert!(h.contains("UTF-8"), "{h}");
    // An internal function is in no binding.
    let (h, pas) = both(&body("string!", "return try clock(n)"));
    for text in [&h, &pas] {
        assert!(!text.contains("clock(") && !text.contains("two("), "{text}");
    }
}

// ------------------------------------------------------------------ J. how often it runs

/// The export's own body is written once, and a text function is called from two places in it —
/// one that counts and one that writes. Inside a text function it is one place, so the number
/// of runs does not double with the depth.
#[test]
fn a_text_function_is_called_twice_at_any_depth() {
    let rust = compile_to_rust(
        "fn costly(n: i32) -> i32 { return n + 1 }\n\
         fn third(n: i32) -> string { return n as string }\n\
         fn second(n: i32) -> string { return \"(\" + third(n) + \")\" }\n\
         fn first(n: i32) -> string { return \"[\" + second(n) + \"]\" }\n\
         export fn f(n: i32) -> string! { let k = costly(n) return first(k) + costly(k) as string }",
    )
    .expect("compile");
    let calls = |name: &str| {
        rust.matches(&format!("{name}(")).count() - rust.matches(&format!("fn {name}(")).count()
    };
    assert_eq!(calls("ml_st_first"), 2, "{rust}");
    assert_eq!(calls("ml_st_second"), 1, "{rust}");
    assert_eq!(calls("ml_st_third"), 1, "{rust}");
    // `costly` stands twice in the source, and twice in the module.
    assert_eq!(calls("ml_ck_costly"), 2, "{rust}");
}

/// An export has a second body only when the module calls it.
#[test]
fn an_export_is_written_for_the_module_only_when_it_is_called_there() {
    let line = "export fn line(n: i32) -> string! { return \"n=\" + n as string }\n";
    let alone = compile_to_rust(line).expect("compile");
    assert!(!alone.contains("ml_st_"), "{alone}");
    let called = compile_to_rust(&format!(
        "{line}export fn f(n: i32) -> string! {{ return try line(n) }}"
    ))
    .expect("compile");
    assert!(called.contains("fn ml_st_line("), "{called}");
    assert!(called.contains("fn ml_fn_line("), "{called}");
    assert!(!called.contains("fn ml_st_f("), "{called}");
}
