# LANGUAGE

**코드를 쓰려고 읽는다면 아래 *표기와 기본 규칙* 절부터 본다.** 그 앞은 방향과 목표다.

## 이중 계층

| 계층 | 목표 |
|------|------|
| Surface | 폭넓은 개발자가 읽고 쓰기 쉬운 문법. Delphi `begin/end` 강요 안 함 |
| Meaning | 강한 정적 타입, 예측 가능한 실행, 네이티브로 내리기 쉬운 의미 |

표면은 마케팅/유입, 의미는 성능/보호/호스트 연동을 지탱한다.

## 표면 문법 (방향만 확정, 세부는 미정)

확정:

- Delphi 고유 문법을 그대로 쓰지 않음
- 타입을 숨기지 않음 (점진적 타입 포기 금지. 추론은 가능)
- AI가 생성하기 쉽도록 문법이 일관적이어야 함

검토한 후보 (계열은 D15로 확정 = 1번, 세부 문법만 미정):

1. C# / Java 계열 (중괄호, class, 익숙한 키워드)
2. TypeScript 계열 (더 넓은 웹/AI 훈련 데이터)
3. 간결 독자 문법 (진입은 신선, 학습 자료·AI 품질은 불리할 수 있음)

확정 방향(D15, 2026-08-28): **중괄호 기반·정적·값타입 우선의 C 계열 표면.** MVP 부분집합은 struct + 자유 함수 + 모듈이며, 아래 예시(`export fn … -> f64`)에 가깝다.  
"C#-like"는 개발자층·친숙도를 가리키는 **좁은 라벨**일 뿐, class 상속·GC·제네릭·async를 약속하지 않는다(전부 MVP 밖, `Q7`).  
이유: 값 타입/모듈이 네이티브 lowering에 직결, 넓은 친숙도와 AI 데이터, TS의 구조적 타이핑·웹 정체성 회피.

## MVP 언어 범위 (제안 — **목표**, 오늘 컴파일되는 것과 다름)

> 아래 두 목록은 MVP의 **목표 범위(제안)** 이다. **지금 실제로 컴파일되는 표면**은 다음 절
> "현재 구현된 표면"을 본다. 최신 실측의 정본은 `docs/STATUS.md`.

포함:

- 정수/실수/불리언/문자열
- 함수, 지역 변수, 상수
- if / while / for
- struct/record 수준 복합 타입
- null 안전 또는 option (둘 중 하나만)
- 모듈 단위 export/import (호스트 함수 import, 모듈 함수 export)
- 명시적 에러 처리 (예외 또는 Result. MVP는 하나만)

제외 (MVP 밖):

- 제네릭
- 본격 클래스 상속 체계 (필요 시 단순 struct + 함수부터)
- async/await
- 매크로, eval
- 동적 타입, Any 남용
- 리플렉션으로 임의 호스트 멤버 탐색

복잡한 로직·상태는 **구조체 + 함수 + 모듈 전역/컨텍스트 객체**로도 MVP에서 가능하다.

## 현재 구현된 표면 (2026-09-01 실측, E2)

실측 기준(테스트 수는 `docs/STATUS.md`가 정본).

> **무엇이 안 되는지는 이 절의 끝에 있는 공백 블록이 말한다.** 기계가 지키는 것이 그 목록이다(`compiler/tests/language_gaps.rs`).
> 되는 것의 목록에는 빠진 것이 있을 수 있으니, 여기 없는 표기가 궁금하면 컴파일해 본다.

### 표기와 기본 규칙 (2026-12-25 실측, E2)

이 절의 코드 블록과 표는 `hosts/rust-oracle/tests/language_reference.rs`가 그대로 읽어 컴파일하고 호출한다.

- **문장 사이에 구분자가 없다.** `;`은 없고 줄바꿈은 문장을 끝내지 않는다. 식은 여러 줄에 걸쳐 써도 되고, 연산자로 시작하는 줄은
  앞 줄의 식에 이어진다 — `let a = n` 다음 줄이 `-1`이면 `a`는 `n - 1`이다.
- **주석은 `//`부터 줄 끝까지뿐이다**(`/* */` 없음). `if`·`while`의 조건과 `for`의 범위에는 괄호가 필요 없고 본문의 중괄호는 필요하다.
- **타입은 파라미터와 반환에만 적는다.** `let x = 1`과 `const N = 8`의 타입은 값에서 정해지고 `let x: i32 = 1`은 거부된다.
  소수점이 없는 숫자는 `i32`, 있는 숫자는 `f64`다. 지수 표기(`2e-13`)는 없다. 둘은 섞이지 않으므로 `f64`에는 `x * 2.0`이라고 쓴다.
- **우선순위**, 약한 것부터: `||` · `&&` · 비교 · `+ -` · `* / %` · `as` · 단항 `- !`. 그래서 `"no." + n as string`은 괄호가 필요 없고
  `(n / 10) as string`은 필요하다.
- **이름은 가릴 수 없다** — 안쪽 블록에서도 바깥 이름을 다시 `let`할 수 없다. 반복문 본문의 `let`은 돌 때마다 새로 정해지고, 블록이 끝나면 그 이름을 다시 쓸 수 있다. 함수와 `error`는 쓰는 자리보다 뒤에 선언해도 된다.
- **모든 경로가 `return`이나 `fail`로 끝나야 한다**(본문의 끝이 곧 성공인 두 함수, `result n`을 쓰는 함수와 결과가 없는 함수는 빼고). 본문이 `fail`로 끝나도 된다. `out` 파라미터는 `-> T!`와 함께 쓸 수 있고,
  `fail` 앞에서는 대입하지 않아도 된다.
- **`export fn`의 파라미터 이름에는 Pascal의 예약어도 못 쓴다.** 자주 걸리는 것은 `to` · `until` · `at` · `type` · `unit`이다. `until_day`처럼 바꾸면 된다.
  호스트는 인자를 이름이 아니라 순서로 넘기므로 부르는 쪽은 달라지지 않는다. 내부 `fn`과 지역 변수에는 쓸 수 있다(`type`만은 Rust의 예약어이기도 해서 거기서도 거부된다).
- **`byte_slice(s, from, to)`의 `to`는 길이가 아니라 끝 위치이고 그 자리는 들어가지 않는다.** `0 <= from <= to <= byte_len(s)`가
  아니면 `-2`이고, 리터럴로 쓴 `from`이 음수거나 `to`보다 크면 컴파일 에러다. `s` 자리에는 문자열 리터럴도 쓸 수 있고,
  만들어 낸 문자열(`n as string`, `a + b`)은 쓸 수 없다.
- **문자열 `+` 사슬에는 한도가 있지만 세어 가며 쓰지 않아도 된다.** 넘으면 *"… levels deep"* 이라는 메시지로 거부되고, `(…) + (…)`처럼 괄호로 나눠 묶으면 된다.
  한도는 63칸이다: 이름이나 리터럴 조각이 1칸, `이름 as string` 조각이 2칸, 그 `return`을 감싼 `if` 한 겹이 1칸이다(`else if` 하나도 한 겹이다).
  함수를 부르는 조각도 1칸이고(내장이든 직접 만든 것이든, `try`가 있든 없든), 그 인자가 사슬 전체에서 한 번 더 든다: 이름이면 1칸, `n as f64`면 2칸이다.
  값 `if`로 고르는 조각은 2칸이고, 조건이 사슬 전체에서 한 번 더 든다: `n > 0`이면 1칸이다.
- **`result n`의 `n`은 아무 `i32` 식이나 된다.** 앞에 `let` · `fail` · `try` · 반복문을 둘 수 있다. 뒤에서도 입력 배열을 읽을 수 있지만 `fail`과 `try`는 거부된다.
  `n`이 음수면 빈 배열을 돌려주는 성공이다(`slices/SPEC-array-return.md` §5.2-3).
- **호출이 그대로 한 문장이 되는 것은 결과가 없는 함수뿐이다**: `try check(a)`. 결과가 있으면 받아서 쓰거나(`let fee = try price(a)`) 바로 돌려준다(`return try price(a)`).
  조건이나 배열 원소에는 바로 쓰지 못한다: `if try price(a) > 0`과 `xs[i] = try price(a)`는 거부된다. 먼저 `let`으로 받는다.
- **`!` 함수에서 곱한 뒤 나누는 계산은 한 식으로 쓴다.** `amount * rate / 1000`은 곱이 i32를 넘어도 정확하고, 마지막 값만 i32에 들면 된다.
  곱을 `let`에 먼저 담으면 그 자리에서 i32가 되므로 들지 않으면 `-3`이다. 대입도 그런 자리다: `total = total + x`는 돌 때마다 `total`이 i32에 들어야 한다.
  나머지 규칙은 아래 *`i32`의 `+`·`-`·`*`가 넘치면* 항목에 있다.
- **`!`가 없는 헬퍼도 `!` 함수가 부르면 `!` 함수처럼 계산한다** — 중간값은 정확하고, 값이 i32가 되는 자리에서 들지 않으면 `-3`이다.
  `fn share(a: i32, b: i32) -> i32 { return a * b / 1000 }`에 `100000, 100000`을 주면 `!` 함수에서는 `10000000`, `!`가 없는 함수에서는
  `1410065`다.

**갈래는 `if` · `else if` · `else`로 나누고, 값 하나를 고를 때는 `if`가 그대로 값이 된다. 둘 중 작은 것과 큰 것은 `min`과 `max`다**(SPEC-else-min-max):

```mls
error BAD_COUNT = 1

export fn shipping(goods: i32, coupon: string, island: bool) -> i32 {
  let basic = if goods >= 50000 || coupon == "FREESHIP" { 0 } else { 3000 }
  return if island { basic + 4000 } else { basic }
}

export fn pieces(n: i32) -> string! {
  if n < 0 {
    fail BAD_COUNT
  } else if n == 0 {
    return "none"
  } else {
    return n as string + if n == 1 { " piece" } else { " pieces" }
  }
}

export fn cut(price: i32, percent: i32) -> i32! {
  return min(max(price * percent / 100, 0), 20000)
}
```

- 조건은 위에서부터 참이 나올 때까지만 계산하고, 도는 갈래는 하나다. 중괄호는 언제나 적는다.
- `else`까지 있고 모든 갈래가 `return`이나 `fail`로 끝나면 함수가 거기서 끝난다. 뒤에 `return`을 더 적으면 거부된다. `out`은 `else`까지 있고 빠져나가지 않는 모든 갈래가 대입하면 대입된 것이다.
- **값 `if`는 값이 서는 모든 자리에 선다**: `let` · 대입 · `return` · 인자 · 인덱스 · 산술 · 비교 · 문자열 `+`의 조각. `else`가 반드시 있어야 하고, 갈래마다 **식 하나**이며, 타입이 같아야 한다. 문자열을 고를 때의 갈래는 리터럴이나 문자열 파라미터다.
- 고르지 않은 갈래는 계산하지 않는다: `if i < len(xs) { xs[i] } else { 0 }`는 범위를 벗어나지 않는다.
- 값 `if`의 갈래에는 `try` · 배열 · 만들어 내는 문자열(`n as string`, `a + b`, `byte_slice` · `fixed` · `grouped`, 문자열을 돌려주는 함수)을 둘 수 없다. 그때는 갈래마다 대입하거나 `return`하는 문장을 쓴다.
- **`min(a, b)`와 `max(a, b)`**는 `i32` 둘이나 `f64` 둘을 받는다. 둘 다 왼쪽부터 계산하고, 같으면 첫째를 준다. `f64`에서 하나라도 NaN이면 NaN이다. 셋이면 `min(min(a, b), c)`로 쓴다. 키워드가 아니며, 모듈이 `fn min`을 선언했으면 그 모듈에서는 **그 함수가 불린다**.
- 문장의 첫 단어가 `if`면 문장이다. `c ? a : b`와 `elif`는 없다.

**`break`는 반복을 도중에 끝낸다.** 돌아 봐야 끝을 아는 반복은 `while true`로 쓰고 끝나는 자리에 `break`를 둔다(SPEC-break):

```mls
export fn months_to_pay(debt: i32, payment: i32) -> i32! {
  let mut left = debt
  let mut months = 0
  while true {
    let interest = left / 100
    if left <= 0 || payment <= interest { break }
    left = left + interest - payment
    months = months + 1
  }
  return if left > 0 { -1 } else { months }
}

export fn loaded(weights: [i32], limit: i32) -> i32! {
  let mut sum = 0
  let mut count = 0
  for i in 0..len(weights) {
    if sum + weights[i] > limit { break }
    sum = sum + weights[i]
    count = count + 1
  }
  return count
}
```

- 자신을 둘러싼 가장 안쪽의 `for`나 `while` 하나만 끝낸다. 반복 밖에서는 거부되고, 함수를 끝내는 것은 `return`이다. 그 반복의 남은 문장과 `while`의 조건은 더 계산하지 않고, 그때까지의 대입은 남는다. `for`의 변수는 뒤에서 안 보이므로 멈춘 자리가 필요하면 미리 담는다.
- 블록의 마지막 문장이고 번호나 이름을 받지 않는다. 여러 겹을 한 번에 나가려면 그 반복들을 함수로 떼어 `return`한다.
- **반복문은 `break`가 있어도 없어도 함수를 끝내지 않는다.** `while true { … }` 뒤에도 `return`을 적는다. 반복 안에서 `out`에 대입한 것은 반복 뒤에서 대입된 것으로 치지 않는다.
- `while true`에서 `break`에 이르지 못하면 돌아오지 않는다.
- `continue`는 없다. 한 회차의 나머지를 건너뛰려면 나머지를 `if`로 감싼다. 찾던 것을 찾아서 안쪽 반복을 더 돌 필요가 없는 자리는 `break`다.

배열을 돌려주는 함수 하나를 통째로 쓰면 이렇다:

```mls
error BAD_WINDOW = 1

export fn window_sums(xs: [i32], width: i32) -> [i32]! {
  let n = len(xs)
  if width < 1 || width > n { fail BAD_WINDOW }
  result n - width + 1
  for i in 0..n - width + 1 {
    let mut sum = 0
    for j in 0..width {
      sum = sum + xs[i + j]
    }
    result[i] = sum
  }
}
```

**함수 안에서 쓸 목록은 `[값; 길이]`로 만든다**(SPEC-module-lists). 모든 원소가 그 값으로 시작하고, `let mut` 목록의 원소는 `xs[i] = v`로 고친다:

```mls
error BAD_ITEM = 1
error SOLD_OUT = 2

export fn left_after(stock: [i32], items: [i32], wanted: [i32]) -> [i32]! {
  let mut left = stock
  for r in 0..len(items) {
    let item = items[r]
    if item < 0 || item >= len(left) { fail BAD_ITEM }
    if left[item] < wanted[r] { fail SOLD_OUT }
    left[item] = left[item] - wanted[r]
  }
  return left
}

export fn different_items(items: [i32], kinds: i32) -> i32! {
  let mut seen = [false; kinds]
  let mut count = 0
  for r in 0..len(items) {
    let item = items[r]
    if item < 0 || item >= kinds { fail BAD_ITEM }
    if !seen[item] { count = count + 1 }
    seen[item] = true
  }
  return count
}
```

- 값은 `i32` · `f64` · `bool`이고 길이는 아무 `i32` 식이다. 길이가 음수면 빈 목록이다. 원소를 나열하는 `[1, 2, 3]`은 없다. 길이를 늘리는 것은 아래의 `push`뿐이다.
- **`[값; 길이]`는 `let xs =` · `let mut xs =` · `xs =`의 오른쪽 전체와 `return`에만 선다.** 인자로 넘기거나 `len`을 재려면 먼저 이름을 붙인다.
- **배열을 `=`로 받으면 복사다**: `let mut left = stock`. 그 뒤 하나를 고쳐도 다른 하나는 그대로다. 원소 수만큼 일하므로 반복문 안에서는 조심한다.
- 읽기 `xs[i]` · `len(xs)` · 배열 파라미터에 넘기기는 파라미터와 같다. 받은 함수는 읽기만 한다. 배열 **파라미터**의 원소는 고칠 수 없다 — 복사한 목록을 고친다.
- `xs[i] = v`는 `i`를 계산하고, 범위를 보고, 그다음 `v`를 계산한다. 범위 밖은 `-2`다.
- **목록을 만들거나 복사하는 함수는 `!`여야 한다.** 메모리가 없으면 `-4`(`ML_ST_OUT_OF_MEMORY`)로 끝난다. 호스트가 준 수를 길이로 쓰면 먼저 `fail`로 막는다.
- 목록은 만든 블록이 끝날 때 사라진다(`return`한 것은 부른 쪽으로 간다). 반복문 안에서 만들면 바퀴마다 새것이다. 해제하는 문장은 없다.

**목록은 `return xs`로 돌려주고, 내부 함수가 돌려준 것은 `try`로 받는다**(SPEC-module-lists):

```mls
fn running(amounts: [i32]) -> [i32]! {
  let mut sums = [0; len(amounts)]
  let mut sum = 0
  for i in 0..len(amounts) {
    sum = sum + amounts[i]
    sums[i] = sum
  }
  return sums
}

export fn balances(amounts: [i32]) -> [i32]! {
  return try running(amounts)
}

export fn lowest_balance(amounts: [i32]) -> i32! {
  let sums = try running(amounts)
  let mut lowest = 0
  for i in 0..len(sums) { lowest = min(lowest, sums[i]) }
  return lowest
}
```

- 돌려주는 함수에는 `!`가 있어야 한다. 부르는 자리는 `let ys =` · `let mut ys =` · `ys =`의 오른쪽 전체와 `return`뿐이다. 인자로 넘기거나
  원소를 읽으려면 먼저 이름을 붙인다.
- 받은 목록은 받은 함수의 것이다. `let mut`으로 받으면 고칠 수 있다. 배열 파라미터를 `return xs`로 돌려주면 복사한 것이 나간다.
- 이름을 붙이지 않고 바로 돌려줄 수도 있다: `return [0; 0]`은 빈 목록이다.
- 원소는 돌려줄 때도 `i32` · `f64` · `bool`이다. 돌려줄 목록의 이름으로 `out`(키워드)과 `result`(아래 `result n`의 이름)는 쓰지 못한다.
- 호스트에게는 배열을 한 번에 하나만 준다. 내부 함수는 여럿을, 다른 결과와 함께 돌려줄 수 있다(아래 *결과가 여럿인 내부 함수*). `[string]`은 없다.
- **배열을 돌려주는 방법은 둘이고 한 함수에서 섞지 않는다.** 목록을 만들어 `return xs`로 끝내거나, 위 `window_sums`처럼 `result n`으로 길이를 적고 원소를
  하나씩 쓴다. 호스트에게는 같은 함수로 보인다. 호스트가 길이만 물어도 `return xs`인 함수는 끝까지 돌고, `result n`인 함수는 거기서 멈춘다.
  길이를 일찍 알고 원소 계산이 길면 `result n`이 낫다.

**길이를 끝에 가서야 아는 목록은 비워 두고 시작해 `push(xs, v)`로 하나씩 더한다**(SPEC-growing-lists):

```mls
error STRANDED = 1

export fn stops(stations: [i32], distance: i32, reach: i32) -> [i32]! {
  let mut filled = [0; 0]
  let mut here = 0
  while distance - here > reach {
    let mut next = -1
    for i in 0..len(stations) {
      if stations[i] > here && stations[i] - here <= reach { next = i }
    }
    if next < 0 { fail STRANDED }
    push(filled, next)
    here = stations[next]
  }
  return filled
}
```

- 빈 목록은 `[0; 0]` · `[0.0; 0]` · `[false; 0]`이다. 앞의 값은 원소의 타입만 정한다. 길이를 적어 만든 목록, 복사한 목록, 함수에서 받은 목록에도 더할 수 있다.
- **`push`는 값을 주지 않는 문장이다.** 한 줄에 `push(xs, v)`만 쓰고 `try`를 붙이지 않는다. `xs.push(v)`와 `xs + [v]`는 없다.
- `let mut` 목록에만 더한다. 배열 파라미터에는 더할 수 없으므로 복사해서 더하고 `return`한다.
- `v`를 먼저 계산하고 그다음 늘린다: `push(xs, len(xs))`가 더하는 값은 늘기 전의 길이다. 뒤의 `len(xs)`와 `xs[i]`는 늘어난 목록을 본다.
- `for i in 0..len(xs)`는 시작할 때의 길이만큼 돌고, `while i < len(xs)`는 바퀴마다 길이를 다시 본다.
- 메모리가 없으면 목록을 만들 때처럼 `-4`다. 길이를 처음부터 알면 `[0; n]`을 만들어 `xs[i] = v`로 채우는 쪽이 빠르다.
- 키워드가 아니며, 모듈이 `fn push`를 선언했으면 그 모듈에서는 **그 함수가 불린다**.

**배열이나 목록의 일부는 `xs[from..to]`다**(SPEC-growing-lists). `from`부터 `to` **앞까지**이고, 새 목록이다:

```mls
error BAD_DAYS = 1
error TOO_FEW = 2

export fn last_days(sales: [i32], days: i32) -> [i32]! {
  if days < 0 { fail BAD_DAYS }
  return sales[max(0, len(sales) - days)..len(sales)]
}

export fn without_ends(scores: [i32]) -> i32! {
  if len(scores) < 3 { fail TOO_FEW }
  let middle = scores[1..len(scores) - 1]
  let mut sum = 0
  for i in 0..len(middle) { sum = sum + middle[i] }
  return sum / len(middle)
}
```

- **서는 자리는 배열의 이름이 복사가 되는 자리와 같다**: `return` 뒤, `let xs =` · `let mut xs =` · `xs =`의 오른쪽 전체. 인자로 넘기거나 `len`을 재려면 먼저 이름을 붙인다.
- 복사이므로 하나를 고쳐도 다른 하나는 그대로다. `xs = xs[1..len(xs)]`처럼 자기 일부를 받아도 되고, 원소 수만큼 일한다. 목록을 만드는 것이므로 함수는 `!`여야 하고 메모리가 없으면 `-4`다.
- `from`, `to`의 순서로 계산한다. `0 <= from <= to <= len(xs)`가 아니면 `-2`이고, 있는 만큼만 주지 않는다. 비어 있는 일부(`xs[i..i]`)는 된다. 끝이 넘을 수 있으면 `min(k, len(xs))`로 막는다.
- **두 끝을 모두 적는다.** `xs[..k]` · `xs[k..]` · `xs[a..=b]`는 없다. `from`이 음수인 상수이거나 두 상수가 거꾸로면 컴파일되지 않는다.
- 일부에 한꺼번에 쓰는 `xs[a..b] = …`는 없다. 문자열은 `s[0..3]`이 아니라 `byte_slice(s, 0, 3)`이다.

**순서대로 늘어놓을 때는 `positions_desc(xs)`(큰 것부터)와 `positions_asc(xs)`(작은 것부터)를 쓴다**(SPEC-sorted-positions). 주는 것은 정렬된 값이 아니라 **위치**의 새 `[i32]` 목록이다:

```mls
error BAD_LISTS = 1
error BAD_COUNT = 2
error EMPTY = 3

export fn standing(points: [i32], differences: [i32]) -> [i32]! {
  if len(points) != len(differences) { fail BAD_LISTS }
  return positions_desc(points, differences)
}

export fn best_days(sales: [i32], count: i32) -> [i32]! {
  if count < 0 { fail BAD_COUNT }
  let order = positions_desc(sales)
  return order[0..min(count, len(order))]
}

export fn middle(amounts: [i32]) -> i32! {
  if len(amounts) == 0 { fail EMPTY }
  let order = positions_asc(amounts)
  return amounts[order[len(order) / 2]]
}
```

- **값은 `xs[order[i]]`로 읽는다.** `order[i]`는 `i`번째로 오는 원소가 `xs`의 어디에 있는지다. 같은 위치로 다른 배열도 읽는다: `names`가 같은 순서로 적힌 배열이면 `names[order[i]]`다.
- 배열을 더 적으면 앞의 것이 같을 때 다음 것으로 가린다. 방향은 모두 같다. 끝까지 같으면 **앞 위치가 먼저**다. 위의 `standing`은 점수, 골득실, 팀 번호의 순서다.
- 적는 것은 `[i32]`나 `[f64]`인 파라미터 · 목록의 **이름**이고, 둘을 섞어도 된다. 받은 배열은 바뀌지 않는다. 길이가 서로 다르면 `-2`다.
- **계산한 값으로 늘어놓거나 방향이 섞이면 그 값의 목록을 먼저 만든다.** 급한 것(5가 가장 급하다)부터, 같으면 일찍 온 것부터는 `rank[i] = 5 - urgency[i]`로 채우고 `positions_asc(rank, arrived)`다. 분당 보수 같은 비율은 `rate[i] = pay[i] as f64 / minutes[i] as f64`로 채우고 `positions_desc(rate)`다. 분자와 분모가 0 이상(분모는 1 이상) 10,000,000 이하면 분수를 정확히 비교한 순서와 같다.
- `f64`의 NaN은 두 방향 모두 맨 뒤에 온다. `-0.0`과 `0.0`은 같다.
- 서는 자리는 배열의 일부와 같다: `return` 뒤, `let xs =` · `let mut xs =` · `xs =`의 오른쪽 전체. `try`를 붙이지 않는다. 목록을 만드는 것이므로 함수는 `!`여야 하고 메모리가 없으면 `-4`다.
- `sort(xs)`처럼 목록 자체를 정렬하는 것은 없다. 키워드가 아니며, 모듈이 같은 이름의 함수를 선언했으면 **그 함수가 불린다**.

**검사만 하는 내부 함수는 결과를 적지 않는다**(SPEC-check-functions). `!`를 매개변수 바로 뒤에 붙이고, 부를 때는 `try`로 한 줄을 쓴다:

```mls
error BAD_QTY = 1
error BAD_COUPON = 2

fn check_qty(qty: i32)! {
  if qty < 1 || qty > 999 { fail BAD_QTY }
}

fn check_coupon(coupon: string)! {
  if coupon == "" { return }
  if coupon != "WELCOME10" { fail BAD_COUPON }
}

export fn total(price: i32, qty: i32, coupon: string) -> i32! {
  try check_qty(qty)
  try check_coupon(coupon)
  return price * qty
}
```

- 본문이 끝까지 가면 성공이다. 그 전에 성공으로 나가려면 값 없이 `return`만 적고, 그것이 그 블록의 마지막이어야 한다.
- 검사가 실패하면 `try`를 적은 함수도 그 자리에서 같은 코드로 끝나고, 다음 줄은 돌지 않는다. 그래서 그 함수에도 `!`가 있어야 한다.
- **받을 값이 없다.** `let ok = try check_qty(qty)`와 `if try check_qty(qty)`는 거부된다. 참과 거짓을 가려야 하면 `-> bool`인 함수를 쓴다.
- `!`는 빠뜨릴 수 없고, `export fn`은 결과가 있어야 한다. 검사만 하는 `export`는 `-> bool!`이고 `return true`로 끝난다.

**내부 함수는 결과를 여럿 돌려줄 수 있다**(SPEC-several-results). 여러 `export`가 같은 계산을 쓰면 한 번만 적는다:

```mls
error EMPTY_ORDER = 1

fn priced(prices: [i32], island: bool) -> (goods: i32, ship: i32)! {
  if len(prices) == 0 { fail EMPTY_ORDER }
  let mut goods = 0
  for i in 0..len(prices) { goods = goods + prices[i] }
  if island { return (goods, 3000) }
  return (goods, 0)
}

export fn total(prices: [i32], island: bool) -> i32! {
  let (goods, ship) = try priced(prices, island)
  return goods + ship
}

export fn shipping(prices: [i32], island: bool) -> i32! {
  let (_, ship) = try priced(prices, island)
  return ship
}

export fn order_parts(prices: [i32], island: bool, out ship: i32) -> i32! {
  let (goods, fee) = try priced(prices, island)
  ship = fee
  return goods
}

export fn points(prices: [i32], island: bool) -> i32! {
  let (goods, _) = try order_parts(prices, island)
  return goods / 100
}
```

- 결과는 둘 이상이고 타입은 `i32` · `f64` · `bool`과 그 배열이며(아래) 섞어도 된다. 문자열은 혼자 돌려준다. 이름은 모두 적어야 하고 변수를 만들지 않는다. `export fn`은 이렇게 쓰지 못한다 —
  호스트에게는 `out`으로 준다.
- `let (…)`에는 결과의 수만큼 적고, 쓰지 않는 자리에는 `_`를 적는다(여러 번 적어도 된다). 받은 이름은 바꿀 수 없다. 바꾸려면 `let mut x = goods`로 새로 만든다.
  `let (mut a, b)`와 `(a, b) = …`는 없다.
- 부르는 자리는 `let (…) = [try] f(…)`와, 결과의 수와 타입이 같은 함수의 `return [try] f(…)`뿐이다. 식이나 인자에는 쓸 수 없다.
- **`out`이 있는 `export`도 같은 문법으로 부른다**: 첫 자리가 반환값, 그 뒤가 적힌 순서의 `out`이고, 인자에는 `out`을 적지 않는다.
- **다른 자리의 결과 이름을 적으면 거부된다.** `let (ship, goods) = try priced(…)`와 `return (ship, goods)`가 그렇다. 어느 결과의 이름도 아닌
  이름은 검사하지 않으므로 `let (fee, won) = …`가 뒤바뀐 것은 컴파일러가 모른다. 결과의 이름을 그대로 쓰면 그 실수를 잡아 준다.
- **결과 하나가 넘치면 전체가 `-3`이다** — `!` 함수에서 부르면 `_`로 버린 결과가 넘쳐도 그렇다. 합계 둘을 한 함수로 합치면, 하나만 쓰던 `export`도
  다른 하나의 넘침으로 실패한다. 목록도 같다: 상태의 목록과 합계를 한 함수가 돌려주면, 목록만 받는 `export`도 합계가 넘칠 때 실패한다.
  **그래서 넘칠 수 있는 합계는 `f64`(목록이면 `[f64]`)로 모아 돌려주고, 그것을 답하는 `export`에서만 원소마다 `as i32`로 바꾼다.** 그러면 합계가 넘쳐도 다른 결과만 받는 `export`는 답한다. 따로 계산해도 된다.

**목록도 다른 결과와 함께 돌려준다**(SPEC-lists-among-results). 한 반복문이 두 목록을 함께 알게 되면 둘 다 돌려주고 다시 계산하지 않는다:

```mls
error BAD_VALUE = 1

fn placed(weights: [i32], limit: i32) -> (van_of_each: [i32], load_of_each: [i32])! {
  if limit <= 0 { fail BAD_VALUE }
  let mut vans = [0; 0]
  let mut loads = [0; 0]
  for i in 0..len(weights) {
    if weights[i] <= 0 || weights[i] > limit { fail BAD_VALUE }
    let mut van = 0
    while van < len(loads) {
      if loads[van] + weights[i] <= limit { break }
      van = van + 1
    }
    if van == len(loads) { push(loads, 0) }
    loads[van] = loads[van] + weights[i]
    push(vans, van)
  }
  return (vans, loads)
}

export fn van_of(weights: [i32], limit: i32) -> [i32]! {
  let (vans, _) = try placed(weights, limit)
  return vans
}

export fn heaviest(weights: [i32], limit: i32) -> i32! {
  let (_, loads) = try placed(weights, limit)
  let mut most = 0
  for i in 0..len(loads) { most = max(most, loads[i]) }
  return most
}
```

- 결과에 배열이 하나라도 있으면 `!`가 있어야 한다. 메모리가 없으면 `-4`다.
- `return (…)`의 목록 자리에는 목록이나 배열 파라미터의 이름, `xs[from..to]`, `[값; 길이]`를 적는다: `return (vans[0..k], [0; 0], k)`. 왼쪽부터 계산하고 처음 실패한
  자리에서 나간다. 같은 목록을 두 번 적으면 서로 다른 목록 둘이 된다.
- 받은 목록도 받은 이름이라 바꿀 수 없다. 고치려면 복사한다: `let mut mine = vans`.
- **`export`마다 계산은 다시 돈다.** 호스트가 `van_of`와 `heaviest`를 부르면 `placed`는 두 번 돈다. 줄어드는 것은 소스다.

**내부 함수는 문자열도 돌려줄 수 있다**(SPEC-text-functions). 부른 자리에는 그 문자열이 이어 쓰인다. 같은 서식을 여러 문구가 쓰면 한 번만 적는다:

```mls
error BAD_TIME = 1

fn two(n: i32) -> string {
  if n < 10 { return "0" + n as string }
  return n as string
}

fn clock(minutes: i32) -> string! {
  if minutes < 0 || minutes >= 1440 { fail BAD_TIME }
  return two(minutes / 60) + ":" + two(minutes % 60)
}

export fn window(opens: i32, closes: i32) -> string! {
  return try clock(opens) + "-" + try clock(closes)
}

export fn sign(name: string, opens: i32, closes: i32) -> string! {
  if opens == closes { return name + " (closed)" }
  return name + " " + try window(opens, closes)
}
```

- **부르는 자리는 문자열을 돌려주는 함수의 `return`뿐이다** — 홀로, 또는 `+`로 이은 조각으로. `let t = two(n)`, 인자, `==`에는 쓸 수 없다.
  이름을 붙이고 싶은 문구는 함수로 만든다.
- **실패할 수 있는 조각마다 바로 앞에 `try`를 적는다.** 부르는 함수도 `!`여야 한다. `try`가 `+` 사슬 가운데 서는 것은 이 호출뿐이다.
  `byte_slice` · `fixed` · `grouped`는 내장 함수라 `try`를 붙이지 않는다.
- **`!`는 `fail`, `try`, 배열 읽기, `byte_slice` · `fixed` · `grouped`가 있을 때 붙인다.** `two`처럼 없으면 `-> string`이고, `export fn`은 언제나 `-> string!`이다.
  `!`가 없는 문자열 함수도 `i32`가 넘치면 `-3`이 되어 `export`까지 올라간다.
- **`out`이 없는 `export`도 같은 문법으로 부른다**(`try window(…)`). `out`이 있으면 호스트만 부를 수 있다.
- **불린 문자열 함수는 `export`가 불릴 때마다 두 번 돈다** — 길이를 재면서 한 번, 쓰면서 한 번. `export`의 본문은 한 번이다. 긴 반복문은 `export`의 본문이나
  숫자를 돌려주는 함수에 두고, 문자열 함수에는 그 값을 넘긴다.

| 식 | 타입 | 값 | 무엇을 보여 주나 |
|---|---|---|---|
| `-7 / 2` | `i32` | `-3` | 정수 `/`는 0 쪽으로 자른다 |
| `-7 % 2` | `i32` | `-1` | `%`의 부호는 왼쪽 피연산자를 따른다 |
| `2 + 3 * 4` | `i32` | `14` | `*`가 `+`보다 강하다 |
| `100 / 10 * 3` | `i32` | `30` | 세기가 같으면 왼쪽부터 묶는다 |
| `-3 as f64 as i32 * 2` | `i32` | `-6` | 단항, `as`, `*`의 순서 |
| `"no." + 7 as string` | `string` | `no.7` | `as`가 `+`보다 강하다 |
| `(77 / 10) as string` | `string` | `7` | 나눈 값을 글자로 바꾸려면 괄호 |
| `grouped(-1234567 as f64, 0)` | `string` | `-1,234,567` | 천 단위 구분. 정수는 `as f64`와 자리수 `0` |
| `byte_slice("abcdef", 1, 3)` | `string` | `bc` | `to`는 들어가지 않는다 |
| `byte_slice("abcdef", 3, 3)` | `string` | `` | 빈 구간은 성공이다 |

### 구현된 것

- 타입: `f64`, `bool`, `i32`, `string`, 그리고 **배열** `[f64]`·`[i32]`·`[bool]`.
  `string`은 **파라미터**와 **반환** 둘 다 되고(지역 변수는 아직 안 된다),
  배열은 **입력**(빌린 포인터)과 **반환**(`-> [T]!`, Q12), 그리고 함수 안의 **목록**이 된다. 각각의
  계약은 아래 해당 항목에 있다.
  > *(2026-09-22 정정: 이 줄이 `string`을 **파라미터 자리에만** 쓸 수 있는 것으로 적고 배열을
  > 아예 빠뜨리고 있었다. 같은 문서 아래가 `-> string!` 반환과 `-> [T]!` 반환을 둘 다 적는다.
  > 옛 문구를 그대로 인용하지 않는다 — `the_language_reference_does_not_deny_what_it_documents`가
  > 그것을 금지하므로, 인용하면 정정문이 자기 가드를 트립시킨다.)*
- `export fn NAME(params) -> T { … }` — 자유 함수, 모듈 export
- **`out` 파라미터** `export fn f(a: f64, out t: i32) -> f64` — 값을 여러 개 돌려주는 수단.
  C로는 `int32_t* t`, Delphi로는 `out t: Integer`. **쓰기 전용**이고 **정상 반환 경로마다 대입이
  강제**된다(`return`이 없는 배열 반환 함수는 본문 끝이 그 경로다). `export fn`에만 붙는다(SPEC-out-params) —
  내부 함수는 `-> (a: i32, b: i32)`로 돌려준다
- **`fn NAME(params) -> T { … }`** — `export` 없는 **내부 함수**. 호출식 `NAME(args)`로 부른다.
  검사만 하는 함수는 `fn NAME(params)! { … }`로 결과 없이 선언한다(SPEC-check-functions).
  export되지 않으므로 export 심볼 집합이 늘지 않는다(실측). **재귀는 금지**(직접·상호) — 스택
  오버플로가 호스트 프로세스를 죽이기 때문이며, `while`의 비종료와 달리 정적으로 판정 가능하다
- **실패 가능 함수 호출** `let x = try f(a)` · `x = try f(a)` · `return try f(a)`, 결과가 없는 함수는 `try f(a)` — 피호출자가
  실패하면 **호출자가 그 자리에서 즉시 반환**하며 status는 피호출자의 코드 **그대로**다.
  **호출자에도 `!`가 있어야 한다**(status 채널이 필요하다). `try`는 **문장 형태**이므로 식 안에
  들어갈 수 없다(`1 + try f(x)`·`f(try g(x))`·`if try f(x)`는 거부된다). 예외는 돌려주는 문자열의
  조각 하나다(`return "a" + try t(x)`, SPEC-text-functions). 피호출자는
  **내부 `fn`과 `export fn` 둘 다**이고(#101이 모든 함수를 `ml_fn_<이름>` 본문 + 얇은 어댑터로
  쪼갠 뒤부터), `-> [T]!`인 함수는 `let ys = try f(a)`나 `return try f(a)`로 받는다(위의 목록).
  결과가 여럿이거나 `out`이 있는 함수는 `let (…) = try f(a)`로 받는다
  > *(2026-09-22 정정: 이 줄이 피호출자를 **내부 함수로만** 한정하고 있었다 — 같은 항목 열 줄
  > 아래가 export도 `try`로 부를 수 있다(#101)고 적는데도.)*
  **C ABI는 바뀌지 않는다** — 생성 헤더는 평범한 D17 실패 가능 export 그대로다(SPEC-fallible-calls)
- **에러 코드는 값도 유일해야 한다** — `error A = 1` + `error B = 1`은 거부된다. 헤더가 `#define`
  둘을 같은 값으로 방출하면 호스트의 `if`-체인이 언제나 첫 번째를 택해, 서로 다른 두 실패가
  호스트에서 하나로 붕괴한다. 전파가 생기면서 코드가 함수 경계를 넘게 되어 실제로 문다(DP-F9)
- **생성 헤더가 함수별로 낼 수 있는 코드를 적는다** — `/* may fail with: ML_<MODULE>_ERR_… */`.
  `#define`은 모듈 스코프라 어느 함수가 어느 코드를 내는지 알 수 없었다(DP-F10). 주석뿐이고
  시그니처는 바뀌지 않는다
- **실패 가능 함수**: `-> T!` 표식 + `error NAME = N` 선언 + `fail NAME` 문
  (D17 lowering = i32 status 반환 + out-param, 실패 시 out 미변경).
  **내부 `fn`도 `-> T!`가 될 수 있고**(#98), **export도 `try`로 부를 수 있다**(#101) — 모든 함수가
  하나의 본문(`Result<T, i32>`)을 갖고 export에는 얇은 C ABI 어댑터가 붙기 때문이다. 그래서 규칙 하나를
  **호스트에 노출하면서 동시에 모듈 안에서 재사용**할 수 있다. 생성 헤더는 그대로다
- **상수** `const NAME = <리터럴>` · `export const NAME = <i32 리터럴>` — **이름 붙은 리터럴**이다
  (SPEC-constants). 쓰는 자리마다 그 리터럴로 접히므로 리터럴에 거는 컴파일 시점 검사(`/ 0`, 음수 인덱스,
  `fixed`의 자리수)가 상수에도 걸린다. `const`는 `i32`·`f64`·`bool`이고 **모듈 안에만** 있다 — 값을 바꾸는
  편집은 지문을 바꾸지 않는다. `export const`는 **`i32`만**이고 헤더와 유닛에 `ML_<MODULE>_CONST_<NAME>`으로
  나가며 **지문에 든다** — 번호를 바꾸면 지문이 바뀐다. 값은 리터럴 하나(`-` 허용, 식·다른 상수 불가),
  이름은 상수와 `error` 사이에서 대소문자 무시 유일, 파라미터·지역 변수가 상수 이름을 가릴 수 없고 상수에
  대입할 수 없다. `const`는 최상위에서만 뜻을 가져 `fn const()`는 여전히 합법이다
- `if c { … } else if d { … } else { … }`, 그리고 값을 고르는 `if c { a } else { b }`(위의 표기 절, SPEC-else-min-max)
- **`for i in a..b { … }`** — `i`를 `a`부터 1씩 올리며 돈다. **`b`는 들어가지 않는다**(`0..3`은 0, 1, 2). `b`까지 넣으려면
  `a..b + 1`이고 `..=`는 없다. `a`와 `b`는 `i32` 식이며 들어가기 전에 `a`, `b` 순서로 한 번만 계산하므로 본문이 바꿔도 횟수는 그대로다.
  `i`는 본문 안에서만 보이고 대입할 수 없다. 끝난 뒤 같은 이름을 다시 쓸 수 있다(SPEC-for-range).
  - **거꾸로 세지 않는다.** 실행 중에 `a >= b`가 되면 0번 돈다. 컴파일할 때 이미 거꾸로인 것이 보이면(`5..2`), 또는 시작이 변수인데 끝이
    0 이하의 상수면(`n..0`) 컴파일 에러다. 거꾸로 세기와 횟수를 미리 모르는 반복은 `while`로 쓴다.
  - 배열은 번호로 돈다: `for i in 0..len(xs)`와 `xs[i]`. `for v in xs`는 없다.
  - 변수를 올리다 넘치는 일은 없다. **경계 식은 넘칠 수 있다**: `n`이 i32의 최댓값이면 `1..n + 1`은 `!` 본문에서 `-3`이고, `!` 없는 함수에서는
    감겨서 **조용히 0번 돈다**(측정).
- `while cond { … }` — 조건이 참인 동안 돈다. 카운터를 올리는 줄을 빠뜨리면 돌아오지 않는다
- `break` — 가장 안쪽의 `for`나 `while`을 끝낸다(위의 표기 절, SPEC-break). `continue`는 없다
- **단항 연산자** `-e`(f64/i32) · `!e`(bool). `-i32::MIN`은 `!` 본문에서 **`ML_ST_OVERFLOW`(`-3`)**,
  `!` 없는 함수에서 wrap(`-i32::MIN == i32::MIN`) — 둘 다 측정, 규칙은 아래 `+ - *` 항목과 같다
- **논리 연산자** `a && b` · `a || b` — 양쪽 `bool`, 결과 `bool`. `&&`가 `||`보다 강하게 결합하고
  둘 다 비교보다 느슨하다. **단락 평가한다 — 명세이자 실측이다**(2026-09-13): 범위 밖 인덱스가
  식 자리에서 `ML_ST_INDEX_OUT_OF_RANGE`를 내므로, `false && xs[99] > 0`이 **status `0`** 을
  내는 것으로 오른쪽이 평가되지 않았음이 호스트에 보인다(대조군 포함, `STATUS.md` §5-1)
- **피연산자 평가 순서 — 왼쪽부터, 양쪽 다.** 이항 연산 `a OP b`는 `a`를 먼저 평가하고 그다음
  `b`를 평가하며, **어느 쪽도 건너뛰지 않는다.** `&&`·`||`만 예외이고 그 예외는 위에 적힌 설계다.
  > **이것이 관측 가능한 규칙인 이유:** 식 자리의 표현이 조기 반환할 수 있다(배열 인덱싱이
  > `ML_ST_INDEX_OUT_OF_RANGE`를 낸다). `i32`의 `/`·`%`는 0 제수를 막는 보호막 때문에 **왼쪽을
  > 건너뛰고 오른쪽을 먼저 평가**했고, 그래서 `xs[999] / 0`이 **status `0`** 으로 돌아왔다 —
  > 경계 검사가 실행되지 않았다. `SPEC-division-guard-operands`가 고쳤다(`STATUS.md` §5-6).
  >
  > **후속 백엔드 주의:** 이것은 **Mathless의 규칙**이지 "대상 언어가 하는 대로"가 아니다.
  > 현재 lowering인 Rust가 마침 왼쪽부터 평가하지만, **C는 이항 연산의 평가 순서를 정하지 않는다.**
  > D19가 열어 둔 C-emit 백엔드는 이 순서를 **명시적으로 구현해야 한다** — `as`의 절단·포화에
  > 대해 `SPEC-numeric-conversion` §2.3이 한 경고와 같은 부류다.
- `return expr`, 결과가 없는 함수에서는 `return`만
- **지역 변수** `let NAME = EXPR` — 블록 스코프, 타입 추론, 기본 **불변**
- **가변 지역 변수** `let mut NAME = EXPR` + **대입문** `NAME = EXPR` — 대입 대상은 `let mut` 지역만
  (파라미터·불변 `let` 거부). 대입은 **문**이지 식이 아니다(`a = b = c` 불가)
- 식: 리터럴, 파라미터·지역 변수 참조, `+ - * / %`, 비교. **`i32`의 `/`·`%`는 0 제수에서 트랩하지
  않는다** — **제수가 런타임에 0이면**(`x / y`에서 `y == 0`) 결과는 `0`이고 `x % y`도 `0`이다.
  `i32::MIN / -1`은 참 몫 2^31이 i32 밖이라 `!` 본문에서 **`-3`**, `!` 없는 함수에서 wrap이고,
  `i32::MIN % -1`은 참 나머지 `0`이 i32 안이라 어디서나 `0`이다(전부 측정). `%`는 i32 전용.
  **제수를 리터럴 `0`으로 쓰면**(`x / 0`) 컴파일 에러다 — 런타임 규약과 다른 층이고, 리터럴은
  언제나 실수이기 때문이다
- **`i32`의 `+`·`-`·`*`가 넘치면 — 연산자가 아니라 호출 경로가 정한다**(SPEC-checked-arithmetic ·
  SPEC-helper-check-propagation):
  - **`!` 함수가 실행하는 산술은 `ML_ST_OVERFLOW`(`-3`)로 실패한다** — 자기 본문이든, 그 함수가
    (직접 또는 여러 단계로) 부른 `!` 없는 함수 안이든(export된 함수 포함). 다른 실패와 같이 호스트는
    out을 읽지 않는다(D17 DP-E3).
    `i32::MAX + 1`, `46341 * 46341`, `i32::MIN - 1`이 `-3`이고 경계 바로 안쪽은 정확한 값이다
    (로드된 모듈에서 측정, `checked_arithmetic.rs`). 이 status를 낼 수 있는 모듈의 `.h`·`.pas`가
    그 이름을 선언한다. `result` 뒤에 나면 버퍼는 `-2`와 같이 정의되지 않는다(`HOST_ABI.md`).
  - **`!` 없는 함수를 `!` 없는 본문이나 호스트가 부르면 wrap한다** — `2000000000 + 2000000000 = -294967296`,
    `i32::MAX + 1 = i32::MIN`(측정, `i32_type.rs`). **포화가 아니다**: 같은 언어의 `f64 as i32`는
    `!` 없는 함수에서 **포화한다**(아래 "명시적 변환"), 그래서 *"i32는 clamp한다"* 로 배운 저자가
    산술에서 틀린다. **조용하다** — `!` 없는 함수에는 호스트가 들을 채널이 없다(D17).
  - **같은 헬퍼가 부르는 쪽에 따라 다르게 동작한다.** `fn sq(x: i32) -> i32 { return x * x }`는
    `!` 함수가 부르면 `sq(46341)`이 `-3`, `!` 없는 함수가 부르면 `-2147479015`다(측정,
    `helper_check_propagation.rs`). **의도한 wrap을 쓰는 탈출구는 없다** — `!` 없는 헬퍼가 그 역할을
    하던 규칙은 뒤집혔다(DP-P10).
  - **`!` 문맥의 순수 산술 식은 정확히 계산되고, 값이 i32가 되어야 하는 자리에서 한 번 검사된다**
    (SPEC-wide-intermediates). 연산은 `+ - * / %` · `min` · `max`와 앞에 붙는 `-`이고, 잎이 변수 · i32 상수 · `len` · **배열 읽기**(인덱스도 그런 식일 때) · **반복문이 없고
    문자열을 받지 않는, `!` 없는 함수의 호출**뿐인 식은 i64로 계산해, 그 값을 받는 자리(`let` · 대입 · `return` · 인자 · 인덱스 ·
    `as f64` · 순수하지 않은 부모 연산)에서 i32로 좁힌다 — 들지 않으면 `-3`. 그래서 `a * 2 / 2`는
    `a = 2^30`에서도 `a`, `(a + b) / 2`는 `a = b = 2000000000`에서 `2000000000`, 비교 `a + b > 0`은
    정확한 값끼리라 `i32::MAX, 1`에서 `true`다. 값 `if`도 그런 식의 한 조각이다: `price * (if vip { 90 } else { 100 }) / 100`은 통째로 정확하다
    (조건이 오래 돌 수 있으면 아니다 — 반복문이 있거나 문자열을 받는 함수 · `byte_len` · `byte_slice` · 리터럴이 아닌 두 문자열의 비교. 그때는 갈래마다 따로 계산한다). 리터럴만의 식도 같다: `2147483647 + 1`은 실행 시 `-3`,
    `2147483647 + 1 - 1`은 `2147483647`(DP-O9를 정확한 값 기준으로 다시 썼다). i64마저 넘치면 `-3`
    (전부 측정, `wide_intermediates.rs`). 반복문이 있는 함수의 호출 · 문자열을 받는 호출이 든 연산자는
    **그 자리에서** 검사된다. 배열 읽기가 범위를 벗어나면 `-2`지만, 그보다 앞에서 계산이 끝난 왼쪽 값이 i32에 들지 않으면
    `-3`이다 — `a * b + xs[5]`에서 `a * b`가 넘치면 `-3`이고, 뒤의 인덱스 실패가 진짜 오버플로를 앞지르지 않는다. `!` 없는 본문은 그대로 연산자마다 wrap한다. **후속 백엔드 주의:**
    C는 부호 있는 정수의 오버플로를 정의하지 않으므로, D19가 열어 둔 C-emit 백엔드는 이 계산을
    **검사하는 64비트 연산으로 명시적으로** 구현해야 한다 — 위 평가 순서 경고와 같은 부류다.
  - **대가 — 좁히는 자리로 빼면 답이 바뀐다.** 중간값을 `let`에 담거나 헬퍼로 빼서 그 `return`을
    지나게 하면 거기서 좁혀진다: `x * x / x`는 `46341`에서 `46341`인데 `let t = x * x  return t / x`와
    `sq(x) / x`는 `-3`이다(측정, `wide_intermediates.rs`). 중간값이 i32 밖이면 `f64`에
    담아 계산하고 마지막에 `as i32`로 받는다 — 그렇게 다시 쓴 규칙에서 `-3`이던 12행이 정답을 냈다(측정, `HISTORY.md` §9-82).
    `f64`는 2^53까지의 정수만 정확히 담고, `/`는 정수 나눗셈이 아니게 되므로 `trunc`가 필요하다. `i64` 타입은 없다(아래 공백 블록).
  - **검사에는 실행 시간이 든다** — 짧은 식을 한 번 부를 때의 차이는 2ns 미만이었지만, `!` 없는 함수에서
    식 하나로 접힌 누적 루프(`s = s + i`)가 `!` 문맥에서는 끝까지 돌았다(한 머신에서 측정, `HISTORY.md` §9-79.5)
- **`f64`의 `/`는 전역이 아니다 — `inf`·`NaN`이 그대로 호스트로 간다**(2026-09-16 실측,
  `STATUS.md` §9-61). 바로 위 두 항목이 `i32`에 대해 말하는 것과 **반대**이고, 그 대비가 이 줄의
  이유다. 로드된 모듈에서 잰 값:

  | 식 | 호스트가 받는 값 |
  |---|---|
  | `1.0 / 0.0` | `inf` |
  | `0.0 / 0.0` | **`NaN`** |
  | `-1.0 / 0.0` | `-inf` |
  | `floor(1.0 / 0.0)` | `inf` — **`floor`는 길들이지 않는다** |
  | `(1.0 / 0.0) as i32` | `2147483647` (포화) |
  | `(0.0 / 0.0) as i32` | **`0`** (NaN→0) |

  마지막 두 줄이 위험하다: 변환 자체는 **기록된 규칙대로**인데(위 "명시적 변환"), 그 결과가
  **그럴듯한 숫자**라 호스트가 구분할 수 없다. 그리고 `-> f64`·`-> i32`에는 status 채널이 없다.
  표의 값은 **`!` 없는 함수**의 것이다 — `!` 본문에서는 마지막 두 식이 **`-3`**이다(측정).

  ⚠ **리터럴도 다르다 — 그리고 그것은 의도다.** `i32`에서 **제수를 리터럴 `0`으로 쓰면**
  (`x / 0`) **컴파일 에러**인데(위 항목 — 런타임에 0이 들어오는 쪽은 `0`을 돌려준다),
  `f64`의 `x / 0.0`은 **통과하고 `inf`를 돌려준다**(실측). 근거는 DP-D5를 구현한 자리에 적혀
  있다: *"`f64 / 0.0`도 컴파일된다 — 그것은 `inf`, **정의된 값**이다."*

  **가르는 축은 "답이 있는가"가 아니다 — 둘 다 있다**(`i32`는 제수가 런타임에 0이면 위 항목대로 `0`).
  축은 **저자가 그것을 의도할 수 있는가**다: `i32`의 `0`은 우리가 고른 **규약**이라 리터럴로
  쓰는 것은 언제나 실수이고, `f64`의 `inf`는 **IEEE 754가 정한 값**이라 일부러 쓸 수 있다.
  **결정은 서 있다. 없던 것은 이 문단이다** — 그 이유가 `compiler/src/typeck.rs`의 주석에만
  있었고, **저자도 호스트도 그 파일을 읽지 않는다.**

  **저자가 막는 방법은 있다**: `if raw != raw { fail … }`가 컴파일되고 동작한다(실측 — NaN이면
  status 1, 아니면 값). 함수를 `!`로 선언해야 한다. **이 줄이 생기기 전에는 그래야 한다는 것을
  말하는 곳이 없었다.**
  wrap도 체크드도 **패닉이 아니다** — 그것이 결정이다: `no_std` cdylib의 `#[panic_handler]`가
  `loop {}`라 오버플로 패닉은 호스트를 **죽이는 것이 아니라 멈춘다**(§5-4). 그래서 codegen이 무한
  본문에서는 `wrapping_add`/`_sub`/`_mul`을, `!` 본문에서는 `checked_*`와 `-3` 반환을 **명시적으로**
  방출한다 — 어느 쪽도 프로파일 설정에 기대지 않는다
- **이름 제약**: 키워드는 이름이 될 수 없다(`out`도 키워드다). **파라미터와 지역 변수** 이름은 `ml_`·`mlx_`·`__`로 시작할 수 없다(#101 이후
  **함수 이름에는 이 제약이 없다** — 함수는 `ml_fn_<이름>`으로 방출되어 생성 식별자와 겹치지 않는다.
  `fn match`·`fn type`처럼 대상 언어의 예약어도 이제 함수 이름으로 쓸 수 있다).
  컴파일러가 같은 범위에 생성하는 식별자와 겹치기 때문이다(겹치면 조용히 가려진다). `_x`처럼
  밑줄 하나로 시작하는 이름은 그대로 쓸 수 있다. 같은 이유로 **`Ok`·`Err`·`Some`·`None`·`ML_INTEGRAL`**
  다섯 이름도 파라미터와 지역 변수에 쓸 수 없다 — 생성 코드에 이미 있는 항목이라 그 이름의 변수가
  만들어지지 않는다(대소문자 정확히 일치할 때만이다. `ok`·`OK`는 쓸 수 있다)
- **대상 언어 예약어는 이름이 실제로 도달하는 곳에서만 막는다**(2026-09-02):
  **export 파라미터와 모듈 이름**은 생성 `.h`·`.pas`에 그대로 나가므로 **Rust·C·Pascal 전부**를
  피해야 한다. **내부 `fn`의 파라미터와 지역 변수**는 어느 바인딩에도 나가지 않으므로(실측: 각 0회)
  **Rust·C만** 피하면 된다 — 그래서 `let unit = …`이나 `fn helper(record: f64)`가 합법이다.
  C를 남긴 이유는 D19의 **C-emit 백엔드 슬롯**이며, Pascal을 뺀 이유는 Delphi가 **바인딩 대상이지
  codegen 대상이 아니기** 때문이다
- **문자열 입력** `export fn f(code: string) -> f64` — 입력은 **파라미터**로만 받는다(내부 `fn`의
  파라미터도 된다). **지역 변수는 거부한다** — 그 문자열이 살 곳을 아직 정하지 않았다.
  **`out`도 거부한다** — 돌려주는 길은 아래 **문자열 반환** 하나이고(호스트에게는 `-> string!`, Q12),
  한 함수가 돌려주는 문자열은 하나다. `export fn`의 `!` 없는 `-> string`은 거부한다.
  ABI는 **NUL 종료 `const char*`**(Delphi `PAnsiChar`), 호출 동안 **빌린다**(D16 (1)).
  연산은 **`==`·`!=`, 그리고 `byte_len(s)`** 다. `byte_len`은 **첫 NUL 앞까지의 바이트 수**이고
  (`""` → `0`) **문자 수가 아니다** — UTF-8 한글 두 글자는 **6**이다(실측). 인코딩을 정하지 않은
  대가이며(DP-S2), 이름이 단위를 말하는 것이 그 대가에 대한 유일한 컴파일러 가시 방어다
  (`slices/SPEC-string-length.md` DP-L4). `==`의 의미는 **NUL까지의 바이트 동등성**이다 — 대소문자를 구분하고
  정규화하지 않으며 인코딩을 해석하지 않는다(DP-S2, 호스트와 소스가 같은 인코딩을 쓰는 것은
  호스트 계약). 비교는 **CRT를 부르지 않는다** — import 집합이 문자열 없는 모듈과 동일함을 측정했다
- **문자열 반환** `export fn f(code: string) -> string!` — **`!` 필수**(절단이 언제나 가능하므로
  항상 i32 status를 반환한다). 호스트가 버퍼와 용량을 주고 모듈이 채운다(Q12).
  C는 `int32_t mlx_f(…, char* ml_buf, int32_t ml_cap, int32_t* ml_needed)`, Delphi는 `ml_buf: PByte`.
  `ml_cap`·`*ml_needed`는 **NUL 포함 총 바이트**이고, **절단은 성공이 아니라 실패**(음수 status)이며
  그때 버퍼는 **한 바이트도 쓰이지 않는다**. 길이를 모르면 `ml_cap = 0`(버퍼는 NULL 가능)으로
  한 번 물어보고 다시 부른다 — **항상 2회에 수렴한다**(SPEC-string-return). 내부 `fn`의 `-> string`은
  이 버퍼를 직접 받지 않는다: 부른 `export`의 버퍼에 이어 쓴다(SPEC-text-functions)
- **배열 입력** `export fn total(xs: [i32]) -> i32!` — 입력은 **파라미터**로만 받고(내부 `fn`의
  파라미터도 된다) **읽기 전용**이며, 원소는 **스칼라만**(`[i32]`·`[f64]`·`[bool]`). 리터럴·중첩·`out`은
  거부하고, 고치려면 `=`로 복사한다(위의 목록). 돌려주는 길은 아래 **배열 반환**이다.
  ABI는 **빌린 포인터 + 컴파일러가 붙이는 길이**다: 표면 파라미터 하나가 C 파라미터 **둘**이 되고
  (`const int32_t* xs, int32_t xs_len`), 길이의 단위는 **원소 개수**다(문자열의 `ml_cap`은
  바이트 — 다른 단위다). 저자가 `xs_len`을 파라미터로든 지역 변수로든 직접 선언하면 거부한다.
  읽기는 `xs[i]`(인덱스는 `i32`, 암시적 변환 없음)이고 **경계 검사**된다 — `0 <= i < xs_len`을
  벗어나면 **`ML_ST_INDEX_OUT_OF_RANGE = -2`**(D17 음수 예약)로 즉시 실패하고 out-param은
  **건드리지 않는다**. 그래서 **인덱싱하는 함수는 `-> T!`로 선언해야 한다** — D17은 `!` 없는
  함수에 보이지 않는 status 채널을 붙이는 것을 금지한다. 길이는 **내장 `len(xs)`**(`[T] -> i32`,
  O(1), 실패 없음)로 읽으며, `len`은 키워드가 아니라 시그니처라 `let len = 3`은 계속 합법이다.
  배열을 받기만 하는 함수는 `!`가 필요 없다(SPEC-array-input). **배열끼리의 `==`·`!=`는 거부한다** —
  배열 값은 빌린 포인터라 비교하면 주소를 비교하게 된다. 원소를 `len`과 인덱스로 직접 비교한다
- **배열 반환** `export fn schedule(principal: i32, months: i32) -> [i32]!` — Q12를 물려받는다:
  호스트가 버퍼(`ml_buf`)와 용량(`ml_cap`)을 주고 모듈이 채우며 필요한 길이(`*ml_needed`)를 돌려준다.
  **단위는 원소 개수다** — 문자열 반환의 `ml_cap`은 바이트이고 **다르다**(HOST_ABI 참고: 호스트가
  문자열 관용구를 베끼면 `[f64]`에서 8배 넘겨 쓴다). 본문은 만든 목록을 `return xs`로 돌려주거나(위의 목록, 내부 `fn`도 된다)
  **`result n`으로 길이를 먼저 선언**하고
  (함수 최상위 블록 전용 — 조건 안에 두면 용량 검사를 건너뛴다) `result[i] = e`로 원소를 쓴다. 이 문장은 **`i`를 평가하고, 범위를
  검사한 뒤, `e`를 평가한다** — 둘 다 실패할 입력이면 호스트는 `i`의 status를 받는다(SPEC-generated-outputs DP-Y5).
  선언 시점에 용량이 검사되므로 **절단이면 한 바이트도 쓰이지 않는다**(실측). 쓰이지 않은 원소는
  **0**이다 — **그래서 저자가 어떤 인덱스를 안 쓰면 컴파일러가 아니라 호스트가 `0`을 본다.**
  같은 실수가 스칼라 반환에서는 *"모든 경로에서 반환하지 않는다"* 는 **컴파일 에러**인데,
  배열 원소에는 그 안전망이 **닿지 않는다**(반대 조건을 `else` 대신 손으로 쓰다 틀리면
  조용한 오답이 된다 — 실측·근거는 `slices/SPEC-array-return.md` §2.5).
  `result`는 **쓰기 전용**이고 **키워드가 아니라** 이 반환 타입에서만 보이는 이름이라
  `let result = 0`은 **다른 함수에서** 계속 합법이다(이 반환 타입의 함수 안에서는 지역 변수도 파라미터도 거부한다). `result` **뒤의 `fail`·`try`는 거부**된다. `result n`을 쓴 본문에는 **`return`이
  없다** — 본문이 끝나는 것이 반환이다(SPEC-array-return)
- **문자열 연결** `a + b` — 양변이 **둘 다 `string`**일 때만이다. `"x" + n`은 **거부**된다
  (암시적 변환 금지 규칙에 예외를 만들지 않는다 — DP-K1). 결과는 **호스트 버퍼에 직접 이어 쓰이며**
  중간 값이 없다. 그래서 쓸 수 있는 자리는 **문자열을 돌려주는 함수의 `return` 식뿐**이다 — 지역 변수에 담거나
  인자로 넘길 수 없다. 절단은 여전히 실패이고 버퍼는 무기록(SPEC-string-concat).
  전체가 2GB를 넘으면 `-3`이다
- **`i32 as string`** — 십진 표기를 만든다. `i32::MIN`까지 정확하다(실측). **`f64 as string`·
  `bool as string`은 없다** — 소수는 아래 `fixed`가 만든다(DP-M1)
- **내장 함수** `fixed(x, places)` — `(f64, i32) -> string`, **고정 소수 십진 표기**를 만든다.
  정수부는 항상 한 자리 이상, 소수부는 **정확히 `places` 자리**(0으로 채운다), `places == 0`이면
  점이 없고, 부호는 **맨 앞에 한 번**이며 **`-0`을 만들지 않는다**. 반올림은 `round`와 **같은
  방향**(0에서 먼 쪽)이다. `places`는 **0..=9**이고 리터럴이면 **컴파일 에러**, 아니면 `-2`.
  NaN·무한·i64 밖도 **`-2`**다. 내부는 **i64**라 `as i32`의 포화가 없다(SPEC-fixed-decimals).
  **이것이 왜 있는가**: 손으로 쓴 우회 `round(x*100.0) as i32`가 `1234.05`를 `"1234.5"`로,
  `-0.07`을 `"0.-7"`로, 5천만을 `"21474836.47"`로 **status 0에 조용히** 답했다(§9-53 실측).
  모듈이 만드는 바이트에 `.`이 더해진 것이 이 줄이다(DP-K9)
- **내장 함수** `grouped(x, places)` — `(f64, i32) -> string`, `fixed(x, places)`의 정수부에 **세 자리마다 `,`** 를 넣는다:
  `1,234,567` · `-12,000` · `1,005.50`. 정수는 `grouped(n as f64, 0)`이라고 쓴다(i32 전체가 정확하다). 반올림한 **뒤에** 묶으므로
  `grouped(999.5, 0)`은 `1,000`이고, 나머지 규칙과 `-2`는 모두 `fixed`와 같다. 구분 기호와 자릿수는 고정이다.
  손으로 쓴 `(n / 1000) as string + "," + (n % 1000) as string`은 `1005`를 `1,5`로 답한다(SPEC-grouped-numbers)
- **문자열 리터럴** `"KR"` — **이스케이프 없음**(``가 들어오면 거부). 따라서 리터럴에
  `"`를 넣을 수 없다. 생성 산출물은 정적 NUL 종료 바이트 배열이며 할당이 없다(SPEC-string-input).
  **제약은 문자 집합이 아니라 위치다**: 비ASCII 리터럴은 **내보내는 자리**(`return "승인"`)에서
  되고 **비교**(`c == "승인"`)에서는 거부된다 — 이유는 인코딩이며 아래 공백 항목이 적는다.
  > *(2026-09-22 정정: 이 줄이 리터럴을 **아스키 문자로만** 단정하고 있었다. 2026-09-14에 비ASCII
  > 반환이 들어왔고 같은 문서 25줄 아래가 그렇게 적는다 — 틀린 것은 제약의 **축**이었다.)*
- **내장 함수** `floor(x)` · `ceil(x)` · `round(x)` · `trunc(x)` — `f64 -> f64`, **C의 `<math.h>`와
  정확히 같다**(0의 부호·NaN·inf 포함, 실제 C 호스트에서 대조). `round`는 0에서 먼 쪽 사사오입.
  **키워드가 아니라 내장 시그니처**라 `let round = 0` 같은 이름은 계속 쓸 수 있다. 동명 함수 선언은 거부
- **배열의 일부** `xs[from..to]` — 새 목록이다(위의 표기 절).
- **내장 함수** `positions_desc(xs, …)` · `positions_asc(xs, …)` — 배열을 큰 것부터 · 작은 것부터 늘어놓은 위치의 새 목록이다(위의 표기 절). 동명 함수 선언은 `min`처럼 허용된다.
- **내장 문장** `push(xs, v)` — 목록의 끝에 원소 하나를 더한다(위의 표기 절). 함수 선언 `fn push`는 `min`처럼 허용된다.
- **내장 함수** `min(a, b)` · `max(a, b)` — `i32` 둘이나 `f64` 둘(위의 표기 절). NaN을 돌려주므로 C의 `fmin`과 **다르다**(DP-AD6).
  위의 넷과 달리 동명 함수를 선언할 수 있고, 그러면 그 함수가 이긴다(DP-AD4). `-0.0`과 `0.0`은 같으므로 첫째가 나온다
- **명시적 변환** `e as f64` / `e as i32`. 단항보다 **느슨하게**, `*`·`/`보다 **강하게** 결합한다
  (Rust·C#·Kotlin과 같다) — `-x as f64`는 `(-x) as f64`이고, 옛 의미는 `-(x as f64)`로 쓴다.
  암시적 혼합은 여전히 금지(DP-I2).
  `f64 as i32`는 **0 방향 절단 + 포화, NaN→0**(측정된 언어 규칙 — 대상 언어의 캐스트에 위임하지 않는다).
  **`!` 본문에서는** NaN이거나 절단 뒤 i32 밖이면 **`-3`**이다 — `2147483647.9`는 `i32::MAX`,
  `2147483648.0`·무한은 `-3`(측정)

아직 아님 — **⏳ 미구현** (위 "포함" 목록 중). **언어 표면의 공백은 전부 이 블록에 있다**:

- 문자열의 **순서 비교**, **일반 `f64` 포맷**, 그리고 **지역 변수**
  (**고정 소수 포맷은 있다** — `fixed(x, places)`, 2026-09-15. 공백은 **일반** `f64 as string`
  쪽이고, 그 구분은 `byte_len`이 들어온 뒤에도 `s.len`이 거부되는 것과 같은 종류다:
  정밀도를 정하지 않는 변환은 `0.1+0.2`를 `"0.30000000000000004"`로 낼지를 매번 묻게 되므로
  DP-M1이 미뤘다)
  (**길이·부분문자열·스팬 비교는 있다** — `byte_len(s)` · `byte_slice(s, from, to)` ·
  `byte_slice(...) == "…"`, 전부 **바이트**다.
  배열의 `len(xs)`는 **원소 개수**이고 Q12의 `ml_needed`는 **NUL 포함**이라 서로 다른 수다 —
  `slices/SPEC-string-length.md` §2.1)
  (구현된 것: 입력 파라미터 · `==`/`!=` · `-> string!` 반환 · 내부 `fn`의 `-> string` · **연결** · **`i32 as string`** ·
  **`byte_slice`**. 연결과 부분문자열은 `return` 자리에만 놓을 수 있고 이름을 붙일 수 없다)
- **비ASCII 리터럴을 비교하는 것** — `c == "승인"`은 거부된다. **반환은 된다**
  (`return "승인"`, 2026-09-14). 이유는 인코딩이다: 모듈은 소스의 UTF-8 바이트를 들고 있고,
  호스트가 같은 글자를 ANSI 코드 페이지로 보내면 **바이트가 다르다** — 비교는 status 0에 `false`가
  된다(`slices/SPEC-non-ascii-literals.md` DP-U1). 내보내는 쪽은 단방향 계약이라 안전하고,
  생성 바인딩이 **UTF-8임을 한 줄로 말한다**
- **범위 문법 `a..b`를 `for`의 머리와 배열의 일부 `xs[a..b]` 밖에서 쓰는 것** — 부분문자열은 **내장 함수**로 쓴다
  (`byte_slice(s, 0, 3)`), `s[0..3]`은 거부된다
- **스팬 대 스팬 비교** — `byte_slice(a,0,1) == byte_slice(b,0,1)`은 거부된다.
  **스팬 대 빌린 문자열은 된다**(`byte_slice(c,0,2) == "AB"`, 2026-09-13). 다만 스팬은 범위 밖일
  수 있으므로 **그 함수는 `!`가 된다** — 배열 인덱싱과 같은 규칙이다
  (`slices/SPEC-string-slice-compare.md` DP-C2·DP-C5)
- struct/record, null 안전 또는 option
- **`enum`·타입 있는 상수 집합** — 오늘은 이름 붙은 i32 리터럴(`const`·`export const`)뿐이다. 새 타입 · ABI 매핑 ·
  완전성 검사를 여는 일이라 `slices/SPEC-constants.md` §0.3·§5가 남겼다
- `continue`, **원소 반복 `for v in xs`** · `..=` · 걸음, 비트 연산자
- **호스트 함수 import**(현재는 모듈 export 단방향), 재귀
- 다른 정수 폭 **`i64`**, **수학 내장 함수**(`pow`·`exp`·`ln`·`sqrt`·`abs`),
  **배열 리터럴** `[1, 2, 3]` — 셋 다 우회는 된다(곱셈 루프 · `max(x, 0 - x)` · `[값; 길이]`와
  원소마다의 대입이나 `push`). 수학 함수는 키워드가 아니라 **아직 없는 내장 시그니처**다
- 복합 대입(`+= -= *=`) — `=`만 구현됨
- `f64` 나머지(`%`는 i32 전용 — SPEC-i32-division DP-D4), `bool` 변환

## 내부 의미 모델 (Delphi 방식의 의미)

“내부가 Delphi” = Delphi 컴파일러를 반드시 쓴다는 뜻이 아니다.

의미적으로 닮을 점:

- 강한 정적 타입
- 값 타입과 참조 타입 구분 가능성
- 숨은 동적 프로토타입 없음
- 컴파일 시점에 대부분의 계약 확정
- 호스트 호출은 명시적 import

닮지 않아도 되는 점:

- VCL
- unit/uses 그대로
- 문자열 내부 표현을 Delphi `UnicodeString`에 고정 (ABI에서 결정)

## 타입과 AI — ⏳ 계획, 미구현

> 아래는 **아직 만들지 않은 것**이다. 호스트 함수 import도, 인터페이스 파일도 존재하지 않는다
> (ROADMAP Phase 2). 현재 컴파일되는 것은 `docs/LANGUAGE.md`의 "현재 구현된 표면"뿐이다.

호스트 API를 기계가 읽는 인터페이스 파일로 공개하려 한다.  
예: `host.mls.d` / `host.abi.json` 같은 계약 파일.  
그러면 AI와 컴파일러가 같은 계약을 보게 된다.

## 예시 (세부 문법은 여전히 미확정 — 확장자·이름은 가칭)

아래는 **오늘 실제로 컴파일된다**(`mlc build`, 오라클 로드·호출로 E2 검증):

```text
export fn discount(price: f64, vip: bool) -> f64 {
  let rate = 0.9
  if vip { return price * rate }
  return price
}

error DIV_BY_ZERO = 1                       // i32 양수 도메인 에러

export fn safe_div(a: f64, b: f64) -> f64! {   // `!` = 실패 가능
  if b == 0.0 { fail DIV_BY_ZERO }
  return a / b
}
```

내부에서는 동일 시그니처의 네이티브 함수로 내려가고, 호스트는 C ABI로 호출한다.
실패 가능 함수는 D17대로 `int32_t mlx_safe_div(double a, double b, double* out_value)`로 내려간다
(성공=0 + out 기록, 실패=양수 코드 + out 미변경).
