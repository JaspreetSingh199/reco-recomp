# Recoil preservation knowledge base — 2026-12-28

This is the current cross-project index and direction, not a claim of complete reverse engineering. Continue on **work/discovery-shadow** using the existing custom launcher and runtime. Preserve the direct native i386 startup branch as research only; do not make it a prerequisite for gameplay.

## Evidence labels
- **V**: verified by identified observation or test (historical unless called fresh); **S**: inspected source or source-derived documentation, not execution; **U**: implemented but not validated at cited revision; **I**: inference or reported but not independently substantiated; **P**: proposed; **A**: abandoned/shelved as an active direction. A test pass is not game parity.

## Pinned inputs
| Repository | Branch | Audited HEAD |
|---|---|---|
| reco-recomp | work/discovery-shadow | `d259c52cb73ad256c46f3226e8c496bd2fdb6740` |
| reco-recomp | runtime/v0-bootstrap | `43673b4deacaa70972033acf483ccbd3cf051da2` |
| reco-recomp | work/native-x86 | `9c7438b351be09498e1276c4690732c9fa1b3e89` |
| reco-1999 | research/reco | `5231f5515e73665bf6494450ac406e179b42c77f` |
| reco-1999 | research/local-ai | `07c854f17c488eb8dd293752142efb8c045ce585` |

No branch except work/discovery-shadow is modified. The historical native-x86 branch was based on the shadow snapshot; do not merge it wholesale. Read the source index before mining prior research.

## Read in order
1. [Direction and decisions](01_DIRECTION.md)
2. [Game and asset evidence](02_GAME_ASSETS.md)
3. [CPU execution and recompilation](03_EXECUTION.md)
4. [Compatibility and startup](04_COMPATIBILITY.md)
5. [Graphics and rendering](05_GRAPHICS.md)
6. [Launcher, input, audio and video](06_LAUNCHER_INPUT_MEDIA.md)
7. [Validation and next work](07_VALIDATION.md)
8. [Pinned source and research index](08_SOURCE_INDEX.md)

## Boundaries
User supplies a legitimately acquired installation. No retail binaries, game assets, generated derivatives, media impersonation, bypass, or extracted content in distribution. Respect upstream licenses; do not alter the installation. Preserve interpreter, software mode and working launcher. No main, no force pushes, commits end [skip ci]. Audio/video, Android and general modding are deferred; eventual texture replacement is narrow scope. This pass was docs-only; no builds or runtime tests. Historical descriptions in handoffs remain useful evidence but superseded priorities must not direct future work.
