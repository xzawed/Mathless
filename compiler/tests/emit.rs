//! STEP 1 (Gate-D prep): `emit_artifacts` packages a `.mls` module into the three
//! consumable files on disk — `<name>.dll` + `<name>.h` + `<name>.pas`.
//!
//! What this test asserts is E2: the files exist, the `.dll` is a real PE, and the
//! `.h`/`.pas` match the text contract. It does NOT itself compile or load them. A real C
//! host does that in `hosts/rust-oracle/tests/c_host.rs` (acceptance D), and a real Delphi
//! host does it in `hosts/rust-oracle/tests/delphi_host.rs` -- a gate that needs a Delphi,
//! which CI never had and no machine has had since 2026-12-07 (9-77); Free Pascal compiles
//! the `.pas` in CI (`fpc_units.rs`). Building the DLL needs `cargo`,
//! so the test is Windows-gated like the other acceptance tests.
#![cfg(windows)]

use std::path::Path;

use mlc::emit::emit_artifacts;

mod common;
use common::TempOut;

/// Hold the returned guard for the body of the test — dropping it deletes the tree.
fn fresh_out(tag: &str) -> TempOut {
    TempOut::new(&format!("emit_{tag}"))
}

#[test]
fn emit_artifacts_writes_the_four_consumable_files() {
    let src = include_str!("../../examples/discount.mls");
    let out = fresh_out("contract");

    let arts = emit_artifacts(src, "discount", &out).expect("emit_artifacts");

    // The four deliverables land in the output dir under the module name.
    assert_eq!(arts.dll, out.join("discount.dll"));
    assert_eq!(arts.header, out.join("discount.h"));
    assert_eq!(arts.delphi_unit, out.join("discount.pas"));
    assert_eq!(arts.import_lib, out.join("discount.lib"));
    for p in [&arts.dll, &arts.header, &arts.delphi_unit, &arts.import_lib] {
        assert!(p.exists(), "missing artifact: {}", p.display());
    }

    // No build litter is left in the output dir — exactly the four files.
    let count = std::fs::read_dir(&out).unwrap().count();
    assert_eq!(count, 4, "output dir must contain exactly the 4 artifacts");

    // The .dll is a real PE image (MZ magic), not an empty/placeholder file.
    let dll = std::fs::read(&arts.dll).unwrap();
    assert!(
        dll.len() > 512,
        "dll suspiciously small: {} bytes",
        dll.len()
    );
    assert_eq!(&dll[..2], b"MZ", "dll is not a PE image");

    // .h text contract: the C-ABI signature, the reserved version symbol, and a note that
    // matches reality — the C binding IS now verified against a real host (acceptance D),
    // and the note says exactly what that does and does not cover.
    let h = std::fs::read_to_string(&arts.header).unwrap();
    assert!(h.contains("mlx_discount"), "{h}");
    assert!(h.contains("ml_module_abi_version"), "{h}");
    assert!(
        h.contains("GENERATOR is verified by acceptance D") && h.contains("MSVC"),
        "the header should record what verified it: {h}"
    );
    assert!(
        h.contains("not this\n * particular file") || h.contains("particular file"),
        "…and the limits of that claim: {h}"
    );
    // The header is handed to C compilers on machines with any code page; keep it ASCII.
    // (MSVC warns C4819 otherwise, and `/WX` builds then fail — measured, acceptance D.)
    assert!(
        h.is_ascii(),
        "the generated C header must be pure ASCII: {h}"
    );

    // .pas text contract: matching unit name (Delphi requires file stem == unit), the cdecl
    // external import, and the note about what verifies this generator — which must stay TRUE,
    // not merely stay put. This guard demanded "BY HAND AND NOT GATED" until 2026-09-11, and
    // by then that was false: 9-20 made `MATHLESS_GATE_DELPHI` run by falling back to
    // `bds.exe -b`, so the run DOES repeat. The guard was pinning a lie into every shipped
    // unit, which is worse than having no guard -- it made the lie load-bearing.
    //
    // So the two halves are asserted SEPARATELY and by their meaning:
    //   1. the unit names the gate that checks it, and
    //   2. the unit says that gate does not run in CI.
    // Asserting a phrase like "NOT GATED in CI" instead would keep the old substring green
    // while proving neither half.
    //
    // The facts changed a THIRD time on 2026-12-07 (9-77): the only Delphi licence was revoked
    // and the install removed, so `MATHLESS_GATE_DELPHI` runs on no machine. What checks this
    // generator now is Free Pascal in CI. Asserted by meaning again:
    //   1. the unit names the CI gate that checks it, as a whole word -- `MATHLESS_GATE_FPC`
    //      begins `MATHLESS_GATE_FPC_HOST`, so a substring test would pass on either,
    //   2. it still names the Delphi gate, so whoever has a Delphi can run it,
    //   3. it says when a real Delphi last checked it, and
    //   4. it no longer claims, in the present tense, that a real Delphi checks it.
    let pas = std::fs::read_to_string(&arts.delphi_unit).unwrap();
    assert!(pas.contains("unit discount;"), "{pas}");
    assert!(pas.contains("function mlx_discount"), "{pas}");
    assert!(pas.contains("external ML_MODULE"), "{pas}");
    assert!(
        pas.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .any(|w| w == "MATHLESS_GATE_FPC"),
        "the Delphi unit must name MATHLESS_GATE_FPC, the CI gate that compiles every \
         generated unit -- it is what checks this generator now: {pas}"
    );
    assert!(
        pas.contains("MATHLESS_GATE_DELPHI"),
        "the Delphi unit must still name the real-Delphi gate, so a reader with a Delphi \
         can run it: {pas}"
    );
    assert!(
        pas.contains("last checked"),
        "the Delphi unit must say when a real Delphi last checked this generator -- since \
         2026-12-07 no machine runs that gate (9-77): {pas}"
    );
    assert!(
        !pas.contains("checked against a real Delphi host by") && !pas.contains("nothing repeats"),
        "the Delphi unit still carries a superseded claim about its Delphi verification. \
         No machine has run MATHLESS_GATE_DELPHI since 2026-12-07 (9-77): {pas}"
    );
    assert!(
        pas.is_ascii(),
        "the generated Delphi unit must be ASCII: {pas}"
    );
}

#[test]
fn emit_artifacts_rejects_a_source_that_does_not_typecheck() {
    // A non-bool `if` condition fails typeck; packaging must surface that, not panic.
    let bad = "export fn f(x: f64) -> f64 { if x { return x } return x }";
    let out = fresh_out("bad");
    let err = emit_artifacts(bad, "f", &out).unwrap_err();
    // The error carries the compile failure through, and nothing was written.
    let _ = err; // exact variant asserted below via Display
    assert!(
        format!("{err}").to_lowercase().contains("type")
            || format!("{err}").to_lowercase().contains("bool"),
        "expected a type error, got: {err}"
    );
    assert!(
        !out.join("f.dll").exists(),
        "no dll should be produced for a source that fails to compile"
    );
}

// Compile-time proof the public shape is what the CLI depends on.
#[allow(dead_code)]
fn _artifacts_shape(a: &mlc::emit::Artifacts) -> (&Path, &Path, &Path) {
    (&a.dll, &a.header, &a.delphi_unit)
}
