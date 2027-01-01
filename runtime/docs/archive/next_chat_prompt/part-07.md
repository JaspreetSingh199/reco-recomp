## Bounding-volume audit after ba3ce45

Seven native i386 differential cases exercised the retail bounding
calculation with an explicit translated matrix and empty span rows.
Transformed centres, projection, horizontal bounds, flags and
acceptance matched for visible, partial, boundary and offscreen cases.
No runtime change or replay was made. To relate this to Mission 1,
identify a specific missing node and its live bounding inputs.

## Native projection rounding after e02d9c15

The retail projector matched native i386 under round-to-nearest.
Directed modes exposed a confirmed mismatch in x87 binary32 stores.
FST/FSTP now use guest rounding, and all 108 sampled reciprocal-depth
stores match. Some X/Y differences remain under directed arithmetic.
The final handoff section records the differential and replay.

All 40 targeted x87 tests passed. The release replay reached gameplay
update six with exit 0 and visible HUD text. The pale band remains
visible in the saved frame.

## Mission 1 asset-loading audit after 3c5b135

A loader-only run stopped after retail node fixups. The local Mission 1
`gamez.zbd` matched all 6,000 descriptor count fields and 2,170
named node-to-model references. Seven horizon and dock/ocean samples
also matched vertex coordinates, face flags and material bindings.
The decoded model payload ended at the declared node section.
See the final handoff section for the exact scope and local evidence.

No asset-loading discrepancy was confirmed. The temporary probe was
removed and no runtime fix or gameplay replay was made. The pale band
remains unresolved. For any follow-up, identify a specific missing
primitive before expanding the asset audit.

## x87 integer stores after 04a8aa7

FIST/FISTP now check the signed destination range after guest rounding.
Masked invalid stores integer indefinite and sets IE. Unmasked invalid
sets IE/ES/B and suppresses the write and pop. Valid inexact stores
update PE and C1. All 900 native x86 differential cases and 41 targeted
x87 tests passed. No Mission 1 dependency on the corrected exceptional
behaviour was established, so no gameplay replay was run. The pale band
remains unresolved.

## Renderer selection audit after 8ca9b65

Fixed DirectDraw GetCaps to preserve `DDCAPS.dwSize` and report
basic blits in the software HEL capabilities. The old provider wrote
the structure size where it intended to write flags. Corrected the
graphics diagnostic's Direct3D2 pointer. Retail fallback, HWAPI,
texture-tier selection and the earlier D7VK/DXVK/D3D6 research are
mapped in the final shadow handoff section.

All 14 targeted DirectDraw tests passed. One Mission 1 replay reached
gameplay update six with the software `texture6.zbd` pack. The inspected
frame still shows the pale band. No renderer or archive mismatch was
found and no graphics backend was added.

## Native span visibility audit after e51c854

All 91 isolated native i386 cases matched the runtime. The horizon
case reproduced the prior trace: the candidate at x=173–469 emitted
only x=173–353 and kept both nearer residents. Equal-depth, crossing
depth, split and replacement cases matched native, as did the final
flat pixel writer. No discrepancy was confirmed. No runtime change
or gameplay replay was made. The pale band remains unresolved.

## Tank descent and ground contact after 0661a4c

DeepSeek's saved trace confirms a stationary tank descends from
Y=3.275 to −2.975 and the chase camera follows four units above it.
The tank crosses the local Y≈0 rendered water level. All 77 sampled
collision record counts are zero. The expected collision surface
and why the query yields no records remain unverified, so no
runtime fix or new replay was made. The pale band remains visible.

## Collision grid rounding after a84fde9

The baseline replay sent the tank's contact queries to cell (9,12)
instead of (8,11). MSVCRT floor uses FRNDINT, and the runtime ignored
the guest rounding mode there. FRNDINT now respects that mode.
All 42 targeted x87 tests passed and native x86 agreed on all 16 test
combinations. No solid height was established at the sampled spawn
positions. The sole replay was diagnostic and pre-fix. It still
showed descent, empty contacts and the pale band. Post-fix gameplay
impact is unverified.

## Mission 1 post-fix validation at 9b491fa

One replay reached gameplay update six with exit 0. All 14 traced
queries selected cell (8,11) instead of (9,12). Populated player
contact slots rose from 0/105 to 105/105. Tank and chase camera Y
stabilized near 3.210 and 7.835. The saved frame shows the roadway
and terrain where the pale band had been. No runtime changes were
made during validation.

## Interactive launcher

Run `fish runtime/tools/play_recoil.fish` after one-time `--setup`
with the retail installation and local 32-bit MFC/CRT DLLs. See the
README for paths, display modes and logs. The launcher uses SDL2 for
presentation and live input over the existing software renderer.
Interactive startup, a Mission 1 frame with the corrected horizon,
and clean desktop-window close were observed. The direct launch
also worked with saved settings and no environment overrides.

## Interactive Mission 1 performance after e8b9169

Removing heap allocations from instruction fetch and common scalar
memory accesses raised the 12-frame release benchmark from 0.275 to
0.751 FPS and from 2.99 to 8.16 million guest instructions per second.
Mean frame time fell from 3,636 to 1,332 ms. Both runs executed about
10.87 million instructions per frame. The 30 FPS target remains unmet.
Guest execution and executable-memory checks still dominate. The
optimized capture shows normal terrain in the former pale band area.

## Executable fetch after a39cd02

A single-byte executable-section fast path improved the same 12-frame
Mission 1 benchmark from 0.751 to 0.881 FPS (1,332 to 1,136 ms per
frame). It reads live backing bytes and checks current section permissions.
The 30 FPS target remains unmet. See the final shadow handoff for limits.

## Hardware renderer feasibility after 435acf2

The current interpreter intentionally falls back to software because it
provides no Direct3D2 device. Existing research identifies DirectDraw2,
Direct3D2, Direct3DDevice2, texture handles and 2D/3D composition as the
relevant seam. D7VK cannot be dropped directly into this Linux Rust process.
The shortest proof is a separate authorized 32-bit Windows/Wine harness
using pinned D7VK, followed by an explicit guest-to-host graphics bridge.
The final shadow handoff records requirements and unresolved format/state
coverage. No hardware support has been implemented or advertised.

## Native D7VK build attempt after 98d0d4e

Pinned D7VK source includes DXVK Native, but the Linux DirectDraw build
fails after local Meson fixes because the native header bundle lacks
`ddraw.h`. Its DirectDraw layer also requires a proxied DirectDraw
implementation. The Vulkan core and WSI static libraries built locally.
No GPU backend or synthetic draw was integrated. See the final handoff
for build logs, licensing and bridge requirements.

## Direct3D2 prototype after b1db001

The optional `d3d2-prototype` feature adds checked copies of guest
TL vertices, triangle topology and 16-bit indices, plus snapshots of
registered DirectDraw surfaces through existing format conversion.
It does not register Direct3D COM objects or report hardware devices.
Synthetic marshalling and RGB565 tests passed. GPU drawing, device
enumeration, surface synchronization and Mission 1 hardware validation
remain outstanding. See the final shadow handoff for the chosen route.

## Offscreen GPU proof after 1d10bfe

The opt-in `d3d2-gpu-test` feature submits a synthetic indexed triangle
from owned TL vertex buffers to an offscreen EGL/GLES2 target and reads
pixels back. Host testing used AMD Radeon hardware and passed; sandbox
Mesa llvmpipe also passed. This is a validation path, not a Direct3D
backend. COM, GPU render states, textures, synchronization and Vulkan
integration remain open. Hardware enumeration is still disabled.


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

The hardware launcher opens on the local desktop and the 46 focused
Direct3D/DirectDraw/input tests pass. In the deterministic X11 test,
startup and the New Game replay advanced, but device creation failed
at guest `0x004a9b48` with `EGL context creation failed (0x3002)` before
Mission 1. The test build temporarily selected replay input and was
restored. Actual Mission 1 presentation and controls remain unverified.
See the final shadow handoff for logs and the new blocker.

## Hardware Mission 1 visible on X11

Fixed the X11 SDL/GLX conflict that caused offscreen EGL
`eglMakeCurrent` to fail with `0x3002`. Hardware mode now uses a CPU
window surface on X11, while offscreen GPU work releases and restores
any EGL binding on the host thread. Normal `play_recoil.fish --hardware`
entered Island Storm through live menu input. Desktop captures show the
intro camera and then the player tank, terrain, reticle and HUD. The game
closed with exit 0. Focused tests passed (37 D3D2, 9 DirectDraw, 1 live
input). See the shadow handoff for local evidence. Full Wayland gameplay
and isolated tank displacement were not verified.

## Hardware Mission 1 performance on X11

The same 12-scene Mission 1 release replay improved from 2.268 to
2.610–2.803 FPS (440.93 to 356.77–383.07 ms/frame). Exact RGB565 conversion and removal
of redundant SDL clears reached 2.490 FPS. Retaining the EGL target
and validating/reusing packed texture snapshots and GPU uploads reached
2.583 FPS. The guarded flat, unpaged byte-fetch path reached 2.803 FPS
while still reading live executable memory. Desktop captures verified
the player view and forward movement using a live Up key hold.

Guest execution and other dispatch work remain the limiting cost
(335–357 ms/frame), ahead of framebuffer conversion, presentation and
texture upload. The retained EGL target still restores SDL's binding
around drawing. Use `RECOIL_HW_PROFILE=1` with the normal hardware
launcher for a bounded timing sample. See the shadow handoff for
methodology, numeric breakdown, tests and capture paths.

## Execution backend proof of concept

Selected tiered dynamic recompilation for further work. The opt-in
Linux x86-64 test harness compares the current interpreter, cached
decoded ALU blocks and actual native emission on the existing guest
state model. Three differential tests passed. Guarded native execution
was 2.15–3.01× faster across the three synthetic workloads. Live
executable byte validation and boundary handling consumed most of the
guarded time. The game continues to use its existing interpreter.

See [execution backend decision and benchmarks](runtime/docs/EXECUTION_BACKEND_POC.md).
Next sample the hardware Mission 1 instruction and exit mix, then test
page generations and precise scheduler/fault exits before integration.

## Mission 1 executable-page and native-tier checkpoint

The opt-in Linux x86-64 tier now runs in genuine X11 Mission 1 gameplay.
It uses primary PE executable-page generations, native integer blocks
with direct conditional exits, and a checked counted keyed-copy
translation. The interpreter handles other instructions and all
unsupported CPU, memory and scheduling conditions.

Completed Mission 1 updates measured 2.809 FPS with the interpreter,
3.127 with page-cached fetch alone, 2.694 with the first native tier,
and 3.039 with filtered entry and keyed copy. The final 24-update run
measured 2.912 FPS (p50 335.37 ms, p95 405.01 ms, p99 409.61 ms).
The final tier covered 21.3% of retired instructions. X11 captures
showed gameplay and a live Up-key movement check passed on the first
native tier. The 30 FPS target remains open.

For the fastest observed mode, use `RECOIL_NATIVE_BLOCKS=fetch`.
For the experimental translator use `RECOIL_NATIVE_BLOCKS=1`.
The normal launcher uses the interpreter by default. See the shadow
handoff for reproduction, tests and remaining bottlenecks.


## Native rejected-candidate cache checkpoint

Commit `962eb994253bed6028a377fea6cf968d96842508` skips repeated native candidate filtering and full stamp acquisition for previously rejected hot candidates while their executable-page generation remains current. This shortcut only returns to the interpreter; successful translations retain all existing checks. Added regression `native_cache_rejected_candidate_retries_after_code_write` to verify a rejected MOV/NOP sequence becomes eligible after a guest code write. Compilation, tests and gameplay A/B remain pending on the local machine. Fetch-only remains the fastest measured mode (3.127 updates/s); final prior native tier 2.912 updates/s. No performance gain claimed for this patch. Next run focused native tests and compare fetch-only versus native with identical update windows; pursue checked memory/x87 decode reuse next. Preserve software mode, user-supplied legitimate game installation and upstream licensing. Never touch main; every commit ends [skip ci].


