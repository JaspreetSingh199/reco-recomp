## Tank descent and ground contact after 0661a4c

Reused DeepSeek's opt-in trace at `/tmp/opencode/cam-probe5/03-probe.log`.
The player remains at X=2222.1, Z=1294.2 for 11 updates. At
`0x0042c079` its Y decreases by 0.625 each update, from 3.275 to
−2.975, with vertical velocity −5 and dt=0.125. Ten camera samples
at `0x00479ce0` match tank Y + 4. Mission 1 archive node `g15`
(model 517, material 208) has bounds covering that X/Z at Y≈0,
consistent with descent below the rendered water plane. This does
not establish the expected solid collision height.

The routine called at `0x0042c084` returns 1, but the post-call
trace records zero candidate counts in all 77 sampled contact slots.
The selected normals seen by the response at `0x0042c420` are zero.
The saved trace asserts the descent and the missing contacts but
does not identify a wrongly rejected collision triangle or an
emulation discrepancy. No runtime change, new regression test or
gameplay replay was made. The saved frame retains the pale band at
(319,175), RGB (173,195,165). Existing DeepSeek code and evidence
were preserved.

## Collision grid lookup after a84fde9

The existing trace and one baseline replay identify where the sampled
lookup goes wrong. Retail `0x0042cf90` calls `0x004444b0` to gather
geometry, then `0x004290f0` selects a contact from each result list.
The grid routine calls MSVCRT floor before converting each result to
an integer. The native CRT helper executes FRNDINT at `0x78034b26`.
The runtime rounded to nearest regardless of guest RC. At the recorded
position this sent all seven queries in each of two traced updates to
cell (9,12), which supplied `g326` and `g832`. Their archive bounds
exclude the queries. Floor yields (8,11). FRNDINT now uses the same
guest rounding calculation as FIST/FISTP.

Offline face intersection checks on nearby archive meshes found water
at Y=0 and a surface at Y=−1.8 at positive control points. Six
reconstructed sample pairs, including the tank center, miss both
meshes. The old probe logs X one sample ahead of Z. Pairing each
logged X with the following Z corrects those six pairs. The available
evidence does not establish a solid support height at the spawn or
that corrected lookup restores contacts.

All 42 targeted x87 tests passed. Native x86 agreed on the 16 rounding
cases, including both grid coordinates. The only replay reached the
configured gameplay boundary before the fix. It logged 105 empty
contact slots, last sampled tank Y=−5.475 and camera Y=−1.475. The
saved frame still shows the pale band at (319,175), RGB (173,195,165).
Temporary probes were removed. Logs and local checks are under
`/tmp/recoil-ground-audit`. Post-fix contact and frame validation
was outside the one-replay limit.

## Mission 1 post-fix validation at 9b491fa

Ran the same six-update Mission 1 replay with `RECOIL_CAM_PROBE=1`
and the same temporary collision lookup trace. The run exited 0 at
`0x0042f82e`. All 14 traced queries switched from cell (9,12) to
(8,11). The corrected cell supplied 20 and 22 nodes in the first
two samples, including `g15` and `g830`. All 105 sampled player
slots were populated (301 contact records), versus zero before.

After the initial drop, the player tank stabilized near Y=3.210 and
the chase camera near Y=7.835. The prior replay ended with player
Y=−5.475 and camera Y=−1.475. The inspected 640×480 frame shows
roadway and terrain in the former band region. Pixel (319,175)
changed from RGB (173,195,165) to (57,52,33).

The local frame and comparison are `ground-postfix-frame.png` and
`ground-postfix-comparison.log` under
`recoil-boot-logs/mission1-compositor-20261227/`. Raw replay evidence
is under `/tmp/recoil-ground-postfix/replay`. The temporary trace
was removed. Validation made no runtime changes.

## Interactive launcher after 44bf146

`runtime/tools/play_recoil.fish` saves local installation paths,
checks source and build input timestamps, and builds the optional
interactive feature as needed. It starts the existing guest loader
with a persistent writable guest directory and per-run logs.
SDL2 presents the primary DirectDraw surface. Host input drives
DirectInput, and the desktop menu uses guest menu resources and
normal WM_COMMAND delivery on clicks. The live path supplies
monotonic performance counters and elapsed-time Win32 timers.
The headless entry point and replay environment remain available.

On the local desktop the launcher opened a real window and displayed
Mission 1 with roadway in the former band region. The process had
no command injection or replay variables. Desktop close exited 0.
The exact one-command launch also opened a window using the saved
default configuration and reused the build. The first screenshot
is local at `recoil-boot-logs/mission1-compositor-20261227/interactive-launch-frame.png`.
The interactive input, DirectDraw and replay filter passed 23 tests.
Full manual controls and timing parity remain for player testing.

## Interactive Mission 1 performance after e8b9169

Measured 12 completed retail game frames at `0x0042f82e` per release
build after two warm-up frames, using the same real SDL X11 window
and menu replay. Replay input was used for benchmark setup only.
The benchmark counted game frames independently of SDL presents.

| Metric | Before | After |
| --- | --- | --- |
| FPS | 0.275 | 0.751 |
| Mean frame time | 3,635.5 ms | 1,331.8 ms |
| Frame time range | 3,516–3,788 ms | 1,239–1,445 ms |
| Guest instructions/sec | 2.989 million | 8.159 million |
| Guest instructions/frame | 10.866 million | 10.867 million |
| Timed guest execution | 37,847 ms | 13,302 ms |
| Framebuffer conversion | 3,488 ms | 1,614 ms |
| SDL presentation | 2,095 ms | 984 ms |
| Idle message waits | 0 ms | 0 ms |

Normal diagnostics were disabled. Disabled EIP tracing now avoids its
initial guest reads. Instruction fetches use stack arrays and reuse
the already-fetched opcode. Scalar reads and ordinary single-page
writes avoid allocations while retaining segment checks, paging,
debug traps and the full multi-page write validation path.

The baseline gprofng collector produced no PC samples. Release
ITIMER_PROF sampling during the optimized gameplay window placed
CPU instruction dispatch first, followed by executable reads and
framebuffer channel expansion. Fetch, mapped range checks and
ModR/M decode were also high in the sample counts. Remaining
dispatch samples include the loop and scheduler checks, so they
are not a direct measurement of trace overhead. SDL presentation
and idle waits were secondary. No timing, framebuffer or SDL code
was changed. 30 FPS would require roughly 326 million guest
instructions/sec at the observed instruction count per frame.

All 189 targeted interactive tests passed. The optimized capture retained the
tank, HUD and roadway with the pale band absent. Temporary probes
were removed. Local evidence is under `/tmp/recoil-perf` and
`interactive-perf-summary.log` and `interactive-perf-frame.png` in
the compositor evidence directory.

## Executable fetch after a39cd02

The single-byte executable fetch checks the current section and reads the
current backing byte directly. All error cases use the existing slow path.
This retains dynamic writes and section permission checks. No decode cache
was added because invalidation and permission semantics require further work.

The same 12-frame interactive Mission 1 replay measured 0.881 FPS,
1,135.5 ms/frame and 9.567 million guest instructions/sec, compared with
0.751 FPS, 1,331.8 ms/frame and 8.159 million instructions/sec at a39cd02.
Conversion took 1,283 ms, SDL presentation 650 ms, and guest execution
11,654 ms over the instrumented measurement window. Idle waits were zero.
All 189 targeted CPU, paging, x87, DirectDraw and input tests passed.
The replay reached the gameplay frame boundary. It did not separately
instrument collision contacts, so the collision fix is not reverified by
this measurement. Raw local evidence is in `/tmp/recoil-perf/next.log`.

## Hardware renderer feasibility after 435acf2

Retail software mode installs `0x00476cf0`; nonzero hardware mode installs
`0x00477b30`. The selector falls back when HWAPI or the enumerated driver
count is zero. The present provider returns E_NOINTERFACE for Direct3D2.
Retail queries that interface at `0x004a962d`, invokes its device enumeration
at `0x004a9664` and creates a device via vtable +0x20 at `0x004a9da1`.
Before that it creates a 16-bit DirectDraw surface at `0x004a9ccb` and
queries its interface at `0x004a9cfe`. Correct GUIDs, callback signatures,
capabilities, lifetime and driver choice must be verified in a hardware trace.

Earlier pcrecomp research at Git commits `0b6ecad` and `5388578` identifies
DirectDraw2 surfaces, Lock/Unlock, Blt/BltFast, GetDC, palettes, Flip and
backbuffer access, Direct3D2/Direct3DDevice2, texture GetHandle/Load, and
DrawPrimitive/DrawIndexedPrimitive. Its adapter accepts pretransformed
XYZRHW vertices, colors and up to two UV sets/stages, translates table fog,
and composes RGB565 2D overlays with 3D. These are adapter capabilities,
not a complete observed retail call list. Exact retail texture pixel formats,
vertex types, render states, texture stage usage and depth behavior remain
unverified. The software trace opens `texture6.zbd`; retail hardware mode
selects `rtextureN.zbd` according to available memory and fallback rules.

The 12-frame software benchmark averaged 10.87 million guest instructions
per frame at 0.881 FPS. Existing host PC samples identify interpreter
execution and executable fetch as major costs, plus framebuffer conversion.
They do not distinguish guest rasterization from guest simulation. The
fraction attributable to software rendering cannot be reliably estimated
from those host samples alone. A bounded guest EIP histogram over the same
frames would quantify this before a backend investment.

Pinned D7VK research at `907b318` found an IDirectDraw2-to-IDirect3D2
frontend backed by its bundled modified DXVK D3D9/Vulkan implementation.
It proxies DirectDraw to Wine or native Windows, rejects paletted textures
in the inspected D3D5 texture binding path, and requires checking stage and
GDI interaction. The checked-in Rust runtime runs guest x86 instructions
and HLE COM methods; a Windows x86 `ddraw.dll` cannot directly invoke its
native Linux GPU without a compatible host/process bridge. A prebuilt local
D7VK DLL is evidence only and is not a usable integration by itself.

The shortest viable validation is a separate 32-bit Windows/Wine harness
using the pinned D7VK and legitimately supplied game files. Capture retail
hardware enumeration, COM calls, vertex layouts, pixel formats, render
states, depth and overlay pixels. Then implement the smallest explicit
DirectDraw2/Direct3D2 guest-to-host bridge backed by a compatible translator,
including synchronized 2D surfaces and presentation. Keep capability
reporting gated until enumeration, texture upload, scene, HUD and fallback
fixtures pass. Verify the selected source versions and their license terms
before reuse or distribution. No backend or capability changes were made.

## Native D7VK build attempt after 98d0d4e

Fetched `WinterSnowfall/d7vk` commit
`73b8daf0afc884113c176c578d36f0c4c427a53a` and its pinned submodules
into `/tmp/recoil-d7vk-src`. This revision contains its modified DXVK
D3D9 and Vulkan implementation in the same tree. The root license is
zlib/libpng. Its `dxbc-spirv` subproject is MIT licensed. Preserve the
applicable notices and inspect the remaining subproject licenses before
redistribution. No third-party code or game assets were added to this repo.

The native Meson branch supplies Unix compatibility headers and SDL/XCB/
Wayland WSI, with a Vulkan core reusable in principle. D7VK's Direct3D2
frontend supports the legacy vertex variants and translates rendering to
its D3D9 bridge. However `ddraw_main.cpp` dynamically loads a Windows-style
DirectDraw proxy, and DirectDraw2 forwards surface creation, palettes,
clippers and capability queries to that object. Native compatibility shims
also leave several Win32 synchronization and GDI functions unimplemented.
A Rust integration needs x86 guest COM thunks and validated guest-memory
copies, native DirectDraw proxy objects backed by existing surfaces, host
Direct3D2/device/texture objects and callbacks, plus synchronized 2D/3D
presentation. Exact retail method, format and state coverage remains a
hardware-trace dependency. Hardware capabilities must stay disabled until
that contract works end to end.

Native proof attempt used Meson with DXGI, D3D8, D3D10 and D3D11 disabled.
The unmodified native configuration first failed because `d3d9_static`
receives shared-library `version` kwargs. In the temporary checkout only,
removed that kwargs and disabled a reference to the absent `d3d9_dll`,
then removed the undefined `d3d9_dep` assignment in the DirectDraw build.
After fetching the nested SPIR-V headers, Ninja successfully built Vulkan,
DXVK core, WSI, utility and shader-compiler static libraries. It stopped
compiling `ddraw_main.cpp` because `include/native/directx/d3dtypes.h`
requires `ddraw.h`, absent from the pinned native header bundle. The Linux
DirectDraw proxy and Win32 calls would still need implementation after the
header issue. No synthetic triangle was built or run. Full local logs are
`/tmp/recoil-d7vk-native-setup*.log` and
`/tmp/recoil-d7vk-native-build2.log`; temporary Meson edits are visible in
`git -C /tmp/recoil-d7vk-src diff`.

The shortest next proof is a small synthetic DirectDraw2/D3D2 harness
against the pinned Windows D7VK build under Wine, with original media checks
preserved for any later retail run. Establish the required calls and image
semantics there, then assess a native proxy and ABI bridge against that
contract. No runtime code or capability reporting changed in this audit.

## Direct3D2 prototype after b1db001

Direct3D hardware mode is the intended future renderer. The existing
GameZ software path remains the fallback. For the current Linux Rust
runtime the shorter route is an optional native Vulkan backend behind
its existing guest DirectDraw surfaces and a small Direct3D2 COM bridge.
The pinned D7VK/DXVK code remains useful source for API/state mappings,
but its DirectDraw frontend depends on a Windows-style proxy, native
headers are incomplete, and its D3D5 path rejects paletted textures.
Linking D7VK requires a separate proxy and ABI adapter as well as the
recorded native build repairs. Reassess its DXVK Vulkan core for reuse
before implementing a renderer, including zlib/MIT and other subproject
license obligations. No third-party code was incorporated here.

Added opt-in `d3d2-prototype` feature and `runtime/src/d3d2.rs`. It reads
D3DTLVERTEX position/RHW, ARGB diffuse/specular and UV fields and checks
triangle list/strip/fan and optional 16-bit index buffers through GuestIo.
It rejects unsupported layouts, invalid indices and wrapping guest ranges.
A surface snapshot uses the existing DirectDraw pixel-mask, pitch and
palette conversion, rejecting lost or locked surfaces. Both interfaces
return owned data for a later backend and are not connected to guest COM
or device enumeration. The existing provider continues to return
E_NOINTERFACE for Direct3D2 and reports no hardware device.

The prototype synthetic triangle test validates ABI decoding and index
rejection. The synthetic RGB565 test validates surface conversion and
pitch. These are memory and surface tests; no GPU rendering was performed.
All 61 targeted x87, DirectDraw, live-input and prototype tests passed.
The combined `interactive d3d2-prototype` release build succeeded. No
Mission 1 hardware replay was attempted because no GPU submission, COM
device or capability-gated enumeration exists yet.

Next implement a headless Vulkan synthetic draw with readback, then bridge
render targets and explicit synchronization to DirectDraw surfaces. Add
only verified Direct3D2/Device2 COM methods and enumeration once the draw,
texture formats, render state, depth and HUD composition pass fixtures.
Compare actual retail calls and frame output before exposing hardware mode.

## Offscreen GPU proof after 1d10bfe

Added the opt-in `d3d2-gpu-test` feature. It converts the prototype's
owned transformed vertices and optional 16-bit indices into an offscreen
EGL/GLES2 draw, then reads the RGBA pbuffer. The shader transforms screen
coordinates and RHW to clip coordinates and sends the diffuse color.
A targeted indexed synthetic triangle test checks a red interior pixel
and a black exterior pixel. Invalid dimensions, vertices and indices
are rejected before the native call. This is deliberately isolated from
COM, DirectDraw surfaces, the launcher and device enumeration.

The unprivileged sandbox used `llvmpipe`. A host desktop run with access
to `/dev/dri` used `AMD Radeon Graphics (radeonsi, renoir)` and passed
pixel readback on the GPU. All 62 targeted prototype, DirectDraw, x87
and live-input tests passed. The combined interactive/prototype/GPU-test
release build succeeded. No gameplay replay was run.

This short proof uses system EGL/GLES2 instead of the intended native
Vulkan or D7VK/DXVK backend. It does not implement textures, depth,
render states, blending, surface synchronization or guest COM calls.
Those and a production backend remain required before advertising
hardware support. D7VK reuse remains subject to the previous native
DirectDraw proxy and build blockers. Local test logs are
`/tmp/recoil-d3d2-gpu-host.log` and `/tmp/recoil-d3d2-gpu-all.log`.


## Batched offscreen scene checkpoint after 38bad3f

The optional EGL/GLES2 test path now accepts multiple owned primitive submissions per context, clear and readback, with an optional depth buffer using LESS and depth writes. Added an overlapping-triangle fixture in both submission orders and a depth-disabled control. This is still a synthetic scene, not persistent across frames or connected to guest COM. Hardware enumeration remains disabled. Source changes were made through the repository connector; compilation, formatting and GPU execution have not been verified in this session. Next run cargo fmt and the d3d2-gpu-test tests locally, then implement persistent context ownership and explicit surface synchronization. No retail assets or third-party source added.


## Persistent offscreen target after d89b35d

Split native EGL target creation, scene rendering and destruction. Rust owns the target with Drop and serializes prototype display ownership using a thread-affine mutex guard. The overlapping-triangle fixture now reuses one target across three scenes, each independently clearing color and depth. No guest COM or enumeration changes. This remains a test backend, not a production Vulkan implementation. Compilation, formatting and GPU tests remain pending local validation. Next: explicit RGB565 render-target writeback and texture fixtures, then verified COM integration. No proprietary assets added.


## Explicit RGB565 writeback after 3bc8fb4

Added write_rgb565_readback to the optional prototype. Converts bottom-up RGBA readback to top-down little-endian RGB565, checks registered format, dimensions, pitch, buffer length, address range and lost/locked/GetDC ownership, and preserves inter-row padding. The existing surface fixture now checks orientation, packing, padding and rejection without mutation. This is a standalone transfer helper; no automatic scene/DirectDraw synchronization, guest COM, hardware enumeration or actual HUD composition is implemented. Local compilation, formatting and tests remain pending for this and the previous two commits. Next implement texture upload/sampling fixtures and a render-to-surface integration test. No retail assets added.


## Synthetic texture sampling after 3e24186

Added UV transport and optional per-draw RGBA texture upload to the EGL/GLES2 prototype. Uses nearest/clamp sampling and diffuse modulation, with top-down texture bytes interpreted at v=0. Textures are transient per submission, not cached guest handles. Added a 2x2 distinct-color fixture and untextured follow-up on the same target. Rejects invalid texture dimensions/data and nonfinite UV or reciprocal RHW. Compilation, formatting and GPU execution remain unverified for the connector-authored checkpoints. Next: surface snapshot to texture conversion, render-to-surface integration, explicit render states and verified COM ABI. No retail assets added; hardware enumeration remains disabled.


## Explicit textured surface roundtrip after 67339ad

Added surface_rgba_texture using existing DirectDraw BGRA conversion and channel swapping, with bounded dimensions and CPU ownership checks. Added a synchronous prototype render_surface helper connecting a registered texture surface to GPU sampling and RGB565 target writeback, rejecting source/destination aliasing. New fixture checks RGB565 texture sampling, destination center/background, row padding and BGRA presentation snapshot. This is an explicit single-draw full-target transfer, not automatic synchronization or preservation of existing HUD pixels. Color keys, texture cache, render states and COM remain open. All connector-authored changes still require local formatting, compilation and regression execution. Next implement per-draw render states and blending, then scene/COM integration. No retail assets added; enumeration remains disabled.


## Per-draw host render state after b1a1980

Added a C-compatible per-submission host state for depth enable/write/compare, blend enable/factors, texture filtering and culling. Each draw applies its own state; scene clear restores depth writes first. Existing wrappers preserve their prior opaque defaults. Added synthetic alpha blend, disabled depth write and subsequent scene reset fixtures. Host GL constants are internal only, not guest D3D values. Guest state decoding, alpha test, fog, address modes, texture handles and COM remain outstanding. No retail assets added, enumeration disabled. All connector-authored checkpoints still require formatting, compilation and GPU regression validation. Next implement checked guest render-state translation and state snapshots.


## Guest state and device scene model after 79b8e78

Added backend-independent DevicePrototype with checked legacy render-state subset (texture handle, Z enable/write/compare, min/mag filter, source/destination blend, cull and alpha blend enable). Separate min/mag filters now reach GLES. Unknown states/values fail without mutation. Device-local monotonic texture handles refer to registered surfaces; queued draws own texture snapshots and render-state copies. Begin/submit/end/abort enforce scene lifecycle and bounded 4096 draws/64 MiB payload, validate geometry and reject stale surface references. Added queue-to-GPU adapter and state/lifecycle fixtures. Defaults, culling and state mappings need native/retail verification; texture handles are not COM references and no guest ABI hooks or enumeration exist. No retail assets added. All connector-authored checkpoints remain pending local compilation, formatting and GPU tests. Next alpha test/fog/address modes, COM ABI mapping and scene target synchronization.


## Fixed-function expansion after fc87215

Added checked legacy alpha test enable/reference/compare, vertex fog enable/color (TL specular alpha), texture address U/V and combined address modes. Shader performs byte-quantized alpha comparison and vertex fog RGB mixing. Rejects nonzero table fog and NPOT repeat/mirror conservatively. Added alpha rejection and fog fixture. Added explicit queued-scene RGB565 flush helper; it clears the entire target and does not preserve existing HUD or implement automatic synchronization. No guest COM or enumeration changes. Retail fog/alpha semantics, state IDs, culling and shader precision require verification. Color keys and table fog remain outstanding. All connector-authored changes still need compilation, formatting and GPU execution. Next audit COM ABI and implement object lifecycle/dispatch only after verifying signatures. No retail assets added.


## Logical D3D object registry after 4728793

Inspected dispatch_discovery.rs: existing DirectDraw objects allocate guest vtables and use reserved provider addresses, with separate surface interface views and owner maps. Added an isolated logical ObjectRegistry in d3d2.rs for root/device/texture/viewport identities, checked kind lookup, reference counts, parent retention, device target association and texture-to-device handle lookup. Added parent lifetime/stale ID fixture. These tokens are NOT guest addresses; no provider addresses, vtables, QueryInterface hooks, stdcall signatures or hardware enumeration were installed. DirectDraw surface reference retention and canonical IUnknown identity remain unresolved; do not expose registry to guest before implementing them. Viewport is only a logical identity. Exact D3D2 ABI header verification and local compile/test unavailable in this session. Next verify ABI against authoritative headers, then wire provider routing and surface ownership. No retail assets added. All connector-authored checkpoints still require local validation.


## D3D2 ABI metadata and logical input dispatch after 70fe77a

Cross-checked Wine public include/d3d.h (https://github.com/wine-mirror/wine/blob/master/include/d3d.h, accessed 2026-12-27), interface GUIDs and 32-bit argument counts including this: root 9 slots, device 33, texture 6, viewport 18. Added ABI metadata, stack-byte lookup and logical IID matching. Added isolated input dispatcher for Device2 BeginScene, SetRenderState, DrawPrimitive and DrawIndexedPrimitive, validating counts and draw flags before queue submission. No guest provider registration or output-pointer methods yet; EndScene requires backend flush, DirectDraw ownership/canonical IUnknown and callbacks remain open. ABI metadata checked against header, not native execution. Container unavailable; compilation/formatting and all connector-authored tests remain pending. No retail assets added; enumeration disabled. Next wire guest provider routing with reserved nonoverlapping addresses and lifetime-safe surface references.


## Detached guest adapter after 3d951c0

Added GuestAdapter with caller-supplied nonoverlapping aligned provider ranges, slot/stack-byte decoding, guest vtable and object allocation, stable pointer-to-logical-ID maps, stale-pointer pruning, detached QueryInterface/AddRef/Release and input dispatch. Added provider range fixture. This is not installed in CPU dispatch; ranges must be reserved against existing providers before use. Same-interface QI only; DirectDraw canonical IUnknown, surface reference retention, allocator reclamation, creation/output methods, EndScene flush and HRESULT mapping remain unresolved. Guest memory allocation failure may leak unused blocks. Prior ABI metadata still needs independent header/native verification; no claim of execution validation. No retail assets added; hardware enumeration disabled. Next audit exact ABI and allocator/dispatch integration, validate accumulated commits before exposing guest interfaces.


## Detached output and viewport plumbing after 5a55216

Added device-owned viewport attachment references, same-root validation, current viewport selection, detach and device-release cleanup. Detached adapter now handles CreateViewport, Texture2 GetHandle, Device2 Add/Delete/SetCurrent/GetCurrentViewport and GetDirect3D, with checked output pointers and reference rollback on failed publication. Feature-gated EndScene flushes queued RGB565 output and retains the queue on failure. Fixed a fixture's invalid Memory::default assumption. CreateDevice guest entry remains intentionally absent until GUID/capability and DirectDraw surface ownership are verified. No actual viewport transform/clear semantics, canonical IUnknown, CPU routing, surface retention or hardware enumeration yet. Full-target flush may erase HUD; no automatic synchronization. ABI and all connector-authored code still need independent verification and compilation. No retail assets added.


## Viewport wire records and packed texture decoding after 2b5f5ae

Added standalone D3DVIEWPORT2 44-byte little-endian decode/encode, guest read, finite clip/depth checks, overflow and target bounds validation. Added standalone pitched RGB565/ARGB1555 to RGBA conversion with inclusive raw packed-word source color-key range, bounded dimensions and source-span checks. Added roundtrip/bounds and texture pitch/alpha/key regression fixtures. These helpers are not yet wired into viewport COM methods or the existing surface snapshot path; color-key alpha rejection policy remains to be integrated. Capability descriptors, texture Load, surface ownership and CPU routing remain outstanding. No retail assets added; hardware enumeration disabled. Compilation and native ABI verification remain pending.


## Viewport object records and packed surface snapshots after e33ae05

Connected validated viewport parameters to logical viewport objects, added detached GetViewport2/SetViewport2 handlers (provisional slots 16/17 pending independent ABI audit), target-bound validation helper and registry regression fixture. Device creation now rejects non-RGB565, invalid dimensions and pitch early. Packed RGB565/ARGB1555 texture snapshots use the checked decoder, preserving 1555 alpha and rejecting lost/locked or excessive guest ranges. Color keys remain deliberately disabled in this snapshot path until device color-key state and fragment discard are implemented. Viewport parameters are stored, not yet applied to GPU clipping/depth. CPU routing, surface ownership, texture Load and capabilities remain outstanding. No retail assets added, enumeration disabled, local compile and ABI verification pending.


## Packed texture Load and surface dependency query after f1b0855

Added checked same-size same-format RGB565/ARGB1555 surface Load, staged source and destination spans, preserved destination padding, rejected CPU-owned/lost surfaces and unsupported conversion, added preflight/no-mutation row-copy fixture. Detached Texture2 Load handler uses logical texture identity. Added surface_users dependency query for device targets, registered texture handles and texture objects; DirectDraw destruction path must consume it or implement actual reference retention, so ownership is not solved yet. No mipmaps, palette copying, color-key propagation or resizing. Capability descriptors and CPU routing remain pending. Hardware enumeration disabled; no retail assets added. All connector-authored code requires compilation and independent ABI validation.


## Internal capability contract and device publication after f950f00

Added conservative internal PrototypeCapabilities with host texture-limit narrowing and validation; this is not a guest D3DDEVICEDESC, and feature flags describe intended prototype support, not validated host capabilities. Added explicit generic COM HRESULT classifications, detached device creation/output helper (caller must verify GUID and retain surface), and adapter-level surface dependency query. Added capability and HRESULT regression fixtures. Guest enumeration, descriptor serialization, actual host capability probing, DirectDraw lifetime integration, color-key rendering and CPU routing remain pending. No retail assets added; hardware enumeration disabled. All connector-authored code still requires compile/test and ABI audit.


## Region-preserving RGB565 transfer after 79bfbcc

Added checked TransferRect and merge_rgb565_region, preserving pixels outside the selected top-down destination rectangle and row padding while converting bottom-up full-size RGBA. Existing full-target writeback now delegates to this helper. Added orientation, padding, overflow and no-mutation regression fixture. Region transfer is not a coverage mask and does not preserve HUD pixels inside the selected rectangle; actual viewport-limited GPU flush, target initialization and coverage/overlay synchronization remain pending. No hardware enumeration or CPU routing enabled. No retail assets added. All connector-authored commits require compilation and validation.


## Region-aware detached scene flush after de649a7

Added explicit checked guest RGB565 region writeback and scene_transfer_rect derived from selected viewport or full target. Detached EndScene now crops GPU readback transfer to that region; GPU still renders full target and clears inside region. Nondefault depth ranges rejected. Current viewport selection, parameter updates affecting active scenes and detach rejected during active scenes to avoid applying final viewport to earlier draws. This is pretransformed-vertex prototype behavior, not general viewport clipping/transform or HUD coverage preservation. Existing full-target API remains. No new runtime execution validation; prior region fixture covers merge behavior, integration tests still needed. Hardware enumeration and CPU provider routing disabled; no retail assets added. Next independent ABI audit and compile, GPU scissor/clear semantics, surface ownership and capability wire descriptors.


## Keyed RGB565 draw path after 04a3d87

Added provisional legacy COLORKEYENABLE state 41, per-draw keyed snapshot selection using existing DirectDraw single packed source key, RGB565 alpha marker and GLES fragment discard before diffuse modulation/alpha test/depth write. Reject keyed ARGB1555 and other formats, and filtered keyed textures until independent coverage/filter semantics exist. Unkeyed and untextured draws explicitly disable discard. Updated matching Rust/C state layout and explicit mediump varying qualifiers. Added state validation fixture; existing packed decoder fixture checks key alpha. GPU integration fixture, ABI verification and compile/run remain pending. No hardware enumeration or CPU routing enabled; no retail assets added.


## GPU scissor integration after a60fb22

Added checked top-down clip rectangle to Rust target and matching C draw ABI. GLES scissor converts to bottom-up coordinates, clips rasterization, resets each draw batch and preserves full-target default for existing tests. Detached viewport region flush now applies scissor as well as cropped guest writeback. Added asymmetric viewport and subsequent full-target reset GPU fixture. Full offscreen clear remains intentional for deterministic prototype readback; guest pixels outside region preserved by transfer, inside region still overwritten. No general viewport transforms or retail Clear semantics yet. Compilation/GPU fixture execution and ABI audit pending. No hardware enumeration, CPU routing or retail assets added.


## ABI header audit and render-state retrieval after ca5da4e

Actually retrieved Wine include/d3d.h blob f118deb113d40d236763f94694395752dbb7249d and include/d3dtypes.h blob 06e120d6c9b393f0e4e9a0a02fd18046583f1ea8 via GitHub. Compared four interface declarations: root 9, device 33, texture 6, viewport 18 slots and existing argument-count tables match; GUIDs, D3DVIEWPORT2 44-byte layout and COLORKEYENABLE=41 confirmed. This verifies header-level facts, not native behavior. Added reverse render-state enum translation, detached GetRenderState slot 22, roundtrip fixture and restricted device input fallback to implemented slots (others use existing E_NOTIMPL fallback). Combined texture address query rejects divergent U/V; fog color currently normalized to RGB. Draw flags and native semantic parity still need audit. No hardware enumeration, CPU routing or retail assets added. Compilation pending.


## Completed submission counters and viewport traversal after 87d55e9

Added internal saturating completed scene/draw/vertex/triangle counters, recorded only on successful logical EndScene (detached GPU handler calls EndScene after flush), not on abort or failed EndScene. Added lifecycle fixture. Added logical viewport head/tail/next traversal and detached NextViewport slot 8 with output zeroing and AddRef via output_existing. Flags NEXT=1 HEAD=2 TAIL=4 checked against Wine d3d.h. End-of-list HRESULT and native statistics semantics still require verification; no D3DSTATS wire handler or capability descriptor added. No hardware enumeration, CPU routing or retail assets added. Compile/test pending; prioritize validation before further expansion.


## Source repair checkpoint after 4dfffd31

Fixed packed surface helper type resolution by importing DdrawSurface from crate::dispatch (same path as existing fixtures). Corrected screen-space CW/CCW cull translation and inverse getter for the shader Y flip and GL_CCW front convention; added mapping fixture, native raster test still needed. Added best-effort rollback of new guest COM allocations on allocation/write failure; successful allocation retirement remains pending. Inspected viewport validation, read_guest, output_new and GPU test module placement; these specific suspected mismatches were not present. No compile/test execution available in this session. Freeze expansion and validate all accumulated commits using cargo fmt, cargo check and tests with d3d2-prototype and d3d2-gpu-test; then combined interactive build and retail smoke test with user-owned installation. No hardware enumeration, CPU routing or retail assets added.


## Detached COM allocation retirement after 9424d06

Track owned guest object/vtable allocation pairs by logical ID. Prune removes stale pointer identities and retires allocations for all destroyed objects, including cascading parent/viewport releases and failed output publication. Best-effort free failures counted, never retried blindly; no false HRESULT after logical release. Added cascade and failed-free/no-double-free fixture using existing Memory stub. Successful allocator free and address reuse need integration tests; direct external registry mutation requires explicit prune. This does not retain underlying DirectDraw surfaces or provide canonical cross-interface identity. No CPU routing, hardware enumeration or retail assets added. Compilation remains pending; validate accumulated changes before activation.


## Legacy statistics wire output after 33c3970

Verified D3DSTATS layout in Wine include/d3dtypes.h: six DWORDs, 24 bytes, size/triangles/lines/points/spans/vertices. Added saturating legacy encoder and detached GetStats slot 5 with null and size validation, one guest write, and wire fixture. Counts are completed submitted triangles and vertices, not measured native post-clipping statistics; unsupported primitive counters remain zero. No claim of native reset semantics. User requested implementation here and small Codex validation/repair batches: first compile d3d2-prototype without GPU, then GPU feature and fixtures, then combined interactive build, then retail integration. Preserve user-owned installed media requirement and upstream licensing. No retail assets, hardware enumeration or CPU routing added. Compilation pending.


## Detached capability descriptor candidate after 5e9aabc

Inspected Wine d3dcaps.h and ddraw.h for D3DDEVICEDESC field order, nested sizes, TL vertex flags and DDBD_16. Added bounded candidate serializer for 172/204/252-byte layouts with nested sizes, TL submission flags, 16-bit target/depth and vertex limit, optional texture dimension fields. Intentionally does not advertise triangle capability masks, hardware rasterization, lighting or unsupported features. Not connected to GetCaps/EnumDevices: historical accepted sizes and actual host limits still need validation. Added size/offset/limit fixture. Small Codex validation batches remain the agreed strategy. No retail assets, CPU routing or hardware activation. Compilation pending.


## Surface pin reconciliation foundation after 25b7b20

Added registry required_surfaces snapshot covering device targets, registered texture handles and texture objects, deduplicated by backing surface. Added detached SurfacePins reconciliation plan with explicit acquisition/release acknowledgment and duplicate/unknown pin rejection. Fixture checks shared dependency lifetime and pending operations. This is not actual DirectDraw retention: live dispatch must canonicalize surface identities, acquire before publication/destruction, handle failures and release through existing ownership logic. No CPU routing or hardware enumeration enabled. Small Codex compile/test/repair batches remain agreed; no retail assets added, preserve legitimate installed media and licensing.


## DirectDraw destruction guard after e72c7c7

Added internal canonical surface pins and deferred destruction to discovery DirectDraw state. Existing destruction entry point defers pinned surfaces; owner teardown removes owner association for deferred surfaces. Feature-gated pin/unpin helpers preserve guest interface reference counts, and unpin checks for revived interface references when owner remains. This is live dispatch infrastructure only: adapter reconciliation not yet wired, no pins acquired by retail. Error rollback on unpin read failure and ownerless surface edge cases need targeted tests/review. No compile/test performed. User wants collaborative testing; validate small batches before activation. No retail assets or CI.


## Adapter pin synchronization after df00d96

GuestAdapter owns SurfacePins and exposes explicit reconcile_surface_pins, acquiring missing canonical dependencies before releasing obsolete ones, acknowledging successful operations. Noncanonical dependencies rejected with best-effort rollback. DirectDraw unpin retains pin on interface-count read failure by delaying removal until preflight succeeds. Destruction failure after removal remains an edge case. Not invoked by retail yet: live provider must synchronize before returning to guest and handle failed publication/rollback. Compilation deferred at user request until Codex returns; validate in small batches. No retail assets, CI or hardware activation.


## Adapter live invocation and capability output

Added invoke_live synchronization before and after logical dispatch, including error paths, root output publication, and Device2 GetCaps candidate output with both descriptor sizes checked before writes. Software descriptor is size-only; hardware candidate remains unverified and not advertised. Root identity caching and provider registration are not part of this commit. No compilation or tests run; deferred per user request. No retail assets or CI.


## Live provider registration checkpoint — 2026-12-27

Commit `b4ccf2f128295106704b537d0273097a29ef6dea` registers feature-gated D3D2 COM stdcall providers in discovery DirectDraw bootstrap, reserves candidate ranges at 0x7ffde000 through 0x7ffde300, and routes calls through a temporarily extracted CrtState adapter to invoke_live. Adapter initialization and root QueryInterface publication remain pending; no retail activation or enumeration yet. Validate address ranges against CPU trap routing and all registries, and verify feature combinations. Compilation and runtime tests deferred at user request. Preserve software rendering, user-supplied legitimate installation and upstream licensing; no retail assets or ownership bypass. Work only on work/discovery-shadow; all commits end [skip ci].


## Opt-in live D3D2 integration — 2026-12-27

Source commits e4ccfbe (root/texture caches and pins), dd7fb36 (DirectDraw QI opt-in via RECOIL_D3D2 with d3d2-gpu-test), d49dc57 (shared discovery test types), e36206d (HAL CreateDevice), 5a8b2f4 (single HAL and RGB565 enumeration callbacks), cad67dc (provider ABI regression). All uncompiled and untested at user request. Software default retained. This is an experimental live route, not verified retail hardware activation: registry selection HWAPI/TextureMemory_HW, CPU provider address reachability, callback descriptor offsets/caps, COM canonical IUnknown and owner retention, callback allocation retirement and failure rollback need validation/repair. No claim that retail selects HAL or renders correctly. No retail assets or ownership bypass; require legitimately acquired user installation and respect licensing. Never touch main; every commit ends [skip ci].


## Hardware first-run repair — 2026-12-27

Local GPU-feature build and 700 tests passed. Launcher strips RECOIL_* and builds interactive only; direct GPU-enabled binary with RECOIL_D3D2=1 reached retail D3D2 QI then video initialization failed, followed by invalid guest EIP 0x000d90de. Commit 2aa7da01 relocates D3D2 providers from TEB overlap to 0x7ffe_1100–0x7ffe_14ff, moves dynamic traps to 0x7ffe_1500 for prototype builds, adds range assertions and QI/method traces. Repair not yet compiled or replayed. Rebuild with d3d2-gpu-test,interactive and rerun direct launch with RECOIL_DDRAW_TRACE=1. Enumeration acceptance, callback results, GPU rendering and software parity remain unverified. Preserve user-supplied legitimate installation and software default.


