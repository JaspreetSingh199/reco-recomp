# Phase D continuation handoff

Canonical combined audit: [NEXT_CHAT_PROMPT_C_D_CONTINUATION.md](NEXT_CHAT_PROMPT_C_D_CONTINUATION.md)

## Current branch and rules

- Repository: `JaspreetSingh199/reco-recomp`
- Branch: `runtime/v0-bootstrap`
- Never touch `main`; preserve user changes; no reset/rebase/force push.
- Every commit message ends with `[skip ci]`.
- No CI before 2027-01-01.
- Do not run Cargo fmt/test/build, runtime probes, or differential verification until the user authorizes the validation phase.
- Use source-only edits and regressions meanwhile; clearly mark them uncompiled/unverified.

## Phase D status

**Source implementation estimate: 82%. Validation: 0%.** Phase D is not cleared for testing.

Phase D covers 80386 instruction decoding/execution, operand/address-size rules, EIP/CS semantics, control transfers, stack operations, flags, memory access, paging and partial-commit behaviour.

## Important correction — protected-mode USE16

The earlier implementation incorrectly treated CS.D=0 as an instruction-pointer wrap rule. In protected mode CS.D selects default operand/address sizes; EIP remains 32-bit. Relative near-target truncation depends on effective operand size: rel16 truncates to 16 bits, rel32 retains 32 bits. VM86 uses 16-bit IP wrapping.

Current source:
- Advances protected-mode instruction fetch/decode EIP using checked 32-bit offsets.
- Limits 16-bit offset wrapping to VM86.
- Truncates relative near targets only when effective operand size is 16-bit.
- Reworks boundary regressions for contiguous EIP crossing 0xffff, including rel32 target 0x10003 and rel16 target truncation to 0x0001.
- Covers immediate, ModR/M/displacement, exactly-15-byte and 16th-byte #UD boundaries in protected-mode USE16 code.

This correction is source-only and uncompiled/unexecuted. Review the broad cursor change and all control-transfer handlers before raising the estimate.

## Next D tasks

1. Review all EIP commits, far/indirect CALL/JMP/RET/IRET, and operand-size vs CS.D interactions.
2. Verify VM86 IP wrapping remains correct after separating it from protected-mode USE16.
3. Audit fetch faults, 15-byte limit, prefixes, ModR/M/SIB/displacements/immediates, and segment-limit vs page-fault precedence.
4. Review stack pointer size vs SS.B independently of operand size.
5. Only after source review and user approval begin formatting, Cargo tests/build, runtime and differential verification.

See the canonical combined handoff for detailed history and source-level caveats.


## 2026-12-24 correction — effective operand size is CS.D toggled by 66h

- Found and corrected a second defect in the new near-target code: the previous condition treated the presence of 66h as selecting rel16, which is backwards in USE16. Effective operand size is the CS.D default toggled by 66h.
- `near_target` now truncates iff `operand_override != CS.D`: USE16/no-66 => rel16; USE16/66 => rel32; USE32/no-66 => rel32; USE32/66 => rel16.
- Added `use32_operand_override_truncates_rel16_near_target` to cover the fourth quadrant (USE32 + 66h => rel16). Existing USE16 rel16/rel32 regressions cover the other two relevant quadrants.
- Source-only and uncompiled/unexecuted. Phase D estimate reduced to 86% pending a complete review of operand-size use in all near/far control transfers. Phase C remains 90%; validation 0%.


## 2026-12-24 follow-up — corrected boolean for effective operand-size selection

- A second self-review caught an inverted boolean in the preceding fix. The correct predicate is `operand_override == CS.D`: USE16/no-66 and USE32/66 are 16-bit; USE16/66 and USE32/no-66 are 32-bit.
- Corrected `near_target` to use equality, not inequality. This is why the rel32 USE16 and rel16 USE32 regressions are particularly important.
- Phase D remains at 84% until the full operand-size/control-transfer path is reviewed. Phase C remains 90%; validation 0%.
- Source-only; all regressions remain uncompiled and unexecuted. Do not claim this correction is validated.


## 2026-12-24 correction — near_target consumes the decoder's effective-size flag

- Re-read the prefix decoder and found that `operand_override` is **not** a raw 66h-present flag. It is already the effective OperandSize=16 boolean: initialized to `!CS.D`, and set to `CS.D` when 66h is decoded.
- Therefore the previous `operand_override == CS.D` predicate was wrong. Corrected `near_target` to truncate when `operand_override` is true. This yields the four correct cases: USE16/no-66 rel16; USE16/66 rel32; USE32/no-66 rel32; USE32/66 rel16.
- Existing source regressions cover USE16 rel16, USE16+66 rel32, and USE32+66 rel16. They remain uncompiled and unexecuted. The test fixtures and broad control-transfer path still need validation.
- Updated source-only estimate: Phase C 90%; Phase D 82%; validation 0%. Phase D remains open; no Cargo commands or runtime verification performed.


## Latest verified source checkpoint — near-target operand-size correction

The decoder initializes `operand_override` to `!CS.D`, then sets it to `CS.D` when a 66h prefix is decoded. Thus this variable is already the effective 16-bit operand-size flag, not a raw prefix-present flag. `near_target` now truncates when `operand_override` is true. The four cases are:
- USE16 without 66h: rel16.
- USE16 with 66h: rel32.
- USE32 without 66h: rel32.
- USE32 with 66h: rel16.

This supersedes the earlier equality-predicate notes in this file and previous checkpoints. The existing regressions cover USE16 rel16, USE16+66 rel32, and USE32+66 rel16. They are still uncompiled/unexecuted.

Latest source-only progress estimate: Phase C 90%, Phase D 82%, validation 0%. No tests, formatting, build, runtime or differential verification performed. Phase C/D remain open.


## Authoritative phase inventory and progress — 2026-12-24

This section supersedes older conflicting percentage snapshots earlier in the chronological handoff. Use these estimates until a fresh source audit changes them:

| Phase | Scope | Implementation / evidence status |
|---|---|---:|
| A | Task switching | 100% source implementation; validation deferred |
| B | Paging | 100% source implementation; validation deferred |
| C | Exception and interrupt delivery | 90% source-only; audit open |
| D | CPU instruction semantics | 82% source-only; audit open |
| E | Independent differential verification | 0%; not started |
| F | Retail menu/gameplay proof | 0%; not achieved |

Separate validation status: **0% for the current unverified source changes**. No Cargo formatting, tests, build, runtime probe, independent QEMU/Bochs differential run or current-revision retail boot has been performed. Phase A/B's 100% values describe implementation scope only, not validated correctness. Phase F is not demonstrated by the historical splash-screen/message-loop milestone; it requires the actual retail menu/gameplay proof defined by the project.

Current branch: `runtime/v0-bootstrap`. Latest source checkpoint: near-target branch width uses the decoder's effective OperandSize=16 flag (`operand_override`). Current HEAD is recorded by the GitHub ref; always fetch it again before any future commit.


## 2026-12-24 continuation — near RET immediate fault ordering

- Reviewed the near/far CALL, JMP and RET paths after the effective-operand-size correction.
- Found a partial-commit ordering defect in 16-bit near `RET imm16`: the implementation applied the immediate stack adjustment before validating the popped return IP against CS. The 32-bit path and far-return path already validate the destination before applying their immediate adjustment.
- Corrected the 16-bit path to pop the return IP, validate CS:EIP, then apply the immediate stack adjustment and commit EIP.
- Added `ret_imm16_validates_return_ip_before_applying_immediate_stack_adjustment`, which configures an out-of-limit return IP and asserts #GP, ESP advanced only by the popped word (not the immediate), and EIP unchanged.
- This is source-only. The regression is uncompiled/unexecuted; no Cargo formatting, tests, build, runtime probe or differential verification was run.
- Phase D remains estimated at 82% source-only pending the remaining control-transfer/flag/partial-commit audit. Phase C remains 90%; validation remains 0%. Do not claim phase closure.


## 2026-12-24 continuation — near CALL validates destination, not saved return offset

- The Intel 80386 PRM §6.3.3/§6.3.4.2 distinguishes near-transfer destination checking from the saved return offset: near CALL must validate its destination; the pushed offset is checked when a later RET attempts to use it. The CALL operation pushes the address after the instruction and transfers to the computed destination.
- Found the near-relative CALL path was additionally validating the fallthrough/return offset against CS before pushing it. This incorrectly rejects a legal CALL at the end of a code segment when its target is within the segment, even though the saved return address itself is beyond the limit.
- Removed that extra return-offset check; target validation remains before stack mutation.
- Added `near_call_can_save_return_offset_past_cs_limit_when_target_is_valid`: USE16 CALL at offsets 0..2 with CS.limit=2 branches back to offset 0, pushes return IP=3, and should succeed.
- Source-only regression, uncompiled and unexecuted. No Cargo formatting/tests/build/runtime/differential/CI run.
- Phase D remains 82% source-only; Phase C 90%; validation 0%. Full control-transfer audit remains open.


## 2026-12-24 continuation — protected-mode 32-bit EIP arithmetic wraps

- Continued the control-transfer/fetch audit and found protected-mode 32-bit EIP arithmetic used checked arithmetic:
  - sequential cursor advancement returned a host error on 32-bit overflow;
  - instruction-length accounting rejected a cursor wrapping from FFFFFFFFh to 00000000h;
  - 32-bit relative near-target arithmetic returned an error instead of wrapping.
- Corrected protected-mode cursor advancement and 32-bit relative targets to use 32-bit wrapping arithmetic. Instruction-length distance now uses modular 32-bit subtraction (VM86 retains 16-bit modular arithmetic).
- Added `protected_mode_eip_and_near_targets_wrap_at_32_bits` covering cursor wrap, instruction-length distance across wrap, positive rel32 wrap and negative rel32 arithmetic.
- Source-only; regression uncompiled/unexecuted. No Cargo formatting, tests, build, runtime probe or differential verification.
- Phase D remains 82% source-only pending review/validation; Phase C 90%; validation 0%. The control-transfer/fetch audit remains open.


## 2026-12-24 continuation — protected-mode far return to outer privilege

- The control-transfer audit found that the prior `RETF` (`CB/CA`) path only popped the return offset and CS, then loaded CS using the ordinary far-transfer validator. It did not restore the outer SS:ESP frame, so a protected-mode far return from CPL0 to CPL3 was not implemented.
- Added `execute_far_return` for protected mode:
  - Reads the return frame without committing ESP.
  - Validates non-null executable target CS, presence, RPL/CPL/DPL rules and target offset.
  - For an outer-privilege return, reads and validates the saved SP/ESP and SS, checks SS presence/type/privilege, sets descriptor accessed bits, invalidates data-segment caches no longer usable at the new CPL, and installs the new CS:SS:EIP:ESP.
  - Applies `RETF imm16` adjustment to the restored outer stack pointer; same-privilege returns adjust the current stack.
- VM86 far returns retain their separate real-mode segment-cache path and operand-size-based stack adjustment.
- Added `far_return_to_outer_privilege_restores_stack_and_applies_immediate`, covering a 32-bit RETF immediate from CPL0 to CPL3 and checking CS, SS, CPL, EIP and the adjusted new ESP.
- The earlier `far_return_immediate_fetch_fault_preserves_stack_pointer` regression covers the immediate instruction-fetch fault before any return-frame pop.
- Source commits in this session:
  - `7c7af2165b82d78a5010a0f1a1b57a32bc6fe874` — outer-privilege far return implementation and regression.
  - `72f6b25de5de3b5ad5bc25b3a4919fd4b2553a8a` — keep VM86 far-return adjustment in the expected i32 helper width.
- **Important:** these changes are source-only and uncompiled/unexecuted. The outer-return privilege matrix (same-level, outer-level, conforming code, 16-bit operand size, invalid SS, page-fault partial commits, VM86) remains incomplete. Do not mark far-return semantics or Phase D complete.
- No Cargo fmt/test/build, runtime probe, differential verification or CI was run. Current phase estimates remain A 100% source implementation (validation deferred), B 100% source implementation (validation deferred), C 90% source-only, D 82% source-only, E 0%, F 0%; current validation 0%.

### Next control-transfer audit

Review far-return descriptor/fault precedence against Intel 80386 pseudocode, especially conforming-code returns and SS/CS descriptor accessed-bit write ordering. Add 16-bit and invalid-outer-SS regressions, then audit IRET/RETF consistency. Keep the implementation freeze/testing restriction in force.


## 2026-12-24 continuation — control-transfer target paging fault timing

- Re-audited every `validate_code_offset` callsite. The helper previously checked the CS limit and then read the destination byte through the paging-aware instruction-fetch path.
- That prefetch caused a target-page #PF during CALL/JMP/RET itself, before the transfer's EIP/CS and stack effects had committed. Ordinary control transfers validate the destination offset against the code-segment limit; the actual instruction fetch happens after the transfer, with EIP already set to the target.
- Changed `validate_code_offset` to perform only the code-segment access/limit check. Removed its now-unneeded MappedImage argument from all 19 callsites. `validate_executable_va` remains for explicit runtime/provider callback validation where preflight is intentional.
- Added `branch_target_page_fault_occurs_after_eip_commits_to_target`: map the branch instruction but leave the target page absent; the branch should commit EIP to 0x00402000, and the following step should raise #PF with CR2 and EIP at that target.
- This is source-only. The regression is uncompiled/unexecuted. No Cargo formatting, tests, build, runtime probe or differential verification was run.
- Phase D remains 82% source-only; Phase C 90%; validation 0%. Control-transfer and exception-return audit remains open.


## 2026-12-24 continuation — far-return privilege semantics and 16-bit path

- Extended the protected-mode far-return implementation after reviewing it against the existing IRET outer-privilege path.
- Reordered target descriptor checks to test presence before executable/type validity, matching the current IRET/ordinary code-segment validation order.
- Far-return target EIP now goes through `validate_code_offset`, preserving the existing instruction-target validation behaviour (segment limit plus executable-memory check).
- Added `far_return_16_bit_operand_restores_outer_stack_pointer`: a 66h-prefixed RETF returns from CPL0 to a 16-bit CPL3 code segment and 16-bit CPL3 stack. It checks the restored 16-bit SP semantics and the resulting CS/SS/CPL/EIP.
- Corrected the test's ring-3 stack descriptor base to encode 0x7fff0000 exactly (base high byte and upper base byte are separate descriptor fields).
- Commits:
  - `fdada8fbbee558fff6eb8b28a22ed3922e169965` — target descriptor precedence, executable target validation, and 16-bit outer-return regression.
  - `8c9c76315f2067ae31deac1b1d84959909f416fb` — correct the 16-bit outer stack descriptor base fixture.
- These changes remain uncompiled and unexecuted. No Cargo formatting/tests/build, runtime probe, differential verification or CI was run. The far-return matrix is still incomplete: invalid outer SS and simultaneous-invalid CS/SS cases, conforming code, selector RPL/DPL collisions, page-fault partial commits, and VM86 edge cases remain open.
- Progress remains Phase A 100% source implementation (validation deferred), Phase B 100% source implementation (validation deferred), Phase C 90% source-only, Phase D 82% source-only, Phase E 0%, Phase F 0%; validation 0%. Do not claim Phase D or far-return semantics complete.

### Next work

Add invalid outer-SS and descriptor-fault precedence regressions for both 16-bit and 32-bit RETF. Then compare RETF and IRET descriptor validation and partial-commit ordering against the Intel 80386 Programmer's Reference Manual before considering the control-transfer audit complete.


### Follow-up: far-return helper signature after latest implementation

The latest far-return implementation added one additional `validate_code_offset(mapped, ...)` use after the earlier 19-callsite sweep. Updated this new callsite to the segment-only helper signature. Textual verification: 20 uses of `validate_code_offset`, zero remaining `validate_code_offset(mapped, ...)` calls. No compilation was performed.


## 2026-12-24 continuation — near RET target paging is deferred until the next instruction fetch

- Independent Phase D control-transfer review found that 32-bit near RET (C3 and C2) used `fetch_u8(return_address)` to validate the popped target before committing EIP. This performed a page-table access too early and differed from the existing 16-bit RET path and the shared `validate_code_offset` contract.
- Replaced the target-byte prefetch in both 32-bit near RET forms with CS-limit-only `validate_code_offset`. The popped return address and any C2 immediate stack adjustment now commit after segment-limit validation; a non-present target page faults on the subsequent instruction fetch, not during RET.
- Added source regression `near_ret_defers_target_page_fault_until_after_return_state_commits`, covering C3 and C2 with a readable return stack and a valid-CS target on a non-present page. It expects EIP/ESP to commit, then #PF(0) with CR2 at the target on the next step.
- This is source-only. The regression, page-table fixture and changed paths have not been compiled or executed. No Cargo fmt/test/build, runtime probe, differential verification or CI was run.
- Phase D remains 82% source-only pending broader control-transfer audit and eventual validation; Phase C remains 90%. Validation remains 0%; Phase E 0%; Phase F 0%.


## 2026-12-24 continuation — RETF descriptor-class / presence precedence

- Continued the far-return validation audit and found `execute_far_return` checked the target descriptor's P bit before checking whether it was an executable code descriptor.
- This reverses selector-validation precedence for a collision case: a not-present data descriptor used as RETF's CS target must fail the descriptor-class check with #GP(selector), rather than #NP(selector). RETF target validation requires a code segment before checking presence.
- Reordered the checks: descriptor must first be a code segment (#GP otherwise), then its present bit is checked (#NP).
- Added `far_return_non_code_descriptor_fault_precedes_not_present`, using a non-present data descriptor as the return CS and asserting #GP(0x10), with ESP and EIP unchanged.
- Source-only; regression uncompiled/unexecuted. No Cargo fmt/test/build, runtime or differential validation was run.
- This is a narrow far-return ordering correction, not closure of the IRET/far-return audit. Outer SS validation, descriptor accessed-bit write timing, IRET selector/flags precedence, and VM86 return frame behavior remain open.
- Keep Phase C/D validation at 0%; do not mark either phase complete.


## 2026-12-24 continuation — immediate far CALL/JMP operand cursors use architectural code-offset advancement

- Continued the near/far control-transfer audit and found the immediate far CALL/JMP (9A/EA) decoder used raw `next + 2/4/6` arithmetic to locate the selector and instruction end.
- Replaced those additions with `advance_code_offset`, which applies 16-bit IP wrapping in VM86 and 32-bit EIP modular arithmetic in protected mode. This also avoids debug-overflow behaviour at the 32-bit EIP boundary.
- Added `vm86_code_offset_advance_wraps_at_sixteen_bits` to cover 16-bit cursor wrap and modular distance.
- Source-only and uncompiled/unexecuted. No Cargo fmt/test/build, runtime probe, differential verification or CI was run. The far-transfer boundary itself still needs an integration regression and validation.
- Phase D remains 82% source-only; Phase C 90%; validation 0%; Phase E 0%; Phase F 0%.


## 2026-12-24 continuation — IRET descriptor-class / presence precedence

- The RETF audit exposed the same ordering defect in both ordinary 16-bit and 32-bit IRET paths: they checked descriptor P before confirming that the selector names an executable code descriptor.
- Corrected both paths to validate descriptor class first (#GP(selector) for data/system descriptors), then presence (#NP(selector) for a valid but not-present code descriptor). This also explicitly rejects system descriptors as return CS targets.
- Added `iret_descriptor_class_fault_precedes_not_present_for_16_and_32_bit_frames`, exercising 16-bit and 32-bit IRET frames with a non-present data descriptor in the return CS slot. Both expect #GP(0x10) and unchanged ESP/EIP.
- Source-only; test uncompiled/unexecuted. No Cargo fmt/test/build/runtime/differential/CI.
- Remaining IRET audit: privilege/DPL collision ordering, target EIP limit ordering vs outer SS reads, VM86 16/32-bit frame semantics, flags privilege mask and descriptor accessed-bit side effects. Keep Phase C/D validation at 0%.


## 2026-12-24 continuation — enforce outer-SS validation order without shared-helper side effects

- Follow-up source inspection caught an important flaw in the first implementation of the Table 6-3 ordering correction: the shared `validate_segment_load` helper itself checks P before descriptor type. Merely moving that call before the explicit P check did not actually change the observed precedence.
- Replaced that attempted ordering with two narrowly scoped helpers:
  - `validate_stack_segment_type`: non-null selector, segment descriptor, writable data type; no P or DPL/RPL check.
  - `validate_stack_segment_privilege`: DPL and RPL must equal the return CPL.
- RETF, 16-bit IRET and 32-bit IRET outer-stack paths now perform the Table 6-3 order explicitly: type -> P (#SS if absent) -> privilege. The existing generic segment-load helper remains unchanged for unrelated instructions.
- Added `far_return_outer_ss_type_fault_precedes_not_present` and `iret_outer_ss_type_fault_precedes_not_present_for_16_and_32_bit_frames`; these use a non-present executable descriptor in the SS slot and expect #GP(selector) before #SS, while preserving ESP/EIP.
- This replaces the previous attempted correction in this session. The source is now split so the ordering is real, not merely apparent from call order.
- Source-only; tests uncompiled/unexecuted. No Cargo fmt/test/build/runtime/differential/CI. Phase A/B source completion claims remain unvalidated; Phase C 90%, Phase D 82%, Phase E/F 0%, validation 0%.
- Next: add the complementary simultaneous-invalid SS privilege-vs-presence collision (#SS should win for a not-present writable data descriptor whose DPL/RPL are also wrong), and descriptor-table-limit vs type/presence collision tests. Then review descriptor accessed-bit update timing and flags restoration.


### Follow-up regression coverage — outer SS presence precedes DPL/RPL

- Added the complementary collision tests for the Table 6-3 SS ordering:
  - `far_return_outer_ss_presence_fault_precedes_privilege_fault`
  - `iret_outer_ss_presence_fault_precedes_privilege_for_16_and_32_bit_frames`
- The candidate outer SS is a writable data descriptor with P=0 and DPL=2, while the saved SS selector has RPL=3 and the return CPL is 3. The descriptor type is valid, but both presence and privilege checks fail. Expected result is #SS(selector), proving the P check precedes the DPL/RPL check.
- These complement the prior not-present executable-SS tests, which expect #GP for type before presence. Together the tests encode type -> presence -> privilege.
- Source-only, uncompiled/unexecuted. No Cargo fmt/test/build/runtime/differential/CI. Phase C/D percentages unchanged; validation remains 0%.


## 2026-12-24 continuation — conforming-code interlevel return CPL

- The far-return review of Intel 80386 Table 6-3 found a separate conforming-code issue. The table permits a conforming return code descriptor when DPL <= the return CS selector's RPL. The previous implementation instead required RPL == old CPL and retained old CPL, which rejected a valid interlevel return to a conforming code segment.
- Updated RETF: for conforming code, require return RPL >= old CPL and descriptor DPL <= return RPL; the resulting CPL is the return selector RPL. Nonconforming code retains DPL == RPL. This permits a CPL0 -> CPL3 return into conforming code with DPL2, while executing at CPL3.
- Updated both 16-bit and 32-bit IRET code-segment privilege checks to permit a conforming return descriptor whose DPL <= the return selector RPL; the IRET frame's selector RPL determines the restored CPL. This is consistent with the 80386 system software guide's statement that conforming procedures run at the privilege level of the task invoking them.
- Added `far_return_to_outer_conforming_code_uses_return_selector_rpl_as_cpl` and `iret_to_outer_conforming_code_uses_return_selector_rpl_as_cpl`; the latter covers both 16-bit and 32-bit IRET frames. Fixtures use conforming readable code DPL2, return CS RPL3 and writable SS DPL3.
- References: Intel 80386 Programmer's Reference Manual, §6.3.4.2 / Table 6-3 (https://www.bitsavers.org/components/intel/80386/230985-001_80386_Programmers_Reference_Manual_1986.pdf); Intel 80386 System Software Writer's Guide, §3.2.2, conforming handlers (https://www.bitsavers.org/components/intel/80386/231499-001_80386_System_Software_Writers_Guide_1987.pdf).
- Source-only; tests uncompiled/unexecuted. No Cargo fmt/test/build/runtime/differential/CI. Phase A/B source implementation 100% (validation deferred), Phase C 90%, Phase D 82%, Phase E/F 0%; validation 0%.
- Remaining: verify the full interlevel return table order and accessed-bit effects, confirm IRET conforming-code privilege behaviour against the original IRET pseudocode/errata, then finish VM86 and EFLAGS semantics. Do not infer completion from these focused fixes.


### Verification follow-up — ensure RETF conforming-return hunk is present

A final source-vs-handoff cross-check caught that the prior commit included the 16/32-bit IRET conforming-return change but did not include the corresponding RETF source hunk or its regression, despite the preceding note describing both. This continuation now applies the RETF CPL/RPL correction and adds `far_return_to_outer_conforming_code_uses_return_selector_rpl_as_cpl`. The IRET correction and its test remain present. Both source paths are now included in the next commit; this is a textual check, not a test result.


## 2026-12-24 continuation — make the outer-SS validation-order fix real in the current source

- Reopened the current branch source instead of relying on the previous handoff claim. The RETF and 16/32-bit IRET outer-SS paths still had the old sequence: P check before the generic `validate_segment_load` helper. That helper also checks P before type, so the prior claimed type -> presence -> privilege correction was not actually present in the source at HEAD.
- Corrected the source now by introducing two explicit helpers:
  - `validate_stack_segment_type`: non-null selector, system-vs-segment descriptor class, writable data type.
  - `validate_stack_segment_privilege`: SS DPL and selector RPL must both equal the return CPL.
- RETF, 16-bit IRET and 32-bit IRET now explicitly execute type -> presence -> privilege. The existing generic helper remains unchanged for unrelated segment loads.
- Existing source regressions are retained:
  - `far_return_outer_ss_type_fault_precedes_not_present`
  - `far_return_outer_ss_presence_fault_precedes_privilege_fault`
  - `iret_outer_ss_type_fault_precedes_not_present_for_16_and_32_bit_frames`
  - `iret_outer_ss_presence_fault_precedes_privilege_for_16_and_32_bit_frames`
- This is a correction to the prior handoff/status assertion: do not treat the outer-SS ordering fix as implemented until this commit containing the actual helpers and reordered source is on the branch.
- Source-only, uncompiled/unexecuted. No Cargo fmt/test/build/runtime/differential/CI. Phase C/D validation remains 0%; phase estimates remain C 90% and D 82% pending broader audit and eventual validation.
- Next: audit IRET flag masks and VM86 return transitions against 80386 pseudocode, and verify descriptor accessed-bit update ordering for RETF/IRET. Do not change the user's test deferral without explicit authorization.


## 2026-12-24 continuation — distinguish RETF and IRET outer-return validation order

- Rechecked the implementation against the actual 80386 instruction pseudocode rather than carrying the RETF Table 6-3 sequence over to IRET. The two instructions have related but not identical outer-stack checks.
- **RETF:** Intel 80386 §6.3.4.2 / Table 6-3 orders the outer SS checks as selector non-null and in-table, writable data type, present (#SS), then saved SS DPL/RPL equality with saved CS RPL. The RETF helper path remains type -> presence -> privilege.
- **IRET:** Intel 80386 IRET pseudocode orders outer SS checks as selector non-null and in-table, SS selector RPL equals return-CS selector RPL, writable-data type, SS DPL equals return-CS selector RPL, then SS presence. A not-present SS in this IRET path raises #NP(selector), not #SS. Split the IRET checks into selector-RPL, type, DPL and presence steps; do not use the RETF helper's combined privilege check.
- IRET's return-CS descriptor checks also require class, then privilege (nonconforming DPL == return CS RPL; conforming DPL <= return CS RPL), then presence. Reordered both 16-bit and 32-bit paths accordingly.
- IRET outer-level ordering validates the candidate outer SS descriptor before checking the return IP/EIP against the target CS limit. Moved the target limit check after the outer SS validation in both operand-size paths.
- Replaced the earlier misleading IRET regression that expected SS presence to beat privilege. New source regressions cover:
  - SS selector RPL mismatch before descriptor type;
  - SS type fault before #NP;
  - SS DPL mismatch before #NP;
  - valid writable SS with P=0 produces #NP;
  - return-CS DPL mismatch before #NP;
  - outer SS descriptor fault before invalid target IP limit;
  - each applicable matrix runs 16-bit and 32-bit IRET.
- The previous handoff statement that IRET used RETF's type -> presence -> privilege ordering was incorrect. The latest source and this note supersede it. RETF still uses its own Table 6-3 order.
- References: Intel 80386 Programmer's Reference Manual IRET operation, lines 123-205 (https://www.ardent-tool.com/CPU/docs/Intel/386/manuals/prref386/IRET.htm); §6.3.4.2 / Table 6-3 for RETF (https://www.ardent-tool.com/CPU/docs/Intel/386/manuals/prref386/s06_03.htm).
- Source-only, uncompiled/unexecuted. No Cargo fmt/test/build/runtime/differential/CI. Phase C remains 90% source-only; Phase D 82% source-only; validation 0%. This work does not close IRET/RETF semantics.
- Next: review IRET EFLAGS privilege masks, RF/VM/NT behavior and VM86 frame edge cases; then audit descriptor accessed-bit update order and stack-page-fault partial commits.


## 2026-12-24 continuation — VM86 IRET dispatch and NT semantics

- The 80386 EFLAGS description states that NT is a protected-mode task-nesting flag; VM86 IRET is instead IOPL-sensitive and uses the 8086-style stack return when IOPL=3.
- The opcode dispatch previously checked NT before checking VM. If a VM86 context had NT set, it incorrectly entered `task_return_iret` rather than the VM86 IRET path.
- Changed dispatch so NT selects task return only when VM=0. VM86 mode continues through its IOPL check and 16/32-bit stack-frame return regardless of the NT bit.
- Extended `vm86_mode_iret_restores_ip_cs_flags_at_iopl_three` to start with both VM and NT set, and verify the 16-bit VM86 IRET completes normally and restores NT from the popped FLAGS image.
- Reference: Intel 80386 DX datasheet, EFLAGS NT description says NT applies to protected mode and IRET uses it to choose inter-task vs intra-task return; VM86-sensitive IRET behavior is described in the 80386 Programmer's Reference Manual §15.4 (https://pdos.csail.mit.edu/6.1810/2017/readings/i386/s15_04.htm).
- Source-only; test uncompiled/unexecuted. No Cargo fmt/test/build/runtime/differential/CI. Phase C remains 90% source-only; Phase D 82% source-only; validation 0%.
- Current IRET audit still open: verify flags masks against original 80386 rules, check VM86 32-bit frame and segment-cache side effects, and validate descriptor accessed-bit write ordering and partial commits.


## 2026-12-24 continuation — IRET flags matrix and VM86 32-bit return coverage

- Audited `restore_iret_flags` directly. Its intended 80386 rules are:
  - IRET with 32-bit operand size restores the supplied EFLAGS image, except IOPL is retained from current EFLAGS when current CPL is nonzero.
  - IF is retained from current EFLAGS when current CPL exceeds current IOPL; otherwise IF is restored from the frame.
  - The fixed EFLAGS bit 1 remains set.
  - A 16-bit IRET restores only FLAGS[15:0], retains the old upper EFLAGS half, and clears RF.
- Added `iret_flags_restore_respects_cpl_iopl_operand_size_and_rf`, a direct matrix over CPL0, CPL1 at IOPL1, CPL3 above IOPL1, and 16-bit operand size. It checks IOPL, IF, RF, VM/high-half preservation and ordinary writable flags.
- Added `vm86_32_bit_iret_restores_eip_cs_eflags_and_keeps_vm86_mode`. It executes an operand-size-overridden IRET in VM86 and checks 32-bit EIP/ESP frame consumption, CS real-mode base, VM retention, NT restoration, and IOPL=3/IF behavior.
- This extends the earlier VM86+NT dispatch regression to both default 16-bit and 32-bit operand-size paths.
- No implementation change to the flags helper was justified by this pass; the new tests make its existing privilege-mask contract explicit. Do not treat that as hardware validation until the tests are run and compared.
- Descriptor accessed-bit write ordering and page-fault partial commits remain open. The current outer IRET code validates candidate descriptors before setting accessed bits, then writes the outer SS accessed bit before the CS accessed bit. This order needs a focused fault-injection test and manual confirmation before changing it.
- Source-only, uncompiled/unexecuted. No Cargo fmt/test/build/runtime/differential/CI. Phase C remains 90% source-only; Phase D 82% source-only; validation 0%.
- Next: audit IRET descriptor-table read faults and accessed-bit write failures; then check RETF and IRET target limit vs stack page fault ordering and ensure no descriptor/state partial commit violates the 80386 sequence.


## 2026-12-24 continuation — corrected 16-bit IRET RF preservation

- The new flags matrix prompted a manual check of the Intel 80386 IRET operation and RF documentation. The 16-bit form writes FLAGS[15:0], not the upper half of EFLAGS. RF is bit 16, so it must remain unchanged; clearing RF was an implementation error.
- Corrected `restore_iret_flags` 16-bit path from `(current & 0xffff_0000 & !(1 << 16)) | (popped & 0xffff)` to `(current & 0xffff_0000) | (popped & 0xffff)`.
- Updated `iret_flags_restore_respects_cpl_iopl_operand_size_and_rf` to require RF and the entire upper half to remain unchanged for 16-bit IRET. The 32-bit case continues to restore RF from the stack image.
- Evidence: Intel 80386 IRET operation distinguishes 32-bit EFLAGS pop from 16-bit FLAGS pop; Intel manual §12.3.1.2 explicitly notes a 16-bit IRET does not affect RF. References: https://read.seas.harvard.edu/~kohler/class/aosref/i386/IRET.htm and https://pdos.csail.mit.edu/6.828/2018/readings/i386/s12_03.htm.
- This supersedes the earlier note claiming that 16-bit IRET clears RF. That prior assertion was wrong.
- Source-only, uncompiled/unexecuted. No Cargo fmt/test/build/runtime/differential/CI. Phase C remains 90% source-only; Phase D 82% source-only; validation 0%.


## 2026-12-24 continuation — RETF operand-sized frame layout and outer-return ordering

- Audited RETF against the 80386 RET operation pseudocode and Table 6-3. Found a structural layout bug independent of the outstanding SS-fault precedence ambiguity:
  - A 32-bit far-return frame uses an operand-sized (4-byte) slot for CS, although only the low selector word is consumed. The implementation had treated CS as a 2-byte slot, making the same-level stack increment 6 instead of 8 bytes and placing saved outer ESP:SS two bytes too early.
  - RET imm16 places the saved outer ESP:SS pair after the caller parameter block. The implementation ignored the immediate when locating the pair.
  - The outer privilege return checks the full frame range (16+N bytes for 32-bit operand size; 8+N for 16-bit) before examining the return CS descriptor. The implementation had validated the CS descriptor and target IP before checking the full outer stack range and SS descriptor.
- Reworked `execute_far_return`:
  - Base return frame is now `width * 2` (EIP/IP slot plus operand-sized CS slot).
  - Same-level ESP adjustment consumes the full operand-sized CS slot.
  - Added `check_stack_read_limits` to check the complete upward-growing outer frame against SS limits without walking pages or reading unused parameter bytes.
  - Outer ESP:SS pair offset is now `width * 2 + immediate`; saved ESP/SS slots each use the effective operand width.
  - 16-bit outer RETF loads SP while preserving ESP[31:16], then applies the immediate adjustment using the destination stack's address-size semantics.
  - Return IP/EIP limit validation now occurs after outer SS descriptor validation. Accessed-bit writes remain deferred until all descriptor and target-offset checks have succeeded.
- Updated existing 32-bit outer-return fixtures to place saved ESP at +8 and SS at +12; RETF 4 places the pair at +12 and +16. 16-bit no-immediate layout remains +4/+6.
- Added source regressions:
  - `far_return_same_level_32_bit_operand_consumes_full_cs_slot`
  - `far_return_16_bit_outer_immediate_skips_parameters_before_saved_stack_pair`
  - `far_return_outer_frame_stack_limit_fault_precedes_return_cs_descriptor_fault`
  - Existing 32-bit immediate, conforming-code, SS type/presence and context-preservation tests updated to the corrected frame layout.
- Important unresolved documentation conflict: RET operation pseudocode and Table 6-3 do not state identical SS/CS validation order or identical absent-SS exception labels. This change preserves the existing Table 6-3-based RETF SS behavior (type -> presence/#SS -> privilege) and class -> presence -> privilege for the return CS. Do not silently claim that every simultaneous-invalid RETF precedence case is settled; a dedicated source-hierarchy decision and collision tests are still required.
- References: Intel 80386 RET operation pseudocode (https://www.ardent-tool.com/CPU/docs/Intel/386/manuals/prref386/RET.htm); §6.3.4.2 and Table 6-3 (https://www.ardent-tool.com/CPU/docs/Intel/386/manuals/prref386/s06_03.htm).
- Source-only, uncompiled/unexecuted. No Cargo fmt/test/build/runtime/differential/CI. Phase C remains 90% source-only; Phase D 82% source-only; validation 0%.
- Next: verify RETF stack-frame/page-fault precedence with controlled page tables; resolve RET opcode pseudocode vs Table 6-3 SS fault-order conflict; then audit descriptor accessed-bit writes and VM86 far-return path.


## 2026-12-24 continuation — VM86 far RET stack consumption

- Audited the separate VM86 branch in the RETF opcode dispatch. It used `pop16_mapped`/`pop32_mapped` to mutate ESP for IP and CS, then applied another `width + 2 + immediate` adjustment. This double-consumed the return frame (the 16-bit path advanced twice the required base size; the 32-bit path also consumed an undersized CS slot and then adjusted again).
- The VM86 branch also read CS with a 16-bit pop even for 32-bit operand size, despite the 80386 RET operation specifying a full operand-sized CS stack slot with only the low selector bits used.
- Reworked VM86 RETF to read the complete operand-sized IP:CS frame without mutating ESP, validate/read it as one stack frame, compute the final ESP once as `old_esp + 2*operand_width + immediate` using the active VM86 stack's address-size behavior, then commit CS: EIP:ESP.
- Removed the protected-mode code-segment limit check from VM86 far RET. The 80386 RET operation treats real/VM86 far RET as a direct segment:offset load; an out-of-range 32-bit EIP is not a protected-mode descriptor-validation fault during RETF itself and is left for the subsequent instruction fetch to handle.
- Existing `vm86_far_call_and_return_use_real_mode_segment_values` is retained; its 16-bit call/return round-trip now exercises the single-commit stack adjustment.
- Added:
  - `vm86_32_bit_far_return_consumes_operand_sized_cs_slot_and_immediate`
  - `vm86_32_bit_far_return_loads_eip_without_protected_limit_check`
- References: Intel 80386 RET operation, real/VM86 branch and operand-size-specific CS pop (https://www.ardent-tool.com/CPU/docs/Intel/386/manuals/prref386/RET.htm).
- Source-only, uncompiled/unexecuted. No Cargo fmt/test/build/runtime/differential/CI. Phase C remains 90% source-only; Phase D 82% source-only; validation 0%.
- Next: audit VM86 RET stack read fault atomicity, then run the deferred tests only when explicitly authorized. Continue resolving RETF operation-pseudocode vs Table 6-3 precedence conflict before declaring return semantics complete.


## 2026-12-24 continuation — VM86 RETF page-fault atomicity coverage

- Added `vm86_far_return_second_slot_page_fault_preserves_original_esp`.
- The fixture places the first 32-bit EIP slot at the end of a 16-bit VM86 stack window and leaves the wrapped CS slot's backing page unmapped. The intended outcome is a page fault while reading the second operand-sized slot, with original ESP/EIP unchanged.
- This specifically protects the new VM86 RETF implementation's read-then-commit behavior against a future regression to sequential POP operations.
- Source-only, uncompiled/unexecuted; expected fault fixture still needs runtime confirmation. No Cargo fmt/test/build/runtime/differential/CI.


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

## 2026-12-24 retail boot-probe follow-up

The first controlled probe reached MFC42 and failed at `MSVCRT.dll!memset`. The trace exposed an off-by-one stack-frame bug in indirect import-thunk tail-JMP dispatch: after popping the inherited return address, ESP already pointed at argument 0, but the dispatcher skipped another dword and later consumed an extra dword on return. Fixed in `runtime/src/cpu.rs::invoke_provider_boundary`; cdecl now leaves arguments for caller cleanup and stdcall removes only its declared argument bytes. Added regression `indirect_iat_tail_jump_memset_reads_arguments_and_preserves_cdecl_stack`.

Commits: `3b35f3398692d4fc43b8fcd47068253f6576fea2` (source + regression), `ce54abd23cc2bc0dc54165bec2551aa82ab5b4c7` (boot runner adds `RECOIL_CF_TRACE=1`).

**Unverified:** no compile/test/fmt or post-fix boot probe has run. Keep validation at 0% and do not claim the MFC startup path is cleared. Follow the canonical combined handoff for the complete evidence and next validation sequence.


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

## 16-bit IDT task-gate follow-up — 2026-12-25

The user reran `cpu::tests::idt_task_gate_enters_16_bit_tss_and_pushes_error_code` after commit `53faa4a`, which separated the outgoing 32-bit and incoming 16-bit data/stack descriptors.

Result: **FAIL (0 passed, 1 failed, 637 filtered out)**. The test ended in a triple fault while attempting to deliver #DF at EIP `0x00401000`:

- The prior #GP could not be delivered because IDT vector `0x0d` exceeds the configured IDTR limit.
- The subsequent #DF could not be delivered because IDT vector `0x08` also exceeds the configured IDTR limit.

This is currently an exception-observation/fixture problem: the undersized IDT hides the first fault that caused task-gate entry to fail. It does not yet tell us whether the original fault is in the task-switch path, descriptor setup, TSS data, or stack/error-code push.

Next: inspect the full fixture around `runtime/src/cpu.rs:21269`; make the test IDT large enough and provide valid #GP/#DF gates so the first underlying exception can be observed. Preserve the production fault path and do not change the test's expected architectural behavior until the original fault is known. Rerun this exact test before any full-suite conclusions. No fresh full-suite, fmt, release-build, or retail-boot result exists.

## 16-bit IDT task-gate nested IRET — fixture diagnosis and correction — 2026-12-25

After the user reported the task-gate test triple fault, source inspection identified the likely original #GP: `Cpu::new` initializes FS=0x30 and GS=0x38, but the test GDT assigns selector 0x30 to the incoming TSS descriptor and ends at selector 0x37. The outgoing 32-bit task's saved FS/GS are therefore invalid when NT IRET later tries to restore that task. The IDT limit of 31 then prevents #GP and #DF delivery, producing the observed triple-fault message.

This matches the existing nested-task IRET fixture, which explicitly seeds FS/GS to valid data selector 0x10. Commit `f7eccd03d214d30f017a0054bb1d858c09eb38d4` now adds the same two assignments to `idt_task_gate_enters_16_bit_tss_and_pushes_error_code` before the outgoing task is saved. Test-fixture correction only; production code is unchanged.

Validation is pending. Pull and rerun the exact focused task-gate test before treating this diagnosis as confirmed.


## 2026-12-25 follow-up: 16-bit task-gate test assertion correction

- Local focused test after commit `f7eccd0` no longer triple-faults. It reaches the post-NT-IRET descriptor-state assertions, then fails because the old/backlink 32-bit TSS descriptor at GDT offset `0x28` is observed as `0x8B` (busy) while the test incorrectly expected `0x89` (available).
- Cross-check: `nested_task_iret_restores_backlink_task_and_clears_abandoned_busy_nt` expects the backlink/original task descriptor to remain busy (`0x8B`) after NT IRET, while the abandoned/current nested task descriptor becomes available. The current test's old TSS is at `0x28`; its incoming 16-bit TSS is at `0x30`. Therefore the old descriptor expectation at `gdt_base + 0x2d` must be `0x8B`, not `0x89`. This is a test expectation correction, not a production runtime change.
- Pushed correction: `3c4796ba4632a3e0fdc6164748e4ff5e41155b7f` — `test: expect backlink TSS to remain busy after NT IRET [skip ci]`.
- Validation status: correction is pushed but **not yet locally validated**. Next run the exact focused test, then proceed to broader validation only if it passes. Do not infer full-suite status from this focused test.


## 2026-12-25 validation update: 16-bit task-gate NT IRET

- User pulled through commit `1650b93` and reran the exact focused test after the test-only busy-bit expectation correction.
- Confirmed local result: `cpu::tests::idt_task_gate_enters_16_bit_tss_and_pushes_error_code ... ok`; test result `1 passed; 0 failed; 637 filtered out`.
- This validates the fixture FS/GS selector correction and the corrected NT IRET descriptor expectation for this focused test. It does **not** establish full-suite health or retail boot/gameplay readiness.
- Compiler still reports 23 warnings (unreachable patterns, unnecessary mutability, dead code, etc.); warnings did not fail this focused test.
- Next validation step: run the task-switch/task-gate focused test group, then rustfmt check and the full runtime test suite. Preserve branch/CI constraints; no CI before 2027-01-01.

## Full-suite green checkpoint — 2026-12-25

- Branch `runtime/v0-bootstrap`; starting HEAD `d7b8803`; tree clean and synced with `origin/runtime/v0-bootstrap`.
- Inspected formatting check output: 986 diff hunks across `runtime/src/cpu.rs` (947), `runtime/src/paging.rs` (36), and `runtime/src/main.rs` (3), all rustfmt formatting (including rustfmt's module-order normalization in `main.rs`). Applied `cargo fmt --manifest-path runtime/Cargo.toml` (needed two passes for rustfmt to converge). Formatting-only change; no production logic, expected behavior, assertions, or tests were altered.
- Source commit: `0533617261f832c18960c46bddbff06a3cc920bd` — `style: apply rustfmt to runtime sources [skip ci]`.
- Exact validation commands and fresh local results:
  - `cargo fmt --manifest-path runtime/Cargo.toml -- --check` — exit 0, no diff.
  - `git diff --check` — exit 0.
  - `cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime` — **638 passed; 0 failed; 0 ignored; 0 filtered out** (exit 0).
- Prior focused checkpoint remains confirmed: `task_gate` 13/13 passed, `task_switch` 19/19 passed (32/32 combined).
- Remaining failures: none in the full runtime test suite. Remaining compiler warnings: **23** (7 unreachable pattern, 5 unnecessary `mut`, plus dead-code/unused-item warnings; cargo's test build summary reports 23 warnings). No warning cleanup was part of the formatting commit.
- No CI was triggered; every commit ends with `[skip ci]`. No release build or retail boot probe was run in this pass.
- Next concrete runtime milestone: run `cargo build --manifest-path runtime/Cargo.toml --release`, then rerun the controlled `recoil-boot-probe.fish` with the same Recoil.exe and MFC42.DLL inputs, preserve logs and compare input hashes, and audit the first failing provider boundary from source + trace. Do not claim MFC42 attach, `InitApplication`, `AfxWinMain`, Recoil `InitInstance`, main-menu rendering, or gameplay until fresh trace evidence proves them.


## Retail boot-probe checkpoint — 2026-12-25 12:25 IST

The controlled retail probe archive `20261225-122507.tar.gz` was inspected. At branch `runtime/v0-bootstrap`, HEAD `af9020dacfd8c2ab154313d64aa5bc83869035ca`, the probe used exact expected retail Recoil.exe and MFC42.DLL hashes and the existing release runtime.

Observed:
- MFC42 mapped at `0x5f400000`, entrypoint `0x5f406c92`; initialization code and CRT `__dllonexit` calls executed.
- `messages.dll` loaded at `0x10000000`.
- Window class `recoilclass`, title `recoil`; ShowWindow and UpdateWindow called.
- DirectDraw initialized a 1024x768x16 primary surface.
- Framebuffer produced retail splash artwork (1024x768; 325,216 non-black pixels).
- Previous `MSVCRT.dll!memset` provider argument issue did not recur.
- Probe exhausted the 2,000,000-instruction budget in the repeated `PeekMessageA` polling path (36,033 recorded calls; final EIP `0x0048ae78`). Exit code 0 is not proof of normal application completion.

The next Phase D/runtime integration focus is user32 message-pump correctness: inspect PeekMessageA/GetMessageA/TranslateMessage/DispatchMessageA/PostMessageA, MSG layout and queue lifecycle, window-procedure routing, and whether startup-generated messages are enqueued and drained. Do not inject arbitrary messages to force progress. First add narrow behavioral tests for queue empty/nonempty, filters, PM_NOREMOVE/PM_REMOVE, and dispatch. Then make the minimal implementation correction and repeat the same controlled probe with unchanged input hashes.

Do not claim AfxWinMain, InitApplication, InitInstance, main menu, or gameplay until proven by trace/source evidence. Preserve all probe logs and follow repository safety/CI rules.


## Follow-up retail idle-loop disassembly — 2026-12-25

A source-independent disassembly of the exact retail `Recoil.exe` (SHA-256 matches the recorded input) corrected the initial interpretation of the repeated PeekMessage trace:

- At `0x00442d49`, the game calls its imported `PeekMessageA` with arguments `[MSG*, 0, 0, 0]`; the fifth argument (flags) is 0, i.e. PM_NOREMOVE.
- At `0x00442d4b`, it tests EAX. If a message is available, it follows the message-processing branch. If no message is available, it branches to `0x00442d72`.
- The empty-queue branch sets ECX to `0xffffffff` and calls `0x0048ae70`, then calls the Recoil-owned method at `0x00443140`, before continuing its idle/frame processing and returning to the loop.
- The last probe EIP `0x0048ae78` is inside the first called routine, after the empty-queue branch. It is not inside the PeekMessage provider itself.
- Trace evidence shows the startup queue was not simply ignored: the startup messages were dispatched to the real MFC window procedure, including WM_SHOWWINDOW, WM_ACTIVATEAPP, WM_NCACTIVATE, WM_ACTIVATE, WM_SETFOCUS, WM_SIZE and WM_PAINT. Menu draw also occurred.

Therefore, repeated empty PeekMessage polling is consistent with the retail application's idle loop. Do not treat it as a confirmed queue defect, do not change PeekMessage/GetMessage semantics, and do not inject arbitrary input as a workaround.

Next investigation: identify the responsibilities of the `0x0048ae70` MFC routine and the `0x00443140` Recoil method using the retail disassembly plus runtime traces; determine whether the loop is advancing the intro/splash/video or waiting for a real user action. The current 2,000,000-step probe ended too early to establish that. A carefully bounded longer probe is now the next useful experiment, preserving identical input hashes and full logs. If input is later needed, use only the existing explicit `RECOIL_INJECT_INPUT` harness option after confirming the intended screen/state and input semantics.


## Extended retail idle-loop probe — 2026-12-25 12:40 IST

Evidence archive: `20261225-124052.tar.gz` (user supplied; inspected). Exact input hashes remained unchanged:
- Recoil.exe: `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`
- MFC42.DLL: `f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1`

Probe used `--no-build --max-steps 4000000`; runtime build and probe wrapper both returned exit code 0. Guest stop reason is still **instruction budget exhausted**, at exactly 4,000,000 guest instructions. Final guest state: EIP `0x00442da0`, EAX `1`, ESP `0x7fffef04`, EBP `0x7fffef40`. This is not normal application termination.

Trace counts show the same repeatable idle cycle:
- `0x00442d3d`: 77,699
- `0x00442d72`: 77,691
- `0x00442d7c`: 77,691 (call to Recoil method `0x00443140`)
- `0x00442fbc`: 77,690
- `0x00443140`: 77,692
- `0x0048ae70`: 77,691 (MFC helper)

Retail disassembly clarifies the cycle:
- `0x00442d49` calls `PeekMessageA(MSG*, NULL, 0, 0, 0)`; flags 0 means PM_NOREMOVE.
- Empty result enters `0x00442d72`, calls MFC helper `0x0048ae70`, then calls `0x00443140`.
- `0x00443140` is a tiny accessor returning the dword at `[ECX+0xd8]`.
- The caller stores that result in EDI, tests `[ESI+0xd0]`, then checks `[ESI+0x144]`. The branch at `0x00442da0` can go to `0x00442fbc`; that path tests EDI and returns to the top of the poll if EDI is zero. When EDI is nonzero it invokes the object's vtable method at offset `+0x10`, and if that returns zero it also loops.
- The MFC helper at `0x0048ae70` first reads global `0x0056aa28`; if zero, it returns zero immediately. The trace shows it repeatedly returns to the same caller. Do not assume what the global represents until its references are audited.

Framebuffer SHA-256: `25e66755fd5966682c6b14675255b417167fd2f40cfcc950d06221dee256db07`; still 1024x768 with 325,216 non-black pixels. No new API boundary, crash, or additional visible state transition is evidenced by this run. The run log is ~64.8 MB and repeats the same small control-flow cycle.

Next task is **not** to raise the instruction budget again blindly. Inspect the retail object layout and references around `ESI+0xd0`, `ESI+0xd8`, `ESI+0x144`, and global `0x0056aa28`; identify what object/state is being polled and what real event or dependency makes it nonzero. Correlate with initialization writes and MFC call semantics. Add narrowly scoped runtime tracing (behind an opt-in environment variable) only if static dataflow is insufficient. Preserve the existing 4M trace and framebuffer. Do not inject input or alter message queue semantics without evidence.

Repository state in the archive: branch `runtime/v0-bootstrap`, HEAD `7a66ea10a69340d8872bafd4f9ad2b60d4c54464`, synced with origin; only the two generated log directories/archives were untracked. No source changes were made by this probe.


## Static xref follow-up for idle-loop state — 2026-12-25

Using the exact uploaded retail executable (SHA-256 `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`), a broader disassembly search found important references:

- MFC global `0x0056aa28` is written to 1 at `0x00489d3f` and cleared at `0x00489e2c`; the helper at `0x0048ae70` reads it at `0x0048ae73`. Its zero/nonzero lifetime is therefore controlled by MFC code, not the Recoil message queue. The semantic name/meaning still needs identification from the surrounding MFC routine and callers.
- Recoil object fields `[ESI+0xd0]` and `[ESI+0xd8]` have numerous reads/writes in the retail executable, including initialization paths around `0x0040da53`/`0x0040da5f`, state transitions around `0x004184f8`–`0x00418f4a`, and the current loop around `0x00442d83`–`0x00442d9b`. Do not assign meanings from offsets alone.
- `[ESI+0x144]` is also used across several state-management paths; it is read in the loop at `0x00442d91` and written in initialization/transition code around `0x00442cc8`, `0x004428bb`, and `0x0044291b`.

Recommended next static audit:
1. Disassemble `0x00489d00`–`0x00489e60` and `0x0048ae70`–`0x0048af20` to identify the MFC global's scope and cleanup.
2. Disassemble the full Recoil function containing `0x00442d3d` and the earlier initialization/transition functions that write `+0xd0`, `+0xd8`, and `+0x144`.
3. Trace the exact object pointer in ESI and its constructor/initialization callsites before changing runtime behavior.
4. If runtime instrumentation is needed, log only the object pointer, these three fields, and the MFC global at a low frequency or on value changes, behind an opt-in flag. Avoid another multi-million-line trace.


## 4M-step retail idle-path follow-up — 2026-12-25 12:40 IST

Archive inspected: `20261225-124052.tar.gz` (user-provided; full `boot-probe.log`, `environment.log`, `summary.txt`, and 1024x768 PPM present).

Run facts:
- Branch `runtime/v0-bootstrap`; HEAD at probe time `7a66ea10a69340d8872bafd4f9ad2b60d4c54464`.
- Exact retail input hashes still match: Recoil.exe `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`; MFC42.DLL `f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1`.
- Existing release runtime used with `--no-build --max-steps 4000000`; no `RECOIL_INJECT_INPUT` set.
- Probe exit code 0; stop reason explicitly `instruction budget exhausted (4000000)`; final EIP `0x00442da0`, EAX 1, ESP `0x7fffef04`.
- Trace counts: `PeekMessageA` 77,699; calls at `0x0048ae70` 77,691; calls at `0x00443140` 77,691. Framebuffer remains 1024x768 with 325,216 non-black pixels; SHA-256 `25e66755fd5966682c6b14675255b417167fd2f40cfcc950d06221dee256db07`.
- Startup/menu evidence remains present: actual MFC window messages dispatched; Recoil menu loaded/set and drawn. The menu trace shows Game, Campaigns, Options, Help; Campaigns was removed by game code; Help submenu contained Online Manual and About Recoil.

Important correction / exact retail disassembly:
- `0x00443140` is not a simple fixed `[ESI+0xD8]` accessor. It reads an index from `[ECX+0xC8]`, clamps invalid indices to return zero, and otherwise returns `[ECX + index*4 + 0xD8]`. This is a 16-slot object pointer lookup.
- At `0x00442D72` (empty PeekMessage branch), retail code calls `0x0048AE70`, then `0x00443140`; it stores the returned slot pointer in EDI, checks `[ESI+0xD0]`, then checks `[ESI+0x144]`. When `[ESI+0x144]` is zero, it branches to `0x00442FBC`.
- The branch at `0x00442FBC` tests EDI; if nonzero it calls the slot object's vtable method at offset `+0x10`. If that returns nonzero, it calls the owning object's vtable method at `+0xA8`, then calls the imported function at IAT slot `0x004CC6B8`, and loops. If EDI is zero, it returns directly to the message-loop check at `0x00442D3D`.
- The MFC helper `0x0048AE70` reads global `0x0056AA28`; if zero it returns EAX=0 at `0x0048AE91`. Otherwise it checks `0x0056AA40` and proceeds through an indirect vtable call at `[object_vtable+0x64]`. In this 4M run, the repeated return address is `0x00442D7A`, consistent with the early-return path; do not claim the later indirect method executes on each idle iteration.
- The 4M run ends at `0x00442DA0`, just before the conditional branch to `0x00442FBC`; the trace does not expose the live values of ESI, the slot index, EDI, or object fields. Therefore the precise branch outcome and object state are not yet established.

Next investigation (do not change message queue semantics):
1. Inspect the runtime's existing register/memory tracing options and add a narrowly scoped, opt-in trace at the retail EIPs `0x00442D72`, `0x00442D75`, `0x00443140`, `0x00442D83`, `0x00442D91`, and `0x00442FBC` (or use an existing generic trace facility if it can report the needed values).
2. Capture ESI, ECX, [ESI+0xC8], [ESI+0xD0], [ESI+0x144], the selected slot pointer at [ESI+0xD8+index*4], and the return from slot vtable +0x10. Keep instrumentation opt-in and bounded; avoid flooding 4M trace output.
3. Identify the owner object's construction/initialization and the 16 slot population paths by cross-referencing writes to offsets +0xC8, +0xD0, +0xD8..+0x114, and +0x144 in the retail binary.
4. Identify IAT slot `0x004CC6B8` from the PE import table before assigning meaning to the call.
5. Add tests for any runtime behavior found to be missing only after evidence identifies the missing contract. Then rerun the same retail probe and preserve the archive.

Do not describe the loop as a proven queue bug, do not synthesize input, and do not increase the instruction budget again until the object state and hot path are instrumented. Continue to obey branch/CI safety rules.


## Static follow-up: retail object state and quit path — 2026-12-25

Further analysis of the verified retail PE32 executable resolves one of the previous open questions:

- IAT slot `0x004CC6B8` is `USER32.dll!PostQuitMessage` (confirmed by `objdump -p` import table).
- At `0x00442FBC`, after checking the selected slot object pointer in EDI, Recoil calls the slot object's vtable method at `+0x10`. If nonzero, it calls the owner object's vtable method at `+0xA8`, then calls `PostQuitMessage(0)`. This is a deliberate quit-request path, not a generic sleep call.
- The 16-slot lookup at `0x00443140` uses owner field `+0xC8` as an index and returns the selected pointer from `+0xD8 + index*4`; values outside [0,15] return null.
- Initialization at `0x00442C80` clears fields `+0xD0`, `+0xC4`, and `+0x144`, sets `+0xC8` to -1, and clears the 16 dword slot array beginning at `+0xD8`. This establishes a default unselected/empty state for this object layout.
- Another constructor-like path at `0x0040DA00` clears a different object's fields around `+0xC0..+0xDC`; do not conflate this layout with the `0x00442C80` owner object without proving the class relationship.
- Code at `0x00440DE52` (exact address `0x0040DE52`) writes `2` to `[ECX+0x144]` and copies a value into two other objects' `+0x144` fields. This is one candidate state-population path, but its caller/object identities still need to be traced.
- The 4M probe ends at `0x00442DA0`, before the conditional branch to `0x00442FBC`; it does not establish whether the quit path would be taken.

Next source/disassembly audit:
1. Trace the owner object's construction and initialization call chain around `0x00442C80` and the callers of the method beginning at `0x00442D00`.
2. Identify writes to `+0xC8`, `+0xD0`, `+0x144`, and the 16 pointer slots `+0xD8..+0x114` specifically for this object, distinguishing unrelated structures that reuse the same offsets.
3. Determine why the index starts at -1 and when it is set to a valid [0,15] slot. Follow the slot pointer's construction and vtable implementation at +0x10.
4. Trace the caller/registration path for the `+0x144` state value and determine what causes it to remain zero in the current run.
5. Only after the relevant object fields and branch outcome are observable, add a small opt-in runtime trace or guest-memory snapshot. Do not modify the user32 message queue and do not inject input yet.



## Follow-up static audit: owner-object initialization and idle-path semantics — 2026-12-25

Verified against the uploaded retail PE32 executable (SHA-256 `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`) with fresh `objdump -D -Mintel` output:

- **Corrected call identification:** IAT `0x004CC6B8` is `USER32!PostQuitMessage`. The call at `0x00442FDF` passes zero. It is reached only if the selected slot object exists, its vtable method at `+0x10` returns nonzero, and the owner object's vtable method at `+0xA8` returns to the caller. This is a conditional quit-request path, not the normal unconditional idle path.
- **Owner constructor:** `0x00442C70` clears the 16-slot array `[ESI+0xD8 .. +0x114]`, initializes `+0xC8=-1`, and clears `+0xD0`, `+0xC4`, and `+0x144`. A containing-object constructor at `0x0042DFA0` calls it with `ECX=ESI` at `0x0042DFC0`. This gives a concrete construction chain for this owner object.
- **Owner initialization/activation:** method `0x00442C10` checks a virtual method at owner vtable offset `+0xAC`. If that returns nonzero, it sets `[ESI+0xD0]=1`, clears `+0xD4`, and calls `0x00443160`. The latter starts by retrieving the selected slot through `0x00443140`, then allocates/builds a small record. If the initial virtual check returns zero, the method follows alternate virtual calls and does not set `+0xD0` in that path.
- **Slot lookup:** `0x00443140` reads index `+0xC8`; negative or >=16 returns null, otherwise it returns `[ECX+0xD8+index*4]`. The caller at `0x00442D7C` stores this in EDI.
- **Main polling method:** the function beginning at `0x00442D00` polls messages, calls MFC helper `0x0048AE70`, retrieves the selected slot, and tests `+0xD0`. If `+0xD0` is zero it follows the separate message-wait path at `0x00442FEA`; if nonzero it checks `+0x144`. When `+0x144` is zero, it reaches the conditional `PostQuitMessage(0)` path at `0x00442FBC`. When nonzero, it enters the state/record processing path from `0x00442DA6`.
- **MFC helper:** `0x0048AE70` reads global `0x0056AA28`; zero returns 0. If nonzero, it checks `0x0056AA40`; if that is nonzero it returns -1. Otherwise it proceeds through an indirect call at the MFC object's vtable offset `+0x64`. MFC initialization at `0x00489D00` sets `0x0056AA28=1` after successful setup; cleanup at `0x00489E10` clears it. This is MFC subsystem lifecycle state, not evidence of a broken Win32 message queue.
- **Candidate +0x144 writer:** `0x00440DE52` writes 2 to the object passed at `[EBP+0x10]` and copies EBX to two other objects' `+0x144` fields. This is a real writer, but object identity and its relationship to the owner instance from `0x00442C70` are not yet proven. Do not equate same offsets across objects.
- **Probe limit:** the 4M run stops at `0x00442DA0`, immediately before the conditional branch. It does not expose ESI, EDI, `+0xC8`, `+0xD0`, `+0x144`, or the selected slot value at that instant. No branch outcome can be inferred from final EAX alone.

Next work:
1. Trace the actual containing-object lifecycle from `0x0042DFA0` through `0x00442C70` and `0x00442C10`; determine which virtual implementation is selected at vtable offsets `+0xAC`, `+0xA8`, and the slot object's `+0x10`.
2. Audit all writes to owner `+0xC8`, `+0xD0`, slot array `+0xD8..+0x114`, and `+0x144`, proving object identity at each callsite. In particular, establish whether the 0x40DE52 writer touches this owner or a different structure.
3. Inspect existing runtime trace support before implementing anything. Prefer a bounded opt-in trace that records first N and then sparse samples at `0x00442D72`, `0x00442D7C`, `0x00442D83`, `0x00442D91`, `0x00442DA0`, and `0x00442FBC`; include ESI, EDI, slot index, selected pointer, `+0xD0`, `+0x144`, and MFC global `0x0056AA28`. No behavior changes.
4. Do not change PeekMessage/GetMessage semantics, synthesize input, or increase the instruction budget until the object state is observable.

The previous 4M probe evidence and its archive remain unchanged. No runtime source change or test result is claimed by this static audit.


## Bounded retail owner-state trace added — 2026-12-25

Source commit: `6a67a4733c740a340725260fa46b4a3057cd8371` — `debug: trace retail owner idle state [skip ci]`.

This is instrumentation-only in `runtime/src/cpu.rs`, gated by the existing `RECOIL_EIP_TRACE` environment variable. It extends the existing first-12-occurrences-per-EIP trace to include owner initialization and the idle-loop decision points:
`0x00442C70`, `0x00442C81`, `0x00442CC8`, `0x00442D00`, `0x00442D72`, `0x00442D75`, `0x00442D7A`, `0x00442D7C`, `0x00442D81`, `0x00442D83`, `0x00442D89`, `0x00442D91`, `0x00442D9B`, `0x00442D9E`, and `0x00442DA0`.

At those EIPs it now records the selected slot pointer computed from owner `+0xC8` and the 16-entry array at `+0xD8`, plus the selected object's vtable and vtable target at `+0x10`. Existing register and owner-field output includes ESI, EDI, `+0xC8`, `+0xD0`, and `+0x144`. The trace is bounded to 12 records per watched EIP and does not alter guest state or call behavior.

Validation status: source edit has been committed; **format/build/tests have not yet been run**. Do not describe this instrumentation as compiled or validated.

Next local validation on the user's branch:
1. `git pull --ff-only origin runtime/v0-bootstrap`
2. `cargo fmt --manifest-path runtime/Cargo.toml -- --check`
3. `cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime`
4. If those pass, run the existing retail boot probe with `RECOIL_EIP_TRACE=1` and a modest instruction budget (same retail input hashes; no input injection). Keep the output archive. The existing trace emits only the first 12 records per watched EIP, but other watched EIPs also produce records; inspect output size before increasing the budget.
5. Report the ESI owner pointer, index, selected slot, `+0xD0`, `+0x144`, and selected method target at the relevant loop EIPs. Do not infer the branch outcome from final EAX alone.

No CI should be triggered. Continue to preserve branch `runtime/v0-bootstrap`, avoid `main`, and keep `[skip ci]` on commits.


## User-local retail input discovery — 2026-12-25

The user located the retail executable and several candidate MFC42 DLLs on their CachyOS machine.

Confirmed Recoil executable path:
`/home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe`

Candidate MFC42 DLL paths found with a filesystem search:
- `/home/jaspreets/.local/share/wineprefixes/recoil/drive_c/windows/syswow64/mfc42.dll`
- `/home/jaspreets/.wine98/drive_c/windows/syswow64/mfc42.dll`
- `/home/jaspreets/Development/recoil-recomp/game/mfc42.dll`
- `/home/jaspreets/Recoil_Extract/msvc_dlls/mfc42.dll`
- `/mnt/9752ba4d-71c6-4c79-9f4f-15507e9fe930/Desktop/RE Recoil/RE cab/Msvc_DLLs/mfc42.dll`

The matching DLL must be selected by SHA-256, not filename or location. Expected retail DLL hash from previous controlled probes:
`f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1`

At handoff time, candidate hashes have **not yet been supplied or compared**, so the correct DLL path is not established. Next action: user runs `sha256sum` on all five candidates and shares output. Use only the candidate matching the expected hash for the controlled boot probe. Do not silently substitute a Wine-prefix copy or another build.

Once identified, the probe command will be:
`fish ./recoil-boot-probe.fish /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe <matching-MFC42-DLL-path> --max-steps 2000000`

No source changes, test results, or CI actions are associated with this input-discovery step.


## Retail MFC42 candidate hashes verified — 2026-12-25

The user supplied SHA-256 output for all five candidate DLL paths. **All five match** the expected retail hash:
`f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1`

Therefore any of the five paths is byte-identical to the DLL used by the previous controlled probes. Recommended convenient path for the next run:
`/home/jaspreets/Development/recoil-recomp/game/mfc42.dll`

Confirmed executable:
`/home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe`

Exact next command from repository root (Fish):
`fish ./recoil-boot-probe.fish /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe /home/jaspreets/Development/recoil-recomp/game/mfc42.dll --max-steps 2000000`

Before running the probe, pull branch `runtime/v0-bootstrap` and validate the new instrumentation:
`git pull --ff-only origin runtime/v0-bootstrap`
`cargo fmt --manifest-path runtime/Cargo.toml -- --check`
`cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime`

The probe script enables `RECOIL_EIP_TRACE` itself. It will build the release runtime unless `--no-build` is supplied. If validation passes, run the probe normally (without `--no-build`) and upload the resulting timestamped log directory as an archive. No need to copy DLLs; all five candidates are verified byte-identical. No CI.


## First bounded owner-state runtime trace — 2026-12-25 12:54 IST

Archive: user-provided `20261225-125452.tar.gz`.

Validation/evidence:
- Branch `runtime/v0-bootstrap`; HEAD `3cf0aa740144934b535557d978a75dfc81b0f710`.
- Exact retail inputs verified again: Recoil.exe SHA-256 `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`; MFC42.DLL SHA-256 `f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1`.
- Release build succeeded (exit 0), with 38 warnings and no errors. The archive does not contain `cargo fmt --check` or `cargo test` output; do not claim those were run/passed.
- Probe exited 0 but stopped because the 2,000,000 guest-instruction budget was exhausted. This is not a normal application exit.
- Framebuffer remains 1024x768, SHA-256 `25e66755fd5966682c6b14675255b417167fd2f40cfcc950d06221dee256db07`; menu trace still shows Game, Options, Help and the removal of Campaigns.

Runtime state, directly observed in the first 12 trace records:
- Owner object ESI = `0x004F3CA8`, vtable = `0x004D09E0`.
- At entry to the main poll routine (`0x00442D00`), `+0xC8=-1`, `+0xD0=0`, `+0x144=0`.
- By the empty-message poll path (`0x00442D72` onwards), `+0xD0=1`, while `+0xC8` remains `0xFFFFFFFF` and `+0x144` remains 0.
- At `0x00442D7C` / slot lookup `0x00443140`, index -1 is invalid; lookup returns EAX=0. At `0x00442D83`, EDI=0. The 16-slot array's first entry at `+0xD8` is also zero.
- At `0x00442D91`, EAX=1 is the result of `sete cl` / subsequent test setup; do not treat it as a general application state code. `+0x144` is still zero.
- At `0x00442DA0`, the branch condition is true and execution reaches `0x00442FBC`; EDI is zero there, so the code returns to the message poll loop without calling the slot object's virtual method or requesting quit.
- Therefore the observed loop is explained by a concrete owner state: owner active (`+0xD0=1)), no selected slot (`+0xC8=-1)), no selected slot pointer, and `+0x144=0`. This is not evidence of a broken Win32 message queue. It does not yet establish why the slot index remains -1 or which startup/registration path should set it.

Important trace instrumentation note:
- Existing bounded `RECOIL_EIP_TRACE` records show the owner state, selected slot, slot vtable, and +0x10 method target. The new slot lookup trace correctly avoids dereferencing an invalid index.
- The trace currently does not watch the owner activation method `0x00442C10` or the owner constructor entry `0x00442C70` (the latter did not appear in the run). Add those specific addresses plus the vtable callback targets to the watch list only if needed; no broad trace expansion.

Next research:
1. Audit every retail write to owner `+0xC8` and the slot array `+0xD8..+0x114`, then prove which writes target the object at `0x004F3CA8` (or its constructor/caller chain). The decisive missing transition is from index -1 to a valid [0,15] index, or a different owner initialization path if this object is not expected to select a slot during boot.
2. Inspect the virtual target actually called by `0x00442C10` at owner vtable `+0xAC`; determine why activation sets `+0xD0=1` while the selected slot remains unassigned.
3. Trace constructor/registration code and callers that populate the slot array. Do not assume that another object's +0x144 writer or matching field offsets belong to this owner.
4. Add narrowly targeted write tracing only if static xrefs cannot prove the owner-specific writer. Preserve bounded output and do not alter message queue behaviour or synthesize input.
5. No need to increase the instruction budget yet; this 2M run already captures the decisive stable state.

No gameplay claim: this remains a rendered retail startup/menu state, not proven interactive gameplay. No CI.


## Retail slot-index dataflow and next trace points — 2026-12-25

A fresh static disassembly of the verified retail executable (same SHA-256 recorded above) reveals where this owner object's slot index can change:

- In the owner poll routine at `0x00442D00`, the no-message path reaches `0x00442D72`, MFC helper `0x0048AE70`, and slot lookup `0x00443140`. It then observes the current owner fields.
- The event-processing path begins after the owner state `+0x144` is nonzero and reaches event-type dispatch around `0x00442DC9`–`0x00442DD7`.
- One event case at `0x00442E3A) reads a payload object from the event record, validates it, and can use the current selected slot. Another case at `0x00442E97) clears the current slot pointer and decrements the index.
- A registration/add-slot path at `0x00442E3A)–`0x00442E95` can increment `[ESI+0xC8]` at `0x00442E6D` and store an object pointer into `[ESI+index*4+0xD8]` at `0x00442E8E`. This is the direct owner-specific index/slot population path in this function.
- The trace did not hit any of these event-processing addresses in the 2M run. Therefore the current evidence says the owner remains at index -1 because no qualifying event reached this registration path during the observed run. It does not yet tell us whether the event should have been generated during startup, requires user input, or is intentionally deferred until later.

Instrumentation-only follow-up commit: `e2948c0a20bc7bb7c99a2a7360afd73e7fb5ca16` — `debug: trace retail event slot transitions [skip ci]`. It adds the event dispatch, slot increment/store, removal, and state-transition EIPs (`0x00442E3A`, `0x00442E45`, `0x00442E63`, `0x00442E6D`, `0x00442E70`, `0x00442E85`, `0x00442E8E`, `0x00442E97`, `0x00442EA2`, `0x00442EB1`, `0x00442EC6`, `0x00442EDC`, `0x00442EE2`, `0x00442EF6`, `0x00442F01`, `0x00442F11`, `0x00442F28`, `0x00442F3A`, and `0x00442FBC`) to the existing bounded `RECOIL_EIP_TRACE` list. These records reuse the existing owner/register/slot field output. This commit has not yet been locally built or tested.

Next probe should use the same exact retail inputs and a 2M budget initially. Inspect whether any new event-path addresses are reached, and whether `+0xC8` transitions from -1 and a slot pointer is stored. If none are reached, investigate which actual Win32/MFC message or initialization callback is supposed to enqueue/dispatch the event; do not synthesize one. Do not infer that user input is required without tracing event creation/callers.

## Retail event-slot probe and producer audit — 2026-12-25 13:01 IST

### Latest controlled probe

Evidence archive: user-supplied `20261225-130112.zip`.

- Branch: `runtime/v0-bootstrap`
- HEAD: `629769dad2516a8cddb9ce05c42f3b705615413a`
- Exact retail inputs verified:
  - Recoil.exe SHA-256: `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`
  - MFC42.DLL SHA-256: `f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1`
- Build exit code 0; probe command exit code 0.
- Probe stopped at its 2,000,000 guest-instruction budget. This is not a normal application exit.
- Framebuffer remains 1024x768; SHA-256 `25e66755fd5966682c6b14675255b417167fd2f40cfcc950d06221dee256db07`.
- Worktree tracked state clean and synced with origin; only timestamped probe artifacts are untracked.
- The full runtime test suite and fmt check were run immediately before this probe: 638 passed, 0 failed, 0 ignored; fmt check passed. Compiler emitted 39 warnings, including unreachable-pattern warnings in CPU trace matching. These validation results are from the user's pasted terminal log, not from the probe archive itself.

### Event trace result

The newly watched registration/removal addresses did not appear in the boot-probe trace:
`0x00442E3A`, `0x00442E45`, `0x00442E63`, `0x00442E6D`, `0x00442E70`, `0x00442E85`, `0x00442E8E`, `0x00442E97`, `0x00442EA2`, `0x00442EB1`, `0x00442EC6`, `0x00442EDC`, `0x00442EE2`, `0x00442EF6`, `0x00442F01`, `0x00442F11`, `0x00442F28`, and `0x00442F3A`.

The bounded trace hit `0x00442FBC` 12 times. Every captured sample had:
- ESI owner = `0x004F3CA8`, vtable = `0x004D09E0`
- EDI = 0; selected slot = 0
- owner `+0xC8 = 0xFFFFFFFF` (-1)
- owner `+0xD0 = 1`
- owner `+0x144 = 0`
- first slot `+0xD8 = 0`

Thus the new trace confirms the same stable idle/empty-slot state. It does not establish why a registration event is absent or whether one should occur before user interaction. Do not label this a message-queue defect.

### Fresh static audit of the verified retail Recoil.exe

A fresh `objdump -D -Mintel` audit was performed against the uploaded executable with the SHA-256 above.

1. **Containing-object constructor chain:** `0x0042DFA0` calls owner initializer/constructor `0x00442C70` at `0x0042DFC0`. It later installs owner vtable `0x004D09E0` at `0x0042E043`. This matches the runtime owner vtable observed at ESI `0x004F3CA8`.
2. **Owner initialization call chain:** `0x0042E490` calls `0x00442C10` at `0x0042E4AD`. The owner vtable's `+0xAC` entry is `0x0042E220` (vtable base `0x004D09E0`, entry address `0x004D0A8C`). `0x00442C10` invokes that virtual method and, when it returns nonzero, sets owner `+0xD0=1`, clears `+0xD4`, and calls `0x00443160`. The observed `+0xD0=1` is therefore consistent with the activation branch having succeeded; it is not evidence that slot registration succeeded.
3. **Registration is event-driven in the poll routine:** at `0x00442D00`, event type 2 dispatches to `0x00442E3A`. That case reads an event payload, obtains the currently selected slot, calls slot/payload virtual methods, and on a successful predicate increments owner `+0xC8` at `0x00442E6D`, then stores the payload object into `[ESI + index*4 + 0xD8]` at `0x00442E8E`. Event type 1 dispatches to `0x00442E97`, clears the current slot, and decrements the index. These paths are not reached in the latest probe.
4. **The pending-event field:** after event-type handling, the poll routine advances its event cursor and decrements owner `+0x144` at `0x00442EF6`; the subsequent branch handles the empty count. The current trace sees `+0x144=0`, so no pending event record is processed.
5. **Do not conflate same-offset objects:** the separate writer at `0x00440DE52` writes `+0x144` on three pointer arguments from its own stack frame. The static listing alone does not prove those arguments include owner `0x004F3CA8`. The observed trace also reports a distinct manager-like pointer `0x004F3E48` at owner `+0xC4`-related diagnostics, while owner `+0xC4` itself is zero. Treat the objects separately until the caller and pointer identity are proven.
6. **Owner vtable detail:** entry `+0xAC` resolves to `0x0042E220`; entry `+0xA8` resolves to `0x00442A10`. The latter reads and clears the receiver's `+0xD0` field. Do not infer the slot object's `+0x10` target; no slot object is selected in the observed run.

### Next work — continue producer-side audit

Do not increase the instruction budget or change runtime/message behavior yet.

1. Trace the containing object's actual lifecycle from `0x0042DFA0` through the call to `0x00442C70`, then the `0x0042E490 -> 0x00442C10` activation call. Determine which objects are passed as `this` and how the runtime owner at `0x004F3CA8` relates to the containing object.
2. Follow `0x0042E220` and its call to `0x00442A50`; identify whether it constructs/registers the event producer or only performs unrelated initialization.
3. Trace all callers and dataflow into the writer at `0x00440DE52` and its sibling at `0x00440DFB8`. Prove whether any of their three `+0x144` targets can be the owner instance or its event-manager object.
4. Resolve the object rooted at `0x004F3E48`, its vtable/callback `0x0042E0F0`, and the relationship to the owner. Keep this distinct from owner `+0xC4` until pointer provenance is established.
5. Identify how the event record queue at owner offsets `+0x11C` through `+0x144` is populated. Follow writers of the event buffer, cursor `+0x124`, and count `+0x144`; establish the exact producer call path and event type before considering any runtime fix.
6. Only add a bounded write trace if static xrefs and caller analysis cannot prove pointer identity. No synthetic events, input injection, queue semantic changes, or speculative field writes.

No source implementation change was made during this audit. No gameplay claim is supported. Preserve all untracked probe archives/logs. Continue only on `runtime/v0-bootstrap`; never touch `main`; no reset/rebase/force push; no CI before 2027-01-01; all commits end in `[skip ci]`.

## Producer-side static trace — owner, global payload object, and event queue — 2026-12-25

Source: uploaded retail `Recoil.exe`, SHA-256 verified as `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`. Fresh disassembly with `objdump -D -Mintel`.

### Strongly established relationship

The global object at `0x004F3E48` is explicitly passed as an event payload to the owner at `0x004F3CA8` through the retail event-enqueue routine `0x00443160`:

- `0x00419800`: pushes zero, pushes `0x004F3E48`, loads ECX with `0x004F3CA8`, and calls `0x00443160`.
- `0x00434504`–`0x0043451A`: clears global `0x004F3E84`, loads ECX with `0x004F3CA8`, pushes zero and `0x004F3E48`, then calls `0x00443160`.
- These are two separate producer call sites targeting the same owner and payload object. This proves the relationship in the retail binary; it is no longer merely an offset-based hypothesis.

### Event queue layout and enqueue behavior

`0x00443160` is not the selected-slot registration function. It is an event-record enqueue routine for the owner:

1. Calls `0x00443140` to obtain the currently selected slot (owner `+0xC8` indexes the pointer array at `+0xD8`).
2. Allocates a 16-byte record and initializes:
   - record `+0x00 = 0`
   - record `+0x04 = 3` (event type 3)
   - record `+0x08 = first stack argument` (the payload pointer, `0x004F3E48` at both identified callers)
   - record `+0x0C = second stack argument` (zero at both identified callers)
3. Uses owner fields beginning at `+0x118) as queue/buffer state. The pending count is owner `+0x144`; the enqueue path increments it at `0x0044332E`–`0x00443303` (see full routine around `0x00443160) for growth/copy branches) and stores the record pointer into the queue storage.
4. If the owner already has pending records, the routine follows its buffer-growth/append path rather than overwriting the current record.

Important correction: the two confirmed callers enqueue **event type 3**, not the event type 2 registration path at `0x00442E3A`. Event type 2 is the separate branch that can increment `+0xC8` and populate a slot. Do not conflate queue insertion with slot registration.

### Consumer semantics

At `0x00442D00`, the owner poll loop reads the queue record at owner `+0x11C), obtains its type from record `+0x04), and dispatches:
- type 1 to `0x00442E97) (slot removal path),
- type 2 to `0x00442E3A) (slot registration path),
- type 3 to `0x00442DDD) (generic payload/event path).

For type 3, if a selected slot exists, its vtable method at `+0x18) is called. Then owner `+0xC8) is clamped into [0,15], the payload object's vtable method at `+0x0C) is called, and when that method returns zero the selected slot's corresponding method is called. The record cursor advances and owner `+0x144) is decremented. Therefore event type 3 is not itself the slot-registration operation.

### What this says about the latest probe

The latest 2M probe showed owner `0x004F3CA8` with `+0x144=0`, `+0xC8=-1`, and no selected slot. The new static xrefs prove that retail code has producer paths capable of enqueuing records for this owner, but the probe did not execute either identified producer call site (no runtime trace at these addresses was captured). Consequently:
- It is proven that `0x004F3E48` is used as an event payload for owner `0x004F3CA8`.
- It is proven that the two call sites enqueue type-3 records.
- It is **not** proven that these producer paths should execute during the observed boot/splash state.
- It is **not** proven that they are responsible for type-2 slot registration.
- It is **not** proven that the current runtime loses events or mishandles the event buffer.

### +0x144 writer correction

The earlier `0x00440DE52` and `0x0040DFB8` writes are in a multi-object initialization/setup routine. They write event count/state value 2 into three object pointers supplied through the routine's argument/descriptor data. The routine is not yet tied to owner `0x004F3CA8`; the two proven producer paths above instead call `0x00443160` directly, which appends event records and updates the owner queue state. Keep the setup routine's three target objects distinct until the caller supplies their identities.

### Next audit — prove producer reachability and event-type-2 origin

1. Find the vtable/callback references to `0x00419800` and establish when that callback is registered/invoked. It uses owner `0x004F3CA8` and payload `0x004F3E48`.
2. Trace the caller/dispatch context for `0x00434504)–`0x0043451A`; identify the object/event type represented by the source structure consumed by `0x004344B0).
3. Audit all callers of `0x00443160` and classify their payload/type arguments. Search for any producer that enqueues record type 2; that is the relevant slot-registration trigger.
4. Resolve the global payload object's constructor/vtable at `0x004F3E48` and the writes to its fields, including the relationship of `0x004F3E84` (cleared by the `0x00434504` caller).
5. If dynamic proof is needed, add bounded, opt-in traces at `0x00419800`, `0x00434504), `0x0043451A), `0x00443160), and the event consumer dispatch. Record owner, payload, record type, count before/after, and call stack/return address where the runtime supports it. Do not change queue semantics or synthesize events.

No runtime implementation change was made. No CI. Preserve branch `runtime/v0-bootstrap`, never touch `main`, preserve local changes, no reset/rebase/force push, and all commits end in `[skip ci]`.

## Follow-up: correct classification of 0x00443650 and vtable evidence — 2026-12-25

Source: uploaded retail `Recoil.exe`, SHA-256 `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`. PE32 section mapping was read from the executable's section table; do not map raw offsets to VAs by adding the image base.

### Correction to the previous lead

The earlier description of `0x00443650` as a possible separate registration interface was too speculative. Its body is:

- Calls `0x00443140` to retrieve the currently selected slot from the owner.
- Loads two stack arguments into EDI and EBX.
- Calls helper `0x004A26B0` with those arguments.
- If a selected slot exists, invokes that slot object's vtable method at `+0x24`, passing the two arguments.
- Returns the selected slot pointer (or zero) and uses `ret 8`.

The function itself does not enqueue a record, increment owner `+0xC8`, or write the slot array. It is a selected-slot operation, not evidence of a type-2 registration producer. Do not use it as the registration explanation.

### Vtable reference

The owner vtable installed by constructor `0x0042DFA0` is `0x004D09E0`. The pointer to `0x00443650` occurs at `0x004D0A94`, which is vtable offset `+0xB4` from that owner vtable. This ties `0x00443650` to the owner object's virtual interface. A second pointer occurrence is at `0x004D20D4`; its owning object/class is not established here.

Separately, the PE-correct mapping for the data pointer table containing `0x00419800` is VA `0x004CF0E0`, raw file offset `0x000CDEE0` in `.rdata`. Its first dword is `0x00419800`; following entries include `0x00404E80`, `0x004B5630`, and `0x004B5860`. This is vtable-shaped data, but no constructor/vptr assignment or callback registration for that table has yet been proven. Do not claim the callback's owning class from this table alone.

### Confirmed call-site inventory update

A direct relative-CALL scan of the executable's `.text` section found these direct callers of `0x00443160`:
`0x004091A5`, `0x004093F5`, `0x0041577B`, `0x00419035`, `0x0041980F`, `0x00419841`, `0x0041A17B`, `0x0041BE7C`, `0x0041C555`, `0x0042EAD5`, `0x0042EAF4`, `0x0042EC97`, `0x0042EE8F`, `0x004332FA`, `0x004334D5`, `0x0043451A`, `0x00435C59`, and `0x00442C5E`.

A direct relative-CALL scan found these callers of the type-1 producer `0x004434B0`:
`0x004070EA`, `0x00407107`, `0x0040916A`, `0x0040918A`, `0x004093DA`, `0x00409405`, `0x0040C703`, `0x00414FAA`, `0x00415754`, `0x00415760`, `0x0041A16A`, `0x0041A724`, `0x0041C538`, `0x0041C544`, `0x004353C2`, `0x00435B72`, `0x00435B99`, `0x00435BD1`, `0x00435BDD`, `0x00435C04`, `0x00435C10`, `0x00435C48`, and `0x00435C6C`.

No direct relative-CALL sites to `0x00443650` or `0x00419800` were found; both appear as function-pointer data. This is expected for virtual callbacks and means their invocation paths must be traced through the relevant vtable/object setup, not by searching only direct CALL instructions.

### Next research priority

1. Classify all `0x00443160` call sites by pushed payload and second argument; determine which, if any, build event type 2 (the record type is currently hard-coded to 3 in the audited routine, so verify whether other producers allocate records independently).
2. Audit all direct callers of `0x004434B0` and determine whether the event-type-1 producer is ever passed a target owner other than `0x004F3CA8`.
3. Identify the constructor/vptr assignment for the table at `0x004CF0E0` and trace the callback `0x00419800` registration/invocation.
4. Trace writes to owner `+0xC8` and `+0xD8..+0x114` globally, proving the receiver is the instance at `0x004F3CA8`; do not infer from matching offsets.
5. Do not patch runtime event semantics, inject messages, or synthesize registration events until the retail producer and lifecycle are proven.

No runtime source change, probe, build, or test was performed in this follow-up. Existing latest controlled probe remains the 2M-instruction run documented above; it stopped at the instruction budget and proves splash/menu rendering, not gameplay. Preserve all branch constraints: only `runtime/v0-bootstrap`; no `main`; no reset/rebase/force push; no CI before 2027-01-01; every commit message ends `[skip ci]`.

## Critical correction: retail event-type-2 producer found — 2026-12-25

Source: uploaded retail `Recoil.exe`; SHA-256 verified as `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`. Fresh PE32 disassembly and a direct relative-CALL scan of the `.text` section.

### The missing producer is `0x00443310`

The prior handoff left event type 2's origin unresolved and suggested it might be created by an independent record allocator. That was incomplete: the executable contains a sibling queue-enqueue routine at `0x00443310` that explicitly constructs a type-2 record.

Its entry and record initialization are unambiguous:

- Saves ECX as owner/manager in ESI.
- Calls `0x00443140` to retrieve the currently selected slot.
- Allocates a 16-byte record.
- Writes record `+0x00 = 0`, `+0x04 = 2`, `+0x08 = first stack argument`, `+0x0C = second stack argument`.
- Appends the record to the same owner queue state rooted at owner `+0x118), increments owner `+0x144), and invokes the selected object's vtable `+0x14` callback when present.
- Returns the selected object pointer and uses `ret 8`.

This is structurally parallel to `0x00443160` (type 3) and `0x004434B0` (type 1). The type-2 producer is not a theoretical alternative path; it is a dedicated retail routine.

### Direct callers and payloads

A direct relative-CALL scan found 11 call sites to `0x00443310`. Every inspected call site explicitly loads ECX with owner global `0x004F3CA8`, pushes a zero second argument, and pushes the following payload pointer:

| Call site | Payload | Additional observed setup |
|---|---|---|
| `0x0040711C` | `0x004E5CE8` | Direct enqueue |
| `0x00408FFC` | `0x004E5DD0` | Direct enqueue |
| `0x00409B0C` | `0x004E5DE0` | Direct enqueue |
| `0x0040BDAC` | `0x004E5DF0` | Direct enqueue |
| `0x0040D1CC` | `0x004E5E08` | Direct enqueue |
| `0x00415662` | `0x004EDC58` | Stores incoming ECX at `0x004EDC64` first |
| `0x004159BC` | `0x004EDC48` | Direct enqueue |
| `0x0041AD92` | `0x004F32A0` | Stores incoming ECX at `0x004F32A8` first |
| `0x0041C6CC` | `0x004F32C8` | Direct enqueue |
| `0x00435F78` | `0x004F3FB0` | Stores incoming ESI at `0x004F3FC0`; sets `0x004F3FB8=1` |
| `0x00435FBE` | `0x004F3FB0` | Stores incoming ESI at `0x004F3FC4`; conditionally sets `0x004F3FC0=1`; sets `0x004F3FB8=0` |

This establishes the owner identity for these 11 direct call sites: ECX is explicitly set to `0x004F3CA8` at each call. It also proves that the retail binary has multiple type-2 producer paths, including several stateful global payload objects.

### Implication for the boot-probe state

The previous 2M probe showed owner `0x004F3CA8` with `+0xC8=-1), `+0xD0=1), and `+0x144=0). The type-2 consumer branch at `0x00442E3A` was not reached in that probe. We can now state more precisely:

- The retail executable has an explicit type-2 queue producer (`0x00443310`).
- Its known direct callers enqueue type-2 records into the exact owner observed by the probe.
- Those producer call sites were not shown as executed by the existing bounded probe trace.
- Therefore the unresolved question is now producer reachability/lifecycle during the observed startup phase, not whether a type-2 producer exists.
- Do not synthesize one or change queue behavior. Determine which payload producer should execute in the boot path and whether the relevant callback/object initialization has happened.

### Revised next audit

1. Identify the constructors/vtables and field initialization for payload objects at `0x004E5CE8`, `0x004E5DD0`, `0x004E5DE0`, `0x004E5DF0`, `0x004E5E08`, `0x004EDC58`, `0x004EDC48`, `0x004F32A0`, `0x004F32C8), and `0x004F3FB0`.
2. Trace each caller's containing function and lifecycle trigger; distinguish startup registration from later UI/input/state transitions.
3. Trace the type-2 consumer's virtual calls at `0x00442E3A)–`0x00442E95` and match their expected payload vtable methods against those objects.
4. Add a bounded probe trace at `0x00443310` and the 11 call sites only if a fresh controlled probe is needed; log owner, payload, second argument, return address, pending count before/after, and consumer dispatch.
5. Keep all runtime semantics unchanged until the retail lifecycle and expected startup producer are proven.

No runtime source change, build, test, or new probe was performed in this audit. This finding corrects the previous “event type 2 origin unresolved” status. All existing branch rules remain in force: only `runtime/v0-bootstrap`; never touch `main`; no reset/rebase/force push; no CI before 2027-01-01; every commit message ends `[skip ci]`.

## Verified type-2 event producer and corrected caller inventory — 2026-12-25

Source: uploaded `/mnt/data/Recoil.exe`; SHA-256 verified as `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`. Fresh GNU objdump disassembly with Intel syntax.

### Confirmed producer: `0x00443310`

Disassembly of `0x00443310` confirms it is a distinct event-record enqueue routine whose event type is hard-coded to **2**:

- Saves incoming ECX as the owner/manager pointer in ESI.
- Calls `0x00443140` to retrieve the currently selected slot.
- Allocates a 16-byte event record.
- Writes record `+0x00 = 0`, `+0x04 = 2`, `+0x08 = first stack argument`, and `+0x0C = second stack argument`.
- Appends the record to the same queue structure rooted at owner `+0x118), updates queue cursor/storage state, and increments pending count at owner `+0x144`.
- Invokes a virtual method at `[selected_slot_vtable + 0x08]` after the queue insertion path.
- Returns with `ret 8`.

This is the missing type-2 producer corresponding to the consumer's registration branch at `0x00442E3A`. The function body and event-type field are directly confirmed. The consumer still needs to be traced with actual type-2 records to establish the full registration lifecycle.

### All 11 direct callers and their visible arguments

A full disassembly scan found exactly these direct relative-CALL sites to `0x00443310`:

| Call site | Owner setup | First argument | Second argument |
|---|---|---|---|
| `0x0040711C` | ECX = `0x004F3CA8` | `0x004E5CE8` | 0 |
| `0x00408FFC` | ECX = `0x004F3CA8` | `0x004E5DD0` | 0 |
| `0x00409B0C` | ECX = `0x004F3CA8` | `0x004E5DE0` | 0 |
| `0x0040BDAC` | ECX = `0x004F3CA8` | `0x004E5DF0` | 0 |
| `0x0040D1CC` | ECX = `0x004F3CA8` | `0x004E5E08` | 0 |
| `0x00415662` | ECX = `0x004F3CA8` | `0x004EDC58` | 0 |
| `0x004159BC` | ECX = `0x004F3CA8` | `0x004EDC48` | 0 |
| `0x0041AD92` | ECX = `0x004F3CA8` | `0x004F32A0` | 0 |
| `0x0041C6CC` | ECX = `0x004F3CA8` | `0x004F32C8` | 0 |
| `0x00435F78` | ECX = `0x004F3CA8` | `0x004F3FB0` | 0 |
| `0x00435FBE` | ECX = `0x004F3CA8` | `0x004F3FB0` | 0 |

All 11 sites explicitly load ECX with the same owner global `0x004F3CA8` before calling the producer. Thus, unlike the earlier type-1/type-3 producer discussion, the type-2 call-site receiver identity is directly established for every direct caller found by the scan. Each caller passes zero as the second argument.

### Initial caller interpretation (limited to visible code)

- `0x00407110` is a short wrapper that queues payload `0x004E5CE8`, then returns 1.
- `0x00408FF0`, `0x00409B00`, `0x0040BDA0`, and `0x0040D1C0` are similarly small wrappers for payloads `0x004E5DD0`, `0x004E5DE0`, `0x004E5DF0`, and `0x004E5E08`.
- `0x00415650) stores incoming ECX at global `0x004EDC64`, then queues `0x004EDC58`.
- `0x004159B0) queues `0x004EDC48`.
- `0x0041AD80) stores incoming ECX at global `0x004F32A8), then queues `0x004F32A0`.
- `0x0041C6C0) queues `0x004F32C8`.
- `0x00435F50) and `0x00435F80) queue `0x004F3FB0) after different predicates involving helpers `0x00414B90) and `0x00414B60). The former stores the incoming object at `0x004F3FC0) and sets `0x004F3FB8=1); the latter updates `0x004F3FC4) and may set `0x004F3FC0=1), then sets `0x004F3FB8=0).

These are call-site observations only. Payload class identities, constructors, vtables, and the semantic reason each producer is invoked remain to be established. Do not label any of these payloads as a specific screen or mission object based only on address.

### Updated interpretation

The previous uncertainty about whether retail code has a type-2 enqueue producer is resolved: it does. The remaining question is reachability and lifecycle. The latest recorded 2M probe did not hit the type-2 consumer branch, but that probe's trace predates any targeted tracing of these 11 producer call sites. It therefore does not prove these producers are absent in all startup states or that the runtime loses their events.

### Next work

1. Resolve constructors/vtables and initialization paths for payload globals `0x004E5CE8`, `0x004E5DD0`, `0x004E5DE0`, `0x004E5DF0`, `0x004E5E08`, `0x004EDC58`, `0x004EDC48`, `0x004F32A0`, `0x004F32C8`, and `0x004F3FB0`.
2. Trace the call chains leading to each of the 11 producer call sites; distinguish startup callbacks from later interaction/mission lifecycle callbacks.
3. Add bounded, opt-in traces at the 11 producer sites, `0x00443310), and consumer `0x00442E3A). Record caller EIP, owner, payload, queue count before/after, and whether the consumer accepts the payload.
4. Compare the trace with the same controlled retail inputs and instruction budget before increasing the budget.
5. Do not synthesize type-2 records or modify runtime queue semantics until producer reachability and payload validation are understood.

No runtime source, build, test, or new probe was changed or executed during this audit. The existing probe evidence remains the 2M-instruction budget-limited splash/menu run, not gameplay. Repository rules remain unchanged: only `runtime/v0-bootstrap`; never touch `main`; preserve local changes; no reset/rebase/force push; no CI before 2027-01-01; all commit messages end `[skip ci]`.

## Message-pump source audit — 2026-12-25 14:31 IST

Audit target: current branch `runtime/v0-bootstrap`, HEAD `cbf3b82225a8ab615232d93be17dc67096bd0d48`. Read-only inspection of `runtime/src/dispatch.rs`; no source edits, builds, tests, or runtime probes were performed in this audit.

### Confirmed implementation

- `CrtState` owns a FIFO `VecDeque<GuestMessage>`, per-message time/position fields, window-procedure registrations, timer state, and flags controlling synthetic startup/input messages.
- `UserPeekMessageA` and `UserGetMessageA` share one provider implementation. It reads the five Win32 arguments, applies HWND and message-range filtering, and removes the selected record only when PM_REMOVE is requested (or for GetMessage).
- A null MSG pointer returns zero.
- On an empty queue, the implementation can enqueue configured synthetic input/command messages and a timer message. These are runtime opt-in/test paths, not evidence of retail input.
- If no matching record exists, PeekMessage returns zero. This is the expected non-blocking empty-queue result and is consistent with a retail loop polling repeatedly while idle.
- If no matching record exists, GetMessage currently returns a `GuestIo` error rather than blocking until a message arrives or shutdown is requested.
- `DispatchMessageA` reads the guest MSG, resolves the HWND's registered procedure, and issues a guest call sequence. It rejects synthetic procedure addresses.
- `PostQuitMessage` enqueues a WM_QUIT record with HWND zero and marks `quit_posted`.
- `TranslateMessage` currently returns zero unconditionally; it does not implement keyboard-to-character translation.

### Interpretation and limits

The 2M probe recorded repeated PeekMessageA calls at return EIP `0x00442d4b`. The current implementation's empty-queue PeekMessage result is zero, which is normal Win32 polling behavior. Therefore, repeated polling alone is not evidence of a broken message queue and does not justify injecting input or changing PeekMessage semantics.

There are real compatibility gaps worth tracking, but the available probe evidence does not show that they are on the observed startup path:
1. GetMessage's empty-queue error is not Win32 blocking/quit behavior.
2. WM_QUIT needs its special return contract (GetMessage returns zero; PeekMessage reports the quit record) and should be tested independently.
3. TranslateMessage is a stub, so character messages derived from keyboard input are not generated.

Do not conflate these gaps with the type-2 retail registration queue previously audited at owner `0x004F3CA8`; they are separate mechanisms. No evidence in this source-only pass establishes that any of these three gaps caused the splash-state polling or prevented gameplay.

### Next narrow steps

1. Add focused unit tests for PeekMessage filtering/removal, GetMessage/WM_QUIT behavior, and TranslateMessage keyboard cases before changing implementation.
2. Inspect the retail call-site around return EIP `0x00442d4b` and capture the exact MSG pointer, HWND filter, min/max range, flags, EAX return value, and queue length at each bounded sample.
3. In a controlled probe, trace PostMessageA/SendMessageA/InvalidateRect/PeekMessageA/DispatchMessageA and window-procedure entry/return with a strict event cap. Keep the existing 2M instruction budget and identical executable/DLL hashes for the first comparison.
4. Only implement behavior demonstrated to be needed by retail call sites; do not synthesize messages as a substitute for real queue semantics.

No runtime source changes or validation results are claimed. Preserve all branch constraints: only `runtime/v0-bootstrap`; never touch `main`; no reset/rebase/force push; no CI before 2027-01-01; all commit messages end in `[skip ci]`.

## Message-pump test-coverage and contract audit — 2026-12-25 (follow-up)

Follow-up read-only pass against branch HEAD `627465e99bb4b0dbdcd6589aaf2dcba14b5852cc`, current `runtime/src/dispatch.rs`.

### Existing coverage found

There are already tests around adjacent UI setup and synthetic-message policy:
- `initial_synthetic_messages_target_visible_top_level_menu_window`
- `startup_message_target_waits_for_top_level_instead_of_child_only`
- `startup_messages_are_not_consumed_before_any_window_exists`
- `startup_messages_include_process_and_nonclient_activation_before_focus`
- `recoil_run_message_loop_imports_have_explicit_providers`

These validate startup message seeding and provider registration, but they do not directly exercise the `UserPeekMessageA`, `UserGetMessageA`, `UserTranslateMessage`, or `UserDispatchMessageA` provider branches. The scheduled-command tests also inspect the queue helper directly rather than the Win32 provider contract.

### Concrete contract defects / questions to isolate

1. **WM_QUIT return:** the shared Peek/Get provider currently returns `U32(1)` for every dequeued message, including WM_QUIT (message `0x0012`). Win32 GetMessage must return zero for WM_QUIT. This is a concrete implementation mismatch, although the captured splash probe has not shown that WM_QUIT is posted or consumed.
2. **GetMessage empty queue:** it returns a `GuestIo` error when no matching message is queued. A faithful implementation needs a wait/event model or an explicitly documented headless limitation; simply returning zero would falsely signal WM_QUIT. Do not silently change this until the runtime's scheduling/blocking model is understood.
3. **Filter semantics:** the current shared selection predicate applies the HWND filter and message range uniformly. Add tests for thread messages (HWND zero), HWND filters, and message-range filtering, including the WM_QUIT special case, before changing it.
4. **TranslateMessage:** still returns zero without producing WM_CHAR/WM_SYSCHAR. Test only the supported keydown cases and modifier/scan-code behaviour before implementing.
5. **DispatchMessage:** it resolves a registered HWND procedure and forwards the four MSG fields in a guest call sequence. Add a direct test proving argument order, invalid HWND behaviour, and no accidental host/synthetic procedure invocation.

### Recommended implementation order

- First, add provider-level tests using the existing `GuestCallRegistry`, `GuestCallFrame`, `CrtState`, and `DdrawTestIo` test infrastructure. Test PeekMessage PM_NOREMOVE/PM_REMOVE, filters, and queue preservation.
- Add WM_QUIT tests separately for PeekMessage and GetMessage; encode the documented return values without conflating them with empty-queue blocking.
- Add dispatch argument forwarding tests.
- Keep TranslateMessage as an explicit known gap until a minimal, correct keyboard translation model is specified.
- Do not implement blocking GetMessage by spinning or by inventing events. First inspect the CPU/runtime yield or wait boundary and decide how guest waits should be represented.

No implementation changes, builds, tests, or probes were made in this audit. This is a source/test-coverage review only; no claim is made that the observed retail polling is caused by these gaps. Preserve branch and CI constraints.

## Message-pump blocking boundary audit — 2026-12-25 (follow-up)

Read-only source audit at branch HEAD `02f760c71996524bbc0ecab18df43c67cecda711`. Files inspected: `runtime/src/dispatch.rs`, `runtime/src/main.rs`, and `runtime/src/task.rs`.

### Confirmed implementation details

- `UserPeekMessageA` and `UserGetMessageA` share one provider branch. Both read the guest MSG pointer, HWND filter, message-range bounds, and (for Peek) PM_REMOVE. Peek removes only when bit 0 is set; Get always removes.
- Empty/no-match Peek returns zero, as expected for a non-blocking poll.
- Empty/no-match Get returns a `DispatchError::GuestIo` with a distinct diagnostic for empty queue versus filter mismatch.
- `UserWaitMessage` independently returns a `GuestIo` error: “WaitMessage cannot block: no asynchronous event source in the headless runtime”.
- `UserTranslateMessage` remains an unconditional zero return.
- `UserDispatchMessageA` reads the guest MSG, rejects null/zero HWND or unregistered HWND with zero, resolves the registered guest WndProc, rejects synthetic procedure addresses, and emits a guest call with arguments `[hwnd, message, wparam, lparam]`.
- `UserPostQuitMessage` sets `quit_posted` and enqueues a normal queue record with HWND 0, message `0x0012`, wParam=exit code, lParam=0.
- The current Peek/Get provider returns 1 for every selected record, including a WM_QUIT record. This is a concrete GetMessage contract mismatch: GetMessage returns zero when it retrieves WM_QUIT. Do not generalize the same return requirement to PeekMessage without checking the exact Win32 contract and expected retail use.

### Blocking-model conclusion

The GetMessage and WaitMessage failures are consistent with an explicit headless-runtime limitation, not necessarily two independent bugs. A correct fix needs a defined wait/event integration point. The inspected `task.rs` is currently focused on 16/32-bit task-state and switch-effect structures; it does not expose an obvious USER32 message-wait queue or wakeup contract. The small `main.rs` entrypoint inspected here likewise does not establish an asynchronous host event source. This is not proof that no suitable integration point exists elsewhere in the runtime, so inspect the CPU execution loop, task scheduler and host event plumbing before designing one.

### Safe next sequence

1. Add isolated provider tests for Peek remove/no-remove, HWND/range filters, queue order, and MSG field writes.
2. Add a specific GetMessage + WM_QUIT regression test asserting return zero and correct MSG contents. Keep empty-queue GetMessage as an explicit expected error until blocking is designed.
3. Add DispatchMessage tests for exact guest-call argument order and invalid/unregistered HWND behaviour.
4. Audit CPU stepping/task scheduling and any host event ingress before changing GetMessage/WaitMessage. A guest wait should suspend/yield and be woken by an actual event source; never busy-spin, fabricate WM_QUIT, or synthesize user input as a compatibility shortcut.
5. Keep TranslateMessage separate: specify required WM_KEYDOWN/WM_SYSKEYDOWN → WM_CHAR/WM_SYSCHAR behaviour and test scan-code/repeat/modifier semantics before implementation.

No source changes, builds, tests, probes, or CI runs were performed. This follow-up only narrows the implementation contract and identifies the missing scheduler/event design dependency. Existing boot evidence remains the budget-limited splash/menu framebuffer, not interactive gameplay. Preserve all existing branch rules.

## Correction: guest message wait is a deliberate run-loop stop boundary — 2026-12-25

Read-only audit at branch HEAD `7be8f5235ec0813dbb550d36c285d11b7d57639d`. Inspected the CPU's `run_with_dispatch_until` loop in `runtime/src/cpu.rs` (around line 11235 onward), plus the provider implementation in `runtime/src/dispatch.rs`.

### Important correction to the previous interpretation

The USER32 providers do return `DispatchError::GuestIo` when GetMessage/WaitMessage would block, but the CPU's dispatch run loop explicitly recognizes those exact diagnostic strings and converts them into distinct, normal stop reasons:

- Empty GetMessage queue → `StopReason::MessageQueueEmpty`.
- WaitMessage with no asynchronous event source → `StopReason::WaitMessageIdle`.

The loop returns immediately at that boundary; it does not spin or repeatedly execute the guest while the queue remains empty. For WaitMessage, the optional trace reports pending USER32 messages, timers, windows/menu windows, and selected retail screen-manager state. This is a deliberate headless execution boundary, not an uncaught guest crash.

Consequently, do not describe the current empty-queue behaviour simply as “GetMessage crashes/errors the runtime”. More accurate: the provider signals a non-runnable wait condition through a dispatch error, and the CPU's outer runner translates it into a typed stop reason. The guest is not resumed automatically because there is no host event source/wakeup mechanism connected to this runner.

### Architectural implication

The runtime already has a useful pause boundary. A future interactive host can preserve guest CPU state and resume execution after it queues a real message or signals a real event. The missing work is not to invent a new wait loop; it is to define the host-facing resume/event contract and ensure that the runner can continue from the preserved CPU + mapped guest + CRT state without reinitializing them.

Before implementation, inspect all callers of `run_with_dispatch_until`, the ownership/lifetime of `Cpu`, `MappedImage`, `GuestCallRegistry`, and `CrtState`, and the boot-probe orchestration. Determine whether the current public runner already retains those objects across calls or whether a session wrapper is needed. Do not add a background thread, busy-spin, or synthetic input as a substitute.

### Still-valid provider gaps

- GetMessage's WM_QUIT return remains a concrete mismatch: the shared provider returns 1 for every selected message, including WM_QUIT, instead of returning 0 for WM_QUIT.
- TranslateMessage remains a stub.
- Provider-level tests for Peek remove/no-remove, filtering, WM_QUIT, and DispatchMessage argument order are still missing from the inspected test section.
- The retail splash probe has not established that any of these gaps causes the observed polling/idle state.

No source changes, builds, tests, probes, or CI runs were performed. This section supersedes any wording in earlier handoff notes that characterizes the GetMessage empty-queue path as an unhandled runtime error. Keep all branch/CI constraints unchanged.


## TSS outgoing-save atomicity — verified 2026-12-25

The old `task_state_write_preflights_all_pages_before_mutating_first_page` failure is closed at current branch HEAD `5ec6736cc552395ea5eee7f514b3b76832413fcb`. Both 16-bit and 32-bit TSS save paths collect dynamic field regions and call `write_linear_regions_for_access`, which preflights all translations and backing ranges before committing writes. The supplied full-suite log reports both the 16-bit and 32-bit TSS preflight regression tests passing; total runtime suite is 638 passed / 0 failed. Focused task-switch tests are 19/19. Release build completed with 32 warnings. These are results from the user's supplied logs, not a fresh execution in this environment. Do not keep the TSS atomicity issue on the open-defect list.
