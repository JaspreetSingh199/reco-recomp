## 16-bit address-size BP/SS validation — 2026-12-24

Fresh local output was supplied for:

```fish
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::address_size_override_decodes_16_bit_bx_si_and_bp_forms" -- --exact
```

The user fast-forwarded from `9986aa3` to `5baee83`, receiving the BP test correction and handoff update. The focused test passed: **1 passed, 0 failed, 636 filtered out**. This single test exercises the unchanged 16-bit BX+SI success case and the BP-based case, which now verifies default-SS selection through an exact `GuestFault::StackSegment(0)` assertion. The BP case also checks EIP/EAX/EBP/ESP preservation and unchanged SS/DS limits. Compilation emitted 45 warnings; no warning cleanup was included.

This result is limited to the named test. It does not establish that the full suite, formatting check, release build, or retail boot probe passes. No production code changed.

Next bounded action: inspect `modrm_memory_reads_and_writes_use_segment_cache_limits` and its fixture before editing. Determine whether it mixes multiple independent read/write cases and whether any assertions still use the stale string-only or `step()` fault contract. Split or adjust only the stale case(s), retaining valid success coverage; use `step_inner_unchecked` and exact typed guest-fault/state-preservation assertions where appropriate. Do not assume it is stale until the source is inspected. Keep changes test-only unless fresh evidence proves a production defect. Do not run the full suite or boot probe in this step.


## ModR/M read/write segment-limit test correction — 2026-12-24

Source inspection found that `modrm_memory_reads_and_writes_use_segment_cache_limits` did not actually exercise its write instruction: the first read fault stopped execution. The test was corrected in test code only in commit `25aa13b5a35957faa62cb8cffb17b696dc429471` (`test: isolate ModRM read and write segment faults [skip ci]`).

The test now creates independent read and write fixtures. Each uses an out-of-limit DS-based [EAX] access and `step_inner_unchecked`, asserting the exact `GuestFault::GeneralProtection(0)`, the protected-mode segment-fault error, and preservation of EIP and relevant registers. The write case is no longer masked by the earlier read fault.

**Validation pending.** Pull and run only:

```fish
git pull --ff-only origin runtime/v0-bootstrap
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::modrm_memory_reads_and_writes_use_segment_cache_limits" -- --exact
```

Do not call this corrected test passing until fresh output confirms both cases. No production code changed; do not run the full suite or boot probe in this step.


## ModR/M read/write segment-limit validation — 2026-12-24

Fresh local output was supplied for the focused command:

```fish
git pull --ff-only origin runtime/v0-bootstrap
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::modrm_memory_reads_and_writes_use_segment_cache_limits" -- --exact
```

The pull reported `Already up to date` at branch HEAD `9b6d05be6d51df09983d66fb36641ae23106d873`. The focused test passed: **1 passed, 0 failed, 636 filtered out**. Compilation completed successfully and emitted **45 warnings**. The corrected test independently exercises the DS-based ModR/M read and write fault paths; each asserts the typed `GuestFault::GeneralProtection(0)` and preserves EIP and the relevant registers. This is test-only validation, not evidence that the full runtime suite or retail boot probe passes. No production code changed in this correction.

Next bounded task: inspect `push_and_pop16_obey_ss_segment_limit` and the `push16`/`pop16` fault paths. Its current test uses the stale `"segment limit violation"` message and checks the second pop only with `is_err()`; moreover, the configured SS limit is `0x100` while ESP is set to `0x80`, so the pop may not actually cross the limit. Verify the exact stack address/range semantics before changing the fixture. If stale, isolate push and pop cases with fresh CPU state, use `step_inner_unchecked` or the direct typed-fault path as appropriate, and assert the exact `GuestFault::StackSegment(0)` plus state preservation. Keep this test-only unless fresh evidence demonstrates a production defect. Do not run the full suite or boot probe.


## 16-bit PUSH/POP SS-limit test correction — 2026-12-24

Source inspection confirmed the old test had a false-positive POP check: with SS limit `0x100`, ESP `0x80` was in range. The test also asserted the stale string-only fault message. The test has now been corrected in test code only.

The PUSH and POP cases use separate CPU fixtures. PUSH starts from ESP `0x7fff_f000`, so its decremented two-byte range is beyond the SS limit. POP starts at ESP `0x100`, making its two-byte range `0x100..=0x101`, which crosses the inclusive limit. Both assert the protected-mode segment-fault message, exact `GuestFault::StackSegment(0)`, and unchanged ESP/EIP; POP also checks EAX preservation. No production code changed.

**Validation pending.** Pull and run only:

```fish
git pull --ff-only origin runtime/v0-bootstrap
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::push_and_pop16_obey_ss_segment_limit" -- --exact
```

Do not describe the test as passing until fresh local output confirms it. The full suite, formatting check, and retail boot probe remain out of scope.


## 16-bit PUSH/POP SS-limit validation — 2026-12-24

Fresh local output was supplied after the user fast-forwarded to `c6d2035`. Exact command:

```fish
git pull --ff-only origin runtime/v0-bootstrap
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::push_and_pop16_obey_ss_segment_limit" -- --exact
```

Result: **1 passed, 0 failed, 636 filtered out**. Compilation completed successfully and emitted **45 warnings**. The corrected test independently checks PUSH and POP against the inclusive SS limit, asserts the exact `GuestFault::StackSegment(0)`, and verifies the relevant state remains unchanged. The output includes one `unused_mut` warning at the test fixture declaration (`let mut mapped`); it is harmless and can be cleaned up in a later narrow change, but no warning-only commit is required.

This validates only the named test. It does not establish that the full suite, formatting check, release build, or retail boot probe passes. No production code changed in this test correction.

Next bounded task: inspect `ret_imm16_validates_return_ip_before_applying_immediate_stack_adjustment` and its RET-immediate fixture. The prior source audit found that the test sets EIP to zero and executes zeroed low memory instead of a mapped RET instruction. Verify the exact decoder/RET semantics and fixture before editing; correct only this test if the fixture is demonstrably stale, then validate it with one exact focused test. Keep the unrelated `ret16_target_uses_cs_cache_limit_and_base`, far-return/IRET, descriptor, page-fault, task-switch, VM86, and x87 clusters separate. Do not run the full suite or retail boot probe as part of this bounded step.


## RET imm16 return-target test fixture correction — 2026-12-24

Source inspection confirmed that `ret_imm16_validates_return_ip_before_applying_immediate_stack_adjustment` was not executing its mapped RET instruction: it set EIP to zero while CS.base remained zero, so instruction fetch read low guest memory. The test now sets CS.base to `0x00401000`, allowing EIP=0 to fetch the mapped `66 C2 04 00` instruction while a popped return IP of `0x0200` remains beyond the inclusive CS limit `0x100`. It also uses `step_inner_unchecked` to inspect the first typed fault rather than allowing default exception delivery to obscure it.

The corrected assertions require the protected-mode segment-access fault, exact `GuestFault::GeneralProtection(0)`, ESP advanced by the two-byte RET pop but not by the immediate adjustment, and unchanged EIP. This is a test-only fixture/contract correction; production RET semantics are unchanged.

**Validation pending.** After pulling, run only:

```fish
git pull --ff-only origin runtime/v0-bootstrap
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::ret_imm16_validates_return_ip_before_applying_immediate_stack_adjustment" -- --exact
```

Do not report it passing until fresh local output confirms it. Keep `ret16_target_uses_cs_cache_limit_and_base` and the far-return/IRET cluster separate. Do not run the full suite or retail boot probe as part of this bounded step.


## RET imm16 test validation and warning follow-up — 2026-12-24

Fresh local output was supplied for the exact RET imm16 regression command. Result: **1 passed, 0 failed, 636 filtered out**. The corrected fixture successfully executes the mapped 16-bit RET-immediate instruction and verifies the typed `GeneralProtection(0)` fault while preserving the intended return-stack semantics.

The same compile output reported **45 warnings**. One warning was introduced by the preceding PUSH/POP test correction: `unused_mut` on the shared immutable image fixture declaration (`let mut mapped`, then-current line 14887). This has now been removed without changing test behavior. **The warning cleanup is not yet locally revalidated**; the remaining compiler warnings are pre-existing and should be audited in coherent groups rather than suppressed globally.

Next action: pull and rerun the two focused tests below to validate the one-warning cleanup and the RET regression together:

```fish
git pull --ff-only origin runtime/v0-bootstrap
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::push_and_pop16_obey_ss_segment_limit" -- --exact
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::ret_imm16_validates_return_ip_before_applying_immediate_stack_adjustment" -- --exact
```

After that, continue warning cleanup by inspecting each warning's source and intent. Do not add crate-wide `allow(warnings)`, blanket suppressions, or run `cargo fix` across the runtime. Prioritize correctness-sensitive warnings (ignored `Result` values and unreachable opcode arms) separately from straightforward unused mutability/variables. Full-suite, fmt, and boot-probe status remain unchanged and are not validated by these focused tests.


## Focused test validation and ignored-Result warning cleanup — 2026-12-24

Fresh user-provided output after pulling commit `604992e` confirms both exact focused tests pass:

- `cpu::tests::push_and_pop16_obey_ss_segment_limit`: **1 passed, 0 failed, 636 filtered out**.
- `cpu::tests::ret_imm16_validates_return_ip_before_applying_immediate_stack_adjustment`: **1 passed, 0 failed, 636 filtered out**.

The test build warning count decreased from **45 to 44**; the PUSH/POP fixture's `unused_mut` warning is gone. The output still reports 12 ignored `Result` warnings from test-only `GuestMemory::write_slice` setup calls. Source inspection confirmed these writes are fixture setup expected to succeed, so each is now explicitly unwrapped rather than discarded. This is limited to test setup and makes fixture construction fail loudly if memory setup is invalid.

**Validation pending for the 12 `.unwrap()` changes.** After pulling the next commit, run the two exact tests above. Do not infer a new warning count until the compiler output confirms it. Other warning classes (unreachable patterns, dead code, unused values) remain separate audit tasks; do not suppress them globally or delete opcode arms without checking dispatch semantics.

The full runtime suite, formatting check, release build, and retail boot probe remain unvalidated by these two focused runs. No gameplay milestone is implied.


## Exception-frame assertions and final ignored-Result cleanup — 2026-12-24

Source inspection of `Cpu::deliver_software_interrupt_inner` confirmed the 32-bit same-privilege frame is serialized as saved EIP, CS, then EFLAGS, with an exception error code prepended when present. Because the stack grows downward, the saved EIP is at `old_esp - 12`; for `#GP`, the error code is at `old_esp - 16`. The earlier UD2, privileged MOV CR, and x87 #NM tests incorrectly read `old_esp - 4` as EIP (and the MOV CR test read the error code at the EFLAGS slot). Their reported value `2` was the expected reserved EFLAGS bit, not a failed exception delivery.

The test-only correction updates those frame offsets and explicitly unwraps the final ignored `GuestMemory::write_slice` result in the VERR read-only descriptor fixture at `runtime/src/cpu.rs`. No production CPU behavior is changed.

Fresh user-provided focused-test output for the previous checkpoint reports:

- LAR/LSL: **3 passed**.
- VERR/VERW: **2 passed**.
- LGDT/LIDT: **6 passed**.
- INT3 delivery + IRET: **1 passed**.
- Exception-gate error-code frame: **1 passed**.
- UD2, privileged MOV CR, and x87 #NM: each reached the expected handler/stack setup assertions but failed on the incorrect saved-frame offsets described above. These assertions are corrected in the current source change; **the three tests still require a fresh local rerun**.

The previous compile output showed one remaining ignored-Result warning at the VERR fixture write; this change handles it. Other warning classes remain under audit. No fresh compile, targeted test, full-suite run, formatting check, release build, or boot probe is claimed for this commit. The full suite and retail boot probe remain blocked pending evidence from the focused rerun and broader validation.


## Exception-frame regression validation — 2026-12-24

Fresh user-provided local output after fast-forwarding from `99a5de9` to `18d7ff1` confirms all four exact focused tests pass:

- `cpu::tests::ud2_enters_invalid_opcode_handler_with_restart_eip`: **1 passed, 0 failed**.
- `cpu::tests::privileged_mov_cr_at_cpl3_enters_general_protection_handler`: **1 passed, 0 failed**.
- `cpu::tests::x87_nm_fault_enters_idt_handler_and_preserves_restart_eip`: **1 passed, 0 failed**.
- `cpu::tests::verr_verw_clear_zf_for_inaccessible_and_read_only_selectors`: **1 passed, 0 failed**.

The three exception-handler tests now validate the correct 32-bit interrupt-frame offsets: saved EIP at `old_esp - 12`, and the `#GP(0)` error code at `old_esp - 16`. The final ignored `GuestMemory::write_slice` result was also corrected; no ignored-Result warning appears in the supplied compile output. The compiler reports **32 warnings** for the test binary, down from 44 in the preceding checkpoint. Remaining warnings include unused variables/mutability, overwritten prefix state, unreachable opcode/dispatch patterns, and dead code. The 32 count is the compiler's reported aggregate for this test build; do not treat it as 32 distinct source defects without auditing warning locations and duplication.

This evidence covers only the four named focused tests. The full runtime suite, formatting check, release build, and retail boot probe remain unvalidated at this checkpoint. No gameplay milestone is implied.


## Narrow unused-state warning cleanup — 2026-12-24

Source inspection confirmed the following warning-only cleanups are behavior-preserving:

- Removed the unused `mapped` argument from `stage_current_task_state` and updated its two production call sites plus the focused test call. The function stages architectural register/TSS state only and did not access the mapped image.
- Removed unnecessary `mut` from the three outer-stack descriptor bindings in far RET and 16-/32-bit IRET. Each descriptor is moved into the staged outer-stack tuple and mutability is introduced only at the later binding where the accessed bit is written.
- Removed the unused `last_prefix` variable and its assignments. Effective segment, operand-size, address-size, REP and LOCK prefix state is tracked by the dedicated variables; no code read `last_prefix`.
- Removed the unused local `flags` in the rotate test; the test directly checks the computed changed-flag mask and did not consume this local.

This is a source-level cleanup only. No test, build, formatting check, or boot probe has yet been run for this change. The remaining unreachable-pattern warnings and the separate dispatch warning are deliberately untouched pending semantic audit.


## CPU test-group validation and follow-up warning audit — 2026-12-24

User-run command after pulling commit `24b2dfa`:

`cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::"`

Result: 386 passed, 98 failed, 153 filtered out (484 CPU tests selected). Compilation succeeded and reported 23 warnings. The 98 failures span multiple existing CPU areas (including task switching, paging, segment validation, instruction decoding, and interrupt delivery); this run alone does not establish that the warning-only cleanup caused them. Preserve the full failure output as the current diagnostic evidence. No full-suite, release-build, formatting, or boot-probe result is claimed.

The follow-up warning audit found additional safe cleanup candidates: an unused `mapped` parameter on `prepare_task_switch`, an unnecessary mutable test fixture, an unused `preserved` test local, and an overwritten initial `strcmp` result. The duplicate later PUSHA/POPA opcode arms are unreachable; the earlier arms are retained because they skip the saved SP/ESP slot without reading it, matching POPA semantics. The overlapping DirectDraw dispatch arm for method 13 is not removed: it needs semantic review rather than warning-driven deletion.


Source-diff assessment for `6e00b0f`: the `prepare_task_switch` edit removes an unused parameter, the removed PUSHA/POPA arms were shadowed by earlier matching arms (the retained handlers still implement the architectural operations), and the `strcmp` rewrite preserves the same byte-comparison result. These edits appear behavior-preserving by inspection, but the 98 failures cannot be classified as pre-existing without running the same CPU test filter against parent `24b2dfa`. Do not start mass test-by-test fixes until that baseline comparison is available.


## Parent CPU-test baseline comparison — 2026-12-24

The user ran the identical `cargo test --manifest-path /tmp/recoil-baseline-24b2dfa/runtime/Cargo.toml --bin recoil-runtime "cpu::tests::"` command in a detached worktree at parent `24b2dfa12f68f98184aecc8e75720a553d5f8464`. Result: 386 passed, 98 failed, 0 ignored, 153 filtered (484 executed). The current branch at `6e00b0f` had the same aggregate result: 386 passed, 98 failed. Parent emitted 24 compiler warnings; current emitted 23. This establishes no aggregate increase in CPU-test failures from the intervening changes, but does not prove the exact failing test identities are identical; compare failure-name lists before claiming full equivalence. The parent failure output shows broad pre-existing failures across execution, segmentation, paging, interrupt delivery, task switching, VM86 and x87. Do not mass-fix or attribute these to `6e00b0f` without a test-by-test diff.


## Exact CPU-test failure-set comparison — 2026-12-24

Compared the complete failure-name lists from the user-provided current-branch run at `6e00b0f` (`Pasted text(20261224-144735).txt`) and detached parent run at `24b2dfa` (`Pasted text(20261224-145913).txt`). Both lists contain exactly 98 failing test names. Set comparison: 0 failures unique to current; 0 failures unique to parent. Therefore the exact failing test set is identical, not merely the aggregate count. Both runs also report 386 passed / 98 failed / 153 filtered; warning count is 23 current versus 24 parent. The warning reduction is consistent with the unused-variable cleanup. No CPU test regression was introduced by the changes between `24b2dfa` and `6e00b0f` according to this matched test run. The 98 failures are baseline failures already present at `24b2dfa`; retain the detailed logs as evidence and resume triage by root-cause cluster rather than treating them as a regression.


## CPU EIP assertion cluster — 2026-12-24

Root cause isolated: five CPU regression tests compared protected-mode `Cpu.state.eip` against small image-relative offsets even though `Cpu::new` initializes EIP to the mapped entrypoint virtual address and protected-mode EIP remains in that address domain. Actual values in the failure logs were exactly `mapped.entrypoint_va + expected_offset` (for example `0x0040101b` versus `27`). Corrected the BOUND, BTS/BT, and FE/FF INC/DEC test assertions to use `mapped.entrypoint_va + offset`. The BOUND test now also positions its second instruction using `mapped.entrypoint_va + 6`, and expects #BR to preserve that instruction-start EIP. No CPU execution implementation was changed.

Validation is pending. After pulling, run the five targeted tests:

- `cpu::tests::bound_checks_signed_16_and_32_bit_ranges_and_raises_br`
- `cpu::tests::bit_test_memory_register_index_adjusts_word_address`
- `cpu::tests::bit_test_immediate_group_supports_16_bit_operands`
- `cpu::tests::enter_leave_support_16_and_32_bit_frames_and_nesting`
- `cpu::tests::fe_ff_inc_dec_preserve_carry_for_register_and_memory_operands`

The last two are included as neighboring members of the same stale-offset assertion cluster. Do not proceed to another failure cluster until this batch is validated.


## EIP-offset batch follow-up — 2026-12-24

The five-test validation returned 3 passes and 2 failures. The two failures were test-fixture/assertion defects, not evidence of an execution-core defect:

- `bound_checks_signed_16_and_32_bit_ranges_and_raises_br`: the second instruction is `BOUND CX, [0x7010]`, but the fixture changed EAX to 11. CX remained zero and was correctly within [-5, 5]. The fixture now sets CX to 6 before the failing 16-bit BOUND, and its #BR restart-EIP assertion uses `mapped.entrypoint_va + 6`.
- `enter_leave_support_16_and_32_bit_frames_and_nesting`: the final assertion still expected image-relative EIP 12; corrected to `mapped.entrypoint_va + 12`.

The other three tests passed: `bit_test_memory_register_index_adjusts_word_address`, `bit_test_immediate_group_supports_16_bit_operands`, and `fe_ff_inc_dec_preserve_carry_for_register_and_memory_operands`. Validation of the two corrected tests is pending. Do not move to another failure cluster until they pass.


## DeepSeek validation archive audit and BOUND coverage refinement — 2026-12-24

The uploaded archive `20261224-181102.tar.gz` was audited. It records local HEAD `9c9a13318e3c132d1b112f7807514809133686f9`, which is an ancestor of the current branch checkpoint `7dd3599`; it is historical validation evidence, not validation of the later 37-commit descendant. The current branch is now `07cdcc576559d76ef9b7015de7214e5717b37d93` (a log-upload commit atop `7dd3599`). No uploaded log files were modified or deleted.

At archived HEAD `9c9a133`: all 10 configured targeted tests passed; `cargo build` passed; `cargo fmt --check` failed; full runtime tests reported 529 passed / 108 failed / 0 ignored. These results must not be attributed to current HEAD because subsequent source/test changes are not covered. The archive's working tree contained untracked log directories and marker files; tracked source tree was clean. The source history from `9c9a133` to `7dd3599` is a fast-forward with 37 commits, confirmed by GitHub compare; current branch did not diverge from that archive checkpoint.

Static review of the pending BOUND/ENTER batch found the ENTER/LEAVE EIP assertion now uses `mapped.entrypoint_va + 12`. The BOUND test had accidentally duplicated the 16-bit CX out-of-range check after the first correction. Refined it to cover both intended operand widths: after the in-range 32-bit lower-bound case, EAX=11 re-executes the 32-bit BOUND at the entrypoint and expects #BR with restart EIP unchanged; then CX=6 executes the 16-bit BOUND at entrypoint+6 and expects #BR with that restart EIP unchanged. This is a test-only coverage correction; production BOUND implementation is unchanged.

Validation of the revised BOUND test and the prior ENTER/LEAVE correction is pending. Run both exact tests after pulling the latest branch. Do not infer pass status from the older archive.


## BOUND/ENTER validation command correction — 2026-12-24

User-provided output after pulling `2072ba7` shows that both commands compiled the test binary but executed **zero tests**: `running 0 tests`, `0 passed; 0 failed; 637 filtered out`. The shortened filter names combined with `-- --exact` did not match the fully qualified Rust test names. These runs are not validation and must not be recorded as passes.

The compile output reports 23 warnings. It identifies five unnecessary `mut` bindings in CPU tests, one unreachable `0xfe | 0xff` fallback, five duplicate CPU dispatch addresses, and one unreachable dispatch arm, alongside dead-code warnings. Do not apply blanket suppressions or delete overlapping dispatch entries until their ordering/intent is audited.

Correct exact commands (full module-qualified names):

```fish
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::bound_checks_signed_16_and_32_bit_ranges_and_raises_br" -- --exact
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::enter_leave_support_16_and_32_bit_frames_and_nesting" -- --exact
```

Next action: run these exact commands. Only after they report one test executed each should the BOUND/ENTER batch be marked validated. Then proceed to the separate far-return/IRET descriptor-fault audit. The 23-warning count is compile evidence from this invocation, not a claim that the entire warning inventory has 23 distinct defects.


## BOUND fault-observation correction — 2026-12-24

The latest focused run executed both tests correctly: ENTER/LEAVE passed (1/1); BOUND failed because the test called `Cpu::step` and then expected `pending_guest_fault == Some(BoundRange)`. `Cpu::step` routes pending guest faults through exception delivery and consumes the pending fault; with no IDT/handler configured in this unit fixture, the post-delivery state cannot be inspected as the original #BR. This is a test observation-layer mismatch, not evidence that BOUND range comparison failed.

Changed the two faulting BOUND test executions to call the existing private `step_inner_unchecked(&mut mapped, None)` helper. This observes the raw instruction fault before `step`'s architectural exception-delivery layer consumes it, consistent with the test's explicit inspection of `pending_guest_fault`. The initial in-range BOUND still uses normal `step`. No production CPU behavior changed.

Validation after this change is pending. Re-run the exact BOUND and ENTER/LEAVE tests; expect one test executed by each command. ENTER/LEAVE passed in the preceding user run; BOUND did not.


## BOUND/ENTER validation and IRET/RETF fault-observation audit — 2026-12-24

User validation after `5fd9fa3`: `bound_checks_signed_16_and_32_bit_ranges_and_raises_br` passed 1/1; `enter_leave_support_16_and_32_bit_frames_and_nesting` passed 1/1. Both exact filters executed one test. Test build reported 23 warnings; no full-suite result was produced.

Next shared test issue found by source audit: a set of IRET/RETF descriptor-fault tests called `Cpu::step` and then asserted that `pending_guest_fault` still held the original instruction fault. The `step` wrapper deliberately takes that pending fault and attempts architectural exception delivery, so the original pending value is consumed. Tests specifically inspecting raw fault classification and pre-commit context must call `step_inner_unchecked(mapped, None)`, matching the existing convention used by other typed-fault unit tests.

Updated the IRET/RETF descriptor-fault tests in the 15468–16008 source range and `iret16_nonpresent_outer_stack_fault_preserves_current_context` to observe the raw instruction result before delivery. This changes test invocation only; no production code or expected architectural fault was changed. Validation is pending. Run each affected test by full module-qualified exact filter or run the whole IRET/RETF test-name group; confirm nonzero executed tests and exact results before marking this audit batch complete.

Do not infer that this test-only correction resolves unrelated IRET implementation issues. Continue to keep Intel-manual acceptance questions separate, especially outer SS #NP/#SS fault mapping, descriptor accessed-bit write-fault ordering, and stack-frame preflight/atomicity.


Follow-up audit correction: two boundary tests were outside the first source-range edit and are now included: `iret_outer_ss_dpl_fault_precedes_not_present_for_16_and_32_bit_frames` and `iret16_nonpresent_outer_stack_fault_preserves_current_context`. Both also inspect `pending_guest_fault`, so they now use `step_inner_unchecked` for the same reason. The complete affected set is 16 IRET/RETF descriptor-fault tests. Validation remains pending.


## IRET/RETF validation triage — 2026-12-24

Latest user run on commit `2645847`: IRET group 26 passed / 7 failed (33 executed); far-return group 14 passed / 3 failed (17 executed). Combined 40/50 passed. Compiler still reports 23 warnings.

Clear issues addressed in this follow-up:
- Protected-mode IRET loading a non-present outer SS reports #SS(selector), not #NP; corrected both 16-bit and 32-bit IRET paths and updated the typed-fault expectation.
- VM86 IRET is implemented when IOPL=3; replaced the stale “fails closed in VM86” test with an IOPL<3 #GP guard.
- IRET-to-VM86 now asserts the typed #GP and unchanged context instead of relying on an obsolete diagnostic phrase.
- Far-return non-code test now inspects raw #GP rather than a stale error string.
- VM86 far-return page-fault test now uses the unchecked instruction path to inspect the original #PF before delivery.
- 16-bit IRET wrap fixture maps the linear page backing the pre-wrap frame.
- 16-bit interrupt-gate round trip uses a code-segment base of 0x00400000 and checks the architectural 16-bit EIP offset.
- Same-level 32-bit RETF fixture installs a GDT code descriptor for selector 0x08 rather than relying on an uninitialized GDTR.

Still unresolved:
- `nested_task_iret_restores_backlink_task_and_clears_abandoned_busy_nt` triple-faults while delivering #GP. Investigate task-return descriptor/state sequence; do not paper over it with test changes.
- Rerun all affected tests before marking this batch complete. No full suite, format check, release build, or retail boot result is established.


## IRET/RETF follow-up validation — 2026-12-25

User reran the focused groups on `c443c63`: IRET 29/33 passed (4 failures), RETF 16/17 passed (1 failure); 45/50 combined. Warning count remained 23.

Follow-up source/fixture corrections:
- VM86 IRET IOPL guard now actually enters VM86: VM86 CS/SS caches, code at CS base, EIP=0. Previous test only set EFLAGS.VM while retaining protected-mode CS.
- NT IRET without a valid current TR now expects typed #TS(0), not the stale “unimplemented hardware task return” string.
- 16-bit interrupt-gate fixture now uses a 16-bit code descriptor (D=0, G=0) and a 16-bit gate offset. Previous flags 0x0f set D/B and granularity; gate target used a linear address rather than a segment offset.
- VM86 16-bit RETF wrap fixture now places a 2-byte EIP at SS:FFFE and makes the 2-byte CS slot wrap to SS:0000. The old ESP=FFFC/dword fixture did not wrap.

Still unresolved:
- `nested_task_iret_restores_backlink_task_and_clears_abandoned_busy_nt` faults during task return; previous output only showed triple fault because the fixture IDTR excludes #GP/#DF. Underlying first fault remains unknown. Diagnose independently; do not claim nested task IRET success.
- Rerun focused groups after this patch. No full-suite, formatting, release-build, or retail boot result is established.


## Follow-up after focused IRET/RETF run — 2026-12-25

Latest user run on `023149f`:
- IRET: 31/33 passed. Remaining: nested task IRET and 16-bit interrupt-gate round trip.
- Far return: 16/17 passed. Remaining: VM86 second-slot page-fault fixture.
- Compiler warning count: 23.

Inspected the three remaining fixtures:
- The 16-bit interrupt test targeted a 16-bit code segment but handler bytes used `66 CF`, switching IRET to 32-bit operand size while the interrupt frame was 16-bit. Fixture corrected to plain `CF`.
- VM86 defaults to 16-bit operand size. Its far-return fixture used `66 CB`, switching to a 32-bit EIP/CS slot; ESP=FFFE then correctly triggers #SS because a 4-byte slot crosses the 64-KiB SS limit. Fixture corrected to plain `CB` so two 16-bit slots exercise wrap and second-slot #PF.
- Nested task IRET test now uses `step_inner_unchecked` instead of `step`, to expose the first task-return failure directly rather than converting it into a triple fault through an intentionally undersized IDT. This is diagnostic; successful task-return behavior remains unverified until the test passes.

Rerun the IRET and far_return focused groups. No full suite, formatting, release build, or retail boot result is established.


## Focused IRET/RETF follow-up — 2026-12-25

User validation on `0c53c07`:
- IRET 31/33 passed; two failures: nested task IRET and 16-bit interrupt-gate round trip.
- RETF 16/17 passed; one failure: VM86 second-slot test did not set a typed page fault (pending fault was None).
- Warning count remains 23.

This patch addresses three fixture causes identified from source:
- 16-bit interrupt round trip: caller CS now has the same 0x00400000 base as the handler segment, and the supplied/restored EIP is the 16-bit segment offset (0x1000), not linear VA 0x00401000. The test checks restored EIP and CS base.
- Nested task IRET: original task context inherited Cpu::new's FS=0x30 and GS=0x38, but the test GDT ends at selector 0x20. The fixture now seeds valid FS/GS selectors 0x10 before saving the outgoing task context.
- VM86 RETF: paging was disabled, so an unmapped backing address did not produce a typed #PF. The fixture now enables paging and maps only the instruction page and SS:FFFE page, leaving wrapped SS:0000 absent to exercise #PF at 0x20000.

Rerun focused IRET and far_return groups. Validation remains pending. No full suite, formatting, release build, or retail boot result is established.


## Latest IRET/RETF validation — 2026-12-25

User reran focused tests on `ae8954c`:
- IRET: **33/33 passed**, including nested task IRET and the 16-bit interrupt-gate round trip.
- Far return: 16/17 passed. The sole remaining VM86 wrapped second-slot test now reports `PageFault(4)` instead of expected `PageFault(0)`; CR2 is the intended wrapped second slot.
- Warning count remains 23.

The remaining mismatch is the page-fault error-code U/S bit: VM86 executes at virtual CPL3, so a not-present page read is a user access and #PF error code bit 2 must be set. The test expectation is corrected from 0 to 4; no runtime behavior change is made.

Rerun `far_return` to validate this final focused case. Full suite/build/format/boot remain unvalidated.


## IRET/RETF focused batch closed — 2026-12-25

User validation after pulling `5c1e3a8`:
- IRET group: **33 passed, 0 failed** (604 filtered out).
- Far-return group: **17 passed, 0 failed** (620 filtered out).
- Combined focused coverage: **50/50 passing**.
- Test build still emits 23 warnings. Warning classes include unreachable opcode/dispatch patterns, five unnecessary `mut` bindings, and dead-code items. No warning suppression was added.

The final VM86 RETF fixture expectation is now validated: the wrapped second-slot read produces `PageFault(4)`, as expected for a not-present user-mode access from VM86. The IRET group includes nested task IRET and the 16-bit interrupt-gate round trip, both passing.

This closes the focused BOUND/ENTER + IRET/RETF work already recorded above. It does **not** establish a full-suite pass, release build, format check, or retail boot.

Next step: refresh the full runtime test inventory on the current branch and classify the remaining failures by shared root cause. Do not immediately edit multiple unrelated tests. Pick one cluster, inspect its common production/test path, make the smallest correction, and rerun the exact affected tests before proceeding.


## Full-suite inventory — 2026-12-25

User ran `cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime` at the prior checkpoint:
- **637 tests: 569 passed, 68 failed, 0 ignored**.
- Test build emitted **23 warnings**.
- This is a fresh full-suite baseline, not a passing suite. Failures span instruction semantics, paging/exception delivery, task switching, segment handling, and test fixture assumptions.

First isolated cluster: page-fault error-code expectations for writes. The paging path calls `translate_linear_for_access(..., write=true, ...)` for `write_linear_bytes`; the 386 page-fault W/R bit is therefore set even when the destination page is not present. The cross-page guest-write test expected `PageFault(0)` but the observed result is `PageFault(2)`. Updated that one test expectation only; no production behavior changed. Run the focused test before extending this correction to other write-fault fixtures.

Do not infer that every full-suite failure is the same root cause. Next investigate the remaining write-fault expectations individually, then cluster other failures only after inspecting the operation and architectural error-code semantics. No full-suite pass, release build, format check, or retail boot is established.


## Cross-page write page-fault regression — 2026-12-25

User validation after pulling the write-fault expectation correction:
- Command: `cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime cross_page_guest_write_preflights_all_translations_before_mutation`
- Result: **1 passed, 0 failed, 636 filtered out**.
- The test now expects `GuestFault::PageFault(2)`, matching a not-present page fault caused by a write access (W/R bit set).
- No production runtime code changed for this correction.

Compiler output: **23 warnings** for this test build. Visible categories include unreachable opcode/dispatch patterns, five unnecessary-`mut` suggestions, and intentionally unfinished/dead-code scaffolding. This is a build diagnostic count, not 23 distinct runtime defects. The earlier full-suite baseline remains 569 passed / 68 failed; this focused pass does not establish a full-suite pass.

Next: inspect the remaining 68 failures from the captured full-suite output, group them by actual architectural behavior, and isolate the next smallest reproducible case. Do not mass-edit page-fault expectations or suppress warnings globally. No release build, formatting check, or retail boot is established.


## Shared page-fault write-bit root cause — 2026-12-25

The full-suite log captured on `d6e5cc6` had 68 failures. A concrete shared root cause is now isolated: several interrupt-frame construction tests perform a guest memory **write** into an absent page but expected `#PF(0)`. On 386 page faults, error-code bit 1 (W/R) is set for a write access, so the correct not-present supervisor-write error is `#PF(2)`.

The cross-page scalar write test was corrected in `4d68c2a` and its focused run passed 1/1. This batch corrects seven additional, independently named write-frame cases:
- `same_privilege_interrupt_frame_page_fault_preflights_cross_page_write`
- `same_privilege_16_bit_interrupt_frame_wrap_fault_preflights_both_regions`
- `privilege_transition_16_bit_interrupt_frame_wrap_fault_preserves_old_context`
- `privilege_transition_interrupt_frame_page_fault_preserves_old_context`
- `task_gate_32_bit_error_code_push_page_fault_keeps_incoming_task_active`
- `task_gate_16_bit_error_code_push_page_fault_keeps_incoming_task_active`
- `vm86_extended_interrupt_frames_preflight_all_bytes_before_state_commit`

These tests assert a missing-page fault on a frame/error-code write; their expected error code is updated from 0 to 2. This is test-only; no paging or interrupt-delivery implementation changed. Read-fault cases and user-mode writes retain their distinct expected bits. Validate the seven exact tests before applying the same classification elsewhere.

A separate full-suite failure, `task_state_write_preflights_all_pages_before_mutating_first_page`, is **not** part of this cluster: its log shows the first 32 bytes were modified before the later page fault, indicating a possible task-state write preflight/atomicity defect. Keep it as a production-path investigation; do not change its expectation.


## Interrupt-frame page-fault batch validation — 2026-12-25

User ran the seven focused tests from commit `62c7ab6`. Five passed:
- `same_privilege_interrupt_frame_page_fault_preflights_cross_page_write`
- `same_privilege_16_bit_interrupt_frame_wrap_fault_preflights_both_regions`
- `privilege_transition_16_bit_interrupt_frame_wrap_fault_preserves_old_context`
- `privilege_transition_interrupt_frame_page_fault_preserves_old_context`
- `vm86_extended_interrupt_frames_preflight_all_bytes_before_state_commit`

Two task-gate tests progressed beyond the page-fault error-code assertion but exposed incorrect post-switch fixture expectations:
- The 32-bit task-gate test expected the outgoing TSS descriptor busy bit to clear. For a nested task switch through an IDT task gate, the outgoing task remains busy (the incoming task's backlink permits nested-task return). Its expected access byte is corrected from `0x89` to `0x8b`.
- The 16-bit task-gate test still fails at the CR2 assertion: observed decimal `4294926334` (`0xffffa002`) versus expected `0x8000`. This is not yet explained; leave the assertion and implementation unchanged pending focused inspection.

The build reports 23 warnings in this test configuration, down from the earlier 32/44 snapshots. The warning set includes unreachable opcode/dispatch patterns, five unnecessary `mut` bindings, and dead-code warnings. Do not apply blanket warning suppression.

The remaining task-state write atomicity failure remains a separate production-path investigation.


## 16-bit task-gate stack expectation correction — 2026-12-25

Follow-up inspection of `read_incoming_task_state16` and `IncomingTaskState16::decode` confirms that the active stack pointer is read from TSS offset 26. Offset 2 is the CPL0 privilege-stack pointer and is not used as the current task's ESP during this task-gate entry. The 386 model deliberately loads upper GPR halves as ones, so the test's current ESP is `0xffff6000`; the attempted word push faults at `0xffff5ffe`. The fixture now expects CR2 `0xffff5ffe` and verifies ESP remains `0xffff6000` after the failed write.

The earlier local log recorded CR2 as decimal 4294926334 (`0xffff5ffe`). A previous handoff note contained a different decimal/hex observation; the current correction is based on the actual supplied run and source-level TSS offsets. Re-run the 16-bit task-gate test to validate. No production implementation changed.


## Task-gate expectation correction — 2026-12-25

- Commit `271408430fc38c80ca474eebe9eb26d1511b1284` changes the 16-bit task-gate error-code test's outgoing 32-bit TSS access-byte expectation from `0x89` to `0x8b`. An IDT task-gate nested switch leaves the outgoing task busy; the incoming 16-bit TSS becomes busy (`0x83`). This is test-only.
- **Validation is pending.** The GitHub source interface cannot execute the local Cargo test binary, and no CI was triggered. Run both exact tests locally:
  - `cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime task_gate_error_code_push_page_fault_keeps_incoming_task_active -- --exact` (use the actual full module-qualified test name shown by the test inventory if this filter does not match).
  - `cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime task_gate_16_bit_error_code_push_page_fault_keeps_incoming_task_active`
- Next production-path investigation remains `task_state_write_preflights_all_pages_before_mutating_first_page`. Source inspection shows `write_task_state32` currently writes dynamic TSS fields one at a time through `write_linear_bytes_for_access`; each field is individually preflighted, but the entire set is not. The shared `write_linear_regions_for_access` helper already preflights translations/backing for all supplied regions before committing any bytes. Review whether batching the dynamic fields through that helper is architecturally correct, then add/retain focused regression coverage. Do not claim the pair or preflight fix validated until fresh local output exists.


## Outgoing TSS write preflight and static-field correction — 2026-12-25

Commit `23b469e5db8a037415b305581a81e5845a50a66d` changes both outgoing task-state writers:
- `write_task_state32` and `write_task_state16` now collect all dynamic TSS field regions and pass them together to `write_linear_regions_for_access`. That helper validates every translation/backing range before committing any region, satisfying the existing all-pages-preflight regression contract.
- The outgoing save no longer writes the LDT selector (32-bit TSS offset 96; 16-bit TSS offset 42). The 80386 manual classifies the LDT selector as static/read-only during task switches; the 80286 manual likewise identifies the LDT selector and privilege-stack pointers as static. `stage_current_task_state` no longer stages these selectors as outgoing dynamic state.
- Existing 16-bit and 32-bit save tests now verify the pre-existing LDT selector is preserved rather than overwritten. CR3, backlink, privilege stacks, I/O-map metadata, and reserved bytes remain untouched by outgoing save.

**Important semantic distinction:** Intel's manuals document that task switching writes the outgoing TSS and that a page fault can occur during that access, but they do not promise transaction-wide rollback of earlier TSS stores. The all-regions-before-commit behavior is the runtime's current explicit memory-operation/preflight contract, asserted by `task_state_write_preflights_all_pages_before_mutating_first_page`; do not describe it as a hardware-guaranteed x86 atomicity rule. Revisit this policy if later differential testing demonstrates different real-CPU partial-write behavior.

Validation is pending. User has validated both task-gate error-code tests after commit `aaf00ee` (1/1 each). The new task-state implementation commit has not yet been built or tested locally, and no CI was triggered. Next run:
- `cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::task_state_write_preflights_all_pages_before_mutating_first_page" -- --exact`
- `cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::outgoing_16_bit_task_save_writes_dynamic_fields_only" -- --exact`
- `cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::current_task_save_writes_architectural_state_and_preserves_reserved_bytes" -- --exact`
- Then run the full `cpu::tests` suite (or full runtime test suite) and report the actual result. Preserve the existing warning inventory; do not blanket-suppress warnings.


The follow-up test-only commit `4fc49b7c6c28bd6ac42b2d5fae423292bde876a9` adds `task_state16_write_preflights_all_pages_before_mutating_first_page`, covering the same all-pages-preflight behavior for a 16-bit TSS crossing a page boundary. This test is also pending local execution.


## Validation update — outgoing task-state preflight — 2026-12-25

User pulled through `6807032` and ran the four focused tests:
- `task_state_write_preflights_all_pages_before_mutating_first_page`: PASS.
- `task_state16_write_preflights_all_pages_before_mutating_first_page`: PASS.
- `outgoing_16_bit_task_save_writes_dynamic_fields_only`: PASS.
- `current_task_save_writes_architectural_state_and_preserves_reserved_bytes`: initially FAILED only because its old CR3 assertion expected `0x12345000`; actual value was `0xA5A5A5A5`, which correctly reflects preservation of the static CR3 field in a TSS initialized with `0xA5` bytes.

Commit `d462ea7ee4c83896d7861d6d125e48165760cd5b` updates that assertion to expect `0xA5A5A5A5`. This is a test expectation correction only; no production code changed in that commit. **The corrected fourth test has not yet been rerun.** The build reports 23 warnings, including unreachable patterns and unused/dead-code warnings; no compilation errors. No CI was triggered.

Next: pull `runtime/v0-bootstrap`, rerun the corrected `current_task_save_writes_architectural_state_and_preserves_reserved_bytes` test, then run the full runtime test suite. If green, proceed with the remaining task-switch audit; do not infer full task-switch correctness from these focused save/preflight tests alone.


