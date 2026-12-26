//! Lists that live inside the module — what is refused, and what the analyses see
//! (`SPEC-module-lists`).
//!
//! The values, the memory and the statuses are measured through a loaded module in
//! `hosts/rust-oracle/tests/module_lists.rs`. A message that recommends a form is paired with that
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

/// `f(stock: [i32], rates: [f64], s: string, n: i32) -> i32!`, with a few functions to call.
fn body(stmts: &str) -> String {
    format!(
        "error BAD = 1\n\
         fn thousand(n: i32) -> i32 {{ return n * 1000 }}\n\
         fn sum(xs: [i32]) -> i32! {{\n\
           let mut t = 0 for i in 0..len(xs) {{ t = t + xs[i] }} return t\n\
         }}\n\
         export fn f(stock: [i32], rates: [f64], s: string, n: i32) -> i32! {{\n{stmts}\n}}"
    )
}

#[test]
fn a_list_stands_where_the_spec_says() {
    for stmts in [
        "let xs = [0; n] return len(xs)",
        "let mut xs = [0; n] xs[0] = 1 return xs[0]",
        "let xs = [0.5; 3] return xs[0] as i32",
        "let mut on = [false; len(stock)] on[n] = !on[n] if on[n] { return 1 } return 0",
        "let xs = [stock[0] * 2; thousand(n) + 1] return try sum(xs)",
        "let mut xs = stock xs[n] = xs[n] - 1 return try sum(xs)",
        "let xs = stock let ys = xs return ys[0]",
        "let mut xs = stock xs = [7; n] xs = stock xs = xs return xs[0]",
        "if n > 0 { let mut xs = [0; n] xs[0] = 3 return xs[0] } return 0",
        "for i in 0..n { let xs = [i; i] if len(xs) > 9 { fail BAD } } return 0",
        "let mut xs = [0; n] while xs[0] < 9 { xs[0] = xs[0] + 1 } return xs[0]",
        // Two blocks may use one name for two things.
        "if n > 0 { let xs = [0; n] return len(xs) } if n < 0 { let xs = 1 return xs } return 0",
        // `result` names the returned array only in a function that returns one (DP-R7).
        "let mut result = [0; n] result[0] = 4 return result[0]",
    ] {
        accepted(&body(stmts));
    }
    // Every kind of function that has the `!`, and the constants a length is usually made of.
    accepted(
        "export const SLOTS = 4\n\
         const EMPTY = -1\n\
         error BAD = 1\n\
         fn check(xs: [i32])! { let mut seen = [false; SLOTS] seen[xs[0]] = true }\n\
         fn both(n: i32) -> (a: i32, b: i32)! { let xs = [n; 2] return (xs[0], xs[1]) }\n\
         fn text(n: i32) -> string! { let xs = [n; 2] return xs[1] as string }\n\
         export fn through(xs: [i32], out k: i32) -> i32! { let ys = [EMPTY; SLOTS] k = ys[0] return 1 }\n\
         export fn whole(xs: [i32]) -> string! { try check(xs) return try text(xs[0]) + \"!\" }\n\
         export fn copy(xs: [i32]) -> [i32]! {\n\
           let mut ys = xs ys[0] = EMPTY\n\
           result len(ys)\n\
           for i in 0..len(ys) { result[i] = ys[i] }\n\
         }",
    );
}

/// §2.6, the forms this work opens. Each says what to write instead, and that compiles.
#[test]
fn what_is_refused_says_what_to_write() {
    for (stmts, parts, instead) in [
        (
            "let xs = [0; n] xs[0] = 1 return 0",
            &["'xs'", "`let mut xs"][..],
            "let mut xs = [0; n] xs[0] = 1 return 0",
        ),
        (
            "stock[0] = 1 return 0",
            &["'stock'", "borrow", "`let mut left = stock`"],
            "let mut left = stock left[0] = 1 return 0",
        ),
        (
            "return try sum([0; n])",
            &["`[value; length]`", "name"],
            "let xs = [0; n] return try sum(xs)",
        ),
        (
            "return len([0; n])",
            &["`[value; length]`", "name"],
            "let xs = [0; n] return len(xs)",
        ),
        (
            "let xs = [1, 2, 3] return 0",
            &["`[value; length]`", "one at a time"],
            "let mut xs = [0; 3] xs[0] = 1 return 0",
        ),
        (
            "let xs = [] return 0",
            &["`[value; length]`"],
            "let xs = [0; 0] return 0",
        ),
        (
            "let xs = [5] return 0",
            &["`[value; length]`"],
            "let xs = [5; 1] return 0",
        ),
        (
            "let mut xs = [0; n] xs[0] += 1 return 0",
            &["compound assignment", "`xs[…] = xs[…] + …`"],
            "let mut xs = [0; n] xs[0] = xs[0] + 1 return 0",
        ),
    ] {
        says(&refusal(&body(stmts)), parts);
        accepted(&body(instead));
    }
}

#[test]
fn the_types_of_a_list_are_checked() {
    for (stmts, parts) in [
        (
            "let xs = [\"\"; n] return 0",
            &["i32, f64 or bool", "string"][..],
        ),
        (
            "let xs = [stock; n] return 0",
            &["i32, f64 or bool", "[i32]"],
        ),
        ("let xs = [0; 1.5] return 0", &["length", "i32", "f64"]),
        ("let xs = [0; stock] return 0", &["length", "i32", "[i32]"]),
        (
            "let mut xs = [0; n] xs[0] = 1.5 return 0",
            &["'xs'", "elements of type i32", "f64"],
        ),
        (
            "let mut xs = [0; n] xs[0.0] = 1 return 0",
            &["index must be i32", "f64"],
        ),
        (
            "let mut xs = [0; n] xs[-1] = 1 return 0",
            &["-1", "negative"],
        ),
        (
            "let mut xs = [0; n] xs = rates return 0",
            &["cannot assign [f64]", "[i32]"],
        ),
        (
            "let mut xs = [0; n] xs = 3 return 0",
            &["cannot assign i32", "[i32]"],
        ),
        // A name is given another list only where it was given its first: a borrowed array is
        // not, and nor is what a loop counts with.
        ("stock = [0; n] return 0", &["'stock'", "parameter"]),
        ("let xs = [0; n] xs = stock return 0", &["'xs'", "let mut"]),
        ("for i in 0..n { i[0] = 1 } return 0", &["'i' is i32"]),
        (
            "let mut k = 0 k = stock return 0",
            &["cannot assign [i32]", "i32"],
        ),
        (
            "let mut k = 0 k = [0; n] return 0",
            &["cannot assign [i32]", "i32"],
        ),
        ("let mut k = 0 k[0] = 1 return 0", &["'k' is i32"]),
        ("s[0] = 1 return 0", &["'s' is a string"]),
        ("ys[0] = 1 return 0", &["'ys'", "let mut"]),
        ("let xs = xs return 0", &["unknown variable 'xs'"]),
        ("let xs = [xs[0]; 1] return 0", &["unknown name 'xs'"]),
        (
            "let stock = [0; n] return 0",
            &["'stock' is already in scope"],
        ),
        (
            "let xs = stock if xs == stock { return 1 } return 0",
            &["element by element"],
        ),
        ("let xs = stock return xs + xs", &["[i32]"]),
        ("let xs = stock return xs", &["[i32]"]),
        // The copy of a string is not what `=` does.
        ("let mut t = s return 0", &["local 't'", "string"]),
    ] {
        says(&refusal(&body(stmts)), parts);
    }
    // The memory a list needs is no reason against a text local any more (§2.6).
    let text = refusal(&body("let t = s return 0"));
    assert!(!text.contains("allocator"), "{text}");
}

/// A constant is a value and not a list; nor may a list hide one.
#[test]
fn a_constant_is_not_a_list() {
    let with = |stmts: &str| format!("const CAP = 3\n{}", body(stmts));
    says(
        &refusal(&with("CAP[0] = 1 return 0")),
        &["'CAP'", "constant"],
    );
    says(
        &refusal(&with("let CAP = [0; n] return 0")),
        &["'CAP'", "constant"],
    );
    accepted(&with("let xs = [CAP; CAP] return xs[CAP - 1]"));
}

/// Making a list and copying one can run out of memory, and only a `!` can say so.
#[test]
fn a_function_that_makes_a_list_needs_the_mark() {
    for stmts in [
        "let ys = [0; 4] return len(ys)",
        "let ys = xs return len(ys)",
        "if len(xs) > 3 { let mut ys = xs return len(ys) } return 0",
        "for i in 0..3 { let ys = [i; i] } return 0",
    ] {
        for (kind, name) in [("export fn", "g"), ("fn", "g")] {
            let src = |ret: &str| format!("{kind} {name}(xs: [i32]) -> {ret} {{ {stmts} }}");
            says(
                &refusal(&src("i32")),
                &["'g'", "makes the list 'ys'", "memory", "`-> i32!`"],
            );
            accepted(&src("i32!"));
        }
    }
    // An internal text needs it as well: that it runs inside a call that can fail is not a `!`.
    let src = |ret: &str| {
        format!(
            "fn t(n: i32) -> {ret} {{ let ys = [n; 2] return len(ys) as string }}\n\
             export fn f(n: i32) -> string! {{ return try t(n) }}"
        )
    };
    says(&refusal(&src("string")), &["'t'", "memory", "`-> string!`"]);
    accepted(&src("string!"));
    // The parameter alone asks for nothing.
    accepted("export fn g(xs: [i32]) -> i32 { return len(xs) }");
}

/// Acceptance K. A list's length has no name the author could want; a parameter's has one,
/// because the host passes it.
#[test]
fn the_length_of_a_list_takes_no_name() {
    accepted(&body(
        "let xs = [0; n] let xs_len = 3 return xs_len + len(xs)",
    ));
    accepted(&body("let xs_len = 3 let xs = [0; xs_len] return len(xs)"));
    says(
        &refusal(&body("let stock_len = 3 return stock_len")),
        &["length of the array parameter 'stock'"],
    );
}

/// `;` is new, and means something only inside `[value; length]`.
#[test]
fn a_semicolon_ends_no_statement() {
    for src in [
        "export fn f(x: i32) -> i32 { let y = x; return y }",
        "export fn f(x: i32) -> i32 { return x; }",
        "export fn f(x: i32) -> i32! { let mut xs = [0; x]; return 0 }",
        "export fn f(x: i32) -> i32 { if x > 0 { return 1 }; return x }",
    ] {
        says(&refusal(src), &["`;`", "nothing separates statements"]);
        accepted(&src.replace("; ret", " ret").replace("x; }", "x }"));
    }
    // Between functions as well, where no statement stands.
    says(
        &refusal("export fn f(x: i32) -> i32 { return x };"),
        &["`;`"],
    );
}

fn declares(src: &str, name: &str) -> (bool, bool) {
    let ir = compile_to_ir(src).unwrap_or_else(|e| panic!("{e}\n{src}"));
    (
        emit_c_header(&ir, "m").contains(&format!("#define {name} ")),
        emit_delphi_unit(&ir, "m").contains(&format!("  {name} = ")),
    )
}

/// Acceptance E: a module names `-4` in both bindings exactly when it can answer it.
#[test]
fn the_bindings_declare_out_of_memory_exactly_when_a_list_is_made() {
    const OOM: &str = "ML_ST_OUT_OF_MEMORY";
    for (stmts, can) in [
        ("let xs = [0; n] return 0", true),
        ("let xs = stock return 0", true),
        (
            "for i in 0..n { if i > 3 { let xs = stock } } return 0",
            true,
        ),
        (
            "while n > 3 { let mut k = 0 let xs = [0; n] } return 0",
            true,
        ),
        ("return try sum(stock)", false),
        ("let mut k = n k = k + stock[0] return k", false),
    ] {
        assert_eq!(declares(&body(stmts), OOM), (can, can), "{stmts}");
    }
    // Through a helper: only what makes the list says so, and that is enough for the module.
    assert_eq!(
        declares(
            "fn g(n: i32) -> i32! { let xs = [0; n] return 0 }\n\
             export fn f(n: i32) -> i32! { return try g(n) }",
            OOM
        ),
        (true, true)
    );
    let ir = compile_to_ir(&body("let xs = [0; n] return 0")).unwrap();
    says(
        &emit_c_header(&ir, "m"),
        &["#define ML_ST_OUT_OF_MEMORY (-4)"],
    );
    says(&emit_delphi_unit(&ir, "m"), &["ML_ST_OUT_OF_MEMORY = -4;"]);
}

/// Acceptance J. Each construct stands ONLY in a part of a list statement, so an analysis that
/// does not look there gives the wrong answer — or, for a helper, Rust that does not build.
#[test]
fn the_analyses_look_inside_list_statements() {
    // `<E>` is an i32 expression: the first value, the length, an index and a written value.
    const PLACES: [&str; 4] = [
        "let xs = [<E>; 2] return 0",
        "let xs = [0; <E>] return 0",
        "let mut xs = [0; 9] xs[<E>] = 1 return 0",
        "let mut xs = [0; 9] xs[0] = <E> return 0",
    ];
    let index = "ML_ST_INDEX_OUT_OF_RANGE";
    let overflow = "ML_ST_OVERFLOW";
    for place in PLACES {
        let with = |e: &str| body(place).replace("<E>", e);
        let quiet = body(place).replace("<E>", "3");
        // Writing an element can be out of range whatever the index is.
        let writes = place.contains("xs[");
        assert!(
            declares(&with("3"), index).0,
            "{place}: `sum` reads an array"
        );
        let alone = |e: &str| {
            format!(
                "fn thousand(n: i32) -> i32 {{ return n * 1000 }}\n\
                 export fn f(stock: [i32], s: string, n: i32) -> i32! {{ {} }}",
                place.replace("<E>", e)
            )
        };
        assert_eq!(declares(&alone("n"), index), (writes, writes), "{place}");
        assert_eq!(declares(&alone("stock[0]"), index), (true, true), "{place}");
        assert_eq!(declares(&alone("n"), overflow), (false, false), "{place}");
        assert_eq!(declares(&alone("n + 1"), overflow), (true, true), "{place}");
        // The helper overflows for this caller, and the copy that says so is emitted and called.
        assert_eq!(
            declares(&alone("thousand(n)"), overflow),
            (true, true),
            "{place}"
        );
        let rust = compile_to_rust(&alone("thousand(n)")).unwrap();
        says(&rust, &["fn ml_ck_thousand(", "match ml_ck_thousand("]);
        // The helpers of the runtime are emitted for whoever calls them.
        for (e, helper) in [
            ("floor(n as f64 / 2.0) as i32", "fn ml_floor("),
            ("byte_len(s)", "fn ml_slen("),
        ] {
            assert!(!compile_to_rust(&quiet).unwrap().contains(helper));
            says(&compile_to_rust(&with(e)).unwrap(), &[helper]);
        }
        // A call to nothing, and a fallible one without its `try`.
        says(&refusal(&with("nothing(n)")), &["nothing"]);
        says(&refusal(&with("sum(stock)")), &["try"]);
    }
    // The same for the two that are asked of a bool.
    for place in [
        "let xs = [<E>; 2] return 0",
        "let mut xs = [false; 9] xs[0] = <E> return 0",
    ] {
        let with = |e: &str| body(place).replace("<E>", e);
        says(
            &compile_to_rust(&with("s == \"a\"")).unwrap(),
            &["fn ml_streq("],
        );
        says(
            &compile_to_rust(&with("byte_slice(s, 0, 1) == \"a\"")).unwrap(),
            &["fn ml_subeq("],
        );
        says(&refusal(&with("s == \"\u{AC00}\"")), &["non-ASCII"]);
    }
}

/// A module that makes no list carries nothing for one. (The bytes of every golden and example
/// are compared elsewhere.)
#[test]
fn a_module_without_a_list_carries_no_list_runtime() {
    for name in ["MlList", "HeapAlloc", "kernel32"] {
        let without = compile_to_rust(&body("return try sum(stock)")).unwrap();
        assert!(!without.contains(name), "{name}");
        let with = compile_to_rust(&body("let xs = stock return 0")).unwrap();
        assert!(with.contains(name), "{name}");
    }
}
