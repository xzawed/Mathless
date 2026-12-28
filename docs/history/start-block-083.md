> ### 2026-12-28 기준 (3) — **넘침과 반복 안의 `try`를 고쳐 적었다 (§9-108)**
>
> `i32` 넘침은 "하려는 것 → 쓰는 법" 표를 먼저 두고, `try`는 먼저 만난 실패 하나가 함수를 끝낸다고 적었다. 새 작성자 16명은 고치기 전 문서로도 고친 문서로도 틀리지 않았다: 해치지는 않았고, 도움이 되는지는 드러나지 않았다.
>
> **▶ 다음 세션 — 여기서 시작한다.** 순서대로(순서는 측정에서 나온 권고다):
>
> 1. **Grok 2차 검증** — §9-103 ~ §9-108과 `SPEC-sorted-positions`. Grok을 쓸 수 없어 자체 검증으로 닫았다(2026-12-31 22:20 뒤에 쓸 수 있다).
> 2. **작은 항목**: `as`를 두 번 세는 한도(§9-85.4) · C# 호스트(Phase 4) · LSP(Phase 3, 큰 일).
>
> 측정 키트는 저장소 밖 `D:\Source\Mathless-lab\`에 있다(`kit-626` · `blind-24` · `big-5` · `multi-result` · `for-range` · `text-shapes` · `check-stmt` · `lists-else` · `ls4-authors` · `choose` · `fresh` · `break` · `stop` · `prefix` · `grow` · `two-lists`, 그 머신 전용). 재현 절차와 함정은 각 README에 있다.
> **새 측정과 호스트 검증은 비공개 저장소 `Mathless-verify`에 둔다**(§9-103.5). `python -X utf8 check.py` 하나로 모두 돌고 1분쯤 걸린다. 컴파일러를 고쳤으면 그 컴파일러로 돌려 본다.
>
> ⚠ **전체 게이트가 코드와 무관하게 실패하는 환경이 있다**(6회 중 2회, §9-63.5 · 관리자 권한 Git Bash,
> `CONTRIBUTING.md`) — 실패를 보면 먼저 원인을 읽는다.
> 강한 신호는 CI 두 잡이다.
>
> **컴파일러 PR에서 `…_for_the_compiler_source_seed`가 빨개지면** 그 PR이 만든 결함이 아닐 수 있다 — `compiler/src`가 바뀌면
> 새 입력을 본다. 보고된 소스로 `main`에서 재현해 보고, 거기서도 나면 그 결함을 먼저 고친다(DP-X5, §9-81).
>
> 📌 **본문은 §9-108이다**(`docs/history/9-108.md`). 그 앞의 항목(`LANGUAGE.md`를 나눈 것)은
> 바이트 그대로 옮겼다 — 지금은 `docs/history/start-block-082.md`다.
