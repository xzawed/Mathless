//! Are the generated `.pas` units valid Object Pascal at all?
//!
//! **This is NOT the Delphi gate.** Delphi — a compatibility target since D14 was reversed
//! (2026-12-07) — needs `dcc64`; see `delphi_host.rs`, which is the test that drives it, and
//! which runs locally rather than in CI. The host test further down is D14's Object Pascal
//! gate. This
//! one asks a strictly smaller question, the same one the C++ gate asks of the header: does a
//! compiler accept the text? Nothing here loads a module, calls a function, or observes the
//! ABI, and a green run says nothing about Delphi.
//!
//! It earns its place the way the C++ gate did. Until it existed, the golden file pinned 535
//! lines of Object Pascal that **no compiler of any kind had ever read** — every assertion
//! about the unit was a string comparison against text the repo wrote itself.
//!
//! It found something on the first run: 11 of the 19 example units warned. Free Pascal types
//! a bare `$8120E9C099B13F94` as a signed Int64 before assigning it to `UInt64`, so every
//! fingerprint with the top bit set tripped "range check error while evaluating constants".
//! The stored value was right either way (measured), but a consumer building with
//! warnings-as-errors could not build — which is the standard this repo holds its own C
//! header to. `header.rs` now emits `UInt64($...)`, and `-Sew` below keeps it that way.
#![cfg(windows)]

use std::path::PathBuf;
use std::process::Command;

use mlc::emit::emit_artifacts;

mod common;

/// Find `fpc`: PATH first, then SEARCH a couple of install roots rather than enumerating a
/// layout.
///
/// The enumerating version is what CI rejected, and it is the shape #172 already fixed once
/// in this repository: it listed `C:\FPC\<version>\bin\i386-win32\fpc.exe`, which is where the
/// official installer puts it and where winget put it here. Chocolatey deploys to
/// `C:\tools\freepascal\`, so the gate reported "no fpc found" on a runner that had just
/// installed one. Listing the layouts means adding a third the next time a packager differs.
///
/// The driver is a 32-bit binary even for an x64 job -- it reaches x86_64 through
/// `ppcrossx64` -- so the search must not filter on the host-arch directory name either.
fn fpc() -> Option<PathBuf> {
    if let Ok(out) = Command::new("where").arg("fpc").output() {
        if out.status.success() {
            if let Some(first) = String::from_utf8_lossy(&out.stdout).lines().next() {
                let p = PathBuf::from(first.trim());
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    for root in [r"C:\FPC", r"C:\tools\freepascal", r"C:\tools\FPC"] {
        if let Some(found) = find_fpc_under(std::path::Path::new(root), 4) {
            return Some(found);
        }
    }
    None
}

/// Depth-limited hunt for a `bin/.../fpc.exe`. Bounded because an unbounded walk of a wrong
/// root is a slow way to answer "absent".
fn find_fpc_under(dir: &std::path::Path, depth: usize) -> Option<PathBuf> {
    if depth == 0 {
        return None;
    }
    let entries = std::fs::read_dir(dir).ok()?;
    let mut dirs = Vec::new();
    for e in entries.flatten() {
        let path = e.path();
        if path.is_file() {
            if path.file_name().and_then(|n| n.to_str()) == Some("fpc.exe") {
                return Some(path);
            }
        } else if path.is_dir() {
            dirs.push(path);
        }
    }
    for d in dirs {
        if let Some(found) = find_fpc_under(&d, depth - 1) {
            return Some(found);
        }
    }
    None
}

#[test]
fn every_generated_unit_is_valid_object_pascal() {
    let Some(fpc) = fpc() else {
        if std::env::var("MATHLESS_GATE_FPC").as_deref() == Ok("require") {
            panic!(
                "MATHLESS_GATE_FPC=require but fpc was not found — the generated .pas units \
                 cannot be compiled by anything. Install Free Pascal 3.2.2 (winget install \
                 FreePascal.FreePascalCompiler), or unset the variable."
            );
        }
        // Loud, and not a pass. A skipped gate is not a passed gate.
        println!(
            "GATE_FPC_SKIPPED: no fpc found. The generated .pas is compiled by NOTHING in \
             this run — every assertion about it is a string comparison against text this \
             repo wrote itself."
        );
        return;
    };

    // Which targets? EVERY one this driver can reach, not the closest one.
    //
    // Until CI installed the combined win32+win64 build, this asked for x86_64 and fell back
    // to the driver's default, which made CI compile at i386 and this machine at x86_64. The
    // doc comment on the host gate below called that "luck, not design" and asked whoever
    // made the two environments agree to know what they were giving up. They agreed, and the
    // answer is: compile at both, deliberately, wherever both exist.
    //
    // Neither width is the "real" one for the module -- it is x64, and a 32-bit program could
    // not load it. But the claim this gate makes is about the TEXT (syntax, `cdecl`,
    // `external`, `UInt64`, `PAnsiChar`), and 32-bit is a second reading of that text for
    // free. A driver that can reach neither still answers the question, with its default.
    //
    // It SAYS which it used. A gate that quietly answers a smaller question is the shape this
    // repository keeps removing.
    let can_target = |arch: &str| {
        let mut probe = Command::new(&fpc);
        probe.arg(format!("-P{arch}")).arg("-iTP");
        let out = common::output_with_deadline(
            probe,
            std::time::Duration::from_secs(60),
            &format!("fpc -P{arch} -iTP"),
        );
        out.status.success() && String::from_utf8_lossy(&out.stdout).trim() == arch
    };
    let targets: Vec<&str> = ["x86_64", "i386"]
        .into_iter()
        .filter(|a| can_target(a))
        .collect();

    // Deriving the width count from the driver has a hole, and it is the hole this gate is
    // built to refuse: the floor below is `examples x passes`, so a driver that loses a
    // backend makes BOTH sides shrink and the assertion still passes -- green, at fewer
    // widths, saying nothing. `require` is where the toolchain is ours (CI installs the
    // combined win32+win64 build and that step already fails if it cannot reach x86_64), so
    // there, reaching fewer widths is a defect. Off `require` -- a contributor with a partial
    // fpc -- take what is there and say which in the line below.
    if std::env::var("MATHLESS_GATE_FPC").as_deref() == Ok("require") {
        let missing: Vec<&str> = ["x86_64", "i386"]
            .into_iter()
            .filter(|a| !targets.contains(a))
            .collect();
        assert!(
            missing.is_empty(),
            "MATHLESS_GATE_FPC=require but this fpc cannot target {} — the gate would have \
             passed anyway, at fewer widths, because its floor is derived from the driver. \
             Install a Free Pascal carrying both backends (the official win32.and.win64 \
             build); the windows job does exactly that.",
            missing.join(" and ")
        );
    }

    // `None` = pass no `-P` and take whatever the driver defaults to.
    let passes: Vec<Option<&str>> = if targets.is_empty() {
        vec![None]
    } else {
        targets.iter().copied().map(Some).collect()
    };

    let work = common::TempOut::new("gate_fpc");

    // Enumerate `examples/` rather than listing names: a new example that does not compile
    // must break this, and a hardcoded list would let it through (the lesson of A5).
    let examples = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("examples");
    let mut compiled = 0usize;
    let mut failures = Vec::new();

    for entry in std::fs::read_dir(&examples)
        .expect("read examples/")
        .flatten()
    {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("mls") {
            continue;
        }
        let stem = path.file_stem().unwrap().to_string_lossy().to_string();
        let src = std::fs::read_to_string(&path).expect("read example");
        let arts =
            emit_artifacts(&src, &stem, work.path()).unwrap_or_else(|e| panic!("emit {stem}: {e}"));

        for pass in &passes {
            // A separate `-FU` per width. `.ppu`/`.o` for two pointer widths in one directory
            // is a way to make the second compile read the first one's units.
            let units_dir = work.path().join("units").join(pass.unwrap_or("default"));
            std::fs::create_dir_all(&units_dir).expect("create unit output dir");

            // `-Mdelphi` is the dialect the unit is written for. `-Sew` turns warnings into
            // errors: the defect this gate found was a warning, and a warning nobody fails
            // on is a warning that ships.
            let mut cmd = Command::new(&fpc);
            if let Some(t) = pass {
                cmd.arg(format!("-P{t}"));
            }
            cmd.arg("-Mdelphi")
                .arg("-Sew")
                .arg(format!("-FU{}", units_dir.display()))
                .arg(&arts.delphi_unit);
            let out = common::output_with_deadline(
                cmd,
                std::time::Duration::from_secs(120),
                &format!("fpc on {stem}"),
            );

            if out.status.success() {
                compiled += 1;
            } else {
                let width = pass.unwrap_or("the driver's default");
                failures.push(format!(
                    "--- {stem} ({width}) ---\n{}{}",
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                ));
            }
        }
    }

    assert!(
        failures.is_empty(),
        "generated units are not valid Free Pascal under -Mdelphi -Sew:\n{}",
        failures.join("\n")
    );

    let example_count = std::fs::read_dir(&examples)
        .expect("read examples/")
        .flatten()
        .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("mls"))
        .count();
    assert_eq!(
        compiled,
        example_count * passes.len(),
        "every example must contribute a unit that compiles at every width this driver can \
         reach; the count is derived from examples/, so adding one cannot loosen it. The \
         WIDTHS are derived too, which is why `require` pins them above -- otherwise this \
         line shrinks with the driver and stays green"
    );
    assert!(
        compiled > 0,
        "the corpus is empty, so this gate proved nothing"
    );

    let shown = if targets.is_empty() {
        "the driver's default (it answers for neither x86_64 nor i386)".to_string()
    } else {
        targets.join(" + ")
    };
    println!(
        "GATE_FPC_OK: {example_count} generated units compiled with -Mdelphi -Sew at {} width(s), target {shown}, \
         using {}",
        passes.len(),
        fpc.display()
    );
}

/// Build and RUN `hosts/delphi-host/host.dpr` with Free Pascal, against real modules.
///
/// **This is D14's Object Pascal gate** (C + Object Pascal since 2026-12-07, 9-78). **It is not
/// the Delphi gate and must never be read as one**: `-Mdelphi` is a dialect emulation.
/// `delphi_host.rs` is the test that verifies Delphi, now a compatibility target; CI cannot run
/// it, and since 2026-12-07 no machine can (9-77).
///
/// This used to say the hazard the generated units warn about — a `UnicodeString` passed where
/// `PAnsiChar` is expected, which compiles and silently matches nothing — "cannot be shown
/// here at all". §9-23 found that what differs is not the compiler but what `string` MEANS,
/// and Free Pascal has Delphi's meaning under `-Mdelphiunicode`. So the host now runs twice:
/// `-Mdelphi` (AnsiString, status 0) and `-Mdelphiunicode` (UnicodeString, status 1 — the
/// same line Delphi answers 1 for). The second pass is the trap, measured in CI.
///
/// What this one adds is what nothing else could: an Object Pascal host that actually LOADS
/// the modules and CALLS them. The `.pas` compile check above proves the text parses; this
/// proves the declarations describe the module that ships. The two are different questions,
/// and the second found a defect the first could not.
///
/// The defect, measured the first time the file was ever compiled (2026-09-07): every
/// generated unit declares the same two reserved functions, so an UNQUALIFIED
/// `ml_iface_hash` binds to whichever unit came last in the `uses` clause. The gate compared
/// carrier's fingerprint against `ML_DISCOUNT_IFACE_HASH` and could never pass —
/// `C8D1191E339AAF6E` against `05697A6FAFD68344`. `ml_module_abi_version` had the same bug
/// and hid it, because every module answers 1. The C host cannot meet this: it resolves per
/// module handle. It is a hazard of the import-unit binding, and it took a compiler to see.
///
/// **Its own variable, `MATHLESS_GATE_FPC_HOST`, and CI sets it to `require` (#193).** Unlike
/// the units above, this host LOADS x64 modules, so it needs an fpc that can target x86_64 --
/// and for a long time CI had none, because chocolatey's `freepascal` package installs the
/// i386-only build twice (it resolves both of its URLs to one cache path under one declared
/// checksum). So this gate could only skip there:
///
///     before   GATE_FPC_HOST_SKIPPED: this fpc cannot target x86_64 ... the host did not run
///     after    GATE_FPC_HOST_LOADBIND_OK: a missing module killed the host before `begin`
///
/// The windows job now installs the combined win32+win64 build directly (#192), the step
/// fails if `fpc -Px86_64 -iTP` does not answer `x86_64`, and this gate is required on top --
/// because a gate that may skip is a gate that can stop running without anyone noticing,
/// which is the failure mode this repository keeps removing.
///
/// **What that agreement cost, and what was done about it.** Before the two environments
/// matched, the units test above compiled at i386 on CI (chocolatey's driver) and x86_64
/// here, so the generated `.pas` was read at two pointer widths on every push -- by luck, not
/// design. Making both environments agree would have quietly dropped one width. It did not:
/// that test now probes for every backend the driver has and compiles at each, so both widths
/// are deliberate and a lost backend fails the count instead of shrinking the claim.
#[test]
fn the_staged_pascal_host_builds_and_calls_the_modules() {
    let Some(fpc) = fpc() else {
        if std::env::var("MATHLESS_GATE_FPC_HOST").as_deref() == Ok("require") {
            panic!(
                "MATHLESS_GATE_FPC_HOST=require but fpc was not found — the staged Pascal host \
                 cannot be built by anything."
            );
        }
        println!(
            "GATE_FPC_HOST_SKIPPED: no fpc found. hosts/delphi-host/host.dpr is compiled by \
             NOTHING in this run."
        );
        return;
    };

    let work = common::TempOut::new("gate_fpc_host");

    // The units this host `uses`, read from the host itself rather than listed again
    // here. Two tests build it and each used to keep its own list; they drifted the
    // moment `shapes` was added (see `common::delphi_host_units`).
    let examples = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("examples");
    for unit in common::delphi_host_units() {
        let src =
            std::fs::read_to_string(examples.join(format!("{unit}.mls"))).unwrap_or_else(|e| {
                panic!("host.dpr uses `{unit}`, but examples/{unit}.mls could not be read: {e}")
            });
        emit_artifacts(&src, &unit, work.path()).unwrap_or_else(|e| panic!("emit {unit}: {e}"));
    }

    let host_dpr = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("delphi-host")
        .join("host.dpr");
    assert!(host_dpr.exists(), "missing {}", host_dpr.display());

    let mut cmd = Command::new(&fpc);
    cmd.arg("-Mdelphi")
        .arg(format!("-FU{}", work.path().display()))
        .arg(format!("-FE{}", work.path().display()))
        .arg(&host_dpr)
        .current_dir(work.path());
    // Target x86_64 when the backend exists: unlike the units, this host LOADS x64 DLLs, so
    // a 32-bit build cannot run at all. Without the backend there is nothing to measure.
    let mut probe = Command::new(&fpc);
    probe.arg("-Px86_64").arg("-iTP");
    let probe_out = common::output_with_deadline(
        probe,
        std::time::Duration::from_secs(60),
        "fpc -Px86_64 -iTP",
    );
    if !(probe_out.status.success()
        && String::from_utf8_lossy(&probe_out.stdout).trim() == "x86_64")
    {
        if std::env::var("MATHLESS_GATE_FPC_HOST").as_deref() == Ok("require") {
            panic!(
                "MATHLESS_GATE_FPC_HOST=require but this fpc has no x86_64 backend — the staged \
                 host loads x64 modules, so a 32-bit build could not run them. Install a \
                 Free Pascal that carries ppcrossx64."
            );
        }
        println!(
            "GATE_FPC_HOST_SKIPPED: this fpc cannot target x86_64, and the staged host loads \
             x64 modules. The units still compiled (see the test above); the host did not run."
        );
        return;
    }
    cmd.arg("-Px86_64");

    let build = common::output_with_deadline(cmd, std::time::Duration::from_secs(180), "fpc host");
    let build_out = format!(
        "{}{}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );
    let exe = work.path().join("host.exe");
    assert!(
        exe.is_file(),
        "fpc exited {} but produced no {} — an exit code is not proof that anything was \
         built:\n{build_out}",
        build.status,
        exe.display()
    );

    let mut run = Command::new(&exe);
    run.arg(mlc::ML_MODULE_ABI_VERSION.to_string())
        .current_dir(work.path());
    let out = common::output_with_deadline(run, std::time::Duration::from_secs(120), "host.exe");
    let stdout = String::from_utf8_lossy(&out.stdout);
    // The transcript IS the evidence, exactly as acceptance D's is.
    println!("{stdout}");
    assert!(
        out.status.success() && stdout.contains("PASCAL_HOST_OK"),
        "the staged Pascal host did not pass under Free Pascal:\n{stdout}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    // Until 2026-12-07 the host printed GATE_DELPHI_OK whichever compiler built it, so this
    // Free Pascal run put a Delphi gate's marker in every CI log (9-77.4). The host now says
    // only that its checks passed; a gate's marker is printed by the test that ran the gate.
    assert!(
        !stdout.contains("GATE_DELPHI"),
        "a Free Pascal build printed a Delphi gate marker -- the CI log would read as a Delphi \
         pass:\n{stdout}"
    );
    // Which branch of the `string` trap ran is the point of the second pass at the end, so
    // this pass says which one IT took.
    assert!(
        stdout.contains("string = AnsiString (Free Pascal -Mdelphi)"),
        "-Mdelphi must take the AnsiString branch of the PAnsiChar(T) check:\n{stdout}"
    );

    // ---- the claim host.dpr makes about itself, which nothing was checking ----
    //
    // Its header says the two official hosts differ in a way that matters, and BOTH SIDES
    // are measured (the first version of that paragraph described the C host from memory
    // and was wrong about it). Park carrier.dll and run each:
    //
    //   hosts/c-host   78 lines of checks first, then `FAIL LoadLibraryA(...) -> error
    //                  126`, counts a failure, carries on, exits 1
    //   this host      0 bytes, exit 0xC0000135 (STATUS_DLL_NOT_FOUND)
    //
    // LoadLibrary makes a missing module DATA the C host can report. `external
    // ML_MODULE` is bound when the PROGRAM loads, so this one cannot report anything --
    // the loader refuses first. That is why host.dpr's fingerprint check is written as
    // "refuse to USE" rather than "refuse to load".
    //
    // It was a header comment with no guard. Measured now (2026-09-07): with one module
    // renamed away the host produces ZERO bytes of output and dies with 0xC0000135,
    // STATUS_DLL_NOT_FOUND. The emptiness is the load-bearing part -- it is what "never
    // reaches begin" means -- so that is what is asserted. The status is printed as evidence
    // rather than pinned: it is Windows', not ours, and a future one changing it would break
    // this test for a reason that has nothing to do with the claim.
    //
    // This is an axis only the Pascal host can exercise. No amount of C-host coverage reaches
    // it, because GetProcAddress binds nothing at load time.
    let hidden = work.path().join("carrier.dll");
    let parked = work.path().join("carrier.dll.parked");
    std::fs::rename(&hidden, &parked).expect("park carrier.dll");

    let mut missing = Command::new(&exe);
    missing
        .arg(mlc::ML_MODULE_ABI_VERSION.to_string())
        .current_dir(work.path());
    let dead = common::output_with_deadline(
        missing,
        std::time::Duration::from_secs(120),
        "host.exe with a module removed",
    );
    std::fs::rename(&parked, &hidden).expect("restore carrier.dll");

    let said = String::from_utf8_lossy(&dead.stdout);
    assert!(
        said.is_empty(),
        "the host reached `begin` with a module missing, so the imports are NOT bound at load \
         time and host.dpr's header is wrong about how it differs from the C host. It \
         printed:\n{said}"
    );
    assert!(
        !dead.status.success(),
        "the host exited 0 with a module missing"
    );
    println!(
        "GATE_FPC_HOST_LOADBIND_OK: a missing module killed the host before `begin` (no \
         output, status {})",
        dead.status
    );

    // ---- the same host with `string` = UnicodeString: Delphi's default, in CI ----
    //
    // §9-23 measured the line that separates the two compilers most sharply: `PAnsiChar(T)`
    // with `T: string` answers status 0 under -Mdelphi and status 1 under Delphi, because
    // `string` is AnsiString in one and UnicodeString in the other. Free Pascal has the second
    // meaning too — -Mdelphiunicode defines FPC_UNICODESTRINGS, and host.dpr expects status 0
    // only for `FPC AND NOT FPC_UNICODESTRINGS`, not for FPC alone (Delphi, which defines
    // neither, takes the status-1 branch). Measured 2026-09-25: this pass answers status 1, as
    // Delphi does. So CI, which has no Delphi, now sees the trap. It is still Free Pascal;
    // only `delphi_host.rs` speaks for Delphi.
    let uni_units = work.path().join("units-unicode");
    std::fs::create_dir(&uni_units).expect("create the -Mdelphiunicode unit dir");
    let uni_exe = work.path().join("host_unicode.exe");
    let mut cmd = Command::new(&fpc);
    cmd.arg("-Mdelphiunicode")
        // Rebuild every unit: the pass above left AnsiString-compiled units in `work`.
        .arg("-B")
        .arg("-Px86_64")
        .arg(format!("-FU{}", uni_units.display()))
        .arg(format!("-o{}", uni_exe.display()))
        .arg(&host_dpr)
        .current_dir(work.path());
    let build = common::output_with_deadline(
        cmd,
        std::time::Duration::from_secs(180),
        "fpc host (-Mdelphiunicode)",
    );
    assert!(
        uni_exe.is_file(),
        "fpc -Mdelphiunicode exited {} but produced no {}:\n{}{}",
        build.status,
        uni_exe.display(),
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );
    let mut run = Command::new(&uni_exe);
    run.arg(mlc::ML_MODULE_ABI_VERSION.to_string())
        .current_dir(work.path());
    let out =
        common::output_with_deadline(run, std::time::Duration::from_secs(120), "host_unicode.exe");
    let stdout = String::from_utf8_lossy(&out.stdout);
    println!("{stdout}");
    assert!(
        out.status.success() && stdout.contains("PASCAL_HOST_OK"),
        "the staged Pascal host did not pass under Free Pascal -Mdelphiunicode:\n{stdout}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !stdout.contains("GATE_DELPHI"),
        "a Free Pascal -Mdelphiunicode build printed a Delphi gate marker:\n{stdout}"
    );
    assert!(
        stdout.contains("string = UnicodeString (Delphi, or Free Pascal -Mdelphiunicode)")
            && stdout.contains("PAnsiChar(T) sends UTF-16 -- status 1"),
        "-Mdelphiunicode must take the UnicodeString branch and answer status 1, as Delphi \
         does:\n{stdout}"
    );
    println!(
        "GATE_FPC_HOST_UNICODE_OK: with `string` = UnicodeString, PAnsiChar(T) answered status \
         1 — Delphi's answer, measured without Delphi"
    );
}
