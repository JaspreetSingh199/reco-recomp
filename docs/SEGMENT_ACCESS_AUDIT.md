# Segment-Access Failure Audit

Date: 2026-12-24
Repository: `JaspreetSingh199/reco-recomp`
Branch: `runtime/v0-bootstrap`
Current HEAD: `98927012efb6a0ecde302d6a7b6c6ebe0a961aa9`
Evidence archive: `recoil-validation-logs/20261224-181102/` (captured at `9c9a13318e3c132d1b112f7807514809133686f9`; the current HEAD only adds documentation after that runtime source state).

## Scope and method

This is a source-and-log audit of the failing segment-access tests in the 18:11 validation run. No production code, test code, or formatting was changed. No new Cargo build, test, formatting, or boot command was run for this audit. Conclusions about exact runtime strings not echoed by Rust's assertion output are explicitly marked as source-derived and still require the targeted command below to confirm.

The archive reports 529 passed and 108 failed tests; the segment-access cluster is the focused group below, plus adjacent far-return/descriptor observations kept separate from the first test-correction batch.

## Repository state at audit time

- Branch: `runtime/v0-bootstrap`.
- HEAD: `98927012efb6a0ecde302d6a7b6c6ebe0a961aa9`.
- Upstream: `origin/runtime/v0-bootstrap` at the same commit (0 ahead, 0 behind).
- Tracked worktree: clean before this documentation checkpoint.
- Untracked evidence preserved and not staged: `"DATE: 2026-12-24T17:37:13+05:30"`, `"RECOIL VALIDATION RUN"`, `recoil-boot-logs/`, `recoil-validation-logs/`.
- Latest source-touching commits before this audit include `21066fcf4952b6efd2bea4b53ad9fb564e2b90ff` (bounded low memory) and `3dbb5cc7e4e2d148785660916d149b1b5dbd8944` (initial low RAM/stack top).

## Current production contract (source evidence)

- `SegmentCache::check_guest` (`runtime/src/cpu.rs:581-636`) returns a typed `GuestFault`:
  - legacy `SegmentCache::check` (`runtime/src/cpu.rs:556-578`) still returns strings such as `"segment limit violation: ..."`, but production instruction paths use `check_guest`.
  - present-check/privilege/write faults can carry the selector error code; limit and base-overflow checks return `GuestFault::GeneralProtection(0)` for non-stack segments and `GuestFault::StackSegment(0)` for stack accesses (`runtime/src/cpu.rs:617-634`).
- `Cpu::check_segment_access` (`runtime/src/cpu.rs:3848-3864`) calls `check_guest`, records `pending_guest_fault`, and formats `"protected-mode segment access fault: {fault:?}"` via `raise_guest_fault` (`runtime/src/cpu.rs:2989-2996`).
- `Cpu::checked_effective_address` (`runtime/src/cpu.rs:4824-4842`) explicitly supports all six override prefixes (`ES`, `CS`, `SS`, `DS`, `FS`, `GS`), and otherwise selects SS when `rm.default_ss` is true and DS otherwise.
- 16-bit address-size ModRM decoding sets `default_ss` for BP-based forms (`runtime/src/cpu.rs:4709-4728`, including `(rm == 6 && mode != 0)`).
- `read_rm32`/`write_rm32` and byte forms use `checked_effective_address` (`runtime/src/cpu.rs:4844-4902`).
- Stack helpers use `check_stack_access` (`runtime/src/cpu.rs:3866-3873`), including `push16`/`pop16` (`runtime/src/cpu.rs:3962-3983`), `pop32_mapped` (`runtime/src/cpu.rs:3928-3934`), and `pop16_mapped` (`runtime/src/cpu.rs:3945-3951`). All check before mutating memory or ESP.
- `validate_code_offset` (`runtime/src/cpu.rs:3712-3722`) checks the architectural CS limit before committing a control-transfer target. `fetch_instruction_bytes` (`runtime/src/cpu.rs:3744-3766`) also checks every fetched byte against the CS limit.
- `step()` (`runtime/src/cpu.rs:6504-6507`) calls `step_inner`, which attempts guest exception delivery on a pending fault (`runtime/src/cpu.rs:6508-6567`). With the default zero/limit-0 IDTR (`DescriptorTableRegister::default()`, `runtime/src/cpu.rs:785-805`, initialized at `1329-1331`), delivery fails and escalates to `#DF`/triple fault, consumes and clears `pending_guest_fault`, and returns an error string beginning `triple fault while delivering #DF ...`.
- `step_inner_unchecked` (`runtime/src/cpu.rs:6729-6753`) exposes the raw first fault, its typed `pending_guest_fault`, and the pre-delivery state. `Cpu::run` calls `step` (`runtime/src/cpu.rs:10119-10129`), so `run` also takes the delivery path.

For the periodic tests below, the source-derived triple-fault surfaces are:

- Initial `GeneralProtection(0)` fault through `step()`/`run()` at `0x00401000`: `triple fault while delivering #DF at 0x00401000: IDT vector 0x08 exceeds IDTR limit (#GP); prior fault: IDT vector 0x0d exceeds IDTR limit (#GP)`.
- Initial `StackSegment(0)` fault through `step()`/`run()` at `0x00401000`: the same prefix with `prior fault: IDT vector 0x0c exceeds IDTR limit (#GP)`.
- Direct helper call (`push16`/`pop16`) or `step_inner_unchecked`: `protected-mode segment access fault: GeneralProtection(0)` or `protected-mode segment access fault: StackSegment(0)`.

The 18:11 log confirms the assertion failures; for the primary tests whose assertion calls `error.contains(...)` without formatting `error`, the exact returned string is not echoed. Other tests in the same log do print the same triple-fault format (for example, `triple fault while delivering #DF at 0x00401000: IDT vector 0x08 exceeds IDTR limit (#GP); prior fault: IDT vector 0x0d exceeds IDTR limit (#GP)`), which corroborates the source-derived wording above.

## Classification summary

Classification key:
- **A**: stale error-string/error-surface assertion (usually the old legacy `segment limit violation` text).
- **B**: outdated unsupported-feature expectation.
- **C**: genuine CPU bug confirmed by source/log.
- **D**: wrong `step()`/`run()` versus `step_inner_unchecked()` boundary for inspecting a first fault.
- **E**: other fixture/setup problem or secondary assertion defect.

| Test | Primary class | Secondary notes |
| --- | --- | --- |
| `modrm_memory_reads_and_writes_use_segment_cache_limits` | A | D recommended when inspecting `pending_guest_fault` |
| `push_and_pop16_obey_ss_segment_limit` | A | E in the second (`pop16`) assertion, currently masked by the first panic |
| `unsupported_segment_override_is_not_silently_ignored` | B | obsolete premise; ES override is implemented |
| `popad_and_ret_imm_use_segment_checked_stack_reads` | A | D recommended; state assertions are absent |
| `ret_imm16_validates_return_ip_before_applying_immediate_stack_adjustment` | E | A/D also follow once the RET is actually executed |
| `ret16_target_uses_cs_cache_limit_and_base` | E | CS limit 0x100 faults instruction fetch before RET; A also stale |
| `segment_override_selects_es_cache_for_modrm_access` | A | D recommended |
| `ebp_based_modrm_defaults_to_ss_segment` | A | D recommended |
| `address_size_override_decodes_16_bit_bx_si_and_bp_forms` | A | D recommended |
| Adjacent: `far_return_rejects_non_code_selector` | A | D; error string comes from `execute_far_return`, not `validate_segment_load` |

No confirmed category **C** CPU bug in the primary segment-access group.

## Per-test audit

### 1. `modrm_memory_reads_and_writes_use_segment_cache_limits`

- Test location: `runtime/src/cpu.rs:14704-14717`.
- Log failure: line `14715`, `assertion failed: error.contains("segment limit violation")`.
- Expected by test: DS segment-limit violation on the first `mov eax,[eax]`; EIP remains `0x00401000`.
- Actual: `run` -> `step` catches the typed fault and attempts delivery through the default invalid IDT, returning the triple-fault `Err` described above. The assertion still expects the legacy literal string.
- Exact guest fault (source-derived): `GuestFault::GeneralProtection(0)` from `SegmentCache::check_guest` limit check for DS (`stack=false`).
- State preservation: the limit check occurs before memory read/write; EIP remains `0x00401000`, EAX remains `0x7fff_ee00`, ECX remains `0x1234_5678`, and memory is unchanged. After `step`/`run` returns Err, `pending_guest_fault` is `None` because `step_inner` consumed it during fault delivery; with `step_inner_unchecked` it is `Some(GeneralProtection(0))`.
- Source evidence: `checked_effective_address` DS branch (`4824-4842`), `read_rm32` (`4844-4856`), `check_guest` (`617-634`), `step_inner` (`6508-6567`).
- Confirmed vs suspected: log confirms stale-literal assertion; fault code and state path are confirmed from source. The test name mentions writes, but this body fails on the first read before the second `mov [eax],ecx` is reached.
- Smallest safe correction: call `step_inner_unchecked(&mut mapped, None)`, assert `pending_guest_fault == Some(GuestFault::GeneralProtection(0))`, assert the raw typed error contains `GeneralProtection(0)`, keep `eip == 0x00401000`, and optionally add a separate write-path CPU fixture if write coverage is desired. Do not reintroduce the legacy string into production.

### 2. `push_and_pop16_obey_ss_segment_limit`

- Test location: `runtime/src/cpu.rs:14859-14869`.
- Log failure: line `14866`, `assertion failed: error.contains("segment limit violation")`.
- Expected by test: `push16(0x1234)` with SS limit `0x100` and ESP `0x7fff_f000` fails; then `pop16()` after setting ESP to `0x80` fails.
- Actual: `push16` returns the typed raw error `protected-mode segment access fault: StackSegment(0)` (source-derived), so line 14866 fails first. The second assertion is never reached in this log. From source, with ESP `0x80`, SS base 0, SS D/B=1, SS limit `0x100`, and the bounded low-memory region covering `0x00000000..0x0001ffff`, `pop16()` checks offset `0x80`, width 2 (last offset `0x81`), passes the limit check, reads two bytes from mapped low memory, and returns `Ok` while adjusting ESP to `0x82`. This is a latent second failure masked by the first panic.
- Exact guest fault (source-derived): push path `GuestFault::StackSegment(0)`; current pop fixture produces no fault.
- State preservation: `push16` computes `new_esp`, checks `check_stack_access` before writing memory or assigning ESP, so on fault ESP remains `0x7fff_f000`, memory is unchanged, and `pending_guest_fault == Some(StackSegment(0))` (direct helper does not run `step_inner` delivery/cleanup). A corrected pop fixture that crosses `offset + width - 1 > 0x100` will likewise leave ESP and memory unchanged and set `StackSegment(0)`.
- Source evidence: `push16`/`pop16` (`3962-3983`), `check_stack_access` (`3866-3873`), `check_guest` stack limit branch (`628-630`), bounded low memory (`LOW_MEMORY_SIZE = 0x2_0000`, `24-25`; `GuestMemory` low region).
- Confirmed vs suspected: first failure confirmed by log and source; second failure is confirmed by source logic but masked in the log.
- Smallest safe correction: assert the typed `StackSegment(0)` fault for `push16` (and optionally switch to executing PUSH16 via `step_inner_unchecked`); for the pop subcase use a fresh CPU or clear pending state and set ESP so the 2-byte read crosses the limit (for example ESP `0x100` with limit `0x100`, or `0x1000`), then assert `pop16` returns Err, leaves ESP unchanged, and sets `pending_guest_fault == Some(StackSegment(0))`.

### 3. `unsupported_segment_override_is_not_silently_ignored`

- Test location: `runtime/src/cpu.rs:15244-15250`.
- Log failure: line `15248`, `called Result::unwrap_err() on an Ok value: None`.
- Expected by test: ES override prefix `0x26` is unsupported and `step` errors mentioning `segment override`.
- Actual: `step` decodes the ES override and successfully executes `mov eax,[eax]` from low-memory address 0, returning `Ok(None)`. EIP advances past the 3-byte instruction (`0x00401000` -> `0x00401003`), EAX remains 0, and there is no pending guest fault.
- Exact guest fault: none (`pending_guest_fault` is `None`; no fault occurs).
- State preservation: not applicable because execution succeeds; no register/segment fault is raised.
- Source evidence: prefix decode `0x26 -> active_segment_override = Some(0)` (`6804-6817`); `checked_effective_address` ES branch (`4831-4837`); existing positive ES test `segment_override_selects_es_cache_for_modrm_access` (`15332-15341`).
- Confirmed vs suspected: confirmed by both log and source; this is an obsolete test, not an implementation gap.
- Smallest safe correction: replace/remove the stale test and use a positive ES-override selection test that gives ES and DS different limits/bases (for example ES readable while DS limit would fault, or vice versa) and asserts the selected segment's result or exact `GuestFault`. Avoid duplicating the existing ES-fault test without adding positive selection coverage.

### 4. `popad_and_ret_imm_use_segment_checked_stack_reads`

- Test location: `runtime/src/cpu.rs:15252-15267`.
- Log failure: line `15259`, `assertion failed: error.contains("segment limit violation")`.
- Expected by test: POPAD (`0x61`) and RET imm16 (`0xc2 0x04 0x00`) read the stack through SS limit checking and fail under SS limit `0x100` with ESP `0x7fff_f000`.
- Actual: both subcases fault on the first stack read (`pop32_mapped`) because offset `0x7fff_f000` + 3 exceeds SS limit `0x100`. Through `step()` with the default invalid IDT, the returned error is the source-derived triple-fault `Err` with prior fault `IDT vector 0x0c exceeds IDTR limit (#GP)`; it does not contain the legacy literal.
- Exact guest fault (source-derived): `GuestFault::StackSegment(0)` in both subcases.
- State preservation: first POPAD fails on its first `pop32_mapped` before any register update or ESP adjustment; EIP remains `0x00401000`, ESP remains `0x7fff_f000`, all registers and stack memory are unchanged. RET imm16 likewise fails before the return-IP read completes, leaving EIP and ESP unchanged. As with other `step()` tests, `pending_guest_fault` is `None` after triple-fault cleanup; under `step_inner_unchecked` it is `Some(StackSegment(0))`.
- Source evidence: POPAD dispatch (`6997-7020` in the `0x61` arm), RET imm16 handler (`9060-9107`), `pop32_mapped` (`3928-3934`), `check_stack_access` (`3866-3873`), `check_guest` limit branch (`628-630`).
- Confirmed vs suspected: log confirms stale assertion; exact fault path and state preservation are confirmed from source.
- Smallest safe correction: use `step_inner_unchecked` for both subcases, assert `Some(StackSegment(0))` and the typed raw error contains `StackSegment(0)`, and assert EIP/ESP (and for POPAD registers/memory) are unchanged. If keeping `step`, assert the configured delivery/triple-fault contract instead of the old segment string.

### 5. `ret_imm16_validates_return_ip_before_applying_immediate_stack_adjustment`

- Test location: `runtime/src/cpu.rs:15269-15286`.
- Log failure: line `15279`, `called Result::unwrap_err() on an Ok value: None`.
- Expected by test: execute 16-bit RET imm16 at the mapped entrypoint; pop the return IP (`0x0200`), then fail CS limit validation (`effective_limit = 0x100`) before adding immediate `4` to ESP; expect old `segment limit violation` text and ESP `original_esp + 2`, EIP unchanged at `0`.
- Actual: the test sets `cpu.state.eip = 0` without changing CS base or mapping code at linear 0. `Cpu::new` initializes CS descriptor base 0 and bounded low memory maps linear `0..0x1ffff` with zero bytes; consequently `step()` fetches zeros (`0x00 0x00`) from low memory instead of the mapped `66 c2 04 00` at `0x00401000`. The log confirms `step()` returned `Ok(None)`; source-derived side effect is execution of a zero-byte opcode at linear 0 with EIP advancing to 2, so `unwrap_err()` panics before any RET/limit path runs.
- Exact guest fault: none in the current test as executed (`pending_guest_fault` is `None`). For the intended RET path (source-derived), `validate_code_offset` raises `GuestFault::GeneralProtection(0)` from the CS limit check.
- State preservation (intended corrected fixture): `pop16_mapped` adjusts ESP by +2 before `validate_code_offset` runs; the RET imm16 handler (`9060-9068`) returns on validation failure before `adjust_esp(pop_bytes)` or `state.eip = return_ip`. Therefore ESP should be `original_esp + 2` and EIP should remain the instruction start; with `step_inner_unchecked`, pending is `Some(GeneralProtection(0))`.
- Source evidence: test setup `15270-15278`; `CpuState::at_entrypoint` EIP assignment (`97-110`); `Cpu::new` default CS/base and IDTR (`1325-1349`); low-memory mapping (`136-195`, `LOW_MEMORY_BASE=0`, `LOW_MEMORY_SIZE=0x2_0000`); RET imm16 path (`9060-9068`); `validate_code_offset` (`3712-3722`); `step_inner` (`6508-6567`).
- Confirmed vs suspected: observed `Ok(None)` is confirmed by log; the zero-byte low-memory execution explanation is source-derived and should be confirmed by the targeted rerun.
- Smallest safe correction: fix the fixture so EIP offsets address the mapped instruction (for example remove `cpu.state.eip = 0` and assert EIP remains `mapped.entrypoint_va`, or set CS descriptor base and `cs_base` to `mapped.entrypoint_va` with EIP `0`), switch to `step_inner_unchecked`, assert pending `GeneralProtection(0)` and raw typed error, preserve `esp == original_esp + 2`, and update the EIP expectation to the chosen offset. Do not treat this as a CPU RET bug.

### 6. `ret16_target_uses_cs_cache_limit_and_base`

- Test location: `runtime/src/cpu.rs:15320-15330`.
- Log failure: line `15329`, `assertion failed: error.contains("segment limit violation")`.
- Expected by test: execute `66 c3` (16-bit near RET) with `cs.descriptor.base = 0x0040_0000` and `effective_limit = 0x100`, returning to offset `0x200` beyond CS limit; expect old segment-limit text.
- Actual: the test leaves `state.eip = mapped.entrypoint_va = 0x00401000`. `fetch_instruction_bytes` checks CS offset `0x00401000` against limit `0x100` before executing the RET, so the instruction never runs. The initial fetch faults with `GeneralProtection(0)`; through `step()` with default invalid IDT this becomes the source-derived triple-fault error and fails the literal assertion. The test also sets only `cs.descriptor.base`, not the cached `cs_base`, and never exercises the intended popped target `0x200`.
- Exact guest fault (source-derived): `GuestFault::GeneralProtection(0)` from `check_guest` CS limit branch during instruction fetch. (If the fixture is fixed to execute RET16, the intended target validation also raises `GeneralProtection(0)`.)
- State preservation (actual): instruction fetch fails before any instruction side effect; EIP remains `0x00401000`, ESP remains `0x7fff_e000`, memory unchanged, pending cleared to `None` after `step()` triple-fault handling. For the intended corrected RET16 path, `pop16_mapped` commits ESP +2 before `validate_code_offset`; on validation failure EIP remains the instruction start and ESP is `0x7fff_e002`.
- Source evidence: `fetch_instruction_bytes` (`3744-3766`) and `check_segment_access`/`check_guest` (`3848-3864`, `617-634`); 16-bit RET path `0xc3` (`9015-9022`); `pop16_mapped` (`3945-3951`); `validate_code_offset` (`3712-3722`); CpuState EIP default (`104-110`).
- Confirmed vs suspected: log confirms stale assertion; pre-RET instruction-fetch fault and missing base/EIP setup are confirmed by source. Exact triple-fault text is source-derived.
- Smallest safe correction: place the instruction inside the declared CS limit before testing the popped target (for example set CS descriptor base and `cs_base` to `mapped.entrypoint_va` and `state.eip = 0`, or move the fixture code to the intended CS offset), switch to `step_inner_unchecked`, assert pending `GeneralProtection(0)` and raw typed error, assert EIP is unchanged and ESP advanced by the 16-bit pop, and keep CS cache/base unchanged after the fault.

### 7. `segment_override_selects_es_cache_for_modrm_access`

- Test location: `runtime/src/cpu.rs:15332-15341`.
- Log failure: line `15340`, `assertion failed: error.contains("segment limit violation")`.
- Expected by test: ES override prefix selects ES cache; with ES limit `0x10`, DS limit `0xffff`, and EAX `0x20`, read should fail due to ES limit.
- Actual: `checked_effective_address` selects ES (`Some(0)`), width 4 at offset `0x20` exceeds limit `0x10`, and raises `GeneralProtection(0)`. Through `step()` with default invalid IDT it returns the source-derived triple-fault `Err` mentioning IDT vectors and `#GP`, not the legacy literal.
- Exact guest fault: `GuestFault::GeneralProtection(0)` (source-derived from `check_guest` non-stack limit branch).
- State preservation: fault occurs before memory read/register write; EIP stays `0x00401000`, EAX stays `0x20`, ES/DS caches remain unchanged. Pending is `Some(GeneralProtection(0))` under `step_inner_unchecked`, `None` after `step()` triple-fault cleanup.
- Source evidence: prefix decode (`6804-6817`), override selection (`4831-4837`), `read_rm32` (`4844-4856`), `check_guest` (`617-634`).
- Confirmed vs suspected: log confirms stale assertion; production ES-selection behavior is confirmed by source (and this test proves the positive path once updated).
- Smallest safe correction: use `step_inner_unchecked`, assert `Some(GeneralProtection(0))`, assert raw typed error, and assert EIP/EAX/segment caches preserved.

### 8. `ebp_based_modrm_defaults_to_ss_segment`

- Test location: `runtime/src/cpu.rs:15343-15352`.
- Log failure: line `15351`, `assertion failed: error.contains("segment limit violation")`.
- Expected by test: EBP-based ModR/M defaults to SS; with SS limit `0x10`, DS limit `0xffff`, EBP `0x20`, read should fail due to SS limit.
- Actual: ModR/M decoder sets `default_ss = true` for rm=5 (`EBP`/`EBP+disp8` path); `checked_effective_address` selects SS with stack=true; offset `0x20`, width 4 exceeds limit `0x10`, raising `StackSegment(0)`. Through `step()` with default invalid IDT, returns source-derived triple-fault `Err` with prior fault `IDT vector 0x0c exceeds IDTR limit (#GP)`.
- Exact guest fault: `GuestFault::StackSegment(0)`.
- State preservation: no memory operand read/write or register mutation occurs; EIP stays `0x00401000`, EBP stays `0x20`, EAX stays 0, segment caches unchanged. Pending is `Some(StackSegment(0))` under `step_inner_unchecked`, `None` after `step()` triple-fault cleanup.
- Source evidence: ModR/M default SS (`4748-4755` and `4784` for 32-bit rm 4/5), override selection (`4838`), `read_rm32` (`4844-4856`), `check_guest` stack branch (`628-630`).
- Confirmed vs suspected: log confirms stale assertion; SS-selection and state path confirmed from source.
- Smallest safe correction: use `step_inner_unchecked`, assert `Some(StackSegment(0))`, assert raw typed error, and assert EIP/EBP/EAX/segment caches preserved.

### 9. `address_size_override_decodes_16_bit_bx_si_and_bp_forms`

- Test location: `runtime/src/cpu.rs:15354-15371`.
- Log failure: line `15370`, `assertion failed: error.contains("segment limit violation")`.
- Expected by test: first half `67 8b 00` (`mov eax,[bx+si]`) reads DS at offset `0x120` and succeeds (`eax = 0x12345678`); second half `67 8b 46 00` (`mov eax,[bp+0]`) defaults to SS and fails when SS limit is `0x100` and BP is `0x120`.
- Actual: first half passes (it is before the panic at line 15370). Second half: 16-bit ModR/M mode=1/rm=6 selects BP-relative form and `default_ss = true`; `checked_effective_address` selects SS with stack=true; offset `0x120`, width 4 exceeds limit `0x100`, raising `StackSegment(0)`. Through `step()` with default invalid IDT, returns source-derived triple-fault `Err` with prior fault `IDT vector 0x0c exceeds IDTR limit (#GP)`.
- Exact guest fault: `GuestFault::StackSegment(0)` in second half; first half has no fault.
- State preservation: first half commits EAX and EIP (then test reinitializes CPU/image for second half); second half faults before read/write, leaving EIP `0x00401000`, EAX 0, EBP `0x120`, segment caches unchanged. Pending is `Some(StackSegment(0))` under `step_inner_unchecked`, `None` after `step()` triple-fault cleanup. First-half expected state: EAX `0x12345678`, EIP `0x00401003`.
- Source evidence: 16-bit address decode (`4711-4747`), `default_ss` expression (`4728`), `checked_effective_address` default_ss branch (`4838`), first/second test halves (`15355-15370`), `check_guest` limit branch (`628-630`).
- Confirmed vs suspected: first-half behavior is confirmed by the passing prefix of the test (panic occurs at second-half assertion); second-half fault and stale assertion confirmed by log and source.
- Smallest safe correction: keep first-half success assertions (including explicit EIP), change second half to `step_inner_unchecked`, assert `Some(StackSegment(0))`, assert raw typed error, and assert EIP/EAX/EBP/segment caches preserved.

## Adjacent segment/descriptor failures (not in the first test-correction batch)

The 18:11 log also has related failures that should not be folded into the focused segment-access test batch:

- `far_return_rejects_non_code_selector` (`runtime/src/cpu.rs:15425-15435`): `execute_far_return` now raises typed `GuestFault::GeneralProtection(0x10)` with message `far return target is not an executable code segment (#GP)` (`runtime/src/cpu.rs:3449-3454`), instead of the old `validate_segment_load` literal `CS requires executable code segment` (`runtime/src/cpu.rs:733`). The failure is an A/D stale-error-surface issue: `step()` returns the source-derived triple-fault `Err`, while `step_inner_unchecked` would expose pending `GeneralProtection(0x10)` and state preservation. It is descriptor validation rather than memory-operand segment access.
- `far_return_immediate_fetch_fault_preserves_stack_pointer` (`15696-15715`) and the `far_return_*`/`iret_*`/`lss_nonpresent_*` family: many assertions check `pending_guest_fault == Some(...)` immediately after `cpu.step(...)`; `step_inner` consumes/clears pending on triple-fault delivery, so the log shows `left: None` versus expected typed faults. These are primarily D (`step` versus `step_inner_unchecked` boundary) and descriptor-precedence fixtures, not evidence of a segment-access implementation bug. Audit them separately with the saved vector/GDT/IDT fixtures before changing production behavior.
- `gdt_*_fetch_fault_preserves_existing_segment_cache` and other descriptor-table/page-fault tests are a separate CR2/error-code/fixed-limit cluster; do not mix them into this correction.
- `near_ret_defers_target_page_fault_until_after_return_state_commits` (`runtime/src/cpu.rs:15289-15318`) also fails in the 18:11 log (`runtime/src/cpu.rs:15307`) with a triple-fault error whose prior fault is `IDT vector 0x0e exceeds IDTR limit (#GP)`; its paging/IDT fixture needs a separate audit and is not part of the segment-access correction batch.

## Confirmed findings vs suspected/needs fresh run

Confirmed from the 18:11 log and current source:
- Every primary test in the table except `unsupported_segment_override_is_not_silently_ignored` either asserts the obsolete literal `segment limit violation` or relies on the old error surface; the production path intentionally formats typed faults.
- ES override is implemented and selected in `checked_effective_address`; `unsupported_segment_override_is_not_silently_ignored` is obsolete.
- `step()`/`run()` delivery consumes `pending_guest_fault` and produces a triple-fault error when the default IDT is invalid; tests that need the first fault should use `step_inner_unchecked`.
- `push_and_pop16_obey_ss_segment_limit`'s second `pop16` assertion is inconsistent with the current `esp = 0x80` fixture and bounded low-memory backing (it is masked by the first failure).
- `ret_imm16_validates_return_ip_before_applying_immediate_stack_adjustment` sets EIP to 0, so it does not execute the mapped RET; the log's `Ok(None)` is expected from the zeroed low-memory bytes.
- `ret16_target_uses_cs_cache_limit_and_base` sets CS limit to `0x100` while EIP is still `0x00401000`, so the initial instruction fetch fails before the RET executes.
- No primary test establishes a CPU behavior defect; no production behavior change is warranted for this cluster.

Suspected/source-derived items to confirm with the targeted run after test-only corrections:
- Exact triple-fault error strings for the primary tests (the delivery helper is source-derived; the log confirms the same format in other tests).
- The exact post-`step` `pending_guest_fault` value (source says `None`; `step_inner_unchecked` should yield the typed first fault).
- Whether any intended corrected fixture (especially `ret_imm16` and `ret16_target`) reveals an additional state expectation mismatch (EIP offset/ESP pop delta) beyond the types identified above.

## Smallest safe correction plan (no changes made yet)

Only test corrections are proposed for this cluster; do not alter `runtime/src/cpu.rs` production behavior and do not change `SegmentCache::check_guest` or `step_inner` to restore old strings.

1. Convert the fault-inspection tests (`modrm_memory_reads_and_writes_use_segment_cache_limits`, `popad_and_ret_imm_use_segment_checked_stack_reads`, `segment_override_selects_es_cache_for_modrm_access`, `ebp_based_modrm_defaults_to_ss_segment`, `address_size_override_decodes_16_bit_bx_si_and_bp_forms`) to `step_inner_unchecked` and assert exact `pending_guest_fault`, raw typed error substring, and preserved EIP/registers/stack.
2. For `push_and_pop16_obey_ss_segment_limit`, assert typed `StackSegment(0)` for `push16`, then correct the pop fixture so the 2-byte access actually crosses the `0x100` SS limit (with fresh state) and assert unchanged ESP plus pending `StackSegment(0)`.
3. Replace `unsupported_segment_override_is_not_silently_ignored` with a positive ES-override selection test using differing ES/DS limits or bases; keep `segment_override_selects_es_cache_for_modrm_access` as the ES-limit fault test.
4. Fix the two setup defects: `ret_imm16_validates_return_ip_before_applying_immediate_stack_adjustment` must execute the mapped instruction (correct EIP/CS-base fixture) and assert the intended post-pop ESP delta with pending `GeneralProtection(0)`; `ret16_target_uses_cs_cache_limit_and_base` must place the RET inside the CS limit before testing the popped out-of-limit target, with `step_inner_unchecked` and CS/ESP preservation assertions.
5. Leave the adjacent far-return/IRET/descriptor clusters for a separate audit; do not change their tests in the same batch unless explicitly approved.

## Targeted Cargo command

No Cargo command has been run in this audit. After the test-only corrections are approved, run the focused tests from the repository root (Fish syntax):

```fish
for test_name in modrm_memory_reads_and_writes_use_segment_cache_limits push_and_pop16_obey_ss_segment_limit unsupported_segment_override_is_not_silently_ignored popad_and_ret_imm_use_segment_checked_stack_reads ret_imm16_validates_return_ip_before_applying_immediate_stack_adjustment ret16_target_uses_cs_cache_limit_and_base segment_override_selects_es_cache_for_modrm_access ebp_based_modrm_defaults_to_ss_segment address_size_override_decodes_16_bit_bx_si_and_bp_forms
    cargo test --manifest-path runtime/Cargo.toml --lib "cpu::tests::$test_name" -- --exact
end
```

For a single regression during iteration, for example:

```fish
cargo test --manifest-path runtime/Cargo.toml --lib "cpu::tests::push_and_pop16_obey_ss_segment_limit" -- --exact
```

## Validation performed in this audit

- Source inspection of `runtime/src/cpu.rs`: `SegmentCache::check`/`check_guest`, `check_segment_access`, `check_stack_access`, stack push/pop helpers, `checked_effective_address`, `validate_code_offset`, instruction fetch, decode/dispatch for affected opcodes, `step`, `step_inner`, and `step_inner_unchecked`.
- Inspection of the existing failure archive `recoil-validation-logs/20261224-181102/full-test.log` (529 passed, 108 failed) and current handoff state.
- No fresh Cargo test, build, formatting check, boot probe, or runtime probe was executed. No runtime source or test code was modified. All untracked logs/markers remain untouched.
