> ### 2026-12-27 기준 (2) — **새 작성자 다섯이 `else` · 값 `if` · `min`/`max`를 스스로 썼다 (§9-96)**
>
> 346,920호출에서 틀린 211개 중 새 문법 때문인 것은 0이다. Sonnet은 옛 모양을 남기지 않았고, Grok은 문서의 예제와 닮은 자리에서만 고르게 썼다.
>
> **▶ 다음 세션 — 여기서 시작한다.** 순서대로(순서는 측정에서 나온 권고이고, SPEC은 사용자 확인이 먼저다):
>
> 1. **`slices/SPEC-break.md`를 그 §6대로 구현한다**(BR-1, 한 PR). DP-BR1~BR5는 확인받았고 `continue`는 넣지 않는다.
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
> 📌 **본문은 §9-96이다**(`docs/history/9-96.md`). 그 앞의 항목(`else`와 `min`/`max`의 구현)은
> 바이트 그대로 옮겼다 — 지금은 `docs/history/start-block-070.md`다.
