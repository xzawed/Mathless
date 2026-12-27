> ### 2026-12-27 기준 (7) — **새 작성자 다섯이 `push`와 `xs[from..to]`를 스스로 썼다 (§9-101)**
>
> `LANGUAGE.md`만 본 작성자 다섯의 모듈 스무 개, 180,000호출이 모두 맞다. 미리 정한 기준이 둘 다 찼고 `SPEC-growing-lists`가 닫혔다.
>
> **▶ 다음 세션 — 여기서 시작한다.** 순서대로(순서는 측정에서 나온 권고이고, SPEC은 사용자 확인이 먼저다):
>
> 1. **LR-1: 목록과 다른 결과를 함께 돌려주기 구현** — `docs/slices/SPEC-lists-among-results.md` §6(확정, 구현 전). `return [0; 0]`도 함께 연다. 이어서 LR-2(새 작성자 측정). 센 수와 시제품 측정은 그 SPEC의 §0에 있다. §6의 함정부터 읽는다.
> 2. **작은 항목**: `as`를 두 번 세는 한도(§9-85.4) · C# 호스트(Phase 4) · LSP(Phase 3, 큰 일).
>
> 측정 키트는 저장소 밖 `D:\Source\Mathless-lab\`에 있다(`kit-626` · `blind-24` · `big-5` · `multi-result` · `for-range` · `text-shapes` · `check-stmt` · `lists-else` · `ls4-authors` · `choose` · `fresh` · `break` · `stop` · `prefix` · `grow` · `two-lists`, 그 머신 전용). 재현 절차와 함정은 각 README에 있다.
>
> ⚠ **전체 게이트가 코드와 무관하게 실패하는 환경이 있다**(6회 중 2회, §9-63.5 · 관리자 권한 Git Bash,
> `CONTRIBUTING.md`) — 실패를 보면 먼저 원인을 읽는다.
> 강한 신호는 CI 두 잡이다.
>
> **컴파일러 PR에서 `…_for_the_compiler_source_seed`가 빨개지면** 그 PR이 만든 결함이 아닐 수 있다 — `compiler/src`가 바뀌면
> 새 입력을 본다. 보고된 소스로 `main`에서 재현해 보고, 거기서도 나면 그 결함을 먼저 고친다(DP-X5, §9-81).
>
> 📌 **본문은 §9-101이다**(`docs/history/9-101.md`). 그 앞의 항목(`xs[from..to]` 구현)은
> 바이트 그대로 옮겼다 — 지금은 `docs/history/start-block-075.md`다.
