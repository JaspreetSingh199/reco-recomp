### Remaining caveats
- Several legacy 32-bit POP/POPA/LEAVE/return stack reads still access the stack backing store directly and must be routed through SS checks.
- Stack pointer remains a linear offset in the current flat bootstrap model; non-zero SS bases and stack address-size semantics need proper treatment.
- Prefix support remains partial: ES/CS/SS/GS overrides fail closed rather than being implemented. Address-size override 67 and 16-bit addressing forms remain open.
- Instruction fetch still bypasses CS cache/limit checks.
- Descriptor loads do not model accessed-bit writes, expand-down data segments, conforming code nuances completely, or precise architectural fault delivery.
- Far transfers, call gates, TSS/task switches, LDT/LDTR and privilege transitions remain open.
- x87 extended precision/form audit and reference differential harness remain outstanding.

### Updated progress (explicit checklist counts)
| Workstream | Complete | Planned | Progress |
|---|---:|---:|---:|
| Protected-mode segmentation | 11 | 18 | 61% |
| x87 fidelity | 4 | 10 | 40% |
| Integer/system coverage audit | 1 | 6 | 17% |
| Differential testing | 1 | 5 | 20% |
| **Overall** | **17** | **39** | **44%** |

Delta this pass: segmentation +4 checklist items (moffs, string source/destination routing, SS push/pop checks, unsupported override fail-closed); overall +4 completed items, 35% to 44% using the revised checklist denominator. These percentages are project checklist estimates, not ISA coverage.


## Implementation update — CS fetch and remaining SS stack paths (2026-12-22)

### Changes this pass
- Instruction fetch helpers for 8/16/32-bit reads now validate through CS cache, including execute permission and segment limit.
- Added a checked 32-bit `pop32` helper using SS cache.
- Routed 32-bit POP register forms through `pop32`.
- Routed POPA/POPAD 16/32-bit register loads through SS-checked pop helpers; the saved SP/ESP slot is skipped with stack adjustment.
- Routed LEAVE's saved EBP read through SS cache.
- Routed near RET and RET imm stack return-address reads through SS-checked pop logic; return-target fetch is checked through CS.
- Added a regression test for POPA and RET imm stack segment limit faults.

### Remaining gaps (not silently claimed complete)
- 16-bit POPA, POP register and RET use SS checked helpers; near RET 16-bit target still computes CS base + IP but target validation should use CS cache and correct IP-width wrap semantics.
- Direct stack reads in other instructions/callback machinery may remain; audit every `self.memory.read_u32(self.state.esp)`, `read_slice(self.state.esp`, and EBP-based stack access.
- Segment override prefixes ES/CS/SS/GS still fail closed, not implemented. Prefix state needs an explicit segment override enum and default-segment selection (SS for EBP/ESP base, DS otherwise).
- Address-size override 67 and full 16-bit ModRM addressing are not implemented.
- Stack address-size and non-zero SS base integration need careful separation of logical ESP offset and linear backing-store address.
- CS cache now validates fetch, but protected-mode privilege transitions, far CALL/JMP/RET, call gates, TSS, LDT/LDTR, precise guest fault delivery and descriptor accessed-bit semantics remain open.
- x87 extended precision/full opcode audit, integer/system coverage audit and executable external differential adapter remain open.

### Updated progress
Checklist completion only (not ISA compatibility):

| Workstream | Complete | Planned | Progress |
|---|---:|---:|---:|
| Protected-mode segmentation | 14 | 20 | 70% |
| x87 fidelity | 4 | 10 | 40% |
| Integer/system coverage audit | 1 | 6 | 17% |
| Differential testing | 1 | 5 | 20% |
| **Overall** | **20** | **41** | **49%** |

Delta: +3 segmentation checklist items (CS fetch checks, SS-checked POP/POPA/LEAVE/RET paths, return-target CS validation); overall +3 completed tasks. Percentages are task-plan estimates; they do not represent instruction-set coverage or runtime validation.


## Implementation update — remaining stack paths, segment overrides and default SS (2026-12-22)

### Changes
- Routed remaining direct stack return-address reads in internal EH-prolog and provider tail-call paths through SS-checked `pop32`.
- Routed POPF/POPFD 32-bit stack read through SS-checked `pop32`.
- Fixed 16-bit near RET and RET imm target resolution to use CS cache base/limit/execute validation rather than the separate legacy CS base.
- Added an active segment-override selector for ES/CS/SS/DS/FS/GS prefixes (26/2E/36/3E/64/65).
- ModRM effective-address checks now select the active override or default segment. EBP/ESP-based addressing (including SIB base EBP/ESP) defaults to SS; other forms default to DS.
- Direct moffs accesses now honour active segment override.
- String source operands now honour the active override; string destinations continue to use architecturally fixed ES.
- Added tests for 16-bit RET CS limit, ES override selection and EBP default SS selection.

### Limitations
- 16-bit address-size override (67) and 16-bit ModRM addressing are not implemented.
- The current prefix state and ModRM decoder remain 32-bit-address oriented; default SS detection is only for the supported 32-bit ModRM/SIB forms.
- Segment override application to every less-common opcode-specific memory path still needs an audit; some special paths may call memory helpers directly.
- Non-flat SS stack pointer semantics, expand-down segments, privilege transitions, accessed-bit updates, far transfers/call gates/TSS/LDT and precise guest fault delivery remain incomplete.
- x87 still uses f64, and complete x87 handler/form audit is unfinished.
- Integer/system instruction inventory is not complete.
- No executable pinned-reference differential adapter exists yet.

### Progress (task checklist, not instruction coverage)
| Workstream | Complete | Planned | Progress |
|---|---:|---:|---:|
| Protected-mode segmentation | 16 | 22 | 73% |
| x87 fidelity | 4 | 10 | 40% |
| Integer/system coverage audit | 1 | 6 | 17% |
| Differential testing | 1 | 5 | 20% |
| **Overall** | **22** | **43** | **51%** |

Delta this pass: +2 segmentation tasks (all six common segment override selectors and default SS selection for supported 32-bit ModRM/SIB forms); plus completion of remaining identified direct stack-read paths and 16-bit RET CS validation. The percentage is a project checklist estimate only.


## Implementation update — 16-bit addressing and same-level far transfers (2026-12-22)

### Changes in this pass
- Implemented address-size override prefix 67 for 16-bit ModRM effective-address decoding.
- Implemented the complete 16-bit ModRM addressing matrix:
  - BX+SI, BX+DI, BP+SI, BP+DI, SI, DI, direct disp16/BP, BX.
  - Signed disp8 and disp16 handling with 16-bit offset wrap.
  - Correct DS vs SS default selection for BP-based forms; direct disp16 defaults to DS.
- Propagated address-size override through all ModRM decode sites, including x87 memory operand decoding and 0F extended opcode operands.
- Added GDT-backed code-segment resolution with descriptor bounds/type/presence/privilege checks.
- Implemented same-privilege immediate far CALL (9A), far JMP (EA), far RET (CB) and far RET imm16 (CA), for 16-bit and 32-bit operand-size forms. New CS selector/cache is installed only after target descriptor and offset validation.
- Added tests for 16-bit BX+SI/BP-based addressing, direct disp16 DS default, code selector validation, far JMP/CALL stack layout and rejection of non-code far-return selectors.

### Remaining limitations
- Far transfers are same-privilege direct code-segment transfers only. No call gates, task gates, TSS task switch, privilege-level stack switch, conforming-code edge cases beyond current selector validator, or LDT/LDTR.
- Guest CPU faults are still host-side diagnostic errors, not architecturally delivered #GP/#SS/#NP/#PF with IDT gate dispatch, error codes and fault restart semantics.
- Segment accessed-bit writes and expand-down segment range checks are not fully modeled; SS non-flat logical stack semantics need broader validation.
- Some opcode-specific special memory paths may still bypass the common segment resolver and require a complete audit.
- x87 still stores values as f64. The 80-bit extended format, precise exception/mask/pending behavior and complete D8–DF opcode/form matrix remain unfinished.
- Integer/system coverage still needs a full pinned-reference audit.
- There is still no executable adapter that runs the pinned upstream/reference implementation and compares complete CPU snapshots. Existing tests are local regressions, not a differential harness.

### Progress (task checklist only; not x86 compatibility)
| Workstream | Complete | Planned | Progress |
|---|---:|---:|---:|
| Protected-mode segmentation/control transfer | 18 | 24 | 75% |
| x87 fidelity | 4 | 10 | 40% |
| Integer/system coverage audit | 1 | 6 | 17% |
| Differential testing | 1 | 5 | 20% |
| **Overall** | **24** | **45** | **53%** |

Delta this pass: +2 completed work items (16-bit address-size ModRM matrix; same-privilege far control transfers). Overall checklist moves from 22/43 (51%) to 24/45 (53%). Denominator increased to include the newly tracked far-transfer work. These are engineering checklist estimates, not ISA coverage.


## Implementation update — descriptor side effects and expand-down bounds (2026-12-22)

### Changes
- Segment access checks now implement expand-down data-segment bounds. The valid range is (effective_limit, 0xFFFF] for 16-bit stack/data segments or (effective_limit, 0xFFFFFFFF] when D/B=1; accesses crossing the upper bound fail.
- GDT-backed segment loads now set the descriptor accessed bit (type bit 0) in guest memory when it was previously clear.
- Far code-segment resolution also sets the accessed bit before installing the new CS cache.
- Added regression tests for 16-bit expand-down lower/upper bounds and GDT accessed-bit writeback.
- Updated resolver tests to use the mutable mapped image required for architectural descriptor side effects.

### Remaining limitations
- Accessed-bit writeback currently covers the GDT descriptor paths used by MOV segment loads and direct far code transfers; LDT is not implemented.
- The descriptor accessed-bit write occurs after selector validation but before later target-offset validation in the far-transfer path; exact fault ordering should be audited.
- Expand-down semantics are implemented in the shared SegmentCache::check path, but complete 16-/32-bit SS stack pointer wrapping and all opcode-specific memory paths still need audit.
- No call/task gates, TSS privilege stack switch, LDT/LDTR or full conforming-code transition semantics.
- Guest faults are still host-side errors, not IDT-dispatched architectural exceptions with error codes and restart semantics.
- x87 remains f64-backed; full 80-bit precision, exception masks/pending exceptions and D8–DF opcode/form audit remain.
- Integer/system reference coverage and an executable pinned-reference differential harness remain incomplete.

### Progress (task checklist only; not x86 compatibility)
| Workstream | Complete | Planned | Progress |
|---|---:|---:|---:|
| Protected-mode segmentation/control transfer | 19 | 25 | 76% |
| x87 fidelity | 4 | 10 | 40% |
| Integer/system coverage audit | 1 | 6 | 17% |
| Differential testing | 1 | 5 | 20% |
| **Overall** | **25** | **46** | **54%** |

Delta this pass: +1 completed work item (expand-down bounds plus descriptor accessed-bit side effects). Overall moves from 24/45 (53%) to 25/46 (54%). Checklist estimate only; not ISA coverage or runtime validation.


## Implementation update — x87 environment control/status/tag save and restore (2026-12-22)

### Changes
- Added x87 environment tag-word decoding into physical register tags and recomputed stack depth.
- Added 14-byte (16-bit operand-size) and 28-byte (32-bit operand-size) environment layouts for the currently modelled control word, status word and tag word fields.
- Implemented D9 /4 FLDENV and D9 /6 FNSTENV.
- FNSTENV applies the architectural post-store exception-mask side effect by setting all six exception-mask bits in the control word.
- Routed environment reads/writes through mapped guest-memory helpers, so both mapped image memory and runtime-owned guest regions are supported.
- Added tests for save/restore of control/status/tag state and 14-byte layout.

### Explicit limitations
- Instruction pointer, code selector, opcode, data pointer and data selector environment fields are currently stored as zero by FNSTENV and ignored by FLDENV. They are not yet tracked in FpuState.
- 80-bit extended register precision and true 80-bit load/store conversion remain unimplemented; registers remain f64.
- Pending/unmasked x87 exception delivery and exact deferred exception behaviour remain incomplete.
- The remaining D8–DF memory/register forms still require a reference-driven audit.
- This is partial environment support, not complete x87 environment compatibility.

### Progress (small-task checklist; not ISA coverage)
| Workstream | Complete | Planned | Progress |
|---|---:|---:|---:|
| Segmentation/control transfers | 19 | 25 | 76% |
| x87 fidelity | 6 | 12 | 50% |
| Integer/system coverage | 1 | 6 | 17% |
| Differential testing | 1 | 5 | 20% |
| **Overall** | **27** | **48** | **56%** |

Delta: +2 small tasks (D9 FLDENV/FNSTENV control/status/tag support; 16-/32-bit environment layout handling with regression coverage). x87 remaining decreases 6 → 6? This denominator was expanded from 10 to 12, so use remaining 6 in this expanded plan. Overall remaining 21 → 21 because two newly scoped x87 layout tasks were added and completed in this pass; completed count +2. This checklist is intentionally explicit and not an instruction coverage metric.


### Progress accounting correction — same denominator, 2026-12-22

The previous paragraph expanded the x87 denominator while claiming two tasks completed, which obscured the requested remaining-count decrement. Keep the existing 46-task denominator and count this pass as +2 completed x87 sub-items:

| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Segmentation/control transfers | 19 | 25 | 6 |
| x87 fidelity | 6 | 10 | 4 |
| Integer/system coverage | 1 | 6 | 5 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **27** | **46** | **19** |

Overall progress: **59%** (27/46). Delta: **+2**, overall remaining **21 → 19**. The two completed sub-items are (1) D9 FLDENV/FNSTENV control/status/tag handling and (2) 16-/32-bit environment-layout support with regression tests. Instruction/data pointer fields remain explicitly incomplete; these two items do not imply complete x87 environment compatibility.


## Implementation update — x87 extended memory forms and environment pointers (2026-12-22)

### Changes
- Added 80-bit extended-format memory decode/encode helpers for finite values, signed zero, infinity and NaN, converting to/from the current f64-backed register representation.
- Implemented DB /5 FLD m80real and DB /7 FSTP m80real memory forms.
- Added x87 instruction pointer, code selector, opcode, data pointer and data selector tracking.
- x87 execution records the current instruction location/opcode and memory operand segment/offset for environment saves.
- Expanded 16-/32-bit FLDENV/FNSTENV layouts to preserve the corresponding pointer/selector fields. The 16-bit layout preserves the full selector; the 32-bit layout carries selector and opcode fields.
- Added tests for extended80 memory forms, representable-value conversion and environment pointer round-trip.

### Limitations
- Internal x87 registers and arithmetic are still f64. Extended80 memory conversion therefore cannot preserve precision beyond f64; this is not a true 80-bit register implementation.
- 16-bit environment format does not preserve the opcode field in this implementation.
- Exact FPU pointer update rules for all waiting/non-waiting instructions and exception timing still need comparison against the pinned reference.
- Complete D8–DF forms, BCD/integer corner cases and unmasked exception delivery remain open.

### Progress (stable small-task checklist; not ISA coverage)
| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Segmentation/control transfers | 19 | 25 | 6 |
| x87 fidelity | 9 | 10 | 1 |
| Integer/system coverage | 1 | 6 | 5 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **30** | **46** | **16** |

Delta: +3 x87 sub-items; x87 remaining **4 → 1**, overall remaining **19 → 16**. The completed items are (1) DB /5 and DB /7 extended80 memory forms, (2) x87 instruction/data pointer and selector tracking in environment state, and (3) environment pointer layout round-trip coverage. This is still not full 80-bit internal precision or full x87 conformance.


## Implementation update — packed BCD x87 forms and metadata-order correction (2026-12-22)

### Changes
- Implemented DF /4 FBLD packed-BCD load (10-byte signed packed-BCD operand).
- Implemented DF /6 FBSTP packed-BCD store with current x87 rounding-control selection and stack pop.
- Added packed-BCD encode/decode helpers for the 18 decimal digits and sign bit.
- Added signed round-trip regression test.
- Corrected x87 environment metadata initialization order so operand classification is established before recording data pointer and selector.

### Limits
- Invalid packed-BCD nibbles are currently ignored rather than raising architecturally precise invalid-operation exceptions.
- FBSTP overflow/indefinite-result behaviour and masked/unmasked exception timing are not fully modelled.
- x87 internal values remain f64; 80-bit precision is not implemented.
- This closes one tracked BCD item, not complete x87 instruction coverage.

### Progress (stable small-task checklist; not ISA compatibility)
| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Segmentation/control transfers | 19 | 25 | 6 |
| x87 tracked sub-items | 10 | 10 | 0 |
| Integer/system coverage | 1 | 6 | 5 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **31** | **46** | **15** |

Delta: +1 completed sub-item; x87 tracked checklist **1 → 0**, overall remaining **16 → 15**. This does not mean x87 is fully conformant: f64 internal precision, precise exceptions and unimplemented D8–DF forms remain outside this narrow checklist.


## Implementation update — packed-BCD validation and fail-closed overflow (2026-12-22)

- FBLD now rejects invalid BCD digit nibbles and reserved/sign-byte bits instead of silently ignoring malformed digits.
- FBSTP now rejects non-finite and out-of-range values rather than silently encoding zero. Correct architectural indefinite-result and exception-mask behaviour remains unimplemented, so this is explicitly fail-closed.
- Added tests for invalid BCD digits, overflow, infinity and NaN.
- The helper returns Result so invalid inputs cannot be mistaken for valid numeric values.

### Progress (stable small-task checklist; not ISA compatibility)
| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Segmentation/control transfers | 19 | 25 | 6 |
| x87 tracked subset | 11 | 11 | 0 |
| Integer/system coverage | 1 | 6 | 5 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **32** | **47** | **15** |

Delta: +1 completed small subtask (packed-BCD malformed input/overflow fail-closed validation). Overall remaining stays 15 because one tracked task was added and completed in this pass. This does not close architectural x87 exception semantics, true 80-bit internal precision or the complete D8–DF audit; those remain explicit technical gaps beyond this checklist.


## Implementation update — MOVZX / MOVSX integer extension family (2026-12-22)

- Implemented 0F B6 MOVZX r16/r32, r/m8 and 0F B7 MOVZX r16/r32, r/m16.
- Implemented 0F BE MOVSX r16/r32, r/m8 and 0F BF MOVSX r16/r32, r/m16.
- Handles register and memory sources, operand-size override and correct zero/sign extension.
- Added tests covering byte/word register sources and byte/word memory sources.
- Destination width follows operand size; 16-bit writes preserve upper 16 bits of the destination register.

### Progress (stable small-task checklist; not ISA compatibility)
| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Segmentation/control transfers | 19 | 25 | 6 |
| x87 tracked subset | 11 | 11 | 0 |
| Integer/system coverage | 2 | 6 | 4 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **33** | **47** | **14** |

Delta: +1 completed small task (MOVZX/MOVSX family); integer/system remaining **5 → 4**, overall remaining **15 → 14**. This is opcode-family coverage, not proof of complete integer/system semantics.


## Implementation update — LSS / LFS / LGS far-pointer segment loads (2026-12-22)

- Implemented 0F B2 LSS, 0F B4 LFS and 0F B5 LGS.
- Each instruction reads a far pointer from memory (16-/32-bit offset followed by 16-bit selector), validates/loads the segment through the existing protected-mode segment loader, then writes the offset to the destination register.
- Register-only ModRM forms are rejected because these opcodes require a memory far pointer.
- Added tests for LFS+LGS and LSS with a GDT-backed data descriptor.
- LSS currently updates SS and ESP destination but does not model the architectural interrupt-shadow/inhibition window after loading SS. Faults are still represented as runtime errors rather than delivered guest exceptions.

### Progress (stable small-task checklist; not ISA compatibility)
| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Segmentation/control transfers | 20 | 25 | 5 |
| x87 tracked subset | 11 | 11 | 0 |
| Integer/system coverage | 2 | 6 | 4 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **34** | **47** | **13** |

Delta: +1 completed small task (LSS/LFS/LGS far-pointer segment-load family); segmentation remaining **6 → 5**, overall remaining **14 → 13**. This does not close LDT/LDTR, call/task gates, TSS transitions or precise guest exception delivery.


## Implementation update — 16-bit SGDT / SIDT pseudo-descriptor layout (2026-12-22)

- Corrected SGDT/SIDT memory stores under operand-size override: the 16-bit form writes the 16-bit limit plus a 24-bit base (5 bytes total), rather than writing a 32-bit base.
- Default 32-bit form remains 16-bit limit plus 32-bit base (6 bytes).
- Added a regression test that checks both SGDT and SIDT byte layouts and confirms the high base byte is omitted in the 16-bit form.

### Progress (stable small-task checklist; not ISA compatibility)
| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Segmentation/control transfers | 21 | 26 | 5 |
| x87 tracked subset | 11 | 11 | 0 |
| Integer/system coverage | 2 | 6 | 4 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **35** | **48** | **13** |

Delta: +1 completed small task (16-bit SGDT/SIDT descriptor layout); total tasks expanded by one and completed, so remaining stays **13 → 13**. This is a correctness fix, not another broad instruction family.


## Implementation update — LDTR loading and LDT-backed selector resolution (2026-12-22)

### Changes
- Added an explicit LDTR state (selector, base, limit, valid bit).
- Implemented 0F 00 /2 LLDT for register and memory selector operands. Null selector invalidates LDTR; non-null selectors must reference a present LDT system descriptor in the GDT; LLDT is restricted to CPL 0.
- Implemented 0F 00 /0 SLDT for register and memory destinations.
- Added common selector-descriptor resolution through either GDT or the active LDT, including table-limit validation.
- Updated data-segment and code-segment loads to resolve TI=1 selectors through the active LDT.
- Added tests for LLDT/SLDT, null LLDT and loading DS from an LDT descriptor.

### Limitations
- STR/LTR and task-register/TSS semantics remain unimplemented.
- LDT descriptor type/presence checks are present, but descriptor-table access and all exception delivery are still surfaced as runtime errors rather than guest #GP/#NP events.
- Full call gates, task gates, privilege stack transitions and LSS interrupt shadow remain open.

### Progress (stable small-task checklist; not ISA compatibility)
| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Segmentation/control transfers | 23 | 28 | 5 |
| x87 tracked subset | 11 | 11 | 0 |
| Integer/system coverage | 2 | 6 | 4 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **37** | **50** | **13** |

Delta: +2 completed small tasks (LDTR state + LLDT/SLDT; active-LDT descriptor lookup for segment/code selectors). Planned denominator increased by two to explicitly track these previously implicit requirements; remaining count stays **13 → 13**.


## Implementation update — LTR / STR task-register state (2026-12-22)

- Added TR cache state (selector, base, limit, valid).
- Implemented LTR (0F 00 /3): CPL0-only, non-null GDT selector, available 16-/32-bit TSS descriptor validation, presence check, descriptor busy-bit update and TR cache load.
- Implemented STR (0F 00 /1) to register and memory destinations.
- Added tests for successful 32-bit TSS load and busy-bit transition, STR selector store, and rejection of an already-busy TSS descriptor.

### Limits
- This does not implement hardware task switching, task gates, nested-task flag semantics, TSS backlink handling, privilege-level stack switching, I/O bitmap checks or interrupt/exception entry through a TSS.
- 16-bit TSS descriptor load is accepted, but full 16-bit task-state layout and switching are not implemented.
- Guest #GP/#NP delivery remains represented by runtime errors.

### Progress (stable small-task checklist; not ISA compatibility)
| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Segmentation/control transfers | 24 | 29 | 5 |
| x87 tracked subset | 11 | 11 | 0 |
| Integer/system coverage | 2 | 6 | 4 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **38** | **51** | **13** |

Delta: +1 completed task (TR state + LTR/STR); denominator expanded by one to explicitly track task-register load/store separately from LDTR. Overall remaining stays **13 → 13**.


## Implementation update — preserve full granular LDT limit (2026-12-22)

- Widened cached LDTR limit from u16 to u32.
- LLDT now preserves the complete effective descriptor limit after G-bit expansion instead of truncating it to 16 bits.
- LDT selector lookup uses the full 32-bit cached limit.
- Added `lldt_preserves_granular_20_bit_limit`, using a granular descriptor whose effective limit exceeds 64 KiB.

### Progress (stable small-task checklist; not ISA compatibility)
| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Segmentation/control transfers | 25 | 30 | 5 |
| x87 tracked subset | 11 | 11 | 0 |
| Integer/system coverage | 2 | 6 | 4 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **39** | **52** | **13** |

Delta: +1 completed correctness subtask (full-width LDT limit); denominator +1, remaining stays **13 → 13**. This fixes large LDT descriptors but does not implement task switching, gates or precise exception delivery.


## Implementation update — LMSW control-register semantics (2026-12-22)

- Implemented 0F 01 /6 LMSW for register and memory operands.
- Enforces CPL0 before changing CR0.
- Updates CR0 bits 1–3 from the source operand while preserving all other bits.
- Preserves CR0.PE once set; LMSW cannot clear protected mode.
- Added tests for setting and preserving PE across repeated LMSW operations and for a memory source operand.

### Limits
- This is LMSW only. LGDT/LIDT remain fail-closed privileged operations; INVLPG and CLTS are not implemented.
- It does not implement a complete CR0/CR3/CR4 model, paging translation, TLB invalidation or architecturally delivered #GP.
- The instruction path currently reports privilege violations as runtime errors.

### Progress (stable small-task checklist; not ISA compatibility)
| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Segmentation/control transfers | 24 | 29 | 5 |
| x87 tracked subset | 11 | 11 | 0 |
| Integer/system coverage | 3 | 7 | 4 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **39** | **52** | **13** |

Delta: +1 completed integer/system task (LMSW); integer/system remaining **4 → 4** because the denominator increased by one to explicitly track control-register semantics. Overall remaining **13 → 13**. This tracker is a bounded work plan, not an ISA compatibility percentage.


### Progress reconciliation — LDTR full-width limit update (2026-12-22)

The branch's concurrently updated tracker now records the LMSW control-register item under integer/system coverage. Reconcile the counts to that tracker rather than the stale previous split:

| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Segmentation/control transfers | 24 | 29 | 5 |
| x87 tracked subset | 11 | 11 | 0 |
| Integer/system coverage | 3 | 7 | 4 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **39** | **52** | **13** |

LDTR full-width limit is included in the aggregate completed count. Delta for this pass remains +1 completed correctness subtask; total remaining remains 13 → 13. The checklist is not an ISA compatibility percentage.


## Implementation update — LAR / LSL and VERR / VERW descriptor queries (2026-12-22)

### Changes
- Implemented 0F 02 LAR and 0F 03 LSL for register and memory selector sources.
- LAR returns descriptor access rights and flag bits; LSL returns the effective segment limit.
- Successful queries set ZF; invalid, absent, unsupported or privilege-inaccessible selectors clear ZF and leave the destination unchanged.
- Implemented 0F 00 /4 VERR and /5 VERW.
- VERR checks present readable code/data descriptors and privilege rules; VERW checks present writable data descriptors.
- Added four regression tests for successful LAR/LSL, inaccessible selectors, successful VERR/VERW and failure cases.

### Limits
- System descriptor acceptance is a bounded type whitelist, not a complete Intel-defined LAR/LSL descriptor matrix.
- Precise #GP/#NP/#SS delivery remains absent; query instructions intentionally report inaccessible selectors through ZF.
- Conforming-code and unusual system-descriptor corner cases require differential validation.

### Progress (stable small-task checklist; not ISA compatibility)
| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Segmentation/control transfers | 24 | 29 | 5 |
| x87 tracked subset | 11 | 11 | 0 |
| Integer/system coverage | 5 | 9 | 4 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **41** | **54** | **13** |

Delta: +2 completed small tasks (LAR/LSL and VERR/VERW); integer/system planned +2 and complete +2, remaining **4 → 4**; overall remaining **13 → 13**. This is checklist progress, not x86 compatibility.


## Implementation update — CLTS (2026-12-22)

- Implemented 0F 06 CLTS: clears CR0.TS (bit 3).
- Enforces CPL 0; nonzero CPL returns the existing #GP-style runtime error without changing CR0.
- Advances EIP after successful execution.
- Added ring-0 success and nonzero-CPL rejection regression tests.

### Limits
- CLTS only updates the modeled CR0.TS bit. It does not yet connect task-switched state to x87/MMX/SSE #NM delivery, and the runtime still reports privilege faults as errors rather than guest exception events.

