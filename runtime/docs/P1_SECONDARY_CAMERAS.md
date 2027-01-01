# P1 batch 197 — Secondary camera and script evidence

Static analysis of owner-supplied PE32 (SHA-256
`22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`).
Addresses are preferred-image VAs; no retail bytes or assets are included.
See [196 projection evidence](P1_CAMERA_PROJECTION.md).

## 197A/B — Rear-view scope

P0 batches 89–90 already established from the supplied manual and
installed configuration that the bottom-left SENSOR inset is the Target
Window, not a documented independent rear-view camera. The earlier
layout work covers that inset. No separate rear-camera correction should
be invented. A distinct camera may only be admitted if a trace or
owner-supplied documentation contradicts this finding. 197A scope audit
is complete; 197B is not applicable absent new evidence.

## 197C–E — Target Window and overlay (partial static mapping)

- SENSOR lookup at 0x00410336–0x00410342; child configuration
  supplies position/extent and divisor. At 0x00410396 the DWORD from
  configuration+0x14 is stored as 0x004e6ae8; at 0x004103ff the
  rectangle helper 0x00410d10 receives x, y, width, height.
- 0x00410d10 publishes full-size exclusive endpoints at
  0x004e6ab0..0x004e6abc, plus active integer endpoints
  0x004e6aa0..0x004e6aac and float endpoints 0x004e6ad0..0x004e6adc.
  The low-resolution branch halves origin and extent separately
  using signed truncation; it does not halve the far endpoint directly.
  At 0x00410e35..0x00410e6c, active width/height divided by the
  configuration divisor produce horizontal/vertical margins at
  0x004e6ae0/e4.
- 0x004115e8..0x0041166c gets a rectangle through 0x004085a0
  and clamps two float coordinates to its edges inset by those margins.
  0x0041167e..0x00411696 uses the same margins to form ± extents.
  This links overlay placement to the active rectangle; it does not
  establish the source world-space point or a particular crosshair.
- 0x00412c60 and 0x004130d0 are virtual methods: preferred vtable
  0x004ce960 slot +0x10 and 0x004ce9a8 slot +0x08, respectively.
  Both pass their object+0x20 rectangle to 0x00412db0, then use the
  SENSOR float rectangle via 0x00476120 (calls at 0x00412cee and
  0x00413191). The aspect setter uses camera global 0x004f0db4,
  whose identity must be observed, not substituted with camera1.
- Confirmed primary binding: 0x0041794d..0x004179c7 looks up
  world1, camera1, window1 and display, stores them at owner+0xf0,
  +0xf4, +0xf8, +0xfc, then selects window, display, camera.
  Thus the camera1 selection at 0x004179c7 is distinguishable from
  the secondary rectangle path.

Preserve P0's existing SENSOR geometry/scale transaction, low-resolution
rounding and the presentation/provider boundary. The Target Window
rectangle is mapped, but node identity and overlay semantics still need
a live trace. No change to aspect, zoom or crosshair behavior yet.

## 197F — Scripted camera command dispatch (static mapping complete)

All listed command branches use camera node at parser object+0xc8.
Command names are verified from the executable string references.

| Command | Dispatch reference | Destination / argument handling |
|---|---|---|
| CameraSetActive | 0x004c233b | 0x00449d10 at 0x004c2359, parsed value in EDX |
| CameraSetFOV | 0x004c23c5 | 0x0044a610 at 0x004c240a; two parsed floats multiplied by 0.01745329251994 (double at 0x004d42d0), i.e. degrees to radians |
| CameraSetWindow | 0x004c26a8 | 0x00449e90 at 0x004c26d2; class 14 lookup at 0x004c26c5 |
| CameraSetWorld | 0x004c26f6 | 0x00449dd0 at 0x004c2720; class 13 lookup |
| CameraSetNearFarClip | 0x004c2513 | 0x0044a2f0 at 0x004c2548 |
| CameraSetNearClip | 0x004c256a | getter 0x0044a380 then 0x0044a2f0 at 0x004c25cb |
| CameraSetFarClip | 0x004c25ea | same getter then 0x0044a2f0 at 0x004c264b |

Numerous additional angle/zoom setter callers at 0x00459636..0x00459aad
are not these script commands and are not assigned a gameplay role.
Keep a correction scoped to verified viewport/selection state, never
globally overwrite the script angle pair or clip planes.

## 197G–I — Open evidence and validation

SENSOR's screen geometry is not a minimap world-to-screen transform.
Locate the actual map marker source and grid/coordinate transform before
implementing map scaling. Record live camera node, class, raw/effective
angle pair, window, zoom and viewport at 0x00408480, 0x00412db0 and
0x004c240a; compare scripted intro, player control, Target Window zoom and
map at 4:3 and widescreen on software and hardware. Capture marked
overlay points at both viewport scales. Only after identities and
baselines are established should 196E–H or 197C–I receive runtime changes.

No runtime code or test execution in this research batch. Next independent
static research: 198 timing entry/elapsed source mapping.
