//! Generated identifiers must not be spellable as user names.
//!
//! codegen injects identifiers into the SAME Rust scope as the user's parameters and locals:
//! `__d` for the i32 division/remainder guard, the `ml_*` rounding helpers, `out_value` for
//! the D17 out-param. `out_value` was reserved from the start; the other two were not, and
//! both were reachable from ordinary source:
//!
//! ```text
//! export fn f(__d: i32, b: i32) -> i32 { return __d / b }
//!     f(17,5) = 1   f(100,10) = 1   f(-17,5) = 1     <- always 1, measured
//!
//! export fn f(ml_floor: f64) -> f64 { return floor(ml_floor) }
//!     error[E0618]: expected function, found `f64`   <- in generated Rust
//! ```
//!
//! The first is the worse one: it compiled, returned a plausible number, and was wrong — the
//! fourth instance of the shape this repo has now closed four times (STATUS 3a-3).
//!
//! There is no codegen-side escape: Mathless identifiers and Rust identifiers are the same
//! character set, so no temporary name is unspellable. The frontend has to reserve them.

use mlc::{compile_to_ir, compile_to_rust};

fn err_of(src: &str) -> String {
    format!("{:?}", compile_to_ir(src).unwrap_err()).to_lowercase()
}

#[test]
fn the_division_guard_temporary_cannot_be_shadowed() {
    // The measured miscompile. Rejected at the source now, so the program that returned 1 for
    // every divisor cannot be written at all.
    let msg = err_of("export fn f(__d: i32, b: i32) -> i32 { return __d / b }");
    assert!(msg.contains("__d"), "the name must be quoted back: {msg}");
    assert!(
        msg.contains("generated") || msg.contains("compiler"),
        "the message must say why the name is unavailable: {msg}"
    );
}

#[test]
fn a_rounding_helper_name_cannot_be_shadowed() {
    // Same class, loud instead of silent: this one reached rustc as `ml_floor(ml_floor)`.
    let msg = err_of("export fn f(ml_floor: f64) -> f64 { return floor(ml_floor) }");
    assert!(msg.contains("ml_floor"), "{msg}");
}

#[test]
fn the_reservation_covers_every_place_a_name_enters_the_generated_scope() {
    // Parameters and locals both land in the emitted function body RAW, so both need the
    // rule. Function names no longer do: since the wrapper refactor every function is emitted
    // as `ml_fn_<name>`, so a user function name never enters the generated scope at all
    // (DP-W4) — the case at the end asserts that freedom instead of the old rejection.
    for src in [
        // parameters
        "export fn f(__x: i32) -> i32 { return __x }",
        "export fn f(ml_helper: f64) -> f64 { return ml_helper }",
        "export fn f(mlx_thing: f64) -> f64 { return mlx_thing }",
        // locals
        "export fn f(a: i32) -> i32 { let __t = a return __t }",
        "export fn f(a: f64) -> f64 { let ml_sz = a return ml_sz }",
        "export fn f(a: i32) -> i32 { let mut __acc = a __acc = a return __acc }",
    ] {
        assert!(compile_to_ir(src).is_err(), "{src} must be rejected");
    }

    // ...and a FUNCTION name is no longer one of those places. `__helper` becomes
    // `ml_fn___helper`, which collides with nothing — the generated temporaries `__v`, `__e`
    // and `__d` are locals, not functions.
    compile_to_ir(
        "fn __helper(a: i32) -> i32 { return a }\nexport fn f(a: i32) -> i32 { return __helper(a) }",
    )
    .expect("a function name never reaches the generated scope");
}

#[test]
fn ordinary_names_that_merely_look_similar_are_untouched() {
    // The rule is about PREFIXES the compiler owns, not about underscores generally. A single
    // leading underscore is a normal private-ish name and stays legal; so does anything with
    // `ml` in it that is not the reserved namespace.
    for src in [
        "export fn f(_x: i32) -> i32 { return _x }",
        "export fn f(a: i32) -> i32 { let _t = a return _t }",
        "export fn f(html: f64) -> f64 { return html }",
        "export fn f(ml: f64) -> f64 { return ml }",
        "export fn f(mlx: f64) -> f64 { return mlx }",
        "export fn f(a_ml_b: f64) -> f64 { return a_ml_b }",
    ] {
        compile_to_rust(src).unwrap_or_else(|e| panic!("{src} must still compile: {e:?}"));
    }
}

#[test]
fn the_division_still_works_for_an_ordinarily_named_parameter() {
    // The fix must not disturb the guard itself; the values are measured in
    // hosts/rust-oracle/tests/i32_division.rs.
    let rust =
        compile_to_rust("export fn f(a: i32, b: i32) -> i32 { return a / b }").expect("compile");
    assert!(
        rust.contains("let __d ="),
        "the guard is unchanged:\n{rust}"
    );
    assert!(rust.contains("wrapping_div"), "{rust}");
}

/// Every place a parameter or local name is bound, with `N` standing for the name.
const BINDING_SITES: [&str; 6] = [
    "export fn f(N: i32) -> i32 { return N }",
    "fn g(N: i32) -> i32 { return N }\nexport fn f(a: i32) -> i32 { return g(a) }",
    "export fn f(a: i32) -> i32 { let N = a + 1 return N }",
    "export fn f(a: i32) -> i32 { let mut N = a N = N + 1 return N }",
    "error E = 1\nfn g(a: i32) -> i32! { if a == 0 { fail E } return a }\n\
     export fn f(a: i32) -> i32! { let N = try g(a) return N }",
    "export fn f(xs: [i32], out N: i32) -> [i32]! { result len(xs) N = 0 }",
];

#[test]
fn a_binding_cannot_take_the_name_of_a_variant_the_generated_code_matches_on() {
    // Measured before the rule existed: `let Ok = a + 1` passed the frontend and failed in the
    // generated crate with E0530 ("let bindings cannot shadow tuple variants"); `None` as a
    // parameter failed with E0308. Rust reads these four as PATTERNS, not as fresh names, so
    // there is nothing codegen can emit around them.
    for name in ["Ok", "Err", "Some", "None"] {
        for site in BINDING_SITES {
            let src = site.replace('N', name);
            let msg = err_of(&src);
            assert!(
                msg.contains(&format!("'{}'", name.to_lowercase())) && msg.contains("generated"),
                "{src}\nmust be refused by name, with the reason: {msg}"
            );
        }
    }
}

#[test]
fn a_binding_cannot_take_the_name_of_a_constant_the_generated_code_defines() {
    // Measured: `let ML_INTEGRAL = floor(a)` failed in the generated crate with E0005
    // ("refutable pattern in local binding") — the rounding helpers define that constant, and
    // a `let` whose name is a constant in scope is a pattern match against it. The `ml_`
    // prefix rule does not reach it: inside the module that rule is case-sensitive on purpose.
    for site in BINDING_SITES {
        if site.starts_with("export fn f(N") || site.contains("out N") {
            continue; // an exported parameter is already refused, case-insensitively (`ml_`)
        }
        let src = site.replace('N', "ML_INTEGRAL");
        let msg = err_of(&src);
        assert!(
            msg.contains("'ml_integral'") && msg.contains("generated"),
            "{src}\nmust be refused by name, with the reason: {msg}"
        );
    }
}

#[test]
fn every_constant_in_the_generated_rust_is_a_name_no_binding_can_take() {
    // The rule above is a list, and a list goes stale when codegen grows a constant. This reads
    // the names out of what codegen actually emits for every example, so a new one fails here
    // instead of in a user's build.
    let golden = include_str!("golden/generated.rs.txt");
    let mut seen = 0;
    for line in golden.lines() {
        let Some(rest) = line
            .strip_prefix("const ")
            .or_else(|| line.strip_prefix("static "))
        else {
            continue;
        };
        let name: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        seen += 1;
        let src = format!("export fn f(a: i32) -> i32 {{ let {name} = a return {name} }}");
        assert!(
            compile_to_ir(&src).is_err(),
            "the generated crate defines `{name}`, so a local by that name must be refused"
        );
    }
    assert!(
        seen > 0,
        "the golden file no longer shows any constant — is the scan still right?"
    );
}

#[test]
fn names_that_only_resemble_the_generated_ones_stay_legal() {
    // The rule names five identifiers, exactly and case-sensitively. Rust's own types and
    // modules live in a different namespace from a local, and were measured to build.
    for name in [
        "ok", "err", "some", "none", "OK", "Okay", "Option", "Result", "i32", "core",
    ] {
        for site in BINDING_SITES {
            if site.contains("out N") {
                continue;
            }
            let src = site.replace('N', name);
            compile_to_rust(&src).unwrap_or_else(|e| panic!("{src} must still compile: {e:?}"));
        }
    }
}
