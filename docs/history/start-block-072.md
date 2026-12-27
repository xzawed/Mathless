> ### 2026-12-27 기준 (3) — **`break`가 들어왔다 (§9-97)**
>
> 깃발을 `break`로 바꾼 다섯 벌이 90,000호출 모두 원본과 같고, 전에 컴파일되던 소스의 생성 코드는 바이트까지 같다. `continue`는 재고 넣지 않았다.
>
> **▶ 다음 세션 — 여기서 시작한다.** 순서대로(순서는 측정에서 나온 권고이고, SPEC은 사용자 확인이 먼저다):
>
> 1. **새 작성자 측정** — `LANGUAGE.md`만 보고 `break`를 스스로 고르는가, `continue`가 없어서 막히는가(§9-97.4). 앞의 슬라이스들과 같은 방법이다(§9-96). 이번에는 `split`이 아닌 업무를 섞는다: `break`가 필요한 자리가 지금까지 그 모듈에서만 나왔다.
> 2. **작은 항목**: `as`를 두 번 세는 한도(§9-85.4) · C# 호스트(Phase 4) · LSP(Phase 3, 큰 일).
>
> 측정 키트는 저장소 밖 `D:\Source\Mathless-lab\`에 있다(`kit-626` · `blind-24` · `big-5` · `multi-result` · `for-range` · `text-shapes` · `check-stmt` · `lists-else` · `ls4-authors` · `choose` · `fresh` · `break`, 그 머신 전용). 재현 절차와 함정은 각 README에 있다.
>
> ⚠ **전체 게이트가 코드와 무관하게 실패하는 환경이 있다**(6회 중 2회, §9-63.5 · 관리자 권한 Git Bash,
> `CONTRIBUTING.md`) — 실패를 보면 먼저 원인을 읽는다.
> 강한 신호는 CI 두 잡이다.
>
> **컴파일러 PR에서 `…_for_the_compiler_source_seed`가 빨개지면** 그 PR이 만든 결함이 아닐 수 있다 — `compiler/src`가 바뀌면
> 새 입력을 본다. 보고된 소스로 `main`에서 재현해 보고, 거기서도 나면 그 결함을 먼저 고친다(DP-X5, §9-81).
>
> 📌 **본문은 §9-97이다**(`docs/history/9-97.md`). 그 앞의 항목(`else`와 `min`/`max`의 새 작성자 측정)은
> 바이트 그대로 옮겼다 — 지금은 `docs/history/start-block-071.md`다.
