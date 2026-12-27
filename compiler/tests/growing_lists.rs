//! `push(xs, v)` — what is refused, what the analyses see and what a module carries for it
//! (`SPEC-growing-lists`).
//!
//! The values, the memory and the statuses are measured through a loaded module in
//! `hosts/rust-oracle/tests/growing_lists.rs` and `module_lists.rs`. A message that recommends a
//! form is paired with that form compiling.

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
         const LIMIT = 9\n\
         fn thousand(n: i32) -> i32 {{ return n * 1000 }}\n\
         fn sum(xs: [i32]) -> i32! {{\n\
           let mut t = 0 for i in 0..len(xs) {{ t = t + xs[i] }} return t\n\
         }}\n\
         fn twice(xs: [i32]) -> [i32]! {{\n\
           let mut ys = xs for i in 0..len(xs) {{ push(ys, xs[i]) }} return ys\n\
         }}\n\
         export fn f(stock: [i32], rates: [f64], s: string, n: i32) -> i32! {{\n{stmts}\n}}"
    )
}

#[test]
fn a_push_stands_where_a_statement_does() {
    for stmts in [
        "let mut xs = [0; 0] push(xs, n) return len(xs)",
        "let mut xs = [0.0; 0] push(xs, rates[0]) push(xs, 1.5) return len(xs)",
        "let mut xs = [false; 0] push(xs, n > 3) push(xs, s == \"a\") return len(xs)",
        "let mut xs = [7; n] push(xs, 1) return len(xs)",
        "let mut xs = stock push(xs, 1) return len(xs)",
        "let mut xs = try twice(stock) push(xs, 1) return len(xs)",
        "let mut xs = [0; 0] for i in 0..n { push(xs, i) } return try sum(xs)",
        "let mut xs = [0; 0] if n > 1 { push(xs, 1) } else { push(xs, 2) } return xs[0]",
        "let mut xs = [1; 1] while len(xs) < n { push(xs, len(xs)) } return xs[0]",
        "let mut xs = [1; 1] push(xs, xs[0]) push(xs, LIMIT) push(xs, thousand(n)) return xs[2]",
        "let mut xs = [1; 1] push(xs, if n > 1 { n } else { 0 }) return xs[1]",
        // A name is a name: a local may be called `push`, and nothing separates two statements.
        "let mut push = [0; 0] push(push, n) return len(push)",
        "let mut xs = [0; 0] let a = n push(xs, a) push(xs, a) return a",
    ] {
        accepted(&body(stmts));
    }
    // After `result n`, where making a list is allowed too.
    accepted(
        "export fn g(n: i32) -> [i32]! {\n\
           result n let mut xs = [0; 0] for i in 0..n { push(xs, i) result[i] = xs[i] }\n\
         }",
    );
}

/// §2.3. Each says what to write instead, and that compiles.
#[test]
fn what_is_refused_says_what_to_write() {
    for (stmts, parts, instead) in [
        (
            "let xs = [0; 0] push(xs, 1) return 0",
            &["'xs'", "immutable", "`let mut xs"][..],
            "let mut xs = [0; 0] push(xs, 1) return 0",
        ),
        (
            "push(stock, 1) return 0",
            &[
                "'stock'",
                "borrow",
                "`let mut left = stock`",
                "`push(left, …)`",
            ],
            "let mut left = stock push(left, 1) return 0",
        ),
        (
            "let mut xs = [0; 0] let k = push(xs, 1) return 0",
            &[
                "`push(xs, value)`",
                "gives no value",
                "statement of its own",
            ],
            "let mut xs = [0; 0] push(xs, 1) let k = len(xs) return 0",
        ),
        (
            "let mut xs = [0; 0] return push(xs, 1)",
            &["gives no value"],
            "let mut xs = [0; 0] push(xs, 1) return 0",
        ),
        (
            "let mut xs = [0; 0] try push(xs, 1) return 0",
            &["`push(xs, value)`", "without `try`"],
            "let mut xs = [0; 0] push(xs, 1) return 0",
        ),
        (
            "let mut xs = [0; 0] xs.push(1) return 0",
            &["`push(xs, value)`"],
            "let mut xs = [0; 0] push(xs, 1) return 0",
        ),
        (
            "let mut xs = [0; 0] xs = xs + [1] return 0",
            &["`push(xs, value)`"],
            "let mut xs = [0; 0] push(xs, 1) return 0",
        ),
        (
            "let mut xs = [] push(xs, 1) return 0",
            &["`[0; 0]`", "`push(xs, value)`"],
            "let mut xs = [0; 0] push(xs, 1) return 0",
        ),
        (
            "let mut xs = [1, 2] return 0",
            &["`[0; 0]`", "`push(xs, value)`"],
            "let mut xs = [0; 0] push(xs, 1) push(xs, 2) return 0",
        ),
        (
            "push(xs, 1) return 0",
            &["unknown name 'xs'", "`let mut xs = [0; 0]`"],
            "let mut xs = [0; 0] push(xs, 1) return 0",
        ),
        (
            "let mut xs = [0; 0] push(xs) return 0",
            &["a list and one value", "found 1"],
            "let mut xs = [0; 0] push(xs, 1) return 0",
        ),
        (
            "let mut xs = [0; 0] push(xs, 1, 2) return 0",
            &["a list and one value", "found 3"],
            "let mut xs = [0; 0] push(xs, 1) push(xs, 2) return 0",
        ),
        (
            "let mut xs = [0; 0] push(n, xs) return 0",
            &["'n' is i32, not a list", "list comes first"],
            "let mut xs = [0; 0] push(xs, n) return 0",
        ),
        (
            "let mut xs = [0; 0] push(1, xs) return 0",
            &["name of a list", "comes first"],
            "let mut xs = [0; 0] push(xs, 1) return 0",
        ),
        (
            "push(LIMIT, 1) return 0",
            &["name of a list"],
            "let mut xs = [0; 0] push(xs, LIMIT) return 0",
        ),
        (
            "push([0; 0], 1) return 0",
            &["name of a list"],
            "let mut xs = [0; 0] push(xs, 1) return 0",
        ),
        (
            "push(s, 1) return 0",
            &["'s' is string, not a list"],
            "let mut xs = [0; 0] push(xs, byte_len(s)) return 0",
        ),
        (
            "let mut xs = [0; 0] push(xs, 1.5) return 0",
            &["'xs'", "i32", "f64"],
            "let mut xs = [0; 0] push(xs, 1.5 as i32) return 0",
        ),
        (
            "let mut xs = [0.0; 0] push(xs, n) return 0",
            &["'xs'", "i32", "f64", "implicit"],
            "let mut xs = [0.0; 0] push(xs, n as f64) return 0",
        ),
        (
            "let mut xs = [0; 0] push(xs, stock) return 0",
            &["'xs'", "i32", "one element"],
            "let mut xs = [0; 0] for i in 0..len(stock) { push(xs, stock[i]) } return 0",
        ),
        (
            "let mut xs = [\"\"; 0] push(xs, s) return 0",
            &["i32, f64 or bool"],
            "let mut xs = [0; 0] push(xs, byte_len(s)) return 0",
        ),
        (
            "let mut xs = [0; 0] push(xs, sum(stock)) return 0",
            &["try"],
            "let mut xs = [0; 0] let t = try sum(stock) push(xs, t) return 0",
        ),
    ] {
        let msg = refusal(&body(stmts));
        says(&msg, parts);
        accepted(&body(instead));
    }
}

/// A helper is lent the list it is given, and cannot make it longer (D16).
#[test]
fn a_helper_does_not_grow_what_it_is_given() {
    says(
        &refusal(
            "fn add(xs: [i32], v: i32)! { push(xs, v) }\n\
             export fn f(n: i32) -> i32! { let mut a = [0; 0] try add(a, n) return len(a) }",
        ),
        &["'add'", "'xs'", "READ-ONLY"],
    );
    accepted(
        "fn added(xs: [i32], v: i32) -> [i32]! { let mut left = xs push(left, v) return left }\n\
         export fn f(n: i32) -> i32! { let mut a = [0; 0] a = try added(a, n) return len(a) }",
    );
}

#[test]
fn a_function_that_pushes_needs_the_mark() {
    let src = |ret: &str| {
        format!("export fn f(n: i32) -> {ret} {{ let mut xs = [0; 0] push(xs, n) return n }}")
    };
    says(&refusal(&src("i32")), &["'f'", "memory", "`-> i32!`"]);
    accepted(&src("i32!"));
}

/// The module's own `push` is the one that is called, as with `min`.
#[test]
fn a_module_with_its_own_push_keeps_it() {
    let own = |def: &str, stmts: &str| {
        format!("{def}\nexport fn f(xs: [i32], n: i32) -> i32! {{ {stmts} }}")
    };
    let gives = "fn push(a: i32, b: i32) -> i32 { return a - b }";
    let checks = "fn push(xs: [i32], v: i32)! { let a = xs[v] }";
    let exported = "export fn push(a: i32, b: i32) -> i32 { return a - b }";
    accepted(&own(gives, "return push(n, 1) + push(1, n)"));
    accepted(&own(exported, "return push(n, 1)"));
    accepted(&own(checks, "try push(xs, n) return n"));
    // The built-in is out of reach there, even where it would fit.
    says(
        &refusal(&own(gives, "let mut ys = [0; 0] push(ys, n) return n")),
        &["'push' returns i32", "nothing here receives it"],
    );
    says(
        &refusal(&own(checks, "let mut ys = [0; 0] push(ys, n) return n")),
        &["`try push(…)`"],
    );
    for src in [
        own(gives, "return push(n, 1)"),
        own(checks, "try push(xs, n) return n"),
    ] {
        assert!(!compile_to_rust(&src).unwrap().contains("MlList"), "{src}");
    }
}

/// Whether the header and the unit declare `name`.
#[track_caller]
fn declares(src: &str, name: &str) -> (bool, bool) {
    let ir = compile_to_ir(src).unwrap_or_else(|e| panic!("{e}\n{src}"));
    (
        emit_c_header(&ir, "m").contains(&format!("#define {name} ")),
        emit_delphi_unit(&ir, "m").contains(&format!("  {name} = ")),
    )
}

/// Each construct stands ONLY in the value, so an analysis that does not look there gives the
/// wrong answer — or, for a helper, Rust that does not build.
#[test]
fn the_analyses_look_inside_the_value() {
    let alone = |e: &str| {
        format!(
            "fn thousand(n: i32) -> i32 {{ return n * 1000 }}\n\
             export fn f(stock: [i32], s: string, n: i32) -> i32! {{\n\
               let mut xs = [0; 0] push(xs, {e}) return 0\n\
             }}"
        )
    };
    let index = "ML_ST_INDEX_OUT_OF_RANGE";
    let overflow = "ML_ST_OVERFLOW";
    let memory = "ML_ST_OUT_OF_MEMORY";
    for (e, name, want) in [
        // Unlike writing an element, a push alone is never out of range.
        ("n", index, false),
        ("n", overflow, false),
        ("n", memory, true),
        ("stock[0]", index, true),
        ("n + 1", overflow, true),
        ("thousand(n)", overflow, true),
    ] {
        assert_eq!(declares(&alone(e), name), (want, want), "{e}: {name}");
    }
    let rust = compile_to_rust(&alone("thousand(n)")).unwrap();
    says(&rust, &["fn ml_ck_thousand(", "match ml_ck_thousand("]);
    for (e, helper) in [
        ("floor(n as f64 / 2.0) as i32", "fn ml_floor("),
        ("byte_len(s)", "fn ml_slen("),
    ] {
        assert!(!compile_to_rust(&alone("n")).unwrap().contains(helper));
        says(&compile_to_rust(&alone(e)).unwrap(), &[helper]);
    }
    let of_bool = |e: &str| alone(e).replace("[0; 0]", "[false; 0]");
    says(
        &compile_to_rust(&of_bool("s == \"a\"")).unwrap(),
        &["fn ml_streq("],
    );
    says(
        &compile_to_rust(&of_bool("byte_slice(s, 0, 1) == \"a\"")).unwrap(),
        &["fn ml_subeq("],
    );
    says(&refusal(&of_bool("s == \"\u{AC00}\"")), &["non-ASCII"]);
    // Recursion through the value, and a call to nothing.
    says(
        &refusal(
            "fn a(n: i32) -> i32! { let mut xs = [0; 0] push(xs, b(n)) return 0 }\n\
             fn b(n: i32) -> i32 { return c(n) }\n\
             fn c(n: i32) -> i32 { return b(n) }\n\
             export fn f(n: i32) -> i32! { return try a(n) }",
        ),
        &["recurs"],
    );
    says(&refusal(&alone("nothing(n)")), &["nothing"]);
}

/// The capacity of a list and the code that uses it are only in a module that pushes. (The bytes
/// of every golden and example are compared elsewhere.)
#[test]
fn a_module_that_does_not_push_carries_no_capacity() {
    let rust = |stmts: &str| {
        compile_to_rust(&format!(
            "export fn f(xs: [i32], n: i32) -> i32! {{ let mut ys = xs {stmts} return len(ys) }}"
        ))
        .unwrap()
    };
    let (without, with) = (rust("ys[0] = n"), rust("push(ys, n)"));
    for part in [", cap: i32 }", ", cap: len", "fn push("] {
        assert!(!without.contains(part), "{part}");
    }
    says(&with, &["fn push(", "ys.push("]);
    // No marker of the template is left in either.
    for src in [&without, &with] {
        for marker in ["@FIELD@", "@NONE@", "@ALL@", "@PUSH@"] {
            assert!(!src.contains(marker), "{marker}");
        }
    }
}
