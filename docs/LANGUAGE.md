# LANGUAGE

`.mls`로 모듈을 쓰는 사람을 위한 문서다. **예제와 규칙은 모두 오늘의 컴파일러를 말한다. 없는 것의 목록은 맨 끝 절에 있다.** 어느 쪽에도 없는 표기가 궁금하면 컴파일해 본다.
코드 블록과 값의 표는 `hosts/rust-oracle/tests/language_reference.rs`가 그대로 읽어 컴파일하고 호출한다.
설계의 까닭과 앞으로의 방향은 `LANGUAGE_DESIGN.md`에, 호스트에서 부르는 법은 `HOST_ABI.md`에 있다.

| 절 | 있는 것 |
|---|---|
| [모듈 하나](#모듈-하나) | 전체 모양, `!`가 필요한 때, 실패의 번호 |
| [표기](#표기) | 문장, 주석, 타입, 이름, 우선순위 |
| [함수와 상수](#함수와-상수) | `fail`과 `try`, 검사 함수, 여러 결과, `out`, `const` |
| [갈래와 반복](#갈래와-반복) | `if`, `min`과 `max`, `for`, `while`, `break` |
| [수](#수) | 나눗셈, 넘침, 변환, 반올림, 값의 표 |
| [문자열](#문자열) | 비교, 자르기, 잇기, 수를 글자로, 문자열 함수 |
| [배열과 목록](#배열과-목록) | 읽기, 만들기, 돌려주기, `push`, 일부, 순서 |

## 모듈 하나

```mls
error DIV_BY_ZERO = 1

const MEMBER_RATE = 0.9

fn reduced(price: f64, rate: f64) -> f64 { return price * rate }

export fn discount(price: f64, vip: bool) -> f64 {
  if vip { return reduced(price, MEMBER_RATE) }
  return price
}

export fn safe_div(a: f64, b: f64) -> f64! {   // `!` = 실패할 수 있다
  if b == 0.0 { fail DIV_BY_ZERO }
  return a / b
}
```

- **`export fn`은 호스트가 부르는 함수이고, `fn`은 모듈 안에서만 부르는 내부 함수다.** 파일 하나가 모듈 하나이고, 파일의 이름이 모듈의 이름이다(`pricing.mls`는 `pricing`). 그 이름은 C · Rust · Pascal의 예약어일 수 없다: `label` · `unit` · `string` · `double`은 거부된다.
- 타입은 `i32` · `f64` · `bool` · `string`과 배열 `[i32]` · `[f64]` · `[bool]`이다.
- **`!`는 값 대신 실패로 끝날 수 있다는 표시다.** 함수 안에 아래의 것이 하나라도 있으면 붙인다. 없는데 필요하면 컴파일러가 알려 준다.
  - `fail`, `try`
  - 배열 읽기 `xs[i]`, 목록을 만들거나 복사하거나 늘리는 것, 배열을 돌려주는 것
  - `byte_slice` · `fixed` · `grouped`, 그리고 `export fn`이 문자열을 돌려주는 것
- 컴파일러는 그런 표기가 있는지만 본다. 길이를 먼저 재어 `byte_slice`가 실패할 수 없게 했어도 `!`를 붙인다.
- **`i32` 계산이 넘치거나 `x as i32`가 들지 않을 수 있을 때도 붙인다.** 이것은 컴파일러가 알려 주지 않는다. `!`가 없는 함수를 호스트가 부르면 **조용히** 틀린 수가 나간다([`i32`가 넘칠 때](#i32가-넘칠-때)).

실패하면 호스트는 번호를 받고 값은 받지 않는다:

| 번호 | 언제 |
|---|---|
| 양수 | 모듈이 `error`로 선언하고 `fail`한 것 |
| `-1` | 호스트가 준 버퍼가 작다. 모듈을 쓸 때는 신경 쓰지 않는다 |
| `-2` | 배열이나 문자열의 범위를 벗어났다: `xs[i]`, `xs[a..b]`, `byte_slice`의 끝. 길이가 다른 배열을 받은 `positions_desc` · `positions_asc`, `fixed` · `grouped`가 적을 수 없는 수도 여기다 |
| `-3` | 수가 `i32`에 들지 않는다. 이어 붙인 문자열이 2GB를 넘은 때도 여기다 |
| `-4` | 목록을 만들거나 늘릴 메모리가 없다 |

## 표기

- **문장 사이에 구분자가 없다.** `;`은 없고 줄바꿈은 문장을 끝내지 않는다. 식은 여러 줄에 걸쳐 써도 되고, 연산자로 시작하는 줄은
  앞 줄의 식에 이어진다 — `let a = n` 다음 줄이 `-1`이면 `a`는 `n - 1`이다.
- **주석은 `//`부터 줄 끝까지뿐이다**(`/* */` 없음). `if`·`while`의 조건과 `for`의 범위에는 괄호가 필요 없고 본문의 중괄호는 필요하다.
- **타입은 파라미터와 반환에만 적는다.** `let x = 1`과 `const N = 8`의 타입은 값에서 정해지고 `let x: i32 = 1`은 거부된다.
  소수점이 없는 숫자는 `i32`, 있는 숫자는 `f64`다. 지수 표기(`2e-13`)는 없다. 둘은 섞이지 않으므로 `f64`에는 `x * 2.0`이라고 쓴다.
- **`let x = 1`은 바꿀 수 없고 `let mut x = 1`은 `x = 2`로 바꾼다.** 파라미터는 바꿀 수 없다. 대입은 문장이지 식이 아니다(`a = b = c`는 없다).
- **우선순위**, 약한 것부터: `||` · `&&` · 비교 · `+ -` · `* / %` · `as` · 단항 `- !`. 그래서 `"no." + n as string`은 괄호가 필요 없고
  `(n / 10) as string`은 필요하다.
- **비교**는 `== != < <= > >=`이고 결과는 `bool`이다. 크기 비교는 `i32`끼리, `f64`끼리만 한다. `bool`과 문자열은 `==` · `!=`만 된다. `0 < x < 5`는 `0 < x && x < 5`로 쓴다.
- **왼쪽부터 계산한다.** `a OP b`는 `a`와 `b`를 모두 계산한다. `&&`와 `||`만 왼쪽에서 답이 나면 오른쪽을 계산하지 않는다: `i < len(xs) && xs[i] > 0`은 범위를 벗어나지 않는다.
- **이름은 가릴 수 없다** — 안쪽 블록에서도 바깥 이름을 다시 `let`할 수 없다. 반복문 본문의 `let`은 돌 때마다 새로 정해지고, 블록이 끝나면 그 이름을 다시 쓸 수 있다. 함수와 `error`는 쓰는 자리보다 뒤에 선언해도 된다.

**쓸 수 없는 이름.** 걸리면 컴파일러가 그 이름을 말하므로 외울 필요는 없다:

- 키워드: `export fn let mut if else while return fail try error out as true false`. `for` · `in` · `break` · `const`도 변수의 이름이 될 수 없다.
- **`export fn`의 파라미터 이름에는 Pascal의 예약어도 못 쓴다.** 자주 걸리는 것은 `to` · `until` · `at` · `type` · `unit`이다. `until_day`처럼 바꾸면 된다.
  호스트는 인자를 이름이 아니라 순서로 넘기므로 부르는 쪽은 달라지지 않는다. 내부 `fn`과 지역 변수에는 쓸 수 있다(`type`만은 Rust의 예약어이기도 해서 거기서도 거부된다).
- 모든 파라미터와 지역 변수: C와 Rust의 예약어(`double`, `match`), `ml_` · `mlx_` · `__`로 시작하는 이름, `Ok` · `Err` · `Some` · `None` · `ML_INTEGRAL`(대소문자까지 같을 때만). `_x`는 된다. 함수 이름에는 이 제한이 없다.
- 배열 파라미터 `xs`가 있으면 `xs_len`: 컴파일러가 길이에 붙이는 이름이다.
- 함수 이름 `floor` · `ceil` · `round` · `trunc` · `len` · `byte_len` · `byte_slice` · `fixed` · `grouped`: 내장 함수다. 변수 이름으로는 된다(`let len = 3`).
  `min` · `max` · `push` · `positions_desc` · `positions_asc`는 선언할 수 있고, 그러면 그 모듈에서는 **그 함수가 불린다**.

## 함수와 상수

- **값을 돌려주는 함수는 모든 경로가 `return`이나 `fail`로 끝나야 한다.** 본문이 `fail`로 끝나도 된다. 결과가 없는 검사 함수와 `result n`을 쓰는 함수만은 본문의 끝이 곧 성공이다.
- **`error NAME = N`의 번호는 양수이고, 번호도 이름도 서로 달라야 한다**(이름은 대소문자만 다른 것도 같은 것으로 본다). 선언한 것은 모듈의 어느 함수에서나 `fail`한다.
- **실패할 수 있는 함수는 `try`로 부른다**: `let x = try f(a)` · `x = try f(a)` · `return try f(a)`. 불린 함수가 실패하면 부른 함수도 그 자리에서 **같은 번호로** 끝나므로 부른 함수에도 `!`가 있어야 한다.
  `!`가 없는 함수에는 `try`를 붙이지 않는다.
- **먼저 만난 실패 하나가 함수를 끝낸다.** 반복 안에서 원소마다 `try`를 부르면 앞 원소의 넘침(`-3`)이 뒤 원소의 `fail`보다 먼저 나간다. 잘못된 원소가 있으면 언제나 그 이름으로 거부해야 하는 목록은 [먼저 모두 검사한다](#목록을-모두-검사하고-계산하기).
- **호출이 그대로 한 문장이 되는 것은 결과가 없는 함수뿐이다**: `try check(a)`. 결과가 있으면 받아서 쓰거나(`let fee = try price(a)`) 바로 돌려준다(`return try price(a)`).
  조건이나 배열 원소, 더 큰 식에는 바로 쓰지 못한다: `if try price(a) > 0`, `xs[i] = try price(a)`, `1 + try price(a)`는 거부된다. 먼저 `let`으로 받는다. 예외는 `return`에서 `+`로 잇는 [문자열 함수](#문자열)의 호출 하나다.
- `export`도 모듈 안에서 부를 수 있다. 규칙 하나를 호스트에도 주고 안에서도 쓰려고 함수를 둘로 나누지 않아도 된다.
- **재귀는 없다.** 자기를 부르거나 서로를 부르면 거부된다. 반복문으로 쓴다.

**검사만 하는 내부 함수는 결과를 적지 않는다.** `!`를 매개변수 바로 뒤에 붙이고, 부를 때는 `try`로 한 줄을 쓴다:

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
- 검사가 실패하면 `try`를 적은 함수도 그 자리에서 같은 코드로 끝나고, 다음 줄은 돌지 않는다.
- **받을 값이 없다.** `let ok = try check_qty(qty)`와 `if try check_qty(qty)`는 거부된다. 참과 거짓을 가려야 하면 `-> bool`인 함수를 쓴다.
- `!`는 빠뜨릴 수 없고, `export fn`은 결과가 있어야 한다. 검사만 하는 `export`는 `-> bool!`이고 `return true`로 끝난다.

**내부 함수는 결과를 여럿 돌려줄 수 있다.** 여러 `export`가 같은 계산을 쓰면 한 번만 적는다:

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

- 결과는 둘 이상이고 타입은 `i32` · `f64` · `bool`과 그 배열이며 섞어도 된다(목록이 든 예제는 [아래](#목록을-다른-결과와-함께)). 문자열은 혼자 돌려준다. 이름은 모두 적어야 하고 변수를 만들지 않는다.
- `let (…)`에는 결과의 수만큼 적고, 쓰지 않는 자리에는 `_`를 적는다(여러 번 적어도 된다). 받은 이름은 바꿀 수 없다. 바꾸려면 `let mut x = goods`로 새로 만든다.
  `let (mut a, b)`와 `(a, b) = …`는 없다.
- 부르는 자리는 `let (…) = [try] f(…)`와, 결과의 수와 타입이 같은 함수의 `return [try] f(…)`뿐이다. 식이나 인자에는 쓸 수 없다.
- **다른 자리의 결과 이름을 적으면 거부된다.** `let (ship, goods) = try priced(…)`와 `return (ship, goods)`가 그렇다. 어느 결과의 이름도 아닌
  이름은 검사하지 않으므로 `let (fee, won) = …`가 뒤바뀐 것은 컴파일러가 모른다. 결과의 이름을 그대로 쓰면 그 실수를 잡아 준다.
- **결과 하나가 넘치면 전체가 `-3`이다** — `!` 함수에서 부르면 `_`로 버린 결과가 넘쳐도 그렇다. 합계 둘을 한 함수로 합치면, 하나만 쓰던 `export`도
  다른 하나의 넘침으로 실패한다. 목록도 같다: 상태의 목록과 합계를 한 함수가 돌려주면, 목록만 받는 `export`도 합계가 넘칠 때 실패한다.
  **그래서 넘칠 수 있는 합계는 `f64`(목록이면 `[f64]`)로 모아 돌려주고, 그것을 답하는 `export`에서만 원소마다 `as i32`로 바꾼다.** 그러면 합계가 넘쳐도 다른 결과만 받는 `export`는 답한다. 따로 계산해도 된다.

**`out`은 `export fn`이 호스트에게 값을 더 주는 길이다**(위의 `order_parts`). `export fn`은 결과를 여럿 적지 못하고 `out`을 쓴다.

- `out`은 `export fn`의 `i32` · `f64` · `bool` 파라미터에만 붙고, `-> T`와도 `-> T!`와도 쓸 수 있다.
- **대입만 하고 읽지 못한다.** 성공으로 끝나는 모든 경로에서 대입해야 하고, `fail` 앞에서는 하지 않아도 된다.
- **`out`이 있는 `export`를 안에서 부를 때는 여러 결과처럼 받는다**: 첫 자리가 반환값, 그 뒤가 적힌 순서의 `out`이고, 인자에는 `out`을 적지 않는다. 문자열이나 배열을 돌려주면서 `out`이 있는 함수는 호스트만 부른다.

**상수는 이름 붙은 리터럴이다.** `const NAME = 값`은 모듈 안에서만 쓰고 `i32` · `f64` · `bool`이다. `export const NAME = 값`은 `i32`만 되고 호스트의 헤더에도 나간다.

- 함수 밖에 선언하고, 값은 리터럴 하나다. 앞의 `-`는 되고, 식이나 다른 상수는 안 된다. 대입할 수 없다.
- 이름은 상수와 `error`를 통틀어 하나뿐이어야 하고(대소문자만 다른 것도 같은 것으로 본다), 파라미터나 지역 변수가 상수와 같은 이름을 쓸 수 없다.
- 리터럴에 거는 컴파일 시점의 검사(`/ 0`, 음수 인덱스)가 상수에도 걸린다.
- `export const`를 바꾸면 모듈의 지문이 바뀌므로 호스트를 새 헤더로 다시 빌드한다. `const`는 바꿔도 그렇지 않다.

## 갈래와 반복

**갈래는 `if` · `else if` · `else`로 나누고, 값 하나를 고를 때는 `if`가 그대로 값이 된다. 둘 중 작은 것과 큰 것은 `min`과 `max`다:**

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
- **`min(a, b)`와 `max(a, b)`**는 `i32` 둘이나 `f64` 둘을 받는다. 둘 다 왼쪽부터 계산하고, 같으면 첫째를 준다. `f64`에서 하나라도 NaN이면 NaN이다. 셋이면 `min(min(a, b), c)`로 쓴다.
- 문장의 첫 단어가 `if`면 문장이다. `c ? a : b`와 `elif`는 없다.

**`for i in a..b { … }`는 `i`를 `a`부터 1씩 올리며 돈다. `b`는 들어가지 않는다**(`0..3`은 0, 1, 2). `b`까지 넣으려면 `a..b + 1`이고 `..=`는 없다.

- `a`와 `b`는 `i32` 식이고, 들어가기 전에 `a`, `b` 순서로 한 번만 계산한다. 본문이 바꿔도 횟수는 그대로다. `i`는 본문 안에서만 보이고 대입할 수 없다.
- 배열은 번호로 돈다: `for i in 0..len(xs)`와 `xs[i]`. `for v in xs`는 없다.
- **거꾸로 세지 않는다.** `a >= b`면 0번 돈다. 거꾸로인 것이 쓸 때부터 보이면(`5..2`, 시작이 변수인데 끝이 0 이하의 상수인 `n..0`) 컴파일 에러다.
- 경계 식은 넘칠 수 있다: `n`이 i32의 최댓값이면 `1..n + 1`은 `!` 함수에서 `-3`이고, `!`가 없는 함수에서는 **조용히 0번 돈다**.

**`while cond { … }`는 조건이 참인 동안 돈다.** 거꾸로 세기와 횟수를 미리 모르는 반복에 쓴다. 조건을 바꾸는 줄을 빠뜨리면 돌아오지 않는다.

**`break`는 반복을 도중에 끝낸다.** 돌아 봐야 끝을 아는 반복은 `while true`로 쓰고 끝나는 자리에 `break`를 둔다:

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

## 수

| 식 | 타입 | 값 | 무엇을 보여 주나 |
|---|---|---|---|
| `-7 / 2` | `i32` | `-3` | 정수 `/`는 0 쪽으로 자른다 |
| `-7 % 2` | `i32` | `-1` | `%`의 부호는 왼쪽 피연산자를 따른다 |
| `2 + 3 * 4` | `i32` | `14` | `*`가 `+`보다 강하다 |
| `100 / 10 * 3` | `i32` | `30` | 세기가 같으면 왼쪽부터 묶는다 |
| `-3 as f64 as i32 * 2` | `i32` | `-6` | 단항, `as`, `*`의 순서 |
| `-2.9 as i32` | `i32` | `-2` | `as i32`는 0 쪽으로 자른다 |
| `round(2.5) as i32` | `i32` | `3` | 반올림해서 정수로 |
| `round(-2.5)` | `f64` | `-3` | 반은 0에서 먼 쪽으로 간다 |
| `7 as f64 / 2.0` | `f64` | `3.5` | 소수로 나누려면 먼저 `as f64` |
| `1.0 / 0.0` | `f64` | `inf` | `f64`의 `/`는 0으로도 나눈다 |
| `0.0 / 0.0` | `f64` | `NaN` | 이것도 실패가 아니다 |
| `floor(-1.0 / 0.0)` | `f64` | `-inf` | 반올림 함수는 무한을 고치지 않는다 |
| `"no." + 7 as string` | `string` | `no.7` | `as`가 `+`보다 강하다 |
| `(77 / 10) as string` | `string` | `7` | 나눈 값을 글자로 바꾸려면 괄호 |
| `fixed(1234.05, 2)` | `string` | `1234.05` | 소수 자릿수를 정해 적는다 |
| `grouped(-1234567 as f64, 0)` | `string` | `-1,234,567` | 천 단위 구분. 정수는 `as f64`와 자리수 `0` |
| `grouped(-0.5, 2)` | `string` | `-0.50` | 0에 가까운 음수도 부호를 지킨다 |
| `fixed(-0.004, 2)` | `string` | `0.00` | 반올림해서 0이면 부호가 없다 |
| `byte_slice("abcdef", 1, 3)` | `string` | `bc` | `to`는 들어가지 않는다 |
| `byte_slice("abcdef", 3, 3)` | `string` | `` | 빈 구간은 성공이다 |

**변환과 반올림**

- `i32`와 `f64`는 저절로 섞이지 않는다. `n as f64`, `x as i32`로 바꾼다. `-x as f64`는 `(-x) as f64`다.
- **`x as i32`는 0 쪽으로 자른다.** 자른 수가 `i32`에 들지 않거나 NaN이면 `!` 함수에서 `-3`이다(`2147483647.9`는 든다). `!`가 없는 함수에서는 감기지 않고 가장 가까운 끝 값이 되며(`(1.0 / 0.0) as i32`는 `2147483647`), NaN은 `0`이 된다. 그럴듯한 수라서 호스트는 알아채지 못한다.
- `floor` · `ceil` · `round` · `trunc`는 `f64`를 받아 `f64`를 준다. 모두 C의 같은 이름과 같다.

**나눗셈**

- **`i32`를 0으로 나누면 실패가 아니라 `0`이다**(`x / y`도 `x % y`도). 0이면 안 되는 자리는 먼저 `fail`로 막는다. 0을 그대로 적은 `x / 0`은 컴파일 에러다.
- **`f64`는 표처럼 `inf`나 `NaN`이 되어 그대로 호스트로 간다.** 막으려면 나누기 전에 `if b == 0.0 { fail … }`를 쓰거나, 계산한 뒤 `if raw != raw { fail … }`로 NaN을 가린다. NaN은 자기와도 같지 않다.
- `%`는 `i32`만 된다.

### `i32`가 넘칠 때

`i32`는 -2147483648부터 2147483647까지다(`-2147483648`을 리터럴로 적을 수는 없다). **`!` 함수에서 한 식의 중간값은 이 범위를 넘어도 64비트까지는 정확하고, 그 값을 담거나 넘기는 자리에서는 들어야 한다. 들지 않으면 `-3`이다.** 그래서 이렇게 쓴다:

| 하려는 것 | 쓰는 법 | 그러지 않으면 |
|---|---|---|
| 곱한 뒤 나누기 | 한 식으로 쓴다: `amount * rate / 1000` | 곱을 `let`에 먼저 담으면 답이 들어도 거기서 `-3`이다 |
| 넘칠 수 있는 값을 견주기 | 담지 않고 비교 안에 쓴다: `if now + now * rate / 100 >= goal` | `let next = …`로 담고 견주면 넘친 때에 `-3`이다 |
| 도중에 넘칠 수 있는 합계 | `f64`로 모은다: `sum = sum + xs[i] as f64`. 마지막에 `sum as i32` | `total = total + x`를 `i32`로 하면 돌 때마다 `total`이 들어야 한다 |
| 넘칠 수 있는 중간값에 이름 붙이기 | `f64`에 담는다: `let all = a as f64 * b as f64` | `i32`로 담으면 거기서 `-3`이다 |

- `f64`는 9007199254740992(2^53)까지의 정수를 정확히 담는다. `f64`의 `/`는 나머지를 버리지 않으므로 `trunc(a / b)`로 쓴다.
- **`!`가 없는 함수를 호스트가 부르면 넘친 값이 조용히 감긴다**: `2000000000 + 2000000000`이 `-294967296`이 된다. 앞에 붙는 `-`도 같다. 넘칠 수 있으면 `!`를 붙인다.

위의 표로 모자랄 때 보는 자세한 규칙:

- **들어야 하는 자리**: `let` · 대입(원소와 `out`도) · `return` · 인자 · `push`하는 값 · 인덱스 · `as f64`.
- **정확히 계산되는 한 식**: `+ - * / %` · `min` · `max` · 앞의 `-` · 값 `if`로 이은 것이다. 비교의 양쪽도 이런 식이면 정확하다. 그 안에 변수 · 상수 · `len` · 배열 읽기(인덱스도 이런 식일 때) · `!`가 없고 반복문도 문자열 파라미터도 없는 함수의 호출이 든다. 그 밖의 호출이 낀 연산은 그 자리에서 들어야 한다.
  조건에 반복문이 있는 함수나 문자열을 받는 함수의 호출, `byte_len` · `byte_slice`, 문자열 변수끼리의 비교가 든 값 `if`는 여기 들지 않고 갈래마다 따로 계산한다. 64비트마저 넘는 식은 `-3`이다. 리터럴만으로 넘치는 식(`2147483647 + 1`)도 컴파일 에러가 아니라 `-3`이다.
- **`!`가 없는 함수도(`export`여도) `!` 함수가 부르면 `!` 함수처럼 계산한다.** `fn share(a: i32, b: i32) -> i32 { return a * b / 1000 }`에 `100000, 100000`을 주면 `!` 함수에서는 `10000000`, `!`가 없는 함수에서는 `1410065`다.
  헬퍼의 `return`도 들어야 하는 자리다: `fn sq(x: i32) -> i32 { return x * x }`는 `!` 함수가 `sq(46341) / 46341`로 불러도 `-3`이다.
- 배열 읽기가 든 식에서 앞의 계산이 넘치고 뒤의 인덱스도 벗어나면 앞의 것이 이긴다: `a * b + xs[5]`는 `-3`이다.

## 문자열

- **문자열은 파라미터로 받고 `return`으로 돌려준다.** 지역 변수에 담거나 `out`으로 줄 수 없다. 배열의 원소도 아니다.
- **리터럴은 `"KR"`이다.** 이스케이프가 없어서 `\`와 `"`를 넣을 수 없다. 한글 같은 비ASCII 리터럴은 돌려줄 수 있고(`return "승인"`) 비교할 수 없다. 호스트가 같은 글자를 다른 바이트로 보내면 조용히 `false`가 되기 때문이다.
- **`==`와 `!=`는 바이트가 같은지 본다.** 대소문자를 가린다. 크기 비교는 없다.
- **`byte_len(s)`는 글자 수가 아니라 바이트 수다**(`i32`). UTF-8 한글 두 글자는 6이다.
- **`byte_slice(s, from, to)`의 `to`는 길이가 아니라 끝 위치이고 그 자리는 들어가지 않는다.** `0 <= from <= to <= byte_len(s)`가
  아니면 `-2`이고, 리터럴로 쓴 `from`이 음수거나 `to`보다 크면 컴파일 에러다. `s` 자리에는 문자열 리터럴도 쓸 수 있고,
  만들어 낸 문자열(`n as string`, `a + b`)은 쓸 수 없다.
- **`byte_slice(…)`는 두 자리에 쓴다**: 문자열을 돌려주는 `return`(홀로, 또는 `+`의 조각으로), 그리고 리터럴이나 문자열 파라미터와의 비교(`byte_slice(code, 0, 2) == "KR"`). 비교한 결과는 보통의 `bool`이라 `let`이나 `&&`에도 쓴다. `byte_slice`끼리는 비교할 수 없다. 바이트로 자르므로 한글의 가운데가 잘릴 수 있다.

**문자열 만들기.** `n as string`, `+`, `fixed`, `grouped`로 만든 문자열이 서는 자리는 문자열을 돌려주는 함수의 `return`뿐이다:

- `+`의 양쪽은 모두 문자열이어야 한다. 정수는 `n as string`으로 바꾼다. `f64`와 `bool`에는 `as string`이 없다.
- **`fixed(x, places)`는 `f64`를 소수 `places`자리로 적는다.** 반올림은 `round`와 같고, 모자라는 자리는 0으로 채우며, `-0`은 만들지 않는다. `places`는 0부터 9까지이고 0이면 점이 없다.
- **`grouped(x, places)`는 `fixed`의 정수부에 세 자리마다 `,`를 넣는다**: `1,234,567` · `1,005.50`. 정수는 `grouped(n as f64, 0)`이다. 반올림한 뒤에 묶으므로 `grouped(999.5, 0)`은 `1,000`이다.
- 두 함수는 NaN, 무한, 64비트 정수로 적을 수 없는 수, 벗어난 `places`에서 `-2`다(리터럴로 쓴 `places`는 컴파일 에러다). 자리를 나누어 손으로 붙이면 `1005`가 `1,5`가 되니 이것들을 쓴다.
- **문자열 `+` 사슬에는 한도가 있지만 세어 가며 쓰지 않아도 된다.** 넘으면 *"… levels deep"* 이라는 메시지로 거부되고, `(…) + (…)`처럼 괄호로 나눠 묶으면 된다.
  한도는 63칸이다: 이름이나 리터럴 조각이 1칸, `이름 as string` 조각이 2칸, 그 `return`을 감싼 `if` 한 겹이 1칸이다(`else if` 하나도 한 겹이다).
  함수를 부르는 조각도 1칸이고(내장이든 직접 만든 것이든, `try`가 있든 없든), 그 인자가 사슬 전체에서 한 번 더 든다: 이름이면 1칸, `n as f64`면 2칸이다.
  값 `if`로 고르는 조각은 2칸이고, 조건이 사슬 전체에서 한 번 더 든다: `n > 0`이면 1칸이다.

**내부 함수도 문자열을 돌려줄 수 있다.** 부른 자리에는 그 문자열이 이어 쓰인다. 같은 서식을 여러 문구가 쓰면 한 번만 적는다:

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
- **내부 함수의 `!`는 다른 함수와 같은 때에 붙인다**([모듈 하나](#모듈-하나)). `two`처럼 그런 것이 없으면 `-> string`이고, `export fn`은 언제나 `-> string!`이다.
  `!`가 없는 문자열 함수도 `i32`가 넘치면 `-3`이 되어 `export`까지 올라간다.
- **`out`이 없는 `export`도 같은 문법으로 부른다**(`try window(…)`).
- **불린 문자열 함수는 `export`가 불릴 때마다 두 번 돈다** — 길이를 재면서 한 번, 쓰면서 한 번. `export`의 본문은 한 번이다. 긴 반복문은 `export`의 본문이나
  숫자를 돌려주는 함수에 두고, 문자열 함수에는 그 값을 넘긴다.

## 배열과 목록

- **배열은 파라미터로 받는다**: `xs: [i32]`. 읽기만 하고, 고치려면 복사한 목록을 고친다(`let mut ys = xs`). 원소의 수는 `len(xs)`이고 번호는 0부터다.
- **`xs[i]`가 범위를 벗어나면 `-2`다.** 그래서 배열을 읽는 함수는 `!`여야 한다. 배열을 받기만 하거나 `len`만 재는 함수는 아니어도 된다.
- 배열끼리의 `==`는 없다. 원소를 하나씩 견준다.

**함수 안에서 쓸 목록은 `[값; 길이]`로 만든다.** 모든 원소가 그 값으로 시작하고, `let mut` 목록의 원소는 `xs[i] = v`로 고친다:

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
- **배열을 `=`로 받으면 복사다**: `let mut left = stock`. 그 뒤 하나를 고쳐도 다른 하나는 그대로다. 복사와 일부 `xs[a..b]`는 원소 수만큼 일하므로 반복문 안에서는 조심한다.
- 읽기 `xs[i]` · `len(xs)` · 배열 파라미터에 넘기기는 파라미터와 같다. 받은 함수는 읽기만 한다.
- `xs[i] = v`는 `i`를 계산하고, 범위를 보고, 그다음 `v`를 계산한다. **`v`에 `try`는 서지 못한다**: `let fee = try price(a)`로 받고 `xs[i] = fee`로 넣는다. `push(xs, v)`도 같다.
- **목록을 만들거나 복사하거나 늘리는 함수는 `!`여야 한다.** 메모리가 없으면 `-4`로 끝난다. 호스트가 준 수를 길이로 쓰면 먼저 `fail`로 막는다.
- 목록은 만든 블록이 끝날 때 사라진다(`return`한 것은 부른 쪽으로 간다). 반복문 안에서 만들면 바퀴마다 새것이다. 해제하는 문장은 없다.

**새 목록이 서는 자리는 정해져 있다.** `[값; 길이]`, 배열의 복사, 일부 `xs[a..b]`, `positions_desc(…)` · `positions_asc(…)`, 목록을 돌려주는 함수의 호출은 모두
`let xs =` · `let mut xs =` · `xs =`의 오른쪽 **전체**와 `return` 뒤에만 선다. 인자로 넘기거나 `len`을 재거나 원소를 읽으려면 먼저 이름을 붙인다.
[결과가 여럿인](#목록을-다른-결과와-함께) `return (…)`의 자리에도 서지만, 함수의 호출은 거기에 서지 못하므로 먼저 이름을 붙인다.

**목록은 `return xs`로 돌려주고, 내부 함수가 돌려준 것은 `try`로 받는다:**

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

- 돌려주는 함수에는 `!`가 있어야 한다. 받은 목록은 받은 함수의 것이고, `let mut`으로 받으면 고칠 수 있다. 배열 파라미터를 `return xs`로 돌려주면 복사한 것이 나간다.
- 이름을 붙이지 않고 바로 돌려줄 수도 있다: `return [0; 0]`은 빈 목록이다.
- 배열을 돌려주는 함수(`-> [T]!`)에서는 어떤 변수도 `result`라는 이름을 쓰지 못한다. `out`은 키워드라 어디서도 못 쓴다.
- 호스트에게는 배열을 한 번에 하나만 준다. 내부 함수는 여럿을, 다른 결과와 함께 돌려줄 수 있다([아래](#목록을-다른-결과와-함께)).

**길이를 끝에 가서야 아는 목록은 비워 두고 시작해 `push(xs, v)`로 하나씩 더한다:**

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
- 길이를 처음부터 알면 `[0; n]`을 만들어 `xs[i] = v`로 채우는 쪽이 빠르다.

**배열이나 목록의 일부는 `xs[from..to]`다.** `from`부터 `to` **앞까지**이고, 새 목록이다:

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

- 복사이므로 하나를 고쳐도 다른 하나는 그대로다. `xs = xs[1..len(xs)]`처럼 자기 일부를 받아도 된다.
- `from`, `to`의 순서로 계산한다. `0 <= from <= to <= len(xs)`가 아니면 `-2`이고, 있는 만큼만 주지 않는다. 비어 있는 일부(`xs[i..i]`)는 된다. 끝이 넘을 수 있으면 `min(k, len(xs))`로 막는다.
- **두 끝을 모두 적는다.** `xs[..k]` · `xs[k..]` · `xs[a..=b]`는 없다. `from`이 음수인 상수이거나 두 상수가 거꾸로면 컴파일되지 않는다.
- 일부에 한꺼번에 쓰는 `xs[a..b] = …`는 없다. 문자열은 `s[0..3]`이 아니라 `byte_slice(s, 0, 3)`이다.

**순서대로 늘어놓을 때는 `positions_desc(xs)`(큰 것부터)와 `positions_asc(xs)`(작은 것부터)를 쓴다.** 주는 것은 정렬된 값이 아니라 **위치**의 새 `[i32]` 목록이다:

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
- 적는 것은 `[i32]`나 `[f64]`인 파라미터 · 목록의 **이름**이고, 둘을 섞어도 된다. 받은 배열은 바뀌지 않는다. 길이가 서로 다르면 `-2`다. `try`는 붙이지 않는다.
- **계산한 값으로 늘어놓거나 방향이 섞이면 그 값의 목록을 먼저 만든다.** 급한 것(5가 가장 급하다)부터, 같으면 일찍 온 것부터는 `rank[i] = 5 - urgency[i]`로 채우고 `positions_asc(rank, arrived)`다. 분당 보수 같은 비율은 `rate[i] = pay[i] as f64 / minutes[i] as f64`로 채우고 `positions_desc(rate)`다. 분자와 분모가 0 이상(분모는 1 이상) 10,000,000 이하면 분수를 정확히 비교한 순서와 같다.
- `f64`의 NaN은 두 방향 모두 맨 뒤에 온다. `-0.0`과 `0.0`은 같다.
- `sort(xs)`처럼 목록 자체를 정렬하는 것은 없다.

### 목록을 모두 검사하고 계산하기

원소 하나를 답하는 함수를 반복해서 부를 때, 거부가 넘침보다 먼저여야 하면 **검사만 하는 반복을 앞에 둔다:**

```mls
error BAD_HOURS = 1

fn check_hours(hours: i32)! {
  if hours < 0 || hours > 24 { fail BAD_HOURS }
}

export fn pay(hours: i32, rate: i32) -> i32! {
  try check_hours(hours)
  return hours * rate * 3 / 2
}

export fn pays(hours: [i32], rate: i32) -> [i32]! {
  for i in 0..len(hours) { try check_hours(hours[i]) }
  let mut won = [0; len(hours)]
  for i in 0..len(hours) {
    let one = try pay(hours[i], rate)
    won[i] = one
  }
  return won
}
```

- 앞의 반복이 없으면 첫 원소의 보수가 넘치고 둘째 원소가 25시간일 때 호스트는 `BAD_HOURS`가 아니라 `-3`을 받는다.
- 거부가 여럿이고 먼저 적힌 것이 이겨야 하면 그 순서로 반복을 하나씩 둔다. 한 반복에서 둘을 보면 앞 원소의 둘째 거부가 뒤 원소의 첫째 거부를 이긴다.

### 목록을 다른 결과와 함께

한 반복문이 두 목록을 함께 알게 되면 둘 다 돌려주고 다시 계산하지 않는다:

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

- 결과에 배열이 하나라도 있으면 `!`가 있어야 한다.
- `return (…)`의 목록 자리에는 목록이나 배열 파라미터의 이름, `xs[from..to]`, `[값; 길이]`, `positions_desc(…)` · `positions_asc(…)`를 적는다: `return (vans[0..k], [0; 0], k)`. 왼쪽부터 계산하고 처음 실패한
  자리에서 나간다. 같은 목록을 두 번 적으면 서로 다른 목록 둘이 된다.
- 받은 목록도 받은 이름이라 바꿀 수 없다. 고치려면 복사한다: `let mut mine = vans`.
- **`export`마다 계산은 다시 돈다.** 호스트가 `van_of`와 `heaviest`를 부르면 `placed`는 두 번 돈다. 줄어드는 것은 소스다.

### 길이를 먼저 적는 `result n`

배열을 돌려주는 다른 방법이다. `result n`으로 길이를 적고 `result[i] = e`로 원소를 쓴다:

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

- **한 함수에서 `return xs`와 섞지 않는다.** 이런 본문에는 `return`이 없고, 본문의 끝이 곧 성공이다. 호스트에게는 같은 함수로 보인다.
- 호스트가 길이만 물어도 `return xs`인 함수는 끝까지 돌고, `result n`인 함수는 거기서 멈춘다. 길이를 일찍 알고 원소 계산이 길면 `result n`이 낫다. 아니면 `return xs`를 쓴다.
- `n`은 아무 `i32` 식이나 된다. 앞에 `let` · `fail` · `try` · 반복문을 둘 수 있다. 뒤에서도 입력 배열을 읽을 수 있지만 `fail`과 `try`는 거부된다. `n`이 음수면 빈 배열을 돌려주는 성공이다.
- `result n`은 함수의 맨 바깥에만 적는다. `if`나 반복문 안에서는 거부된다. `result`는 쓰기만 하고 읽지 못한다.
- `result[i] = e`는 `xs[i] = v`처럼 `i`의 범위를 먼저 보고 `e`를 계산한다.
- **쓰지 않은 원소는 조용히 0이다.** 컴파일러가 알려 주지 않으므로 갈래마다 원소를 썼는지 본다.

## 아직 아님

여기 있는 것은 컴파일되지 않는다. `compiler/tests/language_gaps.rs`가 하나씩 확인한다.

| 없는 것 | 대신 |
|---|---|
| struct, 레코드, option, null | 함수의 파라미터와 여러 결과, 같은 번호로 맞춘 배열 여럿 |
| `enum`과 타입 있는 상수 집합 | `const` · `export const`의 정수 |
| `i64`와 다른 정수 폭 | 한 식으로 쓰거나 `f64`에 담는다([수](#수)) |
| 문자열의 지역 변수 | 파라미터, 문자열을 돌려주는 함수 |
| 문자열의 순서 비교, 비ASCII 리터럴을 비교하는 것 | 정수 코드로 받는다 |
| 스팬 대 스팬 비교 `byte_slice(…) == byte_slice(…)` | 한쪽을 파라미터나 리터럴로 |
| 일반 `f64` 포맷 `x as string` | `fixed(x, places)` |
| 이스케이프 `\n` · `\"` | 없음 |
| 배열 리터럴 `[1, 2, 3]` | `[값; 길이]`와 대입, 또는 `push` |
| 문자열의 배열 `[string]`, 배열의 배열 | 배열 여럿 |
| 원소 반복 `for v in xs`, `..=`, 걸음 | `for i in 0..len(xs)` |
| 범위 문법 `a..b`를 `for`의 머리와 `xs[a..b]` 밖에서 쓰는 것 | 문자열은 `byte_slice` |
| `continue` | 나머지를 `if`로 감싼다 |
| 복합 대입 `+=` `-=` `*=` | `x = x + 1` |
| 비트 연산자 | 없음 |
| `f64`의 나머지 `%`, `bool` 변환 | `x - trunc(x / y) * y`, 값 `if` |
| 수학 내장 함수 `pow` · `exp` · `ln` · `sqrt` · `abs` | 곱셈 반복문, `max(x, 0 - x)` |
| 재귀 | 반복문 |
| 다른 모듈의 함수를 쓰는 것 | 필요한 모듈마다 적는다 |
| 호스트 함수 import | 호스트가 값을 미리 넘긴다 |
