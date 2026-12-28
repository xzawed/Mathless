<div align="center">

<img src="docs/assets/hero.svg" width="100%" alt="Mathless: 타입 있는 로직을 컴파일 타임에 네이티브 모듈로 만들고, 애플리케이션은 그것을 C ABI로 로드합니다. 소스를 배포하지 않고, 호스트를 다시 빌드하지 않으며, 런타임 VM이 없습니다.">

<br>

[![CI](https://github.com/xzawed/Mathless/actions/workflows/ci.yml/badge.svg)](https://github.com/xzawed/Mathless/actions/workflows/ci.yml)
![Rust](https://img.shields.io/badge/rust-1.97.1-orange?logo=rust&logoColor=white)
![Status](https://img.shields.io/badge/status-Phase%201%20complete-blue)
![Target](https://img.shields.io/badge/target-Windows%20x64-informational)
![License](https://img.shields.io/badge/license-Apache--2.0%20OR%20MIT-blue)

**[빠른 시작](#빠른-시작)** ·
**[동작 방식](#동작-방식)** ·
**[호스트 연동](#호스트-연동)** ·
**[언어](#언어-한눈에-보기)** ·
**[검증 현황](#검증-현황)** ·
**[문서](#문서)** ·
**[English](README.md)**

</div>

---

## Mathless는 무엇인가

네이티브 애플리케이션을 운영하다 보면 자주 바뀌는 규칙이 있습니다. 가격, 할인, 자격 조건처럼
고객마다 조금씩 다른 것들입니다. 그때마다 호스트 전체를 다시 컴파일하기는 어렵습니다. 그렇다고
그 규칙을 읽을 수 있는 소스로 배포할 수도 없습니다.

**Mathless는 바로 그 틈을 위한 작은 정적 타입 언어입니다.** 규칙을 이 언어로 쓰면 컴파일러가
**컴파일 타임에** 네이티브 모듈로 바꾸고, 애플리케이션은 그 모듈을 **C ABI**로 로드합니다.
배포되는 것은 바이너리입니다.

| | |
|---|---|
| **작성하는 것** | 작은 타입 언어로 쓴 업무 규칙 — `.mls` 소스 파일 |
| **배포하는 것** | Windows x64 네이티브 모듈 하나(`.dll`)와 호스트용 얇은 바인딩 — 소스는 배포하지 않습니다 |
| **호스트가 하는 일** | 모듈을 로드하고 C ABI 너머의 타입 있는 함수를 호출합니다 — 호스트는 다시 빌드하지 않습니다 |
| **실행 시점** | 네이티브 기계어뿐입니다 — 인터프리터도 바이트코드 VM도 없습니다 |
| **대상** | 네이티브 호스트: C·C++가 먼저, 다음은 Object Pascal, 그다음 C# — [오늘 검증된 범위](#검증-현황) |

> [!NOTE]
> Mathless는 개발 중입니다. Phase 1 — 소스에서 실제 호스트가 호출하는 모듈까지 잇는 수직
> 슬라이스 — 은 끝났고, 공식 호스트 둘(C, Object Pascal)이 모두 CI에서 게이트됩니다. 표면 문법은 일부러
> 작게 두었으며, 어디서 멈추는지는 [정직한 한계](#정직한-한계)에 그대로 적었습니다. 그 뒤의 작업은
> 언어 자체에 들어갔습니다. 목록, `for`와 `break`, `else`, 결과가 여럿인 함수입니다. 모두 Mathless로 쓴
> 규칙이 어디서 길어지거나 틀리는지를 먼저 재고 더했습니다.

---

## 왜 필요한가

<p align="center">
  <img src="docs/assets/why.svg" width="100%" alt="Mathless 없이 규칙을 바꾸려면 호스트 전체를 다시 빌드·배포하거나, 규칙을 읽을 수 있고 타입이 느슨한 스크립트 소스로 배포해야 합니다. Mathless에서는 규칙을 타입 있는 언어로 고치고 mlc build가 네이티브 모듈 하나로 컴파일하며, 호스트 바이너리는 바뀌지 않습니다.">
</p>

네이티브 제품에는 바깥에서 쓴 로직 — 고객이, 다른 팀이, 또는 AI가 쓴 로직 — 을 안전하게 받아
실행할 방법이 없습니다. 규칙이 바뀔 때마다 호스트를 다시 빌드하는 것은 느립니다. 스크립트 언어를
내장하면 유연하지만 타입이 약하고, 고객에게 건네는 것을 보호하는 데는 더 약합니다. 호스트 언어로
플러그인 DLL을 직접 짜면 플러그인마다 경계 규칙을 손으로 다시 익혀야 합니다. Mathless는 타입 있는
네이티브 쪽을 지키면서, 그것을 로드할 수 있게 만듭니다. 처음부터 끝까지 지키는 약속은 넷이고, 이 문서의 나머지는 이 넷에 비추어 읽힙니다.

| 약속 | 실제로 뜻하는 것 |
|---|---|
| **네이티브만** | 기본 VM도 바이트코드 런타임도 없습니다. 모듈은 기계어입니다. |
| **소스를 배포하지 않는다** | 배포하는 것은 네이티브 공유 라이브러리입니다. `.mls`는 빌드 머신에 남습니다. |
| **C ABI가 유일한 1급 경계다** | 언어별 바인딩은 그 위의 얇은 래퍼입니다 — 특별 대우를 받는 호스트 언어는 없습니다. |
| **보호는 비용으로 보고하고, 불가능으로 말하지 않는다** | export 심볼 집합, strip된 크기, 산출물 안 소스 부재를 측정하고, 그것을 "리버싱 난이도"로 환산하지 않습니다. |

---

## 동작 방식

<p align="center">
  <img src="docs/assets/pipeline.svg" width="100%" alt="컴파일 타임에 mlc build가 .mls 소스를 파싱하고 타입 검사한 뒤 백엔드 독립 IR로 낮추고 네이티브 모듈을 생성합니다. 실행 시점에는 애플리케이션이 그 모듈을 로드해 C ABI로 호출합니다.">
</p>

모든 일은 컴파일 타임에 일어납니다. `mlc`는 렉싱·파싱·타입 검사를 거쳐 프로그램을 백엔드 독립
IR로 낮춘 뒤 코드를 생성합니다. 오늘의 백엔드는 잠정 백엔드입니다([D19](docs/DECISIONS.md)).
`no_std`, `extern "C"` Rust를 내고 그것을 `cargo` cdylib로 빌드합니다. 그래서 **`mlc`를 돌리는
머신**에는 Rust 툴체인이 필요하고, **애플리케이션을 돌리는 머신**에는 필요 없습니다.

모듈은 오늘 Windows `.dll`이고, Linux `.so`는 아직 착수하지 않은 대상입니다. 실행 시점에 무언가를
해석하는 일은 없습니다. 호스트는 네이티브 코드를 로드해서 다른 라이브러리처럼 호출합니다.

---

## 빠른 시작

빈 Windows 머신에서 출발해, 컴파일한 규칙을 C 프로그램이 호출하기까지입니다. 아래의 명령과 출력은
전부 Windows 11 x64에서 실제로 돌린 뒤에 적었습니다.

```mermaid
flowchart LR
    A["discount.mls<br/>규칙 작성"] -- "mlc build" --> B["discount.dll<br/>+ .h · .pas · .lib"]
    B -- ".lib 링크<br/>또는 LoadLibrary" --> C["내 애플리케이션"]
    C -- "mlx_discount(100.0, true)" --> D(["90.0"])
```

### 1. 준비물 설치

| 도구 | 이유 | 확인 |
|---|---|---|
| **Windows x64** | 오늘의 유일한 대상 | — |
| **Rust** ([rustup](https://rustup.rs)) | `mlc`를 빌드하고, `mlc`가 모듈마다 `cargo`를 씁니다. 저장소가 `rust-toolchain.toml`에 **1.97.1**을 고정하며 rustup이 처음 쓸 때 설치합니다. | `cargo --version` |
| **MSVC Build Tools** (워크로드 *C++를 사용한 데스크톱 개발*) | Windows에서 Rust가 쓰는 링커, 그리고 C 호스트용 `cl` | *Developer Command Prompt*에서 `cl` |
| **Git** | 저장소 클론 | `git --version` |

전체 테스트 스위트를 돌리는 기여자에게는 조금 더 필요합니다 — [CONTRIBUTING.md](CONTRIBUTING.md)를
보세요.

### 2. 컴파일러 빌드

```powershell
git clone https://github.com/xzawed/Mathless.git
cd Mathless
cargo build --release -p mlc          # target\release\mlc.exe 생성
```

### 3. 규칙 작성

[`examples/discount.mls`](examples/discount.mls)가 저장소에 이미 있습니다.

```rust
export fn discount(price: f64, vip: bool) -> f64 {
  if vip { return price * 0.9 }
  return price
}
```

### 4. 모듈로 컴파일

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

네 파일은 전부 생기거나 하나도 생기지 않습니다. `mlc`가 먼저 한곳에 모아 두었다가 함께 제자리로
옮기기 때문입니다.

### 5. 애플리케이션에서 호출

생성된 파일 옆에 `out\app.c`로 저장합니다.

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

그다음 *Developer Command Prompt for VS*(x64)에서:

```bat
cd out
cl /nologo /W4 /WX /std:c11 app.c discount.lib
.\app.exe
```

```text
90.0
100.0
```

이것이 한 바퀴 전부입니다. 규칙을 고치고 `mlc build`를 다시 돌린 뒤 `discount.dll`만 바꾸면 됩니다 —
호스트 실행 파일은 바뀌지 않습니다.

<details>
<summary><b>변형: 실행 시점에 <code>LoadLibrary</code>로 결합</b> — <code>.lib</code>가 필요 없음</summary>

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

`cl /nologo /W4 /WX /std:c11 app.c`로 빌드해 `discount.dll` 옆에서 실행하면 `90.0`을 출력합니다.
[`hosts/c-host`](hosts/c-host/README.md)가 CI에서 게이트하는 경로가 이것입니다.

</details>

<details>
<summary><b>변형: Object Pascal (Free Pascal)</b> — 생성된 <code>.pas</code> 유닛으로</summary>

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

바로 이 프로그램을 Free Pascal 3.2.2(`fpc -Px86_64 -Mdelphi -Sew app.dpr`)로 컴파일했고 `90.0`과
`100.0`을 출력했습니다. 유닛은 Delphi 방언으로 쓰여 있어 Delphi는 호환 목표이지만 공식 호스트는
아닙니다. 진짜 Delphi 게이트([`hosts/delphi-host`](hosts/delphi-host/README.md)의
`MATHLESS_GATE_DELPHI`)는 2026-09-26에 마지막으로 통과했고 지금은 돌릴 머신이 없습니다 —
[검증 현황](#검증-현황)을 보세요.

</details>

### `mlc build`가 쓰는 파일

| 파일 | 무엇인가 | 누가 쓰는가 |
|---|---|---|
| `discount.dll` | 네이티브 모듈 — 규칙이 기계어가 된 것 | 애플리케이션과 함께 배포되어 실행 시점에 로드됩니다 |
| `discount.h` | C 헤더: 선언, 인터페이스 지문, 에러·상수 매크로 | C·C++ 호스트가 컴파일할 때 |
| `discount.pas` | Object Pascal import unit(Delphi 방언): 같은 선언을 `cdecl` external로 | Object Pascal 호스트가 컴파일할 때 |
| `discount.lib` | MSVC 임포트 라이브러리 | `GetProcAddress` 대신 링크하는 C 호스트 |

---

## 호스트 연동

<p align="center">
  <img src="docs/assets/abi-hub.svg" width="100%" alt="Mathless 모듈은 평범한 C 함수를 export합니다. C·C++ 호스트는 생성 헤더와 임포트 라이브러리, 또는 LoadLibrary로 결합하고, Object Pascal 호스트는 생성 import unit으로 결합합니다. C#과 다른 C-FFI 호스트도 같은 경계를 쓰며, CI 밖에서만 측정했습니다.">
</p>

모든 모듈은 `export`를 붙인 함수와 예약 심볼 둘을 export하고, 그 밖에는 아무것도 export하지 않습니다.
전체 export 집합과 그 측정은 [docs/SECURITY.md](docs/SECURITY.md)에, 호스트 작성자가 기대는 계약은
[docs/HOST_ABI.md](docs/HOST_ABI.md)에 있습니다.

### 로드 시점 핸드셰이크

호스트는 첫 호출 전에 두 가지를 확인하고, 하나라도 맞지 않으면 모듈을 거부합니다.

```mermaid
sequenceDiagram
    autonumber
    participant H as 내 호스트
    participant M as discount.dll
    H->>M: 로드 (LoadLibrary, 또는 discount.lib로 시작 시점 결합)
    H->>M: ml_module_abi_version()
    M-->>H: ABI 버전
    Note over H: 주 버전이 다르면 모듈을 거부
    H->>M: ml_iface_hash_discount()
    M-->>H: 인터페이스 지문
    Note over H: discount.h의 ML_DISCOUNT_IFACE_HASH와 비교<br/>다르면 모듈을 거부
    H->>M: mlx_discount(100.0, true)
    M-->>H: 90.0
```

**지문이 왜 중요한가.** 인터페이스가 바뀌어도 export 이름은 그대로라서, 다른 시그니처로 빌드된
모듈도 심볼은 멀쩡히 해석됩니다 — 그리고 호출은 틀린 값을 돌려주거나 죽습니다. 지문은 이름(파라미터 이름도)·타입·
파라미터 순서·`out` 표식·에러 코드·`export const`가 바뀌면 바뀌고, 함수 *본문*의 규칙만 바뀌면 바뀌지 않습니다. 참조 C
호스트 둘은 드리프트한 모듈을 거부합니다(실측). 서드파티 호스트는 같은 검사를 할 때만 이 보호를
받습니다.

### 시그니처가 C에서 어떻게 보이는가

아래 행은 전부 `mlc`가 [examples](examples/)에서 생성한 헤더에서 옮겼습니다.

| `.mls`에 쓰는 것 | 호스트가 C에서 보는 것 |
|---|---|
| `export fn discount(price: f64, vip: bool) -> f64` | `double mlx_discount(double, bool)` |
| `export fn unit_price(total: f64, qty: i32) -> f64!` | `int32_t mlx_unit_price(double, int32_t, double* out_value)` |
| `export fn line_check(qty: i32, out tier: i32) -> i32!` | `int32_t mlx_line_check(int32_t, int32_t* tier, int32_t* out_value)` |
| `export fn full_name(first: string, last: string) -> string!` | `int32_t mlx_full_name(const char*, const char*, char* ml_buf, int32_t ml_cap, int32_t* ml_needed)` |
| `export fn how_many(flags: [bool]) -> i32` | `int32_t mlx_how_many(const bool* flags, int32_t flags_len)` |
| `export fn allocate(stock: [i32], want: i32) -> [i32]!` | `int32_t mlx_allocate(const int32_t* stock, int32_t stock_len, int32_t want, int32_t* ml_buf, int32_t ml_cap, int32_t* ml_needed)` |

- **실패 가능 함수**(`-> T!`)는 `int32_t` status를 반환합니다. 스칼라 결과는 언제나 맨 마지막
  파라미터인 `out_value`로 나가고, 문자열·배열 결과는 그 대신 `ml_buf`·`ml_cap`·`ml_needed`로 호스트
  버퍼에 들어갑니다.
- **배열 파라미터**는 빌린 포인터와 컴파일러가 덧붙이는 길이로 들어오므로, `.mls` 파라미터 하나가
  C 파라미터 둘이 됩니다.
- `bool`은 양쪽 모두 1바이트입니다. Object Pascal에서는 `Boolean`이고, `LongBool`이 아닙니다.

### status 코드

| status | 상수 | 뜻 | out-parameter를 읽는가 |
|---|---|---|---|
| `0` | `ML_ST_OK` | 성공 | **예** |
| `> 0` | `ML_<MODULE>_ERR_<NAME>` | 직접 선언한 `error NAME = N`을 `fail NAME`으로 낸 것 | 아니오 |
| `-1` | `ML_ST_INSUFFICIENT_BUFFER` | 호스트 버퍼가 작습니다. `*ml_needed`에 정확한 크기가 들어 있고, 아무것도 쓰지 않았습니다 | 아니오 |
| `-2` | `ML_ST_INDEX_OUT_OF_RANGE` | 배열 인덱스나 `xs[from..to]` · `byte_slice`의 끝이 범위를 벗어났습니다. `positions_desc`에 준 배열의 길이가 다르거나, `fixed`가 적을 수 없는 수일 때도 같습니다 | 아니오 |
| `-3` | `ML_ST_OVERFLOW` | `-> T!` 함수 안에서 `i32`가 넘쳤거나, 값이 없는 `f64 as i32`입니다 | 아니오 |
| `-4` | `ML_ST_OUT_OF_MEMORY` | 모듈이 안에서 쓸 목록의 메모리가 없습니다. 버퍼를 늘려도 같습니다 | 아니오 |

음수는 ABI 예약이며 모듈이 새로 만들지 않습니다. 호스트는 모르는 음수를 "이 호스트보다 나중에 생긴
이유로 호출이 실패했다"로 다뤄도 됩니다. 생성 헤더는 자기 모듈이 낼 수 있는 음수 코드를 정의하고,
`ML_ST_OK`는 손으로 쓴 [`runtime/ml_abi.h`](runtime/ml_abi.h)에 있으며, 예약 코드 전체의 참조는
[docs/HOST_ABI.md](docs/HOST_ABI.md)입니다.

### 문자열과 배열: 버퍼는 호출자가 할당한다

모듈은 호스트가 해제할 것을 할당하지 않고, 호스트 메모리를 소유하지 않습니다. 규칙이 안에서 쓰려고
만든 목록은 프로세스 힙에 있다가 호출이 끝나기 전에 돌려줍니다. 문자열이나 배열을 반환하는 함수에는 호스트가
버퍼와 그 용량을 넘깁니다. 용량이 모자라면 호출은 실패하고, 얼마를 할당해야 하는지 정확히 알려 줍니다.

```mermaid
sequenceDiagram
    participant H as 내 호스트
    participant M as receipt.dll
    H->>M: mlx_label(1234, buf, 2, &needed)
    M-->>H: status -1, needed = 5 — 아무것도 쓰지 않음
    Note over H: 5바이트 할당 (NUL 포함)
    H->>M: mlx_label(1234, buf, 5, &needed)
    M-->>H: status 0, buf = "1234"
```

[`examples/receipt.mls`](examples/receipt.mls)와 C 호스트로 실측했습니다. 첫 호출은 `needed=5`와 함께
`-1`을, 두 번째 호출은 `"1234"`와 함께 `0`을 돌려주었습니다. 문자열 용량은 **바이트**를, 배열 용량은
**원소 수**를 셉니다. 첫 쓰기 전에 용량을 검사하므로, 들어가지 않는 호출은 아무것도 쓰지 않습니다.

---

## 언어 한눈에 보기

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

C에서 부르면 `mlx_unit_price(100.0, 4, &unit)`은 `unit = 25.00`과 함께 `0`을,
`mlx_unit_price(100.0, 0, &unit)`은 `ML_QUOTE_ERR_E_BAD_QTY`인 `1`을 돌려줍니다(실측). 두 헬퍼는
export 표에 나타나지 않습니다.

목록 전체를 다루는 규칙도 같은 방식으로 씁니다. 아래는
[`examples/picking.mls`](examples/picking.mls)의 핵심입니다. 주문을 급한 것부터 한 재고에서 채우고,
주문마다 전부 채우거나 하나도 채우지 않습니다.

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

재고가 5개와 2개이고, 첫째 물건 3개 · 첫째 물건 3개 · 둘째 물건 2개의 주문이 급한 정도 1, 9, 5로 오면,
이것을 부르는 export는 `false`, `true`, `true`를 돌려줍니다(실측). 둘째 주문이 먼저 채워져 첫째 주문에는
모자랍니다.

| 영역 | 오늘 컴파일되는 것 |
|---|---|
| **타입** | `f64`, `bool`, `i32`, `string`, 그리고 배열 `[i32]`, `[f64]`, `[bool]` |
| **함수** | `export fn`은 호스트에 보이고, `fn`은 내부 함수로 다른 함수에서 부릅니다. 재귀는 컴파일 타임에 거부됩니다. |
| **지역 변수** | `let`, `let mut`, 대입 |
| **제어 흐름** | `if` / `else if` / `else`, `while`, `for i in a..b`(`b`는 들어가지 않습니다), `return`. `else`가 있는 `if`는 값으로도 씁니다: `let fee = if vip { 0 } else { 3000 }`. `break`는 가장 안쪽의 반복을 끝냅니다. `continue`는 없습니다. |
| **연산자** | `+ - * /`, `i32`의 `%`, 비교, 단항 `-`와 `!`, 단락 평가하는 `&&`와 `\|\|` |
| **변환** | 숫자 타입 사이의 명시적 `as`. `i32 as string`은 숫자를 글자로 바꿉니다 |
| **문자열** | 파라미터와 `-> string!` 반환. 내부 함수도 `-> string`으로 돌려줄 수 있고, 부른 함수가 자기 `return`에서 이어 붙입니다. `==`와 `!=`는 바이트를 비교합니다. `+`로 이어 붙이고 `byte_slice`로 자르지만, 어느 결과에도 이름을 붙일 수 없습니다 — 연결은 반환만, 부분문자열은 반환이나 비교만 할 수 있습니다. |
| **배열** | 읽기 전용으로 빌린 파라미터, `len(xs)`, 경계 검사하는 `xs[i]` — 그래서 인덱싱하는 함수는 `-> T!`여야 합니다. 반환은 목록을 `return xs`로 돌려주거나, 먼저 `result n`으로 길이를 정한 뒤 `result[i] = e`로 씁니다. |
| **목록** | `let mut xs = [0; n]`은 `i32` · `f64` · `bool`의 목록을 만들고, `xs[i] = v`는 원소를 고치고, `push(xs, v)`는 끝에 하나를 더하며, `let mut left = stock`은 배열을, `xs[from..to]`는 그 일부를 복사합니다. `positions_desc(xs)`와 `positions_asc(xs)`는 원소를 순서대로 늘어놓은 위치를 주고, 배열을 더 적으면 같은 값을 그것으로 가립니다: `positions_desc(points, differences)`. 내부 함수도 목록을 돌려줍니다: `let order = try ranked(xs)`. 다른 결과와 함께 여럿을 돌려줄 수도 있습니다. 메모리는 만든 블록이 끝날 때 돌려줍니다. 메모리가 없을 수 있으므로 그 함수에는 `!`가 있어야 합니다. |
| **에러** | `-> T!`, `error NAME = N`, `fail NAME`. `try f(x)`는 피호출자의 실패를 그대로 올려 보냅니다. 검사만 하는 내부 함수는 결과 없이 `fn check(x: i32)!`로 적고 `try check(x)`로 부릅니다 |
| **여러 결과** | export 함수의 `out` 파라미터. 내부 함수는 `-> (a: i32, b: i32)`로 돌려주고 `let (a, b) = …`로 받습니다. 배열을 함께 돌려줄 수 있습니다: `-> (rows: [i32], total: i32)!` |
| **상수** | `const N = 8`처럼 타입 없이 쓰고 값이 타입을 정합니다. `const`는 모듈 안에만 있고, `export const`는 헤더가 `ML_<MODULE>_CONST_<NAME>`으로 부르는 `i32`이며 지문에 듭니다 |
| **내장 함수** | `floor`, `ceil`, `round`, `trunc`(C `<math.h>`와 동일), 두 수의 `min`과 `max`, `positions_desc`와 `positions_asc`, `len`, `byte_len`, `byte_slice`, `fixed`(소수 서식), `grouped`(같은 서식에 천 단위 구분) |

**알아 둘 산술 규칙.** `i32`를 0으로 나누면 트랩이 아니라 `0`입니다. `-> T!` 함수 안에서 넘치는
`i32` 결과는 감싸 돌지 않고 `ML_ST_OVERFLOW`로 실패하며, 순수 산술 식은 정확히 계산된 뒤 `i32`로
좁혀지는 자리에서 한 번 검사됩니다. `f64`를 0으로 나누면 `inf`나 `NaN`이 되고 그 값이 ABI를 그대로
건너가므로, 호스트에서 `isfinite`로 확인하세요. 무엇이 컴파일되고 무엇이 **안 되는지**의 정본은
[docs/LANGUAGE.md](docs/LANGUAGE.md)입니다.

---

## 검증 현황

`main`에서, 고정된 툴체인으로 Windows x64에서 측정한 것입니다. CI는 모든 PR과 `main` 푸시마다 두
잡에서 `fmt`, `clippy`, 테스트 스위트를 돌립니다. 수용 테스트가 실제로 실행되는 `windows-latest`가 정본이고,
`ubuntu-latest`는 플랫폼 독립 프런트엔드를 컴파일하는 보험입니다.

| 호스트 경로 | 결합 방식 | 게이트 | 어디서 도는가 |
|---|---|---|---|
| Rust 오라클(`kernel32`) | `LoadLibraryW` | 수용 A–C | CI |
| C 호스트, MSVC — [`hosts/c-host`](hosts/c-host/README.md) | `LoadLibrary` + `GetProcAddress` | `MATHLESS_GATE_D` | CI |
| C 호스트, MSVC — [`hosts/c-host-link`](hosts/c-host-link/README.md) | `#include` + `.lib` | `MATHLESS_GATE_D` | CI |
| Object Pascal 호스트, Free Pascal — [`hosts/delphi-host`](hosts/delphi-host/README.md) | `.pas` 유닛, x64 | `MATHLESS_GATE_FPC_HOST` | CI |
| 생성된 `.pas` 전부 컴파일(Free Pascal) | — | `MATHLESS_GATE_FPC` | CI |
| Delphi, 진짜 `dcc64`(`bds.exe -b` 경유) — 호환 목표, 공식 호스트 아님 | `.pas` 유닛 | `MATHLESS_GATE_DELPHI` | **지금은 없음** — 마지막 통과 2026-09-26 |
| C++, C#, Python — 공식 호스트 아님 | `.h`와 `.lib` / P/Invoke / `ctypes` | 없음 | **CI 밖** — 마지막 실행 2026-12-28 |

- **수용 A, B, C, D가 모두 통과합니다.** 컴파일되고, 오라클이 호출하고, export·크기 프록시가 유지되고,
  실제 C 호스트가 같은 모듈을 로드합니다. 두 C 호스트는 먼저 모듈의 인터페이스 지문을 확인하고
  드리프트한 모듈을 거부합니다.
- **공식 호스트 둘이 모두 CI에서 게이트됩니다.** 결정 D14의 공식 호스트는 C와 Object Pascal이고,
  각각 CI가 require로 거는 게이트가 있습니다(C는 `MATHLESS_GATE_D`, Object Pascal은
  `MATHLESS_GATE_FPC_HOST`). Delphi는 2026-12-07까지 두 번째 공식 호스트였고, 검증할 수단이 사라져
  바뀌었습니다.
- **C++, C#, Python도 같은 모듈을 부르지만, CI 밖에서만 확인했습니다.** 별도의 비공개 저장소에 C, C++,
  C#, Free Pascal, Python 호스트가 있습니다. 저마다 모듈 17개의 export 43개를 똑같이 21,500번 부르고,
  `.mls`와 따로 쓴 기준 구현과 다른 답은 없습니다. 이것은 측정이지 게이트가 아닙니다. PR마다 돌지
  않습니다. CI가 C++에 대해 보는 것은 생성 헤더의 컴파일까지이고, `mlc`는 C#과 Python용 바인딩을
  만들지 않습니다.
- **모듈은 작습니다.** `discount`의 strip된 `no_std` 빌드는 약 9.0–9.5 KB입니다. 정확한 바이트 수는
  머신의 링커에 따라 달라서 측정값은 [docs/SECURITY.md](docs/SECURITY.md)가 보관합니다. 모듈은 선언한
  함수와 ABI가 정한 예약 심볼만 export하며, 자체 PE 리더에만 기대지 않도록 `dumpbin /exports`로
  교차 확인했습니다.
- **Free Pascal은 Delphi에 대해 아무것도 증명하지 않습니다.** Free Pascal의 `-Mdelphi`는 방언
  에뮬레이션이고, 둘은 `string`이 무엇인지 같은 기본적인 것에서도 다릅니다 — CI 호스트가
  `-Mdelphiunicode`로 한 번 더 도는 것은 바로 그 차이를 재기 위해서입니다. 진짜 Delphi 게이트는
  2026-09-26에 마지막으로 통과했고, 그 뒤 하나뿐이던
  Delphi 라이선스가 파기되어 설치를 지웠으므로 지금은 돌릴 머신이 없습니다. CI는 처음부터 돌릴 수
  없었습니다(Delphi도 대화형 세션도 없다). 그 뒤 `.pas` 생성기의 변경은 Free Pascal만 확인했습니다.

최신 수치, 열린 결정, 다음 작업은 [docs/STATUS.md](docs/STATUS.md)에 있습니다.

---

## 보호

<p align="center">
  <img src="docs/assets/ship.svg" width="100%" alt=".mls 소스와 주석, 파일 이름은 빌드 머신에 남습니다. mlc build는 그것을 strip되고 export가 최소이며 소스가 들어 있지 않은 네이티브 모듈과, 선언만 담은 .h·.pas·.lib 바인딩으로 바꿉니다.">
</p>

목표는 **분석과 변조 비용을 높이는 것**이지, 모듈을 되돌릴 수 없다고 약속하는 것이 아닙니다. 보호는
단계적이고, 오늘 존재하는 것은 첫 단계뿐입니다.

| 단계 | 더하는 것 | 오늘 |
|---|---|---|
| **P0** | 산출물에 소스 없음 · 심볼 strip · 최소 export · ABI 버전과 인터페이스 지문 | ✅ 실측 |
| **P1** | 모듈 무결성 해시나 서명 · 개발/배포 빌드 분리 · 호스트 함수 명시적 허용 목록 | ⏳ 미구현 |
| **P2** | 난독화와 제어 흐름 변환 · 암호화 로딩 · 필요 시 상용 보호 도구 연동 | ⏳ 미구현 |

인터페이스 지문은 무결성 검사가 **아닙니다** — 실수로 바뀐 모듈을 잡을 뿐, 일부러 고친 모듈을 막지
않습니다. 단계·위협·측정한 프록시 전부는 [docs/SECURITY.md](docs/SECURITY.md)에 있습니다.

---

## 정직한 한계

- **지금은 Windows x64뿐입니다.** Linux `.so` 대상은 빠뜨린 것이 아니라 아직 내리지 않은 결정입니다.
- **표면 문법은 일부러 작습니다.** 오늘 무엇이 컴파일되고 무엇이 안 되는지는
  [docs/LANGUAGE.md](docs/LANGUAGE.md)에 정확히 있습니다. 구조체, 64비트 정수, 콜백, 모듈이 부를 수
  있는 호스트 함수는 구현되지 않았습니다.
- **모듈 호출은 돌아오지 않을 수 있습니다.** `while` 루프는 영원히 돌 수 있고, C ABI 너머에서는
  그것을 시간 제한하거나 취소할 수단이 없습니다. 모듈을 신뢰하는 코드로 다루고, 호스트가 응답성을
  유지해야 한다면 작업 스레드에서 호출하세요.
- **대상 머신에는 Visual C++ 런타임이 필요합니다.** `discount.dll`에 `dumpbin /imports`를 돌리면
  `KERNEL32.dll`, `VCRUNTIME140.dll`, Universal CRT가 나옵니다. 그러니 애플리케이션을 돌리는 머신에는
  Microsoft Visual C++ 재배포 가능 패키지가 있어야 합니다. Rust는 필요 없습니다.
- **이름은 가칭입니다.** `.mls`·`.mll` 확장자와 C API 이름은 바뀔 수 있습니다.
- **강제 종료된 빌드는 스테이징 디렉터리를 남깁니다.** `mlc build`는 네 파일을 출력 디렉터리 안의
  `.mlc-stage-<pid>-<n>` 디렉터리에 먼저 모아 두었다가 옮깁니다 — 넷이 모두 들어가거나 하나도
  들어가지 않게 하기 위해서입니다. 성공해도 실패해도 그 디렉터리를 지우지만, 프로세스가 강제로
  죽으면 지울 기회가 없습니다. 실측 결과, 남은 디렉터리는 아무 영향이 없고 같은 출력 디렉터리로의
  다음 빌드도 정상적으로 성공하므로, 지워도 되는 찌꺼기입니다.
  **예외가 하나 있고, 그때는 `mlc`가 그렇다고 말합니다:** 실패한 빌드가 이전 산출물을 되돌려 놓지
  못하면 스테이징 디렉터리를 **일부러 남기고**
  `… could NOT be put back — N file(s) are left in <dir> and must be moved back by hand`를 출력합니다.
  그 디렉터리에 그 파일들의 유일한 사본이 있습니다. 그런 메시지가 출력되지 않았을 때만
  `.mlc-stage-*`를 지우세요.

---

## 자주 묻는 질문

<details>
<summary><b>스크립트 언어인가요?</b></summary>

아닙니다. 실행 시점에 해석되는 것은 없고 바이트코드 VM도 없습니다 — VM을 기본 실행 모델로 쓰는 것은
기각된 대안입니다([docs/DECISIONS.md](docs/DECISIONS.md)). `mlc`가 미리 컴파일하고, 호스트는 네이티브
코드를 호출합니다.

</details>

<details>
<summary><b>애플리케이션을 돌리는 머신에 Rust나 Mathless가 필요한가요?</b></summary>

아닙니다. Rust는 `mlc`를 돌리는 곳에서만 필요합니다. 애플리케이션을 돌리는 머신에는 `.dll`과, 그것이
import하는 Microsoft Visual C++ 런타임이 필요합니다 — [정직한 한계](#정직한-한계)를 보세요.

</details>

<details>
<summary><b>호스트를 다시 빌드하지 않고 모듈만 바꿀 수 있나요?</b></summary>

네, 인터페이스가 같다면요 — 그것이 핵심입니다. 함수 시그니처를 바꾸면 인터페이스 지문이 바뀌고,
[핸드셰이크](#로드-시점-핸드셰이크)를 하는 호스트는 틀린 타입으로 호출하는 대신 새 모듈을 거부합니다.
그때는 새 헤더로 호스트를 다시 빌드하세요.

</details>

<details>
<summary><b>컴파일한 모듈은 리버스 엔지니어링으로부터 안전한가요?</b></summary>

그런 바이너리는 없습니다. Mathless는 분석과 변조 비용을 높이고 — 산출물에 소스 없음, 심볼 strip,
최소 export — 그것을 측정한 프록시로 보고합니다. 무결성 검사와 난독화는 이후 단계(P1·P2)이며 구현되지
않았습니다. [보호](#보호)를 보세요.

</details>

<details>
<summary><b>어떤 호스트가 쓸 수 있나요?</b></summary>

C 함수를 부를 수 있는 호스트라면 어느 것이든 모듈에 결합할 수 있습니다. 경계가 C ABI이기 때문입니다.
**검증된** 범위는 그보다 좁고 [검증 현황](#검증-현황)에 있습니다: 공식 호스트 둘 — C(두 가지 방식)와
Object Pascal(Free Pascal) — 이 CI에서 게이트됩니다. Delphi는 호환 목표로, 2026-09-26까지 로컬
게이트로 검증했고 지금은 그 게이트를 돌릴 머신이 없습니다. C++, C#, Python 호스트는 CI 밖에서만
같은 모듈을 부르며, `mlc`는 C#과 Python용 바인딩을 만들지 않습니다.

</details>

---

## 저장소 구조

```text
Mathless/
├── compiler/            mlc: 렉싱 → 파싱 → 타입 검사 → IR → 코드 생성, 그리고 `mlc build` CLI
├── hosts/
│   ├── rust-oracle/     kernel32로 모듈을 로드한다. 수용 테스트와 문서 가드도 여기 있다
│   ├── c-host/          실행 시점에 결합하는 C11 호스트 (LoadLibrary / GetProcAddress)
│   ├── c-host-link/     링크 시점에 결합하는 C11 호스트 (#include + .lib)
│   └── delphi-host/     Object Pascal 호스트, Free Pascal로 빌드(이름은 Delphi가 공식이던 때의 것)
├── runtime/             ml_abi.h — C ABI의 예약 절반을 계약으로 적은 헤더
├── examples/            테스트가 컴파일하는 .mls 프로그램
└── docs/                설계, 결정, 현황, 이력
```

---

## 문서

| 문서 | 다루는 것 |
|------|-----------|
| [docs/STATUS.md](docs/STATUS.md) | `main`의 측정된 상태, 열린 결정, 다음 슬라이스 |
| [docs/HISTORY.md](docs/HISTORY.md) | 날짜별 세션 기록(`§9-N`)의 색인, 최신이 위 — 항목마다 한 줄 스텁이고 본문은 `docs/history/9-N.md`에 있다. 보관소이므로 문서가 인용한 항목만 찾아 읽는다. `docs/history/`에는 ▶ 블록 기록과 2026-09-25에 옮긴 STATUS 절도 있다 |
| [docs/VISION.md](docs/VISION.md) | Mathless가 왜 존재하고, 성공은 어떤 모습인가 |
| [docs/LANGUAGE.md](docs/LANGUAGE.md) | 언어, `.mls`를 쓰는 사람용: 주제별 규칙, CI가 컴파일하고 호출하는 예제, 아직 없는 것 |
| [docs/LANGUAGE_DESIGN.md](docs/LANGUAGE_DESIGN.md) | 언어를 왜 이렇게 정했고 어디로 가려는지, 다른 백엔드가 지켜야 할 것 |
| [docs/HOST_ABI.md](docs/HOST_ABI.md) | C ABI, 호스트 연동, 생존성 계약 |
| [docs/SECURITY.md](docs/SECURITY.md) | 보호 목표, 단계, 측정한 프록시 |
| [docs/ROADMAP.md](docs/ROADMAP.md) | MVP → 확장 |
| [docs/DECISIONS.md](docs/DECISIONS.md) | 확정 결정(D01–D23)과 기각된 대안 |
| [docs/OPEN_QUESTIONS.md](docs/OPEN_QUESTIONS.md) | 아직 정하지 않은 것과, 각 답의 비용 |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | 의도한 파이프라인과 모듈 경계 |
| [docs/COMPETITIVE.md](docs/COMPETITIVE.md) | 다른 대안들 사이에서의 위치 |
| [docs/GLOSSARY.md](docs/GLOSSARY.md) | 이 저장소가 정확하게 쓰는 용어 |
| [docs/slices/](docs/slices/README.md) | 기능별 SPEC — 작업 단위 — 과 그 상태 |
| [runtime/](runtime/README.md) · [hosts/c-host/](hosts/c-host/README.md) · [hosts/c-host-link/](hosts/c-host-link/README.md) · [hosts/delphi-host/](hosts/delphi-host/README.md) | C ABI 헤더, 그리고 그것을 쓰는 세 호스트 디렉터리 |
| [CONTRIBUTING.md](CONTRIBUTING.md) | 머신 준비, 워크플로, 게이트 |

---

## 기여

모든 변경은 PR로 들어오며 `main`에 직접 커밋하지 않습니다. 작업은 스펙 우선·테스트 주도입니다. 기능은
[docs/slices/](docs/slices/README.md)의 SPEC으로 시작해, 실패하는 테스트를 거쳐 코드로 갑니다.

정본 CI 잡이 돌리는 것을 그대로 돌리려면 그 잡이 요구하는 게이트를 전부 겁니다 — 건너뛴 게이트는
통과한 게이트가 아닙니다.

```bash
MATHLESS_GATE_D=require MATHLESS_GATE_FPC=require MATHLESS_GATE_FPC_HOST=require cargo test --workspace --locked
```

**머신 준비** — 무엇을 설치하고, 다른 머신에서 어떤 측정값이 정당하게 달라지는지 — 는
[CONTRIBUTING.md](CONTRIBUTING.md)에 있습니다. 스위트에는 Rust와 MSVC Build Tools, 그리고 Pascal
게이트용 Free Pascal이 필요하며, 서드파티 Rust 의존성은 0개입니다. 어디서 작업을 시작할지는
[docs/STATUS.md](docs/STATUS.md) §9의 "▶ 여기서 시작한다" 블록이 정합니다.

---

## 라이선스

다음 중 하나를 선택해 사용할 수 있습니다.

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

Rust 생태계의 흔한 조합입니다. MIT는 단순하고 GPLv2와 호환되며, Apache-2.0은 명시적 특허 허여를
더합니다.

**`mlc`가 당신의 소스로부터 만든 것은 당신의 것입니다** —
[LICENSE-OUTPUT-EXCEPTION](LICENSE-OUTPUT-EXCEPTION)을 보세요. 생성된 `.dll`, `.h`, `.pas`, `.lib`에는
위 라이선스의 의무가 따르지 않습니다. 생성 헤더의 대부분이 우리 템플릿 문구인데도 그렇습니다 — 함수
하나짜리 모듈의 생성 헤더는 선언 한 줄만 당신의 소스에서 오고 나머지는 전부 우리 것이며, 그래서 이
예외를 가정하지 않고 문서로 적었습니다. 이 예외는 **산출물에만** 적용되고 컴파일러 자체는
Apache-2.0 OR MIT로 남습니다. 법률 자문이 아닙니다.

따로 밝히지 않는 한, Apache-2.0 라이선스가 정의하는 의미로 이 저작물에 포함되도록 의도적으로 제출한
기여는 추가 조건 없이 같은 방식으로 이중 라이선스됩니다.
