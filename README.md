<div align="center">

<img src="docs/assets/hero.svg" width="100%" alt="Mathless: typed logic, compiled ahead of time into a native module that your application loads over a plain C ABI. No source shipped, no host rebuild, no runtime VM.">

<br>

[![CI](https://github.com/xzawed/Mathless/actions/workflows/ci.yml/badge.svg)](https://github.com/xzawed/Mathless/actions/workflows/ci.yml)
![Rust](https://img.shields.io/badge/rust-1.97.1-orange?logo=rust&logoColor=white)
![Status](https://img.shields.io/badge/status-Phase%201%20complete-blue)
![Target](https://img.shields.io/badge/target-Windows%20x64-informational)
![License](https://img.shields.io/badge/license-Apache--2.0%20OR%20MIT-blue)

**[Quick start](#quick-start)** ·
**[How it works](#how-it-works)** ·
**[Host integration](#host-integration)** ·
**[Language](#the-language-at-a-glance)** ·
**[Status](#status)** ·
**[Docs](#documentation)** ·
**[한국어](README.ko.md)**

</div>

---

## What is Mathless?

You maintain a native application, and some of its rules keep moving: pricing, discounts,
eligibility, the things each customer wants slightly differently. Recompiling the whole host
for every change is not practical. Shipping those rules as readable source is not acceptable
either.

**Mathless is a small, statically typed language for that gap.** You write the rules in it,
the compiler turns them into a native module **at compile time**, and your application loads
that module over a plain **C ABI**. What you ship is the binary.

| | |
|---|---|
| **You write** | Business rules in a small typed language — `.mls` source files |
| **You ship** | One native Windows x64 module (`.dll`) and thin bindings for the host — never the source |
| **Your host does** | Loads the module and calls typed functions across the C ABI — the host is never rebuilt |
| **At run time** | Native machine code and nothing else — no interpreter, no bytecode VM |
| **Built for** | Native hosts: C and C++ first, then Object Pascal, then C# — [which are verified today](#status) |

> [!NOTE]
> Mathless is in active development. Phase 1 — the vertical slice from source to a module a real
> host calls — is complete, and both official hosts, C and Object Pascal, are gated in CI. The
> surface is small on purpose, and [Honest limits](#honest-limits) says exactly where it stops.
> Since then the work has gone into the language itself: lists, `for` and `break`, `else`, functions
> with several results. Each was added after measuring where rules written in Mathless became long
> or wrong.

---

## Why

<p align="center">
  <img src="docs/assets/why.svg" width="100%" alt="Without Mathless a rule change means rebuilding and redeploying the whole host, or shipping the rule as readable, loosely typed script source. With Mathless the rule is edited in a typed language, compiled by mlc build into one native module, and loaded by a host whose binary does not change.">
</p>

A native product has no safe way to take logic written outside it — by a customer, another
team, or an AI — and run it. Rebuilding the host for every rule change is slow. Embedding a
scripting language is flexible, but it is weak on typing and weaker still on protecting what
you hand to a customer. Writing plugin DLLs in the host's own language means every plugin
re-learns the boundary rules by hand. Mathless keeps the typed, native side and makes it
loadable. Four commitments hold throughout,
and the rest of this file is measured against them:

| Commitment | What it means in practice |
|---|---|
| **Native only** | No default VM and no bytecode runtime. The module is machine code. |
| **No source shipped** | What you distribute is a native shared library. The `.mls` stays on your build machine. |
| **The C ABI is the one first-class boundary** | Per-language bindings are thin wrappers over it — no host language is privileged. |
| **Protection is reported as cost, never as impossibility** | We measure the exported-symbol set, the stripped size and the absence of source in the artifact, and never translate those into "reversing difficulty". |

---

## How it works

<p align="center">
  <img src="docs/assets/pipeline.svg" width="100%" alt="At compile time mlc build parses the .mls source, type-checks it, lowers it to a backend-independent typed IR and generates a native module. At run time your application loads the module and calls it across the C ABI.">
</p>

Everything happens at compile time. `mlc` runs lex, parse and typecheck, lowers the program to a
backend-independent typed IR, then generates code. Today's backend is a provisional one
([D19](docs/DECISIONS.md)): it emits `no_std`, `extern "C"` Rust and builds it as a `cargo`
cdylib — which is why the machine that **runs `mlc`** needs the Rust toolchain, and the machine
that **runs your application** does not.

The module is a Windows `.dll` today; a Linux `.so` is a target we have not taken on yet.
Nothing interprets anything at run time. The host loads native code and calls it like any other
library.

---

## Quick start

From an empty Windows machine to a C program calling a compiled rule. Every command and every
output below was run on Windows 11 x64 before it was written down.

```mermaid
flowchart LR
    A["discount.mls<br/>your rule"] -- "mlc build" --> B["discount.dll<br/>+ .h · .pas · .lib"]
    B -- "link the .lib<br/>or LoadLibrary" --> C["your application"]
    C -- "mlx_discount(100.0, true)" --> D(["90.0"])
```

### 1. Install the prerequisites

| Tool | Why | Check |
|---|---|---|
| **Windows x64** | The only target today | — |
| **Rust**, via [rustup](https://rustup.rs) | Builds `mlc`, and `mlc` uses `cargo` to build each module. The repository pins **1.97.1** in `rust-toolchain.toml`; rustup installs it on first use. | `cargo --version` |
| **MSVC Build Tools**, workload *Desktop development with C++* | The linker Rust uses on Windows, and `cl` for a C host | `cl` in a *Developer Command Prompt* |
| **Git** | To clone the repository | `git --version` |

Contributors who run the full test suite need a little more — see
[CONTRIBUTING.md](CONTRIBUTING.md).

### 2. Build the compiler

```powershell
git clone https://github.com/xzawed/Mathless.git
cd Mathless
cargo build --release -p mlc          # produces target\release\mlc.exe
```

### 3. Write a rule

[`examples/discount.mls`](examples/discount.mls) is already in the repository:

```rust
export fn discount(price: f64, vip: bool) -> f64 {
  if vip { return price * 0.9 }
  return price
}
```

### 4. Compile it into a module

```powershell
.\target\release\mlc.exe build examples\discount.mls -o out
```

```text
mlc: wrote
  out\discount.dll
  out\discount.h  (C header — verified against a real MSVC C host, acceptance D)
  out\discount.pas  (Delphi: CI checks it with Free Pascal, not Delphi)
  out\discount.lib  (MSVC import library — link against it instead of GetProcAddress)
```

Either all four files land or none do: `mlc` stages them first and moves them into place
together.

### 5. Call it from your application

Save this as `out\app.c`, next to the generated files:

```c
#include <stdio.h>
#include "discount.h"

int main(void) {
    /* Refuse a module built against a different interface (see "Host integration"). */
    if (ml_iface_hash_discount() != ML_DISCOUNT_IFACE_HASH) {
        puts("refusing discount.dll: built against a different interface");
        return 1;
    }
    printf("%.1f\n", mlx_discount(100.0, true));   /* 90.0  */
    printf("%.1f\n", mlx_discount(100.0, false));  /* 100.0 */
    return 0;
}
```

Then, from a *Developer Command Prompt for VS* (x64):

```bat
cd out
cl /nologo /W4 /WX /std:c11 app.c discount.lib
.\app.exe
```

```text
90.0
100.0
```

That is the whole loop. Change the rule, run `mlc build` again, and replace `discount.dll` —
the host executable does not change.

<details>
<summary><b>Variant: bind at run time with <code>LoadLibrary</code></b> — no <code>.lib</code> needed</summary>

```c
#include <stdio.h>
#include <windows.h>
#include "discount.h"

typedef uint64_t (*iface_fn)(void);
typedef double   (*discount_fn)(double, bool);

int main(void) {
    HMODULE m = LoadLibraryA("discount.dll");
    if (!m) { puts("discount.dll not found"); return 1; }

    iface_fn    iface    = (iface_fn)GetProcAddress(m, "ml_iface_hash_discount");
    discount_fn discount = (discount_fn)GetProcAddress(m, "mlx_discount");
    if (!iface || !discount || iface() != ML_DISCOUNT_IFACE_HASH) {
        puts("refusing discount.dll: missing symbol or different interface");
        return 1;
    }
    printf("%.1f\n", discount(100.0, true));       /* 90.0 */
    FreeLibrary(m);
    return 0;
}
```

Built with `cl /nologo /W4 /WX /std:c11 app.c` and run beside `discount.dll`: prints `90.0`.
This is the path [`hosts/c-host`](hosts/c-host/README.md) gates in CI.

</details>

<details>
<summary><b>Variant: Object Pascal (Free Pascal)</b> — through the generated <code>.pas</code> unit</summary>

```pascal
program app;
{$APPTYPE CONSOLE}
uses discount;
begin
  if ml_iface_hash_discount <> ML_DISCOUNT_IFACE_HASH then
  begin
    WriteLn('refusing discount.dll: built against a different interface');
    Halt(1);
  end;
  WriteLn(mlx_discount(100.0, True):0:1);    { 90.0 }
  WriteLn(mlx_discount(100.0, False):0:1);   { 100.0 }
end.
```

This exact program was compiled with Free Pascal 3.2.2 (`fpc -Px86_64 -Mdelphi -Sew app.dpr`)
and printed `90.0` and `100.0`. The unit is written in the Delphi dialect, so Delphi is a
compatibility target, but it is not an official host: the real-Delphi gate
(`MATHLESS_GATE_DELPHI` on [`hosts/delphi-host`](hosts/delphi-host/README.md)) last passed on
2026-09-26 and no machine runs it now — see [Status](#status).

</details>

### What `mlc build` writes

| File | What it is | Who uses it |
|---|---|---|
| `discount.dll` | The native module — your rules as machine code | Shipped with your application and loaded at run time |
| `discount.h` | C header: declarations, the interface fingerprint, error and constant macros | A C or C++ host, at compile time |
| `discount.pas` | Object Pascal import unit (Delphi dialect): the same declarations as `cdecl` externals | An Object Pascal host, at compile time |
| `discount.lib` | MSVC import library | A C host that links instead of calling `GetProcAddress` |

---

## Host integration

<p align="center">
  <img src="docs/assets/abi-hub.svg" width="100%" alt="A Mathless module exports plain C functions. C and C++ hosts bind through the generated header and import library or through LoadLibrary; Object Pascal hosts bind through the generated import unit. C# and other C-FFI hosts use the same boundary; they are measured outside CI only.">
</p>

Every module exports the functions you mark `export`, plus two reserved symbols, and nothing
else. The full export set and its measurement live in [docs/SECURITY.md](docs/SECURITY.md); the
contract a host author builds against is [docs/HOST_ABI.md](docs/HOST_ABI.md).

### The load-time handshake

A host checks two things before its first call, and refuses the module if either does not match.

```mermaid
sequenceDiagram
    autonumber
    participant H as Your host
    participant M as discount.dll
    H->>M: load it (LoadLibrary, or bound at start-up through discount.lib)
    H->>M: ml_module_abi_version()
    M-->>H: ABI version
    Note over H: refuse the module on a major mismatch
    H->>M: ml_iface_hash_discount()
    M-->>H: interface fingerprint
    Note over H: compare with ML_DISCOUNT_IFACE_HASH from discount.h<br/>refuse the module if they differ
    H->>M: mlx_discount(100.0, true)
    M-->>H: 90.0
```

**Why the fingerprint matters.** Export names stay the same when an interface changes, so a
module built against a different signature resolves perfectly well — and the call then returns
a wrong value or crashes. The fingerprint changes when a name (a parameter's too), a type, the
parameter order, an `out` marker, an error code or an `export const` changes; a change to a rule
inside a function *body* does not change it. Both
reference C hosts refuse a drifted module (measured). A third-party host gets this protection
only if it makes the same check.

### What your signature becomes

Every row below is copied from a header `mlc` generated from the [examples](examples/).

| You write in `.mls` | The host sees in C |
|---|---|
| `export fn discount(price: f64, vip: bool) -> f64` | `double mlx_discount(double, bool)` |
| `export fn unit_price(total: f64, qty: i32) -> f64!` | `int32_t mlx_unit_price(double, int32_t, double* out_value)` |
| `export fn line_check(qty: i32, out tier: i32) -> i32!` | `int32_t mlx_line_check(int32_t, int32_t* tier, int32_t* out_value)` |
| `export fn full_name(first: string, last: string) -> string!` | `int32_t mlx_full_name(const char*, const char*, char* ml_buf, int32_t ml_cap, int32_t* ml_needed)` |
| `export fn how_many(flags: [bool]) -> i32` | `int32_t mlx_how_many(const bool* flags, int32_t flags_len)` |
| `export fn allocate(stock: [i32], want: i32) -> [i32]!` | `int32_t mlx_allocate(const int32_t* stock, int32_t stock_len, int32_t want, int32_t* ml_buf, int32_t ml_cap, int32_t* ml_needed)` |

- A **fallible** function (`-> T!`) returns an `int32_t` status. A scalar result goes through
  `out_value`, always the last parameter; a string or array result goes into the host's buffer
  through `ml_buf`, `ml_cap` and `ml_needed` instead.
- An **array parameter** arrives as a borrowed pointer plus a length the compiler appends, so one
  `.mls` parameter becomes two C parameters.
- `bool` is one byte on both sides. In Object Pascal that is `Boolean`, never `LongBool`.

### Status codes

| Status | Constant | Meaning | Read the out-parameter? |
|---|---|---|---|
| `0` | `ML_ST_OK` | Success | **Yes** |
| `> 0` | `ML_<MODULE>_ERR_<NAME>` | Your own `error NAME = N`, raised by `fail NAME` | No |
| `-1` | `ML_ST_INSUFFICIENT_BUFFER` | The host's buffer is too small; `*ml_needed` holds the exact size; nothing was written | No |
| `-2` | `ML_ST_INDEX_OUT_OF_RANGE` | An array index, or an end of `xs[from..to]` or `byte_slice`, was out of bounds; also arrays of different lengths given to `positions_desc`, and a number `fixed` cannot write | No |
| `-3` | `ML_ST_OVERFLOW` | An `i32` overflow, or an `f64 as i32` with no value, inside a `-> T!` function | No |
| `-4` | `ML_ST_OUT_OF_MEMORY` | There was no memory for a list the module makes for itself; a larger buffer does not help | No |

Negative values are reserved for the ABI; a module never invents one. A host may treat any
negative value it does not know as "the call failed for a reason this host predates". A
generated header defines the negative codes its own module can return, `ML_ST_OK` lives in the
hand-written [`runtime/ml_abi.h`](runtime/ml_abi.h), and [docs/HOST_ABI.md](docs/HOST_ABI.md) is
the reference for every reserved code.

### Strings and arrays: the caller allocates

The module allocates nothing for the host to free, and never owns host memory. Lists a rule makes
for itself live in the process heap and are given back before the call returns. When a function returns a string or an
array, the host passes a buffer and its capacity; if that is too small, the call fails and says
exactly how much to allocate.

```mermaid
sequenceDiagram
    participant H as Your host
    participant M as receipt.dll
    H->>M: mlx_label(1234, buf, 2, &needed)
    M-->>H: status -1 and needed = 5 — nothing written
    Note over H: allocate 5 bytes (the NUL included)
    H->>M: mlx_label(1234, buf, 5, &needed)
    M-->>H: status 0 and buf = "1234"
```

Measured with [`examples/receipt.mls`](examples/receipt.mls) and a C host: the first call
returned `-1` with `needed=5`, the second returned `0` with `"1234"`. A string capacity counts
**bytes**; an array capacity counts **elements**. Because the capacity is checked before the
first write, a call that does not fit writes nothing at all.

---

## The language at a glance

```rust
// examples/quote.mls: two reusable rules, each fallible, shared by an export
error E_BAD_QTY = 1
error E_DIV0    = 2

fn check_qty(qty: i32) -> i32! {
  if qty < 1 { fail E_BAD_QTY }
  if qty > 10000 { fail E_BAD_QTY }
  return qty
}

fn safe_div(a: f64, b: f64) -> f64! {
  if b == 0.0 { fail E_DIV0 }
  return a / b
}

export fn unit_price(total: f64, qty: i32) -> f64! {
  let q = try check_qty(qty)
  return try safe_div(total, q as f64)
}
```

Called from C, `mlx_unit_price(100.0, 4, &unit)` returns `0` with `unit = 25.00`, and
`mlx_unit_price(100.0, 0, &unit)` returns `1`, which is `ML_QUOTE_ERR_E_BAD_QTY` (measured).
Neither helper reaches the export table.

Rules over whole lists read the same way. This is the core of
[`examples/picking.mls`](examples/picking.mls): orders are filled from one stock, the most urgent
first, each whole or not at all.

```rust
fn filled(stock: [i32], items: [i32], wanted: [i32], urgency: [i32]) -> [bool]! {
  try check_orders(stock, items, wanted, urgency)
  let order = positions_desc(urgency)
  let mut left = stock
  let mut done = [false; len(items)]
  for place in 0..len(order) {
    let at = order[place]
    let item = items[at]
    if left[item] >= wanted[at] {
      left[item] = left[item] - wanted[at]
      done[at] = true
    }
  }
  return done
}
```

With 5 and 2 pieces in stock, and orders for 3 of the first, 3 of the first and 2 of the second item
with urgencies 1, 9 and 5, the export that calls it answers `false`, `true`, `true` (measured): the
second order goes first and leaves too little for the first.

| Area | What compiles today |
|---|---|
| **Types** | `f64`, `bool`, `i32`, `string`, and arrays `[i32]`, `[f64]`, `[bool]` |
| **Functions** | `export fn` is visible to the host; `fn` is internal and callable from other functions. Recursion is rejected at compile time. |
| **Locals** | `let`, `let mut`, assignment |
| **Control flow** | `if` / `else if` / `else`, `while`, `for i in a..b` (`b` is not visited), `return`. An `if` with an `else` is also a value: `let fee = if vip { 0 } else { 3000 }`. `break` ends the innermost loop; there is no `continue`. |
| **Operators** | `+ - * /`, `%` on `i32`, comparisons, unary `-` and `!`, short-circuit `&&` and `\|\|` |
| **Conversions** | Explicit `as` between the numeric types; `i32 as string` renders a number |
| **Strings** | Parameters and `-> string!` returns. An internal function may return text too, `-> string`, and the caller joins it in its own `return`. `==` and `!=` compare bytes. `+` concatenates and `byte_slice` cuts, but neither result can be named: a concatenation can only be returned, and a slice returned or compared. |
| **Arrays** | Read-only borrowed parameters; `len(xs)`; bounds-checked `xs[i]`, so a function that indexes must be `-> T!`. Returned as a list, `return xs`, or by declaring the length first, `result n`, then writing `result[i] = e`. |
| **Lists** | `let mut xs = [0; n]` makes one of `i32`, `f64` or `bool`, `xs[i] = v` writes an element, `push(xs, v)` adds one to the end of a list, `let mut left = stock` copies an array, and `xs[from..to]` copies a part of one. `positions_desc(xs)` and `positions_asc(xs)` give the positions of the elements in order, and more arrays decide ties: `positions_desc(points, differences)`. An internal function returns one too, `let order = try ranked(xs)`, or several beside other results. The memory is given back when the block that made it ends. The function must be marked `!`, because there may be no memory. |
| **Errors** | `-> T!`, `error NAME = N`, `fail NAME`; `try f(x)` passes a callee's failure straight up. An internal function that only checks has no result, `fn check(x: i32)!`, and is called as `try check(x)` |
| **Several results** | `out` parameters on exported functions; `-> (a: i32, b: i32)` on internal ones, received with `let (a, b) = …`. An array may be among them: `-> (rows: [i32], total: i32)!` |
| **Constants** | `const N = 8` takes no type, the value decides it; `const` stays inside the module; `export const` is an `i32` the header names `ML_<MODULE>_CONST_<NAME>`, and the fingerprint covers it |
| **Built-ins** | `floor`, `ceil`, `round`, `trunc` (identical to C's `<math.h>`), `min` and `max` of two numbers, `positions_desc` and `positions_asc`, `len`, `byte_len`, `byte_slice`, `fixed` (decimal formatting), `grouped` (the same with thousands separators) |

**Arithmetic rules worth knowing.** `i32` division by zero gives `0` rather than a trap. Inside a
`-> T!` function an `i32` result that overflows fails with `ML_ST_OVERFLOW` instead of
wrapping; a pure arithmetic expression is computed exactly and checked once, where it narrows to
`i32`. An `f64` division by zero gives `inf` or `NaN`, and that value crosses the ABI unchanged —
check `isfinite` in the host. [docs/LANGUAGE.md](docs/LANGUAGE.md) keeps the definitive list,
including what does **not** compile.

---

## Status

Measured on `main`, on Windows x64 with the pinned toolchain. On every pull request and every
push to `main`, CI runs `fmt`, `clippy` and the test suite on two jobs: `windows-latest`, where the acceptance tests actually execute, and
`ubuntu-latest`, which compiles the platform-independent frontend as insurance.

| Host path | How it binds | Gate | Where it runs |
|---|---|---|---|
| Rust oracle (`kernel32`) | `LoadLibraryW` | acceptance A–C | CI |
| C host, MSVC — [`hosts/c-host`](hosts/c-host/README.md) | `LoadLibrary` + `GetProcAddress` | `MATHLESS_GATE_D` | CI |
| C host, MSVC — [`hosts/c-host-link`](hosts/c-host-link/README.md) | `#include` + the `.lib` | `MATHLESS_GATE_D` | CI |
| Object Pascal host, Free Pascal — [`hosts/delphi-host`](hosts/delphi-host/README.md) | the `.pas` unit, x64 | `MATHLESS_GATE_FPC_HOST` | CI |
| Every generated `.pas` compiles (Free Pascal) | — | `MATHLESS_GATE_FPC` | CI |
| Delphi, real `dcc64` (through `bds.exe -b`) — a compatibility target, not an official host | the `.pas` unit | `MATHLESS_GATE_DELPHI` | **nowhere now** — last passed 2026-09-26 |
| C++, C# and Python — not official hosts | the `.h` and `.lib`; P/Invoke; `ctypes` | none | **outside CI** — last run 2026-12-28 |

- **Acceptance A, B, C and D all pass.** It compiles, the oracle calls it, the export and size
  proxies hold, and a real C host loads the same module. Both C hosts check the module's
  interface fingerprint first and refuse one that drifted.
- **Both official hosts are gated in CI.** The two official hosts (decision D14) are C and Object
  Pascal, and each has a required CI gate: `MATHLESS_GATE_D` for C, `MATHLESS_GATE_FPC_HOST` for
  Object Pascal. Delphi was the second official host until 2026-12-07. It was replaced because
  nothing could verify it any more.
- **C++, C# and Python call the same modules, but only outside CI.** A separate private repository
  holds hosts in C, C++, C#, Free Pascal and Python. Each makes the same 21,500 calls to 43 exports
  in 17 modules, and no answer differs from a reference written apart from the `.mls`. It is a
  measurement and not a gate: no pull request runs it. In CI, C++ is checked only as far as compiling
  the generated header, and `mlc` generates no binding for C# or Python.
- **The module is small.** The stripped `no_std` build of `discount` is about 9.0–9.5 KB; the
  exact byte count depends on the machine's linker, so [docs/SECURITY.md](docs/SECURITY.md)
  keeps the measurements. It exports only the functions you declare plus the reserved symbols
  the ABI defines, cross-checked against `dumpbin /exports` so it does not rest on our own PE
  reader alone.
- **Free Pascal proves nothing about Delphi.** Free Pascal's `-Mdelphi` is dialect emulation,
  and the two disagree on something as basic as what `string` means. The CI host also runs a
  second time under `-Mdelphiunicode` to measure exactly that difference. The real-Delphi gate
  last passed on 2026-09-26. Since then the only Delphi licence was revoked and the install
  removed, so no machine runs it, and CI never could (no Delphi, no interactive session). Every
  change to the `.pas` generator since then has been checked by Free Pascal alone.

For current numbers, open decisions and the next piece of work, see
[docs/STATUS.md](docs/STATUS.md).

---

## Protection

<p align="center">
  <img src="docs/assets/ship.svg" width="100%" alt="The .mls source, comments and file names stay on your build machine. mlc build turns them into a stripped native module with minimal exports and no source inside, plus .h, .pas and .lib bindings that carry declarations and no rule logic.">
</p>

The goal is to **raise the cost of analysis and tampering**, not to promise that a module cannot
be reversed. Protection comes in stages, and only the first one exists today:

| Stage | What it adds | Today |
|---|---|---|
| **P0** | No source in the artifact · stripped symbols · minimal exports · ABI version and interface fingerprint | ✅ measured |
| **P1** | Module integrity hash or signature · separate development and release builds · an explicit allow-list of host functions | ⏳ not implemented |
| **P2** | Obfuscation and control-flow transforms · encrypted loading · optional commercial protectors | ⏳ not implemented |

The interface fingerprint is **not** an integrity check: it catches a module swapped by mistake,
not one changed on purpose. [docs/SECURITY.md](docs/SECURITY.md) holds the stages, the threats
and every measured proxy.

---

## Honest limits

- **Windows x64 for now.** A Linux `.so` target is a decision we have not taken yet, rather than
  an oversight.
- **The surface is small on purpose.** [docs/LANGUAGE.md](docs/LANGUAGE.md) lists exactly what
  compiles today, and what does not. Structs, 64-bit integers, callbacks and host functions the
  module can call are not implemented.
- **A call into a module may not return.** A `while` loop can run forever, and nothing across the
  C ABI can time it out or cancel it. Treat modules as trusted code, and call them on a worker
  thread if your host has to stay responsive.
- **The target machine needs the Visual C++ runtime.** `dumpbin /imports` on `discount.dll` lists
  `KERNEL32.dll`, `VCRUNTIME140.dll` and the Universal CRT, so the machine running your
  application needs the Microsoft Visual C++ Redistributable. It does not need Rust.
- **Names are provisional.** The `.mls` and `.mll` extensions, and the C API names, may still
  change.
- **A killed build leaves a staging directory behind.** `mlc build` stages its four files in a
  `.mlc-stage-<pid>-<n>` directory inside the output directory, so that either all four land or
  none do. It removes that directory on success *and* on failure — but a process that is killed
  outright never gets to. Measured: that leftover is inert, and the next build into the same
  directory succeeds normally, so it is litter you can delete.
  **One exception, and `mlc` says so when it happens:** if a failed build could not put your
  previous artifacts back, it *keeps* the staging directory on purpose and prints
  `… could NOT be put back — N file(s) are left in <dir> and must be moved back by hand`.
  That directory holds the only copy of those files. Delete a `.mlc-stage-*` only when no such
  message was printed.

---

## FAQ

<details>
<summary><b>Is this a scripting language?</b></summary>

No. Nothing is interpreted at run time and there is no bytecode VM — running a VM as the default
execution model is a rejected alternative ([docs/DECISIONS.md](docs/DECISIONS.md)). `mlc`
compiles ahead of time, and the host calls native code.

</details>

<details>
<summary><b>Does the machine running my application need Rust, or Mathless?</b></summary>

No. Rust is needed where you run `mlc`. The machine running your application needs the `.dll`
and the Microsoft Visual C++ runtime it imports — see [Honest limits](#honest-limits).

</details>

<details>
<summary><b>Can I replace a module without rebuilding the host?</b></summary>

Yes, as long as the interface is the same — that is the point. If you change a function's
signature, the interface fingerprint changes, and a host that performs the
[handshake](#the-load-time-handshake) refuses the new module instead of calling it with the wrong
types. Rebuild the host against the new header in that case.

</details>

<details>
<summary><b>Is a compiled module safe from reverse engineering?</b></summary>

No binary is. Mathless raises the cost of analysis and tampering — no source in the artifact,
stripped symbols, minimal exports — and reports those as measured proxies. Integrity checks and
obfuscation are later stages (P1 and P2) and are not implemented. See [Protection](#protection).

</details>

<details>
<summary><b>Which hosts can use it?</b></summary>

Any host that can call a C function can bind to the module, because the C ABI is the boundary.
What is **verified** is narrower and is listed under [Status](#status). The two official hosts are
both gated in CI: C (two ways) and Object Pascal (Free Pascal). Delphi is a compatibility target.
A local gate verified it until 2026-09-26, and no machine runs that gate now. C++, C# and Python
hosts call the same modules outside CI; `mlc` generates no binding for C# or Python.

</details>

---

## Repository layout

```text
Mathless/
├── compiler/            mlc: lex → parse → typecheck → IR → codegen, and the `mlc build` CLI
├── hosts/
│   ├── rust-oracle/     loads modules through kernel32; holds the acceptance tests and doc guards
│   ├── c-host/          C11 host that binds at run time (LoadLibrary / GetProcAddress)
│   ├── c-host-link/     C11 host that binds at link time (#include + .lib)
│   └── delphi-host/     Object Pascal host, built by Free Pascal (named from when Delphi was official)
├── runtime/             ml_abi.h — the reserved half of the C ABI, written as a contract
├── examples/            .mls programs the tests compile
└── docs/                design, decisions, status and history
```

---

## Documentation

| Document | What it covers |
|----------|----------------|
| [docs/STATUS.md](docs/STATUS.md) | Measured state of `main`, open decisions, and the next slice |
| [docs/HISTORY.md](docs/HISTORY.md) | The index of the dated session log (`§9-N`), newest first — one stub per entry, whose text is in `docs/history/9-N.md`. An archive: look up the entry a document cites, not the whole log. `docs/history/` also holds the ▶ block records and the STATUS sections moved out on 2026-09-25 |
| [docs/VISION.md](docs/VISION.md) | Why Mathless exists, and what success looks like |
| [docs/LANGUAGE.md](docs/LANGUAGE.md) | The language, for whoever writes `.mls`: every rule by subject, with examples that CI compiles and calls, and what is not there yet |
| [docs/LANGUAGE_DESIGN.md](docs/LANGUAGE_DESIGN.md) | Why the language is the way it is, where it is meant to go, and what another backend has to keep |
| [docs/HOST_ABI.md](docs/HOST_ABI.md) | The C ABI, host integration, and the liveness contract |
| [docs/SECURITY.md](docs/SECURITY.md) | Protection goals, stages, and the measured proxies |
| [docs/ROADMAP.md](docs/ROADMAP.md) | MVP → expansion |
| [docs/DECISIONS.md](docs/DECISIONS.md) | Confirmed decisions (D01–D23) and rejected alternatives |
| [docs/OPEN_QUESTIONS.md](docs/OPEN_QUESTIONS.md) | What is still undecided, and what each answer would cost |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | The intended pipeline and module boundaries |
| [docs/COMPETITIVE.md](docs/COMPETITIVE.md) | Where this sits next to the alternatives |
| [docs/GLOSSARY.md](docs/GLOSSARY.md) | The terms this repository uses precisely |
| [docs/slices/](docs/slices/README.md) | Per-feature SPECs — the unit of work — and their status |
| [runtime/](runtime/README.md) · [hosts/c-host/](hosts/c-host/README.md) · [hosts/c-host-link/](hosts/c-host-link/README.md) · [hosts/delphi-host/](hosts/delphi-host/README.md) | The C ABI header, and the three host directories that consume it |
| [CONTRIBUTING.md](CONTRIBUTING.md) | Setting up a machine, the workflow, and the gates |

---

## Contributing

Every change arrives as a pull request; nothing is committed to `main` directly. Work is
spec-first and test-driven: a feature starts as a SPEC in [docs/slices/](docs/slices/README.md),
then a failing test, then the code.

To run what the authoritative CI job runs, set every gate it requires — a skipped gate is not a
passed gate:

```bash
MATHLESS_GATE_D=require MATHLESS_GATE_FPC=require MATHLESS_GATE_FPC_HOST=require cargo test --workspace --locked
```

**Setting up a machine** — what to install, and which measurements legitimately differ on
another one — is in [CONTRIBUTING.md](CONTRIBUTING.md). The suite needs Rust and the MSVC
Build Tools, plus Free Pascal for the Pascal gates; third-party Rust dependencies are zero.
Where to start work is the "▶ 여기서 시작한다" block in [docs/STATUS.md](docs/STATUS.md) §9.

---

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option. This is the Rust ecosystem's usual pair: MIT keeps things simple and
GPLv2-compatible, and Apache-2.0 adds an explicit patent grant.

**What `mlc` produces from your source is yours** — see
[LICENSE-OUTPUT-EXCEPTION](LICENSE-OUTPUT-EXCEPTION). The generated `.dll`, `.h`, `.pas` and `.lib`
carry no obligation from the licences above, even though a generated header is mostly our
template text — a generated header for a one-function module carries a single declaration line
from your source and everything else from ours, which is exactly why the exception is written
down rather than assumed. It covers **output only**; the compiler itself stays Apache-2.0 OR
MIT. It is not legal advice.

Unless you say otherwise, any contribution you intentionally submit for inclusion in this work,
as defined in the Apache-2.0 license, is dual licensed the same way, with no extra terms.
