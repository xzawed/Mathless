//! Functions that return a list — what is accepted, what is refused, and what the analyses see
//! (`SPEC-module-lists` §2.3, §2.6).
//!
//! The values and the statuses are measured through a loaded module in
//! `hosts/rust-oracle/tests/list_returns.rs`. A message that recommends a form is paired with that
//! form compiling.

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

/// Something of every kind to call, and `head { stmts }`.
fn with(head: &str, stmts: &str) -> String {
    format!(
        "error BAD = 1\n\
         fn ones(n: i32) -> [i32]! {{ let xs = [1; n] return xs }}\n\
         fn squares(n: i32) -> [i32]! {{ result n for i in 0..n {{ result[i] = i * i }} }}\n\
         fn halves(n: i32) -> [f64]! {{ let xs = [0.5; n] return xs }}\n\
         export fn open(n: i32) -> [i32]! {{ result n }}\n\
         export fn both(n: i32, out k: i32) -> [i32]! {{ result n k = n }}\n\
         fn sum(xs: [i32]) -> i32! {{\n\
           let mut t = 0 for i in 0..len(xs) {{ t = t + xs[i] }} return t\n\
         }}\n\
         {head} {{\n{stmts}\n}}"
    )
}

const SCALAR: &str = "export fn f(stock: [i32], rates: [f64], n: i32) -> i32!";
const EXPORT: &str = "export fn f(stock: [i32], rates: [f64], n: i32) -> [i32]!";
const INTERNAL: &str = "fn f(stock: [i32], rates: [f64], n: i32) -> [i32]!";

#[test]
fn a_list_is_returned_where_the_spec_says() {
    for stmts in [
        "let xs = [0; n] return xs",
        "let mut xs = [0; n] xs[0] = 1 return xs",
        "return stock",
        "if n > 0 { return stock } let xs = [0; 1] return xs",
        "if n > 0 { fail BAD } return stock",
        "if n > 0 { let xs = stock return xs } fail BAD",
        "for i in 0..n { let xs = [i; 2] if i > 3 { return xs } } return stock",
        "let xs = [0; n] while n > 3 { return xs } return xs",
        "return try ones(n)",
        "return try squares(n)",
        "return try open(n)",
        "let mut xs = try ones(n) xs[0] = 2 xs = try squares(len(xs)) return xs",
        // The other form, in both kinds of function.
        "result n for i in 0..n { result[i] = i }",
        "let xs = try ones(n) result len(xs) for i in 0..len(xs) { result[i] = xs[i] }",
    ] {
        accepted(&with(EXPORT, stmts));
        accepted(&with(INTERNAL, stmts));
    }
    // Received by every kind of function.
    for (head, stmts) in [
        (SCALAR, "let xs = try ones(n) return try sum(xs)"),
        (
            SCALAR,
            "let mut xs = stock xs = try ones(n) return try sum(xs)",
        ),
        (
            "export fn f(n: i32) -> string!",
            "let xs = try ones(n) return xs[0] as string",
        ),
        (
            "fn f(n: i32)!",
            "let xs = try ones(n) if len(xs) > 3 { fail BAD }",
        ),
        (
            "fn f(n: i32) -> (a: i32, b: i32)!",
            "let xs = try ones(n) return (xs[0], xs[1])",
        ),
        // The out is assigned on every way that returns, as for any other result.
        (
            "export fn f(n: i32, out k: i32) -> [i32]!",
            "k = 0 if n > 3 { fail BAD } let xs = try ones(n) k = len(xs) return xs",
        ),
        (
            "export fn f(n: i32, out k: i32) -> [i32]!",
            "k = n return try ones(n)",
        ),
        ("export fn f(flags: [bool]) -> [bool]!", "return flags"),
        ("export fn f(n: i32) -> [f64]!", "return try halves(n)"),
        // Its own element type, however it is spelled inside.
        ("fn f(n: i32) -> [bool]!", "let on = [n > 0; n] return on"),
    ] {
        accepted(&with(head, stmts));
    }
}

/// §2.6 and §2.3: what is refused, what the message says, and the form it recommends.
#[test]
fn what_is_refused_says_what_to_write() {
    for (head, stmts, parts, instead) in [
        // The two forms are not mixed, whatever the `return` says.
        (
            EXPORT,
            "let xs = [0; n] result n return xs",
            &["`result <n>`", "`return`", "one of the two"][..],
            "let xs = [0; n] return xs",
        ),
        (
            INTERNAL,
            "result n if n > 3 { return stock }",
            &["`result <n>`", "`return`", "one of the two"],
            "return stock",
        ),
        (
            INTERNAL,
            "if n > 3 { return try ones(n) } result n",
            &["`result <n>`", "`return`", "one of the two"],
            "return try ones(n)",
        ),
        // A list may not be called what the other form calls the array.
        (
            EXPORT,
            "let mut result = [0; n] result[0] = 1 return result",
            &["local 'result'", "Rename"],
            "let mut xs = [0; n] xs[0] = 1 return xs",
        ),
        // An element before any length, beside a `return`.
        (
            EXPORT,
            "result[0] = 1 return stock",
            &["`result", "`return`", "one of the two"],
            "return stock",
        ),
        // A path that returns nothing.
        (
            EXPORT,
            "let xs = [0; n]",
            &["'f'", "`return xs`", "`result <n>`"],
            "let xs = [0; n] return xs",
        ),
        (
            INTERNAL,
            "if n > 0 { return stock }",
            &["'f'", "every path", "`return xs`"],
            "if n > 0 { return stock } fail BAD",
        ),
        (
            EXPORT,
            "for i in 0..n { return stock }",
            &["'f'", "every path", "`return xs`"],
            "for i in 0..n { return stock } return stock",
        ),
        // A list has a name before anything is done with it.
        (
            EXPORT,
            "return [0; n]",
            &["`[value; length]`", "name"],
            "let xs = [0; n] return xs",
        ),
        // One value where a list belongs, and the other way round.
        (EXPORT, "return n", &["[i32]", "i32"], "return stock"),
        (EXPORT, "return stock[0]", &["[i32]", "i32"], "return stock"),
        (EXPORT, "return rates", &["[i32]", "[f64]"], "return stock"),
        (
            EXPORT,
            "return try halves(n)",
            &["[i32]", "[f64]"],
            "return try ones(n)",
        ),
        (
            EXPORT,
            "return try sum(stock)",
            &["[i32]", "i32"],
            "return stock",
        ),
        (
            SCALAR,
            "return try ones(n)",
            &["i32", "[i32]"],
            "return try sum(stock)",
        ),
        (
            EXPORT,
            "return",
            &["returns an array", "`return xs`"],
            "return stock",
        ),
        (EXPORT, "return (stock, stock)", &["one"], "return stock"),
        // Every call that can fail has its mark, and is received before it is used.
        (
            SCALAR,
            "let xs = ones(n) return len(xs)",
            &["`let x = try ones(…)`"],
            "let x = try ones(n) return len(x)",
        ),
        (
            SCALAR,
            "return len(try ones(n))",
            &["`let x = try ones(…)`"],
            "let x = try ones(n) return len(x)",
        ),
        (
            SCALAR,
            "return try sum(try ones(n))",
            &["`let x = try ones(…)`"],
            "let x = try ones(n) return try sum(x)",
        ),
        (
            SCALAR,
            "try ones(n) return 0",
            &["returns [i32]", "`let value = try ones(…)`"],
            "let value = try ones(n) return 0",
        ),
        (
            SCALAR,
            "let (a, b) = try ones(n) return 0",
            &["one result", "`let a = try ones(…)`"],
            "let a = try ones(n) return 0",
        ),
        // Into something that holds no list of its own.
        (
            SCALAR,
            "stock = try ones(n) return 0",
            &["parameter 'stock'"],
            "let mut left = stock left = try ones(n) return 0",
        ),
        (
            SCALAR,
            "let xs = stock xs = try ones(n) return 0",
            &["'xs'", "`let mut`"],
            "let mut xs = stock xs = try ones(n) return 0",
        ),
        (
            SCALAR,
            "let mut xs = rates xs = try ones(n) return 0",
            &["cannot assign [i32]", "[f64]"],
            "let mut xs = rates xs = try halves(n) return 0",
        ),
        (
            SCALAR,
            "let mut k = 0 k = try ones(n) return k",
            &["cannot assign [i32]", "i32"],
            "let mut k = 0 let xs = try ones(n) k = xs[0] return k",
        ),
        (
            SCALAR,
            "let stock = try ones(n) return 0",
            &["'stock' is already in scope"],
            "let xs = try ones(n) return 0",
        ),
        (
            SCALAR,
            "let xs = try ones(n) let ys = xs if xs == ys { return 1 } return 0",
            &["element by element"],
            "let xs = try ones(n) let ys = xs if len(xs) == len(ys) { return 1 } return 0",
        ),
    ] {
        says(&refusal(&with(head, stmts)), parts);
        accepted(&with(head, instead));
    }
}

/// An export with an array AND `out` parameters: a call receives one list, and has nowhere for
/// the rest.
#[test]
fn an_array_with_outs_is_the_hosts_alone() {
    for stmts in [
        "let xs = try both(n) return 0",
        "let xs = both(n) return 0",
        "let (a, b) = try both(n) return 0",
        "try both(n) return 0",
        "return try both(n)",
        "return len(try both(n))",
        "let mut xs = stock xs = try both(n) return 0",
    ] {
        let msg = refusal(&with(SCALAR, stmts));
        says(&msg, &["'both'", "`out`", "`fn … -> [i32]!`"]);
        // It must not send the author to a form that is refused as well.
        assert!(!msg.contains("`let "), "{stmts}: {msg}");
    }
    // What it recommends.
    accepted(
        "fn listed(n: i32) -> [i32]! { result n }\n\
         export fn both(n: i32, out k: i32) -> [i32]! { k = n return try listed(n) }\n\
         export fn f(n: i32) -> i32! { let xs = try listed(n) return len(xs) }",
    );
}

/// Returning a list needs memory, and only a `!` can say that there was none.
#[test]
fn a_function_that_returns_a_list_needs_the_mark() {
    for kind in ["fn", "export fn"] {
        for stmts in ["return xs", "result 1"] {
            let src = |mark: &str| format!("{kind} f(xs: [i32]) -> [i32]{mark} {{ {stmts} }}");
            says(&refusal(&src("")), &["'f'", "`-> [i32]!`"]);
            accepted(&src("!"));
        }
    }
    says(
        &refusal("fn f(xs: [i32]) -> [i32] { return xs }"),
        &["memory"],
    );
    // And so does the one that receives it.
    let src = |mark: &str| {
        format!(
            "fn ones(n: i32) -> [i32]! {{ let xs = [1; n] return xs }}\n\
             fn g() -> i32{mark} {{ let xs = try ones(3) return len(xs) }}"
        )
    };
    says(&refusal(&src("")), &["'g'", "`-> i32!`"]);
    accepted(&src("!"));
}

/// Several results hold no list, and the reason is not the one it used to be.
#[test]
fn a_list_among_several_results_is_refused() {
    let msg = refusal("fn f(n: i32) -> (a: i32, b: [i32])! { let xs = [0; n] return (n, xs) }");
    says(
        &msg,
        &["'b'", "array", "returned alone", "`fn … -> [i32]!`"],
    );
    assert!(!msg.contains("only an `export fn`"), "{msg}");
}

/// A cycle through a call that receives a list is a cycle.
#[test]
fn recursion_through_a_returned_list_is_refused() {
    for src in [
        "fn f(n: i32) -> [i32]! { return try f(n) }",
        "fn f(n: i32) -> [i32]! { let xs = try g(n) return xs }\n\
         fn g(n: i32) -> [i32]! { let mut xs = [0; n] xs = try f(n) return xs }",
        "fn f(n: i32) -> [i32]! { result n let xs = [0; n] result[0] = g(n) }\n\
         fn g(n: i32) -> i32! { let xs = try f(n) return xs[0] }",
    ] {
        says(&refusal(src), &["recursion"]);
    }
}

/// Whether the two bindings declare `name`.
fn declares(src: &str, name: &str) -> (bool, bool) {
    let ir = compile_to_ir(src).unwrap_or_else(|e| panic!("{e}\n{src}"));
    (
        emit_c_header(&ir, "m").contains(&format!("#define {name} ")),
        emit_delphi_unit(&ir, "m").contains(&format!("  {name} = ")),
    )
}

/// Acceptance E and J: `-4` is declared exactly when a list is made, wherever the making hides.
#[test]
fn the_bindings_declare_out_of_memory_exactly_when_a_list_is_made() {
    for (src, can) in [
        // Filled in place for a host: no list anywhere.
        ("export fn f(n: i32) -> [i32]! { result n }", false),
        ("export fn f(xs: [i32]) -> [i32]! { result len(xs) result[0] = xs[0] }", false),
        // The same function called from the module gives a list there.
        (
            "export fn f(n: i32) -> [i32]! { result n }\n\
             export fn g(n: i32) -> i32! { let xs = try f(n) return len(xs) }",
            true,
        ),
        (
            "export fn f(n: i32) -> [i32]! { result n }\n\
             export fn g(n: i32) -> [i32]! { return try f(n) }",
            true,
        ),
        // A parameter that is handed back is copied.
        ("export fn f(xs: [i32]) -> [i32]! { return xs }", true),
        ("fn f(n: i32) -> [i32]! { result n }\nexport fn g(n: i32) -> i32! { let xs = try f(n) return 0 }", true),
    ] {
        assert_eq!(declares(src, "ML_ST_OUT_OF_MEMORY"), (can, can), "{src}");
        let rust = compile_to_rust(src).unwrap();
        assert_eq!(rust.contains("HeapAlloc"), can, "{src}");
    }
}

/// Acceptance J: an error, an index and an overflow inside a function that returns a list are the
/// caller's too.
#[test]
fn the_analyses_follow_a_returned_list() {
    let src = |stmts: &str| {
        format!(
            "error BAD = 1\n\
             fn thousand(n: i32) -> i32 {{ return n * 1000 }}\n\
             fn made(xs: [i32], n: i32) -> [i32]! {{ {stmts} }}\n\
             export fn f(xs: [i32], n: i32) -> i32! {{ let ys = try made(xs, n) return len(ys) }}"
        )
    };
    let (index, overflow) = ("ML_ST_INDEX_OUT_OF_RANGE", "ML_ST_OVERFLOW");
    for (stmts, reads, overflows) in [
        ("return xs", false, false),
        ("result n", false, false),
        ("result n result[0] = 1", true, false),
        ("let ys = [xs[0]; 2] return ys", true, false),
        ("result n + 1", false, true),
        ("let ys = [0; thousand(n)] return ys", false, true),
        ("result thousand(n)", false, true),
    ] {
        let src = src(stmts);
        assert_eq!(declares(&src, index), (reads, reads), "{stmts}");
        assert_eq!(declares(&src, overflow), (overflows, overflows), "{stmts}");
        if stmts.contains("thousand") {
            says(&compile_to_rust(&src).unwrap(), &["match ml_ck_thousand("]);
        }
    }
    // The error of the function that made the list is named at the export that asked for it.
    let ir = compile_to_ir(&src("if n < 0 { fail BAD } return xs")).unwrap();
    let h = emit_c_header(&ir, "m");
    let at = h.find("mlx_f(").expect("the declaration");
    assert!(h[..at].contains("ML_M_ERR_BAD"), "{h}");
    assert!(
        h[h[..at]
            .rfind("*/")
            .map_or(0, |i| h[..i].rfind("/*").unwrap())..at]
            .contains("BAD"),
        "the comment of f names the error it hands on:\n{h}"
    );
}

/// A function a host alone calls keeps the body it had: the elements go into the host's buffer
/// as they are made, and a call that asks for the length stops there.
#[test]
fn an_export_that_fills_the_hosts_buffer_is_what_it_was() {
    let filled = "export fn f(n: i32) -> [i32]! { result n result[0] = 1 }";
    let alone = compile_to_rust(filled).unwrap();
    let called = compile_to_rust(&format!(
        "{filled}\nexport fn g(n: i32) -> i32! {{ let xs = try f(n) return len(xs) }}"
    ))
    .unwrap();
    let at = |rust: &str| {
        let from = rust.find("fn ml_fn_f(").expect("its body");
        let to = from + rust[from..].find("\n\n").expect("the end of its adapter");
        rust[from..to].to_string()
    };
    assert_eq!(at(&alone), at(&called));
    assert!(!alone.contains("ml_ls_"), "{alone}");
    says(&called, &["fn ml_ls_f("]);
}

/// The C signature does not say which form was written.
#[test]
fn the_two_forms_have_one_signature() {
    let decl = |stmts: &str| {
        let ir = compile_to_ir(&format!("export fn f(xs: [f64]) -> [f64]! {{ {stmts} }}")).unwrap();
        let line = |text: String| {
            let line = text.lines().find(|l| l.contains("mlx_f("));
            line.expect("the declaration").to_string()
        };
        (
            line(emit_c_header(&ir, "m")),
            line(emit_delphi_unit(&ir, "m")),
        )
    };
    assert_eq!(decl("return xs"), decl("result len(xs)"));
    says(&decl("return xs").0, &["double* ml_buf", "int32_t ml_cap"]);
}
