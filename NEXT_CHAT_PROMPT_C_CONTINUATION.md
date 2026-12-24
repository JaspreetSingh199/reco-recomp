# Phase C continuation handoff

Canonical combined audit: [NEXT_CHAT_PROMPT_C_D_CONTINUATION.md](NEXT_CHAT_PROMPT_C_D_CONTINUATION.md)

## Current branch and rules

- Repository: `JaspreetSingh199/reco-recomp`
- Branch: `runtime/v0-bootstrap`
- Never touch `main`; preserve user changes; no reset/rebase/force push.
- Every commit message ends with `[skip ci]`.
- No CI before 2027-01-01.
- Do not run Cargo fmt/test/build, runtime probes, or differential verification until the user authorizes the validation phase.
- Use source-only edits and regressions meanwhile; clearly mark them uncompiled/unverified.

## Phase C status

**Source implementation estimate: 90%. Validation: 0%.** Phase C is not cleared for testing.

Phase C covers typed guest faults, exception delivery/escalation, protected-mode interrupts, task gates, 16/32-bit TSS switching, incoming task state, descriptor validation, privilege stacks, VM86 frames, IRET and triple-fault paths.

## Recent source review

- Confirmed the privilege-transition stack-limit-vs-target-EIP regression already exists; do not duplicate it.
- Reviewed incoming task selector validation against Intel 80386 PRM §7.5 Table 7-1. Current source's fault classes for CS, SS, DS/ES/FS/GS validity, presence and privilege conditions broadly align with the table. No new Phase C code change was justified in this pass.
- Still audit simultaneous-invalid descriptor conditions and staged incoming-task context: LDT/CS/SS/data-selector faults, accessed-bit writes, CR3 load timing, page faults during descriptor reads, EXT/IDT bits, and task-gate vs direct TSS transfers.
- Existing unresolved 16-bit TSS upper-GPR-half value is an emulator policy, not proven deterministic 80386 behaviour.
- Keep checking VM86 entry/return frames, IRET, exception return EIP, and double-/triple-fault transitions.

## Next C tasks

1. Build a collision matrix for incoming LDTR/CS/SS/DS/ES/FS/GS descriptors and assert both fault class/error code and partial incoming-task state.
2. Audit descriptor accessed-bit write failures and exact ordering relative to selector validation.
3. Reconcile task-gate, far task-gate, and direct TSS paths for equivalent invalid targets.
4. Finish VM86/IRET/EXT/error-code/triple-fault review.

See the canonical combined handoff for the detailed history and Intel references.
