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

**Source implementation estimate: 88%. Validation: 0%.** Phase D is not cleared for testing.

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
