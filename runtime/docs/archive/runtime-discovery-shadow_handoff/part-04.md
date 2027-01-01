### Horizon span visibility after c25581f

Use the same strict word-watch replay with `RECOIL_HORIZON_SPAN_TRACE=1`.
The optional trace samples opaque flat submissions covering x=319 on
scanline 175 after the camera gate. It records the candidate's bounds,
resident spans, decision and emitted span ranges, capped at 24 records.

Three candidates emitted no spans where nearer residents covered their
ranges. For one candidate at x=173–469, the resident spans at x=354–463
and x=464–562 had depth values near 0.009646, versus roughly 0.000405 for
the horizon. Both comparisons returned zero. The callback emitted only
x=173–353, which includes the watched pixel and excludes those residents.
The next sampled invocation emitted x=178–474 without an overlap
comparison. The exact write watch logged the subsequent `0xae14` stores.
This demonstrates that the horizon fills available coverage at the
sampled pixel even though it loses tested overlaps. It does not
demonstrate background geometry overwriting nearer submitted geometry.

No renderer fix is justified by this result. The specific blocker is
identifying what nearer geometry, if any, should cover this pixel in a
matched retail software-rendered view, or showing that a named primitive
is rejected before span insertion. The previous Wine reference stopped
at the original media check. Do not retry without authorized media or
change ordering, clipping, fog or the authored horizon material based on
the colour alone.

The release replay exited 0 at the sixth Mission 1 update after
755,347,676 instructions. The baseline and current frame both show the
band, with RGB (173, 195, 165) at (319,175), and the current frame retains
visible HUD text. All 37 targeted x87 tests passed. The trace and frame
are preserved in the local `recoil-boot-logs/mission1-compositor-20261226/`
directory. The checkpoint changes diagnostics only.

### Dock and ocean investigation after 06f2919

The [Mission 1 retail recording](https://www.youtube.com/watch?v=yhmHghOD6xQ)
has still storyboard tiles around 2:40–3:40 showing a dark surface that
extends between the starting platform and the cliffs. This narrows the
suspect geometry to the dock and water, although the exact camera pose
and renderer are unknown. Only public storyboard stills were retrieved.

The locally installed Mission 1 archive confirms that ocean geometry is
authored. The material loader at `0x004808c0` reads 44-byte records,
and the model loader at `0x00481fa0` reads 88-byte model descriptors.
Following their payload sizes landed exactly at the node-section offset
`0x001b3d54`. Model 468 belongs to `horizon`. Its material 216 has
authored RGB (169,193,163) and alpha 255. Retail quantizes that to the
observed RGB565 `0xae14`. The same model also uses the `m1sky1` texture
through material 212. Material 208 uses the `ocean1` texture and belongs
to named water meshes and many terrain tiles, including `g326`, `g327`
and `g328`. The ocean texture name is not a scene-node name.

A replay tracing the scene tree and span entry observed `g113`, `g899`,
`g944`, `dockside` and `docksnd` entering the span preparation routine
with coverage of (319,175) earlier in the camera transition. Later in
the same replay the final horizon submissions were the only logged
candidates at that point. This connects the change to scene coverage
before the horizon write. It does not identify a rejected ocean face.
The run exited 0 at regular update six after 753,952,704 instructions.

The material-specific replay confirmed that `g327`, `g328` and `g15`
actually enter the renderer with material 208. The guest material base
was `0x61b0c3d8` and slot 208 was `0x61b0e798`. In the sampled dock
view, a `g15` face covering x=319 projected to rows about 223–241 and
passed viewport clipping. Several other sampled ocean faces were
offscreen and rejected. The accepted face's projected bounds already
exclude scanline 175 before viewport clipping. This is a concrete
upstream lead and does not establish that the projection is wrong.
The trace is capped and does not account for every ocean face.

The probe reached Mission 1 update six after 754,967,776 instructions
with exit 0. Compared with the previous horizon frame, pixel (319,175)
remains RGB (173,195,165). There is no verified visual correction. The
next discriminating evidence is the camera pose and transformed
vertices for a specific ocean face that should cover the gap in a
matched retail software view. The public storyboard lacks the exact
pose and numerical reference, and local native playback remains
blocked by the original media check. Until there is evidence that a
particular projection or rejection diverges, leave rendering intact.

The filtered traces, local archive-inspection script, frame and
temporary instrumentation patch are in
`recoil-boot-logs/mission1-compositor-20261226/`. The experimental probe
was removed from the runtime after collecting evidence.
All 37 targeted x87 tests passed after removing the probe.

### Ocean plane and Target Window check after 0911659

The local retail manual identifies the lower-left panel as the Target
Window, a close-up of the scene around the targeting reticle. It is
not an independently shaded radar. The saved ocean-material capture
has the exact same RGB (173,195,165) at main-view (319,175) and
Target Window (58,401). This is consistent with both views seeing the
same horizon material. It supplies no independent texture-binding lead.

The 13 distinct `g15` projected vertices already recorded in
`ocean-material-projection.log` fit a plane in screen x, y and reciprocal
depth. At x=319 the fit is `y = 204.037509 + 3569.29324 * reciprocal_depth`,
with maximum absolute residual below 0.00001 pixels on the samples.
Reaching row 175 would require reciprocal depth about -0.00813537,
behind the camera for this projection. The sampled plane cannot
cover that pixel with vertices in front of the camera, even if
it is extended. Those faces enter with material 208, and the traced
accepted face reaches textured submission at `0x004777b7`. A texture
change cannot move the projected water plane into the missing region.

The evidence does not distinguish a wrong camera pose from missing
geometry on another plane. A matched retail camera/scene reference
or an expected nearer primitive with a demonstrably wrong transform
is still required to support a fix. Store the numeric result locally
as `ocean-plane-fit.log`. No new replay or runtime change was needed.

### Camera projection and pre-span audit after d653b2f

The retail camera transition at `0x0042f28d–0x0042f2ba` polls the
guest keyboard handler, clears its own scripted-camera pointer after
the accepted input, calls `0x0045d6b0` and then invokes the normal
camera update at `0x00471de0`. Existing replay evidence establishes
that the transition runs. It does not establish that the subsequent
pose agrees with a matched retail capture.

The ocean face path calls the camera-space clipper at `0x004776cf`
when the near/far clip bits are present, then the projector at
`0x00474b20`. The clipper uses FCOMPS, FNSTSW AX and the x87 C0
bit to compare vertices with the clip planes. The runtime's finite
FCOMPS comparison sets C0 for less-than and pops once, as required.
The projector uses reciprocal Z, viewport scales and offsets, and
a binary32 reciprocal-depth store that its Y calculation reloads.
The runtime implements those D8/D9/DD instruction forms, including
the non-pop depth store. A temporary execution test ran the retail
projection loop with relocated constants and two synthetic vertices.
It produced the expected screen coordinates and reciprocal depths
for both vertices and left the x87 stack empty. One focused test
passed. The temporary fixture containing retail instruction bytes
was removed from the workspace code.

These checks identify no correction for the band. They do not
validate arbitrary clip intersections, x87 precision edge cases,
which primitives should be submitted, or the camera input matrix.
The relevant remaining evidence is either a matched retail view and
camera transform, or a named nearer face known to cover the gap
whose input and rejection can be traced. No replay was run because
there was no behaviour change to validate.

### x87 precision control after b83e9e4

The arithmetic instruction handlers previously kept the host binary64
result regardless of the precision-control field. A native x87 check of
16,777,216 + 1 gave 16,777,216 with control word `0x007f`, 16,777,218
with `0x087f`, and 16,777,217 with `0x027f` or `0x037f`.

Basic x87 add, subtract, multiply, divide and square root now round the
arithmetic result to a 24-bit significand when the guest selects that
precision, using its rounding direction. The code retains the backend's
binary64 exponent range and applies the reduction at arithmetic writes.
Loads and register transfers keep their previous semantics. The 53-bit
mode uses host binary64, and the 64-bit mode remains limited by the
binary64 backend. This is result rounding on that backend and can still
differ from native one-step rounding at edge cases.

The discovery x87 filter passed 39 tests, including two new regressions
for 24-bit rounding, popping arithmetic, and exponents beyond binary32.

The release replay reached the sixth Mission 1 update at `0x0042f82e`
with exit 0 after 753,237,746 guest instructions. HUD text is visible.
The inspected frame still shows the pale band at the comparable
camera position, with RGB (173,195,165) at (319,175). No visual
improvement was observed. The local frame and filtered log are in
`recoil-boot-logs/mission1-compositor-20261227/`.

### Scripted-to-gameplay camera audit after cc1ae175

The transition wrapper at `0x0045d6b0` passes a restore flag of 1 to
`0x0045d570`. For the transition's null EDX argument, the callee sets
the restore bit in the script object's flags and can call `0x0045d310`
to restore saved scene transforms. The restore helper uses a 12-dword
matrix copy via `0x0044e4f0` for matrix state or the separate transform
setters at `0x0044e300`, `0x0044e030` and `0x0044df00` for component
state. These are guest paths and the audit did not establish which
saved transform branch ran for the captured frame.

The earlier description of `0x00471de0` as a camera update was too
broad. It is the input polling dispatcher. It checks device state and
can call the mouse poll at `0x004703b0`, the controller poll at
`0x004722c0`, and the keyboard poll at `0x0046f690`. The frame calls
scene update `0x0044ea70` later at `0x0042f2d7`. Existing replay proves
that retail clears the scripted pointer and that subsequent steering
and aiming work.

In the component setter at `0x0044df00`, a compare is followed by
loads, FXCH, a coordinate store and FNSTSW AX. A temporary focused
runtime test verified that this sequence stores XYZ in order and
preserves the comparison's equality bit for zero and nonzero inputs.
The test passed and was removed after the audit. No demonstrated
camera-emulation discrepancy was found. The saved camera transform
itself remains unverified against a matched retail pose. No runtime
change or new gameplay replay was made.

### Near/far clipping differential after 2ebea386

The call at `0x004776cf` invokes `0x0047aa80` when either of mask
`0x30` is set. Bit `0x20` enables the far-plane whole-polygon
rejection check. A mixed far-plane case with just that bit set was
passed through in the tested routine. Bit `0x10` enables the near-plane
edge loop. That path computes intersection parameters with x87 division,
interpolates position and UV, and copies the surviving vertices from
scratch storage back to the guest arrays.

A temporary differential harness ran the same retail routine in native
i386 and the discovery CPU with synthetic XYZ/UV arrays, near Z=2 and
far Z=10. The eight cases cover crossing, on-plane and fully rejected
near geometry, mixed and fully rejected far geometry, both flags,
neither flag, and a fractional-intersection quad. Each ran in
24-, 53- and 64-bit guest precision settings with round-to-nearest.
All 24 cases matched in acceptance and count. Accepted XYZ and UV
output bytes also matched exactly. The runtime x87 stack was empty
after every case. The temporary fixture was removed from the runtime
and no retail bytes were added to Git. The local result summary is
`recoil-boot-logs/mission1-compositor-20261227/near-far-clip-differential.log`.

No clipping discrepancy was identified in the tested cases. There was
no runtime change or new gameplay replay.

### Backface and polygon-rejection differential after 8c41a02

The retail sequence at `0x00477223–0x00477327` builds the normal from
two edges, dots it with a camera-space vertex, and tests x87 C0/C3
against the signed tolerance. The polygon's two-sided bit can allow
the opposite winding and negate its normal. The separate projected
area sequence at `0x00477954–0x00477996` takes the absolute area,
so reversing winding alone does not trigger its small-area reject.
Its loop uses DEC/JNE across intervening x87 instructions.

The temporary native i386 differential used both windings, a
non-collinear edge-on face, a collinear face and a thin face near the
tolerance. It used 24-, 53- and 64-bit control-word precision modes
with round-to-nearest. The normal-path cases used both one-sided and two-sided flags
for every face. All 45 cases matched the discovery CPU for
acceptance, orientation register, x87 C0/C2/C3 and integer flags.
The normal components and dot products also matched bit-for-bit,
and the runtime x87 stack was empty at both branch exits. One focused
test ran the full case matrix and passed. The fixture was removed.
The local result summary is
`recoil-boot-logs/mission1-compositor-20261227/backface-differential.log`.

No emulation discrepancy was confirmed in these cases. No runtime
change or gameplay replay was made.

### Scene traversal and model submission after 0f958ac

Saved Mission 1 traces already show `g327`, `g328` and `g15`
reaching the ocean material path, and nearer nodes `g113`, `g899`,
`g944`, `dockside` and `docksnd` reaching span preparation during the
camera transition. These observations do not show that every expected
node is submitted.

Retail `0x0044b300` gates traversal on node flag `0x04` at offset
`0x24`. The gate at `0x0044b56d` can call the bounding test at
`0x00476700`. The bounding helper transforms the sphere centre
when required and checks depth and projected coverage. A zero result
at `0x0044b5a4` bypasses the model and child submissions.
An accepted node gets flag `0x80000000`. A non-null model pointer
at offset `0x3c` enables the callback at `0x0044b5e3`.
The child loop uses signed count at `+0x5c` and an indexed array
at `+0x60`. It advances across null and filtered children. Type-5
children go through visibility selector `0x00476400` before
recursion. Other child types use a separate dispatch.

The focused native i386 differential matched eight cases covering the
enabled bit, bounds gate acceptance/rejection/bypass, a missing model,
a null child slot, a denied selector and a wildcard selector.
The fixture supplied the bounding predicate result and recorded
downstream callbacks. It verifies the selection, branches, indexed child
loads and writes in the isolated portions, with no claim about the
bounding calculation or recursive transforms. Return values and
fixture memory changes matched. The temporary test passed and was
removed. The local result summary is
`recoil-boot-logs/mission1-compositor-20261227/scene-submission-differential.log`.

No discrepancy was found in the tested path. The blocker is a
specific nearer node that should enter submission in the affected
frame, with a matched visibility/bounding input showing where it is
discarded. No runtime change or gameplay replay was made.

### Bounding-volume calculation differential after ba3ce45

The native i386 and discovery CPU fixtures executed retail
`0x00476700` and its projection helper at `0x00474b20` with supplied
viewport constants, a translated matrix and radius-one spheres. The
tested path transforms the centre, checks depth minus radius, projects
the centre, computes the screen-space radius and compares the extents
against the viewport. The fixture supplies matrix-stack setup and
teardown and a truncating conversion at the CRT boundary. The retail
span query uses the empty-row branch in these cases. The bounding
result itself is computed by retail instructions.

All seven synthetic cases matched for transformed centre, projected
coordinates and reciprocal depth where calculated, horizontal bound
words, exit integer flags and acceptance. The centred and partially
visible spheres, left-edge case and near-plane intersection were
accepted. Wholly offscreen right, top and bottom cases were rejected.
One targeted test ran the seven cases and passed. The temporary
fixture was removed and the local summary is
`recoil-boot-logs/mission1-compositor-20261227/bounding-volume-differential.log`.

No discrepancy was found for the supplied matrix and empty span lists.
The live input matrix, radius and resident-span state of a specific
missing Mission 1 node remain unverified. No runtime change or gameplay
replay was made.

### Native projection rounding after e02d9c15

The exact loop at `0x00474b20` divides by Z, stores reciprocal depth
as binary32, and uses the register reciprocal for X and the reloaded
binary32 reciprocal for Y. It then applies the viewport scales and
offsets and stores X and Y as binary32. The native i386 differential
ran nine vertices across near and distant depths, viewport boundaries,
and fractional screen positions, under all 12 combinations of the
three precision settings and four rounding modes.

All round-to-nearest vertices matched before the fix. Directed modes
showed differences, including reciprocal depth, because the runtime's
x87 FST/FSTP binary32 path used an unconditional nearest host cast.
The stores now round according to the guest control word while
preserving the FST versus FSTP stack behavior. All 108 sampled depth
stores now match native. Directed modes still have some coordinate
differences from the existing arithmetic approximation, including
rounding intermediate results in the binary64 backend. This change
covers stores. It does not implement native extended arithmetic.
The temporary retail fixture was removed. The local result summary
is `recoil-boot-logs/mission1-compositor-20261227/projection-rounding-differential.log`.

All 40 targeted x87 tests passed, including the binary32 store
regression. The one release replay exited 0 at Mission 1 update six
after 753,948,787 instructions. The inspected capture shows visible
HUD text and the same pale band at the comparable camera position.
The local frame is `projection-rounding-frame.png` in the compositor
evidence directory above.

## Mission 1 archive-to-memory comparison after 3c5b135

Reused the existing `zrdr.zbd` scene research and dock/ocean model IDs.
The mesh records checked here are in Mission 1 `gamez.zbd`. A single
`runtime/tools/recoil_launch.fish` run used the existing Mission 1
menu inputs without the final Space and stopped at `0x00455647`,
after the retail material, model and node loaders (`0x004808c0`,
`0x00481fa0`, `0x00455350`) returned. The probe exited 0 at
144,046,521 guest instructions.

- The archived and loaded count fields matched across all 6,000
  88-byte model descriptors. Walking the serialized arrays and face
  payloads reached the node section at the declared offset `0x1b3d54`.
- The node loader requested 16,000 × 196 bytes. All 2,170 nonempty
  named slots with valid archived model indices retained their names
  and resolved to the expected loaded model addresses.
- Models 468, 490, 509, 517 and 520–522 matched the source XYZ bytes,
  face flags and resolved material pointers. Material RGB fields
  matched for slots 208, 212 and 216.

The local summary is
`recoil-boot-logs/mission1-compositor-20261227/asset-load-comparison.log`.
The loader log is under `/tmp/recoil-asset-load-only` and the local
comparison script and dumps are under `/tmp/recoil-asset-audit`.
The comparison sampled mesh contents and did not verify every face
index array, allocation or linked node field. No discrepancy was
confirmed in the checked fields. The temporary probe was removed.
No runtime change, regression test run or full gameplay replay was
needed. The pale band is still unresolved.

## Native x86 FIST/FISTP conversion audit after 04a8aa7

The old rounded-to-host-integer cast saturated at the i64 range and
then truncated to the destination width. It also mapped NaN to zero
and left the x87 exception flags untouched. The new conversion rounds
using guest RC, checks the signed 16-, 32- or 64-bit result range and
writes the destination's integer-indefinite value for masked invalid.
Unmasked invalid sets IE/ES/B and leaves the destination and stack
intact. Inexact valid results update PE and C1. Native unmasked
precision still writes and pops for FISTP. This change covers
instruction effects and status bits, with deferred exception delivery
and the existing f64 register representation outside this audit.

All 900 native x86 cases matched guest stores and status words across
five instruction forms, all four rounding modes, finite boundaries,
ties, NaN and both infinities, with invalid and precision masks tested.
The local fixture and logs are under `/tmp/recoil-fist`. The permanent
regression is included in the 41 passing targeted `x87_` tests.
Existing Mission 1 evidence did not establish an effect from the
corrected behaviour. No gameplay replay was run and the pale band
remains unresolved.

## Renderer selection and DirectDraw capability audit after 8ca9b65

- Retail `0x00431730` checks the `HWAPI` setting through
  `0x00408320` and the enumerated 3D driver count at `0x00632f98`.
  A zero in either check selects slot 0, Software - GameZ.
  The software route at `0x004a74a0` sets the active hardware mode
  at `0x0056bbe8` to zero. The software setup writes `0x00476cf0`
  to renderer dispatch slot `0x0057d9e0` at `0x00475c68`.
  The setup at `0x00475e70` installs `0x00477b30` only when
  hardware mode is nonzero.
- Retail probes Direct3D2 at `0x004a962d` before device enumeration.
  The provider exposes DirectDraw2 and returns `E_NOINTERFACE` for
  Direct3D2. Updated the graphics-mode diagnostic to read the actual
  Direct3D2 interface global `0x006333ec` instead of the DirectDraw
  pointer at `0x006333d8`.
- Texture setup at `0x0046eb50` selects `TextureMemory_HW` or
  `TextureMemory_SW` using active hardware mode. Archive selection at
  `0x0046dfce` also requires active hardware mode and a successful
  memory query to use the `rtextureN.zbd` tier, with lower-tier
  fallback on unavailable files. The software path probes
  `texturemax.zbd` and the ordinary `textureN.zbd` tiers.
- Confirmed GetCaps ABI error at retail call site `0x004a94e1`.
  The two `0x17c`-byte structures begin with `dwSize`. The old
  provider overwrote that field with the same value and left real
  `dwCaps` zero. The corrected provider preserves the caller's
  size, initializes the declared layout and advertises basic blits
  through HEL. Driver caps and both `dwCaps2` fields stay zero.

Earlier compatibility research is retained in Git at `5388578`,
`0b6ecad` and `907b318`. The pcrecomp D3D6 shim translates
pretransformed primitives to GPU3D while retaining DirectDraw surfaces.
Pinned D7VK instead provides an IDirect3D2-compatible frontend backed
by bundled modified DXVK and proxies DirectDraw to Wine or Windows.
These are source findings about separate translation paths. This audit
did not execute a D7VK or D3D6 hardware path.

All 14 targeted `directdraw` tests passed. One release replay using
the existing six-update launcher command with `RECOIL_DDRAW_TRACE=1`
and `RECOIL_FILE_TRACE=1` exited 0 at `0x0042f82e`. It logged the
corrected GetCaps flags, the failed Direct3D2 probe and successful
opens of `zbd\m1\texture6.zbd`. The launcher disabled EIP tracing
for this run, so the software path is supported by those API and
archive observations and the retail branches above. The inspected
640×480 capture shows the tank, HUD and pale band. Pixel (319,175)
is still RGB (173,195,165), matching the previous projection replay.
Evidence is local at `/tmp/recoil-renderer-selection/replay`. No
incorrect renderer or archive selection was established.

## Native span visibility audit after e51c854

Executed the local retail comparator at `0x004907c0`, flat span
insertion at `0x00490ae0` and the writer containing `0x00499800`
on native i386 and the runtime. The isolated fixture used retail
depth-tolerance initialization at `0x004904d0` with the executable's
default argument and seeded span records. It compared decision
values, emitted ranges, row links, stored depth endpoints and
destination bytes.

All 91 cases matched. There were 39 comparator cases and 42 insertion
cases under the three x87 precision settings with nearest rounding,
plus ten writer widths from zero through 31 pixels. The cases covered
partial and complete occlusion, equal depth, crossing gradients,
single-pixel overlaps, split spans and resident replacement. The
prior horizon overlap was reproduced using the recorded bounds and
approximate depths. Both runtimes emitted x=173–353 and retained the
nearer residents at x=354–463 and x=464–562. The flat writer at
`0x00499800` writes the already selected color span.

Local fixture and test log are under `/tmp/recoil-span-diff`.
The temporary test was removed after it passed. No runtime correction
or gameplay replay was made. This comparison covers the sampled
span stage. The pale band remains unresolved.

