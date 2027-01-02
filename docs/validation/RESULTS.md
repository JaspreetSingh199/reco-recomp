# Validation ledger — latest recorded evidence, 2027-01-01

These are reported Pauline results from the user-provided terminal transcript; not independently rerun in this remote workspace. Historical failures below are superseded by the latest reported full-suite pass; no performance run is claimed.

| Configuration | Reported actual result | Qualification |
|---|---|---|
| Source-size audit | Pass | Capped exceptions: 875-line assembly, 565-line captured boundary |
| i686 interactive test compile | Success after SDL2 prefix and modal syntax repair | Warnings remain; helper build only |
| i686 full suite | SIGSEGV during briefing progress pair test | Incomplete; no total pass count |
| i686 isolated briefing | SIGSEGV; EIP=0 in earlier GDB | Stack imbalance identified by static review; repair pending native run |
| Default host cargo test | 245 passed, 20 failed | Not the i686 interactive suite |
| i686 AVI malformed header isolated | Reported pass after correcting LIST fixture | User supplied local agent report: 1 passed, 471 filtered; fix exists at 97b2a49b |
| i686 AVI related suite | Reported 17 passed, 1 failed | `avi_parser_rejects_truncated_and_invalid_sizes`: expected TruncatedChunk, got SizeOverflow |

Remote checkpoint 97b2a49b contains the modal syntax and malformed AVI header fixture fixes. Earlier local transcript also shows a39e1d1b; never reset user work. Muse stopped by owner.

Remote AVI bounds repair: external RIFF/chunk lengths now reject payloads beyond their enclosing slice before usize addition; internal checked offset overflow contract is retained. Regression covers max root length, nonzero chunk position/retry and nested LIST. Source-size audit passed for the seven-file targeted checkout (not a full repository audit). Source review only: rustc and i686 build environment unavailable in remote workspace. Run the AVI suite via `fish runtime/tools/native_deps.fish --test avi:: -- --test-threads=1` and record actual results.

Remote V-01 repair: unanchored UI group allocated 720 stack bytes but restored 272 before restoring registers/returning, displacing the return address by 448 bytes. Both return paths now restore 720. Direct invalid-count regression exercises the previously unsafe path without guest allocations. Existing briefing and leaf button tests remain intact. GNU `as --32` assembled both versions; `objdump` confirmed prologue `sub esp,0x2d0`, old tails `0x110/0x2d0`, repaired tails `0x2d0/0x2d0`. Static stack delta 448 → 0. Native execution not available here; run focused tests followed by full suite.

Remote menu-list admission repair: existing production installer and regression request unanchored capacity 3, but the helper accepted only 4 or 21. Admit exactly 3 alongside the existing capacities, with the same zero-layout guard. New parameter regression checks accepted/rejected capacities; existing transactional command-list test remains unchanged. Native run pending.

Remote checkpoint audit: source-size script `--check --all` exit 0 on the 14-file targeted checkout, including all changed files plus audit script and existing AVI fixture; whitespace check exit 0. GNU assembler/disassembly checks passed for UI group stack repair; no full repository audit or Rust/i686 execution was performed.

Binary analysis index V2: generator 5/5 synthetic tests, SQLite integrity and foreign-key checks passed; all prior call-site/API references retained. These are index tests, NOT runtime tests. See [binary index](../knowledge/BINARY_INDEX.md).

For new runs append a small dated record containing actual HEAD, target/features, command/exit, selected/pass/fail/ignored counts, log location, and evidence. For unavailable fixtures explicitly say not run. Archive older result records when this file grows past 100 lines.

## 2027-01-02 — native regression baseline

Owner terminal transcript at `3ba18239`: fast-forward from `b5ddbfad`; source audit reported REVIEW 881-line menu_button_start.rs and EXCEPT 565-line invoke_captured.rs. `fish runtime/tools/native_deps.fish --test -- --test-threads=1` (log `/tmp/recoil-tests.log`): 493 passed, 0 failed, 0 ignored, 0 filtered, 0.35s. Native helper compilation succeeded. Gameplay and performance not rerun in this transcript.

## 2027-01-02 — focused Instant assignments

Owner terminal transcript on GoodOlBessy, fast-forward `3ba18239` to `a10e382d`, i686 native-validation helper, SDL2 2.32.77. `fish runtime/tools/native_deps.fish --test owner_list_ -- --test-threads=1`: 5 passed, 0 failed, 0 ignored, 509 filtered. `fish runtime/tools/native_deps.fish --test native_seh_search -- --test-threads=1`: 3 passed, 0 failed, 0 ignored, 511 filtered. Compilation succeeded with 36 warnings. Exit codes not explicitly printed; both test summaries OK. Local prompt shows dirty tree; exact local changes not supplied. Full suite, size audit and gameplay not rerun in this transcript.

## 2027-01-02 — full native regression baseline

Owner-reported local transcript at `14683616` (dirty tree, local diff not supplied): `fish runtime/tools/native_deps.fish --test -- --test-threads=1` logged to `/tmp/recoil-tests.log`: 514 passed, 0 failed, 0 ignored, 0 filtered, 0.34s. i686 helper with SDL2 2.32.77. V-01 briefing/stack and capacity regressions and V-02 AVI bounds regressions passed. Source audit reports approved 875/565-line exceptions and TARGET 529-line providers_03_guest_call.rs; audit exit not explicitly printed. 36 compiler warnings plus unused iced-x86 manifest warning. Gameplay/performance not run.
