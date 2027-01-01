## Full runtime suite regression checkpoint — 2026-12-24

User pulled branch through `ea68c9f1eccf994917ac24a295beb491788b1eb5`. The corrected focused test
`cpu::tests::current_task_save_writes_architectural_state_and_preserves_reserved_bytes`
passes (1 passed, 0 failed). The full command
`cargo test --manifest-path runtime/Cargo.toml` compiled successfully and ran
638 tests, with **581 passed, 57 failed, 0 ignored**. The compiler emitted 23
warnings and no errors. No CI was triggered.

The 57 failures are broad, not confined to task switching: instruction decode/
execution and operand-size behavior, stack and guest-memory bounds, descriptor
and segment loading, exception/IDT delivery, paging, VM86, x87, port I/O, and
task-switch/TSS behavior. Several panic messages show fixture/backing-range or
fault-precedence mismatches; the output alone does not establish one common
root cause. Do not bulk-edit expected values or classify these as harmless
without isolating each cluster.

Important task-state-specific finding: two tests named
`outgoing_16_bit_tss_partial_save_fault_keeps_earlier_field` and
`outgoing_tss_partial_save_fault_keeps_earlier_dynamic_fields_only` fail
because they expect earlier TSS fields to remain written when a later field
faults, whereas the new implementation preflights all dynamic regions before
committing any writes. This is a real semantic conflict between the newly
chosen transaction-wide preflight contract and the tests' prior partial-save
contract. Intel documentation cited in the earlier notes does not establish
transaction-wide rollback as a hardware guarantee. Do not simply rewrite these
tests or revert the implementation yet; resolve the intended architectural/
runtime contract with source inspection and, if possible, differential evidence.

The focused 32-bit and 16-bit all-pages-preflight tests pass in this full run,
as does the corrected CR3-preservation test. That proves those individual
assertions execute successfully, not that all task-switch semantics are correct.

Next diagnostic: run the entire suite serially to determine whether the broad
failure set is affected by test concurrency/shared state:

```fish
cargo test --manifest-path runtime/Cargo.toml -- --test-threads=1
```

Compare the serial result by test name, not just pass count. If the same failures
remain, cluster the 57 by first failing invariant and investigate representative
tests. Prioritize the two outgoing partial-save tests as a contract decision,
then incoming/outgoing TSS fault ordering and the unrelated CPU/fixture clusters.
Do not run the retail boot probe while the suite is this far from green. Preserve
the 23-warning inventory; no blanket warning suppression or whole-repo rustfmt
run. The branch remains `runtime/v0-bootstrap`; never touch `main`, do not
force-push, and retain `[skip ci]` on commits.


## Serial full-suite confirmation and far-pointer fixture repair — 2026-12-25

User pulled through `f4b79a3` and ran the full runtime suite serially:

```fish
cargo test --manifest-path runtime/Cargo.toml -- --test-threads=1
```

Result is unchanged: **581 passed, 57 failed, 638 total**. The same 57 test names fail as in the parallel run. This rules out test-thread concurrency as the explanation for this failure set. The build still emits 23 warnings; no compile errors. No CI was triggered.

A source-level audit isolated one concrete test-fixture cluster among the failures: four far-pointer tests were not reading the buffers they initialized.
- `lss_loads_stack_selector_and_enables_interrupt_shadow`, `lss_nonpresent_stack_selector_faults_before_destination_commit`, and `lfs_and_lgs_load_far_data_pointers` encoded absolute addresses around `0x7ffee000`, while their test buffers were written at `0x7fff_ee00` / `0x7fff_ee10`.
- `lfs_and_lgs_load_offset_and_segment_selector` used `[eax]` for both instructions while its two pointer records were placed at `eax+0x20` and `eax+0x28`; its base and second ModRM addressing were inconsistent with those records.

Commit `e633fef950425cea819bb2472122586202fb9cad` corrects those four **test fixtures only**:
- Absolute far-pointer operands now address the actual `0x7fff_ee00` buffers.
- The register-based LFS/LGS fixture points EAX at its first record and encodes the second LGS operand as `[eax+8]`.

This is a source-inspected fixture correction, **not yet locally validated**. Pull the commit and run these exact focused tests before interpreting the broader suite:
```fish
git pull --ff-only origin runtime/v0-bootstrap
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::lss_loads_stack_selector_and_enables_interrupt_shadow" -- --exact
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::lss_nonpresent_stack_selector_faults_before_destination_commit" -- --exact
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::lfs_and_lgs_load_far_data_pointers" -- --exact
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::lfs_and_lgs_load_offset_and_segment_selector" -- --exact
```

Do not assume the remaining failures share this cause. Next cluster candidates must be inspected independently: operand-size/near-control-flow tests, exception delivery and IDT fixtures, descriptor/page-fault precedence, and task-switch sequencing. The two outgoing-TSS partial-save failures remain a separate unresolved contract conflict; do not alter them based only on this run. No release build, formatting check, or retail boot is established.


## Far-pointer fixture validation and raw LSS fault-test correction — 2026-12-25

User validation after the far-pointer fixture commit:
- `lss_loads_stack_selector_and_enables_interrupt_shadow`: **PASS**.
- `lfs_and_lgs_load_far_data_pointers`: **PASS**.
- `lfs_and_lgs_load_offset_and_segment_selector`: **PASS**.
- `lss_nonpresent_stack_selector_faults_before_destination_commit`: failed its pending-fault assertion; actual `pending_guest_fault` was `None`.

Source inspection explains the last result: the test called public `Cpu::step()`. That wrapper catches the raw guest fault, consumes `pending_guest_fault`, and attempts architectural exception delivery. With the fixture's IDT not configured for successful delivery, the wrapper returns a host error after consuming the original fault. The LSS implementation's `load_segment(index=2)` path correctly sets `GuestFault::StackSegment(selector & 0xfffc)` for a non-present SS descriptor.

Commit `973831da60cc2ea16ea7920465782715e3d2b4fc` changes this test to call `step_inner_unchecked()`, matching the test's intent: inspect the raw instruction fault before exception delivery consumes it. It retains assertions that EAX and SS are unchanged. This is a test-harness correction only; no production code changed.

**Validation pending:** pull and rerun the exact LSS non-present test. Then rerun the four far-pointer tests together. The other three are already confirmed passing from the user's output. Compiler warning count remains 23. No CI, format check, release build, or retail boot was run.


## LSS fault-test validation and 16-bit arithmetic fixture audit — 2026-12-25

User pulled through `e1cdd1c` and reran:
`cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::lss_nonpresent_stack_selector_faults_before_destination_commit" -- --exact`
Result: **PASS (1/1)**. Combined with the prior output, all four far-pointer tests are now individually confirmed passing:
- `lss_loads_stack_selector_and_enables_interrupt_shadow`
- `lss_nonpresent_stack_selector_faults_before_destination_commit`
- `lfs_and_lgs_load_far_data_pointers`
- `lfs_and_lgs_load_offset_and_segment_selector`

A new narrow source audit of the historical 581/57 failure log isolated two arithmetic expectation mistakes in 16-bit multiply/divide tests:
- `operand_override_selects_16_bit_two_operand_imul`: AX=0x1000 times CX=3 is 0x3000, not 0x4000.
- `operand_override_selects_16_bit_f7_test_not_neg_mul_and_div`: after NOT AX=0xfffc and NEG AX=4, MUL CX=4 produces 16 (not 12); DIV BX=3 then yields quotient 5 and remainder 1 (not quotient 4/remainder 0).

Commit `dd437ae750231f18438c2577d40e770571dc907d` updates only those three arithmetic expectations. No production code changed. These are hand-calculated fixture/assertion corrections; **focused local validation is pending**. Run:
```fish
git pull --ff-only origin runtime/v0-bootstrap
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::operand_override_selects_16_bit_two_operand_imul" -- --exact
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::operand_override_selects_16_bit_f7_test_not_neg_mul_and_div" -- --exact
```

Do not label the whole operand-size cluster fixed. The historical log has other failures in PUSHF/POPF, register-memory ALU, near CALL/Jcc, divide fault delivery, and code-segment default-size behavior. These need separate source/fixture analysis. The historical 581/57 inventory predates the LSS/far-pointer corrections; no fresh full-suite count exists after those changes. Compiler warnings remain 23 in the latest focused build. No CI, formatting check, release build, or retail boot was run.


## Operand-size follow-up — compare flag fixture correction — 2026-12-25

The user validated both prior arithmetic expectation fixes after pulling d4b86a9:
- operand_override_selects_16_bit_two_operand_imul: PASS (1/1).
- operand_override_selects_16_bit_f7_test_not_neg_mul_and_div: PASS (1/1).

A source-level audit of operand_override_selects_16_bit_register_memory_alu_forms found a separate deterministic test expectation error. The sequence computes AX=5+3=8, then AX=8-2=6, then executes CMP AX,CX with CX=3. The subtraction is 6-3=3, so ZF must be clear; the old test incorrectly asserted ZF set. Commit 850a93a0d5581754904df0a658a4f023c2657c40 changes only that test assertion and adds a short explanation. No production ALU implementation changed.

Other inspected paths:
- 16-bit PUSHF/POPF uses push16_mapped/pop16_mapped; the pop reads 2 bytes and advances ESP by 2. restore_iret_flags preserves EFLAGS[31:16] for 16-bit POPF. The old historical failure is not enough to justify a production change; reproduce it against the current branch.
- Near CALL/RET and near Jcc tests set cs_base=0x00400000 while retaining the initial linear-looking EIP around 0x00401000. The runtime's 16-bit near-target helper truncates to a 16-bit IP. These fixtures likely mix linear VA and CS-relative offset; inspect the fetch/CS setup and validate before editing.

Next local validation after pulling the latest branch: run the register-memory ALU test and the PUSHF/POPF test exactly, then run both near-control-flow tests exactly. Do not call the operand-size cluster fixed based on these focused cases. No production implementation changed, no CI was triggered, and no full-suite result is available after the latest corrections.


## Operand-size validation update — flags and CS-relative control flow — 2026-12-25

User's focused validation on the previous HEAD:
- operand_override_selects_16_bit_register_memory_alu_forms: PASS (1/1).
- operand_override_selects_16_bit_pushf_popf_and_preserves_upper_eflags: FAIL; ESP remained two bytes below original after POPF.
- operand_override_near_call_and_ret_use_cs_relative_ip_words: FAIL; actual EIP 0x1005, old expectation 0x401005.
- operand_override_near_jcc_uses_16_bit_ip_wrap_with_cs_base was not run because the submitted command ended with an accidental `]` (`--exact]` was rejected).

Source audit established both remaining failures were test-fixture errors, not production CPU defects:
1. The POPF test assigned EFLAGS=0x5a5a0000 before POPF. This sets EFLAGS.VM (bit 17), while IOPL remains 0. POPF in VM86 with IOPL != 3 correctly raises #GP before popping, leaving ESP unchanged. The test now uses 0x5a580000, which preserves a distinctive upper-half pattern while keeping VM=0; expected restored flags updated accordingly.
2. The near CALL/RET and Jcc tests had a linear-looking EIP 0x00401000, a flat CS descriptor base, and only the separate legacy cs_base field set to 0x00400000. Instruction fetch uses the CS descriptor base and protected-mode EIP is an offset. Fixtures now set CS descriptor base=0x00400000 and EIP=0x1000, matching bytes mapped at linear 0x00401000. Expected EIPs are offsets 0x1005, 0x1004, and 0x1006 respectively.

Commit 03505447e938a7902cbd6050fa33e07a28473765 changes tests only. No production CPU code changed. Next: pull and run the PUSHF/POPF, near CALL/RET, and near Jcc tests individually. Then decide next operand-size cases based on fresh results. No CI triggered; no full-suite result available.


## Near CALL/RET return-IP assertion correction — 2026-12-25

User pulled through `6c0f1b6` and reran the three focused operand-size control-flow tests:
- `operand_override_selects_16_bit_pushf_popf_and_preserves_upper_eflags`: PASS (1/1).
- `operand_override_near_jcc_uses_16_bit_ip_wrap_with_cs_base`: PASS (1/1).
- `operand_override_near_call_and_ret_use_cs_relative_ip_words`: FAIL at the post-RET EIP assertion. Actual EIP was decimal 4100 (`0x1004`); expected was decimal 4198404 (`0x401004`).

The current source already sets CS descriptor base to `0x00400000` and starts EIP at offset `0x1000`. The CALL target and return address are 16-bit IP offsets. RET restores EIP=`0x1004`; CS base is used for linear instruction fetch and must not be added to the architectural EIP value. The test's final assertion incorrectly expected the linear address.

Commit `e1742f1ae274cbbdf543ed6a39c56a655406ba17` changes only that final CALL/RET test assertion from `0x0040_1004` to `0x0000_1004`. No production CPU code changed. **The corrected CALL/RET test has not yet been run locally.**

Next:
```fish
git pull --ff-only origin runtime/v0-bootstrap
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::operand_override_near_call_and_ret_use_cs_relative_ip_words" -- --exact
```

If it passes, the three-test PUSHF/POPF + near CALL/RET + near Jcc batch is 3/3. The build still reports 23 warnings; they are not implicated in this assertion failure. No full-suite result, formatting check, release build, or boot probe is established by this validation. No CI was triggered.


## Operand-size control-flow batch validation — 2026-12-25

User pulled through `2086d43` and reran:
`cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::operand_override_near_call_and_ret_use_cs_relative_ip_words" -- --exact`
Result: **PASS (1 passed, 0 failed, 637 filtered out)**.

Combined with the two preceding user runs on the same source batch:
- `operand_override_selects_16_bit_pushf_popf_and_preserves_upper_eflags`: PASS.
- `operand_override_near_jcc_uses_16_bit_ip_wrap_with_cs_base`: PASS.
- `operand_override_near_call_and_ret_use_cs_relative_ip_words`: PASS.

This closes this focused control-flow batch at **3/3 passing**. The compiler still emits 23 warnings and no compilation errors. These were test-fixture/assertion corrections only; no production CPU implementation changed in this batch. No fresh full-suite result, formatting check, release build, or retail boot is established. Continue by inspecting the remaining operand-size divide fault/overflow tests and code-segment default-size tests individually; do not extrapolate this 3/3 result to the full operand-size cluster. No CI was triggered.


## 16-bit divide fault harness and moffs address-size correction — 2026-12-25

User's next focused operand-size batch returned:
- `operand_override_selects_signed_word_imul_and_idiv`: PASS (1/1).
- `operand_override_word_divide_by_zero_is_reported_without_host_panic`: FAIL because the test used `cpu.run()`, which attempts architectural exception delivery after #DE; the assertion expected the raw instruction error string. The test now uses `step_inner_unchecked()` to inspect the pre-delivery fault, matching the established LSS raw-fault test pattern. The fixture opcode was also corrected from `F7 F1` (DIV, extension 6) to `F7 F9` (IDIV, extension 7), consistent with its comment.
- `operand_override_word_divide_reports_unsigned_and_signed_quotient_overflow`: FAIL for the same raw-fault-vs-delivery reason; the signed second instruction also incorrectly encoded `F7 F1` and is now `F7 F9`. Assertions now inspect the raw errors through `step_inner_unchecked()`.
- `code_segment_default_size_controls_operand_and_address_overrides`: FAIL with read address `0xa1671000` at EIP `0x00401009`. Source audit found the actual implementation defect: moffs opcodes `A0`–`A3` always fetched a 32-bit offset and advanced by four bytes, ignoring address-size selection. In a 16-bit code segment, the first `A1` therefore consumed the following `67 A1` bytes as part of its offset.

Commit `1da800bce7c922a682ae48118bd97c201e65927d` changes:
1. Production: all four moffs handlers (`A0`–`A3`) now fetch a 16-bit offset and advance two bytes when the effective address size is 16-bit; otherwise they retain the 32-bit offset/four-byte behavior.
2. Tests: divide-by-zero and overflow tests use `step_inner_unchecked()` to assert the raw #DE diagnostic before exception delivery; IDIV cases now encode group extension 7 (`F7 F9`).
3. Existing `code_segment_default_size_controls_operand_and_address_overrides` already exercises 16-bit default moffs and the `67` 32-bit override via `A1`.

**Validation pending:** user must pull and run these four exact tests:
```fish
git pull --ff-only origin runtime/v0-bootstrap
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::operand_override_selects_signed_word_imul_and_idiv" -- --exact
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::operand_override_word_divide_by_zero_is_reported_without_host_panic" -- --exact
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::operand_override_word_divide_reports_unsigned_and_signed_quotient_overflow" -- --exact
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::code_segment_default_size_controls_operand_and_address_overrides" -- --exact
```

Do not call the batch fixed until fresh local output confirms it. This is not a full-suite result. Compiler warning count in the user's previous run was 23. No formatting check, release build, CI, or retail boot was run.


## Operand-size focused validation and overflow-test sequencing correction — 2026-12-25

User pulled through `e82a589` and ran the four requested tests:
- `operand_override_selects_signed_word_imul_and_idiv`: PASS (1/1).
- `operand_override_word_divide_by_zero_is_reported_without_host_panic`: PASS (1/1).
- `operand_override_word_divide_reports_unsigned_and_signed_quotient_overflow`: FAIL (1/1 test failure): the second assertion called `step_inner_unchecked()` while EIP still pointed at the first instruction, `DIV CX`. The first unsigned-overflow fault correctly left EIP unchanged at 0x00401000. The test then changed EDX:EAX to 0x0000:8000 and retried the same unsigned DIV; 32768 fits an unsigned 16-bit quotient, so the step correctly returned `Ok(None)`. It never executed the following `IDIV CX`.
- `code_segment_default_size_controls_operand_and_address_overrides`: PASS (1/1), confirming the 16-bit moffs offset and 32-bit address override behavior in this fixture.

Commit `66b7428d2b2b2e52ee5ef9e5e806670a008aa72a` changes only the overflow test sequencing: after validating unsigned DIV overflow, it sets EIP to 0x00401003 (the second instruction, IDIV CX) before checking signed overflow, and expects EIP to remain there after #DE. No production code changed in this follow-up.

**Next validation:** pull and rerun the exact quotient-overflow test:
```fish
git pull --ff-only origin runtime/v0-bootstrap
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::operand_override_word_divide_reports_unsigned_and_signed_quotient_overflow" -- --exact
```

The other three tests from the batch are confirmed passing. Compiler output still reports 23 warnings. No fresh full-suite result, fmt check, release build, CI, or retail boot is established.


## Divide and address-size focused batch — final local validation — 2026-12-25

User pulled through `7aa24d6` and reran:
`cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::operand_override_word_divide_reports_unsigned_and_signed_quotient_overflow" -- --exact`
Result: **PASS (1 passed, 0 failed, 637 filtered out)**.

This completes the four-test focused batch on source commit `1da800b` plus the test-only sequencing correction `66b7428`:
- `operand_override_selects_signed_word_imul_and_idiv`: PASS.
- `operand_override_word_divide_by_zero_is_reported_without_host_panic`: PASS.
- `operand_override_word_divide_reports_unsigned_and_signed_quotient_overflow`: PASS.
- `code_segment_default_size_controls_operand_and_address_overrides`: PASS.

The batch is **4/4 locally passing**. It validates signed 16-bit IMUL/IDIV, raw divide-by-zero and quotient-overflow fault reporting, and the tested 16-bit default moffs offset plus 32-bit address-size override. The production moffs correction is in `1da800b`; the final overflow test sequencing correction is in `66b7428`. No further production code changed in the latter.

The user output still reports 23 compiler warnings. No fresh full-suite run, `cargo fmt --check`, release build, CI, or retail boot has been performed. Do not extrapolate these four focused tests to complete operand-size correctness or gameplay readiness.

**Next work:** continue the remaining C/D source audit using the historical failure inventory and exact current tests. Prefer the next narrow, independently meaningful cluster; inspect implementation and fixture before changing either. Keep TSS partial-save semantics and other previously unresolved architecture questions open until evidence resolves them.


## Overnight audit follow-up — 2026-12-25

### Fresh user baseline

The user's fresh local run after the focused divide/address-size batch reported:
- **593 passed, 45 failed, 0 ignored / 638 total**.
- cargo fmt --check showed rustfmt-only changes in runtime/src/task.rs; the displayed formatting changes were applied in 9f9ce1a23a5930c0484b156802a9a4448b86b32f.
- 23 compiler warnings remained. No compile errors.

### Work committed after that baseline

All work remained on runtime/v0-bootstrap; no CI was triggered and every commit message ends in [skip ci].

1. **Fixture corrections (test-only):**
   - Corrected GDT selector descriptor linear offsets in first/second dword and accessed-bit fault tests. Selector 0x10 uses GDT base + 0x10; prior fixtures were four/eight bytes off and sometimes wrote the descriptor at the wrong address.
   - Corrected 16-bit shift test's first post-instruction EIP to the actual mapped VA.
   - Corrected SHLD's expected low-word result (shift by four of 0x12345678 with source low nibble zero yields 0x23456780).
   - Corrected indirect CALL's first target expectation to the configured RET target.
   - Used a legal CR4.PSE value instead of reserved bits in the CR0/CR2/CR3/CR4 round-trip fixture.
   - Corrected #DE's IRET restart EIP expectation.
   - Corrected the #NP exception frame to include its error code and corrected the #DF frame to include its error code.
   - Corrected ARPL's real-mode fixture by clearing CR0.PE.
   - Replaced a now-supported FS-prefix/NOP sequence in the unsupported-opcode test with SALC (0xD6).
   - Corrected the unsupported x87 encoding fixture from D9 FF (a valid register-form encoding) to reserved D9 /1 memory form D9 08.
   - Corrected STR's ModR/M extension from /0 to /1.
   - Corrected 16-bit interrupt gate DPL to 3 for a software INT from CPL3.
   - Corrected the port-wrap test to use IN AX,DX with DX=0xffff; the immediate-port form only has an 8-bit port number.
   - Corrected the x87 FUCOMPP TOP expectation: two pushes followed by two pops restore the original TOP and leave depth zero.
   - Corrected the 16-bit TSS privilege-stack limit boundary and stack-limit #SS error-code expectations.
   - Corrected the task-gate 16-bit TSS fixture to execute IRET after task entry.
   - Corrected incoming DS/ES cache assertions for the direct validation helper: it stages and returns caches, so a validation failure leaves the existing caches unchanged.

2. **Incoming TSS read-order fixtures:**
   - The implementation explicitly reads the incoming 32-bit TSS LDTR selector at offset 96 before EFLAGS/EIP/GPRs. Tests that expected an ESI-page fault at offset 64 were inconsistent with this read order.
   - Reworked the direct incoming-TSS fault test to enable paging and assert #PF at TSS+96 before any incoming register mutation.
   - Reworked the task-switch incoming-TSS page-fault test to expect the same LDTR-first fault after metadata commit, with incoming EIP/GPRs still unchanged.
   - Reworked the standalone LDTR-before-EIP fixture to use page tables, so an absent linear page raises #PF rather than an unmapped-backing-memory #TS.
   - The 16-bit mixed-width task-switch fixture now maps the GDT and provides valid outgoing/incoming 16-bit TSS descriptors; the intended missing incoming TSS page is the source of the fault.

3. **Production fixes:**
   - f095961915fe2ce3664386b8df6fff49618205d3: exec_eh_prolog no longer pops a tail-jump caller's return address before validating the complete SEH frame. It reads the inherited return slot without mutating ESP, stages the frame, and commits the frame/EBP/ESP only after validation. Tail-jump EBP/frame placement is corrected.
   - 0e6011e1816c460536d1f8f1dea5a14ea59f5d8b: VM86 instruction fetch preserves the transferred full EIP for byte zero so the CS segment-limit check sees an out-of-range far-transfer target. Only subsequent byte offsets use 16-bit IP wrap. Previously the first-byte fetch truncated EIP=0x10000 to IP=0 and silently fetched from segment offset zero.

4. **TSS outgoing-save contract:**
   - The two tests formerly named outgoing_16_bit_tss_partial_save_fault_keeps_earlier_field and outgoing_tss_partial_save_fault_keeps_earlier_dynamic_fields_only now assert the runtime's all-regions-preflight behavior: if any destination page fails translation/validation, no staged TSS field is committed.
   - This is explicitly a runtime transaction/preflight contract. Intel 80386 documentation does not establish transaction-wide hardware rollback of earlier TSS writes. Do not describe it as an x86 atomicity guarantee.

### Latest checkpoint and required next validation

Latest source-code checkpoint before the handoff documentation updates: 64c9ead4da440528da1967578f64189779f027d2. The branch also contains the subsequent handoff-documentation commits.

The changes above have **not** been validated locally. Ask the user to pull and run:

```fish
git pull --ff-only origin runtime/v0-bootstrap
cargo fmt --manifest-path runtime/Cargo.toml -- --check
cargo test --manifest-path runtime/Cargo.toml
```

Do not start CI. Inspect the new exact output, then continue fixing the remaining failures by distinguishing implementation defects from invalid fixtures. The old 45-failure list is no longer authoritative after these edits. Keep any unresolved task-switch semantic question open unless the fresh evidence settles it. No release build, retail boot, or gameplay milestone is claimed.


## Parser correction after first post-audit pull — 2026-12-25

The user's first local fmt/test attempt exposed two malformed test function declarations in runtime/src/cpu.rs (missing trailing empty parameter lists), at the lines named in the compiler output. Because parsing failed, cargo fmt could not complete and cargo test did not execute. Both declarations were repaired in commit e2c6bf85abf7db21ae246d4f1d24b4e1f4298c30. A full-file declaration scan found no other function declarations with an opening body brace but no parameter list. No local compile/test validation has yet been received for this repair. Pull the new commit and rerun cargo fmt --manifest-path runtime/Cargo.toml -- --check and cargo test --manifest-path runtime/Cargo.toml.

## 2026-12-25 full-suite failure triage and repair batch

The user supplied a fresh local run after the parser correction: crate compiled; 627 passed, 11 failed, 638 total. Rustfmt check showed formatting-only diffs in paging.rs/task.rs. The failures were traced to fixture issues: incorrect benign exception frame EIP; CR3 MOV ModRM selecting ECX instead of EBX; near-RET page tables omitting the actual code PDE/PTE; ring-3 16-bit gate EIP expectation using linear VA rather than CS-relative IP; SHLD/SHRD final EIP expectation; SALC expected opcode 0x64 instead of 0xd6; non-identity fetch writing the page base rather than page offset 0x234; VM86 tests failing to initialize mapped guest code bytes; mixed-width TSS test faulting in the wrong phase and at the wrong TSS offset; and an IDT task-gate fixture sharing a 16-bit code descriptor between incoming and outgoing tasks.

Mixed-width TSS test now checks the incoming-state-load phase after metadata commit, uses base+0xfd5 so the final LDTR word crosses the absent page, and expects CR2=base+43 (the second byte). IDT task-gate test now uses separate selectors 0x08 (32-bit outgoing code) and 0x18 (16-bit incoming code), so NT IRET can restore the outgoing EIP. Follow-up commits: f39ffe3, 497d19b, 9a7540a, 8dbb3e6, ee1c49e, 5a41563. Paging/task rustfmt diffs were addressed. No local test run has been received after these edits. Pull and rerun rustfmt check plus full suite before claiming success.

Additional fixture refinement after triage: the IDT task-gate test's incoming 16-bit code descriptor now has base 0x00400000, and the test sets IP=0x1000 (not linear EIP=0x00401000) before executing IRET. This keeps the incoming task's 16-bit CS-relative IP valid while fetching the IRET instruction at the mapped image VA. The ring-3 16-bit interrupt-gate expectation is also explicitly the low 16-bit gate offset (target as u16), not target minus image base. Mixed-width TSS fault test now checks the already-loaded incoming 16-bit EIP/EFLAGS/GPR values after the final LDTR read faults, consistent with the current ordered incoming-state load path; it does not assert that the old CPU register snapshot survives the post-commit fault.

## IDT task-gate 16-bit TSS regression — 2026-12-25

User pulled commit `53faa4a` and reran the exact focused test:

```fish
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::idt_task_gate_enters_16_bit_tss_and_pushes_error_code" -- --exact
```

Result: **FAIL (0 passed, 1 failed, 637 filtered out)**. The fixture-only change that separated the outgoing 32-bit data/stack descriptor from the incoming 16-bit data/stack descriptor did not resolve the failure.

The observed error is:

```text
triple fault while delivering #DF at 0x00401000:
IDT vector 0x08 exceeds IDTR limit (#GP);
prior fault: IDT vector 0x0d exceeds IDTR limit (#GP)
```

This shows exception delivery itself is currently blocked by the test fixture's IDTR limit: the original #GP cannot be delivered because vector 0x0d is outside the configured IDT, then #DF delivery also fails because vector 0x08 is outside the IDT. It does **not** yet identify the original fault that occurred during task-gate entry, nor prove whether the task-switch implementation or another fixture field is wrong.

Next diagnostic:
1. Inspect the complete test setup around `cpu.rs:21269`, especially IDTR base/limit, GDT descriptors, both TSS images, selectors, and mapped TSS/stack memory.
2. Configure a sufficiently large, valid IDT in the fixture and install handlers/gates that allow the first exception to be observed. Do not simply suppress faults or change production exception delivery.
3. Rerun the exact test and capture the first underlying fault before interpreting the task-switch behavior.
4. Keep the 16-bit task-gate case open until the first fault is identified and the intended error-code push is observed.

The focused build still reports the previously seen warning classes (unreachable patterns, unnecessary `mut`, and dead code); the supplied output does not establish a new warning count beyond the build's 23-warning summary. No full-suite, format-check, release-build, CI, or retail-boot result is established by this run. Continue only on `runtime/v0-bootstrap`; preserve user files and logs; every commit message must end in `[skip ci]`.

## 16-bit IDT task-gate nested-IRET fixture correction — 2026-12-25

The user-provided focused run after commit `53faa4a` failed with a triple fault. Source inspection of `idt_task_gate_enters_16_bit_tss_and_pushes_error_code` showed that the first exception was likely raised during the final NT IRET, not during task-gate entry: `Cpu::new` defaults FS=0x30 and GS=0x38, while this test's GDT uses selector 0x30 for the incoming TSS and has limit 0x37. The outgoing 32-bit task context therefore saved invalid FS/GS selectors; restoring that context on NT IRET raises #GP. The IDT only covers vectors 0–3, so #GP/#DF delivery then hides the original failure.

This diagnosis is supported by the neighboring `nested_task_iret_restores_backlink_task_and_clears_abandoned_busy_nt` test, which already seeds FS and GS to valid selector 0x10 before the outgoing task is saved.

Commit `f7eccd03d214d30f017a0054bb1d858c09eb38d4` applies the same fixture correction to the 16-bit task-gate test:
```rust
cpu.fs = SegmentCache::flat_data(0x10);
cpu.gs = SegmentCache::flat_data(0x10);
```
These assignments occur before TR setup and task-gate entry. No production implementation or IDT behavior changed.

**Next:** pull and rerun the exact focused test. This remains a source-based diagnosis until locally validated. No full-suite, rustfmt, release-build, or retail-boot result is established.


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

Evidence archive: `20261225-122507.tar.gz`. This is the first post-tail-JMP-fix controlled retail probe to produce a framebuffer.

- Branch/HEAD: `runtime/v0-bootstrap` / `af9020dacfd8c2ab154313d64aa5bc83869035ca`.
- Input hashes matched the established retail inputs: Recoil.exe `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`; MFC42.DLL `f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1`.
- Probe command used the already-built release runtime with `--no-build`; probe exit code 0, but stop reason was instruction budget exhausted at 2,000,000 instructions. Do not interpret exit 0 as application completion.
- MFC42 mapped at `0x5f400000`, entrypoint `0x5f406c92`; its initialization code executed, including CRT `__dllonexit` activity.
- Retail window class `recoilclass` and title `recoil` were created; ShowWindow/UpdateWindow executed.
- DirectDraw setup created a 1024x768 16-bpp primary surface.
- Framebuffer output 1024x768, 325,216 non-black pixels; it contains the retail Recoil/Zipper Interactive/EA splash artwork.
- The previous indirect-IAT tail-JMP `memset` argument-shift failure did not recur.
- The remaining hot path is repeated `user32!PeekMessageA` polling. Trace records 36,033 calls; final guest EIP `0x0048ae78`, stop at budget exhaustion.

This is a confirmed retail UI/splash-rendering milestone. It is not proof of exact `AfxWinMain` / `InitApplication` / `InitInstance` completion, main-menu readiness, or gameplay.

Next: inspect message queue semantics and implementations for PeekMessageA/GetMessageA/TranslateMessage/DispatchMessageA/PostMessageA and the window procedure. Establish whether messages are queued, consumed, or incorrectly synthesized/returned. Add focused tests for queue-empty, queued-message, filter/range, remove-vs-peek, and dispatch behavior before modifying the retail startup path. Preserve the trace archive and do not increase the instruction budget until the repeated polling behavior is understood.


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


