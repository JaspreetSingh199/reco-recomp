# P2 backlog — task checklist

Current phase status: [STATUS](../../docs/state/STATUS.md). Implementation is not validation. Source checkpoint 2db7d9abac2d3e8caed9ded891b0bc16782d8200. Proposed tasks are not confirmed defects; merge overlaps, require evidence before retail patches, and never inflate percentages.

- [x] 181–182 unwind diagnostics (c3314c7, ea99347)
- [x] 183 empty/malformed unwind regression source (7f9dc00)
- [x] 184 stale unwind snapshot safeguards and regression source (2db7d9a)
- [ ] Local validation of 181–184

### 185 — SEH transfer (P2)

- [x] 185A Map callback boundaries (shared ABI bridge, provider reentry, direct SEH calls, TEB stack switch)
- [x] 185B Track active callback frames (8d85353, 75c28fb)
- [x] 185C Track per-thread ownership (dispatcher/TEB, 75c28fb)
- [x] 185D Define pending transfer state (owned boundary payload, 0ec2ad2, 3326d98)
- [x] 185E Validate stack bounds (existing same-stack pending unwind, 14c2173)
- [x] 185F Validate target IP (same-stack source; local tests pending)
- [x] 185G Validate registration ownership (same-stack source; local tests pending)
- [x] 185H Propagate through supported boundaries (owned pending state crosses supported guest callback frames via normal returns; direct SEH handler, nested callback, guest-local registration and TEB stack crossings fail closed; local completion checks the captured resume IP; full i686 suite 486 passed)
- [ ] 185I Release host resources
- [ ] 185J Restore registers
- [ ] 185K Restore flags
- [ ] 185L Resume safely (direct captured frame checked; propagated final resume without a live destination capture rejected)
- [ ] 185M Test successful transfer (same-stack real-thunk regression source, native rerun pending; genuine nonlocal resume still unsupported)
- [ ] 185N Test rejected and cross-thread transfers (synthetic rejection, TEB isolation and handler-changed stack bounds/record count search regressions; rerun pending)

### 186 — Handler unwind (P2)

- [ ] 186A Integrate handler RtlUnwind
- [ ] 186B Handle termination
- [ ] 186C Verify nested exceptions
- [ ] 186D Verify collided unwind (unsupported dispositions and corrupted unwind flags/stack bounds rejected; native rerun pending)
- [ ] 186E Test cleanup (record alias rejection before mutation, scratch cleanup after handler rejection; native rerun pending)

### 187 — Owner drawing (P2)

- [x] 187A Audit styles (source admission and supplied PE resource metadata reviewed; MFC owner-draw templates exist, codec static templates have no standard owner-draw flags; [evidence](../../docs/knowledge/P2_CODEC_DYNAMIC.md); reachability remains unverified)
- [x] 187B Define MEASUREITEMSTRUCT (24-byte Win32 layout; identity and dimension validation regression source)
- [ ] 187C Route WM_MEASUREITEM (native fixed creation and variable insertion integrated; bounded opaque list-only modal admission source added; native validation and combo admission pending)
- [x] 187D Define DRAWITEMSTRUCT (48-byte Win32 layout, standard button/static source)
- [ ] 187E Route WM_DRAWITEM (native modal button/static and bounded list rows; collapsed combo field source; combo popup and native validation pending)
- [ ] 187F Integrate modal DC (borrowed clipped owner-draw button/static DC source; native validation pending)
- [ ] 187G Clip controls (standard ancestor clipping integrated; owner-draw unverified)
- [ ] 187H Selection/focus states (standard radio/input and bounded list measured click/key selection, viewport and notification gating source integrated; combo popup and native validation pending)
- [ ] 187I Disabled states (standard ancestor disabled state and owner list input rejection integrated; native validation pending)
- [ ] 187J Redraw invalidation (nested WM_PAINT, native MoveWindow, retained-list erase and reentrant invalidation deferral source integrated; native validation pending)
- [ ] 187K Regression (packet, clip, disabled/focus and DC cleanup source for button/static; owner-item reservation, rejection, stale owner, destruction and real measurement thunk source added; native execution pending)

### 188 — Dialog lifecycle (P2)

- [x] 188A Initialization ordering (source reviewed)
- [x] 188B Command ordering (supported root queue / host command source reviewed)
- [x] 188C Modal termination (source reviewed)
- [x] 188D Nested lifetime (subtree cleanup)
- [x] 188E GDI cleanup (subtree retirement)
- [x] 188F Failure cleanup (init error and stale teardown callback)

### 189 — Codec audit (P2)

- [x] 189A Static imports (recorded batch 180 inventory; local codec validation pending)
- [ ] 189B Dynamic dependencies (static candidate inventory linked in [P2 codec evidence](../../docs/knowledge/P2_CODEC_DYNAMIC.md); actual calls pending)
- [ ] 189C Configuration dialog (standard nested pages, bitmaps and radio input integrated; actual codec validation pending)
- [ ] 189D About dialog (standard modal source supported; actual codec validation pending)
- [x] 189E Open/close lifecycle (existing reserve/quarantine source reviewed)
- [ ] 189F Regression review (new synthetic fixtures; local execution pending)

### 190 — Vehicle delta (P2)

- [ ] 190A Locate movement update
- [ ] 190B Identify zero-delta consumer
- [ ] 190C Correct zero-delta movement
- [ ] 190D Test zero/short intervals

### 191 — Physics timing (P2)

- [ ] 191A Identify frame-dependent consumers
- [ ] 191B Correct verified time scaling
- [ ] 191C Test elapsed-time equivalence

### 192 — Mines (P2)

- [ ] 192A Locate trigger
- [ ] 192B Identify destroyed state
- [ ] 192C Correct activation
- [ ] 192D Test targets

### 193 — Turrets (P2)

- [ ] 193A Locate aiming
- [ ] 193B Correct aiming
- [ ] 193C Locate effects
- [ ] 193D Correct effects
- [ ] 193E Test

### 194 — HOVER (P2)

- [ ] 194A Map transitions
- [ ] 194B Identify invalid transition
- [ ] 194C Correct conditions
- [ ] 194D Test

### 195 — Warnings (P2)

- [x] 195A Locate triggers (lock-on and no-ammo static playback sites mapped; runtime validation pending)
- [ ] 195B Identify silence cause
- [ ] 195C Correct playback
- [ ] 195D Test


Follow [BLOCKERS](../../docs/state/BLOCKERS.md) and [RESULTS](../../docs/validation/RESULTS.md) for later evidence and validation.

- [x] 195F Fix premature DirectSound one-shot idle status while PCM remains queued (synthetic regression source; local execution pending). Does not establish warning silence root cause or close 195B–D.

- [x] 189G Codec frame reservation integrity / quarantine publication regression source (execution pending; does not close 189B–D/F).
