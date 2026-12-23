//! The frontend answers every source with `Ok` or a diagnostic — never with a panic.
//!
//! `byte_slice(s, 2147483647, 5)` panicked the compiler (`attempt to add with overflow`):
//! a diagnostic added two literal offsets. That is one instance of a class — arithmetic the
//! compiler does on the author's literals — so this file sweeps the class instead of pinning
//! the instance: every literal position of every form that takes one, at the edges of i32.
//!
//! It runs the frontend only (no cargo, no DLL), so it is cheap and runs on both CI jobs.

use mlc::compile_to_rust;

/// The edges, plus the small values the rules special-case (0, 1, the `fixed` ceiling).
const EDGES: [&str; 9] = [
    "2147483647",
    "2147483646",
    "-2147483647",
    "0",
    "1",
    "-1",
    "9",
    "10",
    "65536",
];

/// Every form with two literal positions. `{a}` and `{b}` are replaced by an edge each.
const FORMS: [&str; 12] = [
    "export fn f(s: string) -> string! { return byte_slice(s, {a}, {b}) }",
    "export fn f(s: string) -> bool! { return byte_slice(s, {a}, {b}) == \"x\" }",
    "export fn f(x: f64) -> string! { return fixed(x, {a}) + fixed(x, {b}) }",
    "export fn f(xs: [i32]) -> i32! { return xs[{a}] + xs[{b}] }",
    "export fn f(n: i32) -> [i32]! {\n  result {a}\n  result[{b}] = n\n}",
    "export fn f(n: i32) -> i32! { return ({a} / {b}) % ({a} - {b}) * ({a} + {b}) }",
    "export fn f(n: i32) -> i32 { return ({a} / {b}) % ({a} - {b}) * ({a} + {b}) }",
    "export fn f(n: i32) -> f64! { return ({a} as f64) / ({b} as f64) }",
    "export fn f(n: i32) -> i32! { return ({a}.5 as i32) + ({b}.5 as i32) }",
    "const C = {a}\nexport fn f(n: i32) -> i32! { return C * {b} - -C }",
    "export fn f(n: i32) -> string! { return ({a} as string) + ({b} as string) }",
    "export fn f(n: i32) -> i32! {\n  let mut i = {a}\n  while i < {b} { i = i + {a} }\n  return i\n}",
];

#[test]
fn no_literal_at_the_edge_of_i32_panics_the_frontend() {
    let mut ran = 0usize;
    let mut accepted = 0usize;
    let mut panicked = Vec::new();
    for form in FORMS {
        for a in EDGES {
            for b in EDGES {
                let src = form.replace("{a}", a).replace("{b}", b);
                ran += 1;
                match std::panic::catch_unwind(|| compile_to_rust(&src)) {
                    Ok(Ok(_)) => accepted += 1,
                    Ok(Err(_)) => {}
                    Err(_) => panicked.push(src),
                }
            }
        }
    }
    assert!(
        panicked.is_empty(),
        "{} of {ran} sources panicked the compiler instead of getting a diagnostic:\n{}",
        panicked.len(),
        panicked.join("\n---\n")
    );
    // Both halves have to be exercised, or the sweep proves nothing: a typo in a form would
    // turn every source into the same parse error and leave this green.
    assert!(
        accepted > ran / 4 && accepted < ran,
        "{accepted} of {ran} accepted — the forms no longer reach both outcomes"
    );
    println!(
        "  {ran} sources, {accepted} accepted, {} refused",
        ran - accepted
    );
}
