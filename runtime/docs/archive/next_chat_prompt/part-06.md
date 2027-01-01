## Latest continuation — retail screen/video lifecycle disassembly audit (2026-12-25)

Read `runtime/discovery/SHADOW_HANDOFF.md`, section
“Retail command/video lifecycle disassembly audit — 2026-12-25”.

I inspected the uploaded retail `Recoil.exe` (SHA-256
`22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`)
without modifying it. The first observed screen-manager route reaches
`0x42e4d0` from `0x430ee3`; the injected campaign command `0x9c55`
reaches the same manager from handler `0x431270`. Both routes pass through
`0x42e490 -> 0x442c10`. The video guard at `0x4a75f0` returns
`0x5a560001` when global `0x632154` is already set; the legitimate
teardown at `0x4a7740` clears it and shuts the device down.

This confirms the two retail callsites, but does not prove that the second
injection is simply early or that teardown should be forced between them.
Next add/inspect bounded trace records for caller EIP + four arguments at
`0x42e4d0`, manager/screen state around `0x42e490/0x442c10`, the vtable
target at `+0xac`, teardown entry/exit, and `0x632154` around
`0x4a75f0`. Use the trace to establish the correct retail lifecycle before
changing code. Do not clear the flag, synthesize teardown, or suppress the
second video call.

No source behaviour changed in this audit. Capture-order fix
`55703e1` still needs local tests/build/probe validation. Branch remains
`work/discovery-shadow`; never touch `main`; no reset/rebase/force push;
preserve evidence; no CI before 2027-01-01; every commit ends `[skip ci]`.


## New diagnostic instrumentation (2026-12-25)

Commit `091193211026338699aac5b286d7091bead25f07` adds observational-only
retail lifecycle trace records in `runtime/src/cpu.rs`: manager call/arguments
at `0x42e4d0`, common-manager return, vtable slot `+0xac` around
`0x442c10`, video init around `0x4a75f0`, and teardown around
`0x4a7740`. Full record descriptions and interpretation are in
`runtime/discovery/SHADOW_HANDOFF.md`.

No guest state or dispatch behaviour was changed. **Validation has not been
run.** First inspect current branch/worktree and preserve user evidence, then
run the focused and full runtime tests plus the release build. Only after
those pass, rerun the controlled retail experiment and inspect the new
`RETAIL_SCREEN_MANAGER_*` and `RETAIL_VIDEO_*` records. Do not call this a
lifecycle fix until the trace proves the correct retail teardown/transition.

## Fast launch option (2026-12-25)

The user requested a direct launch path that skips test gates. Added
`runtime/tools/recoil_launch.fish`. Run from CachyOS/Fish:

```fish
cd ~/Desktop/HW/reco-recomp
fish runtime/tools/recoil_launch.fish
```

It enforces `work/discovery-shadow`, checks required local retail/MFC/CRT
files, builds the release runtime with `discovery-dispatch` (tests are
intentionally skipped), and launches the existing retail command-sequence
probe with lifecycle traces and PPM framebuffer capture. Evidence is saved
under `~/recoil-launch-<timestamp>/`. This is a diagnostic boot-probe, not
a native desktop game launcher or proof of playable gameplay.


## Fast launch evidence review — 2026-12-25 19:42 IST

Evidence archive supplied by the user: `recoil-launch-20261225-194240.tar.gz`.

### Run identity and command status

- Branch: `work/discovery-shadow`.
- HEAD at run: `b3fb5452c088a65b6c271984cbec6bec8bfcb65d`; preflight says the branch was synced with `origin/work/discovery-shadow`.
- Tracked worktree was clean. Existing untracked `recoil-boot-logs/` archives/directories were present and preserved.
- Retail executable SHA-256: `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`.
- MFC42.DLL SHA-256: `f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1`.
- MSVCRT.DLL SHA-256: `e390b0529fb9ee1214bb68302a4658b578134d92ab76bc5eb48f3badd843d210`.
- Release build exit status: **0**.
- Probe exit status: **1**.
- Guest instructions executed: **25,915,354**.
- Final fatal EIP: `0x000d90de`; previous instruction: `0x004b2d58: ff d6` (`call esi`).
- Final DirectDraw report: mode 640x480x16, `surfaces=0`, `primary=0x0`; no primary framebuffer was captured.

### New lifecycle observations

The trace contains two `RETAIL_VIDEO_INIT_ENTER` records and two manager virtual-call return records. The first video-init path reaches DirectDraw setup calls, including `SetCooperativeLevel`, `SetDisplayMode(640,480,16)`, multiple `CreateSurface` calls, surface methods, and clipper operations. The first manager virtual-call return reports `eax=1`, `screen_index=0xffffffff`, `pending=0`, `video_active=1`.

A later manager transition attempts video initialisation again while `video_active=1`. Retail displays `Failed to initalize video device.`; the manager virtual-call return then reports `eax=0`. The trace subsequently reaches the real teardown routine from caller `0x004f3ca8`, which clears `video_active` from 1 to 0. DirectDraw release/cleanup follows.

The later manager-call diagnostic reports `caller=0x00000001`, which is not a credible return address. Treat this field as an instrumentation/stack-observation limitation; do not infer the true caller from it. Also, `RETAIL_VIDEO_INIT_STATE` is sampled at an early point inside the retail routine (after `ShowCursor` and before later DirectDraw setup calls), not at the complete function return.

### Interpretation

This confirms that the duplicate video-init guard is still reached and the second initialisation attempt fails. It also proves the first attempt proceeded into DirectDraw setup and that retail later performed its own teardown. It does **not** establish that a usable primary surface survived the first attempt, that the screen-manager route was correct, or that a menu/mission was rendered. No Level 1 boot or gameplay milestone is established.

The terminal `0x000d90de` failure remains the unresolved `ADVAPI32.dll!RegCreateKeyExA` IAT path previously identified at slot `0x004cc008`. The final `call esi` is still rejected correctly; do not map the hint/name RVA, synthesize a return target, or add a zero-return bypass.

### Next work order

1. Audit the first DirectDraw initialisation at `0x004a75f0` from its actual call/return path. Determine why the retail manager later retries while the lifecycle flag remains active and why final DirectDraw state has no surfaces.
2. Inspect the full DirectDraw provider trace around each `CreateSurface`, surface interface acquisition/release, and cleanup. Correlate HRESULTs/output pointers and ownership; do not assume provider calls succeeded merely because they were logged.
3. Fix the misleading manager caller capture if the trace point is reading the wrong stack location; keep tracing observational and add a focused diagnostic regression if practical.
4. Reconstruct the legitimate screen transition/teardown order from retail callsites and live trace. Do not force teardown or clear `0x632154`.
5. Only after the video path is understood, implement the correctly typed registry APIs if still reached. Preserve Win32 ABI, output-pointer, handle, and state semantics.
6. Add focused regression tests, update this handoff, then validate the release build and repeat the exact probe. Inspect any PPM before claiming visible output.

### Validation and guardrails

The archive proves the release build passed and the probe ran; it does not provide post-run Cargo tests or formatting results. No new source fix is validated by this archive. Preserve the user's existing untracked evidence. Continue only on `work/discovery-shadow`; never touch `main`; no reset/rebase/force push; no CI before 2027-01-01; all commit messages end in `[skip ci]`.

## Verified retail main menu on work/discovery-shadow

Use `fish runtime/tools/recoil_launch.fish`. Its default command is Game →
Start (`0x68`), and unsupported API calls fail closed. The opt-in campaign
command from the earlier probe re-entered video startup after retail removed
the Campaigns menu. Avoid that sequence for the normal single-player route.

The latest strict runs reached retail screen `0x004edc58` and rendered its
main menu. Inspect `/tmp/recoil-start-render-1/recoil-frame.ppm` and the paired
log. The launch accepted 36M instructions and captured a 640×480 image with
95,946 non-black pixels. Validation passed for formatting, the release build
and both instances of the focused `wsprintfA` test. Mission 1 remains pending.
See `runtime/discovery/SHADOW_HANDOFF.md` for the callsites and diagnostics.

## New Game advances into Mission 1 asset loading

DirectInput mouse replay selects New Game and keyboard replay supplies its name
input. Source color-key blits now render the New Game screen. The launcher
isolates guest writes in each launch evidence directory by default. The
48M-instruction run in `/tmp/recoil-new-game-start-1` opened
`zbd\m1\zrdr.zbd` before the budget expired. Its framebuffer was black.
See the final section of `runtime/discovery/SHADOW_HANDOFF.md` for the exact
replay and evidence. Release build and six focused test instances passed.

## Campaign 1 map and mission initialization verified

The replay renders the Campaign 1 map and enters its game screen initializer.
The discovery runtime now executes the CRT's worker on a separate guest stack
and TEB and provides full-path resolution. The traces in
`/tmp/recoil-m1-thread-1` and `/tmp/recoil-m1-fullpath-1` show the mission loading
its interpreter archive and resolving mission scripts. See the final section
of `runtime/discovery/SHADOW_HANDOFF.md` for the exact boundaries and replay.

`/tmp/recoil-m1-directory-1` passed directory handling, opened the retail
mission's map, textures and animation archives, and reached enemy creation by
the 280M instruction limit. The primary still showed the loading screen. Use
the documented replay with a larger budget to verify the loading callback
returns and the first mission frame renders.

## Mission 1 reached player creation

The corrected x87 stack behavior let the retail loader create the player and
find mission objectives. The loader worker exited normally. The next failure
was a corrupted DirectDraw interface during a blit, before a playfield was
captured. Evidence is in `/tmp/recoil-m1-x87-stack-1`. See the final shadow
handoff section for the failure address, optional write watch and validation.

## Mission 1 advanced past the rasterizer corruption and stack probe

Native x87 checks confirmed reversed register subtract/divide operands. The
correction removed the logged `asin` errors. The boot path now uses the
executable's 1 MiB stack reserve and supports CRT heap reallocation. The next
retail boundary was DirectDraw PageLock at 602,685,066 instructions, with the
surface interface intact. See the shadow handoff for prior trace provenance.

## Mission 1 runs its regular game update

The root cause of the frozen intro countdown was `FILD m64int` decoding the
host tick count as double bits. After correction, the countdown reached zero
and the strict probe completed three regular Mission 1 frame updates, stopping
at `0x0042f82e` after 727,019,552 instructions. The capture still uses the
scripted camera. Local captures and logs are preserved in
`recoil-boot-logs/mission1-20261225`. See the final shadow handoff for details.

## Genuine Mission 1 gameplay verified

Retail accepted the Space press through its camera input handler, cleared its
scripted camera and presented the player tank with the gameplay HUD. The
strict probe completed six regular updates and returned at `0x0042f82e`
after 754,414,813 guest instructions with exit status 0. The capture and log
are in `recoil-boot-logs/mission1-20261225`. The final shadow handoff contains
the reproducible launch command. Verification used headless DirectInput replay.
Live host input and audio remain unverified.

## Graphics and HUD replay at 9681c44

The strict Mission 1 launcher and documented DirectInput replay completed
with exit 0 at the sixth visit to `0x0042f82e` after 754,795,470 guest
instructions. The camera pointer cleared at `0x0042f2a9`. Evidence and the
640×480 frame are in `/tmp/recoil-hud-VdNtwV/evidence/`. The release build
passed. The frame repeats the blank HUD text areas and pale band across
the playfield seen in the earlier capture.

The original Wine reference was blocked by the CD prompt. Use the runtime
captures for comparison. The retail executable contains a bitmap-font
diagnostic and a `zimg_fonts.cpp` reference. The replay also reports failed
loose HUD-directory lookups, while opening packaged assets. Neither
observation establishes the cause. Next, trace font initialization and
the HUD draw callsites separately from the playfield band. The existing
`RECOIL_API_TRACE` can distinguish guest GDI calls from the retail bitmap
path. No runtime source changes were made in this batch.

## Rendering investigation after 9681c44

This compatibility runtime requires a legitimately acquired, user-installed
copy of Recoil. Keep retail executables and assets out of distribution,
respect upstream licences, and preserve the game's media and ownership checks.
The optional Wine reference remains blocked by its CD prompt.

Retail startup calls `0x0046eb20` with ECX zero from `0x00442b43`. It clears
the bitmap-font table at `0x0056179c` and skips the optional bitmap loader at
`0x0046efe0`. The write watch and API trace are in
`/tmp/recoil-font-vmCSMd/evidence/03-probe.log`. Retail uses DirectDraw GetDC,
DrawTextA at returns `0x004baf12` and `0x004baf7a`, then ReleaseDC for its
text surfaces. The runtime advanced the glyph cursor across scanlines, so
later rows shifted out of bounds. Both dispatch implementations now reset X
to the aligned line origin for each row. The second-row pixel assertion
covers the defect. The `draw_text_a` filter passed six tests in each of the
default and discovery configurations.

Use the strict replay in the Mission 1 gameplay section of SHADOW_HANDOFF.
The fix replay is in `/tmp/recoil-hud-fixed-rWXN6N/evidence/`. To reproduce the
font investigation from 9681c44, add `RECOIL_API_TRACE=1` and substitute
`RECOIL_WATCH_WRITE=0x0056179c`. Use a fresh evidence directory.
The pale playfield and minimap regions share RGB (173, 195, 165) in the
baseline. The writer and root cause remain unknown. Trace where that
colour enters the guest backbuffer before changing projection, clipping,
depth or pitch. HUD rasterizer implementation and focused verification are
complete. The patched strict replay passed at the sixth visit to
`0x0042f82e` after 754,942,418 instructions, with the player camera active
and exit 0. Compare `/tmp/recoil-hud-fixed-rWXN6N/evidence/recoil-frame.png`
with `/tmp/recoil-hud-VdNtwV/evidence/recoil-frame.png`. Both still show the
blank HUD fields and pale band. There is no verified visual fix for either.
The font trace separately finished at the same boundary and confirms GDI
text calls during gameplay. The source batch changes only the scanline
cursor and its regression assertions in both dispatch implementations.

### Resume with Sol Low

The additional user-reported rendering defect is missing crate faces
revealing items that should be occluded. Treat this as an independent
diagnostic lead. The cause and exact view have not been verified here.

1. For HUD text, trace one live text surface from DrawTextA through ReleaseDC
   and the source-key blit. The API trace shows guest returns `0x004baf7a`,
   `0x004a86ff` and `0x004a6b0d` in that sequence. Inspect the input text,
   rectangles, packed glyph pixels, key, and final destination before
   changing font loading or compositing.
2. For the pale band, use the existing strict replay with
   `RECOIL_WATCH_WRITE=0x60b9ab36` in place of the camera-pointer watch.
   This is pixel (319,175) of the first 640×480 backbuffer at
   `0x60b63db8`, pitch 1280, in the reproduced allocation layout.
   The watch run in `/tmp/recoil-band-PmCjuO/evidence/03-probe.log` recorded
   early clears, blits and a write at `0x0048f712`. The existing watch
   caps at 16 writes, so early writes cannot identify the gameplay writer.
   Check the saved log and gate a future watch to the player camera or
   first gameplay frame before revisiting projection, clipping or depth.
3. Capture the crate defect through the same runtime once a reproducible
   view is available. Track the front face and the exposed item through
   clipping, culling, depth, drawing order and transparency. Keep these
   as separate hypotheses until the trace identifies where the face drops.

The baseline commit is `9681c44` on `work/discovery-shadow`. This successor
checkpoint validates the rasterizer correction and preserves gameplay.
Overall rendering remains incomplete. Keep the existing logs and avoid
repeating the baseline or optional Wine reference attempt.

## Mission 1 compositor follow-up after 2e8bc3b

The strict camera replay reached `0x0042f82e` on the sixth update after
754,418,385 instructions with exit 0. The saved PPM in
`/tmp/recoil-graphics-trace` is byte-identical to the player-camera baseline.
HUD GetDC, DrawTextA and ReleaseDC produce nonzero packed RGB565 glyph pixels
with the expected pitch. Both dispatchers now reject an invalid DrawTextA DC
with zero and preserve the rectangle. Eight DrawTextA-filtered tests passed
in each configuration. No visual improvement is verified.

Start with the new compositor section in `runtime/discovery/SHADOW_HANDOFF.md`.
Use its gameplay-gated watch and optional RGB565 word filter to trace the
pale band. The HUD compositor, crate geometry and live controls/audio remain
under investigation.

The filtered band watch captured retail `0x00499800` writing the exact
`0xae14` colour via the flat-span rasterizer. Both backbuffers and the
presented primary contained it at the stop. Trace the caller and submitted
polygon before changing clipping, depth or pitch.

The missing HUD blit key came from the ignored `DDSD_CKSRCBLT` descriptor
field. Retail supplies an explicit zero key, so the old provider returned
`DDERR_NOCOLORKEY` even with valid rectangles and populated glyph surfaces.
Both dispatchers now preserve the descriptor key and support keyed Blt.
The regression passed in both feature configurations. The release probe
confirmed successful keyed copies of gameplay text.

The post-fix Mission 1 frame visibly restores the timer, counters and
transmission prompt. It reached the sixth gameplay update with exit 0
after 753,907,726 instructions. All 1,443 differing pixels are in HUD rows.
The pale band remains. The DirectDraw filter passed 16 discovery tests and
14 default tests. Continue with flat-polygon submission and a reproducible
crate view. The headless launcher does not have live input or audio output.

The band span returned through `0x0049278f` and `0x00499b05`. That selects
retail's opaque polygon path for submitted alpha ≥255. The follow-up logs
the material byte and opacity scale for that colour. A separate replay with
held Up and Left inputs is exploring a second Mission 1 camera view.

The pale band's quad submissions start with material opacity 255 and scale
1.0. They reach the opaque path with 255 and layer 0. No opacity-conversion
defect was observed. The matching records come through the object renderer
at `0x0044b5e3`. Prioritize identifying that object and its projected quad,
then use the corrected gameplay input replay for the crate view.

Held Up+Left reached the 16th Mission 1 update and visibly turned the BFT
relative to the neutral replay. The pale band remains at the new heading.
The lower-left panel is the Target Window, a zoomed scene view around the
reticle according to the local retail manual.

## Resume from the rendering checkpoint

The HUD fix is `ec72289` on `work/discovery-shadow`. The successor
checkpoint adds opt-in material tracing and held-key replay, and records
verified headless steering and firing. The latter reached the 16th Mission 1
update after 838,484,788 instructions with exit 0. The node probe reached
the sixth update with exit 0. The relevant tests passed four keyboard
replay, 16 discovery DirectDraw, 14 default DirectDraw and 37 x87 cases.
See the final section of `runtime/discovery/SHADOW_HANDOFF.md`. Start with
the band node and a reproducible crate view. Live host input and audio
remain unverified. Use the local retail installation and preserve all
existing workspace changes and evidence.

## Focused DirectInput verification after 39ed21e

The existing firing replay confirms a shifted reticle and visible firing
effects in Mission 1. The earlier Up-only probe delivered the held key
but ended before capture. See the final DirectInput section of the
handoff for the short forward check and its evidence.

The short Up-only replay reached regular update 12 with exit 0 after
801,170,416 instructions. Its frame shows the BFT advancing straight
toward the striped barrier. Forward movement and firing are visually
verified through headless DirectInput replay. No input code was changed.
The new forward frame and existing firing evidence are preserved locally
under `recoil-boot-logs/mission1-compositor-20261226/`.

## Pale-band background audit after 40d6994

The visible `0xae14` comes from a retail scene quad's opaque span writer.
The observed DirectDraw clear wrote `0x3eb0` at that location. The final
span writes colour only, and the earlier guest span-preparation routine's live
target and accepted spans remain unverified. Existing frames show the
band moving with the view. The exact scene model is still unidentified.
Horizon and ocean assets exist locally, but there is no node-to-asset
mapping yet. No evidence connects missing crate faces to this span.
See the final section of SHADOW_HANDOFF before adding another trace.
No runtime changes or new replays were made.

## Horizon identity after 57104c5

The exact-word probe identifies the band quad as the retail `horizon`
scene node. Its address matches the global populated by the game's named
lookup. The material is opaque and flat. Clip flags were `0x1f`, and the
observed span callback was `0x00490ae0`. The callback compares overlapping
spans before the colour-only write. No incorrect comparison, draw order,
fog or crate interaction was established. The final horizon section of
SHADOW_HANDOFF records the model, material and call sites.

The release replay reached update six with exit 0 and visible HUD text.
The band persists. The local compositor evidence directory contains the
new horizon trace and frame.

## Horizon span coverage after c25581f

At the watched pixel (319,175), the horizon loses to nearer resident
spans wherever the test captured overlap. For x=173–469, residents
starting at x=354 left only x=173–353 to emit. The watched pixel lies
inside that gap, and the pale word was written afterwards. No visibility
defect was confirmed. The blocker is a matched retail view or evidence
that a required nearer primitive was dropped before span insertion.

The release replay reached update six with exit 0 and visible HUD text.
The band is still present. All 37 targeted x87 tests passed. The
opt-in span trace and frame are recorded in the final handoff section
and local compositor evidence directory. No rendering fix was applied.

## Dock and ocean diagnosis after 06f2919

The local archive maps the pale horizon to authored flat material 216
and maps the ocean surface to material 208 and texture `ocean1`.
Retail storyboard stills show a dark surface extending from the dock
toward the cliffs, but the reference camera and renderer are unmatched.

The replay traced ocean tiles `g327`, `g328` and `g15`. A `g15` face
covering x=319 passed clipping after projecting to rows 223–241, already
below the watched row 175. The captured gameplay frame still has
RGB (173,195,165) at (319,175). The next step is a matched camera and
transformed-face comparison to establish whether the water projects
too low or whether another expected face is absent. No renderer
behaviour changed. See the final handoff section for the local traces,
archive inspection and experimental probe.

## Ocean plane and Target Window after 0911659

The lower-left panel zooms the scene around the reticle. It repeats the
same horizon colour and provides no independent radar or texture clue.
At x=319 the existing projected `g15` ocean points fit a vanishing row of
204.04. Positive reciprocal depth places the sampled plane below that
row, so it cannot reach the watched row 175 in the traced camera pose.
Texture binding cannot explain that coverage gap. Establish a matched
retail camera pose or the expected nearer primitive before applying a
fix. No new replay or renderer change was made.

## Camera projection and pre-span audit after d653b2f

The retail projection loop passed a focused runtime execution check
with synthetic vertices, including the binary32 reciprocal-depth
store and Y reload. Static review found the expected x87 compare/pop
semantics for the near/far clip branch. No compatibility discrepancy
was identified in those paths. The blocker remains the retail camera
pose or a specific nearer primitive that should cover the gap. Both
hypotheses remain open. No runtime change or gameplay replay was made.

## x87 precision control after b83e9e4

Basic arithmetic and square root now round to a 24-bit significand in
guest single-precision mode without reducing the backend exponent range
to binary32. Native x87 confirmed the rounding discrepancy. The focused
x87 filter passed 39 tests. Extended precision and exact single-step
rounding at edge cases remain limited by the binary64 backend.

The release replay reached Mission 1 update six with exit 0. The
pale band is still visible at the comparable camera position, with
the same RGB at (319,175). This corrects x87 precision handling within
the current backend. The band remains unresolved.

## Camera handoff audit after cc1ae175

Retail `0x0045d6b0` is a scripted-state restore wrapper, and
`0x00471de0` dispatches input polls. The frame invokes scene update later
at `0x0042f2d7`. The restore helper has matrix-copy and component
setter paths. A focused test of the component setter's x87 sequence
passed for coordinate order and preservation of the equality flag.
No concrete camera discrepancy was identified. The saved transform
still lacks a matched retail reference. No runtime change or replay
was made. See the final section of SHADOW_HANDOFF for call sites.

## Near/far clipping audit after 2ebea386

The retail routine called at `0x004776cf` matched native i386 in 24
synthetic differential cases covering near/far flags, on-plane and
crossing vertices, rejection, and XYZ/UV interpolation. Acceptance,
vertex count and accepted output bytes matched. No clipping fix was
justified. No runtime change or gameplay replay was made. See the final
section of SHADOW_HANDOFF for the case details.

## Backface and polygon-rejection audit after 8c41a02

The retail camera-space normal/dot test and projected area reject
matched native i386 in 45 synthetic cases, including both windings,
edge-on and collinear faces, and a near-threshold thin face. Decisions,
flags, and normal/dot results matched. No emulation correction was
justified. No runtime change or gameplay replay was made. See the final
handoff section for the tested addresses and local result summary.

## Scene submission audit after 0f958ac

The isolated retail node and child submission gates matched native
i386 in eight cases. The test includes visibility flags, child
counts in the loop, null entries, selectors and both bound-gate
outcomes. The fixture supplied the bounding result and recorded the
callbacks. It did not validate live bounding inputs. Existing
Mission 1 traces prove that several nearby ocean and dock nodes enter
the renderer. A specific missing node and its expected visibility
remain unidentified. No runtime change or replay was made.

