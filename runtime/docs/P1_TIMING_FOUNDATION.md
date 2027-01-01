# P1 batch 198 — Timing foundation (static evidence)

Original preferred-image VAs from the user-supplied PE32, SHA-256
`22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`.
No retail bytes, assets, runtime patches, or executed regression claims.

## 198A — Regular frame/update entry

- 0x0042f280 is the recurring frame dispatcher. It calls the timer advance
  at 0x0042f288, then list dispatch at 0x0042f2d7 (0x0044ea70).
  The latter iterates six list heads; 0x0044eaa0 calls eligible node
  callbacks through node+0x48 at 0x0044eadb. The callback selection
  checks node+0x24 bit 2 and list-entry+0x0c.
- The three direct calls to 0x0042f280 are 0x0042f128, 0x0042f625
  (argument zero) and 0x0042f829 (argument one). The latter has
  established Mission 1 trace evidence at its return site 0x0042f82e.
  They must not be treated as three distinct independent updates.
- 0x0042f48b/0x0042f4e1/0x0042f548 pass the same scaled frame delta
  into 0x004bef70 (wrapper for 0x004bed30), in separate render-mode
  branches; call order and other state changes differ by branch.
- The dispatcher also calls 0x00410fe0 with HUD-related clock consumers
  and mode-dependent graphics routines. It is not a pure simulation
  callback suitable for repeatedly invoking to catch up time.

## 198B — Elapsed time sources

The GetTickCount import at IAT 0x004cc140 is reached via 0x004a59d0.
0x004a5670 resets the four public clock values to zero and samples the
tick counter. At 0x004a56d0 the timer advances from a fresh sample.
The returned DWORD is zero-extended to 64 bits, loaded via FILD and
multiplied by float 0.001 (0x004d2f50), converting milliseconds to
seconds. This is the same FILD m64 decoding path previously material
to the countdown fix.

| Storage | Observed role |
|---|---|
| 0x004e2fb0 | previous absolute sampled seconds (float) |
| 0x004e2fb4 | current absolute sampled seconds (float) |
| 0x0056b42c | raw elapsed seconds |
| 0x0056b430 | accumulated raw elapsed seconds |
| 0x0056b424 | scaled, conditionally upper-clamped elapsed seconds |
| 0x0056b428 | accumulated scaled elapsed seconds |
| 0x004e2fb8 | scale consumed for this update, reset to 1.0 |
| 0x004e2fac | clamp enable, initialized to 1 |
| 0x004e2fa8 | upper clamp, initialized to 0.125 seconds |

The clamp is a 125 ms delta limit, NOT a frame-rate limiter. The raw
clock is unaffected. Neither the initial values nor the direct-reference
scan prove these globals cannot be modified indirectly. The routine
subtracts absolute float seconds rather than unsigned modular tick
differences; long uptime/rollover and precision should be tested using
the existing providers before changing retail state.

Separate clocks: 0x004159e0 samples GetTickCount repeatedly for a
virtual-callback loop with double seconds elapsed from its own origin.
0x004630a0 and 0x004630e0 use timeGetTime (IAT 0x004cc6d8) and convert
the result before passing to 0x00462f90 and 0x00463000, respectively.
QPF/QPC calls at 0x004b3807/0x004b383d/0x004b3853 surround a BSF loop
and retain the shortest observed interval; CPU calibration/profiling
candidate, not evidence of the recurring frame delta source. Do not
globally substitute these independent clocks with simulation time.

## 198C/D — Consumer samples

- 0x004050b5, 0x00405119 and 0x00405142 multiply candidate
  object updates by scaled delta; results accumulate at object+0x4fc
  (0x0040514d..0x00405153). The 0x004050f2 alternate branch instead
  multiplies an integer input by 0x004f36fc. Object identity needs
  validation before labeling these as a particular handling subsystem.
- 0x0041108a/0x0041109a/0x0041110a dispatch raw elapsed to HUD-side
  virtual calls; 0x004110aa adds scaled elapsed to object+0x2a4.
  In the same function object+0x2ac increments by one each invocation
  (subtracts -1.0 at 0x004110c4); when accumulated scaled seconds reaches
  1.0 (0x004110d2), the count is divided by the elapsed and stored at
  +0x2a8, with count and elapsed cleared. This is a rate-meter candidate,
  not evidence of a frame-dependent gameplay defect. Do not convert the
  counter into a delta-scaled quantity.
- Initialization path after 0x0042eefb explicitly overrides scaled
  delta to 0.1 at 0x0042ef00; preserve the distinction from ordinary
  real-time update.
- Other consumers of accumulated raw seconds, e.g. 0x00418e8f, and
  accumulated scaled seconds, e.g. 0x00418d93, use different domains.
  Keep them distinct; do not globally enforce a fixed timestep.

198D representative variable-delta consumers are mapped; full
subsystem identity remains part of respective 199–208 research.
198C fixed-per-call telemetry is mapped, but actual fixed-step gameplay
consumers are not yet identified. A literal 0.04 or a counter alone
does not prove a 25 Hz gameplay dependency.

## 198E–I — Separation gate and fixtures

Live validation on Pauline: collect per-frame clock samples immediately
after 0x004a56d0, callback counts at 0x0044eadb, scaled/raw accumulators,
HUD-rate counters, inputs and presentation counts. Use the existing
software/hardware provider and frontend cap, not a new presentation
architecture. Compare the same replay and elapsed interval at 25,
60, 120 and 200 FPS; distinguish guest updates from successful host
presents. 25 Hz is the requested comparison baseline, not a proven
universal hard-coded retail rate. Preserve original pacing and pause
behavior, and trace large deltas/rollover before proposing fixes.

Tests to add with the eventual implementation: synthetic sampled times
(40, 16/17, 8/9, 5 ms), zero delta, a stall longer than 125 ms,
one-update scaling, timer reset, long uptime and wrap; compare
raw/scaled clocks, per-call and per-second consumers, and input/present
cadence independently. No product changes until identities and
baseline are established. Next targeted research: 199 handling.
