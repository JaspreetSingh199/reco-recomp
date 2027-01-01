# P1 research ledger — 2027-01-01

Scope: all 16 groups (196–211) in the [P1 checklist](../../runtime/docs/P1_CHECKLIST.md) audited. Research coverage 16/16; this is not 100% proven behavioral mapping, not implementation and not validation. P2 stabilization remains the next runtime gate. No runtime source changes or gameplay execution in this pass.

Evidence classes: **static** = API/data contract or source behavior directly verified; **candidate** = address/identifier linkage without verified execution or ownership; **live pending** = requires observable input/output comparison using the legitimate installation. Do not convert candidate counts into completion percentages or assume a gameplay mechanic from an identifier.

## Existing and extended evidence

| Group | Evidence and remaining gate |
|---|---|
| 196 Projection | Existing constructor/setter/aspect paths + viewport source audit; compare 4:3/wide clipping and software/hardware. |
| 197 Secondary cameras | Existing target window/scripted camera paths; node identity and minimap transform not verified. |
| 198 Timing | Existing clock-domain mapping + provider clock/pacers/fiber scheduling; fixed-step consumer identities and live cadence unverified. |
| 199 Handling | Candidate index; compare elapsed-time-equivalent movement/steering/braking outputs before attributing defects. |
| 200 Environment | Candidate index; compare environmental state changes over matched elapsed time. |
| 201 Weapons | Candidate index; observe fire intervals, ammo and switch/continuous-fire behavior under matched inputs. |
| 202 Projectiles | Candidate identifiers only, no direct exact-address operand hits; creation/lifetime/impact/ownership identity unverified. |
| 203 Beams | Candidate index; observe activation, sustained output and termination intervals. |
| 204 Collision | Candidate index; test overlapping candidates, high-speed and response consistency. |
| 205 Modes | Candidate index; compare mode entry/exit, underwater behavior and control restrictions; no inferred state identity. |
| 206 AI | Candidate index; compare observable activation, targeting, update intervals and range behavior. |
| 207 Turrets/carriers | Candidate index; compare attached vs independent movement and observable self-hit cases. |
| 208 Pickups/animation | Candidate index; compare collection, reward application once and animation advancement. |
| 209 Keyboard | API call/format and provider mapping; focus/reacquire, modifiers, binding persistence require live verification. |
| 210 Mouse | API call/format and relative/capture provider mapping; actual sensitivity and control equivalence unknown. |
| 211 Controllers | Joystick enumeration, device2A ABI, 272-byte format, range/deadzone, POV/buttons and CreateEffect statically identified; provider gaps confirmed, hardware validation outstanding. |

Read [presentation/timing](P1_PRESENTATION_TIMING.md) and [input compatibility](P1_INPUT_COMPATIBILITY.md) first; earlier detailed research remains linked from the checklist.

## Private candidate index for 199–208

Input: supplied PE SHA-256 22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0. V2 index module 1. Different binary fingerprints require separate address maps.

Private `P1_COMPAT_RESEARCH_INDEX.zip` contains a reproducible SQLite metadata index, Python generator and minimal PE metadata reader. Keep outside Git; no retail bytes, instructions, raw label strings or assets included. Generator hashes short ASCII identifier candidates in data sections, associates topic buckets, and records exact-address operands found by static linear scanning. Topic membership can overlap; mentions are not calls or proof of function semantics.

| Group | Candidate identifiers | Referenced identifiers | Exact operand mentions |
|---|---:|---:|---:|
| 199 | 13 | 13 | 14 |
| 200 | 11 | 9 | 9 |
| 201 | 54 | 18 | 21 |
| 202 | 4 | 0 | 0 |
| 203 | 6 | 1 | 1 |
| 204 | 10 | 9 | 9 |
| 205 | 40 | 32 | 37 |
| 206 | 24 | 23 | 26 |
| 207 | 2 | 2 | 3 |
| 208 | 12 | 11 | 11 |

164 distinct hashed candidates, 126 distinct operand references, 37 selected imported API reference records. SQLite integrity and foreign-key checks passed; deterministic rebuild byte-identical. Database SHA-256: 1b77c19fc663dc6d61fd6131b49ae91c9ebc0c4d949c1896ec3fb2a1786149a3. No executable or asset distribution.

## Prior movement notes and next evidence

Existing [controller movement notes](P1_CONTROLLER_MOVEMENT.md) and private pending notes retain historical claims. V2 direct reference lookup independently confirms two analog-consumer callers, two dispatcher callers, the descriptor parser and each identified geometry fallback candidate, and IAT 0x4cc5cc = MSVCRT strncmp. This is call/linkage corroboration, not verified vehicle identities, physical controls or behavior. Legacy 211G/H/I headings in those notes do not correspond to the current POV/force-feedback checklist.

Next, after P2 baseline tests: use bounded observation of the existing application/provider APIs with matched elapsed time, hardware/software render paths and inputs, record actual outcomes, and identify compatibility discrepancies. No proprietary gameplay reimplementation or speculative balance changes. Research candidate indexing, exact ABI mapping and actual runtime equivalence are separate milestones. No full P1 behavioral-research completion claim until the open mappings and observations are resolved.
