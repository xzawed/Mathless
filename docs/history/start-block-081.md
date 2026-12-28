> ### 2026-12-28 기준 — **새 작성자 다섯이 위치를 값으로 착각하지 않았다 (§9-106)**
>
> `LANGUAGE.md`만 본 작성자 다섯이 순서가 필요한 자리 50곳 중 47곳에서 `positions_desc` · `positions_asc`를 스스로 썼고, 150,000호출에 틀린 답이 없다. 이름은 그대로 둔다. `SPEC-sorted-positions`의 작업은 모두 끝났다.
>
> **▶ 다음 세션 — 여기서 시작한다.** 순서대로(순서는 측정에서 나온 권고다):
>
> 1. **`LANGUAGE.md`를 쓰는 사람 기준으로 정리** — 목표 · 계획 · 날짜 붙은 설명이 구현된 것과 섞여 있다는 지적이 다섯 모두에게서 한 부분씩 나왔다(§9-106.4). 옮길 곳을 먼저 정하고 옮긴다. 문서의 구성이 바뀌므로 사용자 확인을 받고 시작한다.
> 2. **Grok 2차 검증** — §9-103 ~ §9-106과 `SPEC-sorted-positions`. Grok을 쓸 수 없어 자체 검증으로 닫았다(2026-12-31 22:20 뒤에 쓸 수 있다).
> 3. **작은 항목**: `as`를 두 번 세는 한도(§9-85.4) · C# 호스트(Phase 4) · LSP(Phase 3, 큰 일).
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
> 📌 **본문은 §9-106이다**(`docs/history/9-106.md`). 그 앞의 항목(위치를 순서대로 주는 함수)은
> 바이트 그대로 옮겼다 — 지금은 `docs/history/start-block-080.md`다.
