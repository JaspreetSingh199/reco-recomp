# P1 backlog — task checklist

Current phase status and next assignment: [STATUS](../../docs/state/STATUS.md) and [ACTIVE](../../docs/tasks/ACTIVE.md).

Research: [16-group evidence ledger](../../docs/knowledge/P1_RESEARCH_LEDGER.md), [presentation and timing](../../docs/knowledge/P1_PRESENTATION_TIMING.md), [input API compatibility](../../docs/knowledge/P1_INPUT_COMPATIBILITY.md). Scope coverage is separate from verified behavior and implementation.

### 196 — Projection (P1)

- [x] 196A Locate initialization (static camera constructor and setter)
- [x] 196B Horizontal FOV (static raw/effective fields)
- [x] 196C Vertical FOV (static raw/effective fields)
- [x] 196D Aspect calculation (two verified caller paths; live scope pending)
- [ ] 196E Aspect-aware projection
- [ ] 196F Preserve 4:3
- [ ] 196G Clipping
- [ ] 196H Regression

Evidence: [196 camera projection](P1_CAMERA_PROJECTION.md). 196E–H remain open; no implementation percentage change.

### 197 — Secondary cameras (P1)

- [x] 197A Rear-view scope audit (documented inset is Target Window, not separate rear view)
- [ ] 197B Correct rear aspect (not applicable absent contrary evidence; no implementation)
- [ ] 197C Map targeting camera (rectangle/overlay path mapped; node identity outstanding)
- [ ] 197D Correct targeting aspect
- [ ] 197E Crosshair alignment
- [x] 197F Scripted cameras (static command dispatch, argument units and window binding)
- [ ] 197G Map minimap XY
- [ ] 197H Correct map scaling
- [ ] 197I Regression

Evidence: [197 secondary camera research](P1_SECONDARY_CAMERAS.md). No runtime changes; map XY and targeting-camera identity remain open.

### 198 — Timing foundation (P1)

- [x] 198A Map update entry (frame dispatcher and eligible callback traversal)
- [x] 198B Elapsed sources (raw/scaled clocks, scale and clamp, independent clocks)
- [ ] 198C Fixed-step consumers (per-call telemetry mapped; gameplay identification pending)
- [x] 198D Variable-step consumers (representative static samples; subsystem identity pending)
- [ ] 198E Separate presentation cadence
- [ ] 198F Preserve cap
- [ ] 198G 25 Hz equivalence
- [ ] 198H Deterministic fixtures
- [ ] 198I Compare 25/60/120/200 FPS

Evidence: [198 timing foundation](P1_TIMING_FOUNDATION.md). No runtime changes; live cadence and baseline validation open.

### 199 — Handling (P1)

- [ ] 199A Map acceleration
- [ ] 199B Map braking
- [ ] 199C Map steering
- [ ] 199D Map damping
- [ ] 199E Correct acceleration
- [ ] 199F Correct braking
- [ ] 199G Correct steering
- [ ] 199H Correct damping
- [ ] 199I Regression

### 200 — Environment (P1)

- [ ] 200A Map heat
- [ ] 200B Correct heat
- [ ] 200C Map freezing
- [ ] 200D Correct freezing
- [ ] 200E Map weather
- [ ] 200F Correct weather
- [ ] 200G Regression

### 201 — Weapons (P1)

- [ ] 201A Cooldown state
- [ ] 201B Firing intervals
- [ ] 201C Correct rates
- [ ] 201D Ammo consumption
- [ ] 201E Switch cooldown
- [ ] 201F Continuous fire
- [ ] 201G Regression

### 202 — Projectiles (P1)

- [ ] 202A Creation
- [ ] 202B Movement
- [ ] 202C Expiration
- [ ] 202D Correct movement
- [ ] 202E Correct lifetime
- [ ] 202F Impact cleanup
- [ ] 202G Ownership
- [ ] 202H Regression

### 203 — Beams (P1)

- [ ] 203A Activation
- [ ] 203B Damage intervals
- [ ] 203C Termination
- [ ] 203D Correct damage timing
- [ ] 203E Correct lifecycle
- [ ] 203F Regression

### 204 — Collision (P1)

- [ ] 204A Candidate selection
- [ ] 204B Nearest hit
- [ ] 204C Correct nearest hit
- [ ] 204D Swept motion
- [ ] 204E High-speed misses
- [ ] 204F Correct swept motion
- [ ] 204G Response
- [ ] 204H Overlapping candidates test
- [ ] 204I High-speed test

### 205 — Modes (P1)

- [ ] 205A Mode state
- [ ] 205B Underwater detection
- [ ] 205C Underwater movement
- [ ] 205D Weapon restrictions
- [ ] 205E Correct underwater defects
- [ ] 205F Correct transitions
- [ ] 205G Regression

### 206 — AI (P1)

- [ ] 206A Update cadence
- [ ] 206B Activation
- [ ] 206C Targeting
- [ ] 206D Range
- [ ] 206E Correct activation
- [ ] 206F Correct targeting
- [ ] 206G Correct range
- [ ] 206H Correct timing
- [ ] 206I Regression

### 207 — Turrets/carriers (P1)

- [ ] 207A Rotation speed
- [ ] 207B Correct rotation
- [ ] 207C Carrier ownership
- [ ] 207D Self-hit conditions
- [ ] 207E Correct self-hit
- [ ] 207F Regression

### 208 — Pickups/animation (P1)

- [ ] 208A Pickup movement
- [ ] 208B Correct timing
- [ ] 208C Collection
- [ ] 208D Reward application
- [ ] 208E Correct reward
- [ ] 208F Animation advancement
- [ ] 208G Correct timing
- [ ] 208H Regression

### 209 — Keyboard/focus (P1)

- [ ] 209A Acquisition
- [ ] 209B Focus loss
- [ ] 209C Focus restoration
- [ ] 209D Stuck keys
- [ ] 209E Modifiers
- [ ] 209F Simultaneous keys
- [ ] 209G Binding persistence
- [ ] 209H Regression

### 210 — Mouse (P1)

- [ ] 210A Relative motion
- [ ] 210B Sensitivity
- [ ] 210C Mouse-only bindings
- [ ] 210D Steering
- [ ] 210E Correct steering timing
- [ ] 210F Capture/release
- [ ] 210G Regression

### 211 — Controller (P1)

- [x] 211A Enumeration research (static EnumDevices callback and CreateDevice/QI mapped; provider implementation pending)
- [ ] 211B Acquisition
- [ ] 211C Axis normalization
- [ ] 211D Ranges
- [ ] 211E Dead zones
- [ ] 211F Buttons
- [ ] 211G POV
- [x] 211H Force feedback audit (static CreateEffect request identified; live device support pending)
- [ ] 211I Verified missing force feedback (source provider gap verified; live behavior and implementation pending)
- [ ] 211J Regression

Evidence gates: nonlocal transfer must not abandon active Rust frames; codec owner drawing requires actual callback evidence; retail fixes require verified routine mapping and behavioral fixtures. Do not invent addresses or implement speculative balance changes. Existing P2 batch 180 gates remain applicable. Shared P1/P2 fixes are implemented once.
