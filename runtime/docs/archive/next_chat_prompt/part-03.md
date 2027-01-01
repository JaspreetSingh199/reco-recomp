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


## Latest operand-size focused validation — 2026-12-25

After pulling `6c0f1b6`, the PUSHF/POPF and near-Jcc focused tests passed. Near CALL/RET exposed one stale test expectation: post-RET EIP was correctly `0x1004`, not linear address `0x401004`. Commit `e1742f1ae274cbbdf543ed6a39c56a655406ba17` corrects that test-only assertion; corrected test validation is pending. Detailed evidence and next command are in `NEXT_CHAT_PROMPT_C_D_CONTINUATION.md`. No production CPU code changed and no CI was triggered.


## Latest C/D continuation pointer — 2026-12-25

Latest source correction commit: `1da800bce7c922a682ae48118bd97c201e65927d`.
- Corrected 16-bit effective-address handling for moffs opcodes A0–A3 (16-bit offsets/two-byte instruction operands in 16-bit address mode; 32-bit otherwise).
- Corrected divide #DE tests to inspect raw faults before delivery and encode IDIV with F7 F9 rather than F7 F1.
- Focused validation is pending; see the detailed test list and rationale in `NEXT_CHAT_PROMPT_C_D_CONTINUATION.md`.
Latest continuation-doc commit: `99f5552f1535731060e280b4abb3aef7447f35fe`.
Do not infer full-suite health or boot/gameplay readiness from this narrow source correction. No CI was triggered; continue on `runtime/v0-bootstrap` only.


## Latest divide-overflow test follow-up — 2026-12-25

Source/test commit `66b7428d2b2b2e52ee5ef9e5e806670a008aa72a` corrects the signed-overflow test to advance EIP from the faulting unsigned DIV at 0x00401000 to the following IDIV at 0x00401003 before checking signed overflow. The production divide implementation was not changed. The other three tests in this focused batch passed; rerun the exact quotient-overflow test after pulling. Details and command are in `NEXT_CHAT_PROMPT_C_D_CONTINUATION.md`. Latest continuation-doc commit: `558bf0146def106e7e5e924e316f7e96880add6c`.


## Latest focused validation — divide and address-size batch — 2026-12-25

The user confirmed the final quotient-overflow test passes after pulling `7aa24d6`. The four-test batch is now **4/4 locally passing**: signed 16-bit IMUL/IDIV; divide-by-zero fault; unsigned and signed quotient overflow; and 16-bit code-segment defaults/address-size override. Detailed evidence and caveats are in `NEXT_CHAT_PROMPT_C_D_CONTINUATION.md`. Latest continuation-doc commit: `6b365abde6cf4559822f05dae44953f3315c57e2`. This is focused validation only, not a full-suite, release-build, or boot/gameplay result.


## Overnight C/D audit checkpoint — 2026-12-25

The user supplied a fresh full-suite run: **593 passed, 45 failed, 0 ignored (638 total)**. cargo fmt --check also reported formatting changes in runtime/src/task.rs; that file's reported rustfmt changes were applied in commit 9f9ce1a. This new baseline supersedes the older 581/57 result. No test result exists yet for the changes below.

Source and test work subsequently committed on this branch (all commits end in [skip ci]):
- Corrected test fixtures for GDT descriptor offsets, operand-size shift EIP, SHLD result, indirect CALL target, CR4 reserved bits, #DE restart EIP, stack-fault error code, double-fault error-code frame, VM86 code/stack mappings, STR ModR/M extension, ARPL real-mode setup, 16-bit interrupt gate DPL, port-wrap use of DX, and x87 TOP after two pops.
- Reworked incoming TSS page-fault fixtures to respect the implementation's architectural LDTR-first read order. The 32-bit incoming TSS LDTR read now uses real paging to distinguish #PF from an unmapped backing-memory #TS.
- Reworked the 16-bit mixed-width task-switch fixture to provide a valid GDT descriptor and target an actual absent TSS page.
- Codified the runtime's all-regions-preflight TSS-save transaction contract in the outgoing 16/32-bit TSS tests. This is a runtime memory-operation guarantee, **not** a claim that x86 hardware transactionally rolls back earlier TSS stores.
- Fixed SEH tail-jump prolog handling: read the inherited return address without popping ESP, stage the frame, and commit stack state only after frame validation. This also corrects the tail-jump EBP/frame placement.
- Fixed VM86 instruction fetch so the first-byte segment check preserves a full transferred EIP instead of truncating it to IP=0 before checking the VM86 segment limit. The next fetch must now report the out-of-range target rather than silently executing at segment offset zero.

Latest source-code checkpoint before the handoff documentation updates: 64c9ead4da440528da1967578f64189779f027d2. The branch also contains the subsequent handoff-documentation commits.

**Validation status:** none of the commits after the user's 593/45 run has been locally tested. Do not claim the suite is green or the fixes are validated. User must pull and run cargo fmt --manifest-path runtime/Cargo.toml -- --check and cargo test --manifest-path runtime/Cargo.toml. Continue from the new failure output. The two TSS partial-save failures have been resolved at the test-contract level, but require the fresh local suite to confirm. No release build, CI, or retail boot has been performed.


## Immediate follow-up — parser correction — 2026-12-25

The user's first pull/build attempt after the overnight batch found two test function declarations missing their empty parameter lists in runtime/src/cpu.rs at the reported lines 19545 and 19638. This prevented both rustfmt and cargo test from parsing the crate; no test execution occurred. Fixed both declarations in commit e2c6bf85abf7db21ae246d4f1d24b4e1f4298c30. A source scan found no other bare function declarations missing parameter lists. This is a syntax-only correction, not a validation result. Next: user pulls and reruns fmt check and the full test suite.

## Full-suite checkpoint and follow-up repairs — 2026-12-25

User pulled commit 8698bc2 and ran rustfmt check plus full unit suite. The missing-parameter-list parser errors were gone and the crate compiled. Full suite result: 627 passed, 11 failed, 638 total. rustfmt check still reported formatting-only diffs in runtime/src/paging.rs and runtime/src/task.rs. No production build or retail boot was attempted.

The 11 failures were triaged:
- Benign exception frame expected EIP zero instead of mapped entrypoint.
- CR3 read ModRM encoded ECX while asserting EBX.
- SHLD/SHRD final EIP expected offset instead of mapped entrypoint+16.
- Unsupported SALC opcode expected 0x64 instead of actual 0xd6.
- Ring-3 16-bit gate expected linear EIP instead of CS-relative IP.
- Paging non-identity fetch wrote the byte at page base rather than requested in-page offset.
- Near-RET test mapped the wrong PDE/PTE and omitted the image code page.
- VM86 fixtures mapped guest RAM but did not copy instruction bytes into it.
- Mixed-width TSS test expected a fault during metadata commit, although incoming TSS reads happen after TR/BUSY/TS commit. Its incoming TSS is now placed so only the final LDTR word crosses into the absent page; CR2 should identify the second byte at base+43.
- IDT task-gate test reused a 16-bit code descriptor for both incoming 16-bit and outgoing 32-bit tasks. It now uses separate 32-bit selector 0x08 and 16-bit selector 0x18.

Follow-up commits: f39ffe3 (fixture repairs), 497d19b (exact cross-page TSS fault byte), 9a7540a (separate task code descriptors), 8dbb3e6/ee1c49e/5a41563 (rustfmt layout repairs). These changes have NOT yet been validated locally. The last confirmed full-suite result remains 627/638 before these repairs. Next step: pull current branch and rerun rustfmt check and full suite. Do not assume green without output.

Additional fixture refinement after triage: the IDT task-gate test's incoming 16-bit code descriptor now has base 0x00400000, and the test sets IP=0x1000 (not linear EIP=0x00401000) before executing IRET. This keeps the incoming task's 16-bit CS-relative IP valid while fetching the IRET instruction at the mapped image VA. The ring-3 16-bit interrupt-gate expectation is also explicitly the low 16-bit gate offset (target as u16), not target minus image base. Mixed-width TSS fault test now checks the already-loaded incoming 16-bit EIP/EFLAGS/GPR values after the final LDTR read faults, consistent with the current ordered incoming-state load path; it does not assert that the old CPU register snapshot survives the post-commit fault.

## Latest user validation — 2026-12-25: 16-bit IDT task-gate test still failing

After pulling `53faa4a`, the user reran the focused test `cpu::tests::idt_task_gate_enters_16_bit_tss_and_pushes_error_code`. It still fails (0 passed, 1 failed, 637 filtered out). The failure is a triple fault: the original #GP cannot be delivered because IDT vector 0x0d exceeds IDTR limit, and the resulting #DF cannot be delivered because vector 0x08 also exceeds IDTR limit.

The recent fixture change separating the outgoing 32-bit and incoming 16-bit data/stack descriptors is therefore **not a confirmed fix**. The undersized IDT currently masks the first fault during task-gate entry. Next inspect the full test fixture around `runtime/src/cpu.rs:21269`, provide a valid IDT with #GP and #DF gates, and rerun to expose the first underlying fault. Do not infer that task-switch production code is defective or correct until that first fault is visible.

No fresh full-suite, rustfmt, release-build, or retail-boot result is established by this focused run. Keep branch `runtime/v0-bootstrap`; never touch `main`; preserve local changes and user logs; do not trigger CI before 2027-01-01; retain `[skip ci]` on every commit.

## 16-bit task-gate IRET fixture diagnosis — 2026-12-25

The latest focused failure was traced to the outgoing task's default FS/GS selectors, not the IDT limit itself. `Cpu::new` initializes FS=0x30 and GS=0x38. In `idt_task_gate_enters_16_bit_tss_and_pushes_error_code`, selector 0x30 is the incoming TSS descriptor and the GDT limit is 0x37, so the outgoing task context saved by the task-gate switch contains invalid FS/GS selectors. The later NT IRET attempts to restore that outgoing context and raises #GP; the undersized IDT then masks it and escalates to a triple fault.

This matches the already-fixed `nested_task_iret_restores_backlink_task_and_clears_abandoned_busy_nt` fixture, which explicitly seeds FS/GS to valid selector 0x10 before saving the outgoing task.

Commit `f7eccd03d214d30f017a0054bb1d858c09eb38d4` applies the same fixture correction to the 16-bit IDT task-gate test: set `cpu.fs` and `cpu.gs` to `SegmentCache::flat_data(0x10)` before assigning TR and entering the task gate. This is a test-fixture-only change; production code and IDT exception delivery are unchanged.

**Validation pending:** pull and rerun the exact `idt_task_gate_enters_16_bit_tss_and_pushes_error_code` test. Do not claim the fix until fresh local output passes. If it still fails, use the newly exposed first fault as the next diagnostic. No full-suite, fmt, release-build, or retail-boot result is established.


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


