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


## 2026-12-24 continuation — far RET immediate fetch ordering

- Re-read the current near/far CALL, JMP, RET and task-switch paths at the current branch HEAD.
- Found that `RETF imm16` (`0xCA`) popped the far return offset and selector, validated the destination, and only then fetched its two-byte immediate stack adjustment. If the immediate instruction bytes crossed the CS limit or faulted during paging, the return frame had already been consumed.
- Corrected the handler to fetch the optional immediate adjustment before any return-frame pops. It applies the adjustment only after the return selector/offset have been resolved and the target offset validated.
- Added `far_return_immediate_fetch_fault_preserves_stack_pointer`: a valid return offset is arranged at the end of the code-segment limit, while the second byte of RETF's immediate lies beyond it. The expected #GP occurs before the stack pointer or return context changes.
- The regression fixture was reviewed against `Cpu::new` and the test `image` layout: EIP/CS base are linear-flat, so the limit and return offset use `mapped.entrypoint_va + 1`, not a small offset. This fixture correction is source-only.
- Commits:
  - `615704e88ece9511bb98314687673818c1e7639a` — fetch RETF immediate before stack pops.
  - `ec755524a2c4e6d7f6ce581f6936b9e852f6092f` — correct the regression's flat-CS offset fixture.
- Both commits are on `runtime/v0-bootstrap`; remote HEAD was verified after each update.
- No Cargo fmt/test/build, runtime probe, differential verification or CI was run. The regression is uncompiled and unexecuted.
- Progress remains Phase A 100% source implementation (validation deferred), Phase B 100% source implementation (validation deferred), Phase C 90% source-only, Phase D 82% source-only, Phase E 0%, Phase F 0%; current validation remains 0%. No phase closure is claimed.

### Next source audit

Continue checking control-transfer ordering with collision fixtures: RETF selector/offset reads and privilege-changing returns, immediate fetch vs stack access, near/far CALL target validation vs stack writes, indirect far pointers, task-switch descriptor paths, and VM86 return boundaries. Preserve the user's deferred-test instruction.
