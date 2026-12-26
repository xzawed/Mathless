> ### 2026-12-26 기준 (12) — **목록 슬라이스가 끝났다: 새 작성자 다섯이 모두 `settle`을 목록으로 썼다 (§9-94)**
>
> 다섯 벌 모두 11개 연산을 다 썼고 `settle`은 2,000명에서도 맞는다. 남은 큰 비용은 64비트 정수가 없는 자리 하나인데, 이 과제 밖의 모듈에서는 나오지 않았다.
>
> **▶ 다음 세션 — 여기서 시작한다.** 순서대로(순서는 측정에서 나온 권고이고, SPEC은 사용자 확인이 먼저다):
>
> 1. **`slices/SPEC-else-min-max.md`를 그 §6대로 구현한다**(`else` 문 · 값 `if` · `min`/`max`). DP-AD1~AD8은 확인받았다. AD-1(`else` 문과 값 `if`)은 끝났고 다음은 AD-2(`min`/`max`)다.
> 2. **작은 항목**: `as`를 두 번 세는 한도(§9-85.4) · C# 호스트(Phase 4) · LSP(Phase 3, 큰 일).
>
> 측정 키트는 저장소 밖 `D:\Source\Mathless-lab\`에 있다(`kit-626` · `blind-24` · `big-5` · `multi-result` · `for-range` · `text-shapes` · `check-stmt` · `lists-else` · `ls4-authors`, 그 머신 전용). 재현 절차와 함정은 각 README에 있다.
>
> ⚠ **전체 게이트가 코드와 무관하게 실패하는 환경이 있다**(6회 중 2회, §9-63.5 · 관리자 권한 Git Bash,
> `CONTRIBUTING.md`) — 실패를 보면 먼저 원인을 읽는다.
> 강한 신호는 CI 두 잡이다.
>
> **컴파일러 PR에서 `…_for_the_compiler_source_seed`가 빨개지면** 그 PR이 만든 결함이 아닐 수 있다 — `compiler/src`가 바뀌면
> 새 입력을 본다. 보고된 소스로 `main`에서 재현해 보고, 거기서도 나면 그 결함을 먼저 고친다(DP-X5, §9-81).
>
> 📌 **본문은 §9-94다**(`docs/history/9-94.md`). 그 앞의 항목(중간 목록과 `else`의 측정)은
> 바이트 그대로 옮겼다 — 지금은 `docs/history/start-block-068.md`다.
