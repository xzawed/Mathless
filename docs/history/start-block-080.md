> ### 2026-12-27 기준 (11) — **`positions_desc` · `positions_asc`가 들어왔다 (§9-105)**
>
> 배열을 순서대로 늘어놓은 위치를 새 목록으로 준다. 손으로 쓴 정렬을 대신한다. SPEC(SP-1)과 구현이 같은 날 끝났고, 새 작성자 측정(SP-2)이 남았다.
>
> **▶ 다음 세션 — 여기서 시작한다.** 순서대로(순서는 측정에서 나온 권고다):
>
> 1. **SP-2: 새 작성자 측정** — `docs/slices/SPEC-sorted-positions.md` §6. `LANGUAGE.md`만 준 작성자가 새 업무에서 스스로 쓰는지, **위치를 값으로 잘못 쓰는지** 본다. 읽는 기준은 부르기 전에 정한다. 작성자는 빈 폴더에서 설정 없이 부른다(§9-105.4).
> 2. **Grok 2차 검증** — §9-103 · §9-104 · §9-105와 그 SPEC. Grok을 쓸 수 없어 자체 검증으로 닫았다(2026-12-31 22:20 뒤에 쓸 수 있다).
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
> 📌 **본문은 §9-105다**(`docs/history/9-105.md`). 그 앞의 항목(정렬 세기)은
> 바이트 그대로 옮겼다 — 지금은 `docs/history/start-block-079.md`다.
