//! `for i in a..b { … }` — what is refused, and what the analyses see (`SPEC-for-range`).
//!
//! The values are measured through a loaded module in `hosts/rust-oracle/tests/for_range.rs`.
//! Every message that recommends a form is paired with that form compiling: a recommendation
//! nobody compiled is how a diagnostic sends an author into a second refusal.

use mlc::header::{emit_c_header, emit_delphi_unit};
use mlc::{compile_to_ir, compile_to_rust};

/// The message `src` is refused with.
fn refusal(src: &str) -> String {
    match compile_to_ir(src) {
        Ok(_) => panic!("this must be refused:\n{src}"),
        Err(e) => e.to_string(),
    }
}

/// A body of `f(n: i32, k: i32, xs: [i32], x: f64) -> i32!`.
fn body(stmts: &str) -> String {
    format!(
        "export fn f(n: i32, k: i32, xs: [i32], x: f64) -> i32! {{ let mut t = 0 {stmts} return t }}"
    )
}

fn accepted(stmts: &str) {
    if let Err(e) = compile_to_ir(&body(stmts)) {
        panic!("`{stmts}` must compile: {e}");
    }
}

#[test]
fn a_range_lowers_to_a_rust_range() {
    let rust = compile_to_rust(&body("for i in 0..n { t = t + i }")).expect("compile");
    assert!(
        rust.lines().any(|l| l.trim().starts_with("for i in ")),
        "{rust}"
    );
    // The step is the language's, not a statement in the module that could overflow.
    assert!(!rust.contains("while "), "{rust}");
}

/// **Acceptance D**, the refusals of 2.3 — and the form each one recommends.
#[test]
fn a_range_known_to_run_backwards_is_refused() {
    for header in ["5..2", "0..-1", "n..0", "n - 1..0", "n..-3", "len(xs)..0"] {
        let msg = refusal(&body(&format!("for i in {header} {{ t = t + 1 }}")));
        assert!(
            msg.contains("backwards") && msg.contains("while"),
            "{header}: {msg}"
        );
    }
    // Known through constants is still known.
    let msg = refusal(
        "const HI = 2\nconst LO = 5\nexport fn f() -> i32 { let mut t = 0 \
         for i in LO..HI { t = t + 1 } return t }",
    );
    assert!(msg.contains("5..2"), "{msg}");

    for header in [
        "0..0", "3..3", "-3..0", "-3..-1", "0..5", "n..1", "0..n", "k..n",
    ] {
        accepted(&format!("for i in {header} {{ t = t + 1 }}"));
    }
    // A limit set to zero is a setting, not a mistake.
    compile_to_ir(
        "const TIERS = 0\nexport fn f() -> i32 { let mut t = 0 \
         for i in 0..TIERS { t = t + 1 } return t }",
    )
    .expect("an empty range between constants must compile");
}

#[test]
fn an_inclusive_range_is_refused_with_the_form_that_works() {
    let msg = refusal(&body("for i in 1..=n { t = t + i }"));
    assert!(msg.contains("..=") && msg.contains("+ 1"), "{msg}");
    accepted("for i in 1..n + 1 { t = t + i }");
}

#[test]
fn walking_the_elements_is_refused_with_the_form_that_works() {
    let msg = refusal(&body("for v in xs { t = t + v }"));
    assert!(
        msg.contains("for i in 0..len(xs)") && msg.contains("xs[i]"),
        "{msg}"
    );
    accepted("for i in 0..len(xs) { t = t + xs[i] }");
    // Not an array's name: the message must not invent one.
    let msg = refusal(&body("for v in range(n) { t = t + v }"));
    assert!(msg.contains("for i in 0..n"), "{msg}");
    assert!(!msg.contains("range(n)["), "{msg}");
}

#[test]
fn other_spellings_of_a_loop_are_told_the_one_that_exists() {
    for stmts in [
        "for (let i = 0; i < n; i = i + 1) { }",
        "for let i = 0; i < n { }",
        "for i = 0 { }",
        "for i { }",
        "foreach v in xs { }",
        "for { }",
    ] {
        let msg = refusal(&body(stmts));
        assert!(msg.contains("for i in 0..n"), "`{stmts}`: {msg}");
    }
}

#[test]
fn the_bounds_must_be_i32() {
    for (header, found) in [
        ("0..x", "f64"),
        ("x..n", "f64"),
        ("0..n < 5", "bool"),
        ("0.0..n", "f64"),
    ] {
        let msg = refusal(&body(&format!("for i in {header} {{ }}")));
        assert!(
            msg.contains("i32") && msg.contains(found),
            "{header}: {msg}"
        );
    }
}

/// `..` exists only in the header and in the brackets of a part of an array
/// (`growing_lists.rs`). Everywhere else the old, helpful refusal stands.
#[test]
fn a_range_anywhere_else_is_still_named_as_one() {
    for src in [
        "export fn f(a: i32, b: i32) -> i32 { let x = a..b return a }",
        "export fn f(a: i32) -> i32 { return a..3 }",
        "export fn f(a: i32) -> i32 { let x = 0..3 return a }",
        "export fn f(a: i32) -> i32 { return f(0..a) }",
        "export fn f(a: i32) -> i32 { while 0..a { } return a }",
        "export fn f(a: i32) -> i32 { .. return a }",
    ] {
        let msg = refusal(src);
        assert!(
            msg.contains("range") && msg.contains("byte_slice(s, from, to)"),
            "{src}\n  {msg}"
        );
    }
    let msg = refusal(&body("for i in 0...n { }"));
    assert!(msg.contains("two dots"), "{msg}");
}

/// The variable is a new, fixed name that ends with the body.
#[test]
fn the_variable_cannot_be_assigned_and_does_not_outlive_the_body() {
    let msg = refusal(&body("for i in 0..n { i = i + 1 }"));
    assert!(msg.contains("'i'") && msg.contains("assign"), "{msg}");
    assert!(
        !msg.contains("let mut i"),
        "a loop variable cannot be declared `let mut`: {msg}"
    );
    let msg = refusal(&body("for i in 0..n { } t = i"));
    assert!(msg.contains("unknown variable 'i'"), "{msg}");
    // It is not in scope in its own bounds either.
    let msg = refusal(&body("for i in 0..i { }"));
    assert!(msg.contains("unknown variable 'i'"), "{msg}");

    accepted("for i in 0..n { t = t + i } for i in 0..k { t = t + i }");
    accepted("for i in 0..n { for j in 0..i { t = t + j } }");
    let msg = refusal(&body("for i in 0..n { for i in 0..k { } }"));
    assert!(msg.contains("already in scope"), "{msg}");
}

/// **Acceptance D**, the names. Each is refused for a `let` for its own reason; the loop
/// variable must be refused for the same one, because both are written raw into the generated
/// module. The prototype accepted every one of these.
#[test]
fn the_variable_obeys_every_rule_a_let_obeys() {
    // (name, prologue, signature)
    let plain = "export fn f(n: i32) -> i32";
    let fallible = "export fn f(n: i32) -> i32!";
    let array_in = "export fn f(n: i32, xs: [i32]) -> i32";
    let mut reasons = Vec::new();
    for (name, prologue, signature) in [
        ("n", "", plain),
        ("RATE", "const RATE = 3\n", plain),
        ("match", "", plain),
        ("ml_x", "", plain),
        ("mlx_x", "", plain),
        ("__x", "", plain),
        ("Ok", "", plain),
        ("None", "", plain),
        ("out_value", "", fallible),
        ("xs_len", "", array_in),
    ] {
        let of = |stmt: &str| refusal(&format!("{prologue}{signature} {{ {stmt} return 0 }}"));
        let for_let = of(&format!("let {name} = 1"));
        let for_try = refusal(&format!(
            "{prologue}fn g(a: i32) -> i32! {{ return a }}\n{} {{ let {name} = try g(1) return 0 }}",
            signature.trim_end_matches('!').to_owned() + "!"
        ));
        let for_loop = of(&format!("for {name} in 0..3 {{ }}"));
        assert_eq!(for_let, for_loop, "'{name}'");
        assert_eq!(for_let, for_try, "'{name}' bound by `try`");
        reasons.push(for_let);
    }
    // `result` is owned only by a function that returns an array.
    let array_out = |stmt: &str| {
        refusal(&format!(
            "export fn f(n: i32) -> [i32]! {{ result n {stmt} }}"
        ))
    };
    let for_let = array_out("let result = 1");
    assert_eq!(for_let, array_out("for result in 0..3 { }"));
    reasons.push(for_let);

    // Distinct reasons, or the rows above all measured the same check.
    reasons.sort();
    reasons.dedup();
    assert_eq!(reasons.len(), 11, "{reasons:#?}");
}

/// `for` and `in` did not become keywords.
#[test]
fn a_function_may_still_be_called_for_or_in() {
    compile_to_ir(
        "fn for(a: i32) -> i32 { return a }\nfn in(a: i32) -> i32 { return a }\n\
         export fn f(n: i32) -> i32 { let mut t = 0 for i in for(0)..in(n) { t = t + for(i) } \
         return t }",
    )
    .expect("names, not keywords");
}

#[test]
fn a_loop_does_not_count_as_returning() {
    let msg = refusal("export fn f(n: i32) -> i32 { for i in 0..n { return i } }");
    assert!(msg.contains("return on all paths"), "{msg}");
}

/// **Acceptance E.** `check_result_placement` looked into nested blocks with `if let`, so a
/// statement kind it had not heard of was skipped and nothing failed to compile.
#[test]
fn the_rules_about_result_and_out_reach_into_the_body() {
    let array = |s: &str| {
        refusal(&format!(
            "error E = 1\nfn g(a: i32) -> i32! {{ return a }}\n\
             export fn f(n: i32) -> [i32]! {{ {s} }}"
        ))
    };
    let msg = array("for i in 0..n { result n }");
    assert!(msg.contains("top level"), "{msg}");
    let msg = array("for i in 0..n { if i > 1 { result n } }");
    assert!(msg.contains("top level"), "{msg}");
    let msg = array("for i in 0..n { result[i] = 1 } result n");
    assert!(msg.contains("before"), "{msg}");
    let msg = array("result n for i in 0..n { fail E }");
    assert!(msg.contains("after"), "{msg}");
    let msg = array("result n for i in 0..n { let a = try g(i) }");
    assert!(msg.contains("after"), "{msg}");

    let msg =
        refusal("export fn f(n: i32, out o: i32) -> i32 { for i in 0..n { o = i } return 0 }");
    assert!(msg.contains("'o' is not assigned"), "{msg}");
}

/// **Acceptance E.** What the bindings say about failure comes from walking the statements, so
/// a failure that exists only inside a loop — or only in its bounds — has to be found there.
#[test]
fn the_bindings_name_a_failure_that_exists_only_in_a_loop() {
    /// Whether each binding DECLARES the status. The unit's comments name `-2` whether or not
    /// the module can return it, so looking for the bare name measures nothing.
    fn declared(src: &str, name: &str) -> (bool, bool) {
        let ir = compile_to_ir(src).unwrap_or_else(|e| panic!("{src}\n{e}"));
        let (h, pas) = (emit_c_header(&ir, "m"), emit_delphi_unit(&ir, "m"));
        (
            h.contains(&format!("#define {name} (")),
            pas.contains(&format!("  {name} = ")),
        )
    }
    const OOR: &str = "ML_ST_INDEX_OUT_OF_RANGE";
    const OVERFLOW: &str = "ML_ST_OVERFLOW";
    let with =
        |loops: &str| format!("export fn f(n: i32, xs: [i32]) -> bool! {{ {loops} return true }}");
    for name in [OOR, OVERFLOW] {
        let quiet = with("for i in 0..n { }");
        assert_eq!(declared(&quiet, name), (false, false), "{name}");
    }
    for (loops, name) in [
        ("for i in 0..n { let v = xs[i] }", OOR),
        ("for i in xs[0]..n { }", OOR),
        ("for i in 0..xs[0] { }", OOR),
        ("for i in 0..n { let v = i + 1 }", OVERFLOW),
        ("for i in n - 1..n { }", OVERFLOW),
        ("for i in 0..n + 1 { }", OVERFLOW),
    ] {
        assert_eq!(declared(&with(loops), name), (true, true), "{loops}");
    }

    let ir = compile_to_ir(
        "error E_DEEP = 7\nexport fn f(n: i32) -> bool! { \
         for i in 0..n { if i > 3 { fail E_DEEP } } return true }",
    )
    .expect("compile");
    // The list per function is the header's; the unit declares the constants only.
    let h = emit_c_header(&ir, "m");
    assert!(h.contains("may fail with: ML_M_ERR_E_DEEP"), "{h}");
}

/// The wide-arithmetic analysis treats a call to a function that loops as something that may
/// not come back, whichever loop it is (`SPEC-for-range` 2.2).
#[test]
fn a_helper_with_a_range_loop_is_not_loop_free() {
    let free = |helper: &str| {
        let ir = compile_to_ir(&format!(
            "fn g(n: i32) -> i32 {{ {helper} return n }}\nexport fn f(n: i32) -> i32! {{ return g(n) + 1 }}"
        ))
        .expect("compile");
        mlc::ir::loop_free_functions(&ir).contains("g")
    };
    assert!(free(""));
    assert!(!free("while n < 0 { }"));
    assert!(!free("for i in 0..n { }"));
    assert!(!free("if n > 0 { for i in 0..n { } }"));
}

/// The recursion check reads calls out of statements; a call it cannot see is a stack overflow
/// in the host's process.
#[test]
fn recursion_through_a_loop_is_still_recursion() {
    for body in [
        "for i in 0..n { let a = f(i) }",
        "for i in f(n)..n { }",
        "for i in 0..f(n) { }",
    ] {
        let msg = refusal(&format!("export fn f(n: i32) -> i32 {{ {body} return n }}"));
        assert!(msg.contains("recurs"), "{body}: {msg}");
    }
}

/// Four more questions asked by walking statements, each with the answer outside a loop beside
/// it, so the row shows the loop being walked and not merely the rule existing.
#[test]
fn every_other_walk_looks_into_a_loop_and_its_bounds() {
    // An infallible function has no status, so it may not index.
    let plain = |s: &str| format!("export fn f(n: i32, xs: [i32]) -> i32 {{ {s} return n }}");
    let want = refusal(&plain("let v = xs[n]"));
    for s in [
        "for i in 0..n { let v = xs[i] }",
        "for i in xs[0]..n { }",
        "for i in 0..xs[0] { }",
    ] {
        assert_eq!(refusal(&plain(s)), want, "{s}");
    }

    // A literal that is not ASCII may leave the module, and may not be compared.
    let compare = |s: &str| {
        format!(
            "fn flag(b: bool) -> i32 {{ if b {{ return 1 }} return 0 }}\n\
             export fn f(s: string, n: i32) -> bool {{ {s} return false }}"
        )
    };
    let want = refusal(&compare("if s == \"승인\" { return true }"));
    for s in [
        "for i in 0..n { if s == \"승인\" { return true } }",
        "for i in flag(s == \"승인\")..n { }",
        "for i in 0..flag(s == \"승인\") { }",
    ] {
        assert_eq!(refusal(&compare(s)), want, "{s}");
    }

    // The header says the text is UTF-8 when the module holds any.
    let header = |s: &str| {
        let src = format!("export fn f(n: i32) -> string! {{ {s} return \"\" }}");
        emit_c_header(&compile_to_ir(&src).expect("compile"), "m")
    };
    let outside = header("if n > 0 { return \"승인\" }");
    assert_eq!(header("for i in 0..n { return \"승인\" }"), outside);
    assert_ne!(header("if n > 0 { return \"ok\" }"), outside);

    // The depth limit counts what a loop holds. 63 terms is the first length refused, and there
    // the parser stops ON the `..`, whose own message must not take the place of this one.
    let deep = format!("n{}", " + n".repeat(63));
    for s in [
        format!("for i in {deep}..n {{ }}"),
        format!("for i in 0..{deep} {{ }}"),
        format!("for i in 0..n {{ let v = {deep} }}"),
    ] {
        let msg = refusal(&plain(&s));
        assert!(msg.contains("levels deep"), "{msg}");
    }
}

/// The support code a module carries is found by walking its statements, one walk per helper.
/// So the same expression must bring in the same code wherever it stands: outside a loop, in
/// the body, or in either bound — where a call lets any type in through its argument.
#[test]
fn an_expression_brings_the_same_support_code_wherever_a_loop_holds_it() {
    let emitted = |stmts: &str| {
        let src = format!(
            "fn flag(b: bool) -> i32 {{ if b {{ return 1 }} return 0 }}\n\
             fn whole(x: f64) -> i32 {{ return x as i32 }}\n\
             fn big(a: i32) -> i32 {{ return a * a }}\n\
             export fn f(s: string, r: string, n: i32, x: f64) -> string! {{ {stmts} return \"\" }}"
        );
        let rust = compile_to_rust(&src).unwrap_or_else(|e| panic!("{stmts}: {e}"));
        let mut items: Vec<String> = rust
            .lines()
            .filter(|l| l.contains("fn ") && !l.contains("ml_fn_f(") && !l.contains("mlx_f("))
            .map(str::to_owned)
            .collect();
        items.sort();
        items
    };
    let nothing = emitted("");
    for e in [
        "flag(s == \"a\")",
        "flag(s != r)",
        "flag(byte_slice(s, 0, 1) == \"a\")",
        "flag(byte_slice(s, 0, 1) == r)",
        "byte_len(s)",
        "whole(floor(x))",
        "whole(ceil(x))",
        "whole(round(x))",
        "whole(trunc(x))",
        "big(n)",
    ] {
        let outside = emitted(&format!("let v = {e}"));
        assert_ne!(
            outside, nothing,
            "{e} brings nothing, so its row measures nothing"
        );
        for held in [
            format!("for i in 0..n {{ let v = {e} }}"),
            format!("for i in {e}..n {{ }}"),
            format!("for i in 0..{e} {{ }}"),
        ] {
            assert_eq!(emitted(&held), outside, "{held}");
        }
    }
    for text in [
        "fixed(x, 2)",
        "grouped(x, 2)",
        "n as string",
        "s + r",
        "byte_slice(s, 0, 1)",
    ] {
        let outside = emitted(&format!("if n > 0 {{ return {text} }}"));
        assert_ne!(outside, nothing, "{text}");
        let inside = emitted(&format!("for i in 0..n {{ return {text} }}"));
        assert_eq!(inside, outside, "{text}");
    }
}

/// With an unknown start the range MAY be fine (`-3..0`), so the message says what the compiler
/// knows — the end — and names the range as the author wrote it when the start is a name.
#[test]
fn a_range_down_to_a_constant_is_described_by_its_end() {
    let named = refusal("export fn f(n: i32) -> i32 { for i in n..0 { } return n }");
    assert!(named.contains("`n..0` ends at 0"), "{named}");
    let computed = refusal("export fn f(n: i32) -> i32 { for i in n - 1..-1 { } return n }");
    assert!(computed.contains("the range ends at -1"), "{computed}");
    for msg in [named, computed] {
        assert!(
            msg.contains("backwards") && msg.contains("`while`"),
            "{msg}"
        );
    }
}
