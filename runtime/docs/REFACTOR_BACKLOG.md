# Mechanical modularization backlog

- [x] M1: compact active handoffs, preserve historical documents in indexed parts; extract P1/P2 checklists.
- [x] M2: registry dispatch further decomposed: 329 original match arms routed to 357 inline helpers (including 28 surface slots), 32 handler files <=500 lines and 369-line exhaustive invoke. Static body equivalence and enum coverage checked; compile/performance pending.
- [x] M3: d3d2.rs split into 15 fragments, root 32 lines, largest 499 lines; local compile pending.
- [x] M4: AVI, audio, VFW and GPU C split; all fragments <=500 lines; local compilation pending.
- [x] M5: native image, PE, live, frontend and main split into <=500-line fragments; local compilation pending.
- [x] M6: split native-memory SEH, menu geometry, boundary and assembly templates. Explicit exceptions: indivisible 875-line menu-button assembly, 565-line captured boundary method. Local compile pending.
- [x] M7: oversized native provider/HUD/menu regression modules extracted to <=500-line fragments.
- [x] M8: research docs over 500 lines split into indexed parts; shorter documents retained.
- [x] M9: larger diagnostic artifacts indexed in place to preserve paths.
- [x] M10: manual audit_source_sizes.py with --check and permanent policy; two exact-path, non-growing exception caps; no CI.

Additional pass: image.rs reduced from 617 lines to 450 by extracting its 168-line guest-memory regression module (exact reconstruction). Full remote size audit completed; local execution still pending.

Source changes must preserve public interfaces, cfg gates, dispatch order, ABI, scheduling, behavior and tests. Compile locally before treating a source refactor as validated. P2 stays at 83.3%; resume 195E after modularization.

Final remote audit: all 327 tracked source/documentation files at 6a44c1a were read with matching blob IDs; two registration tables exceeded the 500-line target and an extra trailing blank line exceeded the captured-boundary cap. Both registration tables now use ordered, expression-only include arrays (Rust 2021 array iteration; exact tuple text/order preserved), and the blank line was removed. The two approved exceptions remain 875 and 565 lines. Static include-path checks passed; local compile, tests and FPS validation remain pending.
