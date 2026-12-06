# c-host — the acceptance-D host

A small C11 program that loads a module `mlc` produced and calls it. It is the answer to
`docs/phase1/SPEC.md` §3-D: *"load the same `discount.dll` from a real Delphi or C host"* —
the C arm of it.

It is **not** a crate and not part of the workspace. It is compiled by
`hosts/rust-oracle/tests/c_host.rs`, which builds the artifacts with `mlc`, invokes MSVC `cl`
against the **generated** headers, runs the resulting executable, and asserts on its output.

## What a green run proves

- The generated `.h` is valid C11 and compiles clean under `/W4 /WX`.
- Its declarations are *correct*, not merely parseable: each function-pointer type is checked
  against the header's own declaration with `_Static_assert` + `_Generic`, so a changed
  signature breaks the build instead of silently mismatching at runtime.
- The module resolves and runs the way D18 / `HOST_ABI.md` describe a host works: open the
  file, look exports up **by name**, call. This host uses no import library and no link-time
  binding — the host is never rebuilt when the module is replaced. (That is *this* host's
  property, not a limit of the toolchain: since `SPEC-linkable-bindings`, `mlc build` also
  ships a `.lib` and [`hosts/c-host-link`](../c-host-link) proves the other path.)
- Every category the language emits, not two of them: scalars (`mlx_discount`), the D17 error
  path (`mlx_safe_div`: status + out-param, out untouched on failure,
  `ML_SAFE_DIV_ERR_DIV_BY_ZERO` taken from the header), string return under Q12, array input
  and array return, the rounding built-ins, concatenation, and the `shapes` module written to
  collect adapter shapes that compile and answer wrongly.
  **The list of what is covered is the include list at the top of `host.c`** — it is not
  repeated here, and the count is not either, because the gate enumerates `examples/` and
  counts for itself.

## What it does NOT prove

- **Anything about Delphi.** That arm has its own gate — `MATHLESS_GATE_DELPHI`, which
  builds `hosts/delphi-host` with `dcc64` through the IDE (`bds.exe -b`). It last passed on
  2026-09-26, and since 2026-12-07 no machine has a Delphi to run it; CI never had one. So of
  D14's official pair, **C is the only half its own compiler gates today** (Free Pascal checks
  the Delphi half only as far as `-Mdelphi` emulates it), and this host is what does that.
- Any C compiler other than MSVC, and any target other than Windows x64 (D22).
- That a *third-party* host rejects an ABI major-version mismatch. This host does reject —
  `gate()` refuses on a version or fingerprint mismatch before the first call, on every
  module it loads — but that is one host obeying the contract, not the contract being
  enforced. Nothing in the emitted module can make an inattentive host check
  (`HOST_ABI.md` §버전, `SPEC-iface-hash.md` §5.1).

## Running it

```
cargo test -p ml_oracle --test c_host -- --nocapture
```

With no MSVC installed the test prints `GATE_D_SKIPPED` and returns — **a skip is not a
pass**. CI sets `MATHLESS_GATE_D=require`, which turns a missing toolchain into a failure so
the gate cannot quietly stop running.
