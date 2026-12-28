//! The deepest program the compiler accepts has to be one it can build.
//!
//! The parser refuses a tree of more than 64 levels so that no later pass runs out of stack.
//! That number was chosen when a debug build died at 140 levels. The passes grew, nobody measured
//! again, and on 2026-12-28 a debug `mlc` died without a message at 48 to 58 levels, on programs
//! the limit accepts (history 9-109). The library tests could not see it: they run on threads
//! with twice the stack of the CLI's main thread. So this runs the CLI.
#![cfg(windows)]

use std::process::Command;

mod common;

/// One way to go deep, `n` steps far.
type Shape = fn(usize) -> String;

const SHAPES: [(&str, Shape); 10] = [
    ("sum", |n| i32_of(&vec!["n"; n].join(" + "))),
    ("product", |n| {
        let product = vec!["1.5"; n].join(" * ");
        format!("export fn f(n: i32) -> f64 {{ return {product} }}")
    }),
    ("text", |n| {
        let text = vec!["n as string"; n].join(" + ");
        format!("export fn f(n: i32) -> string! {{ return {text} }}")
    }),
    ("blocks", |n| {
        let (open, close) = ("if n > 0 { ".repeat(n), "} ".repeat(n));
        format!("export fn f(n: i32) -> i32! {{ {open}return n * 2 {close}return 1 }}")
    }),
    ("else if", |n| {
        let chain = "if n > 0 { return 1 } else ".repeat(n);
        format!("export fn f(n: i32) -> i32! {{ {chain}{{ return 2 }} }}")
    }),
    ("value if", |n| {
        i32_of(&format!("{}{{ 2 }}", "if n > 0 { 1 } else ".repeat(n)))
    }),
    ("calls", |n| {
        let (open, close) = ("g(".repeat(n), ")".repeat(n));
        let call = i32_of(&format!("{open}n{close}"));
        format!("fn g(a: i32) -> i32 {{ return a }}\n{call}")
    }),
    ("minus", |n| i32_of(&format!("{}n", "- ".repeat(n)))),
    ("index", |n| {
        let (open, close) = ("xs[".repeat(n), "]".repeat(n));
        format!("export fn f(xs: [i32]) -> i32! {{ return {open}0{close} }}")
    }),
    // Every piece reaches the limit, not only the first.
    ("products in a sum", |n| {
        let piece = |i: usize| format!("n{}", " * 1".repeat(i));
        i32_of(&(0..n).map(piece).collect::<Vec<_>>().join(" + "))
    }),
];

fn i32_of(e: &str) -> String {
    format!("export fn f(n: i32) -> i32! {{ return {e} }}")
}

#[test]
fn the_cli_builds_the_deepest_program_it_accepts() {
    let build = |name: &str, shape: Shape| -> Result<(), String> {
        let longest = (1..200)
            .take_while(|n| mlc::compile_to_ir(&shape(*n)).is_ok())
            .last()
            .ok_or("one step compiles")?;
        // A shape that stops well short of the limit is not measuring it.
        if !(55..=64).contains(&longest) {
            return Err(format!("{name}: accepted up to {longest}"));
        }
        let out = common::TempOut::new(&format!("deepest_{}", name.replace(' ', "_")));
        let source = out.join("deep.mls");
        std::fs::write(&source, shape(longest)).map_err(|e| e.to_string())?;
        let done = Command::new(env!("CARGO_BIN_EXE_mlc"))
            .arg("build")
            .arg(&source)
            .arg("-o")
            .arg(&*out)
            .output()
            .map_err(|e| e.to_string())?;
        if done.status.success() {
            return Ok(());
        }
        let said = String::from_utf8_lossy(&done.stderr);
        Err(format!("{name} × {longest}: {} {said}", done.status))
    };
    let failed: Vec<String> = std::thread::scope(|s| {
        let runs = SHAPES.map(|(name, shape)| s.spawn(move || build(name, shape)));
        runs.into_iter()
            .filter_map(|r| r.join().expect("no panic").err())
            .collect()
    });
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}
