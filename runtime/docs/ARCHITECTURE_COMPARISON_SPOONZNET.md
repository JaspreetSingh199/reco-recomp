# Recoil architecture comparison: sp00nznet vs runtime/v0-bootstrap

Date: 2026-12-22
Comparison basis: public `sp00nznet/recoil-recomp` source at its `main` branch and this repository's `runtime/v0-bootstrap` source. This is a source-level architecture comparison, not a build or runtime validation.

## Executive finding

The two projects execute Recoil through materially different execution models.

- **sp00nznet:** static recompilation. It catalogs guest functions, lifts them to generated C, and runs those bodies in pcrecomp's 32-bit `native32` host. Its host binds the game's imports to native Windows modules and pcrecomp's graphics/input/audio layers.
- **Our branch:** dynamic PE32 guest execution. It maps the PE and interprets x86 instructions in Rust, dispatching imported calls through explicit guest-address providers and runtime-owned state.

This is not a small implementation gap. The upstream project's success does not mean its runtime can simply be dropped into our interpreter. The two execution models have different contracts, register/stack ownership, callback dispatch, memory access, and host ABI assumptions.

## Evidence inspected

### sp00nznet/recoil-recomp

- `README.md`: describes 6,850 catalogued functions (95.3% of .text), 4,549 lifted bodies plus 2,301 alias stubs, zero lift errors, zero unimplemented instructions, and zero unresolved imports in its reported build.
- `run_lift.py`: invokes pcrecomp's `drive32.lift_image` over the retail PE using `work/functions.json`, emits generated function declarations and a dispatch table, and records lift statistics.
- `src/runtime/host.c`: a 32-bit host linked at `0x60000000`; maps the guest Recoil image at `0x00400000`; runs lifted C; binds imports to real Windows/game DLLs and pcrecomp components. It contains game-specific host adaptations such as guest module identity, command line, game-folder/CD-drive responses, test input and frame capture.
- Graphics path: DirectDraw 2 / Direct3D 2 interfaces are answered through pcrecomp `gpu3d/d3d6` on D3D11.
- Movie path: the README reports the game's shipped Indeo 5 codec installed process-locally.
- Reported status: intro, main menu, New Game, briefing and a first mission with scripted movement on WARP in a VM. The README explicitly says real-GPU human play has not yet been tested.

### Our runtime/v0-bootstrap

- `runtime/src/cpu.rs`: a Rust x86 interpreter with an explicit `CpuState`, guest stack/TEB/CRT/heap memory regions, instruction decoding and guest-step execution. The file itself describes the interpreter as a deliberately small bootstrap interpreter, not yet a general-purpose 80386 emulator.
- `runtime/src/dispatch.rs`: a fail-closed boundary for guest IAT calls. Provider bindings use synthetic guest trampoline addresses and explicit calling-convention/argument-frame metadata; host pointers are not directly exposed as guest addresses.
- `runtime/src/main.rs`: PE analysis, import audit, provider registry setup and boot-probe CLI.
- `runtime/docs/RETAIL_MENU_BOOT_PATH.md`: documents the statically recovered AVI-failure-to-menu fallback and the required natural guest event path. It explicitly states that menu boot is not runtime-verified.
- Latest supplied 10M-step probe: MFC/application initialisation and default-screen setup reached; DirectDraw primary surface and splash framebuffer created; current screen index remained `0xffffffff`; no observed enqueue/acceptance of the retail menu candidate `0x004f3e70`. The manager loop around `0x00442D3D` dominates execution. The CD-mounted run produced a byte-identical framebuffer; Wine reported D: as DriveType 5, volume Recoil.

## Architectural comparison

| Concern | sp00nznet | runtime/v0-bootstrap | Consequence |
|---|---|---|---|
| Guest code execution | Ahead-of-time lifted C | Runtime x86 interpretation | Not drop-in compatible; a lifter is a separate execution backend, not a provider shim |
| Function discovery | RTTI/disassembly catalog, generated dispatch | Instruction-by-instruction decode | Their catalog/lifter is the largest reusable concept and possibly tooling component |
| CPU state | Native x86 host execution of lifted C | Explicit emulated register/flags/stack state | Native callbacks and guest callbacks cross different boundaries |
| DLL/CRT/MFC | Real Windows and game DLLs through native32 bridge | Explicit provider registry, guest memory and native PE32 module support | Need compare ABI and exact module provenance before porting any provider |
| Imports | README reports zero unresolved imports in lifted host | Static imports audited and routed through registered providers | Zero unresolved is not equivalent to correct ABI or semantics |
| Dynamic APIs | Native host bridge / GetProcAddress integration | Explicit guest-side loader/provider dispatch | Dynamic resolution and COM vtables need independent parity checks |
| DirectDraw/Direct3D | pcrecomp gpu3d/d3d6 → D3D11 | Current runtime's own guest graphics/provider path | gpu3d/d3d6 is a potential separate backend integration, not a fix for manager logic |
| Window/input | native32 + shared presenter; scripted input | Guest Win32/UI/message providers | Reuse would require a stable HWND/message ownership boundary |
| Video | Process-local Indeo 5 | AVI failure intentionally used to trigger retail fallback | We are intentionally pursuing a different intro path; this is not necessarily the menu blocker |
| CD/media | Game-folder CD check adaptation; MCI CD audio remains silent without disc | Wine drive is visible; CD mount did not change captured frame | CD detection is currently lower priority |
| Validation | VM build/run automation and scripted launcher/game input | Local boot probes, trace and framebuffer capture | We need repeatable end-to-end evidence, not only successful startup |

## Portability assessment

### 1. pcrecomp `gpu3d/d3d6`: plausible isolated candidate, not yet a port

This is the most concrete subsystem worth a separate feasibility spike because it has a defined DirectDraw/Direct3D compatibility role. It does not explain the current manager loop by itself. It should only be considered after documenting:
- exported C/C++ ABI and build dependencies;
- ownership/lifetime of DirectDraw, Direct3D, surfaces, textures and device objects;
- thread and window/message assumptions;
- how guest COM vtables and callback pointers are represented;
- whether it can be hosted behind our Rust provider boundary without exposing host pointers to guest memory.

Recommendation: investigate as a separate graphics-backend adapter. Do not transplant the whole C host or assume gpu3d fixes menu progression.

### 2. Native32 execution bridge: not a subsystem shim

The upstream native32 bridge is the execution foundation for lifted code and native callbacks. Reusing it would effectively introduce a second runtime and change the project's execution model. It is not a sensible isolated port into the current interpreter.

Recommendation: treat as an alternative backend architecture, not a near-term provider.

### 3. Catalog/lifter: high-value research, separate milestone

The catalog + lift pipeline is the major architectural difference. It could eventually provide a second execution backend or a diagnostic oracle for selected functions. However, adding it is a significant project: function discovery, control-flow recovery, instruction lifting, alias/stub generation, generated dispatch and parity testing.

Recommendation: first build a small proof-of-concept that lifts a limited, well-understood function subset and compares its behavior with interpreter execution. Do not replace the current runtime based on headline counts alone.

### 4. Game-specific host adaptations: useful reference, not direct copy

The upstream host's guest identity, game folder, CD-drive and command-line adaptations are useful behavioral references. Our current runtime already has explicit guest module/command-line and provider concepts. Compare semantics and tests rather than copying the C implementation.

### 5. Indeo/video: defer

Upstream's successful Indeo path is a real capability difference, but our documented retail fallback deliberately uses AVI open failure to let the game's own null-controller path enqueue the main-menu candidate. Since our latest trace never observed that gate, first determine why execution remains in the manager loop. Do not add video decoding until evidence says it is required.

## Recommended next work, in order

1. **Instrument the manager loop at the exact decision points**: resolve `[0x004CC64C]`; log its call target, arguments and return at `0x00442D49`; log the vtable callback target at `[ESI]+0x64` and its return at `0x00442D56`; log `[0x0056AA28]`; capture `0x00443140` return at `0x00442D81`. Sample bounded records rather than flooding logs.
2. **Compare the upstream and our implementations of the exact APIs reached by that call path.** Only port or implement a subsystem if the trace identifies a concrete semantic gap.
3. **Separately inspect pcrecomp gpu3d/d3d6 integration feasibility** behind a narrow graphics adapter; no production integration until ABI/lifetime requirements are understood.
4. **Keep the lifter as a strategic alternative**, but do not conflate its work with fixing the current interpreter.
5. Continue to preserve the natural AVI fallback/menu event path. No forced screen index, synthetic event, or direct menu callback.

## Non-goals / safety

- No changes to `main`.
- No CI until 2027-01-01.
- No claims of menu/gameplay boot without actual framebuffer and input evidence.
- No code copied from sp00nznet or pcrecomp as part of this comparison.
- No build/test/runtime validation was performed for this document.

## Conclusion

The evidence does not currently justify porting the entire upstream runtime. The immediate blocker is still an unresolved application-level manager path in our guest execution. The highest-value next step is a narrow trace of the manager's indirect callback and then an API-by-API semantic comparison against the upstream host. In parallel, pcrecomp's D3D6 backend is worth an isolated feasibility investigation; it is not a demonstrated cause or fix for the current menu stall.
