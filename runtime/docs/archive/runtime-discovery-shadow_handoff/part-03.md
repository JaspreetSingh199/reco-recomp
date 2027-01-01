## Campaign 1 map and mission initialization

`/tmp/recoil-m1-load-1` reached the Campaign 1 map and accepted game screen
`0x004f3eb0`. Its capture shows the retail map and start marker. At
124,529,363 instructions, native MSVCRT stopped at `CreateThread`
(`0x78017767`). Retail calls `_beginthread` at `0x00404214` for its
`0x00404280` worker. The worker signals readiness and renders while the
main thread loads mission content.

The discovery runtime now schedules the real CRT thread entry on its own guest
stack and TEB. It retains per-thread register, x87, TLS and callback state,
honors suspended creation and resumption, and coordinates sleep and critical
sections. The focused test exercises a suspended worker, lock contention,
the guest callback and return to the creator.

`/tmp/recoil-m1-thread-1` passed thread creation, opened `zbd\interp.zbd`,
and stopped in CRT path conversion. `GetFullPathNameA` now resolves guest
DOS paths and supplies the required length and file-part pointer. The follow-up
`/tmp/recoil-m1-fullpath-1` advanced to mission script processing and stopped
at the CRT's `CreateDirectoryA` call at instruction 126,371,048. The two path
test instances, thread test, and default runtime `cargo check` passed.

`/tmp/recoil-m1-directory-1` passed directory handling. The existing retail
`zbd` and `zbd\m1` directories correctly returned `ERROR_ALREADY_EXISTS`.
Retail opened `gamez.zbd`, `texture6.zbd`, `maps\m1.zmap` and `anim.zbd`.
The retail log reached enemy creation before the 280M budget expired. The
captured primary still shows the campaign loading screen. For longer reruns
of the same route, set `RECOIL_LAUNCH_TRACE=0` to omit instruction and manager
traces while retaining file and input diagnostics.

## x87 fixes carry Mission 1 past player creation

A 900M probe first stopped at 315,688,944 instructions on retail `FSINCOS`
(`0x0047405d`). After implementing its two-result stack behavior, the next
probe reached HUD and player creation and found an x87 stack overflow at
`0x00474892`. Retail disassembly shows pairs of operands around `FPATAN` at
`0x00474d3b` and `0x00474d5a`. The old handler neither read the second
operand nor popped the stack. The x87 batch corrects that behavior and the
related two-operand logarithm instructions. All 36 focused x87 tests passed.

`/tmp/recoil-m1-x87-stack-1` reached objective lookup and the loading worker
exited normally. At 649,637,813 instructions a surface `Blt` vtable read at
`0x004a6b0a` used `0x08c408c4` from the destination interface
`0x60bf9ec0`. The value resembles pixels and the interface is adjacent to
a surface allocation. The primary still showed the Campaign 1 loading art.
The guest also logged several `asin` domain errors. Their cause and relation
to the invalid interface are unverified.

The strict launcher enables fault provenance independently of discovery
bypasses. To trace the interface's writer, use the same replay with
`RECOIL_WATCH_WRITE=0x60bf9ec0`. This caps the trace at 16 overlapping writes
to the watched word and records the executing instruction and value.

## Corrected rasterizer arithmetic and process allocation paths

The write watch in `/tmp/recoil-m1-raster-1` confirmed the retail renderer's
`PUSH WORD` at `0x0049effb` crossed the 640×480 back buffer's bottom edge
while drawing spans from `0x00497916`. Native x87 opcode checks showed that
the emulator reversed both subtract and divide operands in the `DC` and `DE`
register-destination forms. Correcting those forms eliminated the logged
`asin` errors and moved execution into the retail stack-probe routine before
the invalid surface call.

The executable declares a 1 MiB PE stack reserve. The boot path now backs
that bounded reserve below fixed CRT and TEB storage while preserving the
small-stack CPU test fixtures. `/tmp/recoil-m1-pe-stack-1` passed the stack
probe and reached native CRT `HeapReAlloc` at 517,307,270 instructions.

`HeapReAlloc` preserves the allocation contents, supports in-place growth
where available, and zeroes only the requested new bytes. The follow-up in
`/tmp/recoil-m1-heap-realloc-1` reached surface `PageLock` at 602,685,066
instructions with the interface intact. The primary still showed loading art.
The PageLock and PageUnlock providers now maintain per-surface system-memory
lock counts, independent of ordinary pixel locks.
[Microsoft DirectDraw PageLock documentation](https://learn.microsoft.com/en-us/windows/win32/api/ddraw/nf-ddraw-idirectdrawsurface7-pagelock)

Release build, 36 x87 tests, 61 stack tests and 4 heap tests passed.

## Mission 1 game loop verified

After PageLock and PageUnlock, the 900M-instruction run captured the retail 3D
dock and terrain at 640×480. The intro countdown then stayed at exactly 1.0
across frames. The writer at `0x0042f6e1` subtracts a delta computed from
`GetTickCount`. The emulator decoded `FILD m64int` as raw double bits, rounding
the timer value to zero when retail stored it as a float. The corrected
instruction converts a signed 64-bit integer to the x87 numeric value.

The strict run in `/tmp/recoil-m1-fild-1` recorded the countdown from 1.0 to
0.0 in 0.125-second steps. It then reached the third return from the normal
Mission 1 frame update at `0x0042f82e`, after 727,019,552 instructions. The
frame shows the dock from the scripted camera. The guest log contains its
startup header and no math errors. Local evidence is preserved in
`recoil-boot-logs/mission1-20261225`.

The opt-in `RECOIL_PROBE_STOP_AFTER=0x0042f82e,3` observes the configured guest
instruction boundary and captures the framebuffer at the third visit.
Validation passed for the release build, 37 x87 tests and the probe boundary
test. The two PageLock tests also passed.

## Mission 1 gameplay verified with the player camera and HUD

The final strict probe delivered Space through the keyboard read in retail's
camera handler. Retail cleared its own scripted camera pointer at
`0x0042f2a9`, then completed six regular Mission 1 frame updates. The probe
stopped at `0x0042f82e` after 754,414,813 instructions, with exit status 0.
The 640×480 capture shows the player tank, targeting reticle, minimap and HUD.
The archive reads identify Mission 1, including `maps\m1.zmap`. Validation used
headless DirectInput replay. Live host controls and audio remain unverified.

See `recoil-boot-logs/mission1-20261225/gameplay-frame.png` and
`recoil-boot-logs/mission1-20261225/player-camera-probe.log`. For reproduction
from the repository root, use the default retail installation and run:

```fish
env RECOIL_REPLAY_KEYS='0x13@0x004f32c8;0x12@0x004f32c8;0x2e@0x004f32c8;0x39@0x004f3eb0/0x0046fa4b' \
    RECOIL_REPLAY_MOUSE='27,-124,0@0x004edc58;0,0,1@0x004edc58;0,0,0@0x004edc58;75,248,0@0x004f32c8;0,0,0@0x004f32c8;0,0,1@0x004f32c8;0,0,0@0x004f32c8' \
    RECOIL_FILE_TRACE=1 RECOIL_WATCH_WRITE=0x004f3a90 RECOIL_LAUNCH_TRACE=0 \
    RECOIL_PROBE_STOP_AFTER=0x0042f82e,6 RECOIL_LAUNCH_STEPS=1200000000 \
    fish runtime/tools/recoil_launch.fish
```

The optional keyboard return address holds the Space press for the actual
camera poll. Its release remains eligible on the next keyboard poll. Both
targeted keyboard replay tests and the release build passed.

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

## Mission 1 compositor investigation after 2e8bc3b

The first gated probe in `/tmp/recoil-graphics-trace` reached the sixth
gameplay update at `0x0042f82e` after 754,418,385 instructions with exit 0.
Its framebuffer is byte-identical to the saved player-camera baseline.
The HUD fields and pale band are still visible as defects.

`RECOIL_HUD_TRACE=1` correlates DrawTextA, GetDC and ReleaseDC with surface
handles, rectangles, pitch, masks, staged colour counts and packed output.
For example, surface `0x61bd0a58` is 169×17 RGB565 with a 340-byte pitch.
ReleaseDC recorded 866 foreground pixels, 471 shadow pixels and 1536 black
pixels. Its first packed pixel was `0xfb8c`. The measurement calls use a
valid compatible DC and DT_CALCRECT. The actual draw calls use the surface DC
and its selected bitmap. Invalid handles previously returned a positive
height even in DT_CALCRECT. Both dispatchers now return zero and leave the
rectangle intact. Eight DrawTextA-filtered tests passed in each build
configuration. The live trace did not show invalid handles.

The byte watch now arms on `RECOIL_WATCH_WRITE_AFTER_EIP`. The original
16-record cap remains. The first gameplay records at `0x60b9ab36` include
guest writes from `0x0048d4f4`, a DirectDraw colour fill from the call at
`0x004a8258`, and the retail textured-span PUSH WORD at `0x0049ef8d`.
Those samples did not capture the displayed `0xae14` pixel. Reuse the
strict replay above with `RECOIL_HUD_TRACE=1`,
`RECOIL_WATCH_WRITE=0x60b9ab36`, `RECOIL_WATCH_WRITE_AFTER_EIP=0x0042f2a9`
and optionally `RECOIL_WATCH_WRITE_WORD=0xae14` to count only writes of the
exact pale RGB565 word. The probe reports the final bytes at the same surface
offset across matching DirectDraw buffers.

The word-filtered probe in `/tmp/recoil-graphics-band-word` captured the band
writer. Retail `0x00499800` wrote `0xae14ae14` via PUSH EAX when the rasterizer
uses ESP as the span pointer. Disassembly identifies the flat-colour span
routine at `0x004997d0`, installed through `0x006320b0`, with call sites at
`0x00492789` and `0x00493dbe`. The exact pale word was present at the same
offset in both backbuffers and the primary at the gameplay stop. This run
reached the sixth update at `0x0042f82e` after 754,787,998 instructions with
exit 0. Establish which caller and material or polygon selected the flat
span before changing the renderer.

The wider DirectDraw trace in `/tmp/recoil-graphics-composite` completed
gameplay but recorded no qualifying successful HUD Blt. That trace ran
after empty-rectangle and missing-key checks, so absence of a record cannot
exclude a Blt request. Retail `0x0048f500` can route a sprite to either the
DirectDraw wrapper at `0x004a69e0` or the software callback initialized to
`0x0048f560`. Trace the request before early returns and correlate its
source surface with ReleaseDC. Keep crate culling and draw order open
until a reproducible view identifies the missing primitive.

### HUD source colour key root cause

The complete pre-fix trace is in `/tmp/recoil-graphics-routes`. Retail calls
the keyed Blt through `0x004a6b0d` with valid rectangles and flags
`0x01008200`, but the source had no registered key. Retail's CreateSurface
call at `0x004a845f` uses a zero-initialized 108-byte descriptor with
`dwFlags=0x00010007`. That includes `DDSD_CKSRCBLT` and gives
`ddckCKSrcBlt={0,0}`. The dispatchers previously ignored that field, causing
the discovery blitter to return `DDERR_NOCOLORKEY`.

Both dispatchers now retain the descriptor key, including an explicit zero.
The legacy dispatcher also implements the same packed-pixel source-key
copy used by the discovery dispatcher. The regression exercises the
missing-key error and verifies that a surface created with a zero key
preserves the destination under matching pixels while copying glyph pixels.
The targeted filter passed in both feature configurations. The release
replay in `/tmp/recoil-graphics-keyfix` traced successful copies for Mission 1
text, including the 41×13 surface at destination (550,5).

The gated band trace identified the immediate flat-span caller
`0x00492789` through return address `0x0049278f`. The flat-polygon routine at
`0x00492000` is called at `0x00499b00` and `0x0049a818`. The follow-up
`/tmp/recoil-graphics-flatcaller` records its caller frame on the exact-word
watch. For audio, the current DirectSoundCreate provider returns E_FAIL.
The headless launcher exercises replay input and PPM output. Live host input
and audio remain unverified.

Visual verification passed for the HUD. The frame at
`/tmp/recoil-graphics-keyfix/recoil-frame.png` displays the timer, counters
and incoming-transmission prompt. Compared with the baseline, 1,443 pixels
changed in HUD rows, including 351 at the top. The run reached the sixth
Mission 1 update at `0x0042f82e` after 753,907,726 instructions with exit 0.
The pale band remains. The broader DirectDraw filter passed 16 discovery
tests and 14 default tests.

The gameplay word watch recovered the complete span path through return
addresses `0x0049278f` and `0x00499b05`. At `0x00499af2` the guest chooses
the opaque path when the submitted alpha is at least 255. That establishes
the selected path, not why the upstream producer submitted that opacity.
There are two callers at `0x00477a1a` and `0x00477b05`. Both scale a byte
from a submission record using the float at `0x0057d964`. With the existing
word watch enabled, the new `RETAIL_FLAT_POLYGON` record reports the original
byte, scale, submitted alpha and caller for the watched colour after arming.

To get a second camera view for geometry investigation, append
`;+0xc8@0x004f3eb0/0x0046f6c3;+0xcb@0x004f3eb0/0x0046f6c3` to the strict
keyboard replay. These are the retail manual's Up and
Left controls. The replay parser now accepts separate `+` press and `-`
release tokens as well as the existing tap syntax. Stop at
`RECOIL_PROBE_STOP_AFTER=0x0042f82e,24` to allow the held input to take effect.
The scripted camera poll returns at `0x0046fa4b`. Retail
`0x00471e2a` calls the other keyboard path, which returns at `0x0046f6c3`.
The keyboard replay filter passed four tests. This is a headless input
probe, with no claim of live control or firing.

The material replay reached the gameplay boundary with exit 0 after
754,309,971 instructions. The matching four-vertex polygons entered through
the object draw callback at `0x0044b5e3`, with source opacity 255, scale 1.0,
submitted opacity 255 and layer 0. The opaque path is consistent with the
input. Follow the object, its material record and projected quad through
submission and ordering. No change to opacity or geometry is justified by
this trace alone. Filtered trace records are preserved under
`recoil-boot-logs/mission1-compositor-20261226/`.

The initial extended replay used the camera poll for the movement inputs.
Its log contains only the usual menu and camera transitions, so its later
frame is useful as a neutral baseline but does not verify piloting. It
reached 24 updates after 902,183,708 instructions. The corrected replay
uses the regular gameplay poll and writes to `/tmp/recoil-graphics-piloting`.

The original local manual (`docs/index.html`, Game Screen and HUD) identifies
the lower-left panel as the Target Window. It renders a close-up around the
reticle. The repeated band there is consistent with the same scene draw.
The corrected held-input replay delivered three additional events at the
regular gameplay poll, including the pending Space release and both arrow
presses. Compare its frame against the neutral 24-update probe before
claiming vehicle motion. The targeted x87 filter passed 37 tests.

The corrected Up+Left replay reached the 16th regular update at
`0x0042f82e` after 781,052,243 instructions with exit 0. The capture at
`/tmp/recoil-graphics-piloting/recoil-frame.png` shows the BFT turned against
the striped barrier. The neutral 24-update capture retains the rear view.
This verifies a steering response through DirectInput replay. The pale
band persists from the new heading. A separate Up-only run targets a
forward view for the crate investigation.

### Checkpoint validation and next work

The node probe reached the sixth gameplay update after 754,647,723
instructions with exit 0. Captured flat submissions correlated to scene node
`0x6183ca60` in that run with material flags zero. The checked-in probe
reports the node and material metadata. The temporary vertex-array dump
was removed because its fourth sample was outside the three-point basis.
The release build and focused tests cover the resulting checkpoint.

The mouse replay at `/tmp/recoil-graphics-fire` reached the 16th update after
838,484,788 instructions with exit 0. The frame shows the shifted reticle
and cyan firing effects at the BFT's guns. This verifies a gameplay mouse
and firing response through replay. Live host input and audio remain open.
Before and after screenshots and filtered traces are preserved locally in
`recoil-boot-logs/mission1-compositor-20261226/`.

1. Match node `0x6183ca60` to its scene model and compare its projected
   polygon and draw order with a matched retail view. The band writer and
   opaque material are established. Its visual root cause remains open.
2. Capture a specific crate and viewing angle. Trace its face submission,
   clipping, winding, culling and occlusion before changing depth or
   transparency.
3. Verify live controls and audio after rendering is stable. The current
   proof covers headless steering and firing.

The validated HUD fix is `ec72289` on `work/discovery-shadow`. Retail
media stays local and must be supplied by the user. Keep the existing
unrelated worktree changes and evidence.

The Up-only probe in `/tmp/recoil-graphics-forward` received its held-key
event, then exited with status 143 before the 40-update capture. No crate
view was validated. The final discovery release build completed
successfully.

### Focused DirectInput verification after 39ed21e

The saved firing probe supplied a relative mouse movement of (8, -3)
and 23 held-left samples on the gameplay screen. It stopped at the
16th regular update with exit 0. The saved frame shows the shifted
reticle and cyan effects at the gun barrels. The input records and
frame together verify a response to aim and fire through DirectInput
replay. The earlier Up-only probe ended before frame capture, so its
keyboard event was evidence of delivery only.

The short Up-only replay appended `;+0xc8@0x004f3eb0/0x0046f6c3`
to the strict keyboard sequence and used
`RECOIL_PROBE_STOP_AFTER=0x0042f82e,12`. It exited 0 at the 12th update
after 801,170,416 instructions. Compared with the stationary gameplay
captures, the BFT keeps its heading and advances toward the striped
barrier. The vehicle appears smaller in the chase view, and the barrier
is now immediately ahead. This verifies forward movement visually.
No numerical vehicle position was captured. The new frame and filtered
log are in `recoil-boot-logs/mission1-compositor-20261226/` alongside the
firing evidence. No input compatibility code changed.

### Pale band and background hypothesis after 40d6994

The saved write watch distinguishes the DirectDraw colour fill at
`0x004a8258` (RGB565 `0x3eb0` at the watched location) from the visible
band. The band word `0xae14` is written at `0x00499800` by the retail
opaque span routine. Its caller at `0x00492789` passes a span length and
destination into `0x004997d0`. That final writer stores packed colour and
performs no per-pixel depth comparison or depth write. This observation
applies to the final span writer. Earlier span preparation at
`0x00492754` calls a guest-selected span-preparation routine through
`0x006320a4`. The saved trace does not resolve its live target or establish
that it selected the wrong spans.

The quad trace ties matching colour to a node submitted through the
ordinary scene callback at `0x0044b5e3`. The projection path includes
conditional clipping calls at `0x0047792e` and `0x004779b3`, with early
rejection branches. The trace did not capture the watched quad's clip
flags or the accepted span list. The local Mission 1 archive contains
`horizon` and `ocean.zrd` names, but neither is mapped to node
`0x6183ca60`. A horizon or water mesh remains plausible. The evidence
rules out the observed DirectDraw clear as the source of this colour
and does not establish a skybox or ordering fault.

The retained frames show the same colour in the main view and the
Target Window. Its main-view bounds move from rows 156–225 at the HUD
checkpoint to 162–231 after steering and 151–232 after forward movement
(counting only exact RGB matches in the playfield crop). These are scene
responses rather than evidence of a fixed screen-space strip. A common
visibility or ordering defect could affect both the band and crate
faces, but no traced crate primitive connects them.

Keep the current renderer. The next focused probe should identify the
scene node's model and, for one watched span, log the selected span-preparation
routine, clip flags and overlapping submissions. Compare against the
same retail view before changing ordering. For crates, capture a specific
face and follow it from submission through visibility. No replay or
runtime change was needed for this audit. The gameplay and HUD evidence
from the preceding checkpoint still applies.

### Horizon identity confirmed after 57104c5

Retail initializes its named `horizon` pointer at `0x004f36c0` from the
scene name lookup at `0x0041ffd1`. The lookup at `0x00452770` compares
the inline node name, then visits children. The exact-word replay ties
the `0xae14` quads to that same node, `0x6183ca60`, named `horizon`.
In this run its model was `0x61b4c018` and its material was
`0x61b0e8f8`. The material is flat, alpha 255 at scale 1.0 and layer
zero. The clip flags were `0x1f`, and the selected span preparation
callback was `0x00490ae0`. Those addresses are one run's guest addresses.

The game updates the horizon transform separately using `0x0044e300`
before gameplay drawing. The matched quad still enters the ordinary
scene draw callback. Its span preparation compares overlapping spans,
including interpolated float values via `0x004907c0`, before the final
colour-only writer. That supports investigating visibility at span
list construction, rather than adding a depth buffer to the writer.
The clip flags establish eligibility for the clipping branches, but
do not show a wrong clipping result. No base-environment span was
identified as incorrectly displaced, and no crate face was traced.

The next targeted check is an overlapping terrain and horizon span in
the same view. Record both inputs and the span comparison result, then
compare with a matched retail capture. A specific missing crate face
still needs a reproducible view. No renderer behaviour changed.

To reproduce, use the strict gameplay launcher above with
`RECOIL_WATCH_WRITE=0x60b9ab36`,
`RECOIL_WATCH_WRITE_WORD=0xae14` and
`RECOIL_WATCH_WRITE_AFTER_EIP=0x0042f2a9`. The release build and replay
exited 0 at update six after 755,391,077 instructions. HUD text and the
band remain visible. The new trace and frame are preserved locally in
`recoil-boot-logs/mission1-compositor-20261226/`.

