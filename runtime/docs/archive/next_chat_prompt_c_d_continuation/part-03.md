## 2026-12-24 continuation — final VM86 RETF read/commit audit

- Added a page-fault atomicity regression for the VM86 far-return path. It places the first operand-sized slot at the end of a 16-bit stack window and makes the wrapped CS slot unmapped; expected behavior is a page fault with ESP/EIP unchanged.
- The new VM86 path now obtains both IP/EIP and the full operand-sized CS slot through `read_stack_frame`, computes the final stack pointer only after target state is prepared, and commits ESP once. The test is specifically intended to catch a future reintroduction of incremental POP side effects.
- Note: the test's page mapping and expected CR2/error code are source-fixture assumptions until Cargo tests run. Do not report it as passing.
- VM86 far CALL still has a separate target-offset validation path; compare its real/VM86 semantics with the RET behavior in a later pass rather than assuming they share the same protected-mode checks.


## 2026-12-24 — Phase C/D source-audit freeze checkpoint

### Checkpoint decision

The current source-only audit pass is frozen at this commit. Do not continue adding speculative CPU changes before the deferred validation pass. This is an implementation/audit checkpoint, **not** a claim that Phase C/D are architecturally complete or validated.

### Final RETF audit findings and corrections

The Intel 80386 RET operation pseudocode (1986 Programmer's Reference Manual, RET entry, printed pp. 378–380; online PDF lines 11909–12040) was compared directly with `execute_far_return`. The operation pseudocode is more specific than the prose summary/Table 6-3, and the two contain some precedence/exception-label differences. Current code follows the explicit operation sequence for descriptor ordering, while retaining the Table 6-3-style #SS mapping for a not-present outer SS pending resolution of the manual's #SF/#NP discrepancy.

- Return CS descriptor: validate descriptor class, then DPL/privilege, then presence. The earlier implementation checked presence before DPL; this hid #GP behind #NP when both were invalid. Reordered.
- Outer SS descriptor: validate selector RPL against return-CS RPL, then writable-data type, then descriptor DPL, then presence. The earlier implementation checked type, presence, then combined privilege, which was not the operation pseudocode order. Split the existing validation helpers into explicit steps.
- Added `far_return_code_dpl_fault_precedes_not_present` and `far_return_outer_ss_selector_rpl_is_checked_before_descriptor_type`; renamed/updated the SS DPL-vs-presence regression to reflect the corrected order.
- **Known Intel manual conflict:** RET operation pseudocode says a not-present outer SS raises #NP; Table 6-3 labels SS-not-present as Stack Fault (#SF). The runtime currently emits `GuestFault::StackSegment` (#SS), consistent with Table 6-3 and existing behavior. Do not silently change this until the project chooses and documents a hardware-evidence policy. This is an explicit unresolved acceptance item.
- RET imm16 locates the saved outer ESP:SS pair after the immediate parameter block, but the immediate does **not** get added to the saved outer ESP. It advances the current/inner stack to locate the pair; then the saved outer ESP is restored exactly. Removed the incorrect `new_esp + extra` behavior and updated both 16-bit and 32-bit outer-return tests. The earlier handoff/test name claiming the saved outer ESP was adjusted was incorrect and is superseded.
- The protected RETF frame layout remains operand-sized: IP/EIP slot plus operand-sized CS slot (4+4 bytes for 32-bit, 2+2 for 16-bit). 32-bit CS high word is discarded. The outer pair follows that base frame plus immediate bytes.
- Full outer frame segment-limit preflight remains non-paging and non-writing; actual saved ESP:SS reads occur after descriptor/selector order reaches that point. Descriptor accessed-bit writes remain deferred until the CS target limit check succeeds.

### Final VM86 far CALL/RETF audit findings

- Intel RET and CALL operation entries branch directly to real/VM86 CS:EIP loads; protected-mode descriptor-limit checks do not apply to those paths.
- VM86 far RET was changed in the previous checkpoint to read operand-sized IP:CS slots without incremental POP side effects, then commit ESP once. The 32-bit CS slot is four bytes and its upper half is discarded. An out-of-range 32-bit EIP is loaded directly; the next instruction fetch handles it.
- The VM86 far CALL path still called `validate_code_offset`, incorrectly applying a protected-mode-style 64 KiB segment limit. Removed that check so VM86 far CALL directly loads CS:EIP, matching the RET path and the manual's real/VM86 operation branch.
- Added `vm86_32_bit_far_call_loads_eip_without_protected_limit_check`; its target EIP is 0x10000 and the target linear page is mapped in the fixture. Its expected stack memory offsets were corrected to SS base + 0xF8/+0xFC. This test is still source-only.

### Source regressions in the frozen checkpoint

Recent return-path coverage includes:
- `iret_flags_restore_respects_cpl_iopl_operand_size_and_rf`
- `vm86_32_bit_iret_restores_eip_cs_eflags_and_keeps_vm86_mode`
- `far_return_same_level_32_bit_operand_consumes_full_cs_slot`
- `far_return_16_bit_outer_immediate_skips_parameters_before_saved_stack_pair`
- `far_return_outer_frame_stack_limit_fault_precedes_return_cs_descriptor_fault`
- `far_return_code_dpl_fault_precedes_not_present`
- `far_return_outer_ss_selector_rpl_is_checked_before_descriptor_type`
- `far_return_outer_ss_dpl_fault_precedes_not_present`
- `far_return_to_outer_privilege_restores_saved_stack_without_adjusting_it`
- `vm86_32_bit_far_return_consumes_operand_sized_cs_slot_and_immediate`
- `vm86_32_bit_far_return_loads_eip_without_protected_limit_check`
- `vm86_far_return_second_slot_page_fault_preserves_original_esp`
- `vm86_32_bit_far_call_loads_eip_without_protected_limit_check`

All above are source regressions only. None have been compiled or executed.

### Remaining explicit audit/acceptance items

1. Resolve RETF not-present outer SS exception-label conflict (#NP in operation pseudocode vs #SF in Table 6-3); retain current #SS until an evidence-based decision is made.
2. Inject faults into descriptor accessed-bit writes. Establish whether SS-before-CS accessed-bit writes can leave a partial memory side effect and whether that ordering matches 80386 behavior.
3. Verify page-fault precedence/partial commits while reading saved outer stack slots and GDT/LDT descriptors, including cross-page descriptor reads and writes.
4. Revisit IRET EFLAGS masks, VM86 16/32-bit frames, and descriptor accessed-bit sequencing after tests expose fixture/runtime behavior.
5. Revisit VM86 far CALL stack-write atomicity and the newly added >64 KiB EIP regression.
6. Retain the unresolved 16-bit TSS upper-GPR-half behavior: current 0xffff fill is emulator policy, not proven deterministic hardware state.
7. Revisit task-gate simultaneous-invalid conditions and incoming task TSS/LDT page-fault context after the return-path suite.
8. Complete the remaining exception-return EIP, EXT/IDT error-code, privilege-stack, VM86-frame and triple-fault review.
9. Validate every new test fixture. Some may need correction once compiled; do not assume test names or assertions prove correctness.

### Frozen progress (honest estimates)

| Phase | Source implementation estimate | Validation | Product proof |
|---|---:|---:|---:|
| A — Task switching | 100% | 0% | — |
| B — Paging | 100% | 0% | — |
| C — Exceptions / interrupts | 90% | 0% | — |
| D — CPU instructions | 85% | 0% | — |
| E — Differential verification | 0% | 0% | — |
| F — Retail gameplay | 0% | 0% | 0% |

These percentages are planning estimates, not measured coverage. A/B source estimates do not imply validation. Phase C/D are not cleared for release or gameplay.

### Validation gate / next session

- Implementation is frozen here to preserve a stable validation target.
- Do not run `cargo fmt`, `cargo test`, `cargo build`, runtime probes, differential verification or CI until the user explicitly starts the validation phase and supplies/authorizes the planned free DeepSeek run.
- First validation pass should be diagnostic-only: `cargo fmt --check`, `cargo test`, `cargo build`; capture exact failures, do not let the agent rewrite files autonomously. Review each finding before changing source.
- Preserve branch `runtime/v0-bootstrap`; never touch `main`; never reset/rebase/force-push/discard user work; every commit message ends `[skip ci]`; no CI before 2027-01-01.
- Latest checkpoint is intended to be the clean handoff point. Start the next session by reading all handoff files and this freeze section, then verify remote HEAD before any work.
- Separate MFC42 `_EH_prolog` research remains unresolved and is not changed by this CPU audit checkpoint.


## 2026-12-24 validation continuation — after DeepSeek quota exhaustion

### Repository checkpoint

- Branch: `runtime/v0-bootstrap`.
- Parent checkpoint at start of this continuation: `c0b8761b76dd69c320db40c80a9db30a4d5c65e9` (commit message: `some incomplete`). This user-created commit contains the large CPU source/test-module cleanup and paging fixture corrections. Do not rewrite or amend it.
- The working tree represented by the remote branch was inspected directly. No changes were made to `main`.

### Validation evidence carried forward from the user's DeepSeek run

- `cargo build --message-format short`: exit 0 (production build succeeds).
- `cargo test paging::tests`: 11 passed, 0 failed after the large-page fixture corrections.
- `cargo test --no-fail-fast`: last recorded full run was 477 passed, 153 failed (630 total); failures were in CPU tests. This count predates the raw-fault test-harness corrections below and must not be presented as the current post-edit result.
- `cargo fmt --check`: still failing at the last recorded run; formatting has not been applied.
- No CI was triggered. No retail runtime or differential verification was performed.

### Source-level correction in this continuation

Several tests were asserting `pending_guest_fault` after calling `Cpu::step`. That API intentionally consumes the pending fault and attempts architectural exception delivery through the guest IDT, so it is the wrong entry point for tests whose purpose is to inspect the raw fault produced by one instruction. Changed the following tests to use `step_inner_unchecked` and retain assertions on the typed pending fault and unchanged EIP:

- `aam_zero_radix_raises_guest_divide_error`
- `bound_register_operand_and_arpl_real_mode_raise_invalid_opcode`
- `decoder_rejects_fifteen_prefix_bytes_without_an_opcode`
- `protected_mode_use16_rejects_sixteenth_instruction_byte_past_ffff`
- `x87_instruction_raises_nm_when_cr0_ts_is_set`
- `x87_instruction_raises_nm_when_cr0_em_is_set`

The AAM and BOUND/ARPL tests now assert the actual initialized entrypoint EIP (`mapped.entrypoint_va`) rather than zero. The x87 tests assert the typed `DeviceNotAvailable` fault instead of depending on an error string produced by exception-delivery failure. These are test-harness corrections, not a claim that the corresponding CPU behavior has passed validation.

**Important:** these six test changes have not been compiled or executed in this continuation. No `cargo fmt`, `cargo test`, or `cargo build` was run after them. The last measured full-suite result remains 477/630, 153 failures.

### Remaining work / next actions

1. Obtain a local checkout/build environment and rerun `cargo fmt --check`, `cargo build`, and the full `cargo test --no-fail-fast` suite. Do not infer post-edit test counts.
2. Triage remaining CPU failures in groups: bounded guest-memory/stack fixtures, stale EIP expectations, descriptor/task-switch fault precedence, x87 state/operand handling, VM86 and control-register instructions.
3. Fix only failures whose root cause is established. Keep production memory bounds and architectural fault behavior intact; do not weaken tests to force green results.
4. Run targeted tests after each repair batch, then the full suite. Keep exact command output, exit codes, warnings and failing test names in the handoff.
5. Resolve the previously listed Intel 80386 acceptance items (RETF not-present outer SS #NP/#SF documentation conflict, accessed-bit write partial effects, descriptor/page-fault ordering, 16-bit TSS upper-GPR policy, task-gate collision precedence, IRET/VM86 and triple-fault paths).
6. Update this handoff after each meaningful session. All new commits must end in `[skip ci]`; never touch `main`; no CI before 2027-01-01; no reset/rebase/force-push/discard of user changes.

### Progress snapshot (not release readiness)

| Area | Implementation estimate | Validation evidence |
|---|---:|---|
| A — task switching | 100% source | Not fully validated; full suite still has failures |
| B — paging | 100% source | 11/11 paging tests passed in the recorded targeted run |
| C — exceptions/interrupts | 90% source | Not validated; full suite still has failures |
| D — CPU instructions | 82% source | Not validated; full suite still has failures |
| E — independent differential verification | 0% | Not started |
| F — retail menu/gameplay proof | 0% | Not achieved |
| Build | — | Last recorded build passed |
| Formatting | — | Last recorded `cargo fmt --check` failed |
| Full test suite | — | Last recorded 477 passed / 153 failed, before the six test-harness edits |

These are scope estimates, not measured correctness. Do not label Phase C/D complete, and do not treat a successful build or paging-only test run as proof of gameplay readiness.


## 2026-12-24 continuation — stale linear-EIP assertions

A second fixture-only batch corrected 12 tests that still expected instruction-relative offsets in `CpuState::eip`, even though the default test image starts at `mapped.entrypoint_va == 0x0040_1000` and the initial flat CS base is zero. The implementation's EIP is therefore the linear guest offset/VA in these fixtures, not a zero-based byte count. Updated only the final EIP assertions to `mapped.entrypoint_va + instruction_length` in:

- `arpl_raises_destination_rpl_only_when_source_is_higher`
- `accumulator_sign_extension_instructions_cover_16_and_32_bit_forms`
- `bit_test_and_modify_register_forms_set_only_carry`
- `bsf_bsr_find_bit_indices_and_preserve_destination_on_zero`
- `decimal_adjust_instructions_update_accumulator_and_documented_flags`
- `legacy_segment_push_pop_supports_operand_size_and_ss_load`
- `push_pop_fs_gs_honor_operand_size_and_restore_stack`
- `pusha_popa_round_trip_16_and_32_bit_register_sets`
- `sahf_lahf_transfer_only_documented_status_flags`
- `setcc_covers_all_conditions_and_preserves_eflags`
- `segment_override_prefix_is_ignored_by_nop`
- `ff_push_rm_uses_operand_width_and_stack_helpers`

This does not alter production CPU code. These fixture corrections have not been compiled or executed; do not subtract them from the recorded 153 failures until a fresh full test run confirms the result. Continue checking each EIP assertion individually where tests deliberately install a nonzero CS base or explicitly exercise VM86/USE16 semantics.


## 2026-12-24 continuation — LAR access-rights result layout

- The validation failure in `lar_lsl_load_access_rights_and_effective_limit_from_gdt` exposed a production bug, not a stale fixture. The test expects the 32-bit LAR result mask `00FxFF00h`, as specified by the 80386 PRM: descriptor access byte in bits 8–15, descriptor AVL/L/D-B/G flags in bits 20–23, and bits 19–16 undefined. The implementation had shifted the descriptor flag nibble into bits 16–19.
- Corrected the LAR result assembly to shift `descriptor.flags & 0x0f` by 20. The existing LAR/LSL regression checks the resulting value and the LSL limit separately; no production behavior outside LAR result formatting was changed.
- Evidence: Intel 80386 Programmer's Reference Manual §6.3, LAR description says the second descriptor doubleword is masked by `00FxFF00h` (https://css.csail.mit.edu/6.858/2012/readings/i386.pdf#page=124; https://www.ardent-tool.com/CPU/docs/Intel/386/manuals/prref386/LAR.htm). The modern Intel instruction reference explicitly maps AVL/L/D-B/G to bits 20–23 (https://intel.github.io/SDM/instruction/LAR.html).
- This production correction is source-only in this session: it has not been compiled or tested. Do not mark the LAR regression as passing until a fresh targeted test run confirms it.


## 2026-12-24 continuation — MOVSX 16-bit destination assertion

- The recorded failure in `movzx_and_movsx_extend_byte_and_word_operands` was a malformed test assertion, not a production MOVSX defect. The instruction is `66 0F BF C2` (`MOVSX AX, DX`): it sign-extends the 16-bit source into a 16-bit destination, then writes AX while preserving EAX[31:16]. The test masked EAX with `0xffff` but compared that 16-bit result against `0xffff8001`, which can never be correct.
- Corrected the assertion to check the complete EAX value `0xffff8001`, which verifies that the upper half remains preserved from the preceding 32-bit MOVSX/MOVZX sequence and the final 16-bit destination write does not clear it.
- This is a test-only correction and remains uncompiled/unexecuted. No test pass is claimed.


## 2026-12-24 continuation — reconcile duplicate LAR decode and regression expectations

- Re-read the current `runtime/src/cpu.rs` at the latest remote HEAD rather than relying only on the prior DeepSeek notes.
- Found two `0x02 | 0x03` LAR/LSL arms in the same `0F` secondary-opcode match. The first arm is the active implementation and correctly formats LAR as `(access << 8) | ((flags & 0x0f) << 20)`, while preserving descriptor-read page faults and handling the documented descriptor classes. The later duplicate arm was unreachable and retained stale, weaker logic. Removed only that duplicate arm; the earlier active implementation remains unchanged.
- Corrected `lar_lsl_load_access_rights_and_effective_limit` to expect `0x00c0_9200` for access byte `0x92` and descriptor flag nibble `0x0c` (AVL/L/D-B/G in bits 20–23). Also corrected its final EIP expectation to `mapped.entrypoint_va + 9`, consistent with the test image's `0x0040_1000` entrypoint and flat initial CS.
- This is a source/test-fixture correction based on direct inspection; it has **not** been compiled or executed in this session. Do not count the LAR test as passing or reduce the recorded 153 failures without a fresh test run.
- Validation status remains: last recorded full suite 477 passed / 153 failed before subsequent source/test edits; last recorded `cargo build` passed; last recorded `cargo fmt --check` failed; paging-only suite previously passed 11/11. These are historical measurements, not current post-edit results.
- Next: obtain a local checkout and run formatting/build/full tests; triage remaining failures from current output. Keep all architectural uncertainty explicit, do not weaken tests, and preserve `runtime/v0-bootstrap` / `[skip ci]` / no-CI-before-2027-01-01 restrictions.

## 2026-12-24 continuation — remove stale duplicate 0F opcode arms

- A wider source audit of the `0F` secondary-opcode dispatch found more duplicated top-level match arms left behind by earlier implementation edits. Later copies of BSWAP (`0xC8–0xCF`, two stale copies), SETcc (`0x90–0x9F`), LSS/LFS/LGS (`0xB2/0xB4/0xB5`), MOVZX/MOVSX (`0xB6/0xB7/0xBE/0xBF`) and BSF/BSR (`0xBC/0xBD`) were unreachable because an earlier arm already matched each opcode.
- Removed the six later duplicate blocks and retained the first active implementation for each opcode. The retained LSS/LFS/LGS path raises typed #UD for register operands and reads the full far pointer before destination commit; the retained MOVZX/MOVSX path handles byte/word source widths and operand-size destination writes; the retained BSF/BSR path preserves the destination on zero input. BSWAP and SETcc retained paths are equivalent to the removed copies.
- This is dispatch cleanup, not a claim of newly implemented instruction behavior: Rust's earlier match arms already shadowed the removed copies. It should eliminate unreachable-pattern noise for these cases, but no compiler run was performed to measure warning changes.
- Source-only and uncompiled/unexecuted. No `cargo fmt`, `cargo test`, `cargo build`, runtime probe, differential verification or CI. The last recorded full-suite measurement remains 477 passed / 153 failed before later edits.
- Next: validate this source on a local checkout, then continue with evidence-based test triage. Do not weaken architectural tests or memory bounds to force green results.

## 2026-12-24 continuation — correct x87 regression fixtures

- Audited the remaining named x87 failures against the current instruction encodings and the `FpuState` stack model. Six failures were explained by test-fixture/assertion defects rather than a demonstrated production x87 defect:
- `x87_fimul_dword_integer_uses_signed_memory_operand`: changed the FIMUL memory operand from `[EAX]` (which contained the IEEE-754 bits for 1.5 and was therefore interpreted as a huge signed integer) to `[EAX+4]`, where the fixture stores integer 4. Updated the expected instruction-end EIP for the one-byte-longer ModR/M+disp8 encoding.
- `x87_ffree_marks_selected_register_empty_without_moving_top`: after FFREE ST(1), logical depth is reduced, so `st_index(1)` correctly rejects index 1. The test now checks the freed physical tag slot directly using `(TOP + 1) & 7` instead of calling a depth-checked read helper.
- `x87_fucomp_sets_condition_codes_and_pops_once`: with pushes 5.0 then 2.0, ST(0)=2 and ST(1)=5. FUCOMP compares ST(0) against ST(1), so C0 must be set for less-than. Corrected the test's expected condition bits.
- `x87_fnsave_frstor_round_trip_restores_environment_tags_and_registers` and `x87_fnsave_frstor_support_16_bit_environment_layout`: swapped the DD /4 and DD /6 ModR/M bytes so the first instruction is FNSAVE and the second is FRSTOR. The previous fixtures encoded FRSTOR first, loading zero-initialized state before saving.
- `x87_fstp_page_fault_does_not_pop_the_source_register`: changed the test to call `step_inner_unchecked`, because it is asserting the raw #PF and atomic no-pop behavior. `Cpu::step` consumes the pending fault and attempts guest IDT delivery, so it is not a valid raw-fault inspection API.
- These are test-only corrections. No production x87 semantics were changed. The edits have not been compiled or executed; do not mark these tests as passing until targeted and full Cargo runs confirm them. The historical full-suite result remains 477 passed / 153 failed before these edits.
- Next: validate the corrected fixtures, then inspect remaining x87 state serialization and task/descriptor/privilege failures from fresh test output rather than guessing.

## 2026-12-24 continuation — correct DC FCOMP comparison fixture

- Corrected `x87_dc_fcomp_compares_st0_with_sti_and_pops_once`: FCOMP compares ST(0) against its source operand and then pops ST(0). The old fixture pushed 2 then 3, making ST(0)=3 and ST(1)=2 while incorrectly expecting the less-than condition. It now pushes 3 then 2, so ST(0)=2 < ST(1)=3, expects C0=1, and verifies the remaining ST(0) is 3 after the pop.
- This follows the 80387 Programmer's Reference Manual §4.5.1–4.5.2: FCOM compares the stack top with its source, and FCOMP performs the same comparison before popping. References: https://www.bitsavers.org/components/intel/80386/231917-001_80387_Programmers_Reference_Manual_1987.pdf#page=91 and https://www.dosdays.co.uk/media/intel/231917-001_80387_Programmers_Reference_Manual_1987.pdf#page=91.
- Test-fixture-only correction; no production x87 comparison code changed. Uncompiled/unexecuted. No test pass is claimed.

## 2026-12-24 continuation — make privileged-instruction regressions assert architectural outcomes

- Several remaining control-register/system-instruction tests were checking diagnostic error strings after calling `Cpu::step`. When the instruction raises a typed guest fault, `Cpu::step` consumes it and attempts architectural IDT delivery; tests that intend to inspect the instruction's raw fault must use `step_inner_unchecked` and assert `pending_guest_fault` plus restart EIP.
- `lgdt_and_lidt_fail_closed_as_privileged_operations` was itself invalid: `Cpu::new` starts at CPL0, where LGDT/LIDT are permitted. Replaced it with a ring-0 success regression that loads both GDTR and IDTR from a six-byte pseudo-descriptor. Existing `lgdt_and_lidt_reject_nonzero_privilege_level` covers the CPL3 #GP case.
- Updated `invlpg_rejects_register_operand` to assert typed #UD; `mov_cr3_preserves_cache_bits_and_rejects_reserved_bits` and `mov_cr0_rejects_paging_without_protected_mode` to assert typed #GP(0); `ltr_rejects_non_available_tss_descriptor` to assert #GP(0x18); and `mov_ds_rejects_selector_outside_gdt_limit` to assert #GP(0x10). These preserve the intended architecture and no longer depend on host-facing exception-delivery text.
- These are test-harness/fixture corrections; production instruction handlers were not changed. All edits are uncompiled/unexecuted. Do not claim they pass until targeted and full Cargo runs confirm them.
- Next: fresh validation is still required. The last measured full suite remains 477 passed / 153 failed before these corrections; `cargo fmt --check` was last recorded failing and `cargo build` last recorded passing.

## 2026-12-24 continuation — align task-gate busy-target regression with #GP precedence

- Rechecked `task_gate_validation_reports_idt_and_target_tss_faults` against the earlier task-switch audit. Its present+busy TSS target case still expected `InvalidTss(0x18)`, contradicting the Intel 80386 Table 7-1 / §9.8.13 rule already applied in the implementation and covered by `idt_task_gate_to_busy_tss_raises_general_protection`: switching to an already-busy TSS target raises #GP(selector).
- Corrected only that assertion to `GeneralProtection(0x18)`. The not-present TSS case remains #NP(0x18), preserving the present-before-BUSY precedence check.
- Test-only expectation correction; no task-switch production code changed. Uncompiled/unexecuted; do not claim the test passes without validation.

## 2026-12-24 retail boot-probe audit — MFC42 CRT tail-jump boundary

Evidence received from `recoil-boot-logs/20261224-171104`:

- Branch `runtime/v0-bootstrap`, HEAD `d1f8b1a77ef5852c84d33da612d05f613ee2be4f`; clean tracked tree, only generated log directory untracked.
- Release build succeeded with Rust 1.100.1 / Cargo 1.100.1.
- Recoil.exe SHA-256: `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`.
- MFC42.DLL SHA-256: `f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1`.
- Guest execution loaded MFC42 and reached `MSVCRT.dll!memset`, then stopped before framebuffer creation.
- Trace: `ret=0x5f4076fb args=[0, 256, 1598864936]`; the final value is `0x5f4cbe28`. The provider rejected it as an oversized count. Do not relax the 256 MiB guard.

### Source-level root cause and correction

Reviewed `runtime/src/cpu.rs::invoke_provider_boundary`. For an indirect import thunk using `FF 25 [IAT]` (tail JMP), the thunk inherits the caller's return address at [ESP]. The dispatcher pops that return address, leaving ESP pointing at argument 0. The old code then incorrectly advanced the argument base by another four bytes and also added another four bytes to return cleanup. That shifted all extracted arguments and double-consumed stack space. The observed `memset` vector is consistent with this one-dword shift: expected argument order was destination, fill byte, count; the trace began with the next two arguments and the destination in the count slot.

Committed source correction:
- Tail-jump provider argument base is now the post-pop ESP, identical to the normal CALL path's argument-0 base.
- Removed the extra four-byte tail-jump cleanup. The return address is already consumed by the pop. Cdecl leaves arguments for caller cleanup; stdcall removes only its declared argument bytes.
- Added `indirect_iat_tail_jump_memset_reads_arguments_and_preserves_cdecl_stack`, which exercises a real synthetic FF 25 thunk, verifies the memset destination contents and return value, and asserts the cdecl caller still owns argument cleanup.
- Commit: `3b35f3398692d4fc43b8fcd47068253f6576fea2` — `fix: correct tail-jump provider argument frame [skip ci]`.

The boot runner now enables `RECOIL_CF_TRACE=1` as well as API/EIP/DirectDraw/window/menu traces:
- Commit: `ce54abd23cc2bc0dc54165bec2551aa82ab5b4c7` — `chore: capture guest control-flow trace in boot probe [skip ci]`.

### Validation status — do not overstate

- The original release build passed at the pre-fix HEAD.
- The new production correction and regression test have **not** been compiled or executed in this environment.
- The boot probe has **not** yet been rerun after the correction.
- No framebuffer was produced by the first probe.
- Next validation must run the targeted new test, the existing indirect-IAT call/jump tests, `cargo fmt --check`, the full runtime test suite and release build. Only after those pass should the controlled boot probe be rerun with the same executable/DLL hashes.
- If the probe advances, use the next exact failure as the next audit boundary. Do not claim MFC attach, InitApplication, AfxWinMain, Recoil InitInstance, menu or gameplay completion until trace evidence demonstrates each.

### Additional handoff integrity finding

The remote `NEXT_CHAT_PROMPT.md` blob currently begins with Rust source (`//! Deliberately small x86 bootstrap interpreter...`) and is about 1.36 MB, rather than being a Markdown handoff. Treat it as malformed; the canonical readable handoff is `NEXT_CHAT_PROMPT_C_D_CONTINUATION.md`. A concise root handoff is being restored to point at the canonical Phase C/D audit and runtime README.


The repository validation runner `recoil-validation.fish` now defaults to four focused provider-boundary regressions before broad checks: the new tail-jump memset test, existing indirect IAT JMP/controlfp, indirect IAT CALL/cdecl, and stdcall cleanup. Use `fish ./recoil-validation.fish` from repo root; it writes timestamped logs under `recoil-validation-logs/`. Commit `36c8b873b14dfd81b963c917473bb952ecdf90bd`.


## Validation evidence — 2026-12-24 17:37 IST

Validation archive `20261224-173713.tar.gz` was captured on branch `runtime/v0-bootstrap`, HEAD `d3a7a349e33c87e0f39318d79df0ce4387892bda`, with tracked tree clean and upstream equal. The corrected runner successfully emitted per-stage logs. Results:

- All four focused provider tests passed individually: tail-JMP memset argument/stack regression, indirect-IAT JMP/controlfp, indirect-IAT CALL/cdecl, and stdcall provider cleanup.
- `cargo fmt --manifest-path runtime/Cargo.toml --check` failed. Rustfmt reported 979 diff blocks across four files: `runtime/src/cpu.rs`, `runtime/src/main.rs`, `runtime/src/paging.rs`, and `runtime/src/task.rs`. Do not run `cargo fmt` blindly yet; inspect toolchain/version and formatting policy before applying a broad rewrite.
- Full `cargo test --manifest-path runtime/Cargo.toml` failed: 513 passed, 118 failed, 0 ignored. Failures span CPU tests and include guest-memory write-permission/range errors, segment/stack behavior, fault delivery, task switching, and instruction semantics. This is not isolated to the provider-thunk tests. The log does not establish whether these failures predate the tail-JMP fix; do not attribute them to that fix without a baseline comparison.
- `cargo build --manifest-path runtime/Cargo.toml` passed (dev profile).
- Summary: `TARGET_FAILURES=0`, `BROAD_FAILURES=2`.

The runner had one remaining logging defect: top-level header calls still used the old one-argument `log_line` form after the helper was changed to take explicit destination and line arguments. That created untracked files named `RECOIL VALIDATION RUN` and `DATE: ...`, and omitted those header lines from the master log. Fixed in commit `064c0309caa77179065e661cad06df2a0a490252`; this follow-up has not yet been run locally. Next action: pull the latest branch and rerun the validation script to verify clean log creation, but do not use this rerun as a substitute for investigating the 118 failing tests or formatting policy. Preserve generated evidence; do not delete user files automatically.

Do not run the retail boot probe until the full test suite and formatting policy are understood. No CI was triggered. All commits retain `[skip ci]`.


## Validation rerun — 2026-12-24 17:41 IST

Archive `20261224-174128.tar.gz` confirms the logging helper correction is effective: the current `run.log` contains its header and every validation stage emitted an individual log. The two oddly named untracked files `DATE: 2026-12-24T17:37:13+05:30` and `RECOIL VALIDATION RUN` were already present from the earlier defective run; this rerun did not create new timestamped equivalents. Branch and HEAD match upstream at `9147b1d28e615e03aeba0b515f95b6f7c40e2cbd`; tracked tree is clean.

Results repeat exactly: all four focused provider tests pass; full suite is 513 passed / 118 failed; `cargo fmt --check` fails with 979 rustfmt diff blocks across `runtime/src/cpu.rs` (926), `runtime/src/main.rs` (3), `runtime/src/paging.rs` (35), and `runtime/src/task.rs` (15); `cargo build` passes. Failure output is heterogeneous but dominated by `guest write is not permitted` at test fixture addresses, alongside segmentation, exception-delivery, task-switch and instruction tests. This does not by itself prove a single root cause.

The tail-jump fix commit `3b35f3398692d4fc43b8fcd47068253f6576fea2` has parent `d1f8b1a77ef5852c84d33da612d05f613ee2be4f`. Its production change is limited to indirect IAT tail-jump provider argument-base and stack cleanup, plus one regression test. Run the full suite and fmt check at the parent commit in a detached temporary git worktree to establish a true pre-fix baseline. Do not switch/reset the active branch, do not apply rustfmt broadly, and do not run the boot probe until the baseline comparison is complete.


## Pre-provider-fix baseline comparison — 2026-12-24

User ran the exact parent of the tail-jump provider correction in a detached worktree: `d1f8b1a77ef5852c84d33da612d05f613ee2be4f`. Baseline full test output: 511 passed, 119 failed, 0 ignored (630 tests total). Post-fix validation at `9147b1d28e615e03aeba0b515f95b6f7c40e2cbd`: 513 passed, 118 failed, 0 ignored (631 tests total). Comparing test names, the only failure removed is `cpu::tests::indirect_iat_jump_dispatches_controlfp_and_consumes_return_address`; there are no newly failing test names. The one additional test is the new tail-jump memset regression test, which passes. This strongly indicates the provider correction fixed the pre-existing indirect-IAT JMP failure and introduced no observed test regressions; the other 118 failures predate the correction.

Formatting baseline also fails. Both baseline and post-fix rustfmt logs contain exactly 978 diff blocks across the same four files: `runtime/src/cpu.rs` (926), `runtime/src/main.rs` (3), `runtime/src/paging.rs` (35), and `runtime/src/task.rs` (15). This is pre-existing formatting debt, not introduced by the provider correction. Do not run blanket `cargo fmt` without explicit review because it would rewrite a large amount of source.

Baseline evidence archive: `recoil-baseline-logs.tar.gz`. The baseline worktree was created detached at the parent commit; active branch was not switched. The test exit code was 101 and fmt exit code was 1 as expected for failing checks.

### Interpretation and next investigation

- Provider fix: validated by four focused tests and baseline comparison; one existing failing test is now passing, with zero new failing test names.
- Full suite: 118 failures remain and are confirmed pre-existing at the baseline.
- Formatting: 978 existing rustfmt diff blocks remain; defer broad formatting cleanup.
- Build: post-fix `cargo build` passed.
- Do not rerun the boot probe yet. Next audit should classify the 118 pre-existing failures into root-cause clusters using the full failure output, starting with shared fixture/memory setup errors, then segmentation/exception/task/instruction groups. Establish a small representative test per cluster and inspect production code versus fixture assumptions before changing behavior.


## Guest-memory failure-cluster inspection — 2026-12-24

After the baseline comparison, inspected current `runtime/src/cpu.rs` and confirmed the runtime's `GuestMemory` is a sparse set of separately bounded regions: the initial stack, explicitly mapped privilege-transition stack regions, TEB, CRT data, and heap. It does not currently expose a general low-address guest RAM region. The CPU linear read/write paths first test `GuestMemory::contains`; if false, they fall through to `MappedImage::read_va` / `write_va`, which only accept addresses within the PE image. The CPU test helper `image()` maps only a read-only executable `.text` section at RVA 0x1000 (preferred base 0x00400000), not a writable data or low-memory region.

The baseline log has 36 failures whose panic is explicitly `guest write is not permitted`. They divide into low addresses (e.g. 0x20, 0x120, 0x5000, 0x7000, 0x7004, 0x7efe, 0x3008) and stack-region boundary/out-of-range addresses (most often 0x7ffff000, also 0x7ffff100 and 0x8000dffc). With the common test constructor stack_top=0x7ffff000, GuestMemory maps [0x7ffef000, 0x7ffff000), so a direct access at 0x7ffff000 is one-past the mapped stack. These observations identify two concrete backing/fixture mismatches, not yet proof that all 36 should be fixed by expanding production memory.

Recommended investigation sequence (no implementation change made yet):
1. Separate tests that intentionally exercise real-mode/low linear memory from tests that incorrectly seed memory at the one-past stack pointer. Determine which need a general guest RAM backing region and which need corrected fixture ESP/stack setup.
2. Design bounded, explicit guest RAM mapping with overlap and overflow checks, preserving sparse-region safety. Do not make unmapped addresses silently writable.
3. Add tests for low-memory reads/writes, cross-region accesses, and unmapped rejection before changing CPU instruction paths.
4. Audit stack-boundary tests individually; do not enlarge the stack speculatively, because addresses above the declared stack top should remain invalid unless the test maps a separate stack region.

Baseline comparison is exact: baseline parent `d1f8b1a77ef5852c84d33da612d05f613ee2be4f` had 511 passed / 119 failed; post-provider-fix checkpoint had 513 passed / 118 failed. The only removed failure is `cpu::tests::indirect_iat_jump_dispatches_controlfp_and_consumes_return_address`; no previously passing test became failing. This supports treating all 118 remaining failures as pre-existing at that parent, not as regressions from the tail-JMP fix.


## Guest memory bounded-region implementation — 2026-12-24

The local status report at HEAD `5bdcd63` showed the branch clean against upstream except for generated, untracked artifacts: two oddly named files from the earlier validation-runner bug plus `recoil-boot-logs/` and `recoil-validation-logs/`. These are user evidence and must be preserved; do not delete or clean them as part of source work.

Implemented the first bounded guest-memory cluster in `runtime/src/cpu.rs`:

- Added an explicitly bounded 64 KiB low-memory RAM region at `0x00000000..0x00010000`, readable and writable through the same checked region helpers as the existing guest regions.
- `map_stack_region` now reuses that region when the requested stack range is wholly contained in low RAM; partial overlaps still fail closed.
- Extended the initial stack backing by one 4 KiB page above the supplied `stack_top`. The lower boundary remains unchanged, so this supports fixtures that seed a frame at the initial ESP without relaxing the lower stack guard.
- Added five focused tests: low-memory bounds/read-write, initial stack-top accessibility, preserved lower guard, low-memory stack-region reuse, and partial-overlap rejection.
- Added those five tests to the default focused stage in `recoil-validation.fish`.

Commits:
- `3dbb5cc7e4e2d148785660916d149b1b5dbd8944` — bounded low RAM and initial stack-top backing.
- `69b7027f9364977512b15cbda825208e43b426ea` — include the five memory regressions in the validation runner.

**Validation status:** These changes were authored through the GitHub repository interface and have not been compiled or executed locally. Do not call the memory cluster fixed until the five focused tests and full runtime suite have fresh passing output. No formatting was applied, no generated user logs were deleted, no branch switch/reset/rebase/force push was performed, and no CI was triggered.

Next: pull the commits, run `fish ./recoil-validation.fish`, and inspect all focused-test output first. If compilation fails, fix that before interpreting test failures. If focused tests pass, compare the full suite's remaining failures against the 118-failure pre-fix baseline; do not assume every prior memory-related test is resolved by the bounded region.


## Validation evidence and bounded low-memory follow-up — 2026-12-24 18:01 IST

Archive `20261224-180104.tar.gz` was captured at HEAD `78154b3219f237063f016277edded5e969857aad`, branch `runtime/v0-bootstrap`, tracked tree clean. All nine then-configured focused tests passed (four provider tests and five guest-memory tests). `cargo build` passed. `cargo fmt --check` failed as before. Full test suite improved from the post-provider checkpoint's 513 passed / 118 failed to 526 passed / 110 failed. Compared with the original pre-provider baseline (511 passed / 119 failed), the current run has 15 additional passes and 9 fewer failures. Failure-name comparison indicates 10 old failing tests no longer fail, with one newly failing test; one of the removed failures is the already-validated provider fix. The memory changes therefore resolved nine previously failing tests but introduced one regression.

The new regression is `cpu::tests::privilege_transition_16_bit_interrupt_frame_wraps_tss_stack_and_writes_frame`. It maps `0x1000 + 0x17000`, which partially extended beyond the original 64 KiB low-memory region and was rejected by the new overlap guard. Existing fixture `0x9000 + 0x10000` also requires low-memory coverage through `0x19000`. Corrected the bounded low-memory capacity to 128 KiB (`0x00000000..0x0001ffff`), moved the partial-overlap rejection test to `0x1f000 + 0x2000`, and added a regression for the `0x1000 + 0x17000` fixture. This preserves a hard upper bound and still rejects mappings that cross it.

Follow-up commits:
- `21066fcf4952b6efd2bea4b53ad9fb564e2b90ff` — extend bounded low memory to cover existing task/stack fixtures and add the large-fixture regression.
- `9a8a145aeb362489f8c6d45ac2b77b2c8ae35903` — include the new regression in the validation runner.

**Follow-up code is not yet compiled or tested.** Pull latest branch and rerun the validation script. Confirm the new tenth focused test passes, the previously failing 16-bit task/interrupt test is fixed, and the full failure count falls from 110 without new failures. Build and formatting status must be read from fresh output. Do not run the boot probe yet. The generated log artifacts and baseline worktree remain user evidence and must not be deleted.


## Validation follow-up — 2026-12-24 18:11 (+05:30)

Fresh validation archive: `20261224-181102.tar.gz`, captured on branch `runtime/v0-bootstrap` at HEAD `9c9a13318e3c132d1b112f7807514809133686f9`. The tracked worktree is clean and the branch is synced with `origin/runtime/v0-bootstrap`; preserve the listed untracked validation/boot logs and marker files.

Results:
- All 10 focused tests passed, including `large_low_stack_fixture_fits_bounded_low_memory`.
- The prior regression `privilege_transition_16_bit_interrupt_frame_wraps_tss_stack_and_writes_frame` now passes in the full suite.
- Full runtime suite: **529 passed, 108 failed** (previous run: 526 passed, 110 failed). This is a net improvement of 3 passes and 2 fewer failures; the broad suite is still not green.
- `cargo build`: passed (45 warnings; warnings include existing unreachable-pattern and unused-code warnings).
- `cargo fmt --check`: failed. Formatting debt remains substantial in `runtime/src/cpu.rs`; do not run whole-file formatting blindly because it may create large unrelated churn.
- No CI was triggered.

Next:
1. Keep the low-memory correction; do not reduce the 128 KiB bound or remove its regression tests.
2. Audit the remaining 108 failures by grouping shared causes and comparing against the previous baseline before changing CPU semantics. Prioritize a small coherent cluster, not scattered one-off expectation changes.
3. Resolve formatting debt separately and narrowly, with a diff review.
4. Do not run the retail boot probe yet; the full suite still has 108 failures. Preserve all untracked user logs.
5. Keep commits on `runtime/v0-bootstrap`, never touch `main`, and end every commit message with `[skip ci]`.



## CPU failure audit — 2026-12-24 follow-up

Reviewed the 18:11 validation failure bodies and the current `runtime/src/cpu.rs` implementation. This is a source audit, not a new test run.

### Segment-access cluster: do not change CPU semantics yet

The current source already routes decoded memory operands through:
- `checked_effective_address()`, which selects the explicit segment override or the ModR/M default SS/DS segment;
- `check_segment_access()`, which calls `SegmentCache::check_guest()` and raises typed guest faults;
- `read_rm32/read_rm8/write_rm32/write_rm8`, which use the checked linear address;
- `check_stack_access()`, which is used by push/pop helpers.

The 16-bit ModR/M decoder also sets `default_ss` for BP-based forms. Therefore the failures in `ebp_based_modrm_defaults_to_ss_segment`, `address_size_override_decodes_16_bit_bx_si_and_bp_forms`, `segment_override_selects_es_cache_for_modrm_access`, `modrm_memory_reads_and_writes_use_segment_cache_limits`, and `push_and_pop16_obey_ss_segment_limit` are not enough to establish a missing segment-check implementation. Their assertions look for the old literal text `segment limit violation`, while the current typed-fault path reports `protected-mode segment access fault: GeneralProtection(0)` or `StackSegment(0)`. Verify the pending fault and state atomicity before updating these tests; do not weaken or bypass the typed fault path merely to restore old error strings.

The test `unsupported_segment_override_is_not_silently_ignored` is also stale against the current implementation: ES override is explicitly supported by `checked_effective_address()`. Replace the obsolete expectation with a positive ES-override selection test that constrains ES and DS differently, and assert the selected segment's typed fault/result.

### Wider failure patterns observed

- Multiple tests expect a direct error or unchanged EIP but the current `step()` wrapper attempts architectural exception delivery. Tests that intend to inspect the first fault should use the unchecked single-step boundary and assert `pending_guest_fault`; tests of delivery should configure the relevant IDT/GDT gates and assert the delivered state.
- Several page-fault tests differ on error-code bits (e.g. actual `PageFault(2)` vs expected `PageFault(0)`). Audit access type, user/supervisor state, and present/write bits from the fixture before changing expected values.
- Several control-flow assertions compare EIP against a small raw offset while the current code-segment base is nonzero; inspect the intended CS-relative IP semantics before changing either implementation or expectation.
- Task-switch, descriptor, interrupt/IRET, VM86, and x87 failures remain separate clusters. Do not fold them into the segment-access patch.

### Next bounded implementation/test batch

1. Re-run only the segment-access tests after updating their assertions to the typed-fault contract; assert the exact `GuestFault`, EIP/ESP/register preservation, and correct SS/DS/override selection.
2. Replace the obsolete unsupported-ES-override test with a positive ES override test.
3. Run the focused segment tests and then the full suite; compare failure names against the 18:11 baseline (529 passed / 108 failed).
4. Only after this cluster is clean, choose one independent failure family (prefer page-fault error-code semantics or control-flow EIP expectations) and audit it separately.
5. Keep the full boot probe blocked until the broad suite shows no newly introduced regressions.

No runtime source or test code was changed in this audit because the local execution environment for this turn did not include a checked-out repository to compile and run. This is intentional: do not commit speculative CPU changes without fresh targeted-test evidence. The 18:11 archive's untracked user evidence remains preserved.

## Segment-access failure audit checkpoint (2026-12-24)

- Repository: `runtime/v0-bootstrap` at `98927012efb6a0ecde302d6a7b6c6ebe0a961aa9`, synced with `origin/runtime/v0-bootstrap` (0 ahead/0 behind). All pre-existing untracked evidence files/directories were preserved.
- Deliverable: `docs/SEGMENT_ACCESS_AUDIT.md` records the source-and-log audit of the segment-access failures from `recoil-validation-logs/20261224-181102/full-test.log` (529 passed / 108 failed).
- Confirmed: `SegmentCache::check_guest` returns typed faults (`GeneralProtection(0)` or `StackSegment(0)` for limit faults), `check_segment_access` formats `protected-mode segment access fault: {fault:?}`, and `step_inner`/`step()` consumes `pending_guest_fault` and escalates through the default zero-limit IDT to a triple-fault error. Tests asserting the old literal `segment limit violation` or inspecting a first fault after `step()` are stale (classes A/D), not evidence of missing segment checks.
- Confirmed: ES overrides are implemented in `checked_effective_address`; `unsupported_segment_override_is_not_silently_ignored` is obsolete (class B). No primary test establishes a CPU bug; no class C production defect was found in this cluster.
- Setup defects identified: `ret_imm16_validates_return_ip_before_applying_immediate_stack_adjustment` sets `eip = 0` and executes zeroed low memory instead of the mapped RET; `ret16_target_uses_cs_cache_limit_and_base` faults instruction fetch against the 0x100 CS limit before executing RET; `push_and_pop16_obey_ss_segment_limit` has a masked second `pop16` assertion at `esp = 0x80` that is inside the 0x100 limit and readable in low memory.
- Scope guard: the adjacent far-return/IRET `pending_guest_fault == None` failures and descriptor/page-fault clusters are recorded separately and excluded from this correction batch.
- No production code, test code, or formatting was changed. No Cargo test/build/fmt or boot probe was run for this audit; conclusions are source-and-log-based, with exact primary-test error strings marked source-derived pending the focused rerun.
- Pending approval: implement only test-only corrections per `docs/SEGMENT_ACCESS_AUDIT.md`, then run the focused segment tests with `cargo test --manifest-path runtime/Cargo.toml --lib "cpu::tests::<name>" -- --exact` before any full-suite or boot work. This documentation checkpoint adds `docs/SEGMENT_ACCESS_AUDIT.md` and this section only.

## Targeted ES segment-override validation — 2026-12-24

Fresh local output was supplied for the exact test command:

```fish
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::es_segment_override_is_supported_and_uses_es_cache" -- --exact
```

Result: **1 passed, 0 failed, 636 filtered out**. Cargo compiled the binary test target and ran the named test successfully. This confirms the positive ES-override regression test distinguishes ES from DS and passes on the user's local checkout. Compilation emitted 45 warnings, including existing unreachable-pattern, unused-code/variable, and unused-Result warnings; no warning was addressed in this narrow test step. This is a single targeted test result only—not evidence that the full suite, formatting check, release build, or retail boot probe passes.

Next bounded test: correct and validate `segment_override_selects_es_cache_for_modrm_access` against the typed guest-fault contract using `step_inner_unchecked`, asserting the exact fault and relevant state preservation. Keep production CPU code untouched unless a focused test demonstrates a real implementation defect. Do not run the full suite or boot probe as part of this step.


## Typed ES segment-override fault test — 2026-12-24

Fresh local output confirms the focused command passed:

```fish
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::segment_override_selects_es_cache_for_modrm_access" -- --exact
```

Result: **1 passed, 0 failed, 636 filtered out**. The test now uses `step_inner_unchecked` and confirms the ES limit violation yields `GuestFault::GeneralProtection(0)`, preserves EIP/EAX, and leaves the deliberately different ES/DS limits unchanged. Together with `es_segment_override_is_supported_and_uses_es_cache`, both positive ES selection and the ES-limit fault path have fresh passing evidence. Compilation again emitted 45 warnings; this targeted result does not validate the full suite, formatting, release build, or boot probe.

Next bounded test: update `ebp_based_modrm_defaults_to_ss_segment` to assert the typed `GuestFault::StackSegment(0)` through `step_inner_unchecked`, preserving EIP/EAX. Keep this test-only unless evidence identifies a production defect.


## Typed EBP-default SS segment-fault validation — 2026-12-24

Fresh local output was supplied for:

```fish
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::ebp_based_modrm_defaults_to_ss_segment" -- --exact
```

The user first fast-forwarded from `5df0f85` to `9986aa3`, receiving the test-only assertion update and the preceding handoff documentation. The focused test then compiled and passed: **1 passed, 0 failed, 636 filtered out**. It uses `step_inner_unchecked` and confirms that EBP-based ModR/M addressing defaults to SS, a limit violation raises exactly `GuestFault::StackSegment(0)`, and EIP, EAX, EBP, SS limit, and DS limit remain unchanged. Compilation emitted 45 warnings, including existing unreachable-pattern, unused-code/variable, and unused-Result warnings.

This is fresh evidence for one focused test only. It does not establish that the full suite, formatting check, release build, or retail boot probe passes. No production code was changed in this step.

Next bounded test: inspect and correct only the BP-based 16-bit addressing case in `address_size_override_decodes_16_bit_bx_si_and_bp_forms`. Keep the BX+SI and other addressing cases intact; use `step_inner_unchecked` for the BP case if the test is intended to inspect the first guest fault, and assert the exact `GuestFault::StackSegment(0)` plus relevant register/EIP preservation. First inspect the fixture and test structure before editing. Keep this test-only unless fresh evidence demonstrates a production defect. Do not run the full suite or boot probe as part of this next step.


## 16-bit BP-default SS test correction — 2026-12-24

The BP-based arm of `address_size_override_decodes_16_bit_bx_si_and_bp_forms` was inspected and updated in test code only. The BX+SI arm remains unchanged. The BP arm now calls `step_inner_unchecked` and asserts the typed `GuestFault::StackSegment(0)`, the protected-mode segment-fault error, preservation of EIP/EAX/EBP/ESP, and unchanged SS/DS limits. Commit: `e4eeb9693c8af8aca8de672a645b5b3cc9d3547d` (`test: assert 16-bit BP default SS fault [skip ci]`).

**Validation pending:** the user has not yet supplied a run for this updated test. Pull the commit and run only:

```fish
git pull --ff-only origin runtime/v0-bootstrap
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::address_size_override_decodes_16_bit_bx_si_and_bp_forms" -- --exact
```

Do not describe this test as passing until fresh output confirms it. This test is expected to cover both the unchanged BX+SI success case and the corrected BP-to-SS typed-fault case. No production CPU code changed. Do not run the full suite or boot probe as part of this bounded check.


