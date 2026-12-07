# `hosts/delphi-host` — D14's Object Pascal host, built and run in CI by Free Pascal

**This is one of the two official hosts (D14: C + Object Pascal, since 2026-12-07).**
`MATHLESS_GATE_FPC_HOST` builds it with Free Pascal and runs it against real modules on every
CI run. The directory keeps its old name from when Delphi was the official Pascal host.

**Delphi is a compatibility target, not an official host.** `MATHLESS_GATE_DELPHI` builds this
same file with `dcc64` and runs it. It last passed on 2026-09-26, and since 2026-12-07 no machine
has a Delphi to run it — the only licence was revoked and the install removed, with no plan to
restore it. The edition it last ran on refused command-line builds, so the gate drove the IDE
instead (`bds.exe -b`), which that edition allowed. The gate is kept: whoever has a Delphi can
run it.

**What that does and does not mean, separated:**

- **`dcc64` runs nowhere.** Dialect differences — the ones `-Mdelphi` only emulates — are
  caught by nothing today. CI never had a Delphi or an interactive desktop session.
- **This `host.dpr` IS built and run in CI.** `MATHLESS_GATE_FPC_HOST: require` has Free
  Pascal compile it and load real x64 modules, so a syntax error or a broken check here fails
  the windows job. Whoever edits this file gets told by CI; a change that only real Delphi
  would notice goes unnoticed unless someone with a Delphi runs `MATHLESS_GATE_DELPHI`.

This file has three times described a state it had already left, so the record is kept below
rather than rewritten:

- **2026-09-02** — `dcc64` was not on this machine (measured: absent from PATH and disk).
  `host.dpr` was a draft that nothing had ever compiled.
- **2026-09-07** (§9-14, §9-15) — Free Pascal compiled it first and that run found a real
  defect in it; a Delphi IDE build then passed every check by hand (`GATE_DELPHI_OK`).
- **2026-09-09** (§9-20) — the gate learned the `bds.exe -b` fallback, so the run repeats.
- **2026-12-07** (§9-77) — the Delphi licence was revoked and the install removed; the gate's
  last green run was 2026-09-26 (§9-71).
- **2026-12-07** (§9-78) — D14 was reversed: the official pair is now C + Object Pascal, so
  this host, as Free Pascal builds it, is an official gate in its own right.

## Why it exists

`D14` names **C + Object Pascal** as the two official hosts. `hosts/c-host` proves the C half
in CI; this directory proves the Object Pascal half in CI, through Free Pascal. The failure
mode it exists to catch is not hypothetical, and it is one **no C host can reach**: passing a Delphi `UnicodeString` where a `PAnsiChar` is expected **compiles, does
not crash, and matches no code at all**. The module cannot detect it — it sees bytes. That
hazard is now measured rather than feared (§9-23), and this host writes all three spellings
on purpose so the gate pins what each one sends.

## Running it

```
cargo test -p ml_oracle --test delphi_host -- --nocapture
```

Without a compiler this prints `GATE_DELPHI_SKIPPED` and returns. **A skipped gate is not a
passed gate** — the message says so on purpose.

To demand it instead:

```
MATHLESS_GATE_DELPHI=require cargo test -p ml_oracle --test delphi_host -- --nocapture
```

`require` turns a missing compiler into a failure instead of a skip, and that is how this
host was verified. **CI does not set it, and cannot**: the runner has neither Delphi nor an
interactive desktop session. While the install with the revoked licence was still present, the
test did not skip: the IDE build made no progress and the 300-second liveness deadline failed
it, twice (§9-76.5). What the IDE was waiting for was never seen.

## What it checks

The core paths `hosts/c-host` covers, from the other language — **plus two axes a C host
cannot reach at all**: the `@Arr[0]` idiom on an empty dynamic array (nil without `$R+`, an
exception with it), and `Boolean`'s one-byte stride, which produced a silently wrong `TFFF`
before acceptance E closed it. Array input and array return are in the list below as of
2026-09-12.

- the load-time gate — abi version **and** interface fingerprint (`SPEC-iface-hash`);
- scalars, with `Boolean` as **1 byte** (the generated unit says so; `LongBool` would read
  three bytes of noise);
- D17 — status plus an out-param, and the out-param **untouched** when the call fails;
- Q12 — the caller's buffer, with truncation as a failure that writes **nothing** (canary),
  and a declared `out` ordered before the buffer triple (DP-O1).

## One real difference from the C host

`hosts/c-host` resolves every symbol with `LoadLibrary`/`GetProcAddress`. The generated `.pas`
instead declares `external ML_MODULE`, which is bound when the **program** loads. So this
host cannot decline to start when a module is missing — the loader refuses first and the
process never reaches `begin` (measured in CI with Free Pascal: no output, exit `0xC0000135`). The fingerprint check is therefore written as *refuse to
use*, not *refuse to load*. That difference between the two official hosts is worth knowing
before anyone writes a binding for a third language.
