# P1 batch 196 — Camera projection evidence

## Scope

Static observations from the user-supplied PE32 image (SHA-256
`22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`).
All addresses are original preferred-image VAs. No retail bytes or assets
are distributed here; no new executable patch, runtime result or FPS claim.

## Verified camera ownership and angle roles

- Camera construction at 0x00449be0 sets node class 1, allocates 0x1e8
  bytes of class data and publishes it at node+0x38. The two zoom factors
  at class+0xd8 and +0xdc initially equal 1.0; projection/frustum dirty
  flags are initialized.
- 0x0044a610 takes a camera node in ECX and two stack float arguments
  (callee pops eight bytes). It validates class 1, stores the raw angles
  at +0xe0/+0xe4, divides each by its corresponding zoom factor and
  stores effective full angles at +0xe8/+0xec. Half angles at +0xf0/+0xf4
  feed tangent calculations; +0x1d4/+0x1d8 are their reciprocal tangents.
  Dirty flags +0xf8 and +0x138 are set.
- 0x0044a760 reads the raw pair, with first output pointer in EDX and
  second on stack. 0x0044a410 updates zoom and recomputes derived values;
  its effective-angle path caps the angles at approximately 1.396 radians.
  Do not apply this cap arbitrarily to the distinct raw-angle setter.
- Horizontal/vertical attribution follows the dimension use below, not
  an assumption that any occurrence of a tangent is a projection.

## Aspect paths (not equivalent)

| Site | Confirmed behavior |
|---|---|
| 0x00408480, non-null camera; 0x004084a4–0x004084c4 | Reads original raw pair, retains second (vertical), sets first (horizontal) to vertical * width / height. Viewport state comes through the pointer at 0x004e5d80. |
| 0x00412db0, 0x00412e58–0x00412e79 | Derives width/height from rectangle differences, retains first (horizontal), sets second (vertical) to horizontal * height / width for camera pointer 0x004f0db4. |
| 0x00408400 | Stores width and height at viewport+0x10/+0x14, derives exclusive and inclusive endpoints from position and extent. |
| 0x0044aa30 | Regenerates dirty camera frustum data; at 0x0044aa87–0x0044ab34 the effective two half-angle tangents and far-plane value contribute to the four corners. |
| 0x00479f27–0x00479f81 | Transfers both reciprocal tangents, depth values and viewport-derived arguments to 0x00474400, and the effective angle pair to 0x004743e0. |

Direct callers of 0x00408480: 0x004179c7 (non-null camera selection)
and 0x00417e28 (null teardown). Direct callers of 0x00412db0:
0x00412c90 and 0x004130fe. These identify selection and rectangle
paths, not yet their exact gameplay camera identities.

The angle ratio is linear in radians, not in the tangent of the
half-angle. Thus its focal-length ratio is not generally equal to the
viewport aspect ratio. Generic perspective math for square pixels gives
horizontal = 2 * atan(aspect * tan(vertical/2)); it is a candidate for
widescreen work, not yet an authorized retail patch. Do not alter
original 4:3 output, zoom, frustum clipping or alternate cameras by
globally rewriting transformed screen-space vertices.

## Next evidence gate (196E–H / 197)

1. Record entry arguments for the two identified call sites at original
   4:3 and widescreen resolutions; record node identity and call stack.
2. Sample camera raw/effective angles, zoom, reciprocal tangents,
   viewport position/size and dirty flags after setter return.
3. Identify primary, rear, targeting and scripted camera identities
   using live transitions. Compare both software and hardware paths.
4. Choose aspect-aware correction only for proved scope. Preserve
   baseline effective angles at 4:3 and validate edge clipping, zoom,
   reticle, and inset viewports before marking implementation complete.

The existing D3D2 adapter consumes pretransformed TL vertices and
separately validates viewport records. Prior 24 near/far clip differential
cases and projection rounding tests are valuable baselines, not proof of
widescreen correctness. No runtime edits in this evidence batch.
