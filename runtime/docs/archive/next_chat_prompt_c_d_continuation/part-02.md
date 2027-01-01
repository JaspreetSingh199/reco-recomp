### Updated remaining audit priorities

1. Interrupt/trap gate target-EIP versus stack-limit precedence remains the immediate source-level target. Current code checks target CS:EIP before the branch-specific stack-limit checks. Any correction must preserve the rule that destination stack writes/page effects do not become visible before target-IP validation.
2. Resolve 16-bit TSS upper-GPR-half behaviour against primary 80386 documentation or hardware evidence; current 0xffff fill is deterministic emulator policy, not yet proven architectural behaviour.
3. Finish incoming TSS selector validation/error-class ordering and task-gate simultaneous-invalid-condition cases.
4. Reconcile incoming TSS/LDT page-fault context with staged CR3 loading and task-switch ordering.
5. Final pass over exception return EIP, EXT/IDT error-code bits, privilege/VM86 stack frames, and triple-fault handling.

- Phase C remains **not ready for testing**. This was a source/documentation audit only; the implementation and all outstanding regressions remain uncompiled and unverified.


## 2026-12-24 — Independent 80386 audit: incoming TSS presence/BUSY precedence

- Intel 80386 Programmer's Reference Manual §7.5, Table 7-1 orders incoming task descriptor checks as: (1) TSS present, (2) BUSY state, (3) minimum TSS limit. These checks occur before outgoing task state is saved.
- Found a concrete collision-order bug: the shared task-switch preparation checked BUSY/type before P, and the IDT task-gate path also rejected a busy target before checking P. A busy but not-present TSS therefore incorrectly raised #GP instead of the earlier #NP.
- Reordered the recognized incoming TSS checks so not-present wins over BUSY. The shared task-switch path now checks P before reason-specific BUSY/type validation; the IDT task-gate path checks P before rejecting a busy TSS.
- Extended task_switch_busy_and_presence_fault_precedence_matches_transfer_reason with a CALL to a busy, not-present TSS, expecting #NP before any outgoing TSS save. Extended idt_task_gate_to_busy_tss_raises_general_protection to repeat with the target descriptor's P bit cleared and expect #NP(selector), while retaining the present+busy #GP case.
- This is a source-level correction and regression addition only. No Cargo fmt/test/build, runtime probe, differential verification or CI was run. The new/changed regression is uncompiled and unverified.


## 2026-12-24 — Interrupt/trap gate stack-limit versus target-EIP ordering

- Corrected the ordinary 16/32-bit interrupt/trap gate delivery path so SS:ESP frame-range validation occurs before target CS:EIP limit validation, matching the 80386 INT/INTO operation ordering.
- Added `check_stack_frame_limits`, which computes the post-push stack pointer and checks the complete SS segment range (including 16-bit wrap) without performing page walks or memory writes. This preserves the architectural fault precedence while ensuring no destination frame bytes are committed before target EIP validation.
- Applied the check for both same-privilege frames and privilege-transition frames. On privilege transitions, incoming SS descriptor validation still occurs first; the stack range is checked against the candidate SS/ESP, then target EIP, then descriptor accessed-bit updates and actual frame writes.
- The target CS:EIP check is now performed within each stack branch after stack-limit validation. Existing `write_stack_frame` remains responsible for paging preflight and actual writes after both architectural checks pass.
- This source-level refactor has not been compiled or executed. No collision regression was added in this pass because the existing interrupt-gate fixtures need a carefully controlled mapped/unmapped stack and target-limit setup; add same-privilege and privilege-transition simultaneous-invalid tests before declaring this item closed.
- No Cargo fmt/test/build, runtime probe, differential verification or CI was run.

### Audit status after this correction
- Stack-limit-before-target-EIP ordering: implementation reordered, but **regression coverage and compilation remain outstanding**.
- 16-bit TSS upper-GPR-half value remains unresolved; current `0xffff` fill is not yet claimed as proven 80386 behaviour.
- Continue with task-gate/selector simultaneous-invalid precedence, incoming TSS/LDT fault context and final exception/IRET/VM86/triple-fault review.
- Phase C remains **not ready for testing**.


## 2026-12-24 — Stack/EIP collision regression added

- Added `interrupt_stack_limit_fault_precedes_invalid_target_eip`: constructs a present 32-bit interrupt gate whose target code limit rejects the target offset and a current SS whose limit rejects the interrupt frame. The expected first fault is #SS(0), and ESP must remain unchanged.
- This directly exercises the same-privilege stack-limit-before-target-EIP ordering corrected above. It is source-only and uncompiled/unexecuted under the deferred-test instruction.
- A privilege-transition collision regression remains outstanding; it needs a controlled TSS ring-0 stack descriptor and candidate SS with a deliberately short limit, alongside an invalid target EIP.
- Phase C remains not ready for testing. No Cargo commands, runtime probes, differential verification or CI were run.

- Follow-up source review captured `mapped.entrypoint_va` into a local before passing `&mut mapped` to the regression call, avoiding an overlapping mutable/immutable borrow at the call site. Still uncompiled.


## 2026-12-24 — Current continuation checkpoint (C/D audit)

- Latest inspected branch head before this documentation update: `2a648d6f3650dca073e1662dc894abba2ef6c2df`.
- This checkpoint is mirrored in both `NEXT_CHAT_PROMPT.md` and `NEXT_CHAT_PROMPT_C_D_CONTINUATION.md`; use the C/D continuation file for the concise execution brief and this file for the chronological record.
- Phase C is **not complete and not ready for testing**. The same-privilege interrupt stack-limit/target-EIP collision correction and regression are present, but the privilege-transition collision regression is still missing. The remaining audit also includes task-gate/selector simultaneous-invalid precedence, 16-bit TSS upper-GPR-half semantics, incoming TSS/LDT fault context, and the final IRET/VM86/triple-fault pass.
- Phase D remains **open**. Existing prefix and full instruction-length work does not close the phase. Outstanding high-risk work includes 16-bit CS:IP wrapping and fetch-fault precedence, systematic flags/undefined-flag and memory-fault partial-commit review, plus the separate 80-bit x87 representation/arithmetic/rounding/exception workstream.
- No new source correction is claimed in this checkpoint. The next source task is to construct and add the privilege-transition stack-limit-versus-invalid-target-EIP regression using a controlled TSS ring-0 stack fixture, then continue the task-gate/selector precedence audit. Do not invent fixture assumptions; inspect the current helpers and source first.
- Validation remains intentionally deferred: no `cargo fmt`, `cargo test`, `cargo build`, runtime probe, differential run or CI. All previously added but unexecuted regressions remain unverified. Do not mark validation complete or raise the historical source-only estimates (C 90%, D 93%) without a fresh audit.
- Preserve all repository guardrails: work only on `runtime/v0-bootstrap`; never touch `main`; preserve user changes; no reset/clean/rebase/force-push; every commit message ends with `[skip ci]`; no CI before 2027-01-01.


## 2026-12-24 continuation — privilege-transition stack/EIP collision regression

- Added `privilege_transition_stack_limit_fault_precedes_invalid_target_eip` to `runtime/src/cpu.rs`.
- The fixture starts at CPL3, configures a present 32-bit interrupt gate targeting ring-0 CS offset 1 while that CS has limit 0, and supplies a TSS ESP0/SS0 pair whose candidate ring-0 stack segment has limit 7. The 20-byte privilege-transition frame cannot fit, so the expected first fault is `#SS(0x10)`, before the invalid target EIP can raise #GP.
- The test asserts that the old CS, SS, EIP and ESP remain unchanged. It is a source-level regression only and has not been compiled or executed.
- This closes the missing *test case* for privilege-transition stack-limit ordering, but does not close Phase C: fixture correctness and implementation still need compilation/test review, and the remaining task-gate, TSS/LDT, VM86 and final exception audits remain open.
- No Cargo formatting/tests/build, runtime probe, differential verification or CI was run. Keep C/D source estimates unchanged and validation deferred.


## 2026-12-24 continuation — follow-up task-switch and 16-bit fetch audit

- Re-read the current task-gate path, `prepare_task_switch`, incoming task selector validation, the 16/32-bit TSS decoders, and the instruction fetch/decode path on the current branch.
- The task-gate path currently checks IDT task-gate DPL (for software INT), gate presence, null selector, GDT-vs-LDT selector, descriptor type/presence, BUSY state, then delegates to shared task-switch preparation. The shared preparation checks TSS presence before BUSY and minimum limit. No new correction was made in this pass because the source inspection alone did not establish a further wrong precedence rule.
- Incoming task segment loading is deliberately staged: LDTR is validated/installed first; VM86 selectors are materialized as real-mode caches; protected-mode CS is validated/installed before SS, then DS/ES/FS/GS. Faults after task-switch metadata commit therefore retain the incoming-task context and partial state. This still needs independent manual-order review and fault-injection coverage; source structure is not proof of correctness.
- Phase D audit reconfirmed that the decoder enforces the 15-byte length through fetch helpers, but the 16-bit code-segment IP wrap boundary remains an explicit open item. The decoder uses a 32-bit cursor and multiple checked increments; do not assume 16-bit IP wrap is correct merely because operand-size overrides and 16-bit stack wrapping are covered elsewhere. A focused fetch/decode/commit regression and correction are still needed.
- No source correction or test was added in this pass: no sufficiently grounded architectural fix was established without a controlled fixture and a complete review of all cursor/commit paths.
- **Progress (source implementation only): Phase C 90%, Phase D 93%.** These remain the last defensible estimates; this pass did not justify an increase. **Validation 0% for the deferred current changes**: no Cargo fmt/test/build, runtime probe, differential verification or CI. These percentages are not gameplay readiness.
- Next tasks: (1) prove or correct 16-bit CS:IP wrap across instruction fetch, prefix/ModR/M/immediate decode and final EIP commit; (2) add collision/fault-injection tests for incoming LDT/CS/SS and task-gate descriptor ordering; (3) continue VM86/IRET/triple-fault and D flag/partial-commit audits.


## 2026-12-24 continuation — 16-bit instruction-offset wrapping

- Corrected the shared instruction-offset advancement path for 16-bit CS segments. Instruction cursor advancement now wraps at 16 bits independently of operand size; 32-bit CS retains checked 32-bit advancement.
- Updated ModR/M decoding and the instruction decoder's instruction-address calculations to use the shared code-offset helper. Relative near-target calculation now respects 16-bit CS wrapping even when a 0x66 operand-size override selects a 32-bit displacement.
- Instruction fetch length accounting now uses modular 16-bit distance in 16-bit CS. Multi-byte fetches read each byte through the wrapped code offset, allowing an immediate or opcode sequence to cross IP=0xffff to IP=0 without treating it as a host-side address overflow.
- Added `sixteen_bit_code_segment_wraps_instruction_fetch_and_immediate_ip`: a 16-bit code segment executes `MOV AX,imm16` beginning at IP=0xffff, fetches the immediate from IP=0 and IP=1, and expects AX=0x1234 and final IP=2.
- This is a broad source-level correction and a new regression, **not validated**. No Cargo fmt/test/build, runtime probe, differential verification or CI was run. Review the generated diff carefully in the next session before testing; the decoder has many instruction-end expressions and this change touched 127 checked-offset expressions.
- Progress estimates remain Phase C 90%, Phase D 93% until the change is reviewed and validated. Validation remains 0% for the deferred test/build phase.


## 2026-12-24 continuation — fetch precedence and ModR/M wrap coverage

- Refined wrapped instruction fetch to preflight every byte's CS segment limit before performing any paging/memory reads. This preserves segment-fault-before-page-fault precedence when a multi-byte instruction field straddles a segment boundary, while still allowing the 16-bit IP wrap.
- Added `sixteen_bit_modrm_decode_wraps_displacement_fetch_at_ip_boundary`: `MOV AX,[BX+disp8]` begins at IP=0xfffe, reads its ModR/M byte at 0xffff and displacement at 0x0000, then completes at IP=1.
- The earlier immediate-wrap regression remains in place. Both regressions are source-only and uncompiled/unexecuted.
- This review found and addressed a subtle ordering risk in the first bytewise-fetch implementation: memory/page reads must not happen before all relevant segment checks complete.
- Progress estimates remain C 90%, D 93%; no validation phase was started. Continue review of 16-bit branch targets with 0x66, maximum instruction length across wrap, and all code-offset end calculations before considering this task closed.


## 2026-12-24 continuation — operand-size override branch wrap

- Added `sixteen_bit_code_segment_wraps_32_bit_near_branch_target`. It executes a 0x66-prefixed near relative branch in a 16-bit CS, fetches the 32-bit displacement across IP=0xffff, and asserts that the final EIP is truncated/wrapped according to the 16-bit code segment to IP=0x0003.
- This specifically guards the distinction between operand size (rel32) and code-segment IP size (16-bit). It remains uncompiled and unexecuted.
- The 16-bit wrap source change now has targeted regressions for immediate fetch, ModR/M/displacement fetch, and 32-bit near-branch displacement/target wrap. Further review remains necessary for maximum-length boundary cases, faults across the wrap, and non-relative control transfers.
- Phase C remains 90%, Phase D remains 93%; validation remains deferred at 0%.


## 2026-12-24 continuation — 16-bit wrap source review checkpoint

- Reviewed the broad decoder edit after adding the three targeted regressions. The shared helper now covers 127 simple instruction-offset calculations plus 7 multiline instruction-end calculations; the remaining checked additions in the decoder are linear/data/selector address calculations, not instruction IP advancement.
- The bytewise fetch helper performs a complete segment-limit preflight for every byte before issuing page/memory reads. This is intended to preserve segment-check precedence while allowing wrapped offsets. It remains a source-level design claim pending tests.
- Targeted source regressions now cover: (a) MOV AX,imm16 beginning at IP=ffff and fetching the immediate at 0000/0001; (b) ModR/M at ffff and displacement at 0000; (c) 0x66-prefixed rel32 displacement crossing the wrap with the target reduced to a 16-bit IP.
- Still outstanding for this change: review the maximum 15-byte instruction boundary across wrap, fetch faults after the wrap, far/indirect control-transfer return addresses, all instruction handlers whose EIP commit is not a direct cursor expression, and interaction with 16-bit code segment limits below 0xffff.
- Progress remains **Phase C 90%, Phase D 93%** (source-only estimates). Validation remains **0%** because no formatting, Cargo tests, build, runtime probe, differential verification or CI has been run. The three new regressions are uncompiled and unexecuted.
- Continue from the current branch head and do not start the deferred validation phase until the user authorizes it.


## 2026-12-24 continuation — 15-byte limit across 16-bit IP wrap

- Added `sixteen_bit_code_segment_accepts_fifteen_byte_instruction_across_ip_wrap`: fourteen prefixes at IP=fff2..ffff followed by NOP at wrapped IP=0000. Expected final IP is 0001.
- Added `sixteen_bit_code_segment_rejects_sixteenth_instruction_byte_after_ip_wrap`: thirteen prefixes, MOV AX,imm16 opcode at IP=ffff, then a two-byte immediate beginning at IP=0000. The 16th byte must raise #UD and preserve the starting EIP.
- These extend the previous three wrap regressions to cover both sides of the architectural 15-byte instruction cap at the 16-bit wrap boundary. Both are source-only and remain uncompiled/unexecuted.
- Phase C remains 90%; Phase D remains 93%; validation remains 0%. The Phase C privilege-transition stack-limit collision regression already exists in the current source (do not duplicate it); continue the selector/descriptor and incoming-task fault-order audit instead.


## 2026-12-24 correction — protected-mode EIP width vs USE16 defaults

- Re-audited the previous "16-bit CS:IP wrapping" change against Intel 80386 rules. **The previous conclusion was wrong for protected mode.** CS.D selects default operand/address sizes; it does not force sequential EIP to wrap at 0xffff. EIP remains 32-bit. The operand-size attribute controls relative near-branch target truncation: rel16 truncates to 16 bits; rel32 retains the 32-bit result.
- Changed `advance_code_offset` and instruction-length distance accounting to use checked 32-bit EIP in protected mode; 16-bit wrap is now limited to VM86, where IP is 16-bit.
- Changed `near_target` to truncate only when the effective operand size is 16-bit, rather than whenever CS.D=0.
- Reworked the five earlier boundary regressions to test protected-mode USE16 code crossing EIP=0xffff contiguously: immediate fetch, ModR/M/displacement fetch, rel32 branch target, exactly-15-byte instruction, and 16th-byte #UD. The rel32 test now expects EIP=0x10003.
- Intel 80386 references: PRM §17.1 (D-bit and 66h operand-size override), §16.4.1 (control-transfer pointer offset width follows operand-size), and JMP/conditional-branch operation pseudocode (EIP truncates only when OperandSize=16).
- This is source-only and **not compiled or tested**. The broad earlier change touched many instruction cursor calculations, so a complete review is still needed to ensure VM86 fetch/length behavior and protected-mode USE16 behavior are consistent across all handlers.
- Progress is revised conservatively: Phase C 90%; Phase D 88% (down from 93% because the previous wrap assumption was incorrect and the correction needs full review); validation 0%.


## 2026-12-24 follow-up — rel16 vs rel32 control-transfer width

- Added `use16_default_operand_size_truncates_rel16_near_target`: a USE16 near rel16 branch crosses the 16-bit numeric boundary and truncates its target to 0x0001.
- Together with `use16_code_segment_uses_operand_size_for_near_branch_target`, this now distinguishes rel16 truncation from a 66h-prefixed rel32 target that remains 0x10003.
- The five prior protected-mode USE16 boundary tests now fetch contiguous bytes across EIP=0xffff rather than wrapping. VM86 retains 16-bit IP wrapping through the dedicated VM flag check.
- Still source-only, uncompiled and unexecuted. Phase C remains 90%; Phase D 88%; validation 0%.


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


