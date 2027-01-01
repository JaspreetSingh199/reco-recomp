## Material initialization checkpoint

Provider relocation validated locally: 700 tests passed, release build succeeded, retail EnumDevices, CreateDevice, CreateViewport, AddViewport, SetViewport2 and SetCurrentViewport reached success. CreateMaterial returned E_NOTIMPL and retail aborted. Commits 8c629d2 and a9bc979 add Material2 object storage, COM publication, Set/GetMaterial, logical GetHandle and viewport background state, plus fifth provider range at 0x7ffe_1500 and dynamic traps from 0x7ffe_1600. Uncompiled and untested. Material handles currently logical object IDs, background color not yet applied to GPU clear, lifetime and ABI need validation. Re-run GPU feature tests and direct hardware trace. Software remains default; no retail assets distributed.


Material release build succeeded (50 warnings); test result not yet read because tail used recoil-tests.log4. Retail CreateMaterial, SetMaterial, GetHandle and GetCaps succeeded, then SetRenderState(29,0) failed. Commit 376a314 corrects viewport SetBackground/GetBackground slots 8/9 and stack sizes (prior code erroneously wrote through material handle), accepts disabled specular only, and adds regression coverage. Rebuild and replay; GPU background clear and enabled specular remain unsupported. Software default unchanged.


## Shade mode checkpoint

5d14566 validated: 701 tests passed, release built, retail SetBackground uses correct two arguments and disabled specular succeeds. Next failure at 0x004aa070 is SetRenderState(9,1). d56a263 implements flat/Gouraud state and expands flat triangle lists/strips/fans with first-vertex colors, preserving winding and UVs, adds regression test. Uncompiled; expansion limited to 65535 vertices and flat fog/specular parity not established. Rebuild and replay with chained commands. Software default unchanged.


## Texture blend batch

ea69877 and de44f847 extend state 21 and the matching Rust/C GPU ABI and shader for legacy texture blend modes 1,2,3,4,7,8. State roundtrip test added. Flat shading and this batch remain uncompiled. Shader alpha semantics and existing texture tests need validation; modes 5/6 rejected, material clear and remaining states pending. Software default unchanged. Expected 703 tests if all compile.


## Material lifetime and clear batch

794ae28 retains materials in device handle tables and viewport backgrounds; 8ecd229 and fea0991 implement full-viewport combined color/depth Clear before geometry, material diffuse RGBA conversion and GPU clear-color ABI. Partial rectangles, independent depth/color clears and mid-scene clears remain unsupported; backend still recreates targets and clears each scene. All changes after 5d14566 remain uncompiled/unvalidated. Expected 704 tests. Software default preserved. No retail assets distributed.


## Legacy render-state batch

299876f and 764fbde add neutral legacy states (2,4,5,6,8,11,12,13,16,30,33,39,40), state 26 GPU dither toggle and regression coverage. Restore default texture modulation RGBA (mode 4) to preserve previous shader behavior. Non-neutral unsupported states rejected. Dither effectiveness on RGBA readback to RGB565 not verified. All changes after 5d14566 remain uncompiled; expected 705 tests. Next audit texture publication and retail presentation. Software default unchanged.


## Hardware launcher and publication checkpoint

6f150e0 adds opt-in --hardware to play_recoil.fish, separate build cache and explicit feature/env activation; software remains default. e00fbb8 adds null output checks, stale cache retirement and texture handle rollback on failed guest publication. Existing EndScene RGB565 transfer is the presentation bridge; retail presentation not validated and persistent target/partial clear limitations remain. No new tests in this batch; expected 705, last verified 701 at 5d14566. All later changes need consolidated build/test and retail replay. User-supplied legitimate installation required; no retail assets or binaries bundled.


## Retail texture loading checkpoint

User confirmed hardware launcher builds and reaches Texture2 Load/GetHandle/Release successfully in windowed and fullscreen. Next blocker at 0x004a8388: DDBLT_DEPTHFILL 0x02000000. 14f8a49 implements synchronous packed depth fill, validates ZBUFFER caps and DDBLTFX size, reads fill union at offset 80. Not yet compiled/tested; GPU depth remains independent of guest depth surface, so nondefault depth synchronization remains pending. Software launcher also built; gameplay not confirmed by log. No consolidated test count supplied.


## Hardware main menu reached

User screenshot and log at c60daf3 confirm hardware launcher compiled, depth fill passed and retail main menu displayed with blue background defect. Crash after menu at 0x0042eef5 SystemParametersInfoA 0x61 (SPI_SETSCREENSAVERRUNNING). ccb3158 accepts guest-local screensaver running notification and supports GET/SETSCREENSAVEACTIVE preference, without host settings changes. Running notification is acknowledged only. New patch uncompiled; mission gameplay and GPU triangle output not yet proven. Investigate blue background after boot progression.


## Mission loading texture checkpoint

9fc47b3 compiled and passed menu transition; loading fails at 0x004aa4b7 Texture2 Load unsupported packed layout. 94df58b generalizes contiguous disjoint 16-bit RGB(A) masks, same-size conversion, GPU snapshot decoding and diagnostics; adds conversion regression test. Actual rejected format unknown until replay. Resizing, indexed formats and keyed alpha remain unsupported. Blue menu background persists. No compile/test of new patch yet.


## Campaign draw submission checkpoint

fc77190 built and reached campaign 1 briefing (Island Storm); screenshot shows blue background and incomplete briefing text. Texture load passed. Triangle fan submission succeeds, point list at 0x004acc98 fails. 2d44d22 and 600a9b8 implement TL point/list/strip line primitives, count validation, flat line expansion, GL mapping and one-pixel point size; point regression added. Uncompiled. EndScene/present and gameplay not yet proven. Blue background remains unresolved.


### 2026-12-27 hardware presentation checkpoint
User observed static window despite 1095 successful EndScene calls (~3.2 scenes/s), CPU 96.4%. EndScene flushes GPU readback into registered target; interactive loop reads primary. Commits 4eea5c55, 14eb8170, 3d1a5ec5, 47ea317d add D3D2_FRAME (GPU RGBA hash, target, primary, draw count), WINDOW_FRAME (BGRA primary hash, once/sec), retain errors and disable verbose per-call tracing by default in hardware launcher. Explicit RECOIL_DDRAW_TRACE=1 or RECOIL_DDRAW_METHOD_TRACE=1 enables verbose tracing. Hashes use different pixel layouts and cannot be directly compared; compare changes within each stream. Next: pull and run hardware launcher, inspect both markers, identify target-to-primary transfer or unchanged GPU output. No rendering semantics changed; compilation and tests pending. Preserve software mode and legitimately acquired user-supplied installation; no retail assets/binaries or ownership bypass. Never touch main; [skip ci].


### Black GPU output follow-up
Retail GPU hash 30e41dc5 matches uniform opaque black 640x480; primary ac44f955 static while draw counts vary 426–463. af7183b4/be101790 import uniform attached 16-bit depth clear into GLES clear (fallback 1.0), log D3D2_RASTER clip, vertex bounds, depth clear, state tuples (depth, GL comparison, cull, alpha test, blend), colored pixel count. 910d4d63 passes explicit RECOIL_D3D2_DIAGNOSTIC=depth/cull/all through launcher; all disables fragment rejection and textures and forces magenta, diagnostic only. Normal run first; then depth/cull/all if black. No full depth synchronization or confirmed fix yet; compilation/tests pending. Preserve software and ownership constraints.


### Hardware composition checkpoint
Normal launch validates uniform depth clear 0 with GL_GEQUAL 518; GPU colored pixels ~307150 and both GPU and primary hashes change. User still sees Island Storm briefing; draw counts vary 199–627. Diagnostic all launch faulted before D3D2 at 0x004bfe63, do not infer raster failure. 8790b701 captures local GPU PPM every 60 scenes, cbf3609c traces primary Blt/BltFast/Flip source/rect/caller, 34664727 enables both via RECOIL_CAPTURE_DIR. Run normal hardware with capture dir outside repo, inspect latest GPU image and PRIMARY_COPY trace. No composition semantics changed; compilation pending. Do not commit retail-derived captures. Preserve software and ownership constraints.


### Presentation isolation
User reports GPU captures show mission, window still briefing. PRIMARY_COPY confirms repeated full-size Flip from 0x60bfa118 to 0x60b64010 caller 0x004a9bd8. 8f27b8d2 switches hardware-only SDL presentation to direct window surface with opaque blit and aspect fit; software retains renderer. e3465b42 captures final BGRA window input as RGB PPM every 60 presentations. c38358a8 forwards RECOIL_SDL_RENDERER=1 to select old path. Test normal hardware with RECOIL_CAPTURE_DIR=/tmp/recoil-capture-new, compare window and GPU captures; if direct surface fails use old path. Hypothesis not validated; direct surface mouse coordinate scaling may differ on resize/fullscreen. No compilation or runtime validation yet. Never commit captures.

## Hardware presentation validation after 1e21ce1

Confirmed HEAD `1e21ce1`. The normal hardware launcher opened its SDL
window on the local desktop. Captured X11 startup showed the Game menu,
and 46 focused Direct3D, DirectDraw and live-input tests passed. The
existing `/tmp/recoil-capture-new` evidence includes changing final
window-input captures, though its last image is the New Game screen and
does not establish a visible Mission 1 frame.

A temporary local test build routed the established replay through the
interactive DirectInput provider. After using the hardware launcher to
build, the identical binary was run with the standard test-only replay.
It advanced through menu input, then stopped at `0x004a9b48` because
`recoil_d3d2_target_create` reported `EGL context creation failed (0x3002)`.
The local run log is `/tmp/recoil-presentation-direct/run.log`. It did
not reach GPU draws or the mission checkpoint, so this attempt cannot
compare mission pixels with the actual window. No frame or rendering
correction is claimed. Temporary source and launcher changes were
restored. The hardware executable built during this test contains those
temporary changes and must be rebuilt before normal use.

Next isolate which EGL creation or `eglMakeCurrent` call reports
`EGL_BAD_ACCESS`, including existing displays and thread/context ownership.
Then compare actual visible window pixels with both GPU and primary
captures during the same mission frame. Confirm keyboard, mouse and
movement after presentation works. No retail captures were committed.

## Hardware Mission 1 actual desktop validation

An X11 synthetic probe reproduced `EGL_BAD_ACCESS` at
`eglMakeCurrent` after presenting with the default SDL surface, then
created the same offscreen target successfully with SDL framebuffer
acceleration disabled. The hardware X11 launcher now requests an
unaccelerated window surface for both presentation modes. Wayland
retains its SDL framebuffer configuration. The EGL target preserves
the calling thread's previous EGL client API and binding across
creation and drawing, and target teardown leaves display lifetime
alone. The synthetic probe passed on X11 and Wayland with both SDL
presentation modes after the fix.

The deterministic X11 replay entered Island Storm using an isolated
local test binary. The normal release launcher then reproduced the
result with no replay or guest command injection. Reproduction with
local captures:

```fish
env SDL_VIDEODRIVER=x11 RECOIL_CAPTURE_DIR=/tmp/recoil-egl-normal \
    fish runtime/tools/play_recoil.fish --hardware
```

Select Game > Start, New Game, enter a player name, select Start and
wait through the loading screen. Space advances the intro camera. The
normal run rendered and read back 48 GPU scenes and closed with exit 0. Actual desktop captures showed the scripted dock
view, the player camera and the HUD. The nearby final framebuffer
capture shows the same composed gameplay, and GPU readback shows the
underlying 3D scene. These were asynchronous samples. Local evidence
is under `/tmp/recoil-egl-normal/` (`compare.png`, `mission-*.ppm`,
`window-*.ppm`, `gpu-*.ppm`) and `/tmp/recoil-egl-normal-state/` (log).
The earlier deterministic comparison is `/tmp/recoil-egl-cpu/compare.png`.
Keep the retail-derived captures local.

Release build and focused tests passed (37 D3D2, 9 DirectDraw, 1 live
input). The software launch configuration retains its existing SDL
renderer choice. Full Wayland gameplay and isolated tank displacement
were not verified. Menu blue background and briefing artwork fidelity
remain outside this fix.

## Hardware Mission 1 release performance on X11

The same player-camera replay was run on AMD Radeon Renoir with Mesa
radeonsi, confirmed by an offscreen EGL readback test on the desktop.
Each run measured 12 successful hardware scene-to-primary flips after
12 warm-up scenes. The profiling clock covers the interactive loop,
including conversion and SDL. GPU draw time is host submission time.
Synchronous readback includes the GPU work it waits for. “Guest” is
dispatch time after subtracting measured D3D2 and DirectDraw phases,
so it includes remaining provider work.

| Build | FPS | Frame ms | Guest ms | D3D2 submit ms | EGL target ms | Upload ms | Draw ms | Readback ms | RGB565 transfer ms | Flip ms | Window conversion ms | SDL ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 837b5a3 baseline | 2.268 | 440.93 | 352.36 | 13.22 | 2.91 | 22.47 | 0.72 | 0.59 | 0.65 | 0.11 | 36.21 | 10.77 |
| RGB565 and SDL | 2.490 | 401.64 | 340.65 | 12.92 | 2.99 | 22.88 | 0.71 | 0.62 | 0.73 | 0.12 | 10.24 | 8.93 |
| EGL and texture reuse | 2.583 | 387.22 | 358.58 | 2.68 | <0.01 | 2.48 | 0.39 | 0.50 | 0.64 | 0.12 | 11.36 | 9.03 |
| Guarded byte fetch | 2.803 | 356.77 | 334.68 | 2.33 | <0.01 | 2.19 | 0.37 | 0.38 | 0.57 | 0.11 | 9.23 | 6.16 |

A final repeat with separate timings for all DirectDraw rectangle
copies measured 2.610 FPS (383.07 ms/frame), with 357.31 ms in guest
dispatch, 0.12 ms in Flip and under 0.01 ms in other host blits. The
final range is 15–24% above baseline. The isolated speedup from the
byte-fetch change varies with guest workload and run-to-run timing.
Common packed texture snapshots are reused only after checking the
current guest bytes and layout. A changed surface gets a new immutable
snapshot, preserving previously queued draws. The target is retained
on its creating thread and resized on demand. It clears color and
depth each scene and preserves the previous EGL binding. The byte-fetch
fast path applies to flat, unpaged code and checks current backing and
execute permission. Paged and nonflat accesses retain the existing
path. Per-scene logging is opt-in through `RECOIL_PRESENT_TRACE=1`.

To profile a local installation without replay injection:

```fish
env SDL_VIDEODRIVER=x11 RECOIL_HW_PROFILE=1 fish runtime/tools/play_recoil.fish --hardware
```

Start Island Storm, advance the intro, and read the `HW_PROFILE` line
in the launcher log. The local deterministic comparison used
`/tmp/recoil-hw-perf/run.sh`, isolated replay-enabled binaries and
the same existing Mission 1 input sequence for each run. The committed
launcher uses live input. Actual desktop frames before and after a
live Up hold show the tank moving toward the road in the final build.
See `/tmp/recoil-hw-perf/cpu/movement.png` and the run logs under
`/tmp/recoil-hw-perf/`. Keep all retail-derived frames local.

The hardware release build, software-feature compile check and 70
focused fetch, decoder, paging, D3D2, DirectDraw and live-input tests
passed, including the changed-texture snapshot and GPU cache tests and
exhaustive RGB565 conversion. All 38 D3D2 tests also passed on the desktop
Radeon EGL driver. Guest interpreter and remaining provider
work dominate. More GPU or SDL tuning has limited upside at these
timings. The next CPU investigation should use a current hardware-run
host profile to separate instruction dispatch from emulation helpers
and HLE work before pursuing broader optimizations.

## Execution architecture and native block experiment

Reviewed the earlier pcrecomp static C lift, its Windows native32
bridge and the Linux HLE plan at `c39e2a4`. Selected a tiered dynamic
backend as the most promising path to reuse the Rust interpreter's
memory, x87, thread, fault and provider contracts while removing
dispatch overhead in hot blocks.

The Linux x86-64 `native-block-poc` feature runs in the test harness.
It validates and encodes up to 32 register/immediate instructions
through iced-x86, with a private RW-to-RX mapping. Differential tests
passed on registers, flags, EIP, instruction count, memory and
conditional branch boundaries. Writes, execute permissions, segment
limits, paging, debug state and instruction budget are covered by
guard tests. Core native timings were 3.0–4.1 ns per synthetic block.
Checked native timings were 187.8–392.4 ns against 565.5–844.3 ns for
the existing interpreter (2.15–3.01×). Cached decoded blocks were
198.4–479.7 ns with the same checks. Results and commands are in
[the execution backend decision](../docs/EXECUTION_BACKEND_POC.md).
The measured Mission 1 baseline remains 2.61–2.80 FPS.

Next sample the actual guest mix and quantify block coverage. Before
integrating with retail execution, audit executable mapping generations
and write invalidation, preserve exact scheduler budgets and add
memory/branch side exits with precise exceptions. Keep x87 and host
API calls on the interpreter until their respective boundaries are
differentially verified.

## Interactive executable-page and native-tier checkpoint after f3664a7

The same bounded X11 Mission 1 workload now counts completed guest
updates at `0x0042f82e`. Earlier `HW_PROFILE` lines in this batch
counted hardware scene flips and included some intro frames. Use
`HW_UPDATES` for the gameplay comparison. The final build aligns the
CPU/GPU phase window to gameplay updates and reports scene count
separately.

| Interactive build | Updates | FPS | p50 ms | p95 ms | p99 ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Current interpreter baseline | 12 | 2.809 | 346.62 | 387.97 | 387.97 |
| Page-cached fetch | 12 | 3.127 | 318.97 | 329.12 | 329.12 |
| First guarded native tier | 12 | 2.694 | 360.37 | 417.30 | 417.30 |
| Filtered entry and keyed copy | 12 | 3.039 | 327.88 | 342.99 | 342.99 |
| Final tier with page-transition lookup | 24 | 2.912 | 335.37 | 405.01 | 409.61 |

The baseline sample contained 1,685 guest EIPs. About 29.5% were x87,
28.3% explicit-memory instructions and 12.5% control transfers. These
are instruction samples. The hottest group was the counted RGB565
keyed-copy loop at `0x0048f8f4`; another hot group was the stack probe at
`0x004c610c`. The final tier retired 13,384,208 translated instructions
out of 62,971,360, including 2,985,158 in the keyed-copy translation.
The final phase sample measured 315.49 ms per update in guest and
remaining provider work, 2.93 ms D3D2 submit, 2.08 ms upload, 0.43 ms
host draw submission, 0.53 ms synchronous readback, 10.20 ms window
conversion and 9.70 ms SDL presentation. Readback can include GPU
completion time. Broad native entry still loses to the fastest observed
fetch-only sample. The samples are short and the final one is longer;
they establish an incremental gain and remaining cost, not 30 FPS.

Primary PE backing bytes and section permissions are encapsulated in
the production mapper. Successful guest and loader writes invalidate
affected tracked pages, while live instruction fetch can read the
current bytes without retaining decoded data. Relocation discards the
tracking identity. Translation requires eligible flat unpaged code and
falls back on guest RAM overlays, debug or interrupt conditions, short
scheduler budgets and unsupported operations. The keyed loop checks
segment and heap spans and preserves forward overlap ordering,
integer flags and retired counts.

Use the normal launcher, select and start Island Storm, then advance
the intro camera. Local deterministic A/B scripts and raw logs are
under `/tmp/recoil-hw-perf/`.

```fish
env SDL_VIDEODRIVER=x11 RECOIL_HW_PROFILE=1 RECOIL_HW_FRAMES=24 \
    RECOIL_NATIVE_BLOCKS=fetch fish runtime/tools/play_recoil.fish --hardware
```

Use `RECOIL_NATIVE_BLOCKS=1` for translated execution, and optionally
`RECOIL_HW_MIX=1` for sampled guest EIPs. The default remains the
interpreter. Local X11 frames at
`/tmp/recoil-hw-perf/tier-checkpoint.png` show live Up-key movement on
the first tier and player views on the filtered and final tiers. Retail
captures stay local.

Targeted native differential, page-generation, instruction-fetch,
decoder, paging, x87 and D3D2 tests passed. The software feature
configuration compiled. Prioritize a narrower entry strategy and
checked memory/x87 decode reuse based on actual instruction cost.
Presentation and GPU submission remain secondary to guest execution.


## Native rejected-candidate cache checkpoint

Commit `962eb994253bed6028a377fea6cf968d96842508` skips repeated native candidate filtering and full stamp acquisition for previously rejected hot candidates while their executable-page generation remains current. This shortcut only returns to the interpreter; successful translations retain all existing checks. Added regression `native_cache_rejected_candidate_retries_after_code_write` to verify a rejected MOV/NOP sequence becomes eligible after a guest code write. Compilation, tests and gameplay A/B remain pending on the local machine. Fetch-only remains the fastest measured mode (3.127 updates/s); final prior native tier 2.912 updates/s. No performance gain claimed for this patch. Next run focused native tests and compare fetch-only versus native with identical update windows; pursue checked memory/x87 decode reuse next. Preserve software mode, user-supplied legitimate game installation and upstream licensing. Never touch main; every commit ends [skip ci].


## Native candidate classification reuse

User local validation of 962eb99: six native tests passed, zero failed, one timing benchmark intentionally ignored. Commit 8ed9678 reuses positive candidate classification on unchanged code generations and limits cold opcode classification to two bytes. Live CPU stamp acquisition and translation eligibility remain unchanged; full bytes are still required for compilation. Existing code-write and scheduler differential tests cover the changed path. New patch not compiled or benchmarked here; compare with fetch-only 3.127 updates/s before claiming improvement. Checked memory/x87 decode reuse remains pending. Preserve legitimate user-supplied installation, upstream licensing and software mode; no retail assets or ownership bypass. Never touch main; [skip ci].


## Simple ModR/M decode fast path

Commit 0841c59 adds a bounded fast path for flat unpaged 32-bit register and base-only ModR/M forms. Retains checked byte fetch and cursor advance; excludes SIB, displacement, address override and wrapping cases. Effective addresses use live registers and existing downstream segment/memory checks. This is a decode shortcut, not a persistent decoded cache or native x87 implementation. Validate alongside 8ed9678 using native_block, modrm, decoder_, x87_ and paging tests before measuring performance. No compilation or speedup claimed yet. Preserve software mode, legitimate user-supplied game and upstream licensing; never touch main; [skip ci].


## Persistent operand expression cache

User reported final paging batch 11/11 passed after 0841c59; earlier filters inferred successful from stop-on-failure loop. Commits e20693a and 964ea3f add a lazy 1024-entry direct-mapped cache of base+disp8/disp32 ModR/M expressions, restricted to flat unpaged 32-bit executable primary PE pages, no stack overlays, no SIB or address override. Cache hits require current code generation, CS limit and instruction-length checks; effective addresses use live registers and existing memory checks. Added modrm_cached_displacement_uses_live_registers_and_code. Shared decoder benefits eligible x87 memory forms, but no full x87 cache or native x87 yet. Local compilation and tests pending; compare release fetch-only/native after validation. No measured gain claimed. Preserve software mode, legitimate user-supplied game, upstream licensing; no retail assets; never touch main; [skip ci].


## SIB operand expression cache

90d0445 extends cached expressions to optional base/index, scale and default segment, including SIB and absolute disp32. Live register arithmetic wraps as before; existing code generation, instruction length, segment and overlay guards retained. Added modrm_cached_sib_matches_uncached_addressing covering four forms and changed registers. Previous local paging batch 11/11 passed, preceding filters inferred successful from stop-on-failure loop. New patch uncompiled/unbenchmarked; run focused tests and compare gameplay before expanding further. Dedicated x87 decoding/native execution remains pending. Preserve user-supplied legitimate installation, upstream licensing, no retail assets, main untouched, [skip ci].


## Bounded native block chaining

Commits b955658, 495e89d, 83597b2 implement bounded chaining of up to 15 additional already-compiled register blocks after normal entry, within existing scheduler budget. Stops at mission update marker, cache miss, stale generation or eligibility failure; no new compilation or memory translation on chained edges. Added loop budget/code-write regression. Local compile/test and scheduler audit pending; no performance gain claimed. Prior chat reported fetch-only 3.783 updates/s and native 2.812, not independently rechecked here. Next validate chaining, then native memory/x87 coverage. Preserve interpreter and renderer, legitimate user-supplied installation, upstream licensing, no retail assets. Main untouched, [skip ci].


## Guarded heap MOV tier

1c68f00 and e678d6e add cached unprefixed 32-bit MOV load/store with live base/index/scale/displacement, DS/SS checks and heap-only backing; other regions fall back. Chained register blocks reacquire live CPU code stamp. This is predecoded Rust execution, not emitted native memory machine code. Differential SIB load/store and unbacked fallback test added. Prior chaining tests user reported 7 passed, 1 ignored. New tier compile/test and benchmark pending; single-instruction entries may cost more than interpreter, do not claim speedup. Next audit heap backing precedence and alignment semantics, then batch memory operations and x87. Preservation only, user-supplied legitimate installation, no retail binaries/assets, respect licensing. Main untouched, skip CI.


## Heap MOV batching

ce084b6 batches up to 32 consecutive recognized heap MOV instructions within same stamped code span and scheduler budget. Each operation retains live address/segment checks and precise partial exit; stops at gameplay marker. Regression covers dependent load, unbacked second access and budget exit. User reported previous tier 8 passed, 1 ignored; new batch untested. Still predecoded Rust, not machine-code memory emission. Benchmark before expanding; heap precedence/alignment audit remains pending. No retail assets bundled, legitimate user-supplied installation, preservation and upstream licensing. Main untouched, skip CI.


## Canonical RAM MOV and mixed chaining

User confirmed 9 passed, 1 ignored at 9bc43e1. DeepSeek unavailable; resumed remote source work. 6f02c08 switches MOV backing to GuestMemory backed_slice/write_slice, preserving low/stack/TEB/CRT/heap precedence, rejects cross-page and paged accesses, allows cached MOV blocks on chained edges, synchronizes fetch page hint. Added stack differential and cross-page fallback regression; updated unmapped fixtures. Local compile/test and equivalent gameplay A/B pending. No measured speedup. Mixed chaining is not fused native code. Audit remaining instrumentation and x87 before expansion. Preservation, legitimate user-supplied installation, no retail assets, respect licensing; main untouched, skip CI.


## Direct native i386 pivot

Active experiment branch work/native-x86, forked from work/discovery-shadow. Preserve interpreter baseline. Latest reported fetch-only 3.897 updates/s vs native tier 2.623; workloads differed, no causal attribution. First synthetic freestanding Linux ELF32 probe runtime/native32/probe.S exercises actual i386 execution, indirect stdcall import, stack cleanup and x87. Build with as --32 and ld -m elf_i386; run locally. Not a PE loader or game boot yet. Next implement isolated 32-bit process PE mapping with checked relocations and section permissions, FS/TEB and ABI thunks; design IPC or in-process i686 provider integration after auditing existing provider coupling. No retail code/assets bundled; user supplies legitimate installation; respect licensing. No main changes, skip CI. Local validation pending.


## Mixed-language reuse policy

User explicitly removed Rust-only requirement. Prefer existing mature components over new implementations: evaluate Wine as native i386 execution/Win32 substrate with our renderer as a replacement DLL/provider, versus standalone loader. C/C++/assembly/Rust allowed. Audit upstream license and per-file notices before importing; prefer unmodified external dependencies and narrow ABI bridges. Do not copy code until provenance, license compatibility and distribution obligations are established. Preserve interpreter as reference, legitimate user-supplied game, no retail binaries/assets. No new dependency imported or validated yet. Main untouched, skip CI.


## Native PE32 bridge checkpoint

17469bb adds runtime/tools/native_recoil.fish --probe and --baseline, original MIT C bridge and synthetic PE32 caller. Uses external Wine and i686 MinGW, separate native-wine prefix, existing installation configuration, no retail redistribution. Probe validates LoadLibrary/GetProcAddress and stdcall exports; baseline is stock Wine, not our renderer. Local tests pending. Next audit renderer/provider dependencies and extract reusable graphics core behind a narrow native COM adapter; do not claim integration before it exists. Preserve interpreter, hardware renderer, diagnostics and licensing. Main untouched, skip CI.


## Standalone native loader preflight

User approved standalone native runtime as ultimate goal; Wine only development reference. 0a0356c / 00320b2 reuse existing strict Pe and MappedImage implementations for native page protection planning, merged page permissions, reject W+X and non-executable entry page, report PE directories. Command cargo run --manifest-path runtime/Cargo.toml -- native-inspect /path/to/Recoil.exe. Unit test native_page_plan. No native mappings or guest calls yet; local compile and retail preflight pending. Next isolated i386 mapper and synthetic import/FS/TEB fixtures, then provider bridge. Preserve original renderer and interpreter, legitimate user-supplied game, no retail files, upstream licensing. Main untouched, skip CI.


## Native mapping checkpoint

85d93a8 fixes missing d3d2-prototype guard on ABI test. User confirmed native-inspect builds and retail image base 0x00400000 entry 0x004c6140 size 3969024 pages 969; page runs R/RX/R/RW/R, directories 1,2,12 only reported. Unit test result not separately supplied. 2666d29 adds synthetic i386 Linux map_probe.c: MAP_FIXED_NOREPLACE reservation at retail base, RW then RX, execute synthetic return-42 fixture, no retail execution. Build gcc -m32 -fPIE -pie runtime/native32/map_probe.c -o /tmp/recoil-map-probe; run it. Requires multilib. Next actual PE image transfer and import bridge. Preserve existing renderer and interpreter; legitimate game only, no retail redistribution, upstream licensing. Main untouched, skip CI.


## Native image transfer

User verified RECOIL_NATIVE_MAP_OK on Linux i386 synthetic mapping. New native-inspect optional output creates local RN32 package (never commit generated retail image); map_image.c validates header/page flags and maps at preferred base with final protections, does not execute entry. Local compile and mapping pending. Next import binding and FS/TEB synthetic fixtures. Preserve existing renderer/interpreter, legitimate game only, no retail redistribution, upstream licensing. Main untouched, skip CI.


## Native thread ABI checkpoint

User confirmed RECOIL_NATIVE_IMAGE_OK base=00400000 entry=004c6140 pages=969. Added runtime/native32/teb_probe.c synthetic Linux i386 set_thread_area FS descriptor, TEB self pointer and SEH sentinel reads, stdcall stack cleanup check. No retail calls. Build gcc -m32 -fPIE -pie -O0 -Wall -Wextra runtime/native32/teb_probe.c -o /tmp/recoil-teb-probe; run. Local validation pending. Next actual import inventory and ABI binding, full TEB/PEB and exception handling. Preserve existing renderer/interpreter; legitimate user-supplied game only, no retail redistribution, upstream licensing. Main untouched, skip CI.


## Native IAT checkpoint

User confirmed TEB/ABI probe passes. c81e09b adds actual retail import slot inventory to native-inspect using existing Pe::imports, checked IAT extents/alignment and VA arithmetic. f48deee adds synthetic native IAT function pointer binding and read-only protection probe. Local validation pending; actual retail IAT remains unbound. Next resolve import inventory against existing provider registry and native DLL exports; implement native ABI adapters without duplicating existing graphics. Standalone goal, Wine reference only. Legitimate user-supplied game, no retail files bundled, upstream licensing. Main untouched, skip CI.


Native IAT synthetic probe and retail inventory passed locally: 436 slots, 18 modules, MFC42 193, MSVCRT 88, USER32 49, KERNEL32 48. Prefer existing native DLL implementations for CRT/MFC, reuse existing graphics/provider logic; do not recreate MFC. Added duplicate slot rejection and module summaries; local validation pending. Next audit existing DLL loader and export resolution for native reuse. No retail files bundled; main untouched; skip CI.


Native DLL audit command implemented (11368bb): native-dll-audit GAME DLL... uses existing PE mapper and named/ordinal export parser, distinguishes direct/forwarded/missing/unsupplied, lists immediate DLL dependencies. No binding or execution yet. Validate against user-supplied MFC42/MSVCRT/MSVCP50; next multi-image mapping and relocation, recursive forwarders, provider adapters. Preserve renderer and interpreter. Legitimate installed game and DLLs only; no retail redistribution; respect upstream licensing. Main untouched, skip CI.


User DLL audit passed: direct=281 forwarded=0 missing=0 unsupplied=155. MFC42 base 0x5f400000 size 970752, MSVCRT base 0x78000000 size 294912. MFC imports 88 CRT,118 kernel,110 GDI,194 user; CRT imports 142 kernel. map_image.c now accepts multiple RN32 files and retains mappings until process exit, rejects collisions via existing fixed-noreplace. No execution or binding; validate all three local packages together. Next native binding and recursive dependency resolution. Preserve existing renderer, legitimate local game/DLLs only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


User verified RECOIL_NATIVE_MULTI_OK images=3, preferred bases game 00400000, MFC 5f400000, CRT 78000000. Native-bind command (09c477d) prebinds direct exports from supplied DLLs using existing loader fixups before protection, zeros pending slots, rejects overlap and duplicate slots; forwards pending. No execution permitted by current map helper. Validate game bound=281 pending=155, MFC bound=88 pending=422 with CRT supplied. Next recursive forwarders, Win32 provider reuse audit and initialization. Local compile pending. Preserve existing renderer/interpreter, legitimate user supplied game/DLLs only, no retail redistribution, upstream licensing. Main untouched, skip CI.


User verified native-bind 281/155, 88/422, 0/142 bound/pending. Added native-dependencies to deduplicate external module/symbol identities across supplied local PE files (inventory only, not export validation). Next compare against existing provider registry and evaluate reusable Win32 implementation. Preserve custom launcher, renderer and interpreter fallback; standalone native backend goal. Legitimate user-supplied game/DLLs only, no retail redistribution, respect upstream licensing. Local validation pending; main untouched, skip CI.


Verified native-dependencies unique=563 slots=719. Added registry comparison to same command; use --features discovery-dispatch to audit active discovery providers. Candidate registration is not native ABI readiness or semantic completeness; synthetic addresses must never be called natively. Next implement ABI bridge with validated memory/callback handling, prioritize CRT initialization. Preserve launcher, renderer and interpreter fallback. Legitimate user-supplied game/DLLs only, no retail redistribution, respect upstream licensing. Compile/validation pending. Main untouched, skip CI.


Provider audit verified 257 unique/394 slots registered, 306 unique/325 slots missing. Added NATIVE_PROVIDER_ABI metadata and synthetic i386 generated thunk probe (cdecl/stdcall, original stack frame, ECX, SysV stack alignment, W^X). Not connected to Rust providers; callbacks, thread actions, guest memory and variadic/thiscall need explicit handling. Next native GuestIo and provider bridge integration; do not call synthetic guest addresses. Preserve custom launcher and renderer/interpreter. Game preservation only, legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Local validation pending. Main untouched, skip CI.


Verified RECOIL_NATIVE_THUNK_OK and cargo check discovery-dispatch (50 warnings). Added native_memory.rs checked GuestIo staging adapter with owned byte regions and permission/bounds regression. This is NOT live native memory; allocation deliberately fails closed. Next replace staging backing with validated live mappings and connect provider invocation, callbacks and allocator. Preserve launcher, renderer and interpreter fallback. Legitimate user-supplied installed game only, no retail redistribution, respect upstream licensing. Local test pending. Main untouched, skip CI.


Staging native_memory regression passed (1/1). Added Linux i686 LiveMemory GuestIo owning RW mmap allocations, checked logical bounds, exact pointer identity, alignment <=4096, free/drop and native pointer roundtrip test. No arbitrary mapping registration, PE/stack/TEB access or provider invocation yet. Requires i686 Rust target for validation. Preserve custom launcher and existing renderer/interpreter. Preservation only; legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


User verified both native_memory tests on i686 Linux. Added real registry InterlockedIncrement provider integration regression against LiveMemory, pending validation; synthetic frame, not trampoline integration or concurrent atomicity proof. Future x86-64 host/worker separation and eventual recompilation are architectural goals only, not current scope. Keep reusable components pointer-width independent where practical. Preserve launcher and renderer/interpreter. Legitimate user-supplied game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified 3/3 i686 native_memory tests including existing InterlockedIncrement provider. Added test-only generated stdcall thunk -> Rust extern C dispatcher -> existing registry -> live heap, 100 calls. Trusted synthetic frame only, no production binding, PE/stack/TEB integration or callback/thread support. Local validation pending. Preserve launcher, renderer, interpreter fallback; x64 future only. Game preservation, legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified 4/4 i686 native_memory tests, including generated thunk to real Rust provider. Extracted reusable metadata-driven emitter for cdecl/stdcall, checked frame size and null dispatcher; added regression. Still no production dispatch, live PE/stack/TEB mapping integration, callbacks or retail execution. Next integrate actual mappings and generic provider dispatch. x64 future only; preserve launcher and renderer/interpreter. Legitimate user-supplied installed game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified 5/5 native_memory i686 tests. Added NativeDispatch context with checked frame reads, unique binding IDs, metadata-driven thunk generation and explicit provider allowlist (InterlockedIncrement only), scalar result handling and regression. No production trampoline callback integration or real stack/PE mappings yet. Future x64 only; preserve launcher, renderer and interpreter fallback. Legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI. Local test pending.


Verified 6/6 i686 native_memory tests. Added LiveMemory fixed-address image mapping with MAP_FIXED_NOREPLACE, per-page permissions, W^X rejection, checked cross-page accesses and owned cleanup; synthetic executable image regression pending. Actual RN32/retail image loading, stack/TEB and generic trampoline callback integration remain pending. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified 7/7 native_memory i686 tests. Added native-map CLI (Linux i686 discovery-dispatch) loading local RN32 images into LiveMemory with exact file length, layout and executable entry validation, fixed mapping and cleanup. Retail execution disabled; validate three locally exported game/MFC/CRT images next. Preserve launcher, renderer and interpreter; x64 future only. Legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


User verified native-map of all three actual images (00400000,5f400000,78000000), 369 direct bindings and 719 pending, execution disabled. Added loader-only aligned non-code IAT patch primitive with temporary RW and restored original page permissions; abort on restore failure. Synthetic regression pending. Not yet wired to import metadata or executable thunk arena. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified 8/8 i686 native_memory tests. Added owned RX thunk arena (RW staging, RX seal, INT3 padding) and synthetic mapped x86 code calling a patched IAT slot into generated stdcall thunk and host dispatcher 100 times. Pending local validation. Synthetic dispatcher only; next connect checked generic provider context and actual PE import metadata, stack and TEB. No retail execution. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified 9/9 i686 native_memory tests. Added NativeDispatch::install connecting approved registry identity, emitted thunk, RX arena and protected IAT patch, rolling back binding ID on error (failed arena retained until context drop). Regression checks install, duplicate rejection and checked invocation separately; dummy dispatcher address is never executed. Real callback, stack/TEB and retail metadata integration pending. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified 10/10 i686 native_memory tests. Added synchronous test bridge with managed native stack, thread-local active dispatcher, abort on invalid/reentrant callback, and actual mapped IAT call into checked InterlockedIncrement provider. Pending local validation; unsafe trusted synthetic entry only, no retail execution, stack guard pages, FS/TEB, callback reentry or threads yet. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified 11/11 i686 native_memory tests including managed stack and real checked IAT bridge. Added Linux i686 TEB descriptor using set_thread_area, NT_TIB self/exception/stack fields and FS read regression. Descriptor must be dropped before backing memory; FS restored before descriptor release. Pending local validation. Not yet integrated into bridge execution; PEB, SEH, TLS and full process environment pending. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


User verified 12/12 native_memory tests. Added minimal PEB allocation with ImageBaseAddress and TEB FS:30h pointer, plus managed-stack native leaf code regression reading FS:30h then PEB+8. FS restored before host code resumes; full provider bridge with FS active still pending, as are process parameters, loader lists, TLS and SEH. Local validation pending. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified 13/13 native_memory tests. Added run_with_teb and integrated synthetic regression reading FS:30h, passing PEB memory through mapped IAT to checked InterlockedIncrement, restoring host FS/stack. Pending local validation. Host callback currently runs with guest FS active (Linux i686 uses GS for TLS); no separate host stack, guard pages, SEH, threads or retail execution. Next prioritize retail metadata binding and process parameters. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified 14/14 i686 native_memory tests. Added native-bind-live CLI: maps original local PE files directly, validates import slots, patches supplied direct exports and approved InterlockedIncrement native provider, explicitly zeros unresolved slots. No RN32 intermediate required; no retail execution. Pending local compile and actual three-image binding validation. Only one provider identity approved; forwarders, other providers, process parameters and DLL attach pending. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified live retail binding: direct=369 provider=3 pending=716, all three images bound InterlockedIncrement. Expanded shared approval policy to nine audited single-thread providers (five interlocked operations and four process/thread ID or pseudo-handle queries). Added batch regression; local validation pending. Interlocked implementations are not atomic across threads; IDs are synthetic. Deferred TLS/last-error until TEB synchronization semantics addressed. No retail execution. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified live binding direct=369 provider=14 pending=705. Prior 15-test result not separately supplied. Added active TEB tracking and bidirectional FS:34h last-error synchronization around provider dispatch, approved GetLastError/SetLastError, regression checks both directions. TLS still pending; no retail execution. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified live binding direct=369 provider=19 pending=700. Expanded approval to HeapCreate/Alloc/ReAlloc/Free/Destroy, GetVersion/GetOEMCP; added native heap lifecycle regression including zeroing, copying, freeing and scalar queries. Existing heap provider flags/limits are partial and native realloc may move; TLS and process heap initialization still pending. Local validation pending, retail execution disabled. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified direct=369 provider=28 pending=691. Major startup batch expands allowlist by 21: TLS (64 inline slots, no expansion), single-thread recursive critical sections, code page conversions/queries, startup/version/time queries, DisableThreadLibraryCalls and module filenames. Added startup regression, actual module metadata, minimal PEB process parameters with UTF16 image path and quoted command line; native-bind-live now prepares stack/TEB/PEB/parameters and releases descriptor before exit. Pending compile and local tests. No full loader lists, dynamic export resolution, environment block, real Windows paths, static PE TLS, guard pages, multithreading or retail execution. Existing provider semantics partial; no claim of full Win32 compatibility. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified retail preflight direct=369 provider=68 pending=651 and NATIVE_PROCESS. GitHub transient fetch failure recovered. Added unique RX UD2 trap per unresolved slot, logging image/DLL/symbol/slot/trap and per-module counts; unresolved slots remain pending, never fake success. Regression inspects trap without executing. Local validation pending. No signal handler or retail execution yet; next isolated DLL attach probe, fault capture, dynamic exports and virtual memory. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified diagnostic preflight 369 direct, 68 providers, 651 missing (KERNEL32 240, USER32 243, GDI32 128). Added explicit native-bind-live --probe-crt option to attempt actual MSVCRT DLL_PROCESS_ATTACH on managed stack with TEB/PEB and stdcall wrapper. Synthetic ABI regression pending; default remains nonexecuting. Run only in separate process with timeout and debugger, trusted local binaries, no sandbox; missing imports trap, no automatic fault capture, no SEH or static TLS, no MFC/game entrypoint. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Actual CRT attach probe reached unresolved KERNEL32 VirtualAlloc, confirmed GDB EIP f78cc000 matching MSVCRT IAT 780360a4. Added native 64KiB aligned mmap allocations by trimming overmapping, approved existing VirtualAlloc/VirtualFree providers, reject non-PAGE_READWRITE protections, added allocation/release regression. Bootstrap limitation: reserve/decommit bookkeeping does not enforce host page protections; not full Win32 VM. Pending local tests and CRT rerun. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


CRT progressed beyond VirtualAlloc to GetStdHandle(-10), GDB confirmed UD2 at f78e9000, IAT 78036030. Approved standard handles/file type/handle count, wide empty environment and free providers, module lookup, native cached ANSI/UTF16 command line buffers; regression added. Standard handles synthetic, no host console I/O, empty environment, ANSI path uses UTF8 bytes (ASCII paths recommended). Local validation pending. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified 22 native tests pass and CRT progressed to GetStringTypeW (IAT 780360f4, GDB UD2 f78b8000). Enabled existing GetStringType A/W, CPInfo, ACP/OEMCP, multibyte/wide conversions, ANSI empty environment, LCMapString A/W; added native locale regression. Existing bootstrap codepage/classification limitations remain; pending local tests and attach rerun. Preserve custom launcher, renderer, interpreter, future x64; user-supplied legitimate game only, no retail redistribution, respect licensing. Main untouched, skip CI.


Native locale batch verified 23/23 tests and successful build. CRT attach now traps on KERNEL32 SetUnhandledExceptionFilter at IAT 0x78036014 (handler argument observed 0x78001e8a). Enabled existing stateful registration provider and added replacement/reset regression; deduplicated and formatted native provider allowlist. Registration only, not native SEH delivery. Pending 24-test validation and CRT attach rerun. Preserve launcher, interpreter, renderer, future x64; legitimate user-supplied game only, no retail redistribution, respect licensing. Main untouched, skip CI.


Verified actual native MSVCRT process attach returned EAX=1 and exited normally after exception-filter repair. Added --probe-mfc to run CRT then MFC attach in dependency order sharing stack, TEB, PEB, and provider state; no game entry execution. Local compile and MFC probe pending. Preserve launcher, renderer, interpreter, future x64. User-supplied legitimate game only; no retail redistribution; respect upstream licensing. Main untouched, skip CI.


24 native tests passed; CRT attach success repeated, MFC entry 5f406c92 reached and trapped on LoadLibraryA IAT 5f4cf330. Native LoadLibraryA now resolves only already mapped local modules (case insensitive), GetProcAddress resolves mapped named/ordinal direct exports, FreeLibrary retains mappings. Missing modules return zero, no fake interpreter pointers, forwarders not resolved. Local compile and MFC rerun pending. Preserve launcher, renderer, interpreter, future x64; legitimate user-supplied game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


