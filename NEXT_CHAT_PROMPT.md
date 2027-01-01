
## 2026-12-28: persistent native settings

Branch `work/native-x86` only; baseline `23e9466e1a9d42dd93aa899500f11aadc0e0486e`. User confirmed the reactive green load mask works, direct load succeeds, and Mission 3 Level 1 was playable without an observed crash. Keep retail serialization, native guest transitions, FPS pacing, audio, GDI and input providers intact.

- Settings in the opt-in `--frontend` host menu now stage display mode (windowed/fullscreen desktop), host window size, FPS, renderer, audio enable/volume, font preference and auto mouse capture. Apply & Save writes the existing XDG launcher settings file via exclusive same-directory temporary file and atomic rename; save failure leaves live settings unchanged. Back discards unsaved edits; Reset Defaults stages defaults until Apply & Save. No guest commands emitted by settings. The original menu route remains available.
- Existing six-line settings remain readable; appended lines are font (auto, liberation-sans, bitmap) and auto-capture (0/1). Default remains auto font, native software, windowed 640x480, 60 FPS, audio on, volume 100%, auto capture on. CLI `--configure --font liberation-sans` persists the previously user-selected Eurostile substitute; explicit RECOIL_EUROSTILE_FAMILY and RECOIL_SYSTEM_FONTS=0 retain their override behavior. `--reset-settings` recovers malformed preference files without modifying installation or saved games. One-launch CLI overrides remain unsaved unless explicitly applied/saved in frontend.
- Live apply updates both frame pacers, host master volume, auto-capture flag and SDL window mode/size without changing guest resolution; fullscreen uses desktop size, and selected window resolution is used on next windowed application/launch. SDL failure is logged and saved settings remain available for restart. Audio device enable, renderer selection and font resolution/cache changes are restart-only. No forced restart or guest save mutation. No retail controls rebinding; original Controls crash remains a separate issue.
- Added frontend state/atomic persistence regressions and mock launcher contract coverage for legacy settings, fonts, override precedence and reset. Source inspection only; user must compile and run launcher shell tests and verify live settings, restart persistence and save/load/gameplay locally. Continue to respect legitimate user-supplied installation, no bundled retail assets/binaries or ownership bypass, no Codex, no CI.


## 2026-12-28: native main menu — direct Load Game (source checkpoint)

Branch work/native-x86 only; parent `ffb60ab76bb440a85a00009f1342ea0dd9267534`. User reports retail save/load recovered after temporary-stream repair; no stray temporary files observed. Preserve the retail serializer and existing gameplay. The original launch/menu remains the default until the new opt-in `--frontend` path is locally validated.

- Native Home Load Game opens a read-only, case-insensitive deterministic picker of nonempty regular files under the existing runtime guest-fs SavedGames directory. Reject ambiguous case aliases, symlinks, directories, hidden/traversal names, unsupported characters and names longer than 40 ASCII bytes. Left/right or select the filename to cycle; explicit Load; Back and Original Load Menu remain available. Retail installation-only saves and excluded names are accessible through the original route, not the new picker. No save contents or serialization are changed.
- Read-only inspection of the user-supplied hash-pinned PE confirmed 0x435a70 state-zero sequence: path access 0x4a5c20, initial serializer 0x4c0050 (ECX path, returns success), post-load 0x415630, dialog-list destruction only when present, configuration getter/transform/setter chain at 0x435aeb..0x435b29, CRT _strdup IAT 0x4cc5e4 (cdecl one argument), persistent path 0x4f3ec4 and flag 0x4f3ea8=1, pop(1) via 0x4434b0 and replace with campaign 0x4f3e80 via 0x443160. Original campaign queues game 0x4f3eb0; game init performs second load at 0x42f07c and frees/clears its path. Do not call the UI selection handler or fabricate a dialog.
- Adapter sends the verified Start command once; consumes the request only at the main guest thread's idle manager PeekMessageA with exact shell/main stack, drained queue, hash/base validation, initialized serializer, inactive load dialog and empty load fields. Checks executable targets and vtable slots, rechecks save presence. Runs the same access/initial deserialize and configuration calls; retains CRT-allocated path with verified readback; checks event queue after each of the two events. No new game reset or duplicate mission init. Preflight/access refusal returns to original menus; failure after deserialization begins is fatal rather than replaying partially mutated state. This direct call sequence is static/trace-derived, not live validated.
- Opaque native loading overlay remains during direct load; reveals nonuniform retail primary frame when game manager top and cleared pending path agree, or after a 90-second presentation timeout. No pause/briefing/graphics rewrite; timeout reveals actual guest state, not synthetic success. The heuristic is unvalidated and does not fix green flashes on the original route.
- Session settings now include volume (existing DirectSound host gain), FPS and fullscreen; Controls page exposes auto mouse capture, click-to-capture and existing fullscreen hotkeys. Original guest key bindings unchanged; retail Controls crash and guest key rebinding, persistent session settings, pause/menu return, renderer/resolution changes still open. Persistent startup settings still use launcher --configure.
- Regression source covers safe save enumeration, one-shot load, overlay visibility and uniform frame detection, settings actions and cdecl argument cleanup. No compilation, tests or retail execution performed here; user validates.

```fish
git pull --ff-only origin work/native-x86
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-prototype frontend_
fish runtime/tools/play_recoil.fish --frontend
```

Use existing 32-bit SDL dependency environment. Test empty picker, actual save selection and restore at prior position, repeated save/load, Escape before mutation, New Game, original fallback, FPS/volume and capture. Inspect FRONTEND and NATIVE_BRIDGE_ERROR in the launcher log. Do not relax guards without live evidence. No main or work/discovery-shadow changes; no Codex/CI, legitimate user installation only, no bundled retail assets/binaries, no ownership bypass; respect licensing.

## 2026-12-28: guarded native New Game frontend (current)

Branch work/native-x86 only; parent `bbe63fee9ef96a3156160be78b025ea93e0ebd70` (playable original-menu path retained). User's natural GDB traces verified Easy/Normal/Hard = 0/1/2 at 0x407f10 and name ECX at 0x408120. Read-only local inspection of the user-supplied PE confirmed the documented SHA-256 and the following ABI/lifecycle: reset 0x406cf0 (no args), name and difficulty setters (ECX, no stack args), campaign flag 0x42ee40 (ECX=0x4f3e80, stack 1, ret 4), type-1 enqueue 0x4434b0 (manager ECX, stack param 1, ret 4), type-3 replace enqueue 0x443160 (manager ECX, stack screen and param, ret 8). The original commit handler 0x41c500 queues two pops only because it starts in the selection screen. Static inspection confirms 0x415650 and 0x41c6c0 enqueue type-2 pushes of main/selection respectively; the manager processes type 1 by popping and type 3 by replacing the top. The idle PeekMessageA return 0x442d4b precedes queue processing. Actual native idle stack shape must still be observed in gameplay.

Implemented opt-in `--frontend` Play → Name → Difficulty → Launch, no campaign picker. ASCII name entry (US scancodes, max 20 bytes, default Recoil), difficulty Normal default, explicit launch. Original Menu and regular launch without --frontend remain intact. Launch issues the existing Start WM_COMMAND exactly once; host overlay waits while the original video/game initializer runs. Escape or 20-second timeout relinquishes the overlay and restores the original route. No fake mouse/keyboard clicks or second initialization.

Native bridge extends existing GuestCall dispatch with C zero-argument and ECX thiscall 0/1/2 stack-argument variants; called only on main guest thread at empty manager PeekMessageA (matching caller and message pointer). Hash gate hashes the actual locally loaded bytes using sha256sum, requires known image and base, and refuses other versions. Preflight requires active manager, drained queue and exact stack [0x4f3e70,0x4edc58] (one pop) or [0x4f3e70,0x4edc58,0x4f32c8] (two pops); no arbitrary parent popped. These are source-derived candidate stack shapes, not yet native-validated. Validate executable targets, mapped writable name/difficulty/reset/flag storage and screen vtable slots. Use temporary NUL name buffer, call original reset and setters, read back name/difficulty, call original flag setter, queue selected pop count + type-3 transition to 0x4f3e80. Check event count, unchanged stack and last queued event fields after each enqueue. Request consumed before calls, no dispatcher references held over reentrant guest execution. Preflight refusal restores original menu route; any error after mutating calls aborts with bridge diagnostic (not unsafe retry). Actual campaign acceptance/briefing/assets/loading/gameplay are still entirely retail-owned; queue success is NOT gameplay success.

Regression source: frontend name bounds/encoding, difficulty mapping, stale binding, one-shot navigation, exact stack/queue decisions, and synthetic i686 GuestCall ECX/stack cleanup. No local compilation, no runtime tests, no CI. Validate:
```fish
git pull --ff-only origin work/native-x86
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-prototype frontend_
fish runtime/tools/play_recoil.fish --frontend
```
Use existing 32-bit dependency environment. Test each difficulty and custom name through briefing and Mission 1; compare against regular launch. Inspect `rg 'FRONTEND|NATIVE_BRIDGE_ERROR' "$log"` with the launcher-printed log path. Expect verified=true, idle stack, plan with one pop on main-only route, then new game queued. If timeout/preflight refused, capture exact stack and reason rather than relaxing guards. If crash after queue, capture core and last trace; fallback without --frontend. More menus, save/load, pause, and game-state replacement remain deferred. No gameplay, audio, graphics, input provider or FPS changes, retail binaries/assets or ownership bypass; legitimate user installation only; no main or work/discovery-shadow modifications.

## 2026-12-28: GDI wrapping and ANSI provenance trace

Active branch work/native-x86 only, parent `eea0770c91843d37d85d385f68344e3929a50163`. User confirmed FreeType improves text in some places; Symbol now resolves Standard Symbols PS after local gsfonts install, Arial regular/bold resolves correctly, Eurostile falls back to Noto Sans. Remaining ammunition/mission text corruption is not explained by font availability. Native trace shows DrawTextA caller 0x004baf7a, 144 bytes, flags 0x10 (DT_WORDBREAK), bounds (0,0,161,135); source ignored wrapping. Measurement caller 0x004bacdf, shadow/foreground calls 0x004baf12/0x004baf7a. These are observed call sites, not new dispatch targets.

Implemented shared GDI byte layout using selected system or fallback advances: word-boundary soft wrapping, CR/LF/CRLF explicit breaks, DT_SINGLELINE precedence, DT_CALCRECT computes actual wrapped rectangle without drawing, font cell height and optional DT_EXTERNALLEADING (previous fallback added two pixels unconditionally). Long words remain whole and can enlarge calculated width; clipping still applies to draws. Both foreground and shadow passes share layout; no changes to colors, color keys, transparency, texture formats or font resolution. Center positioning uses signed remaining width. Tests cover wrap/explicit breaks/long words, height, measurement-only, two-pass clipping and transparency, escaped ANSI and consumption of variadic words. Not complete Windows GDI support: tab expansion/prefix/ellipsis flags and advanced complex text layout remain outside this batch.

New optional RECOIL_TEXT_TRACE=1 (launcher forwarded): HUD_ANSI prints exact escaped input bytes (up to 512, length, source pointer, caller, flags), deduplicated by caller/flags/text hash (2048 distinct per host thread); HUD_LAYOUT reports returned height and rectangle after call; HUD_FORMAT traces provider sprintf/vsprintf/wsprintfA/printf/fprintf format pointer, destination, raw format bytes, consumed vararg indices/values and raw %s bytes, output/error; HUD_RESOURCE traces LoadStringA result. Format/resource trace limited to 2048 calls each. No speculative formatter or resource-decoding rewrite: existing lossy UTF-8 conversion and limited formats are known limitations; guest DLL functions executing native code bypass these providers, so absent HUD_FORMAT does not prove no formatting. Source trace can narrow origin, not yet confirm ammunition corruption cause. No proprietary fonts/assets bundled.

Validation deferred to user. Run from root:
```fish
git pull --ff-only origin work/native-x86
cargo test --manifest-path runtime/Cargo.toml draw_text_a_
cargo test --manifest-path runtime/Cargo.toml hud_ansi_trace_
env RECOIL_HUD_TRACE=1 RECOIL_TEXT_TRACE=1 fish runtime/tools/play_recoil.fish
set log (/usr/bin/ls -t "$HOME/.local/state/recoil-runtime/logs/"play-* | head -n 1)
rg 'HUD_(ANSI|LAYOUT|FORMAT|RESOURCE)' "$log" | tail -n 100
```
Use previously working 32-bit SDL environment if necessary. Verify mission briefing wraps and shadow stays aligned; reproduce ammunition HUD and compare escaped raw bytes, pointer and upstream output. For system font A/B use RECOIL_SYSTEM_FONTS=0 with same trace. No local compilation, runtime testing, or CI executed. Preserve gameplay checkpoint; never modify main/work/discovery-shadow, licensing and legitimate user installation only, commits [skip ci].

## 2026-12-28: local Arial / FreeType GDI backend
Active branch work/native-x86 only. Parent `afdd86120bf6fb0eb9cf5536944e7dda325e4fe7`; playable checkpoint retained. User reported prior HUD changes did not resolve rectangular glyph corruption. Confirmed from local objdump: 0x004DACC0 is "Arial"; CreateFontA return 0x004BABF9 requested small heights 8/10/13, widths 6/7, weights 500/600; user has local Arial Regular and Bold and lib32-freetype2/lib32-fontconfig. Latest trace contained font creation but no DrawTextA calls; older strict interpreter trace in earlier sections established bitmap font table cleared at 0x0056179c and DirectDraw GetDC -> DrawTextA return 0x004baf12/0x004baf7a -> ReleaseDC. Native shared provider stored font family/weight but always generated built-in bitmap patterns; that is a confirmed compatibility gap, not proof of the current HUD root cause. Unresolved MFC EnumFontFamiliesA/TextOutA/ExtTextOutA/TabbedTextOutA imports were not observed called; no fake providers added.

Source: optional `system-fonts` Cargo feature adds a C Fontconfig/FreeType adapter, linked using existing 32-bit pkg-config/C build. Resolve local family, weight and slant; approximate signed LOGFONT height and average width, use FreeType monochrome glyph bitmap/advance/bearing and cell metrics. Western ANSI/CP1252 (charset 0 or 1) only; other charsets, excessive dimensions and failed resolutions fall back to prior bitmap renderer. Missing individual glyphs use the resolved question-mark glyph. Bounded 16-entry thread-local cache including failed resolutions, max 4 MiB owned bitmap data per face; no live FT handles after rasterization. Shared DrawTextA / GetTextExtentPoint32A / GetTextMetricsA use the same font; preserve charset in GetObjectA. Monochrome rasterization intentionally preserves exact color-key transparency. No changes to retail mission/menu, D3D, DirectDraw conversion, timing, or save handling. Font metrics are approximations (no full Windows font mapper, kerning, advanced scripts or all GDI layout flags). Original font files are not distributed. See runtime/docs/NATIVE_SYSTEM_FONTS.md.

Launcher enables the optional feature when fontconfig/freetype2 pkg-config metadata is available at build, and selects system fonts in normal windowed/hardware sessions. `RECOIL_SYSTEM_FONTS=0` selects previous bitmap path without rebuild. Probe stays dependency-free. `RECOIL_HUD_TRACE=1` emits HUD_FONT_CREATE/SELECT/RESOLVE/DRAW (bounded), actual face, metrics and raw bytes/missing count. Source regression tests added for CP1252, resolution/cache, monochrome raster, clipping/key, charset and launcher flag. No compilation or gameplay tests performed, no CI. Verify both backends on same scene and inspect logs. No main or work/discovery-shadow changes; use [skip ci], no retail assets or ownership bypass.

## 2026-12-28: graphical campaign draft and HUD packed-pixel fixes

Active branch work/native-x86 only, parent `f88c33f8936ac35697222d233637abd636a1fdf2`. Preserve native-only checkpoint `64927f51b96824dd81d3b6e2b46931389a5d3270` and user-verified play/FPS `026ed71da0583b37cff7e0de53fd5f8a2e5acbc3`. See runtime/docs/NATIVE_FRONTEND_REPLACEMENT.md second slice, including Fish validation and read-only graphical GDB script. Host frontend campaign/difficulty draft controls implemented, explicitly unapplied; only existing live Start command dispatched, no fake clicks or second initialization. Historical screen identities 0x004edc58, 0x004f32c8, 0x004f3eb0 and first mission asset open do not establish callable ABI or difficulty encoding. Full graphical removal remains blocked until natural transition producer/args/lifecycle are verified. Default gameplay launch untouched.

HUD source fixes: preserve unchanged packed alpha/palette/key bits and pitch padding during GDI conversion, preserve small glyph bearing, paired blit clipping/stretch and overlapping copies, BltFast source key. Optional bounded D3D HUD UV/format/pitch/key/alpha diagnostics via forwarded RECOIL_HUD_TRACE. No unproven alpha/UV hacks. Added regression tests; neither local build nor tests/gameplay run. User should compare normal launch and --frontend, capture HUD traces plus affected screenshot and renderer mode. Never touch main/shadow, no bundled retail assets or ownership bypass, respect upstream licensing, commits [skip ci].

# Native frontend replacement — first slice, 2026-12-28

Active branch work/native-x86 only; rollback reference `64927f51b96824dd81d3b6e2b46931389a5d3270` (native-only launch); user-confirmed gameplay/FPS at `026ed71da0583b37cff7e0de53fd5f8a2e5acbc3`. See [native frontend evidence and validation](runtime/docs/NATIVE_FRONTEND_REPLACEMENT.md) (repo-relative). Read consolidated knowledge at `78ba94308cefd283c46eb8eaeb819db61d326901` and the retail startup/menu documentation. The observed Start command 0x68 maps to 0x430740 and normal engine initialization; 0x9c55 replay after Start previously caused duplicate video init. Mission/screen/save/teardown candidates are not independent callable APIs.

Implemented opt-in `--frontend`: Rust host lifecycle/navigation, new SDL pixel layout in place of the initial Win32 menu (only when attached live HWND and enabled Start leaf are observed), keyboard/mouse, session FPS/fullscreen settings and explicit Original Menu fallback. Start/Exit post existing real WM_COMMAND only after checking current live menu. No synthetic mission events, direct retail calls or forced guest state. Start is one-shot; guest-owned is not gameplay. Existing graphics/input/audio/scheduler/ownership paths unchanged; regular launch untouched. Original graphical campaign/difficulty/pause/save/load/mission-completion screens and internal mission state still retail-owned pending verified ABI and state transitions. This is a first replacement slice, not completion of the full menu rewrite.

Regression tests added: host navigation/one-shot/stale menu/input/render tests; live binding checks and launcher mock option routing. No compilation or gameplay validation performed; run local:
```fish
git pull --ff-only origin work/native-x86
sh runtime/tools/test_play_recoil_native.sh
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-prototype frontend_
fish runtime/tools/play_recoil.fish --frontend
```
Observe actual start/mission progression, compare original launch, and verify keyboard/mouse and settings. The GDB transition observer documents the route toward a safe engine adapter; verify exact PE hash first. No Codex/CI, never main or shadow, no assets or ownership bypass. Prior audio/HUD/stability validation remains pending.

---

# Native-only launcher and text update — 2026-12-28

Active branch: `work/native-x86` only. Base `4fd9035bcdd5842968b87655fb682d902289d4b7` (DirectSound PCM implementation, not yet validated). Native gameplay and 60 FPS pacing were user-confirmed at `026ed71da0583b37cff7e0de53fd5f8a2e5acbc3`. The interpreter/reference history remains on untouched `work/discovery-shadow` (knowledge checkpoint `78ba94308cefd283c46eb8eaeb819db61d326901`).

- The default Fish launcher runs native i686 directly into the original game's flow, with the existing installation, filesystem, input and rendering providers, cooperative worker execution, 60 FPS, and DirectSound audio enabled. No separate interpreter menu or execution mode. Headless `--native-probe` stays silent, preserving diagnostics.
- Settings: `--settings` displays current preferences; `--configure --fps 60 --audio --volume 80 --windowed --resolution 1280x960` persists validated scalar preferences in the user's config directory. One-shot overrides omit `--configure`. Renderer selection `--software|--hardware`; `--fps 0` uncapped; `--no-audio` silent; width/height are host window dimensions only, not internal game resolution. This is a CLI settings interface, not a new graphical menu. Existing setup is unchanged; local i686 SDL prefix is recognized if explicit environment settings are absent.
- Retired interpreter modules, experimental guarded native-block interpreter backend and interpreter launch/probe wrappers; removed CPU vector command and image code-cache tracking. Shared discovery dispatcher, PE inspector/loader, native execution, SEH, thread scheduling, input, audio and DirectDraw/D3D2 remain. Research notes and reference vectors remain as historical evidence; run old interpreter work on its separate branch.
- GDI fixes: preserve CreateFontA/CreateFontIndirectA width (retail trace requested height -10, width 6), return LOGFONT width through GetObject, use selected width consistently for text measurement/rasterization, constrain bold glyph pixels to their measured cell, and preserve lowercase shapes in the generic fallback rasterizer. Existing DirectDraw color-key behavior stays intact. This is a concrete provider correction, not verified pixel-perfect retail HUD repair; actual font assets are neither shipped nor substituted.
- Added synthetic launcher assertions for native default, cap, audio, scheduler, settings persistence/overrides and invalid values; GDI assertions for selected width and lowercase. Compilation, tests and retail visual/audio validation explicitly deferred to user. Existing intermittent SIGSEGV/SIGFPE and music/dialogue limitations remain open; do not claim they were resolved.

Local Fish validation:
```fish
git pull --ff-only origin work/native-x86
sh runtime/tools/test_play_recoil_native.sh
cargo test --manifest-path runtime/Cargo.toml --features d3d2-prototype gdi_
fish runtime/tools/play_recoil.fish --settings
fish runtime/tools/play_recoil.fish
```
If audio or HUD still misbehaves, capture the new log and screenshot; compare against the prior checkpoint. No CI, no Codex, never touch main or shadow. Legitimate local game installation only; no bundled retail binaries/assets or ownership bypass.

---

# Recoil Runtime — Current Handoff

## Experimental DirectSound PCM output — 2026-12-28

Baseline `026ed71da0583b37cff7e0de53fd5f8a2e5acbc3`: user confirms native Mission 1 playable with 60 FPS cap and gameplay speed/input feel correct. Earlier intermittent SIGSEGV and SIGFPE are unresolved; don't conflate this audio work with a stability fix.

Evidence: user-supplied PE import table inspected locally (objdump metadata only): DSOUND.dll ordinal 1, WINMM auxGetDevCapsA/timeGetTime/auxGetNumDevs/auxGetVolume/auxSetVolume/mciSendCommandA/mciGetErrorStringA. Local strings include CDAudio/cdaudio and video/intro_01.avi. Consolidated reference 78ba94308cefd283c46eb8eaeb819db61d326901 docs/knowledge/{02_GAME_ASSETS,06_LAUNCHER_INPUT_MEDIA}.md records historical SETS/WAVE/cues/CD metadata readers, not actual playback. Shared MCI explicitly reports invalid device for optional CD audio; AVI stream fallback unchanged. No proof yet whether mission dialogue is PCM, another codec, AVI or a separate route. No media emulation/ownership changes, no extracted retail audio distributed.

Implemented opt-in `--audio` (default prior silent behaviour). New runtime/src/audio.rs is shared discovery-dispatch provider: DirectSoundCreate ordinal/name, IDirectSound/IDirectSoundBuffer vtables with real ABI thunks, checked guest allocations, primary configuration, secondary PCM mono/stereo unsigned 8-bit/signed 16-bit, wraparound Lock/Unlock with snapshot on unlock, duplicate backing/refcounts, independent play cursors, Play/Stop/loop/status/position, volume/pan/frequency and software mixing with clipping. Device retained until final child release. SDL2 queue functions in existing window.c; 48 kHz stereo S16, small bounded queue serviced by Window::pump, no guest code or guest pointers on audio thread. Preserve FPS pacing, cooperative scheduling, input and default silent path. Host device failure reports unavailable. No new dependencies.

Limitations: not yet compiled or heard in retail. Only basic legacy PCM; nearest-neighbor resampling, queued mix cursor approximates playback/write cursor, stop/volume changes affect future queued samples (latency), long gaps in host pump can underrun. No 3D, hardware-only buffers, notifications, FX, primary streaming lock, compressed audio, DirectSoundBuffer8, true CD/music/MCI/AVI playback, or source-specific dialogue decoder. Unsupported requests return errors rather than fake success. Check actual retail flags and audio method traces before expanding. Tests: directsound_pcm_lock_duplicate_play_mix_and_release, directsound_pcm_8bit_stereo_and_format_validation, native COM thunk and launcher routing additions. Compilation and tests deferred per user, no Codex or CI.

Run with existing i686 SDL2 setup and RECOIL_NATIVE_COOPERATIVE_THREADS=1, RECOIL_AUDIO_TRACE=1, optionally RECOIL_MCI_TRACE=1, `fish runtime/tools/play_recoil.fish --native --fps 60 --audio`. Omit --audio to retain silent mode. Confirm sound effects (engine/fire/impact), dialogue separately, no gameplay regressions; capture DSOUND_BUFFER/PLAY/STOP and failures. Only legitimate user-supplied installation, respect upstream licensing; never main or shadow, all commits [skip ci].

## Native playable milestone and configurable FPS cap — 2026-12-28

Parent `706819e20489d89c74093c14d3f0c767f1e049a7` is the first user-confirmed playable native Island Storm checkpoint (menus, loading, tank control and screenshot). FPS not measured; user reports gameplay too fast. Separate earlier SIGFPE at 004bfe63 is still unresolved; a later 120s timed run exited 0, not evidence of mission completion. Keep interpreter fallback.

Implemented `--fps N` (0–1000, default 60, 0 disables software pacing) in existing play_recoil.fish, forwarded as RECOIL_FPS through its sanitized environment. Shared live Window refresh gate uses monotonic nanosecond deadlines; uncapped native window still polls on existing 2 ms pump cadence and is subject to rendering cost. More importantly, successful non-self Blt/BltFast/Flip copies to the primary surface advance an additive shared DirectDraw counter; native interactive bridge reserves a frame deadline and waits through its existing cooperative scheduler outside the provider borrow. Offscreen draws, failed copies and color fills don't pace; no caller-address patching, guest clock changes, input rewrites or headless throttling. Interpreter gets configurable host refresh only, not new CPU throttling. Multiple primary copies in one logical frame can over-throttle, and pacing does not guarantee original simulation speed. No raw assets/binaries, no ownership bypass.

Tests added: deterministic live_fps_pacer_caps_and_recovers_without_catchup; primary/offscreen/failed-copy assertions in directdraw_blt_source_key_preserves_matching_destination_pixels; mock launcher default/30/uncapped/invalid options. Rust builds, Fish tests and actual gameplay validation deferred to local user; no Codex or CI. Test 60 then 30 if still too fast; compare gameplay speed, responsiveness and stability. Use --fps 0 for uncapped benchmarking. Only work/native-x86; never main or work/discovery-shadow; all commits end [skip ci]. Legitimately acquired user-supplied installation, respect upstream licensing.

## Native resumable worker checkpoint — 2026-12-28 (latest; supersedes older startup status)

Branch `work/native-x86`, parent `c9f59092a9eab501db42a9dde8a5cdf46178435c`. User's interactive launcher run reached start menu → New Game → difficulty → Island Storm loading screen, stayed at 0% for ~43–47 seconds. Trace `play-20261228-130608-U05eeK`: successful DirectDraw calls, suspended CRT worker CreateThread (entry 780177ab), ResumeThread, 436 main Sleep(100) calls from 0040425d; no subsequent infinite thread join. Log ended at process exit 0; this is NOT confirmed mission entry. Old native bridge marked worker Ready at ResumeThread, but ran it only on an infinite join and to completion. Main Sleep blocked the only host thread. This is a concrete scheduling divergence from `runtime/src/guest_threads.rs` (interpreter snapshots CPU/segments/FPU, queues workers, sleeps until ready, tracks critical section ownership).

Implemented in `runtime/src/native_memory.rs` only: opt-in single-host-thread stackful cooperative fibers, switch at Sleep (including 0 and 100 ms), thread joins, critical-section contention, blocking event waits and WaitMessage; round-robin ready worker selection, persistent stack and TEB, shared PEB/compatibility providers, i386 C ABI nonvolatile register + stack preservation and FXSAVE/FXRSTOR, per-worker last error/inline TLS and shared index allocation, FS descriptor rebasing rather than consuming a descriptor per worker, normal return/worker ExitThread completion and bounded thread join timeouts. Main sleeps keep servicing the existing window. Event waits poll real provider state with auto-reset semantics; no fabricated events or media. Trace markers NATIVE_THREAD_START/YIELD/RESUME/EXIT. Interpreter, launcher, input, asset and rendering code unchanged.

Regression: existing separate TEB/exit-code test retained; new `native_memory_cooperative_sleep_resumes_workers_with_private_teb_tls_and_stack` covers suspended workers, round-robin, multiple TEBs sharing one FS selector, shared PEB, private TLS/last error, stack canary, FPU control word, normal return and explicit ExitThread, main Sleep(100) resuming a timed worker. Existing event tests retained. Native switch assembly independently assembled/linked as a standalone ELF i386 smoke harness and disassembled successfully; environment refused execution (Exec format error). Rust/Cargo and runnable i686 execution unavailable here: Rust tests, compilation and retail verification **not run**. No CI.

Remaining limits: cooperative only (no preemption of CPU-bound workers without a yield), no DLL_THREAD_ATTACH/DETACH or arbitrary SEH unwind, yielding during native SEH search rejected, main ExitThread/infinite Sleep unsupported, multi-object event wait supports events only, no true parallel worker execution. Explicit worker ExitThread abandons active guest frames; no Windows unwind/cleanup equivalence claimed. Do not remove the interpreter until native Mission 1 gameplay is verified. Validate locally first:

```fish
git pull --ff-only origin work/native-x86
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --bin recoil-runtime native_memory_cooperative
env PKG_CONFIG_PATH="$HOME/.local/recoil-deps32/lib/pkgconfig" PKG_CONFIG_LIBDIR=/usr/lib32/pkgconfig LD_LIBRARY_PATH="$HOME/.local/recoil-deps32/lib:/usr/lib32" RECOIL_NATIVE_COOPERATIVE_THREADS=1 RECOIL_NATIVE_TRACE=1 RECOIL_FILE_TRACE=1 timeout 120s fish runtime/tools/play_recoil.fish --native
```

Select New Game/difficulty, report loading progress, new thread markers and last provider/error, or coredump if signal. Compare against working interpreter Mission 1 baseline. Only legitimately acquired user-supplied installation; no ownership bypass or bundled retail assets/binaries, upstream licensing respected. No main or shadow changes; all commits [skip ci]. Audio, video, Android deferred.

## Native launcher integration checkpoint — 2026-12-28

User explicitly reauthorized native execution *inside the existing custom launcher*. Read the [consolidated reference](https://github.com/JaspreetSingh199/reco-recomp/tree/78ba94308cefd283c46eb8eaeb819db61d326901/docs/knowledge); the stable shadow branch is read-only and retains the interpreter gameplay baseline. Initial parent: 9c7438b351be09498e1276c4690732c9fa1b3e89. No wholesale merge.

- `runtime/tools/play_recoil.fish`: opt-in `--native` reuses the existing installation configuration, guest-fs, logging, window/input and rendering service; separate i686 target directories. `--native-probe` headless diagnostic uses d3d2-prototype without SDL2; `--native --hardware` requests existing D3D2 GPU feature. Default interpreter unchanged; leave off native flag for manual fallback, no automatic relaunch/masking of guest errors. Native is experimental, not playable yet. Existing keyboard/mouse unchanged.
- `runtime/build.rs`: use -m32 for manually compiled C objects on x86_64 -> i686. Launcher selects common 32-bit pkg-config libdirs when no explicit PKG_CONFIG_LIBDIR; other configurations must supply correct target libraries. Link/build not validated.
- `native_image.rs`: optional local messages.dll discovery for game probe, case-insensitive, refuses ambiguous or outside-installation automatic resolution; explicit local module still accepted. No invented resources.
- `dispatch_discovery.rs` and `native_memory.rs`: extract shared lexical GetFullPathNameA implementation and use native CWD. Trace native normalized filesystem arguments under RECOIL_FILE_TRACE, without changing native access restriction or drive/media semantics. Syntax success does not authorize storage. Native media detection **not fixed** by this batch; capture real rejected path, inspect authorized configuration without faking media or ownership. Existing file access remains constrained as before.
- Added native_full_path_syntax_does_not_authorize_storage, native_optional_module_discovery_uses_only_local_files, and synthetic launcher routing test runtime/tools/test_play_recoil_native.sh. No existing tests removed. No retail files used by tests. POSIX shell syntax check of the launcher fixture passed; Rust/Fish absent in remote execution environment; no compiler, Fish test, retail or graphics validation. Run focused i686 tests, shell fixture and launch headless trace first; interactive requires user-supplied 32-bit development libs. Do not claim startup success on guest exit 0. No main, no shadow edits, all commits [skip ci]. Audio/video/Android remain deferred; ownership checks intact.


**Active branch notice:** `work/native-x86`; the final Native x86 continuation section supersedes historical branch/status text below.

## Current priority — interpreter/native startup parity audit (2026-12-28)

**This checkpoint supersedes earlier native next-task recommendations.** Native execution is an acceleration/backend effort for the existing working compatibility runtime, not a separate game or a new physical-CD workflow. Preserve the interpreter fallback, launcher, keyboard/mouse, asset handling and renderer. Audio, video improvements, Android and launcher changes remain deferred. This is a preservation runtime for legitimately acquired user-supplied installations; preserve media/ownership checks, never fabricate media or success, never bundle retail code/assets, and respect upstream licensing.

Audited GitHub snapshots: native `3167aa46232cfc34bdb34a94d8d018c199dd0f8d`; interpreter reference `d259c52cb73ad256c46f3226e8c496bd2fdb6740` (also merge base; native is 253 commits ahead, 0 behind at audit time). Only six runtime source files differ in the compare: d3d2.rs, dispatch_discovery.rs, main.rs, native_config.rs, native_image.rs, native_memory.rs. In particular cpu.rs and the working launcher are retained. Reference SHADOW_HANDOFF records Mission 1 player camera/HUD and six frame updates with actual packaged asset reads including maps\\m1.zmap; do not confuse interpreter evidence with native validation.

**Latest user trace (not rerun here):** CRT/MFC attachment and window/show/update progress; missing messages.dll originally produced error 126 and orderly ExitProcess. Supplying the user's existing messages.dll resolved that immediate loader failure; the next observed loop enumerates logical drives, reports drive types 3 and 5, then FindFirstFileA returns INVALID_HANDLE_VALUE and GetFullPathNameA returns 0, both with error 123 (ERROR_INVALID_NAME), followed by the retail media prompt. The trace records a pointer, not the corresponding raw filename. No confirmed native menu, Mission 1 or render parity yet.

### Source comparison and confirmed mismatch

- Native `runtime/src/native_memory.rs:1079-1084` (`native_path`) calls shared full_guest_path but then admits only C:\\ paths. Lines 1107-1120 apply that to GetFullPathNameA; lines 1240-1258 apply it before shared CreateFileA, FindFirstFileA, GetFileAttributesA and CreateDirectoryA dispatch, setting error 123 on rejected paths. Thus native can reject otherwise valid guest path syntax before any shared filesystem lookup. Meanwhile shared drive providers (`dispatch_discovery.rs:10920-10943`) advertise C: and D:, and report drive types 3 and 5. The equivalent interpreter providers exist at reference lines 10850-10873. This inconsistent namespace explains the observed error pattern; the exact rejected string must still be captured to prove the specific call. An advertised drive is not evidence of actual media/ownership. Do not introduce a fake drive, map an install directory to impersonate media, or force a successful media check.
- Reference `dispatch_discovery.rs:1580,1661,2120,12213`: full_guest_path handles explicit drive syntax separately from guest-relative path resolution; FindFirstFileA performs actual wildcard enumeration through the configured runtime filesystem and asset root, case-insensitively, with real missing-file results. On native the corresponding shared providers still exist (lines 1590,1671,2130,12283); the native pre-dispatch wrapper is the divergence. Existing asset policy also separates read-only user assets and writable runtime copies (native shared dispatch lines 1772-1820). Do not replace this with a new asset layer. Any future namespace refactor must distinguish path syntax, configured authorized storage and ownership/media verification, fail closed for absent/unauthorized resources, and audit containment rather than assuming every legacy provider is fully correct.
- Reference `cpu.rs:15110-15236` (`probe_file`) orders explicit dependencies, locates an existing local messages.dll alongside the game, sets CrtState.asset_root, records guest module names, and attaches before game entry. Reference `runtime/tools/recoil_launch.fish` sets a private RECOIL_RUNTIME_FS, selects discovery-dispatch, and supplies the configured guest path and legitimate DLLs. Native `native_image.rs:351-388` reads only explicitly supplied PE arguments, derives asset root from canonical game parent, uses C:\\<filename> for the guest executable and root-level names for DLLs. Its LoadLibraryA branch (`native_memory.rs:1281-1293`) looks only in registered modules. Reuse the established local-module/configuration policy, not protected third-party downloads. Compare guest CWD/module naming and attach semantics before any changes; these are additional divergences, not yet demonstrated causes of the current failure.
- Shared GuestCallRegistry/CrtState and GuestIo already bridge compatibility services. Native has its own execution/TEB and ABI boundaries, which should adapt to these services rather than duplicate the game environment. Existing native file regressions cover a C: asset and relative CWD read (`native_memory.rs:3000,3160` approximately); they do not establish cross-provider namespace or real-media parity.

### Next authorized engineering gate (not implemented in this audit)

1. Establish a matched interpreter/native baseline from the same user-supplied installation, authorized configuration, dependency inventory and runtime filesystem policy. Compare module lookup, guest path/CWD, and actual provider arguments/results without altering ownership checks. Collect raw rejected path and actual media/installation state; do not assume what file the retail code is requesting.
2. Design a single shared filesystem/startup compatibility contract. Validate ordinary path normalization independently of access authorization using synthetic non-retail fixtures, case-insensitive lookup, missing/unconfigured storage, read-only assets, runtime write isolation, ABI output lengths and last-error parity. Preserve all required media/ownership checks; do not make the retail check pass by inventing media or resources.
3. Only with explicit implementation authorization, make minimal provider-boundary changes and test interpreter and native paths together; preserve fallback and input/rendering. Validate startup through the legacy working gameplay path before expanding graphics. Do not chase new providers or speculative media work until parity is demonstrated.

Documentation-only checkpoint: no source, assets, runtime behavior or launcher changed; no builds/tests/retail runs performed. Prior user build/trace and interpreter reference evidence are not fresh validation. Work only on work/native-x86, never main or work/discovery-shadow; every commit ends [skip ci]. Conserve usage; wait for user authorization before implementation.



Date: 2026-12-25
Repository: `JaspreetSingh199/reco-recomp`
Branch: `work/discovery-shadow` (isolated discovery branch; based on `runtime/v0-bootstrap`)

**Current continuation:** Retail Mission 1 gameplay is verified with the player camera and HUD. Read the final section and the shadow handoff for the evidence and replay.

## LATEST RETAIL BOOT-PROBE CHECKPOINT — 2026-12-25 12:25 IST

This section supersedes the earlier “Validation status” and “Immediate next actions” above. Preserve the older entries as chronological history; do not treat their pending probe status as current.

Evidence archive: `20261225-122507.tar.gz` (user supplied; extracted and inspected). Probe ran on:
- Branch: `runtime/v0-bootstrap`
- HEAD: `af9020dacfd8c2ab154313d64aa5bc83869035ca`
- Tracked worktree clean and synced with `origin/runtime/v0-bootstrap`; only generated `recoil-boot-logs/20261225-122507/` was untracked.
- Recoil.exe SHA-256: `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0` (expected match).
- MFC42.DLL SHA-256: `f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1` (expected match).
- Probe used the existing release runtime with `--no-build`; summary records build status 0 and probe exit status 0.
- Guest instruction budget: 2,000,000; stop reason: budget exhausted, not normal application exit.
- Final guest EIP: `0x0048ae78`; ESP: `0x7fffefec`.

Confirmed from trace:
- MFC42.DLL was mapped at `0x5f400000`, entrypoint `0x5f406c92`; the MFC module executed initialization code including CRT `__dllonexit` calls.
- `messages.dll` was also loaded at `0x10000000`.
- Retail app created window class `recoilclass` and title `recoil`; `ShowWindow` and `UpdateWindow` were called.
- DirectDraw initialization reached `DirectDrawEnumerateA`, `DirectDrawCreate`, `SetCooperativeLevel`, `CreateSurface`, and surface method calls. Runtime reported one 1024x768 16-bpp primary surface.
- Framebuffer was written at 1024x768 with 325,216 non-black pixels. The supplied PPM shows retail Recoil/Zipper Interactive/EA splash artwork.
- After startup, trace shows repeated `user32!PeekMessageA` calls (36,033 recorded) at return EIP `0x00442d4b`; the probe exhausted its instruction budget while in this polling path.
- The prior `MSVCRT.dll!memset` argument-shift blocker did not recur in this run.

Do NOT overstate:
- The successful process exit code only means the probe command completed its configured run; it stopped because the guest instruction budget was exhausted.
- This evidence establishes retail window creation and splash framebuffer output, not interactive gameplay.
- Do not claim exact MFC `InitApplication`, `AfxWinMain`, or Recoil `InitInstance` boundaries unless separately identified by source/trace evidence. Do not claim main-menu or mission entry.

Next engineering task:
1. Audit the runtime's `PeekMessageA`, `GetMessageA`, `TranslateMessage`, `DispatchMessageA`, `PostMessageA`, and window-procedure/message-queue implementation against the captured trace.
2. Determine why the retail loop is repeatedly polling and whether the guest queue contains pending messages or the API stubs return the wrong status/MSG contents.
3. Add narrowly scoped message-queue tests first; preserve existing behavior and avoid arbitrary synthetic messages as a “fix”.
4. Implement only the smallest correct message-pump behavior, rerun focused tests, then rerun the controlled probe with identical retail input hashes and preserved logs.
5. Keep all repository/CI constraints: only `runtime/v0-bootstrap`, no main, no reset/rebase/force push, no CI before 2027-01-01, every commit ends `[skip ci]`.

## Read first

1. [Canonical Phase C/D audit and continuation](NEXT_CHAT_PROMPT_C_D_CONTINUATION.md)
2. [Runtime architecture, current features, known gaps and probe instructions](runtime/README.md)
3. [Phase C continuation](NEXT_CHAT_PROMPT_C_CONTINUATION.md)
4. [Phase D continuation](NEXT_CHAT_PROMPT_D_CONTINUATION.md)

The combined C/D handoff is authoritative for CPU/exception/paging work. This file is the short entry point; preserve the detailed chronological history in the continuation documents.

## Safety and repository rules

- Never touch `main`.
- Work only on `runtime/v0-bootstrap` unless the user explicitly directs otherwise.
- Preserve local changes. No reset, rebase, force push or destructive cleanup.
- Every commit message must end with `[skip ci]`.
- Do not trigger CI before 2027-01-01.
- Do not claim tests, formatting, builds or runtime probes passed unless the corresponding fresh output exists.
- Use Fish syntax for user-facing shell commands.
- Do not alter the retail executable or the user's Wine prefix.

## Current branch checkpoint

The latest source change corrects the indirect IAT tail-JMP provider stack frame:

- Commit `3b35f3398692d4fc43b8fcd47068253f6576fea2`: fixes argument extraction and stack cleanup in `runtime/src/cpu.rs::invoke_provider_boundary`; adds `indirect_iat_tail_jump_memset_reads_arguments_and_preserves_cdecl_stack`.
- Commit `ce54abd23cc2bc0dc54165bec2551aa82ab5b4c7`: boot probe enables `RECOIL_CF_TRACE=1`.
- Subsequent documentation commits record the evidence and handoff status; inspect current remote HEAD before making changes.

The first controlled boot probe (pre-fix) successfully built the release runtime and entered MFC42. It stopped at `MSVCRT.dll!memset` with shifted arguments. The source audit identified the tail-JMP off-by-one: after popping the inherited return address, ESP already pointed to argument 0, but the dispatcher advanced another dword and then consumed another dword during cleanup. The 256 MiB memory-operation guard was intentionally retained.

## Validation status

- Pre-fix release build: passed.
- New source fix and regression test: not yet compiled or executed.
- Post-fix targeted tests, `cargo fmt --check`, full tests, release build and boot probe: pending.
- First probe did not create a framebuffer.
- Do not report MFC42 attach completion, `InitApplication`, `AfxWinMain`, Recoil `InitInstance`, main-menu rendering or gameplay until fresh trace evidence proves them.

## Immediate next actions

1. Confirm current remote HEAD and local branch/worktree state.
2. Run the new tail-JMP memset regression and existing indirect-IAT CALL/JMP provider tests.
3. Run `cargo fmt --manifest-path runtime/Cargo.toml --check`.
4. Run `cargo test --manifest-path runtime/Cargo.toml` and `cargo build --manifest-path runtime/Cargo.toml --release`.
5. If those pass, rerun `recoil-boot-probe.fish` using the same Recoil.exe and MFC42.DLL inputs. Preserve all logs and compare hashes.
6. Audit each subsequent first failure from source + trace; do not broadly relax provider argument, memory, or API validation.

## Evidence from first probe

Archive: `20261224-171104.tar.gz`

- Branch: `runtime/v0-bootstrap`
- Pre-fix HEAD: `d1f8b1a77ef5852c84d33da612d05f613ee2be4f`
- Recoil.exe SHA-256: `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`
- MFC42.DLL SHA-256: `f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1`
- Runtime release build exit code: 0.
- Boot probe exit code: 1.
- First failing provider: `MSVCRT.dll!memset`.
- No framebuffer created.

## Important file-integrity note

The previous root `NEXT_CHAT_PROMPT.md` content began with Rust source and was approximately 1.36 MB, not Markdown. This commit replaces that malformed root entry point with this concise handoff. Detailed C/D history remains in the continuation documents and runtime README.


The repository validation runner `recoil-validation.fish` now defaults to four focused provider-boundary regressions before broad checks: the new tail-jump memset test, existing indirect IAT JMP/controlfp, indirect IAT CALL/cdecl, and stdcall cleanup. Use `fish ./recoil-validation.fish` from repo root; it writes timestamped logs under `recoil-validation-logs/`. Commit `36c8b873b14dfd81b963c917473bb952ecdf90bd`.


## Validation runner logging correction (2026-12-24)

The first run of `recoil-validation.fish` produced only `repository-state.log`, `run.log`, and `summary.txt`. Its summary reported zero focused-test failures and two broad-stage failures, but the individual command logs were missing, so the failing stages could not be identified. The runner's logging helper has now been changed to receive explicit master-log and per-stage log paths as arguments rather than relying on caller-local Fish variables. Each stage should now produce its own `.log` file and append its command/output/exit code to `run.log`. This correction is committed as `61ef5b37135e85aeb4b4bb9af5270db924a1d82a`; it has not yet been executed locally. Re-run `fish ./recoil-validation.fish` after pulling the branch, then inspect the generated per-stage logs before attempting another boot probe. Do not infer that the earlier two broad failures are source failures until their exact logs are available.


## Validation evidence — 2026-12-24 17:37 IST

Validation archive `20261224-173713.tar.gz` was captured on branch `runtime/v0-bootstrap`, HEAD `d3a7a349e33c87e0f39318d79df0ce4387892bda`, with tracked tree clean and upstream equal. The corrected runner successfully emitted per-stage logs. Results:

- All four focused provider tests passed individually: tail-JMP memset argument/stack regression, indirect-IAT JMP/controlfp, indirect-IAT CALL/cdecl, and stdcall provider cleanup.
- `cargo fmt --manifest-path runtime/Cargo.toml --check` failed. Rustfmt reported 979 diff blocks across four files: `runtime/src/cpu.rs`, `runtime/src/main.rs`, `runtime/src/paging.rs`, and `runtime/src/task.rs`. Do not run `cargo fmt` blindly yet; inspect toolchain/version and formatting policy before applying a broad rewrite.
- Full `cargo test --manifest-path runtime/Cargo.toml` failed: 513 passed, 118 failed, 0 ignored. Failures span CPU tests and include guest-memory write-permission/range errors, segment/stack behavior, fault delivery, task switching, and instruction semantics. This is not isolated to the provider-thunk tests. The log does not establish whether these failures predate the tail-JMP fix; do not attribute them to that fix without a baseline comparison.
- `cargo build --manifest-path runtime/Cargo.toml` passed (dev profile).
- Summary: `TARGET_FAILURES=0`, `BROAD_FAILURES=2`.

The runner had one remaining logging defect: top-level header calls still used the old one-argument `log_line` form after the helper was changed to take explicit destination and line arguments. That created untracked files named `RECOIL VALIDATION RUN` and `DATE: ...`, and omitted those header lines from the master log. Fixed in commit `064c0309caa77179065e661cad06df2a0a490252`; this follow-up has not yet been run locally. Next action: pull the latest branch and rerun the validation script to verify clean log creation, but do not use this rerun as a substitute for investigating the 118 failing tests or formatting policy. Preserve generated evidence; do not delete user files automatically.

Do not run the retail boot probe until the full test suite and formatting policy are understood. No CI was triggered. All commits retain `[skip ci]`.


## Validation rerun — 2026-12-24 17:41 IST

Archive `20261224-174128.tar.gz` confirms the logging helper correction is effective: the current `run.log` contains its header and every validation stage emitted an individual log. The two oddly named untracked files `DATE: 2026-12-24T17:37:13+05:30` and `RECOIL VALIDATION RUN` were already present from the earlier defective run; this rerun did not create new timestamped equivalents. Branch and HEAD match upstream at `9147b1d28e615e03aeba0b515f95b6f7c40e2cbd`; tracked tree is clean.

Results repeat exactly: all four focused provider tests pass; full suite is 513 passed / 118 failed; `cargo fmt --check` fails with 979 rustfmt diff blocks across `runtime/src/cpu.rs` (926), `runtime/src/main.rs` (3), `runtime/src/paging.rs` (35), and `runtime/src/task.rs` (15); `cargo build` passes. Failure output is heterogeneous but dominated by `guest write is not permitted` at test fixture addresses, alongside segmentation, exception-delivery, task-switch and instruction tests. This does not by itself prove a single root cause.

The tail-jump fix commit `3b35f3398692d4fc43b8fcd47068253f6576fea2` has parent `d1f8b1a77ef5852c84d33da612d05f613ee2be4f`. Its production change is limited to indirect IAT tail-jump provider argument-base and stack cleanup, plus one regression test. Run the full suite and fmt check at the parent commit in a detached temporary git worktree to establish a true pre-fix baseline. Do not switch/reset the active branch, do not apply rustfmt broadly, and do not run the boot probe until the baseline comparison is complete.


## Pre-provider-fix baseline comparison — 2026-12-24

User ran the exact parent of the tail-jump provider correction in a detached worktree: `d1f8b1a77ef5852c84d33da612d05f613ee2be4f`. Baseline full test output: 511 passed, 119 failed, 0 ignored (630 tests total). Post-fix validation at `9147b1d28e615e03aeba0b515f95b6f7c40e2cbd`: 513 passed, 118 failed, 0 ignored (631 tests total). Comparing test names, the only failure removed is `cpu::tests::indirect_iat_jump_dispatches_controlfp_and_consumes_return_address`; there are no newly failing test names. The one additional test is the new tail-jump memset regression test, which passes. This strongly indicates the provider correction fixed the pre-existing indirect-IAT JMP failure and introduced no observed test regressions; the other 118 failures predate the correction.

Formatting baseline also fails. Both baseline and post-fix rustfmt logs contain exactly 978 diff blocks across the same four files: `runtime/src/cpu.rs` (926), `runtime/src/main.rs` (3), `runtime/src/paging.rs` (35), and `runtime/src/task.rs` (15). This is pre-existing formatting debt, not introduced by the provider correction. Do not run blanket `cargo fmt` without explicit review because it would rewrite a large amount of source.

Baseline evidence archive: `recoil-baseline-logs.tar.gz`. The baseline worktree was created detached at the parent commit; active branch was not switched. The test exit code was 101 and fmt exit code was 1 as expected for failing checks.

### Interpretation and next investigation

- Provider fix: validated by four focused tests and baseline comparison; one existing failing test is now passing, with zero new failing test names.
- Full suite: 118 failures remain and are confirmed pre-existing at the baseline.
- Formatting: 978 existing rustfmt diff blocks remain; defer broad formatting cleanup.
- Build: post-fix `cargo build` passed.
- Do not rerun the boot probe yet. Next audit should classify the 118 pre-existing failures into root-cause clusters using the full failure output, starting with shared fixture/memory setup errors, then segmentation/exception/task/instruction groups. Establish a small representative test per cluster and inspect production code versus fixture assumptions before changing behavior.


## Guest-memory failure-cluster inspection — 2026-12-24

After the baseline comparison, inspected current `runtime/src/cpu.rs` and confirmed the runtime's `GuestMemory` is a sparse set of separately bounded regions: the initial stack, explicitly mapped privilege-transition stack regions, TEB, CRT data, and heap. It does not currently expose a general low-address guest RAM region. The CPU linear read/write paths first test `GuestMemory::contains`; if false, they fall through to `MappedImage::read_va` / `write_va`, which only accept addresses within the PE image. The CPU test helper `image()` maps only a read-only executable `.text` section at RVA 0x1000 (preferred base 0x00400000), not a writable data or low-memory region.

The baseline log has 36 failures whose panic is explicitly `guest write is not permitted`. They divide into low addresses (e.g. 0x20, 0x120, 0x5000, 0x7000, 0x7004, 0x7efe, 0x3008) and stack-region boundary/out-of-range addresses (most often 0x7ffff000, also 0x7ffff100 and 0x8000dffc). With the common test constructor stack_top=0x7ffff000, GuestMemory maps [0x7ffef000, 0x7ffff000), so a direct access at 0x7ffff000 is one-past the mapped stack. These observations identify two concrete backing/fixture mismatches, not yet proof that all 36 should be fixed by expanding production memory.

Recommended investigation sequence (no implementation change made yet):
1. Separate tests that intentionally exercise real-mode/low linear memory from tests that incorrectly seed memory at the one-past stack pointer. Determine which need a general guest RAM backing region and which need corrected fixture ESP/stack setup.
2. Design bounded, explicit guest RAM mapping with overlap and overflow checks, preserving sparse-region safety. Do not make unmapped addresses silently writable.
3. Add tests for low-memory reads/writes, cross-region accesses, and unmapped rejection before changing CPU instruction paths.
4. Audit stack-boundary tests individually; do not enlarge the stack speculatively, because addresses above the declared stack top should remain invalid unless the test maps a separate stack region.

Baseline comparison is exact: baseline parent `d1f8b1a77ef5852c84d33da612d05f613ee2be4f` had 511 passed / 119 failed; post-provider-fix checkpoint had 513 passed / 118 failed. The only removed failure is `cpu::tests::indirect_iat_jump_dispatches_controlfp_and_consumes_return_address`; no previously passing test became failing. This supports treating all 118 remaining failures as pre-existing at that parent, not as regressions from the tail-JMP fix.


## Guest memory bounded-region implementation — 2026-12-24

The local status report at HEAD `5bdcd63` showed the branch clean against upstream except for generated, untracked artifacts: two oddly named files from the earlier validation-runner bug plus `recoil-boot-logs/` and `recoil-validation-logs/`. These are user evidence and must be preserved; do not delete or clean them as part of source work.

Implemented the first bounded guest-memory cluster in `runtime/src/cpu.rs`:

- Added an explicitly bounded 64 KiB low-memory RAM region at `0x00000000..0x00010000`, readable and writable through the same checked region helpers as the existing guest regions.
- `map_stack_region` now reuses that region when the requested stack range is wholly contained in low RAM; partial overlaps still fail closed.
- Extended the initial stack backing by one 4 KiB page above the supplied `stack_top`. The lower boundary remains unchanged, so this supports fixtures that seed a frame at the initial ESP without relaxing the lower stack guard.
- Added five focused tests: low-memory bounds/read-write, initial stack-top accessibility, preserved lower guard, low-memory stack-region reuse, and partial-overlap rejection.
- Added those five tests to the default focused stage in `recoil-validation.fish`.

Commits:
- `3dbb5cc7e4e2d148785660916d149b1b5dbd8944` — bounded low RAM and initial stack-top backing.
- `69b7027f9364977512b15cbda825208e43b426ea` — include the five memory regressions in the validation runner.

**Validation status:** These changes were authored through the GitHub repository interface and have not been compiled or executed locally. Do not call the memory cluster fixed until the five focused tests and full runtime suite have fresh passing output. No formatting was applied, no generated user logs were deleted, no branch switch/reset/rebase/force push was performed, and no CI was triggered.

Next: pull the commits, run `fish ./recoil-validation.fish`, and inspect all focused-test output first. If compilation fails, fix that before interpreting test failures. If focused tests pass, compare the full suite's remaining failures against the 118-failure pre-fix baseline; do not assume every prior memory-related test is resolved by the bounded region.


## Validation evidence and bounded low-memory follow-up — 2026-12-24 18:01 IST

Archive `20261224-180104.tar.gz` was captured at HEAD `78154b3219f237063f016277edded5e969857aad`, branch `runtime/v0-bootstrap`, tracked tree clean. All nine then-configured focused tests passed (four provider tests and five guest-memory tests). `cargo build` passed. `cargo fmt --check` failed as before. Full test suite improved from the post-provider checkpoint's 513 passed / 118 failed to 526 passed / 110 failed. Compared with the original pre-provider baseline (511 passed / 119 failed), the current run has 15 additional passes and 9 fewer failures. Failure-name comparison indicates 10 old failing tests no longer fail, with one newly failing test; one of the removed failures is the already-validated provider fix. The memory changes therefore resolved nine previously failing tests but introduced one regression.

The new regression is `cpu::tests::privilege_transition_16_bit_interrupt_frame_wraps_tss_stack_and_writes_frame`. It maps `0x1000 + 0x17000`, which partially extended beyond the original 64 KiB low-memory region and was rejected by the new overlap guard. Existing fixture `0x9000 + 0x10000` also requires low-memory coverage through `0x19000`. Corrected the bounded low-memory capacity to 128 KiB (`0x00000000..0x0001ffff`), moved the partial-overlap rejection test to `0x1f000 + 0x2000`, and added a regression for the `0x1000 + 0x17000` fixture. This preserves a hard upper bound and still rejects mappings that cross it.

Follow-up commits:
- `21066fcf4952b6efd2bea4b53ad9fb564e2b90ff` — extend bounded low memory to cover existing task/stack fixtures and add the large-fixture regression.
- `9a8a145aeb362489f8c6d45ac2b77b2c8ae35903` — include the new regression in the validation runner.

**Follow-up code is not yet compiled or tested.** Pull latest branch and rerun the validation script. Confirm the new tenth focused test passes, the previously failing 16-bit task/interrupt test is fixed, and the full failure count falls from 110 without new failures. Build and formatting status must be read from fresh output. Do not run the boot probe yet. The generated log artifacts and baseline worktree remain user evidence and must not be deleted.


## Validation follow-up — 2026-12-24 18:11 (+05:30)

Fresh validation archive: `20261224-181102.tar.gz`, captured on branch `runtime/v0-bootstrap` at HEAD `9c9a13318e3c132d1b112f7807514809133686f9`. The tracked worktree is clean and the branch is synced with `origin/runtime/v0-bootstrap`; preserve the listed untracked validation/boot logs and marker files.

Results:
- All 10 focused tests passed, including `large_low_stack_fixture_fits_bounded_low_memory`.
- The prior regression `privilege_transition_16_bit_interrupt_frame_wraps_tss_stack_and_writes_frame` now passes in the full suite.
- Full runtime suite: **529 passed, 108 failed** (previous run: 526 passed, 110 failed). This is a net improvement of 3 passes and 2 fewer failures; the broad suite is still not green.
- `cargo build`: passed (45 warnings; warnings include existing unreachable-pattern and unused-code warnings).
- `cargo fmt --check`: failed. Formatting debt remains substantial in `runtime/src/cpu.rs`; do not run whole-file formatting blindly because it may create large unrelated churn.
- No CI was triggered.

Next:
1. Keep the low-memory correction; do not reduce the 128 KiB bound or remove its regression tests.
2. Audit the remaining 108 failures by grouping shared causes and comparing against the previous baseline before changing CPU semantics. Prioritize a small coherent cluster, not scattered one-off expectation changes.
3. Resolve formatting debt separately and narrowly, with a diff review.
4. Do not run the retail boot probe yet; the full suite still has 108 failures. Preserve all untracked user logs.
5. Keep commits on `runtime/v0-bootstrap`, never touch `main`, and end every commit message with `[skip ci]`.



## CPU failure audit — 2026-12-24 follow-up

Reviewed the 18:11 validation failure bodies and the current `runtime/src/cpu.rs` implementation. This is a source audit, not a new test run.

### Segment-access cluster: do not change CPU semantics yet

The current source already routes decoded memory operands through:
- `checked_effective_address()`, which selects the explicit segment override or the ModR/M default SS/DS segment;
- `check_segment_access()`, which calls `SegmentCache::check_guest()` and raises typed guest faults;
- `read_rm32/read_rm8/write_rm32/write_rm8`, which use the checked linear address;
- `check_stack_access()`, which is used by push/pop helpers.

The 16-bit ModR/M decoder also sets `default_ss` for BP-based forms. Therefore the failures in `ebp_based_modrm_defaults_to_ss_segment`, `address_size_override_decodes_16_bit_bx_si_and_bp_forms`, `segment_override_selects_es_cache_for_modrm_access`, `modrm_memory_reads_and_writes_use_segment_cache_limits`, and `push_and_pop16_obey_ss_segment_limit` are not enough to establish a missing segment-check implementation. Their assertions look for the old literal text `segment limit violation`, while the current typed-fault path reports `protected-mode segment access fault: GeneralProtection(0)` or `StackSegment(0)`. Verify the pending fault and state atomicity before updating these tests; do not weaken or bypass the typed fault path merely to restore old error strings.

The test `unsupported_segment_override_is_not_silently_ignored` is also stale against the current implementation: ES override is explicitly supported by `checked_effective_address()`. Replace the obsolete expectation with a positive ES-override selection test that constrains ES and DS differently, and assert the selected segment's typed fault/result.

### Wider failure patterns observed

- Multiple tests expect a direct error or unchanged EIP but the current `step()` wrapper attempts architectural exception delivery. Tests that intend to inspect the first fault should use the unchecked single-step boundary and assert `pending_guest_fault`; tests of delivery should configure the relevant IDT/GDT gates and assert the delivered state.
- Several page-fault tests differ on error-code bits (e.g. actual `PageFault(2)` vs expected `PageFault(0)`). Audit access type, user/supervisor state, and present/write bits from the fixture before changing expected values.
- Several control-flow assertions compare EIP against a small raw offset while the current code-segment base is nonzero; inspect the intended CS-relative IP semantics before changing either implementation or expectation.
- Task-switch, descriptor, interrupt/IRET, VM86, and x87 failures remain separate clusters. Do not fold them into the segment-access patch.

### Next bounded implementation/test batch

1. Re-run only the segment-access tests after updating their assertions to the typed-fault contract; assert the exact `GuestFault`, EIP/ESP/register preservation, and correct SS/DS/override selection.
2. Replace the obsolete unsupported-ES-override test with a positive ES override test.
3. Run the focused segment tests and then the full suite; compare failure names against the 18:11 baseline (529 passed / 108 failed).
4. Only after this cluster is clean, choose one independent failure family (prefer page-fault error-code semantics or control-flow EIP expectations) and audit it separately.
5. Keep the full boot probe blocked until the broad suite shows no newly introduced regressions.

No runtime source or test code was changed in this audit because the local execution environment for this turn did not include a checked-out repository to compile and run. This is intentional: do not commit speculative CPU changes without fresh targeted-test evidence. The 18:11 archive's untracked user evidence remains preserved.

## Segment-access failure audit checkpoint (2026-12-24)

- Repository: `runtime/v0-bootstrap` at `98927012efb6a0ecde302d6a7b6c6ebe0a961aa9`, synced with `origin/runtime/v0-bootstrap` (0 ahead/0 behind). All pre-existing untracked evidence files/directories were preserved.
- Deliverable: `docs/SEGMENT_ACCESS_AUDIT.md` records the source-and-log audit of the segment-access failures from `recoil-validation-logs/20261224-181102/full-test.log` (529 passed / 108 failed).
- Confirmed: `SegmentCache::check_guest` returns typed faults (`GeneralProtection(0)` or `StackSegment(0)` for limit faults), `check_segment_access` formats `protected-mode segment access fault: {fault:?}`, and `step_inner`/`step()` consumes `pending_guest_fault` and escalates through the default zero-limit IDT to a triple-fault error. Tests asserting the old literal `segment limit violation` or inspecting a first fault after `step()` are stale (classes A/D), not evidence of missing segment checks.
- Confirmed: ES overrides are implemented in `checked_effective_address`; `unsupported_segment_override_is_not_silently_ignored` is obsolete (class B). No primary test establishes a CPU bug; no class C production defect was found in this cluster.
- Setup defects identified: `ret_imm16_validates_return_ip_before_applying_immediate_stack_adjustment` sets `eip = 0` and executes zeroed low memory instead of the mapped RET; `ret16_target_uses_cs_cache_limit_and_base` faults instruction fetch against the 0x100 CS limit before executing RET; `push_and_pop16_obey_ss_segment_limit` has a masked second `pop16` assertion at `esp = 0x80` that is inside the 0x100 limit and readable in low memory.
- Scope guard: the adjacent far-return/IRET `pending_guest_fault == None` failures and descriptor/page-fault clusters are recorded separately and excluded from this correction batch.
- No production code, test code, or formatting was changed. No Cargo test/build/fmt or boot probe was run for this audit; conclusions are source-and-log-based, with exact primary-test error strings marked source-derived pending the focused rerun.
- Pending approval: implement only test-only corrections per `docs/SEGMENT_ACCESS_AUDIT.md`, then run the focused segment tests with `cargo test --manifest-path runtime/Cargo.toml --lib "cpu::tests::<name>" -- --exact` before any full-suite or boot work. This documentation checkpoint adds `docs/SEGMENT_ACCESS_AUDIT.md` and this section only.

## Targeted ES segment-override validation — 2026-12-24

Fresh local output was supplied for the exact test command:

```fish
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::es_segment_override_is_supported_and_uses_es_cache" -- --exact
```

Result: **1 passed, 0 failed, 636 filtered out**. Cargo compiled the binary test target and ran the named test successfully. This confirms the positive ES-override regression test distinguishes ES from DS and passes on the user's local checkout. Compilation emitted 45 warnings, including existing unreachable-pattern, unused-code/variable, and unused-Result warnings; no warning was addressed in this narrow test step. This is a single targeted test result only—not evidence that the full suite, formatting check, release build, or retail boot probe passes.

Next bounded test: correct and validate `segment_override_selects_es_cache_for_modrm_access` against the typed guest-fault contract using `step_inner_unchecked`, asserting the exact fault and relevant state preservation. Keep production CPU code untouched unless a focused test demonstrates a real implementation defect. Do not run the full suite or boot probe as part of this step.


## Typed ES segment-override fault test — 2026-12-24

Fresh local output confirms the focused command passed:

```fish
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::segment_override_selects_es_cache_for_modrm_access" -- --exact
```

Result: **1 passed, 0 failed, 636 filtered out**. The test now uses `step_inner_unchecked` and confirms the ES limit violation yields `GuestFault::GeneralProtection(0)`, preserves EIP/EAX, and leaves the deliberately different ES/DS limits unchanged. Together with `es_segment_override_is_supported_and_uses_es_cache`, both positive ES selection and the ES-limit fault path have fresh passing evidence. Compilation again emitted 45 warnings; this targeted result does not validate the full suite, formatting, release build, or boot probe.

Next bounded test: update `ebp_based_modrm_defaults_to_ss_segment` to assert the typed `GuestFault::StackSegment(0)` through `step_inner_unchecked`, preserving EIP/EAX. Keep this test-only unless evidence identifies a production defect.


## Typed EBP-default SS segment-fault validation — 2026-12-24

Fresh local output was supplied for:

```fish
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::ebp_based_modrm_defaults_to_ss_segment" -- --exact
```

The user first fast-forwarded from `5df0f85` to `9986aa3`, receiving the test-only assertion update and the preceding handoff documentation. The focused test then compiled and passed: **1 passed, 0 failed, 636 filtered out**. It uses `step_inner_unchecked` and confirms that EBP-based ModR/M addressing defaults to SS, a limit violation raises exactly `GuestFault::StackSegment(0)`, and EIP, EAX, EBP, SS limit, and DS limit remain unchanged. Compilation emitted 45 warnings, including existing unreachable-pattern, unused-code/variable, and unused-Result warnings.

This is fresh evidence for one focused test only. It does not establish that the full suite, formatting check, release build, or retail boot probe passes. No production code was changed in this step.

Next bounded test: inspect and correct only the BP-based 16-bit addressing case in `address_size_override_decodes_16_bit_bx_si_and_bp_forms`. Keep the BX+SI and other addressing cases intact; use `step_inner_unchecked` for the BP case if the test is intended to inspect the first guest fault, and assert the exact `GuestFault::StackSegment(0)` plus relevant register/EIP preservation. First inspect the fixture and test structure before editing. Keep this test-only unless fresh evidence demonstrates a production defect. Do not run the full suite or boot probe as part of this next step.


## 16-bit BP-default SS test correction — 2026-12-24

The BP-based arm of `address_size_override_decodes_16_bit_bx_si_and_bp_forms` was inspected and updated in test code only. The BX+SI arm remains unchanged. The BP arm now calls `step_inner_unchecked` and asserts the typed `GuestFault::StackSegment(0)`, the protected-mode segment-fault error, preservation of EIP/EAX/EBP/ESP, and unchanged SS/DS limits. Commit: `e4eeb9693c8af8aca8de672a645b5b3cc9d3547d` (`test: assert 16-bit BP default SS fault [skip ci]`).

**Validation pending:** the user has not yet supplied a run for this updated test. Pull the commit and run only:

```fish
git pull --ff-only origin runtime/v0-bootstrap
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::address_size_override_decodes_16_bit_bx_si_and_bp_forms" -- --exact
```

Do not describe this test as passing until fresh output confirms it. This test is expected to cover both the unchanged BX+SI success case and the corrected BP-to-SS typed-fault case. No production CPU code changed. Do not run the full suite or boot probe as part of this bounded check.


## 16-bit address-size BP/SS validation — 2026-12-24

Fresh local output was supplied for:

```fish
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::address_size_override_decodes_16_bit_bx_si_and_bp_forms" -- --exact
```

The user fast-forwarded from `9986aa3` to `5baee83`, receiving the BP test correction and handoff update. The focused test passed: **1 passed, 0 failed, 636 filtered out**. This single test exercises the unchanged 16-bit BX+SI success case and the BP-based case, which now verifies default-SS selection through an exact `GuestFault::StackSegment(0)` assertion. The BP case also checks EIP/EAX/EBP/ESP preservation and unchanged SS/DS limits. Compilation emitted 45 warnings; no warning cleanup was included.

This result is limited to the named test. It does not establish that the full suite, formatting check, release build, or retail boot probe passes. No production code changed.

Next bounded action: inspect `modrm_memory_reads_and_writes_use_segment_cache_limits` and its fixture before editing. Determine whether it mixes multiple independent read/write cases and whether any assertions still use the stale string-only or `step()` fault contract. Split or adjust only the stale case(s), retaining valid success coverage; use `step_inner_unchecked` and exact typed guest-fault/state-preservation assertions where appropriate. Do not assume it is stale until the source is inspected. Keep changes test-only unless fresh evidence proves a production defect. Do not run the full suite or boot probe in this step.


## ModR/M read/write segment-limit test correction — 2026-12-24

Source inspection found that `modrm_memory_reads_and_writes_use_segment_cache_limits` did not actually exercise its write instruction: the first read fault stopped execution. The test was corrected in test code only in commit `25aa13b5a35957faa62cb8cffb17b696dc429471` (`test: isolate ModRM read and write segment faults [skip ci]`).

The test now creates independent read and write fixtures. Each uses an out-of-limit DS-based [EAX] access and `step_inner_unchecked`, asserting the exact `GuestFault::GeneralProtection(0)`, the protected-mode segment-fault error, and preservation of EIP and relevant registers. The write case is no longer masked by the earlier read fault.

**Validation pending.** Pull and run only:

```fish
git pull --ff-only origin runtime/v0-bootstrap
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::modrm_memory_reads_and_writes_use_segment_cache_limits" -- --exact
```

Do not call this corrected test passing until fresh output confirms both cases. No production code changed; do not run the full suite or boot probe in this step.


## ModR/M read/write segment-limit validation — 2026-12-24

Fresh local output was supplied for the focused command:

```fish
git pull --ff-only origin runtime/v0-bootstrap
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::modrm_memory_reads_and_writes_use_segment_cache_limits" -- --exact
```

The pull reported `Already up to date` at branch HEAD `9b6d05be6d51df09983d66fb36641ae23106d873`. The focused test passed: **1 passed, 0 failed, 636 filtered out**. Compilation completed successfully and emitted **45 warnings**. The corrected test independently exercises the DS-based ModR/M read and write fault paths; each asserts the typed `GuestFault::GeneralProtection(0)` and preserves EIP and the relevant registers. This is test-only validation, not evidence that the full runtime suite or retail boot probe passes. No production code changed in this correction.

Next bounded task: inspect `push_and_pop16_obey_ss_segment_limit` and the `push16`/`pop16` fault paths. Its current test uses the stale `"segment limit violation"` message and checks the second pop only with `is_err()`; moreover, the configured SS limit is `0x100` while ESP is set to `0x80`, so the pop may not actually cross the limit. Verify the exact stack address/range semantics before changing the fixture. If stale, isolate push and pop cases with fresh CPU state, use `step_inner_unchecked` or the direct typed-fault path as appropriate, and assert the exact `GuestFault::StackSegment(0)` plus state preservation. Keep this test-only unless fresh evidence demonstrates a production defect. Do not run the full suite or boot probe.


## 16-bit PUSH/POP SS-limit test correction — 2026-12-24

Source inspection confirmed the old test had a false-positive POP check: with SS limit `0x100`, ESP `0x80` was in range. The test also asserted the stale string-only fault message. The test has now been corrected in test code only.

The PUSH and POP cases use separate CPU fixtures. PUSH starts from ESP `0x7fff_f000`, so its decremented two-byte range is beyond the SS limit. POP starts at ESP `0x100`, making its two-byte range `0x100..=0x101`, which crosses the inclusive limit. Both assert the protected-mode segment-fault message, exact `GuestFault::StackSegment(0)`, and unchanged ESP/EIP; POP also checks EAX preservation. No production code changed.

**Validation pending.** Pull and run only:

```fish
git pull --ff-only origin runtime/v0-bootstrap
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::push_and_pop16_obey_ss_segment_limit" -- --exact
```

Do not describe the test as passing until fresh local output confirms it. The full suite, formatting check, and retail boot probe remain out of scope.


## 16-bit PUSH/POP SS-limit validation — 2026-12-24

Fresh local output was supplied after the user fast-forwarded to `c6d2035`. Exact command:

```fish
git pull --ff-only origin runtime/v0-bootstrap
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::push_and_pop16_obey_ss_segment_limit" -- --exact
```

Result: **1 passed, 0 failed, 636 filtered out**. Compilation completed successfully and emitted **45 warnings**. The corrected test independently checks PUSH and POP against the inclusive SS limit, asserts the exact `GuestFault::StackSegment(0)`, and verifies the relevant state remains unchanged. The output includes one `unused_mut` warning at the test fixture declaration (`let mut mapped`); it is harmless and can be cleaned up in a later narrow change, but no warning-only commit is required.

This validates only the named test. It does not establish that the full suite, formatting check, release build, or retail boot probe passes. No production code changed in this test correction.

Next bounded task: inspect `ret_imm16_validates_return_ip_before_applying_immediate_stack_adjustment` and its RET-immediate fixture. The prior source audit found that the test sets EIP to zero and executes zeroed low memory instead of a mapped RET instruction. Verify the exact decoder/RET semantics and fixture before editing; correct only this test if the fixture is demonstrably stale, then validate it with one exact focused test. Keep the unrelated `ret16_target_uses_cs_cache_limit_and_base`, far-return/IRET, descriptor, page-fault, task-switch, VM86, and x87 clusters separate. Do not run the full suite or retail boot probe as part of this bounded step.


## RET imm16 return-target test fixture correction — 2026-12-24

Source inspection confirmed that `ret_imm16_validates_return_ip_before_applying_immediate_stack_adjustment` was not executing its mapped RET instruction: it set EIP to zero while CS.base remained zero, so instruction fetch read low guest memory. The test now sets CS.base to `0x00401000`, allowing EIP=0 to fetch the mapped `66 C2 04 00` instruction while a popped return IP of `0x0200` remains beyond the inclusive CS limit `0x100`. It also uses `step_inner_unchecked` to inspect the first typed fault rather than allowing default exception delivery to obscure it.

The corrected assertions require the protected-mode segment-access fault, exact `GuestFault::GeneralProtection(0)`, ESP advanced by the two-byte RET pop but not by the immediate adjustment, and unchanged EIP. This is a test-only fixture/contract correction; production RET semantics are unchanged.

**Validation pending.** After pulling, run only:

```fish
git pull --ff-only origin runtime/v0-bootstrap
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::ret_imm16_validates_return_ip_before_applying_immediate_stack_adjustment" -- --exact
```

Do not report it passing until fresh local output confirms it. Keep `ret16_target_uses_cs_cache_limit_and_base` and the far-return/IRET cluster separate. Do not run the full suite or retail boot probe as part of this bounded step.


## RET imm16 test validation and warning follow-up — 2026-12-24

Fresh local output was supplied for the exact RET imm16 regression command. Result: **1 passed, 0 failed, 636 filtered out**. The corrected fixture successfully executes the mapped 16-bit RET-immediate instruction and verifies the typed `GeneralProtection(0)` fault while preserving the intended return-stack semantics.

The same compile output reported **45 warnings**. One warning was introduced by the preceding PUSH/POP test correction: `unused_mut` on the shared immutable image fixture declaration (`let mut mapped`, then-current line 14887). This has now been removed without changing test behavior. **The warning cleanup is not yet locally revalidated**; the remaining compiler warnings are pre-existing and should be audited in coherent groups rather than suppressed globally.

Next action: pull and rerun the two focused tests below to validate the one-warning cleanup and the RET regression together:

```fish
git pull --ff-only origin runtime/v0-bootstrap
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::push_and_pop16_obey_ss_segment_limit" -- --exact
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::ret_imm16_validates_return_ip_before_applying_immediate_stack_adjustment" -- --exact
```

After that, continue warning cleanup by inspecting each warning's source and intent. Do not add crate-wide `allow(warnings)`, blanket suppressions, or run `cargo fix` across the runtime. Prioritize correctness-sensitive warnings (ignored `Result` values and unreachable opcode arms) separately from straightforward unused mutability/variables. Full-suite, fmt, and boot-probe status remain unchanged and are not validated by these focused tests.


## Focused test validation and ignored-Result warning cleanup — 2026-12-24

Fresh user-provided output after pulling commit `604992e` confirms both exact focused tests pass:

- `cpu::tests::push_and_pop16_obey_ss_segment_limit`: **1 passed, 0 failed, 636 filtered out**.
- `cpu::tests::ret_imm16_validates_return_ip_before_applying_immediate_stack_adjustment`: **1 passed, 0 failed, 636 filtered out**.

The test build warning count decreased from **45 to 44**; the PUSH/POP fixture's `unused_mut` warning is gone. The output still reports 12 ignored `Result` warnings from test-only `GuestMemory::write_slice` setup calls. Source inspection confirmed these writes are fixture setup expected to succeed, so each is now explicitly unwrapped rather than discarded. This is limited to test setup and makes fixture construction fail loudly if memory setup is invalid.

**Validation pending for the 12 `.unwrap()` changes.** After pulling the next commit, run the two exact tests above. Do not infer a new warning count until the compiler output confirms it. Other warning classes (unreachable patterns, dead code, unused values) remain separate audit tasks; do not suppress them globally or delete opcode arms without checking dispatch semantics.

The full runtime suite, formatting check, release build, and retail boot probe remain unvalidated by these two focused runs. No gameplay milestone is implied.


## Exception-frame assertions and final ignored-Result cleanup — 2026-12-24

Source inspection of `Cpu::deliver_software_interrupt_inner` confirmed the 32-bit same-privilege frame is serialized as saved EIP, CS, then EFLAGS, with an exception error code prepended when present. Because the stack grows downward, the saved EIP is at `old_esp - 12`; for `#GP`, the error code is at `old_esp - 16`. The earlier UD2, privileged MOV CR, and x87 #NM tests incorrectly read `old_esp - 4` as EIP (and the MOV CR test read the error code at the EFLAGS slot). Their reported value `2` was the expected reserved EFLAGS bit, not a failed exception delivery.

The test-only correction updates those frame offsets and explicitly unwraps the final ignored `GuestMemory::write_slice` result in the VERR read-only descriptor fixture at `runtime/src/cpu.rs`. No production CPU behavior is changed.

Fresh user-provided focused-test output for the previous checkpoint reports:

- LAR/LSL: **3 passed**.
- VERR/VERW: **2 passed**.
- LGDT/LIDT: **6 passed**.
- INT3 delivery + IRET: **1 passed**.
- Exception-gate error-code frame: **1 passed**.
- UD2, privileged MOV CR, and x87 #NM: each reached the expected handler/stack setup assertions but failed on the incorrect saved-frame offsets described above. These assertions are corrected in the current source change; **the three tests still require a fresh local rerun**.

The previous compile output showed one remaining ignored-Result warning at the VERR fixture write; this change handles it. Other warning classes remain under audit. No fresh compile, targeted test, full-suite run, formatting check, release build, or boot probe is claimed for this commit. The full suite and retail boot probe remain blocked pending evidence from the focused rerun and broader validation.


## Exception-frame regression validation — 2026-12-24

Fresh user-provided local output after fast-forwarding from `99a5de9` to `18d7ff1` confirms all four exact focused tests pass:

- `cpu::tests::ud2_enters_invalid_opcode_handler_with_restart_eip`: **1 passed, 0 failed**.
- `cpu::tests::privileged_mov_cr_at_cpl3_enters_general_protection_handler`: **1 passed, 0 failed**.
- `cpu::tests::x87_nm_fault_enters_idt_handler_and_preserves_restart_eip`: **1 passed, 0 failed**.
- `cpu::tests::verr_verw_clear_zf_for_inaccessible_and_read_only_selectors`: **1 passed, 0 failed**.

The three exception-handler tests now validate the correct 32-bit interrupt-frame offsets: saved EIP at `old_esp - 12`, and the `#GP(0)` error code at `old_esp - 16`. The final ignored `GuestMemory::write_slice` result was also corrected; no ignored-Result warning appears in the supplied compile output. The compiler reports **32 warnings** for the test binary, down from 44 in the preceding checkpoint. Remaining warnings include unused variables/mutability, overwritten prefix state, unreachable opcode/dispatch patterns, and dead code. The 32 count is the compiler's reported aggregate for this test build; do not treat it as 32 distinct source defects without auditing warning locations and duplication.

This evidence covers only the four named focused tests. The full runtime suite, formatting check, release build, and retail boot probe remain unvalidated at this checkpoint. No gameplay milestone is implied.


## Narrow unused-state warning cleanup — 2026-12-24

Source inspection confirmed the following warning-only cleanups are behavior-preserving:

- Removed the unused `mapped` argument from `stage_current_task_state` and updated its two production call sites plus the focused test call. The function stages architectural register/TSS state only and did not access the mapped image.
- Removed unnecessary `mut` from the three outer-stack descriptor bindings in far RET and 16-/32-bit IRET. Each descriptor is moved into the staged outer-stack tuple and mutability is introduced only at the later binding where the accessed bit is written.
- Removed the unused `last_prefix` variable and its assignments. Effective segment, operand-size, address-size, REP and LOCK prefix state is tracked by the dedicated variables; no code read `last_prefix`.
- Removed the unused local `flags` in the rotate test; the test directly checks the computed changed-flag mask and did not consume this local.

This is a source-level cleanup only. No test, build, formatting check, or boot probe has yet been run for this change. The remaining unreachable-pattern warnings and the separate dispatch warning are deliberately untouched pending semantic audit.


## CPU test-group validation and follow-up warning audit — 2026-12-24

User-run command after pulling commit `24b2dfa`:

`cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::"`

Result: 386 passed, 98 failed, 153 filtered out (484 CPU tests selected). Compilation succeeded and reported 23 warnings. The 98 failures span multiple existing CPU areas (including task switching, paging, segment validation, instruction decoding, and interrupt delivery); this run alone does not establish that the warning-only cleanup caused them. Preserve the full failure output as the current diagnostic evidence. No full-suite, release-build, formatting, or boot-probe result is claimed.

The follow-up warning audit found additional safe cleanup candidates: an unused `mapped` parameter on `prepare_task_switch`, an unnecessary mutable test fixture, an unused `preserved` test local, and an overwritten initial `strcmp` result. The duplicate later PUSHA/POPA opcode arms are unreachable; the earlier arms are retained because they skip the saved SP/ESP slot without reading it, matching POPA semantics. The overlapping DirectDraw dispatch arm for method 13 is not removed: it needs semantic review rather than warning-driven deletion.


Source-diff assessment for `6e00b0f`: the `prepare_task_switch` edit removes an unused parameter, the removed PUSHA/POPA arms were shadowed by earlier matching arms (the retained handlers still implement the architectural operations), and the `strcmp` rewrite preserves the same byte-comparison result. These edits appear behavior-preserving by inspection, but the 98 failures cannot be classified as pre-existing without running the same CPU test filter against parent `24b2dfa`. Do not start mass test-by-test fixes until that baseline comparison is available.


## Parent CPU-test baseline comparison — 2026-12-24

The user ran the identical `cargo test --manifest-path /tmp/recoil-baseline-24b2dfa/runtime/Cargo.toml --bin recoil-runtime "cpu::tests::"` command in a detached worktree at parent `24b2dfa12f68f98184aecc8e75720a553d5f8464`. Result: 386 passed, 98 failed, 0 ignored, 153 filtered (484 executed). The current branch at `6e00b0f` had the same aggregate result: 386 passed, 98 failed. Parent emitted 24 compiler warnings; current emitted 23. This establishes no aggregate increase in CPU-test failures from the intervening changes, but does not prove the exact failing test identities are identical; compare failure-name lists before claiming full equivalence. The parent failure output shows broad pre-existing failures across execution, segmentation, paging, interrupt delivery, task switching, VM86 and x87. Do not mass-fix or attribute these to `6e00b0f` without a test-by-test diff.


## Exact CPU-test failure-set comparison — 2026-12-24

Compared the complete failure-name lists from the user-provided current-branch run at `6e00b0f` (`Pasted text(20261224-144735).txt`) and detached parent run at `24b2dfa` (`Pasted text(20261224-145913).txt`). Both lists contain exactly 98 failing test names. Set comparison: 0 failures unique to current; 0 failures unique to parent. Therefore the exact failing test set is identical, not merely the aggregate count. Both runs also report 386 passed / 98 failed / 153 filtered; warning count is 23 current versus 24 parent. The warning reduction is consistent with the unused-variable cleanup. No CPU test regression was introduced by the changes between `24b2dfa` and `6e00b0f` according to this matched test run. The 98 failures are baseline failures already present at `24b2dfa`; retain the detailed logs as evidence and resume triage by root-cause cluster rather than treating them as a regression.


## CPU EIP assertion cluster — 2026-12-24

Root cause isolated: five CPU regression tests compared protected-mode `Cpu.state.eip` against small image-relative offsets even though `Cpu::new` initializes EIP to the mapped entrypoint virtual address and protected-mode EIP remains in that address domain. Actual values in the failure logs were exactly `mapped.entrypoint_va + expected_offset` (for example `0x0040101b` versus `27`). Corrected the BOUND, BTS/BT, and FE/FF INC/DEC test assertions to use `mapped.entrypoint_va + offset`. The BOUND test now also positions its second instruction using `mapped.entrypoint_va + 6`, and expects #BR to preserve that instruction-start EIP. No CPU execution implementation was changed.

Validation is pending. After pulling, run the five targeted tests:

- `cpu::tests::bound_checks_signed_16_and_32_bit_ranges_and_raises_br`
- `cpu::tests::bit_test_memory_register_index_adjusts_word_address`
- `cpu::tests::bit_test_immediate_group_supports_16_bit_operands`
- `cpu::tests::enter_leave_support_16_and_32_bit_frames_and_nesting`
- `cpu::tests::fe_ff_inc_dec_preserve_carry_for_register_and_memory_operands`

The last two are included as neighboring members of the same stale-offset assertion cluster. Do not proceed to another failure cluster until this batch is validated.


## EIP-offset batch follow-up — 2026-12-24

The five-test validation returned 3 passes and 2 failures. The two failures were test-fixture/assertion defects, not evidence of an execution-core defect:

- `bound_checks_signed_16_and_32_bit_ranges_and_raises_br`: the second instruction is `BOUND CX, [0x7010]`, but the fixture changed EAX to 11. CX remained zero and was correctly within [-5, 5]. The fixture now sets CX to 6 before the failing 16-bit BOUND, and its #BR restart-EIP assertion uses `mapped.entrypoint_va + 6`.
- `enter_leave_support_16_and_32_bit_frames_and_nesting`: the final assertion still expected image-relative EIP 12; corrected to `mapped.entrypoint_va + 12`.

The other three tests passed: `bit_test_memory_register_index_adjusts_word_address`, `bit_test_immediate_group_supports_16_bit_operands`, and `fe_ff_inc_dec_preserve_carry_for_register_and_memory_operands`. Validation of the two corrected tests is pending. Do not move to another failure cluster until they pass.


## DeepSeek validation archive audit and BOUND coverage refinement — 2026-12-24

The uploaded archive `20261224-181102.tar.gz` was audited. It records local HEAD `9c9a13318e3c132d1b112f7807514809133686f9`, which is an ancestor of the current branch checkpoint `7dd3599`; it is historical validation evidence, not validation of the later 37-commit descendant. The current branch is now `07cdcc576559d76ef9b7015de7214e5717b37d93` (a log-upload commit atop `7dd3599`). No uploaded log files were modified or deleted.

At archived HEAD `9c9a133`: all 10 configured targeted tests passed; `cargo build` passed; `cargo fmt --check` failed; full runtime tests reported 529 passed / 108 failed / 0 ignored. These results must not be attributed to current HEAD because subsequent source/test changes are not covered. The archive's working tree contained untracked log directories and marker files; tracked source tree was clean. The source history from `9c9a133` to `7dd3599` is a fast-forward with 37 commits, confirmed by GitHub compare; current branch did not diverge from that archive checkpoint.

Static review of the pending BOUND/ENTER batch found the ENTER/LEAVE EIP assertion now uses `mapped.entrypoint_va + 12`. The BOUND test had accidentally duplicated the 16-bit CX out-of-range check after the first correction. Refined it to cover both intended operand widths: after the in-range 32-bit lower-bound case, EAX=11 re-executes the 32-bit BOUND at the entrypoint and expects #BR with restart EIP unchanged; then CX=6 executes the 16-bit BOUND at entrypoint+6 and expects #BR with that restart EIP unchanged. This is a test-only coverage correction; production BOUND implementation is unchanged.

Validation of the revised BOUND test and the prior ENTER/LEAVE correction is pending. Run both exact tests after pulling the latest branch. Do not infer pass status from the older archive.


## BOUND/ENTER validation command correction — 2026-12-24

User-provided output after pulling `2072ba7` shows that both commands compiled the test binary but executed **zero tests**: `running 0 tests`, `0 passed; 0 failed; 637 filtered out`. The shortened filter names combined with `-- --exact` did not match the fully qualified Rust test names. These runs are not validation and must not be recorded as passes.

The compile output reports 23 warnings. It identifies five unnecessary `mut` bindings in CPU tests, one unreachable `0xfe | 0xff` fallback, five duplicate CPU dispatch addresses, and one unreachable dispatch arm, alongside dead-code warnings. Do not apply blanket suppressions or delete overlapping dispatch entries until their ordering/intent is audited.

Correct exact commands (full module-qualified names):

```fish
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::bound_checks_signed_16_and_32_bit_ranges_and_raises_br" -- --exact
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::enter_leave_support_16_and_32_bit_frames_and_nesting" -- --exact
```

Next action: run these exact commands. Only after they report one test executed each should the BOUND/ENTER batch be marked validated. Then proceed to the separate far-return/IRET descriptor-fault audit. The 23-warning count is compile evidence from this invocation, not a claim that the entire warning inventory has 23 distinct defects.


## BOUND fault-observation correction — 2026-12-24

The latest focused run executed both tests correctly: ENTER/LEAVE passed (1/1); BOUND failed because the test called `Cpu::step` and then expected `pending_guest_fault == Some(BoundRange)`. `Cpu::step` routes pending guest faults through exception delivery and consumes the pending fault; with no IDT/handler configured in this unit fixture, the post-delivery state cannot be inspected as the original #BR. This is a test observation-layer mismatch, not evidence that BOUND range comparison failed.

Changed the two faulting BOUND test executions to call the existing private `step_inner_unchecked(&mut mapped, None)` helper. This observes the raw instruction fault before `step`'s architectural exception-delivery layer consumes it, consistent with the test's explicit inspection of `pending_guest_fault`. The initial in-range BOUND still uses normal `step`. No production CPU behavior changed.

Validation after this change is pending. Re-run the exact BOUND and ENTER/LEAVE tests; expect one test executed by each command. ENTER/LEAVE passed in the preceding user run; BOUND did not.


## BOUND/ENTER validation and IRET/RETF fault-observation audit — 2026-12-24

User validation after `5fd9fa3`: `bound_checks_signed_16_and_32_bit_ranges_and_raises_br` passed 1/1; `enter_leave_support_16_and_32_bit_frames_and_nesting` passed 1/1. Both exact filters executed one test. Test build reported 23 warnings; no full-suite result was produced.

Next shared test issue found by source audit: a set of IRET/RETF descriptor-fault tests called `Cpu::step` and then asserted that `pending_guest_fault` still held the original instruction fault. The `step` wrapper deliberately takes that pending fault and attempts architectural exception delivery, so the original pending value is consumed. Tests specifically inspecting raw fault classification and pre-commit context must call `step_inner_unchecked(mapped, None)`, matching the existing convention used by other typed-fault unit tests.

Updated the IRET/RETF descriptor-fault tests in the 15468–16008 source range and `iret16_nonpresent_outer_stack_fault_preserves_current_context` to observe the raw instruction result before delivery. This changes test invocation only; no production code or expected architectural fault was changed. Validation is pending. Run each affected test by full module-qualified exact filter or run the whole IRET/RETF test-name group; confirm nonzero executed tests and exact results before marking this audit batch complete.

Do not infer that this test-only correction resolves unrelated IRET implementation issues. Continue to keep Intel-manual acceptance questions separate, especially outer SS #NP/#SS fault mapping, descriptor accessed-bit write-fault ordering, and stack-frame preflight/atomicity.


Follow-up audit correction: two boundary tests were outside the first source-range edit and are now included: `iret_outer_ss_dpl_fault_precedes_not_present_for_16_and_32_bit_frames` and `iret16_nonpresent_outer_stack_fault_preserves_current_context`. Both also inspect `pending_guest_fault`, so they now use `step_inner_unchecked` for the same reason. The complete affected set is 16 IRET/RETF descriptor-fault tests. Validation remains pending.


## IRET/RETF validation triage — 2026-12-24

Latest user run on commit `2645847`: IRET group 26 passed / 7 failed (33 executed); far-return group 14 passed / 3 failed (17 executed). Combined 40/50 passed. Compiler still reports 23 warnings.

Clear issues addressed in this follow-up:
- Protected-mode IRET loading a non-present outer SS reports #SS(selector), not #NP; corrected both 16-bit and 32-bit IRET paths and updated the typed-fault expectation.
- VM86 IRET is implemented when IOPL=3; replaced the stale “fails closed in VM86” test with an IOPL<3 #GP guard.
- IRET-to-VM86 now asserts the typed #GP and unchanged context instead of relying on an obsolete diagnostic phrase.
- Far-return non-code test now inspects raw #GP rather than a stale error string.
- VM86 far-return page-fault test now uses the unchecked instruction path to inspect the original #PF before delivery.
- 16-bit IRET wrap fixture maps the linear page backing the pre-wrap frame.
- 16-bit interrupt-gate round trip uses a code-segment base of 0x00400000 and checks the architectural 16-bit EIP offset.
- Same-level 32-bit RETF fixture installs a GDT code descriptor for selector 0x08 rather than relying on an uninitialized GDTR.

Still unresolved:
- `nested_task_iret_restores_backlink_task_and_clears_abandoned_busy_nt` triple-faults while delivering #GP. Investigate task-return descriptor/state sequence; do not paper over it with test changes.
- Rerun all affected tests before marking this batch complete. No full suite, format check, release build, or retail boot result is established.


## IRET/RETF follow-up validation — 2026-12-25

User reran the focused groups on `c443c63`: IRET 29/33 passed (4 failures), RETF 16/17 passed (1 failure); 45/50 combined. Warning count remained 23.

Follow-up source/fixture corrections:
- VM86 IRET IOPL guard now actually enters VM86: VM86 CS/SS caches, code at CS base, EIP=0. Previous test only set EFLAGS.VM while retaining protected-mode CS.
- NT IRET without a valid current TR now expects typed #TS(0), not the stale “unimplemented hardware task return” string.
- 16-bit interrupt-gate fixture now uses a 16-bit code descriptor (D=0, G=0) and a 16-bit gate offset. Previous flags 0x0f set D/B and granularity; gate target used a linear address rather than a segment offset.
- VM86 16-bit RETF wrap fixture now places a 2-byte EIP at SS:FFFE and makes the 2-byte CS slot wrap to SS:0000. The old ESP=FFFC/dword fixture did not wrap.

Still unresolved:
- `nested_task_iret_restores_backlink_task_and_clears_abandoned_busy_nt` faults during task return; previous output only showed triple fault because the fixture IDTR excludes #GP/#DF. Underlying first fault remains unknown. Diagnose independently; do not claim nested task IRET success.
- Rerun focused groups after this patch. No full-suite, formatting, release-build, or retail boot result is established.


## Follow-up after focused IRET/RETF run — 2026-12-25

Latest user run on `023149f`:
- IRET: 31/33 passed. Remaining: nested task IRET and 16-bit interrupt-gate round trip.
- Far return: 16/17 passed. Remaining: VM86 second-slot page-fault fixture.
- Compiler warning count: 23.

Inspected the three remaining fixtures:
- The 16-bit interrupt test targeted a 16-bit code segment but handler bytes used `66 CF`, switching IRET to 32-bit operand size while the interrupt frame was 16-bit. Fixture corrected to plain `CF`.
- VM86 defaults to 16-bit operand size. Its far-return fixture used `66 CB`, switching to a 32-bit EIP/CS slot; ESP=FFFE then correctly triggers #SS because a 4-byte slot crosses the 64-KiB SS limit. Fixture corrected to plain `CB` so two 16-bit slots exercise wrap and second-slot #PF.
- Nested task IRET test now uses `step_inner_unchecked` instead of `step`, to expose the first task-return failure directly rather than converting it into a triple fault through an intentionally undersized IDT. This is diagnostic; successful task-return behavior remains unverified until the test passes.

Rerun the IRET and far_return focused groups. No full suite, formatting, release build, or retail boot result is established.


## Focused IRET/RETF follow-up — 2026-12-25

User validation on `0c53c07`:
- IRET 31/33 passed; two failures: nested task IRET and 16-bit interrupt-gate round trip.
- RETF 16/17 passed; one failure: VM86 second-slot test did not set a typed page fault (pending fault was None).
- Warning count remains 23.

This patch addresses three fixture causes identified from source:
- 16-bit interrupt round trip: caller CS now has the same 0x00400000 base as the handler segment, and the supplied/restored EIP is the 16-bit segment offset (0x1000), not linear VA 0x00401000. The test checks restored EIP and CS base.
- Nested task IRET: original task context inherited Cpu::new's FS=0x30 and GS=0x38, but the test GDT ends at selector 0x20. The fixture now seeds valid FS/GS selectors 0x10 before saving the outgoing task context.
- VM86 RETF: paging was disabled, so an unmapped backing address did not produce a typed #PF. The fixture now enables paging and maps only the instruction page and SS:FFFE page, leaving wrapped SS:0000 absent to exercise #PF at 0x20000.

Rerun focused IRET and far_return groups. Validation remains pending. No full suite, formatting, release build, or retail boot result is established.


## Latest IRET/RETF validation — 2026-12-25

User reran focused tests on `ae8954c`:
- IRET: **33/33 passed**, including nested task IRET and the 16-bit interrupt-gate round trip.
- Far return: 16/17 passed. The sole remaining VM86 wrapped second-slot test now reports `PageFault(4)` instead of expected `PageFault(0)`; CR2 is the intended wrapped second slot.
- Warning count remains 23.

The remaining mismatch is the page-fault error-code U/S bit: VM86 executes at virtual CPL3, so a not-present page read is a user access and #PF error code bit 2 must be set. The test expectation is corrected from 0 to 4; no runtime behavior change is made.

Rerun `far_return` to validate this final focused case. Full suite/build/format/boot remain unvalidated.


## IRET/RETF focused batch closed — 2026-12-25

User validation after pulling `5c1e3a8`:
- IRET group: **33 passed, 0 failed** (604 filtered out).
- Far-return group: **17 passed, 0 failed** (620 filtered out).
- Combined focused coverage: **50/50 passing**.
- Test build still emits 23 warnings. Warning classes include unreachable opcode/dispatch patterns, five unnecessary `mut` bindings, and dead-code items. No warning suppression was added.

The final VM86 RETF fixture expectation is now validated: the wrapped second-slot read produces `PageFault(4)`, as expected for a not-present user-mode access from VM86. The IRET group includes nested task IRET and the 16-bit interrupt-gate round trip, both passing.

This closes the focused BOUND/ENTER + IRET/RETF work already recorded above. It does **not** establish a full-suite pass, release build, format check, or retail boot.

Next step: refresh the full runtime test inventory on the current branch and classify the remaining failures by shared root cause. Do not immediately edit multiple unrelated tests. Pick one cluster, inspect its common production/test path, make the smallest correction, and rerun the exact affected tests before proceeding.


## Full-suite inventory — 2026-12-25

User ran `cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime` at the prior checkpoint:
- **637 tests: 569 passed, 68 failed, 0 ignored**.
- Test build emitted **23 warnings**.
- This is a fresh full-suite baseline, not a passing suite. Failures span instruction semantics, paging/exception delivery, task switching, segment handling, and test fixture assumptions.

First isolated cluster: page-fault error-code expectations for writes. The paging path calls `translate_linear_for_access(..., write=true, ...)` for `write_linear_bytes`; the 386 page-fault W/R bit is therefore set even when the destination page is not present. The cross-page guest-write test expected `PageFault(0)` but the observed result is `PageFault(2)`. Updated that one test expectation only; no production behavior changed. Run the focused test before extending this correction to other write-fault fixtures.

Do not infer that every full-suite failure is the same root cause. Next investigate the remaining write-fault expectations individually, then cluster other failures only after inspecting the operation and architectural error-code semantics. No full-suite pass, release build, format check, or retail boot is established.


## Cross-page write page-fault regression — 2026-12-25

User validation after pulling the write-fault expectation correction:
- Command: `cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime cross_page_guest_write_preflights_all_translations_before_mutation`
- Result: **1 passed, 0 failed, 636 filtered out**.
- The test now expects `GuestFault::PageFault(2)`, matching a not-present page fault caused by a write access (W/R bit set).
- No production runtime code changed for this correction.

Compiler output: **23 warnings** for this test build. Visible categories include unreachable opcode/dispatch patterns, five unnecessary-`mut` suggestions, and intentionally unfinished/dead-code scaffolding. This is a build diagnostic count, not 23 distinct runtime defects. The earlier full-suite baseline remains 569 passed / 68 failed; this focused pass does not establish a full-suite pass.

Next: inspect the remaining 68 failures from the captured full-suite output, group them by actual architectural behavior, and isolate the next smallest reproducible case. Do not mass-edit page-fault expectations or suppress warnings globally. No release build, formatting check, or retail boot is established.


## Shared page-fault write-bit root cause — 2026-12-25

The full-suite log captured on `d6e5cc6` had 68 failures. A concrete shared root cause is now isolated: several interrupt-frame construction tests perform a guest memory **write** into an absent page but expected `#PF(0)`. On 386 page faults, error-code bit 1 (W/R) is set for a write access, so the correct not-present supervisor-write error is `#PF(2)`.

The cross-page scalar write test was corrected in `4d68c2a` and its focused run passed 1/1. This batch corrects seven additional, independently named write-frame cases:
- `same_privilege_interrupt_frame_page_fault_preflights_cross_page_write`
- `same_privilege_16_bit_interrupt_frame_wrap_fault_preflights_both_regions`
- `privilege_transition_16_bit_interrupt_frame_wrap_fault_preserves_old_context`
- `privilege_transition_interrupt_frame_page_fault_preserves_old_context`
- `task_gate_32_bit_error_code_push_page_fault_keeps_incoming_task_active`
- `task_gate_16_bit_error_code_push_page_fault_keeps_incoming_task_active`
- `vm86_extended_interrupt_frames_preflight_all_bytes_before_state_commit`

These tests assert a missing-page fault on a frame/error-code write; their expected error code is updated from 0 to 2. This is test-only; no paging or interrupt-delivery implementation changed. Read-fault cases and user-mode writes retain their distinct expected bits. Validate the seven exact tests before applying the same classification elsewhere.

A separate full-suite failure, `task_state_write_preflights_all_pages_before_mutating_first_page`, is **not** part of this cluster: its log shows the first 32 bytes were modified before the later page fault, indicating a possible task-state write preflight/atomicity defect. Keep it as a production-path investigation; do not change its expectation.


## Interrupt-frame page-fault batch validation — 2026-12-25

User ran the seven focused tests from commit `62c7ab6`. Five passed:
- `same_privilege_interrupt_frame_page_fault_preflights_cross_page_write`
- `same_privilege_16_bit_interrupt_frame_wrap_fault_preflights_both_regions`
- `privilege_transition_16_bit_interrupt_frame_wrap_fault_preserves_old_context`
- `privilege_transition_interrupt_frame_page_fault_preserves_old_context`
- `vm86_extended_interrupt_frames_preflight_all_bytes_before_state_commit`

Two task-gate tests progressed beyond the page-fault error-code assertion but exposed incorrect post-switch fixture expectations:
- The 32-bit task-gate test expected the outgoing TSS descriptor busy bit to clear. For a nested task switch through an IDT task gate, the outgoing task remains busy (the incoming task's backlink permits nested-task return). Its expected access byte is corrected from `0x89` to `0x8b`.
- The 16-bit task-gate test still fails at the CR2 assertion: observed decimal `4294926334` (`0xffffa002`) versus expected `0x8000`. This is not yet explained; leave the assertion and implementation unchanged pending focused inspection.

The build reports 23 warnings in this test configuration, down from the earlier 32/44 snapshots. The warning set includes unreachable opcode/dispatch patterns, five unnecessary `mut` bindings, and dead-code warnings. Do not apply blanket warning suppression.

The remaining task-state write atomicity failure remains a separate production-path investigation.


## 16-bit task-gate stack expectation correction — 2026-12-25

Follow-up inspection of `read_incoming_task_state16` and `IncomingTaskState16::decode` confirms that the active stack pointer is read from TSS offset 26. Offset 2 is the CPL0 privilege-stack pointer and is not used as the current task's ESP during this task-gate entry. The 386 model deliberately loads upper GPR halves as ones, so the test's current ESP is `0xffff6000`; the attempted word push faults at `0xffff5ffe`. The fixture now expects CR2 `0xffff5ffe` and verifies ESP remains `0xffff6000` after the failed write.

The earlier local log recorded CR2 as decimal 4294926334 (`0xffff5ffe`). A previous handoff note contained a different decimal/hex observation; the current correction is based on the actual supplied run and source-level TSS offsets. Re-run the 16-bit task-gate test to validate. No production implementation changed.


## Task-gate expectation correction — 2026-12-25

- Commit `271408430fc38c80ca474eebe9eb26d1511b1284` changes the 16-bit task-gate error-code test's outgoing 32-bit TSS access-byte expectation from `0x89` to `0x8b`. An IDT task-gate nested switch leaves the outgoing task busy; the incoming 16-bit TSS becomes busy (`0x83`). This is test-only.
- **Validation is pending.** The GitHub source interface cannot execute the local Cargo test binary, and no CI was triggered. Run both exact tests locally:
  - `cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime task_gate_error_code_push_page_fault_keeps_incoming_task_active -- --exact` (use the actual full module-qualified test name shown by the test inventory if this filter does not match).
  - `cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime task_gate_16_bit_error_code_push_page_fault_keeps_incoming_task_active`
- Next production-path investigation remains `task_state_write_preflights_all_pages_before_mutating_first_page`. Source inspection shows `write_task_state32` currently writes dynamic TSS fields one at a time through `write_linear_bytes_for_access`; each field is individually preflighted, but the entire set is not. The shared `write_linear_regions_for_access` helper already preflights translations/backing for all supplied regions before committing any bytes. Review whether batching the dynamic fields through that helper is architecturally correct, then add/retain focused regression coverage. Do not claim the pair or preflight fix validated until fresh local output exists.


## Outgoing TSS write preflight and static-field correction — 2026-12-25

Commit `23b469e5db8a037415b305581a81e5845a50a66d` changes both outgoing task-state writers:
- `write_task_state32` and `write_task_state16` now collect all dynamic TSS field regions and pass them together to `write_linear_regions_for_access`. That helper validates every translation/backing range before committing any region, satisfying the existing all-pages-preflight regression contract.
- The outgoing save no longer writes the LDT selector (32-bit TSS offset 96; 16-bit TSS offset 42). The 80386 manual classifies the LDT selector as static/read-only during task switches; the 80286 manual likewise identifies the LDT selector and privilege-stack pointers as static. `stage_current_task_state` no longer stages these selectors as outgoing dynamic state.
- Existing 16-bit and 32-bit save tests now verify the pre-existing LDT selector is preserved rather than overwritten. CR3, backlink, privilege stacks, I/O-map metadata, and reserved bytes remain untouched by outgoing save.

**Important semantic distinction:** Intel's manuals document that task switching writes the outgoing TSS and that a page fault can occur during that access, but they do not promise transaction-wide rollback of earlier TSS stores. The all-regions-before-commit behavior is the runtime's current explicit memory-operation/preflight contract, asserted by `task_state_write_preflights_all_pages_before_mutating_first_page`; do not describe it as a hardware-guaranteed x86 atomicity rule. Revisit this policy if later differential testing demonstrates different real-CPU partial-write behavior.

Validation is pending. User has validated both task-gate error-code tests after commit `aaf00ee` (1/1 each). The new task-state implementation commit has not yet been built or tested locally, and no CI was triggered. Next run:
- `cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::task_state_write_preflights_all_pages_before_mutating_first_page" -- --exact`
- `cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::outgoing_16_bit_task_save_writes_dynamic_fields_only" -- --exact`
- `cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::current_task_save_writes_architectural_state_and_preserves_reserved_bytes" -- --exact`
- Then run the full `cpu::tests` suite (or full runtime test suite) and report the actual result. Preserve the existing warning inventory; do not blanket-suppress warnings.


The follow-up test-only commit `4fc49b7c6c28bd6ac42b2d5fae423292bde876a9` adds `task_state16_write_preflights_all_pages_before_mutating_first_page`, covering the same all-pages-preflight behavior for a 16-bit TSS crossing a page boundary. This test is also pending local execution.


## Validation update — outgoing task-state preflight — 2026-12-25

User pulled through `6807032` and ran the four focused tests:
- `task_state_write_preflights_all_pages_before_mutating_first_page`: PASS.
- `task_state16_write_preflights_all_pages_before_mutating_first_page`: PASS.
- `outgoing_16_bit_task_save_writes_dynamic_fields_only`: PASS.
- `current_task_save_writes_architectural_state_and_preserves_reserved_bytes`: initially FAILED only because its old CR3 assertion expected `0x12345000`; actual value was `0xA5A5A5A5`, which correctly reflects preservation of the static CR3 field in a TSS initialized with `0xA5` bytes.

Commit `d462ea7ee4c83896d7861d6d125e48165760cd5b` updates that assertion to expect `0xA5A5A5A5`. This is a test expectation correction only; no production code changed in that commit. **The corrected fourth test has not yet been rerun.** The build reports 23 warnings, including unreachable patterns and unused/dead-code warnings; no compilation errors. No CI was triggered.

Next: pull `runtime/v0-bootstrap`, rerun the corrected `current_task_save_writes_architectural_state_and_preserves_reserved_bytes` test, then run the full runtime test suite. If green, proceed with the remaining task-switch audit; do not infer full task-switch correctness from these focused save/preflight tests alone.


## Full runtime suite regression checkpoint — 2026-12-24

User pulled branch through `ea68c9f1eccf994917ac24a295beb491788b1eb5`. The corrected focused test
`cpu::tests::current_task_save_writes_architectural_state_and_preserves_reserved_bytes`
passes (1 passed, 0 failed). The full command
`cargo test --manifest-path runtime/Cargo.toml` compiled successfully and ran
638 tests, with **581 passed, 57 failed, 0 ignored**. The compiler emitted 23
warnings and no errors. No CI was triggered.

The 57 failures are broad, not confined to task switching: instruction decode/
execution and operand-size behavior, stack and guest-memory bounds, descriptor
and segment loading, exception/IDT delivery, paging, VM86, x87, port I/O, and
task-switch/TSS behavior. Several panic messages show fixture/backing-range or
fault-precedence mismatches; the output alone does not establish one common
root cause. Do not bulk-edit expected values or classify these as harmless
without isolating each cluster.

Important task-state-specific finding: two tests named
`outgoing_16_bit_tss_partial_save_fault_keeps_earlier_field` and
`outgoing_tss_partial_save_fault_keeps_earlier_dynamic_fields_only` fail
because they expect earlier TSS fields to remain written when a later field
faults, whereas the new implementation preflights all dynamic regions before
committing any writes. This is a real semantic conflict between the newly
chosen transaction-wide preflight contract and the tests' prior partial-save
contract. Intel documentation cited in the earlier notes does not establish
transaction-wide rollback as a hardware guarantee. Do not simply rewrite these
tests or revert the implementation yet; resolve the intended architectural/
runtime contract with source inspection and, if possible, differential evidence.

The focused 32-bit and 16-bit all-pages-preflight tests pass in this full run,
as does the corrected CR3-preservation test. That proves those individual
assertions execute successfully, not that all task-switch semantics are correct.

Next diagnostic: run the entire suite serially to determine whether the broad
failure set is affected by test concurrency/shared state:

```fish
cargo test --manifest-path runtime/Cargo.toml -- --test-threads=1
```

Compare the serial result by test name, not just pass count. If the same failures
remain, cluster the 57 by first failing invariant and investigate representative
tests. Prioritize the two outgoing partial-save tests as a contract decision,
then incoming/outgoing TSS fault ordering and the unrelated CPU/fixture clusters.
Do not run the retail boot probe while the suite is this far from green. Preserve
the 23-warning inventory; no blanket warning suppression or whole-repo rustfmt
run. The branch remains `runtime/v0-bootstrap`; never touch `main`, do not
force-push, and retain `[skip ci]` on commits.


## Serial full-suite confirmation and far-pointer fixture repair — 2026-12-25

User pulled through `f4b79a3` and ran the full runtime suite serially:

```fish
cargo test --manifest-path runtime/Cargo.toml -- --test-threads=1
```

Result is unchanged: **581 passed, 57 failed, 638 total**. The same 57 test names fail as in the parallel run. This rules out test-thread concurrency as the explanation for this failure set. The build still emits 23 warnings; no compile errors. No CI was triggered.

A source-level audit isolated one concrete test-fixture cluster among the failures: four far-pointer tests were not reading the buffers they initialized.
- `lss_loads_stack_selector_and_enables_interrupt_shadow`, `lss_nonpresent_stack_selector_faults_before_destination_commit`, and `lfs_and_lgs_load_far_data_pointers` encoded absolute addresses around `0x7ffee000`, while their test buffers were written at `0x7fff_ee00` / `0x7fff_ee10`.
- `lfs_and_lgs_load_offset_and_segment_selector` used `[eax]` for both instructions while its two pointer records were placed at `eax+0x20` and `eax+0x28`; its base and second ModRM addressing were inconsistent with those records.

Commit `e633fef950425cea819bb2472122586202fb9cad` corrects those four **test fixtures only**:
- Absolute far-pointer operands now address the actual `0x7fff_ee00` buffers.
- The register-based LFS/LGS fixture points EAX at its first record and encodes the second LGS operand as `[eax+8]`.

This is a source-inspected fixture correction, **not yet locally validated**. Pull the commit and run these exact focused tests before interpreting the broader suite:
```fish
git pull --ff-only origin runtime/v0-bootstrap
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::lss_loads_stack_selector_and_enables_interrupt_shadow" -- --exact
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::lss_nonpresent_stack_selector_faults_before_destination_commit" -- --exact
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::lfs_and_lgs_load_far_data_pointers" -- --exact
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::lfs_and_lgs_load_offset_and_segment_selector" -- --exact
```

Do not assume the remaining failures share this cause. Next cluster candidates must be inspected independently: operand-size/near-control-flow tests, exception delivery and IDT fixtures, descriptor/page-fault precedence, and task-switch sequencing. The two outgoing-TSS partial-save failures remain a separate unresolved contract conflict; do not alter them based only on this run. No release build, formatting check, or retail boot is established.


## Far-pointer fixture validation and raw LSS fault-test correction — 2026-12-25

User validation after the far-pointer fixture commit:
- `lss_loads_stack_selector_and_enables_interrupt_shadow`: **PASS**.
- `lfs_and_lgs_load_far_data_pointers`: **PASS**.
- `lfs_and_lgs_load_offset_and_segment_selector`: **PASS**.
- `lss_nonpresent_stack_selector_faults_before_destination_commit`: failed its pending-fault assertion; actual `pending_guest_fault` was `None`.

Source inspection explains the last result: the test called public `Cpu::step()`. That wrapper catches the raw guest fault, consumes `pending_guest_fault`, and attempts architectural exception delivery. With the fixture's IDT not configured for successful delivery, the wrapper returns a host error after consuming the original fault. The LSS implementation's `load_segment(index=2)` path correctly sets `GuestFault::StackSegment(selector & 0xfffc)` for a non-present SS descriptor.

Commit `973831da60cc2ea16ea7920465782715e3d2b4fc` changes this test to call `step_inner_unchecked()`, matching the test's intent: inspect the raw instruction fault before exception delivery consumes it. It retains assertions that EAX and SS are unchanged. This is a test-harness correction only; no production code changed.

**Validation pending:** pull and rerun the exact LSS non-present test. Then rerun the four far-pointer tests together. The other three are already confirmed passing from the user's output. Compiler warning count remains 23. No CI, format check, release build, or retail boot was run.


## LSS fault-test validation and 16-bit arithmetic fixture audit — 2026-12-25

User pulled through `e1cdd1c` and reran:
`cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::lss_nonpresent_stack_selector_faults_before_destination_commit" -- --exact`
Result: **PASS (1/1)**. Combined with the prior output, all four far-pointer tests are now individually confirmed passing:
- `lss_loads_stack_selector_and_enables_interrupt_shadow`
- `lss_nonpresent_stack_selector_faults_before_destination_commit`
- `lfs_and_lgs_load_far_data_pointers`
- `lfs_and_lgs_load_offset_and_segment_selector`

A new narrow source audit of the historical 581/57 failure log isolated two arithmetic expectation mistakes in 16-bit multiply/divide tests:
- `operand_override_selects_16_bit_two_operand_imul`: AX=0x1000 times CX=3 is 0x3000, not 0x4000.
- `operand_override_selects_16_bit_f7_test_not_neg_mul_and_div`: after NOT AX=0xfffc and NEG AX=4, MUL CX=4 produces 16 (not 12); DIV BX=3 then yields quotient 5 and remainder 1 (not quotient 4/remainder 0).

Commit `dd437ae750231f18438c2577d40e770571dc907d` updates only those three arithmetic expectations. No production code changed. These are hand-calculated fixture/assertion corrections; **focused local validation is pending**. Run:
```fish
git pull --ff-only origin runtime/v0-bootstrap
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::operand_override_selects_16_bit_two_operand_imul" -- --exact
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::operand_override_selects_16_bit_f7_test_not_neg_mul_and_div" -- --exact
```

Do not label the whole operand-size cluster fixed. The historical log has other failures in PUSHF/POPF, register-memory ALU, near CALL/Jcc, divide fault delivery, and code-segment default-size behavior. These need separate source/fixture analysis. The historical 581/57 inventory predates the LSS/far-pointer corrections; no fresh full-suite count exists after those changes. Compiler warnings remain 23 in the latest focused build. No CI, formatting check, release build, or retail boot was run.


## Operand-size follow-up — compare flag fixture correction — 2026-12-25

The user validated both prior arithmetic expectation fixes after pulling d4b86a9:
- operand_override_selects_16_bit_two_operand_imul: PASS (1/1).
- operand_override_selects_16_bit_f7_test_not_neg_mul_and_div: PASS (1/1).

A source-level audit of operand_override_selects_16_bit_register_memory_alu_forms found a separate deterministic test expectation error. The sequence computes AX=5+3=8, then AX=8-2=6, then executes CMP AX,CX with CX=3. The subtraction is 6-3=3, so ZF must be clear; the old test incorrectly asserted ZF set. Commit 850a93a0d5581754904df0a658a4f023c2657c40 changes only that test assertion and adds a short explanation. No production ALU implementation changed.

Other inspected paths:
- 16-bit PUSHF/POPF uses push16_mapped/pop16_mapped; the pop reads 2 bytes and advances ESP by 2. restore_iret_flags preserves EFLAGS[31:16] for 16-bit POPF. The old historical failure is not enough to justify a production change; reproduce it against the current branch.
- Near CALL/RET and near Jcc tests set cs_base=0x00400000 while retaining the initial linear-looking EIP around 0x00401000. The runtime's 16-bit near-target helper truncates to a 16-bit IP. These fixtures likely mix linear VA and CS-relative offset; inspect the fetch/CS setup and validate before editing.

Next local validation after pulling the latest branch: run the register-memory ALU test and the PUSHF/POPF test exactly, then run both near-control-flow tests exactly. Do not call the operand-size cluster fixed based on these focused cases. No production implementation changed, no CI was triggered, and no full-suite result is available after the latest corrections.


## Operand-size validation update — flags and CS-relative control flow — 2026-12-25

User's focused validation on the previous HEAD:
- operand_override_selects_16_bit_register_memory_alu_forms: PASS (1/1).
- operand_override_selects_16_bit_pushf_popf_and_preserves_upper_eflags: FAIL; ESP remained two bytes below original after POPF.
- operand_override_near_call_and_ret_use_cs_relative_ip_words: FAIL; actual EIP 0x1005, old expectation 0x401005.
- operand_override_near_jcc_uses_16_bit_ip_wrap_with_cs_base was not run because the submitted command ended with an accidental `]` (`--exact]` was rejected).

Source audit established both remaining failures were test-fixture errors, not production CPU defects:
1. The POPF test assigned EFLAGS=0x5a5a0000 before POPF. This sets EFLAGS.VM (bit 17), while IOPL remains 0. POPF in VM86 with IOPL != 3 correctly raises #GP before popping, leaving ESP unchanged. The test now uses 0x5a580000, which preserves a distinctive upper-half pattern while keeping VM=0; expected restored flags updated accordingly.
2. The near CALL/RET and Jcc tests had a linear-looking EIP 0x00401000, a flat CS descriptor base, and only the separate legacy cs_base field set to 0x00400000. Instruction fetch uses the CS descriptor base and protected-mode EIP is an offset. Fixtures now set CS descriptor base=0x00400000 and EIP=0x1000, matching bytes mapped at linear 0x00401000. Expected EIPs are offsets 0x1005, 0x1004, and 0x1006 respectively.

Commit 03505447e938a7902cbd6050fa33e07a28473765 changes tests only. No production CPU code changed. Next: pull and run the PUSHF/POPF, near CALL/RET, and near Jcc tests individually. Then decide next operand-size cases based on fresh results. No CI triggered; no full-suite result available.


## Latest operand-size focused validation — 2026-12-25

After pulling `6c0f1b6`, the PUSHF/POPF and near-Jcc focused tests passed. Near CALL/RET exposed one stale test expectation: post-RET EIP was correctly `0x1004`, not linear address `0x401004`. Commit `e1742f1ae274cbbdf543ed6a39c56a655406ba17` corrects that test-only assertion; corrected test validation is pending. Detailed evidence and next command are in `NEXT_CHAT_PROMPT_C_D_CONTINUATION.md`. No production CPU code changed and no CI was triggered.


## Latest C/D continuation pointer — 2026-12-25

Latest source correction commit: `1da800bce7c922a682ae48118bd97c201e65927d`.
- Corrected 16-bit effective-address handling for moffs opcodes A0–A3 (16-bit offsets/two-byte instruction operands in 16-bit address mode; 32-bit otherwise).
- Corrected divide #DE tests to inspect raw faults before delivery and encode IDIV with F7 F9 rather than F7 F1.
- Focused validation is pending; see the detailed test list and rationale in `NEXT_CHAT_PROMPT_C_D_CONTINUATION.md`.
Latest continuation-doc commit: `99f5552f1535731060e280b4abb3aef7447f35fe`.
Do not infer full-suite health or boot/gameplay readiness from this narrow source correction. No CI was triggered; continue on `runtime/v0-bootstrap` only.


## Latest divide-overflow test follow-up — 2026-12-25

Source/test commit `66b7428d2b2b2e52ee5ef9e5e806670a008aa72a` corrects the signed-overflow test to advance EIP from the faulting unsigned DIV at 0x00401000 to the following IDIV at 0x00401003 before checking signed overflow. The production divide implementation was not changed. The other three tests in this focused batch passed; rerun the exact quotient-overflow test after pulling. Details and command are in `NEXT_CHAT_PROMPT_C_D_CONTINUATION.md`. Latest continuation-doc commit: `558bf0146def106e7e5e924e316f7e96880add6c`.


## Latest focused validation — divide and address-size batch — 2026-12-25

The user confirmed the final quotient-overflow test passes after pulling `7aa24d6`. The four-test batch is now **4/4 locally passing**: signed 16-bit IMUL/IDIV; divide-by-zero fault; unsigned and signed quotient overflow; and 16-bit code-segment defaults/address-size override. Detailed evidence and caveats are in `NEXT_CHAT_PROMPT_C_D_CONTINUATION.md`. Latest continuation-doc commit: `6b365abde6cf4559822f05dae44953f3315c57e2`. This is focused validation only, not a full-suite, release-build, or boot/gameplay result.


## Overnight C/D audit checkpoint — 2026-12-25

The user supplied a fresh full-suite run: **593 passed, 45 failed, 0 ignored (638 total)**. cargo fmt --check also reported formatting changes in runtime/src/task.rs; that file's reported rustfmt changes were applied in commit 9f9ce1a. This new baseline supersedes the older 581/57 result. No test result exists yet for the changes below.

Source and test work subsequently committed on this branch (all commits end in [skip ci]):
- Corrected test fixtures for GDT descriptor offsets, operand-size shift EIP, SHLD result, indirect CALL target, CR4 reserved bits, #DE restart EIP, stack-fault error code, double-fault error-code frame, VM86 code/stack mappings, STR ModR/M extension, ARPL real-mode setup, 16-bit interrupt gate DPL, port-wrap use of DX, and x87 TOP after two pops.
- Reworked incoming TSS page-fault fixtures to respect the implementation's architectural LDTR-first read order. The 32-bit incoming TSS LDTR read now uses real paging to distinguish #PF from an unmapped backing-memory #TS.
- Reworked the 16-bit mixed-width task-switch fixture to provide a valid GDT descriptor and target an actual absent TSS page.
- Codified the runtime's all-regions-preflight TSS-save transaction contract in the outgoing 16/32-bit TSS tests. This is a runtime memory-operation guarantee, **not** a claim that x86 hardware transactionally rolls back earlier TSS stores.
- Fixed SEH tail-jump prolog handling: read the inherited return address without popping ESP, stage the frame, and commit stack state only after frame validation. This also corrects the tail-jump EBP/frame placement.
- Fixed VM86 instruction fetch so the first-byte segment check preserves a full transferred EIP instead of truncating it to IP=0 before checking the VM86 segment limit. The next fetch must now report the out-of-range target rather than silently executing at segment offset zero.

Latest source-code checkpoint before the handoff documentation updates: 64c9ead4da440528da1967578f64189779f027d2. The branch also contains the subsequent handoff-documentation commits.

**Validation status:** none of the commits after the user's 593/45 run has been locally tested. Do not claim the suite is green or the fixes are validated. User must pull and run cargo fmt --manifest-path runtime/Cargo.toml -- --check and cargo test --manifest-path runtime/Cargo.toml. Continue from the new failure output. The two TSS partial-save failures have been resolved at the test-contract level, but require the fresh local suite to confirm. No release build, CI, or retail boot has been performed.


## Immediate follow-up — parser correction — 2026-12-25

The user's first pull/build attempt after the overnight batch found two test function declarations missing their empty parameter lists in runtime/src/cpu.rs at the reported lines 19545 and 19638. This prevented both rustfmt and cargo test from parsing the crate; no test execution occurred. Fixed both declarations in commit e2c6bf85abf7db21ae246d4f1d24b4e1f4298c30. A source scan found no other bare function declarations missing parameter lists. This is a syntax-only correction, not a validation result. Next: user pulls and reruns fmt check and the full test suite.

## Full-suite checkpoint and follow-up repairs — 2026-12-25

User pulled commit 8698bc2 and ran rustfmt check plus full unit suite. The missing-parameter-list parser errors were gone and the crate compiled. Full suite result: 627 passed, 11 failed, 638 total. rustfmt check still reported formatting-only diffs in runtime/src/paging.rs and runtime/src/task.rs. No production build or retail boot was attempted.

The 11 failures were triaged:
- Benign exception frame expected EIP zero instead of mapped entrypoint.
- CR3 read ModRM encoded ECX while asserting EBX.
- SHLD/SHRD final EIP expected offset instead of mapped entrypoint+16.
- Unsupported SALC opcode expected 0x64 instead of actual 0xd6.
- Ring-3 16-bit gate expected linear EIP instead of CS-relative IP.
- Paging non-identity fetch wrote the byte at page base rather than requested in-page offset.
- Near-RET test mapped the wrong PDE/PTE and omitted the image code page.
- VM86 fixtures mapped guest RAM but did not copy instruction bytes into it.
- Mixed-width TSS test expected a fault during metadata commit, although incoming TSS reads happen after TR/BUSY/TS commit. Its incoming TSS is now placed so only the final LDTR word crosses into the absent page; CR2 should identify the second byte at base+43.
- IDT task-gate test reused a 16-bit code descriptor for both incoming 16-bit and outgoing 32-bit tasks. It now uses separate 32-bit selector 0x08 and 16-bit selector 0x18.

Follow-up commits: f39ffe3 (fixture repairs), 497d19b (exact cross-page TSS fault byte), 9a7540a (separate task code descriptors), 8dbb3e6/ee1c49e/5a41563 (rustfmt layout repairs). These changes have NOT yet been validated locally. The last confirmed full-suite result remains 627/638 before these repairs. Next step: pull current branch and rerun rustfmt check and full suite. Do not assume green without output.

Additional fixture refinement after triage: the IDT task-gate test's incoming 16-bit code descriptor now has base 0x00400000, and the test sets IP=0x1000 (not linear EIP=0x00401000) before executing IRET. This keeps the incoming task's 16-bit CS-relative IP valid while fetching the IRET instruction at the mapped image VA. The ring-3 16-bit interrupt-gate expectation is also explicitly the low 16-bit gate offset (target as u16), not target minus image base. Mixed-width TSS fault test now checks the already-loaded incoming 16-bit EIP/EFLAGS/GPR values after the final LDTR read faults, consistent with the current ordered incoming-state load path; it does not assert that the old CPU register snapshot survives the post-commit fault.

## Latest user validation — 2026-12-25: 16-bit IDT task-gate test still failing

After pulling `53faa4a`, the user reran the focused test `cpu::tests::idt_task_gate_enters_16_bit_tss_and_pushes_error_code`. It still fails (0 passed, 1 failed, 637 filtered out). The failure is a triple fault: the original #GP cannot be delivered because IDT vector 0x0d exceeds IDTR limit, and the resulting #DF cannot be delivered because vector 0x08 also exceeds IDTR limit.

The recent fixture change separating the outgoing 32-bit and incoming 16-bit data/stack descriptors is therefore **not a confirmed fix**. The undersized IDT currently masks the first fault during task-gate entry. Next inspect the full test fixture around `runtime/src/cpu.rs:21269`, provide a valid IDT with #GP and #DF gates, and rerun to expose the first underlying fault. Do not infer that task-switch production code is defective or correct until that first fault is visible.

No fresh full-suite, rustfmt, release-build, or retail-boot result is established by this focused run. Keep branch `runtime/v0-bootstrap`; never touch `main`; preserve local changes and user logs; do not trigger CI before 2027-01-01; retain `[skip ci]` on every commit.

## 16-bit task-gate IRET fixture diagnosis — 2026-12-25

The latest focused failure was traced to the outgoing task's default FS/GS selectors, not the IDT limit itself. `Cpu::new` initializes FS=0x30 and GS=0x38. In `idt_task_gate_enters_16_bit_tss_and_pushes_error_code`, selector 0x30 is the incoming TSS descriptor and the GDT limit is 0x37, so the outgoing task context saved by the task-gate switch contains invalid FS/GS selectors. The later NT IRET attempts to restore that outgoing context and raises #GP; the undersized IDT then masks it and escalates to a triple fault.

This matches the already-fixed `nested_task_iret_restores_backlink_task_and_clears_abandoned_busy_nt` fixture, which explicitly seeds FS/GS to valid selector 0x10 before saving the outgoing task.

Commit `f7eccd03d214d30f017a0054bb1d858c09eb38d4` applies the same fixture correction to the 16-bit IDT task-gate test: set `cpu.fs` and `cpu.gs` to `SegmentCache::flat_data(0x10)` before assigning TR and entering the task gate. This is a test-fixture-only change; production code and IDT exception delivery are unchanged.

**Validation pending:** pull and rerun the exact `idt_task_gate_enters_16_bit_tss_and_pushes_error_code` test. Do not claim the fix until fresh local output passes. If it still fails, use the newly exposed first fault as the next diagnostic. No full-suite, fmt, release-build, or retail-boot result is established.


## 2026-12-25 follow-up: 16-bit task-gate test assertion correction

- Local focused test after commit `f7eccd0` no longer triple-faults. It reaches the post-NT-IRET descriptor-state assertions, then fails because the old/backlink 32-bit TSS descriptor at GDT offset `0x28` is observed as `0x8B` (busy) while the test incorrectly expected `0x89` (available).
- Cross-check: `nested_task_iret_restores_backlink_task_and_clears_abandoned_busy_nt` expects the backlink/original task descriptor to remain busy (`0x8B`) after NT IRET, while the abandoned/current nested task descriptor becomes available. The current test's old TSS is at `0x28`; its incoming 16-bit TSS is at `0x30`. Therefore the old descriptor expectation at `gdt_base + 0x2d` must be `0x8B`, not `0x89`. This is a test expectation correction, not a production runtime change.
- Pushed correction: `3c4796ba4632a3e0fdc6164748e4ff5e41155b7f` — `test: expect backlink TSS to remain busy after NT IRET [skip ci]`.
- Validation status: correction is pushed but **not yet locally validated**. Next run the exact focused test, then proceed to broader validation only if it passes. Do not infer full-suite status from this focused test.


## 2026-12-25 validation update: 16-bit task-gate NT IRET

- User pulled through commit `1650b93` and reran the exact focused test after the test-only busy-bit expectation correction.
- Confirmed local result: `cpu::tests::idt_task_gate_enters_16_bit_tss_and_pushes_error_code ... ok`; test result `1 passed; 0 failed; 637 filtered out`.
- This validates the fixture FS/GS selector correction and the corrected NT IRET descriptor expectation for this focused test. It does **not** establish full-suite health or retail boot/gameplay readiness.
- Compiler still reports 23 warnings (unreachable patterns, unnecessary mutability, dead code, etc.); warnings did not fail this focused test.
- Next validation step: run the task-switch/task-gate focused test group, then rustfmt check and the full runtime test suite. Preserve branch/CI constraints; no CI before 2027-01-01.

## Full-suite green checkpoint — 2026-12-25

- Branch `runtime/v0-bootstrap`; starting HEAD `d7b8803`; tree clean and synced with `origin/runtime/v0-bootstrap`.
- Inspected formatting check output: 986 diff hunks across `runtime/src/cpu.rs` (947), `runtime/src/paging.rs` (36), and `runtime/src/main.rs` (3), all rustfmt formatting (including rustfmt's module-order normalization in `main.rs`). Applied `cargo fmt --manifest-path runtime/Cargo.toml` (needed two passes for rustfmt to converge). Formatting-only change; no production logic, expected behavior, assertions, or tests were altered.
- Source commit: `0533617261f832c18960c46bddbff06a3cc920bd` — `style: apply rustfmt to runtime sources [skip ci]`.
- Exact validation commands and fresh local results:
  - `cargo fmt --manifest-path runtime/Cargo.toml -- --check` — exit 0, no diff.
  - `git diff --check` — exit 0.
  - `cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime` — **638 passed; 0 failed; 0 ignored; 0 filtered out** (exit 0).
- Prior focused checkpoint remains confirmed: `task_gate` 13/13 passed, `task_switch` 19/19 passed (32/32 combined).
- Remaining failures: none in the full runtime test suite. Remaining compiler warnings: **23** (7 unreachable pattern, 5 unnecessary `mut`, plus dead-code/unused-item warnings; cargo's test build summary reports 23 warnings). No warning cleanup was part of the formatting commit.
- No CI was triggered; every commit ends with `[skip ci]`. No release build or retail boot probe was run in this pass.
- Next concrete runtime milestone: run `cargo build --manifest-path runtime/Cargo.toml --release`, then rerun the controlled `recoil-boot-probe.fish` with the same Recoil.exe and MFC42.DLL inputs, preserve logs and compare input hashes, and audit the first failing provider boundary from source + trace. Do not claim MFC42 attach, `InitApplication`, `AfxWinMain`, Recoil `InitInstance`, main-menu rendering, or gameplay until fresh trace evidence proves them.


## Follow-up retail idle-loop disassembly — 2026-12-25

A source-independent disassembly of the exact retail `Recoil.exe` (SHA-256 matches the recorded input) corrected the initial interpretation of the repeated PeekMessage trace:

- At `0x00442d49`, the game calls its imported `PeekMessageA` with arguments `[MSG*, 0, 0, 0]`; the fifth argument (flags) is 0, i.e. PM_NOREMOVE.
- At `0x00442d4b`, it tests EAX. If a message is available, it follows the message-processing branch. If no message is available, it branches to `0x00442d72`.
- The empty-queue branch sets ECX to `0xffffffff` and calls `0x0048ae70`, then calls the Recoil-owned method at `0x00443140`, before continuing its idle/frame processing and returning to the loop.
- The last probe EIP `0x0048ae78` is inside the first called routine, after the empty-queue branch. It is not inside the PeekMessage provider itself.
- Trace evidence shows the startup queue was not simply ignored: the startup messages were dispatched to the real MFC window procedure, including WM_SHOWWINDOW, WM_ACTIVATEAPP, WM_NCACTIVATE, WM_ACTIVATE, WM_SETFOCUS, WM_SIZE and WM_PAINT. Menu draw also occurred.

Therefore, repeated empty PeekMessage polling is consistent with the retail application's idle loop. Do not treat it as a confirmed queue defect, do not change PeekMessage/GetMessage semantics, and do not inject arbitrary input as a workaround.

Next investigation: identify the responsibilities of the `0x0048ae70` MFC routine and the `0x00443140` Recoil method using the retail disassembly plus runtime traces; determine whether the loop is advancing the intro/splash/video or waiting for a real user action. The current 2,000,000-step probe ended too early to establish that. A carefully bounded longer probe is now the next useful experiment, preserving identical input hashes and full logs. If input is later needed, use only the existing explicit `RECOIL_INJECT_INPUT` harness option after confirming the intended screen/state and input semantics.


## Extended retail idle-loop probe — 2026-12-25 12:40 IST

Evidence archive: `20261225-124052.tar.gz` (user supplied; inspected). Exact input hashes remained unchanged:
- Recoil.exe: `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`
- MFC42.DLL: `f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1`

Probe used `--no-build --max-steps 4000000`; runtime build and probe wrapper both returned exit code 0. Guest stop reason is still **instruction budget exhausted**, at exactly 4,000,000 guest instructions. Final guest state: EIP `0x00442da0`, EAX `1`, ESP `0x7fffef04`, EBP `0x7fffef40`. This is not normal application termination.

Trace counts show the same repeatable idle cycle:
- `0x00442d3d`: 77,699
- `0x00442d72`: 77,691
- `0x00442d7c`: 77,691 (call to Recoil method `0x00443140`)
- `0x00442fbc`: 77,690
- `0x00443140`: 77,692
- `0x0048ae70`: 77,691 (MFC helper)

Retail disassembly clarifies the cycle:
- `0x00442d49` calls `PeekMessageA(MSG*, NULL, 0, 0, 0)`; flags 0 means PM_NOREMOVE.
- Empty result enters `0x00442d72`, calls MFC helper `0x0048ae70`, then calls `0x00443140`.
- `0x00443140` is a tiny accessor returning the dword at `[ECX+0xd8]`.
- The caller stores that result in EDI, tests `[ESI+0xd0]`, then checks `[ESI+0x144]`. The branch at `0x00442da0` can go to `0x00442fbc`; that path tests EDI and returns to the top of the poll if EDI is zero. When EDI is nonzero it invokes the object's vtable method at offset `+0x10`, and if that returns zero it also loops.
- The MFC helper at `0x0048ae70` first reads global `0x0056aa28`; if zero, it returns zero immediately. The trace shows it repeatedly returns to the same caller. Do not assume what the global represents until its references are audited.

Framebuffer SHA-256: `25e66755fd5966682c6b14675255b417167fd2f40cfcc950d06221dee256db07`; still 1024x768 with 325,216 non-black pixels. No new API boundary, crash, or additional visible state transition is evidenced by this run. The run log is ~64.8 MB and repeats the same small control-flow cycle.

Next task is **not** to raise the instruction budget again blindly. Inspect the retail object layout and references around `ESI+0xd0`, `ESI+0xd8`, `ESI+0x144`, and global `0x0056aa28`; identify what object/state is being polled and what real event or dependency makes it nonzero. Correlate with initialization writes and MFC call semantics. Add narrowly scoped runtime tracing (behind an opt-in environment variable) only if static dataflow is insufficient. Preserve the existing 4M trace and framebuffer. Do not inject input or alter message queue semantics without evidence.

Repository state in the archive: branch `runtime/v0-bootstrap`, HEAD `7a66ea10a69340d8872bafd4f9ad2b60d4c54464`, synced with origin; only the two generated log directories/archives were untracked. No source changes were made by this probe.


## Static xref follow-up for idle-loop state — 2026-12-25

Using the exact uploaded retail executable (SHA-256 `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`), a broader disassembly search found important references:

- MFC global `0x0056aa28` is written to 1 at `0x00489d3f` and cleared at `0x00489e2c`; the helper at `0x0048ae70` reads it at `0x0048ae73`. Its zero/nonzero lifetime is therefore controlled by MFC code, not the Recoil message queue. The semantic name/meaning still needs identification from the surrounding MFC routine and callers.
- Recoil object fields `[ESI+0xd0]` and `[ESI+0xd8]` have numerous reads/writes in the retail executable, including initialization paths around `0x0040da53`/`0x0040da5f`, state transitions around `0x004184f8`–`0x00418f4a`, and the current loop around `0x00442d83`–`0x00442d9b`. Do not assign meanings from offsets alone.
- `[ESI+0x144]` is also used across several state-management paths; it is read in the loop at `0x00442d91` and written in initialization/transition code around `0x00442cc8`, `0x004428bb`, and `0x0044291b`.

Recommended next static audit:
1. Disassemble `0x00489d00`–`0x00489e60` and `0x0048ae70`–`0x0048af20` to identify the MFC global's scope and cleanup.
2. Disassemble the full Recoil function containing `0x00442d3d` and the earlier initialization/transition functions that write `+0xd0`, `+0xd8`, and `+0x144`.
3. Trace the exact object pointer in ESI and its constructor/initialization callsites before changing runtime behavior.
4. If runtime instrumentation is needed, log only the object pointer, these three fields, and the MFC global at a low frequency or on value changes, behind an opt-in flag. Avoid another multi-million-line trace.


## 4M-step retail idle-path follow-up — 2026-12-25 12:40 IST

Archive inspected: `20261225-124052.tar.gz` (user-provided; full `boot-probe.log`, `environment.log`, `summary.txt`, and 1024x768 PPM present).

Run facts:
- Branch `runtime/v0-bootstrap`; HEAD at probe time `7a66ea10a69340d8872bafd4f9ad2b60d4c54464`.
- Exact retail input hashes still match: Recoil.exe `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`; MFC42.DLL `f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1`.
- Existing release runtime used with `--no-build --max-steps 4000000`; no `RECOIL_INJECT_INPUT` set.
- Probe exit code 0; stop reason explicitly `instruction budget exhausted (4000000)`; final EIP `0x00442da0`, EAX 1, ESP `0x7fffef04`.
- Trace counts: `PeekMessageA` 77,699; calls at `0x0048ae70` 77,691; calls at `0x00443140` 77,691. Framebuffer remains 1024x768 with 325,216 non-black pixels; SHA-256 `25e66755fd5966682c6b14675255b417167fd2f40cfcc950d06221dee256db07`.
- Startup/menu evidence remains present: actual MFC window messages dispatched; Recoil menu loaded/set and drawn. The menu trace shows Game, Campaigns, Options, Help; Campaigns was removed by game code; Help submenu contained Online Manual and About Recoil.

Important correction / exact retail disassembly:
- `0x00443140` is not a simple fixed `[ESI+0xD8]` accessor. It reads an index from `[ECX+0xC8]`, clamps invalid indices to return zero, and otherwise returns `[ECX + index*4 + 0xD8]`. This is a 16-slot object pointer lookup.
- At `0x00442D72` (empty PeekMessage branch), retail code calls `0x0048AE70`, then `0x00443140`; it stores the returned slot pointer in EDI, checks `[ESI+0xD0]`, then checks `[ESI+0x144]`. When `[ESI+0x144]` is zero, it branches to `0x00442FBC`.
- The branch at `0x00442FBC` tests EDI; if nonzero it calls the slot object's vtable method at offset `+0x10`. If that returns nonzero, it calls the owning object's vtable method at `+0xA8`, then calls the imported function at IAT slot `0x004CC6B8`, and loops. If EDI is zero, it returns directly to the message-loop check at `0x00442D3D`.
- The MFC helper `0x0048AE70` reads global `0x0056AA28`; if zero it returns EAX=0 at `0x0048AE91`. Otherwise it checks `0x0056AA40` and proceeds through an indirect vtable call at `[object_vtable+0x64]`. In this 4M run, the repeated return address is `0x00442D7A`, consistent with the early-return path; do not claim the later indirect method executes on each idle iteration.
- The 4M run ends at `0x00442DA0`, just before the conditional branch to `0x00442FBC`; the trace does not expose the live values of ESI, the slot index, EDI, or object fields. Therefore the precise branch outcome and object state are not yet established.

Next investigation (do not change message queue semantics):
1. Inspect the runtime's existing register/memory tracing options and add a narrowly scoped, opt-in trace at the retail EIPs `0x00442D72`, `0x00442D75`, `0x00443140`, `0x00442D83`, `0x00442D91`, and `0x00442FBC` (or use an existing generic trace facility if it can report the needed values).
2. Capture ESI, ECX, [ESI+0xC8], [ESI+0xD0], [ESI+0x144], the selected slot pointer at [ESI+0xD8+index*4], and the return from slot vtable +0x10. Keep instrumentation opt-in and bounded; avoid flooding 4M trace output.
3. Identify the owner object's construction/initialization and the 16 slot population paths by cross-referencing writes to offsets +0xC8, +0xD0, +0xD8..+0x114, and +0x144 in the retail binary.
4. Identify IAT slot `0x004CC6B8` from the PE import table before assigning meaning to the call.
5. Add tests for any runtime behavior found to be missing only after evidence identifies the missing contract. Then rerun the same retail probe and preserve the archive.

Do not describe the loop as a proven queue bug, do not synthesize input, and do not increase the instruction budget again until the object state and hot path are instrumented. Continue to obey branch/CI safety rules.


## Static follow-up: retail object state and quit path — 2026-12-25

Further analysis of the verified retail PE32 executable resolves one of the previous open questions:

- IAT slot `0x004CC6B8` is `USER32.dll!PostQuitMessage` (confirmed by `objdump -p` import table).
- At `0x00442FBC`, after checking the selected slot object pointer in EDI, Recoil calls the slot object's vtable method at `+0x10`. If nonzero, it calls the owner object's vtable method at `+0xA8`, then calls `PostQuitMessage(0)`. This is a deliberate quit-request path, not a generic sleep call.
- The 16-slot lookup at `0x00443140` uses owner field `+0xC8` as an index and returns the selected pointer from `+0xD8 + index*4`; values outside [0,15] return null.
- Initialization at `0x00442C80` clears fields `+0xD0`, `+0xC4`, and `+0x144`, sets `+0xC8` to -1, and clears the 16 dword slot array beginning at `+0xD8`. This establishes a default unselected/empty state for this object layout.
- Another constructor-like path at `0x0040DA00` clears a different object's fields around `+0xC0..+0xDC`; do not conflate this layout with the `0x00442C80` owner object without proving the class relationship.
- Code at `0x00440DE52` (exact address `0x0040DE52`) writes `2` to `[ECX+0x144]` and copies a value into two other objects' `+0x144` fields. This is one candidate state-population path, but its caller/object identities still need to be traced.
- The 4M probe ends at `0x00442DA0`, before the conditional branch to `0x00442FBC`; it does not establish whether the quit path would be taken.

Next source/disassembly audit:
1. Trace the owner object's construction and initialization call chain around `0x00442C80` and the callers of the method beginning at `0x00442D00`.
2. Identify writes to `+0xC8`, `+0xD0`, `+0x144`, and the 16 pointer slots `+0xD8..+0x114` specifically for this object, distinguishing unrelated structures that reuse the same offsets.
3. Determine why the index starts at -1 and when it is set to a valid [0,15] slot. Follow the slot pointer's construction and vtable implementation at +0x10.
4. Trace the caller/registration path for the `+0x144` state value and determine what causes it to remain zero in the current run.
5. Only after the relevant object fields and branch outcome are observable, add a small opt-in runtime trace or guest-memory snapshot. Do not modify the user32 message queue and do not inject input yet.



## Follow-up static audit: owner-object initialization and idle-path semantics — 2026-12-25

Verified against the uploaded retail PE32 executable (SHA-256 `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`) with fresh `objdump -D -Mintel` output:

- **Corrected call identification:** IAT `0x004CC6B8` is `USER32!PostQuitMessage`. The call at `0x00442FDF` passes zero. It is reached only if the selected slot object exists, its vtable method at `+0x10` returns nonzero, and the owner object's vtable method at `+0xA8` returns to the caller. This is a conditional quit-request path, not the normal unconditional idle path.
- **Owner constructor:** `0x00442C70` clears the 16-slot array `[ESI+0xD8 .. +0x114]`, initializes `+0xC8=-1`, and clears `+0xD0`, `+0xC4`, and `+0x144`. A containing-object constructor at `0x0042DFA0` calls it with `ECX=ESI` at `0x0042DFC0`. This gives a concrete construction chain for this owner object.
- **Owner initialization/activation:** method `0x00442C10` checks a virtual method at owner vtable offset `+0xAC`. If that returns nonzero, it sets `[ESI+0xD0]=1`, clears `+0xD4`, and calls `0x00443160`. The latter starts by retrieving the selected slot through `0x00443140`, then allocates/builds a small record. If the initial virtual check returns zero, the method follows alternate virtual calls and does not set `+0xD0` in that path.
- **Slot lookup:** `0x00443140` reads index `+0xC8`; negative or >=16 returns null, otherwise it returns `[ECX+0xD8+index*4]`. The caller at `0x00442D7C` stores this in EDI.
- **Main polling method:** the function beginning at `0x00442D00` polls messages, calls MFC helper `0x0048AE70`, retrieves the selected slot, and tests `+0xD0`. If `+0xD0` is zero it follows the separate message-wait path at `0x00442FEA`; if nonzero it checks `+0x144`. When `+0x144` is zero, it reaches the conditional `PostQuitMessage(0)` path at `0x00442FBC`. When nonzero, it enters the state/record processing path from `0x00442DA6`.
- **MFC helper:** `0x0048AE70` reads global `0x0056AA28`; zero returns 0. If nonzero, it checks `0x0056AA40`; if that is nonzero it returns -1. Otherwise it proceeds through an indirect call at the MFC object's vtable offset `+0x64`. MFC initialization at `0x00489D00` sets `0x0056AA28=1` after successful setup; cleanup at `0x00489E10` clears it. This is MFC subsystem lifecycle state, not evidence of a broken Win32 message queue.
- **Candidate +0x144 writer:** `0x00440DE52` writes 2 to the object passed at `[EBP+0x10]` and copies EBX to two other objects' `+0x144` fields. This is a real writer, but object identity and its relationship to the owner instance from `0x00442C70` are not yet proven. Do not equate same offsets across objects.
- **Probe limit:** the 4M run stops at `0x00442DA0`, immediately before the conditional branch. It does not expose ESI, EDI, `+0xC8`, `+0xD0`, `+0x144`, or the selected slot value at that instant. No branch outcome can be inferred from final EAX alone.

Next work:
1. Trace the actual containing-object lifecycle from `0x0042DFA0` through `0x00442C70` and `0x00442C10`; determine which virtual implementation is selected at vtable offsets `+0xAC`, `+0xA8`, and the slot object's `+0x10`.
2. Audit all writes to owner `+0xC8`, `+0xD0`, slot array `+0xD8..+0x114`, and `+0x144`, proving object identity at each callsite. In particular, establish whether the 0x40DE52 writer touches this owner or a different structure.
3. Inspect existing runtime trace support before implementing anything. Prefer a bounded opt-in trace that records first N and then sparse samples at `0x00442D72`, `0x00442D7C`, `0x00442D83`, `0x00442D91`, `0x00442DA0`, and `0x00442FBC`; include ESI, EDI, slot index, selected pointer, `+0xD0`, `+0x144`, and MFC global `0x0056AA28`. No behavior changes.
4. Do not change PeekMessage/GetMessage semantics, synthesize input, or increase the instruction budget until the object state is observable.

The previous 4M probe evidence and its archive remain unchanged. No runtime source change or test result is claimed by this static audit.


## Bounded retail owner-state trace added — 2026-12-25

Source commit: `6a67a4733c740a340725260fa46b4a3057cd8371` — `debug: trace retail owner idle state [skip ci]`.

This is instrumentation-only in `runtime/src/cpu.rs`, gated by the existing `RECOIL_EIP_TRACE` environment variable. It extends the existing first-12-occurrences-per-EIP trace to include owner initialization and the idle-loop decision points:
`0x00442C70`, `0x00442C81`, `0x00442CC8`, `0x00442D00`, `0x00442D72`, `0x00442D75`, `0x00442D7A`, `0x00442D7C`, `0x00442D81`, `0x00442D83`, `0x00442D89`, `0x00442D91`, `0x00442D9B`, `0x00442D9E`, and `0x00442DA0`.

At those EIPs it now records the selected slot pointer computed from owner `+0xC8` and the 16-entry array at `+0xD8`, plus the selected object's vtable and vtable target at `+0x10`. Existing register and owner-field output includes ESI, EDI, `+0xC8`, `+0xD0`, and `+0x144`. The trace is bounded to 12 records per watched EIP and does not alter guest state or call behavior.

Validation status: source edit has been committed; **format/build/tests have not yet been run**. Do not describe this instrumentation as compiled or validated.

Next local validation on the user's branch:
1. `git pull --ff-only origin runtime/v0-bootstrap`
2. `cargo fmt --manifest-path runtime/Cargo.toml -- --check`
3. `cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime`
4. If those pass, run the existing retail boot probe with `RECOIL_EIP_TRACE=1` and a modest instruction budget (same retail input hashes; no input injection). Keep the output archive. The existing trace emits only the first 12 records per watched EIP, but other watched EIPs also produce records; inspect output size before increasing the budget.
5. Report the ESI owner pointer, index, selected slot, `+0xD0`, `+0x144`, and selected method target at the relevant loop EIPs. Do not infer the branch outcome from final EAX alone.

No CI should be triggered. Continue to preserve branch `runtime/v0-bootstrap`, avoid `main`, and keep `[skip ci]` on commits.


## User-local retail input discovery — 2026-12-25

The user located the retail executable and several candidate MFC42 DLLs on their CachyOS machine.

Confirmed Recoil executable path:
`/home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe`

Candidate MFC42 DLL paths found with a filesystem search:
- `/home/jaspreets/.local/share/wineprefixes/recoil/drive_c/windows/syswow64/mfc42.dll`
- `/home/jaspreets/.wine98/drive_c/windows/syswow64/mfc42.dll`
- `/home/jaspreets/Development/recoil-recomp/game/mfc42.dll`
- `/home/jaspreets/Recoil_Extract/msvc_dlls/mfc42.dll`
- `/mnt/9752ba4d-71c6-4c79-9f4f-15507e9fe930/Desktop/RE Recoil/RE cab/Msvc_DLLs/mfc42.dll`

The matching DLL must be selected by SHA-256, not filename or location. Expected retail DLL hash from previous controlled probes:
`f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1`

At handoff time, candidate hashes have **not yet been supplied or compared**, so the correct DLL path is not established. Next action: user runs `sha256sum` on all five candidates and shares output. Use only the candidate matching the expected hash for the controlled boot probe. Do not silently substitute a Wine-prefix copy or another build.

Once identified, the probe command will be:
`fish ./recoil-boot-probe.fish /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe <matching-MFC42-DLL-path> --max-steps 2000000`

No source changes, test results, or CI actions are associated with this input-discovery step.


## Retail MFC42 candidate hashes verified — 2026-12-25

The user supplied SHA-256 output for all five candidate DLL paths. **All five match** the expected retail hash:
`f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1`

Therefore any of the five paths is byte-identical to the DLL used by the previous controlled probes. Recommended convenient path for the next run:
`/home/jaspreets/Development/recoil-recomp/game/mfc42.dll`

Confirmed executable:
`/home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe`

Exact next command from repository root (Fish):
`fish ./recoil-boot-probe.fish /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe /home/jaspreets/Development/recoil-recomp/game/mfc42.dll --max-steps 2000000`

Before running the probe, pull branch `runtime/v0-bootstrap` and validate the new instrumentation:
`git pull --ff-only origin runtime/v0-bootstrap`
`cargo fmt --manifest-path runtime/Cargo.toml -- --check`
`cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime`

The probe script enables `RECOIL_EIP_TRACE` itself. It will build the release runtime unless `--no-build` is supplied. If validation passes, run the probe normally (without `--no-build`) and upload the resulting timestamped log directory as an archive. No need to copy DLLs; all five candidates are verified byte-identical. No CI.


## First bounded owner-state runtime trace — 2026-12-25 12:54 IST

Archive: user-provided `20261225-125452.tar.gz`.

Validation/evidence:
- Branch `runtime/v0-bootstrap`; HEAD `3cf0aa740144934b535557d978a75dfc81b0f710`.
- Exact retail inputs verified again: Recoil.exe SHA-256 `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`; MFC42.DLL SHA-256 `f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1`.
- Release build succeeded (exit 0), with 38 warnings and no errors. The archive does not contain `cargo fmt --check` or `cargo test` output; do not claim those were run/passed.
- Probe exited 0 but stopped because the 2,000,000 guest-instruction budget was exhausted. This is not a normal application exit.
- Framebuffer remains 1024x768, SHA-256 `25e66755fd5966682c6b14675255b417167fd2f40cfcc950d06221dee256db07`; menu trace still shows Game, Options, Help and the removal of Campaigns.

Runtime state, directly observed in the first 12 trace records:
- Owner object ESI = `0x004F3CA8`, vtable = `0x004D09E0`.
- At entry to the main poll routine (`0x00442D00`), `+0xC8=-1`, `+0xD0=0`, `+0x144=0`.
- By the empty-message poll path (`0x00442D72` onwards), `+0xD0=1`, while `+0xC8` remains `0xFFFFFFFF` and `+0x144` remains 0.
- At `0x00442D7C` / slot lookup `0x00443140`, index -1 is invalid; lookup returns EAX=0. At `0x00442D83`, EDI=0. The 16-slot array's first entry at `+0xD8` is also zero.
- At `0x00442D91`, EAX=1 is the result of `sete cl` / subsequent test setup; do not treat it as a general application state code. `+0x144` is still zero.
- At `0x00442DA0`, the branch condition is true and execution reaches `0x00442FBC`; EDI is zero there, so the code returns to the message poll loop without calling the slot object's virtual method or requesting quit.
- Therefore the observed loop is explained by a concrete owner state: owner active (`+0xD0=1)), no selected slot (`+0xC8=-1)), no selected slot pointer, and `+0x144=0`. This is not evidence of a broken Win32 message queue. It does not yet establish why the slot index remains -1 or which startup/registration path should set it.

Important trace instrumentation note:
- Existing bounded `RECOIL_EIP_TRACE` records show the owner state, selected slot, slot vtable, and +0x10 method target. The new slot lookup trace correctly avoids dereferencing an invalid index.
- The trace currently does not watch the owner activation method `0x00442C10` or the owner constructor entry `0x00442C70` (the latter did not appear in the run). Add those specific addresses plus the vtable callback targets to the watch list only if needed; no broad trace expansion.

Next research:
1. Audit every retail write to owner `+0xC8` and the slot array `+0xD8..+0x114`, then prove which writes target the object at `0x004F3CA8` (or its constructor/caller chain). The decisive missing transition is from index -1 to a valid [0,15] index, or a different owner initialization path if this object is not expected to select a slot during boot.
2. Inspect the virtual target actually called by `0x00442C10` at owner vtable `+0xAC`; determine why activation sets `+0xD0=1` while the selected slot remains unassigned.
3. Trace constructor/registration code and callers that populate the slot array. Do not assume that another object's +0x144 writer or matching field offsets belong to this owner.
4. Add narrowly targeted write tracing only if static xrefs cannot prove the owner-specific writer. Preserve bounded output and do not alter message queue behaviour or synthesize input.
5. No need to increase the instruction budget yet; this 2M run already captures the decisive stable state.

No gameplay claim: this remains a rendered retail startup/menu state, not proven interactive gameplay. No CI.


## Retail slot-index dataflow and next trace points — 2026-12-25

A fresh static disassembly of the verified retail executable (same SHA-256 recorded above) reveals where this owner object's slot index can change:

- In the owner poll routine at `0x00442D00`, the no-message path reaches `0x00442D72`, MFC helper `0x0048AE70`, and slot lookup `0x00443140`. It then observes the current owner fields.
- The event-processing path begins after the owner state `+0x144` is nonzero and reaches event-type dispatch around `0x00442DC9`–`0x00442DD7`.
- One event case at `0x00442E3A) reads a payload object from the event record, validates it, and can use the current selected slot. Another case at `0x00442E97) clears the current slot pointer and decrements the index.
- A registration/add-slot path at `0x00442E3A)–`0x00442E95` can increment `[ESI+0xC8]` at `0x00442E6D` and store an object pointer into `[ESI+index*4+0xD8]` at `0x00442E8E`. This is the direct owner-specific index/slot population path in this function.
- The trace did not hit any of these event-processing addresses in the 2M run. Therefore the current evidence says the owner remains at index -1 because no qualifying event reached this registration path during the observed run. It does not yet tell us whether the event should have been generated during startup, requires user input, or is intentionally deferred until later.

Instrumentation-only follow-up commit: `e2948c0a20bc7bb7c99a2a7360afd73e7fb5ca16` — `debug: trace retail event slot transitions [skip ci]`. It adds the event dispatch, slot increment/store, removal, and state-transition EIPs (`0x00442E3A`, `0x00442E45`, `0x00442E63`, `0x00442E6D`, `0x00442E70`, `0x00442E85`, `0x00442E8E`, `0x00442E97`, `0x00442EA2`, `0x00442EB1`, `0x00442EC6`, `0x00442EDC`, `0x00442EE2`, `0x00442EF6`, `0x00442F01`, `0x00442F11`, `0x00442F28`, `0x00442F3A`, and `0x00442FBC`) to the existing bounded `RECOIL_EIP_TRACE` list. These records reuse the existing owner/register/slot field output. This commit has not yet been locally built or tested.

Next probe should use the same exact retail inputs and a 2M budget initially. Inspect whether any new event-path addresses are reached, and whether `+0xC8` transitions from -1 and a slot pointer is stored. If none are reached, investigate which actual Win32/MFC message or initialization callback is supposed to enqueue/dispatch the event; do not synthesize one. Do not infer that user input is required without tracing event creation/callers.

## Retail event-slot probe and producer audit — 2026-12-25 13:01 IST

### Latest controlled probe

Evidence archive: user-supplied `20261225-130112.zip`.

- Branch: `runtime/v0-bootstrap`
- HEAD: `629769dad2516a8cddb9ce05c42f3b705615413a`
- Exact retail inputs verified:
  - Recoil.exe SHA-256: `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`
  - MFC42.DLL SHA-256: `f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1`
- Build exit code 0; probe command exit code 0.
- Probe stopped at its 2,000,000 guest-instruction budget. This is not a normal application exit.
- Framebuffer remains 1024x768; SHA-256 `25e66755fd5966682c6b14675255b417167fd2f40cfcc950d06221dee256db07`.
- Worktree tracked state clean and synced with origin; only timestamped probe artifacts are untracked.
- The full runtime test suite and fmt check were run immediately before this probe: 638 passed, 0 failed, 0 ignored; fmt check passed. Compiler emitted 39 warnings, including unreachable-pattern warnings in CPU trace matching. These validation results are from the user's pasted terminal log, not from the probe archive itself.

### Event trace result

The newly watched registration/removal addresses did not appear in the boot-probe trace:
`0x00442E3A`, `0x00442E45`, `0x00442E63`, `0x00442E6D`, `0x00442E70`, `0x00442E85`, `0x00442E8E`, `0x00442E97`, `0x00442EA2`, `0x00442EB1`, `0x00442EC6`, `0x00442EDC`, `0x00442EE2`, `0x00442EF6`, `0x00442F01`, `0x00442F11`, `0x00442F28`, and `0x00442F3A`.

The bounded trace hit `0x00442FBC` 12 times. Every captured sample had:
- ESI owner = `0x004F3CA8`, vtable = `0x004D09E0`
- EDI = 0; selected slot = 0
- owner `+0xC8 = 0xFFFFFFFF` (-1)
- owner `+0xD0 = 1`
- owner `+0x144 = 0`
- first slot `+0xD8 = 0`

Thus the new trace confirms the same stable idle/empty-slot state. It does not establish why a registration event is absent or whether one should occur before user interaction. Do not label this a message-queue defect.

### Fresh static audit of the verified retail Recoil.exe

A fresh `objdump -D -Mintel` audit was performed against the uploaded executable with the SHA-256 above.

1. **Containing-object constructor chain:** `0x0042DFA0` calls owner initializer/constructor `0x00442C70` at `0x0042DFC0`. It later installs owner vtable `0x004D09E0` at `0x0042E043`. This matches the runtime owner vtable observed at ESI `0x004F3CA8`.
2. **Owner initialization call chain:** `0x0042E490` calls `0x00442C10` at `0x0042E4AD`. The owner vtable's `+0xAC` entry is `0x0042E220` (vtable base `0x004D09E0`, entry address `0x004D0A8C`). `0x00442C10` invokes that virtual method and, when it returns nonzero, sets owner `+0xD0=1`, clears `+0xD4`, and calls `0x00443160`. The observed `+0xD0=1` is therefore consistent with the activation branch having succeeded; it is not evidence that slot registration succeeded.
3. **Registration is event-driven in the poll routine:** at `0x00442D00`, event type 2 dispatches to `0x00442E3A`. That case reads an event payload, obtains the currently selected slot, calls slot/payload virtual methods, and on a successful predicate increments owner `+0xC8` at `0x00442E6D`, then stores the payload object into `[ESI + index*4 + 0xD8]` at `0x00442E8E`. Event type 1 dispatches to `0x00442E97`, clears the current slot, and decrements the index. These paths are not reached in the latest probe.
4. **The pending-event field:** after event-type handling, the poll routine advances its event cursor and decrements owner `+0x144` at `0x00442EF6`; the subsequent branch handles the empty count. The current trace sees `+0x144=0`, so no pending event record is processed.
5. **Do not conflate same-offset objects:** the separate writer at `0x00440DE52` writes `+0x144` on three pointer arguments from its own stack frame. The static listing alone does not prove those arguments include owner `0x004F3CA8`. The observed trace also reports a distinct manager-like pointer `0x004F3E48` at owner `+0xC4`-related diagnostics, while owner `+0xC4` itself is zero. Treat the objects separately until the caller and pointer identity are proven.
6. **Owner vtable detail:** entry `+0xAC` resolves to `0x0042E220`; entry `+0xA8` resolves to `0x00442A10`. The latter reads and clears the receiver's `+0xD0` field. Do not infer the slot object's `+0x10` target; no slot object is selected in the observed run.

### Next work — continue producer-side audit

Do not increase the instruction budget or change runtime/message behavior yet.

1. Trace the containing object's actual lifecycle from `0x0042DFA0` through the call to `0x00442C70`, then the `0x0042E490 -> 0x00442C10` activation call. Determine which objects are passed as `this` and how the runtime owner at `0x004F3CA8` relates to the containing object.
2. Follow `0x0042E220` and its call to `0x00442A50`; identify whether it constructs/registers the event producer or only performs unrelated initialization.
3. Trace all callers and dataflow into the writer at `0x00440DE52` and its sibling at `0x00440DFB8`. Prove whether any of their three `+0x144` targets can be the owner instance or its event-manager object.
4. Resolve the object rooted at `0x004F3E48`, its vtable/callback `0x0042E0F0`, and the relationship to the owner. Keep this distinct from owner `+0xC4` until pointer provenance is established.
5. Identify how the event record queue at owner offsets `+0x11C` through `+0x144` is populated. Follow writers of the event buffer, cursor `+0x124`, and count `+0x144`; establish the exact producer call path and event type before considering any runtime fix.
6. Only add a bounded write trace if static xrefs and caller analysis cannot prove pointer identity. No synthetic events, input injection, queue semantic changes, or speculative field writes.

No source implementation change was made during this audit. No gameplay claim is supported. Preserve all untracked probe archives/logs. Continue only on `runtime/v0-bootstrap`; never touch `main`; no reset/rebase/force push; no CI before 2027-01-01; all commits end in `[skip ci]`.

## Producer-side static trace — owner, global payload object, and event queue — 2026-12-25

Source: uploaded retail `Recoil.exe`, SHA-256 verified as `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`. Fresh disassembly with `objdump -D -Mintel`.

### Strongly established relationship

The global object at `0x004F3E48` is explicitly passed as an event payload to the owner at `0x004F3CA8` through the retail event-enqueue routine `0x00443160`:

- `0x00419800`: pushes zero, pushes `0x004F3E48`, loads ECX with `0x004F3CA8`, and calls `0x00443160`.
- `0x00434504`–`0x0043451A`: clears global `0x004F3E84`, loads ECX with `0x004F3CA8`, pushes zero and `0x004F3E48`, then calls `0x00443160`.
- These are two separate producer call sites targeting the same owner and payload object. This proves the relationship in the retail binary; it is no longer merely an offset-based hypothesis.

### Event queue layout and enqueue behavior

`0x00443160` is not the selected-slot registration function. It is an event-record enqueue routine for the owner:

1. Calls `0x00443140` to obtain the currently selected slot (owner `+0xC8` indexes the pointer array at `+0xD8`).
2. Allocates a 16-byte record and initializes:
   - record `+0x00 = 0`
   - record `+0x04 = 3` (event type 3)
   - record `+0x08 = first stack argument` (the payload pointer, `0x004F3E48` at both identified callers)
   - record `+0x0C = second stack argument` (zero at both identified callers)
3. Uses owner fields beginning at `+0x118) as queue/buffer state. The pending count is owner `+0x144`; the enqueue path increments it at `0x0044332E`–`0x00443303` (see full routine around `0x00443160) for growth/copy branches) and stores the record pointer into the queue storage.
4. If the owner already has pending records, the routine follows its buffer-growth/append path rather than overwriting the current record.

Important correction: the two confirmed callers enqueue **event type 3**, not the event type 2 registration path at `0x00442E3A`. Event type 2 is the separate branch that can increment `+0xC8` and populate a slot. Do not conflate queue insertion with slot registration.

### Consumer semantics

At `0x00442D00`, the owner poll loop reads the queue record at owner `+0x11C), obtains its type from record `+0x04), and dispatches:
- type 1 to `0x00442E97) (slot removal path),
- type 2 to `0x00442E3A) (slot registration path),
- type 3 to `0x00442DDD) (generic payload/event path).

For type 3, if a selected slot exists, its vtable method at `+0x18) is called. Then owner `+0xC8) is clamped into [0,15], the payload object's vtable method at `+0x0C) is called, and when that method returns zero the selected slot's corresponding method is called. The record cursor advances and owner `+0x144) is decremented. Therefore event type 3 is not itself the slot-registration operation.

### What this says about the latest probe

The latest 2M probe showed owner `0x004F3CA8` with `+0x144=0`, `+0xC8=-1`, and no selected slot. The new static xrefs prove that retail code has producer paths capable of enqueuing records for this owner, but the probe did not execute either identified producer call site (no runtime trace at these addresses was captured). Consequently:
- It is proven that `0x004F3E48` is used as an event payload for owner `0x004F3CA8`.
- It is proven that the two call sites enqueue type-3 records.
- It is **not** proven that these producer paths should execute during the observed boot/splash state.
- It is **not** proven that they are responsible for type-2 slot registration.
- It is **not** proven that the current runtime loses events or mishandles the event buffer.

### +0x144 writer correction

The earlier `0x00440DE52` and `0x0040DFB8` writes are in a multi-object initialization/setup routine. They write event count/state value 2 into three object pointers supplied through the routine's argument/descriptor data. The routine is not yet tied to owner `0x004F3CA8`; the two proven producer paths above instead call `0x00443160` directly, which appends event records and updates the owner queue state. Keep the setup routine's three target objects distinct until the caller supplies their identities.

### Next audit — prove producer reachability and event-type-2 origin

1. Find the vtable/callback references to `0x00419800` and establish when that callback is registered/invoked. It uses owner `0x004F3CA8` and payload `0x004F3E48`.
2. Trace the caller/dispatch context for `0x00434504)–`0x0043451A`; identify the object/event type represented by the source structure consumed by `0x004344B0).
3. Audit all callers of `0x00443160` and classify their payload/type arguments. Search for any producer that enqueues record type 2; that is the relevant slot-registration trigger.
4. Resolve the global payload object's constructor/vtable at `0x004F3E48` and the writes to its fields, including the relationship of `0x004F3E84` (cleared by the `0x00434504` caller).
5. If dynamic proof is needed, add bounded, opt-in traces at `0x00419800`, `0x00434504), `0x0043451A), `0x00443160), and the event consumer dispatch. Record owner, payload, record type, count before/after, and call stack/return address where the runtime supports it. Do not change queue semantics or synthesize events.

No runtime implementation change was made. No CI. Preserve branch `runtime/v0-bootstrap`, never touch `main`, preserve local changes, no reset/rebase/force push, and all commits end in `[skip ci]`.

## Follow-up: correct classification of 0x00443650 and vtable evidence — 2026-12-25

Source: uploaded retail `Recoil.exe`, SHA-256 `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`. PE32 section mapping was read from the executable's section table; do not map raw offsets to VAs by adding the image base.

### Correction to the previous lead

The earlier description of `0x00443650` as a possible separate registration interface was too speculative. Its body is:

- Calls `0x00443140` to retrieve the currently selected slot from the owner.
- Loads two stack arguments into EDI and EBX.
- Calls helper `0x004A26B0` with those arguments.
- If a selected slot exists, invokes that slot object's vtable method at `+0x24`, passing the two arguments.
- Returns the selected slot pointer (or zero) and uses `ret 8`.

The function itself does not enqueue a record, increment owner `+0xC8`, or write the slot array. It is a selected-slot operation, not evidence of a type-2 registration producer. Do not use it as the registration explanation.

### Vtable reference

The owner vtable installed by constructor `0x0042DFA0` is `0x004D09E0`. The pointer to `0x00443650` occurs at `0x004D0A94`, which is vtable offset `+0xB4` from that owner vtable. This ties `0x00443650` to the owner object's virtual interface. A second pointer occurrence is at `0x004D20D4`; its owning object/class is not established here.

Separately, the PE-correct mapping for the data pointer table containing `0x00419800` is VA `0x004CF0E0`, raw file offset `0x000CDEE0` in `.rdata`. Its first dword is `0x00419800`; following entries include `0x00404E80`, `0x004B5630`, and `0x004B5860`. This is vtable-shaped data, but no constructor/vptr assignment or callback registration for that table has yet been proven. Do not claim the callback's owning class from this table alone.

### Confirmed call-site inventory update

A direct relative-CALL scan of the executable's `.text` section found these direct callers of `0x00443160`:
`0x004091A5`, `0x004093F5`, `0x0041577B`, `0x00419035`, `0x0041980F`, `0x00419841`, `0x0041A17B`, `0x0041BE7C`, `0x0041C555`, `0x0042EAD5`, `0x0042EAF4`, `0x0042EC97`, `0x0042EE8F`, `0x004332FA`, `0x004334D5`, `0x0043451A`, `0x00435C59`, and `0x00442C5E`.

A direct relative-CALL scan found these callers of the type-1 producer `0x004434B0`:
`0x004070EA`, `0x00407107`, `0x0040916A`, `0x0040918A`, `0x004093DA`, `0x00409405`, `0x0040C703`, `0x00414FAA`, `0x00415754`, `0x00415760`, `0x0041A16A`, `0x0041A724`, `0x0041C538`, `0x0041C544`, `0x004353C2`, `0x00435B72`, `0x00435B99`, `0x00435BD1`, `0x00435BDD`, `0x00435C04`, `0x00435C10`, `0x00435C48`, and `0x00435C6C`.

No direct relative-CALL sites to `0x00443650` or `0x00419800` were found; both appear as function-pointer data. This is expected for virtual callbacks and means their invocation paths must be traced through the relevant vtable/object setup, not by searching only direct CALL instructions.

### Next research priority

1. Classify all `0x00443160` call sites by pushed payload and second argument; determine which, if any, build event type 2 (the record type is currently hard-coded to 3 in the audited routine, so verify whether other producers allocate records independently).
2. Audit all direct callers of `0x004434B0` and determine whether the event-type-1 producer is ever passed a target owner other than `0x004F3CA8`.
3. Identify the constructor/vptr assignment for the table at `0x004CF0E0` and trace the callback `0x00419800` registration/invocation.
4. Trace writes to owner `+0xC8` and `+0xD8..+0x114` globally, proving the receiver is the instance at `0x004F3CA8`; do not infer from matching offsets.
5. Do not patch runtime event semantics, inject messages, or synthesize registration events until the retail producer and lifecycle are proven.

No runtime source change, probe, build, or test was performed in this follow-up. Existing latest controlled probe remains the 2M-instruction run documented above; it stopped at the instruction budget and proves splash/menu rendering, not gameplay. Preserve all branch constraints: only `runtime/v0-bootstrap`; no `main`; no reset/rebase/force push; no CI before 2027-01-01; every commit message ends `[skip ci]`.

## Critical correction: retail event-type-2 producer found — 2026-12-25

Source: uploaded retail `Recoil.exe`; SHA-256 verified as `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`. Fresh PE32 disassembly and a direct relative-CALL scan of the `.text` section.

### The missing producer is `0x00443310`

The prior handoff left event type 2's origin unresolved and suggested it might be created by an independent record allocator. That was incomplete: the executable contains a sibling queue-enqueue routine at `0x00443310` that explicitly constructs a type-2 record.

Its entry and record initialization are unambiguous:

- Saves ECX as owner/manager in ESI.
- Calls `0x00443140` to retrieve the currently selected slot.
- Allocates a 16-byte record.
- Writes record `+0x00 = 0`, `+0x04 = 2`, `+0x08 = first stack argument`, `+0x0C = second stack argument`.
- Appends the record to the same owner queue state rooted at owner `+0x118), increments owner `+0x144), and invokes the selected object's vtable `+0x14` callback when present.
- Returns the selected object pointer and uses `ret 8`.

This is structurally parallel to `0x00443160` (type 3) and `0x004434B0` (type 1). The type-2 producer is not a theoretical alternative path; it is a dedicated retail routine.

### Direct callers and payloads

A direct relative-CALL scan found 11 call sites to `0x00443310`. Every inspected call site explicitly loads ECX with owner global `0x004F3CA8`, pushes a zero second argument, and pushes the following payload pointer:

| Call site | Payload | Additional observed setup |
|---|---|---|
| `0x0040711C` | `0x004E5CE8` | Direct enqueue |
| `0x00408FFC` | `0x004E5DD0` | Direct enqueue |
| `0x00409B0C` | `0x004E5DE0` | Direct enqueue |
| `0x0040BDAC` | `0x004E5DF0` | Direct enqueue |
| `0x0040D1CC` | `0x004E5E08` | Direct enqueue |
| `0x00415662` | `0x004EDC58` | Stores incoming ECX at `0x004EDC64` first |
| `0x004159BC` | `0x004EDC48` | Direct enqueue |
| `0x0041AD92` | `0x004F32A0` | Stores incoming ECX at `0x004F32A8` first |
| `0x0041C6CC` | `0x004F32C8` | Direct enqueue |
| `0x00435F78` | `0x004F3FB0` | Stores incoming ESI at `0x004F3FC0`; sets `0x004F3FB8=1` |
| `0x00435FBE` | `0x004F3FB0` | Stores incoming ESI at `0x004F3FC4`; conditionally sets `0x004F3FC0=1`; sets `0x004F3FB8=0` |

This establishes the owner identity for these 11 direct call sites: ECX is explicitly set to `0x004F3CA8` at each call. It also proves that the retail binary has multiple type-2 producer paths, including several stateful global payload objects.

### Implication for the boot-probe state

The previous 2M probe showed owner `0x004F3CA8` with `+0xC8=-1), `+0xD0=1), and `+0x144=0). The type-2 consumer branch at `0x00442E3A` was not reached in that probe. We can now state more precisely:

- The retail executable has an explicit type-2 queue producer (`0x00443310`).
- Its known direct callers enqueue type-2 records into the exact owner observed by the probe.
- Those producer call sites were not shown as executed by the existing bounded probe trace.
- Therefore the unresolved question is now producer reachability/lifecycle during the observed startup phase, not whether a type-2 producer exists.
- Do not synthesize one or change queue behavior. Determine which payload producer should execute in the boot path and whether the relevant callback/object initialization has happened.

### Revised next audit

1. Identify the constructors/vtables and field initialization for payload objects at `0x004E5CE8`, `0x004E5DD0`, `0x004E5DE0`, `0x004E5DF0`, `0x004E5E08`, `0x004EDC58`, `0x004EDC48`, `0x004F32A0`, `0x004F32C8), and `0x004F3FB0`.
2. Trace each caller's containing function and lifecycle trigger; distinguish startup registration from later UI/input/state transitions.
3. Trace the type-2 consumer's virtual calls at `0x00442E3A)–`0x00442E95` and match their expected payload vtable methods against those objects.
4. Add a bounded probe trace at `0x00443310` and the 11 call sites only if a fresh controlled probe is needed; log owner, payload, second argument, return address, pending count before/after, and consumer dispatch.
5. Keep all runtime semantics unchanged until the retail lifecycle and expected startup producer are proven.

No runtime source change, build, test, or new probe was performed in this audit. This finding corrects the previous “event type 2 origin unresolved” status. All existing branch rules remain in force: only `runtime/v0-bootstrap`; never touch `main`; no reset/rebase/force push; no CI before 2027-01-01; every commit message ends `[skip ci]`.

## Verified type-2 event producer and corrected caller inventory — 2026-12-25

Source: uploaded `/mnt/data/Recoil.exe`; SHA-256 verified as `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`. Fresh GNU objdump disassembly with Intel syntax.

### Confirmed producer: `0x00443310`

Disassembly of `0x00443310` confirms it is a distinct event-record enqueue routine whose event type is hard-coded to **2**:

- Saves incoming ECX as the owner/manager pointer in ESI.
- Calls `0x00443140` to retrieve the currently selected slot.
- Allocates a 16-byte event record.
- Writes record `+0x00 = 0`, `+0x04 = 2`, `+0x08 = first stack argument`, and `+0x0C = second stack argument`.
- Appends the record to the same queue structure rooted at owner `+0x118), updates queue cursor/storage state, and increments pending count at owner `+0x144`.
- Invokes a virtual method at `[selected_slot_vtable + 0x08]` after the queue insertion path.
- Returns with `ret 8`.

This is the missing type-2 producer corresponding to the consumer's registration branch at `0x00442E3A`. The function body and event-type field are directly confirmed. The consumer still needs to be traced with actual type-2 records to establish the full registration lifecycle.

### All 11 direct callers and their visible arguments

A full disassembly scan found exactly these direct relative-CALL sites to `0x00443310`:

| Call site | Owner setup | First argument | Second argument |
|---|---|---|---|
| `0x0040711C` | ECX = `0x004F3CA8` | `0x004E5CE8` | 0 |
| `0x00408FFC` | ECX = `0x004F3CA8` | `0x004E5DD0` | 0 |
| `0x00409B0C` | ECX = `0x004F3CA8` | `0x004E5DE0` | 0 |
| `0x0040BDAC` | ECX = `0x004F3CA8` | `0x004E5DF0` | 0 |
| `0x0040D1CC` | ECX = `0x004F3CA8` | `0x004E5E08` | 0 |
| `0x00415662` | ECX = `0x004F3CA8` | `0x004EDC58` | 0 |
| `0x004159BC` | ECX = `0x004F3CA8` | `0x004EDC48` | 0 |
| `0x0041AD92` | ECX = `0x004F3CA8` | `0x004F32A0` | 0 |
| `0x0041C6CC` | ECX = `0x004F3CA8` | `0x004F32C8` | 0 |
| `0x00435F78` | ECX = `0x004F3CA8` | `0x004F3FB0` | 0 |
| `0x00435FBE` | ECX = `0x004F3CA8` | `0x004F3FB0` | 0 |

All 11 sites explicitly load ECX with the same owner global `0x004F3CA8` before calling the producer. Thus, unlike the earlier type-1/type-3 producer discussion, the type-2 call-site receiver identity is directly established for every direct caller found by the scan. Each caller passes zero as the second argument.

### Initial caller interpretation (limited to visible code)

- `0x00407110` is a short wrapper that queues payload `0x004E5CE8`, then returns 1.
- `0x00408FF0`, `0x00409B00`, `0x0040BDA0`, and `0x0040D1C0` are similarly small wrappers for payloads `0x004E5DD0`, `0x004E5DE0`, `0x004E5DF0`, and `0x004E5E08`.
- `0x00415650) stores incoming ECX at global `0x004EDC64`, then queues `0x004EDC58`.
- `0x004159B0) queues `0x004EDC48`.
- `0x0041AD80) stores incoming ECX at global `0x004F32A8), then queues `0x004F32A0`.
- `0x0041C6C0) queues `0x004F32C8`.
- `0x00435F50) and `0x00435F80) queue `0x004F3FB0) after different predicates involving helpers `0x00414B90) and `0x00414B60). The former stores the incoming object at `0x004F3FC0) and sets `0x004F3FB8=1); the latter updates `0x004F3FC4) and may set `0x004F3FC0=1), then sets `0x004F3FB8=0).

These are call-site observations only. Payload class identities, constructors, vtables, and the semantic reason each producer is invoked remain to be established. Do not label any of these payloads as a specific screen or mission object based only on address.

### Updated interpretation

The previous uncertainty about whether retail code has a type-2 enqueue producer is resolved: it does. The remaining question is reachability and lifecycle. The latest recorded 2M probe did not hit the type-2 consumer branch, but that probe's trace predates any targeted tracing of these 11 producer call sites. It therefore does not prove these producers are absent in all startup states or that the runtime loses their events.

### Next work

1. Resolve constructors/vtables and initialization paths for payload globals `0x004E5CE8`, `0x004E5DD0`, `0x004E5DE0`, `0x004E5DF0`, `0x004E5E08`, `0x004EDC58`, `0x004EDC48`, `0x004F32A0`, `0x004F32C8`, and `0x004F3FB0`.
2. Trace the call chains leading to each of the 11 producer call sites; distinguish startup callbacks from later interaction/mission lifecycle callbacks.
3. Add bounded, opt-in traces at the 11 producer sites, `0x00443310), and consumer `0x00442E3A). Record caller EIP, owner, payload, queue count before/after, and whether the consumer accepts the payload.
4. Compare the trace with the same controlled retail inputs and instruction budget before increasing the budget.
5. Do not synthesize type-2 records or modify runtime queue semantics until producer reachability and payload validation are understood.

No runtime source, build, test, or new probe was changed or executed during this audit. The existing probe evidence remains the 2M-instruction budget-limited splash/menu run, not gameplay. Repository rules remain unchanged: only `runtime/v0-bootstrap`; never touch `main`; preserve local changes; no reset/rebase/force push; no CI before 2027-01-01; all commit messages end `[skip ci]`.

## Latest message-pump audit — 2026-12-25 14:31 IST

Read-only inspection of current `runtime/src/dispatch.rs` at the pre-update branch checkpoint `cbf3b82225a8ab615232d93be17dc67096bd0d48`. PeekMessage filters the FIFO guest queue and returns zero when no matching message exists; repeated PeekMessage polling in the 2M retail probe is therefore not, by itself, a queue bug. DispatchMessage resolves the HWND procedure and calls it in guest context. Confirmed gaps: GetMessage errors instead of waiting on an empty queue, WM_QUIT's special GetMessage return contract is not implemented, and TranslateMessage is an unconditional zero-return stub. The probe does not yet show these gaps are reached or causal. Next: focused tests and bounded trace of the exact PeekMessage caller/arguments/return and dispatch path. No source change, build, test, or probe was performed. Full details are in the C/D and D continuation appendices. All branch/CI safety rules remain unchanged.

## Follow-up message-pump test audit — 2026-12-25

A second read-only pass at prior HEAD `627465e` found existing tests for startup-message seeding and provider registration, but no direct tests of the PeekMessage/GetMessage/TranslateMessage/DispatchMessage provider branches. One concrete mismatch is visible: the shared provider returns 1 for any dequeued record, including WM_QUIT, whereas GetMessage must return 0 for WM_QUIT. This is not yet shown to be reached by the splash probe. Empty-queue GetMessage needs a real wait/yield model, not a fabricated return or busy loop. Next: provider-level tests for PM_NOREMOVE/PM_REMOVE, filters/thread messages, WM_QUIT, and DispatchMessage argument forwarding. TranslateMessage remains an explicit gap. No source changes or validation runs. Detailed analysis appended to both C/D continuation documents.

## Message-pump blocking boundary follow-up — 2026-12-25

Read-only audit at prior HEAD `02f760c` confirms GetMessage and WaitMessage both fail when they would need to block; WaitMessage explicitly reports that the headless runtime has no asynchronous event source. This points to a shared architectural dependency: a correct fix needs a guest suspend/yield + real event wakeup contract, not a busy loop or fabricated input. PeekMessage's empty-queue zero is normal. GetMessage's WM_QUIT return is a concrete mismatch (currently returns 1 for all dequeued records; should return 0 for WM_QUIT). DispatchMessage forwards `[hwnd, message, wparam, lparam]` to the registered guest WndProc and rejects synthetic procedure addresses. No source/build/test/probe changes. Detailed notes and safe sequence appended to C/D and D continuation docs.

## Correction: GetMessage/WaitMessage idle is a typed run-loop stop — 2026-12-25

Read-only inspection of `Cpu::run_with_dispatch_until` shows that the provider's empty-queue GetMessage and unavailable WaitMessage errors are caught by the outer CPU loop and converted into `StopReason::MessageQueueEmpty` and `StopReason::WaitMessageIdle`. The runner returns at this deliberate headless pause boundary; it does not busy-spin or crash. No automatic resume exists because no host event source/wakeup is wired in. Future work should inspect runner callers and object lifetimes to determine whether a persistent runtime session can resume after real host events. This corrects earlier handoff wording that implied an uncaught runtime error. WM_QUIT return mismatch and TranslateMessage stub remain. No source/build/test/probe changes; details in C/D and D continuation docs.


## TSS write-atomicity gate — verified at current branch HEAD 5ec6736 — 2026-12-25

The previously flagged `task_state_write_preflights_all_pages_before_mutating_first_page` failure is no longer open at the current branch checkpoint. Source inspection confirms `write_task_state32` and `write_task_state16` build the complete set of architecturally dynamic TSS write regions and pass them to `write_linear_regions_for_access`. That helper translates every page and validates every backing range before committing any chunk. Static TSS fields remain excluded from the outgoing save.

Fresh user-supplied validation log `Pasted text(20261225-072909).txt` records both `task_state_write_preflights_all_pages_before_mutating_first_page` and `task_state16_write_preflights_all_pages_before_mutating_first_page` as passing. The same full runtime suite reports **638 passed, 0 failed**. The task-switch-focused run reports **19 passed, 0 failed**; the release build completed successfully (32 compiler warnings). These are user-run results from the supplied logs, not commands run by this assistant. No test expectation was weakened.

No production source change was needed in this pass: the preflight implementation and both regressions are already present and green at the current branch. Keep the older failure note as historical context, but do not list it as an outstanding defect. Do not infer that all task switching is fully validated beyond the covered suite.


## Experimental Level 1 route added — 2026-12-25

The branch now contains a dedicated local experiment script:
`runtime/tools/recoil_level1_experiment.fish`.

It uses the existing opt-in guest WM_COMMAND queue harness to drive:
1. Game → Start: command `0x0068`, retail handler `0x00430740`.
2. C1: Island Storm: command `0x9c55`, retail handler `0x00431270`, gated until screen object `0x004f3e70` is the active top screen and the manager event queue has drained.

The second command is not sent early. Both commands travel through the guest message queue and registered WndProc; no handler is called directly and no screen-manager globals are forced. The probe uses guest path `C:\\Recoil\\Recoil.exe`, enables EIP/MFC/manager/AVI traces, saves a framebuffer, and is bounded to 100M instructions / 45 minutes. The script runs cargo test and release build first and stops if either fails.

Commits:
- `2fb5599a4030e25a704e40143c3c82937ac3827c` — add gated retail Level 1 experiment script.
- `19970e8a5335cace8cc478177f5186dc24ae4a16` — document route, evidence requirements and limits.

**Not yet executed locally.** This is a test harness/route experiment, not a completed interactive menu or proof of gameplay. The target path is retail Single Player → C1: Island Storm → campaign/game screen → Level 1. Validate actual transitions and framebuffer from the uploaded run before claiming mission boot. If the game-screen callback is reached but the scene does not render, use the trace to identify the next missing API/resource; do not fake AVI success or force manager state.

Run:
```fish
cd ~/Desktop/HW/reco-recomp
git pull --ff-only origin runtime/v0-bootstrap
fish runtime/tools/recoil_level1_experiment.fish
```

Upload the full `~/recoil-level1-experiment-<timestamp>/` directory. Continue only on `runtime/v0-bootstrap`; never touch `main`; preserve local changes; no reset/rebase/force push; no CI before 2027-01-01; every commit message must end `[skip ci]`.


### Level 1 experiment diagnostics follow-up — 2026-12-25

The Level 1 experiment script was expanded after reviewing current DirectInput and resource handling:
- enables `RECOIL_DINPUT_TRACE`, `RECOIL_MENU_TRACE`, and `RECOIL_WINDOW_TRACE` in addition to EIP/MFC/manager/AVI tracing;
- logs presence/absence of `fmv.zrd`, `Video/zipperlogo.avi`, `Video/intro_01.avi`, `zbd/image.zbd`, `zbd/m1/gamez.zbd`, and `zbd/m1/zrdr.zbd` (informational only; no hard abort);
- expands the final grep summary to include DirectInput, window creation and menu events.

Important: DirectInput currently has a minimal guest provider. It can create interfaces/devices and tracks acquire/unacquire, but `GetDeviceState` returns zero-filled state and `GetDeviceData` reports zero events. No physical host input bridge exists yet. Do not call the experiment playable based on device creation. First inspect the trace to determine whether Level 1 transition/rendering is blocked before input, then implement a narrowly scoped host-input bridge only if the guest actually reaches and needs it.

New commits:
- `6f41692bccf68088aad4a46cb7fef3b1af8af115` — add Level 1 asset preflight and wider trace summary.
- `63badc50eae84824476e239685620f1975932719` — enable DirectInput/menu/window traces.
- `6b976bc03297d664563de5d2ef0cec38852d88cf` — document diagnostic scope and input limitation.

No local build/test/retail probe was run by the assistant. Run the experiment on the user's CachyOS machine and use the evidence to choose the next implementation. Do not invent a host input API or alter DirectInput semantics before the trace proves the guest's call pattern.


The Level 1 experiment preflight was tightened once more: it now runs `cargo fmt --check`, `cargo test --all-targets`, then `cargo build --release`, aborting the retail run on any validation failure. The detailed retail-startup document records this gate.


## Unimplemented-import discovery mode — 2026-12-25

Two commits add an opt-in discovery bypass to the retail experiment:

- `44a0ac37bf011fec1f7aeda1d7d3ecf261b7a6dd`: CPU provider boundary recognizes `RECOIL_DISCOVERY_MODE=1`. It bypasses only `InternalProvider::UnimplementedTrap` registrations whose current declared ABI is zero-argument cdecl, returns a clearly synthetic EAX value of zero, and emits one `DISCOVERY_BYPASS` event per invocation with module, symbol, guest EIP and arguments. Normal mode remains fail-closed. Unknown/unsupported trap ABI still stops.
- `c501666cca85a9ce700fdc55ade4b5c23c60c2df`: retail experiment exports discovery mode and adds raw event plus unique-count summaries to `05-level1-analysis.txt`.

Important limitations:
- This is a diagnostic bypass, not an implementation of the missing API. A zero return may change guest control flow; inventory entries must be reviewed before implementing providers.
- The current unresolved-trap registry declares zero-argument cdecl for every unresolved import. Therefore this bypass is intentionally limited to that declaration, but the declaration itself is not proof of the real API ABI. Treat each result as provisional until its real ABI is established from import metadata/call sites.
- No GetTickCount-specific implementation was added.
- These commits have not yet been compiled, formatted, tested, or run against the retail executable. Do not claim the discovery run works until the user pulls and runs validation.
- After pull, run the focused/full runtime tests and the experiment script. Inspect `05-level1-analysis.txt` and the raw `DISCOVERY_BYPASS` events. If the process stops on a non-trap provider error, preserve that as a separate blocker rather than classifying it as an unresolved import.


## Isolated discovery shadow implementation — 2026-12-25

A separate working branch `work/discovery-shadow` was created from `runtime/v0-bootstrap` so provider experiments do not touch the active runtime branch.

The production `runtime/src/dispatch.rs` is unchanged. A complete source copy lives at `runtime/src/dispatch_discovery.rs` and is not declared in the production module graph.

Shadow-only additions:
- `KERNEL32!GetTickCount`: zero-argument stdcall at `0x7ffe_0f38`, using the existing `CrtState.time_origin` monotonic clock, matching `timeGetTime`.
- `USER32!MessageBoxExA`: five-argument stdcall at `0x7ffe_0430`, sharing the existing diagnostic MessageBoxA behaviour (log caption/text, return IDOK=1; no host dialog).
- Regression tests for GetTickCount registration/ABI/monotonicity and MessageBoxExA five-argument stdcall registration.
- Existing provider disjoint-address test remains present in the shadow copy and will cover the new registration addresses.

Commits on `work/discovery-shadow`:
- `20a3c8b6294d846516bec79c59a0c99c68d87804` — shadow provider source copy and implementations.
- `5622cc892da7b4c7e64b4ee5e1a456b137a65fc6` — dedicated shadow handoff.

Validation status: source-only and **not yet rustfmt-checked, compiled, or tested**. The shadow copy is not wired into the production runtime, so the retail executable is unaffected. See `runtime/discovery/SHADOW_HANDOFF.md` for limitations and the isolated validation plan. Do not claim these providers are validated until tests are actually run. Keep production `runtime/v0-bootstrap` untouched until explicit review and integration.


### Shadow validation wiring update — 2026-12-25

The isolated `dispatch_discovery.rs` is now included in `runtime/src/main.rs` under
`#[cfg(test)]` with an explicit path. This means Cargo test builds compile the
shadow module and can run its tests, while normal/release builds do not include it.
No production dispatch routing has changed.

New commits:
- `52650f6919fa14c2ef323d90c454d4ce39d865e3` — test-only module wiring.
- `505b8427b25e16c124c20a62d6e944e4064682c7` — validation handoff update.

Run on `work/discovery-shadow`:
```fish
cargo fmt --manifest-path runtime/Cargo.toml -- --check
cargo test --manifest-path runtime/Cargo.toml dispatch_discovery::tests::get_tick_count_uses_monotonic_runtime_clock_and_zero_arg_stdcall
cargo test --manifest-path runtime/Cargo.toml dispatch_discovery::tests::message_box_ex_a_has_five_argument_stdcall_registration
cargo test --manifest-path runtime/Cargo.toml dispatch_discovery::tests::bootstrap_provider_registries_have_disjoint_addresses
cargo test --manifest-path runtime/Cargo.toml
```

These commands have not been run by the assistant. If compilation fails, fix only
the shadow module/test wiring on this branch. Do not port the experimental code
to `runtime/v0-bootstrap` until all checks pass and the user approves.
See `runtime/discovery/SHADOW_HANDOFF.md`.


### Validation repair update — 2026-12-25

User's first shadow validation found formatting diffs and one focused test failure:
`get_tick_count_uses_monotonic_runtime_clock_and_zero_arg_stdcall` passed a
zero return address, which correctly triggers `InvalidReturnAddress`. The test
now uses a non-zero synthetic return address and the reported formatting regions
were corrected.

Repair commits:
- `60eb5b3592c83876c743efe7847b42bb49f0b4a0` — fix test frame and format tests.
- `7b7525d342cc1363db2b5296cefa312801de0ee6` — format clock provider.
- `b7930dee6c075be3b2f4e21dd895e604d19dd54e` — record evidence and boundary.

Important: latest retail probe stopped at `USER32!MessageBoxExA` with
`ProviderNotRegistered`. The shadow dispatch module is compiled only under
`#[cfg(test)]`; it cannot fix the production probe. Keep production branch
untouched until shadow tests pass and the provider behavior/ABI is reviewed.


### Additional known startup-loop gaps implemented on shadow — 2026-12-25

Following the user's request to implement the remaining concrete gaps already
identified in the earlier message-loop audit, `work/discovery-shadow` now has:
- `GetMessageA` returns zero when it removes `WM_QUIT`, while still writing the
  MSG structure. Ordinary messages and `PeekMessageA` retain nonzero success.
- `TranslateMessage` translates a conservative ASCII-compatible subset of
  `WM_KEYDOWN`/`WM_SYSKEYDOWN` to queued `WM_CHAR` messages instead of always
  returning zero. Unsupported keys and messages remain untranslated.
- New tests cover WM_QUIT return/removal and WM_CHAR queueing.
- Corrected the rustfmt layout for the GetTickCount/timeGetTime shared clock arm.

Commits:
- `5bd5334ed3edca82980c1a60d28730e00c5903af`
- `6aed6c389becc3ada60b6ab6ef08bed699d3a47b`
- `12ba540d6b2dc6a1d6f6a628e3da8d029a370ef3`
- `f898b36b0fb62203202be962d0d84e57736b0503` — handoff update.

Important remaining architectural/evidence boundaries:
- Blocking GetMessage/WaitMessage requires a persistent runtime session plus a
  host event source/wakeup contract; do not fake messages or busy-loop.
- Real DirectInput state requires a host input backend/lifecycle bridge.
- Direct3D/D3D6/GPU backend is absent, but the retail trace has not yet proven
  that this game path calls Direct3D. Trace actual graphics calls before designing
  an API surface.
- DirectDraw colour-key/ROP/flag gaps remain evidence-driven tasks; do not accept
  unknown flags blindly.
- Production MessageBoxExA integration remains separate; shadow module is test-only.

Validation status: prior user output showed 90 shadow tests and 729 full tests
passing, but rustfmt failed. The new changes above have not yet been locally
validated. Run rustfmt check, focused `dispatch_discovery::tests::get_message_returns_zero_for_wm_quit_and_removes_the_record`,
focused `dispatch_discovery::tests::translate_message_posts_ascii_wm_char_for_keydown`,
the discovery test group, then the full runtime suite. Review any failure before
the next retail probe. Keep production `runtime/v0-bootstrap` unchanged.


### Production provider port on shadow branch — 2026-12-25

The previous release-path audit found that `dispatch_discovery.rs` was test-only
and that the retail executable still used `dispatch.rs`. The first two proven
provider gaps have now been ported into production `runtime/src/dispatch.rs`
on `work/discovery-shadow` (not into `runtime/v0-bootstrap`):

- `KERNEL32!GetTickCount`: zero-argument stdcall at `0x7ffe_0f38`, uses the
  existing monotonic `CrtState.time_origin`.
- `USER32!MessageBoxExA`: five-argument stdcall at `0x7ffe_0430`, reads
  guest caption/text and returns IDOK like the existing diagnostic MessageBoxA.
  No host dialog is displayed.
- Added production-dispatch tests for GetTickCount monotonicity/ABI and
  MessageBoxExA five-argument stdcall registration.
- Both provider addresses are included in the existing production registry
  disjoint-address test.

Commit: `29a2f334a78dce1f8c64f101b00624925a690db7`.
Handoff update: `3e5300f365c9edc7c400d26cf0dd8f2888c81e07`.

This is now a real release-path provider change when building
`work/discovery-shadow`. It is not merged into `runtime/v0-bootstrap`.
Validation has not yet been run after the port. Run:
```fish
cargo fmt --manifest-path runtime/Cargo.toml -- --check
cargo test --manifest-path runtime/Cargo.toml get_tick_count_uses_monotonic_runtime_clock_and_zero_arg_stdcall
cargo test --manifest-path runtime/Cargo.toml message_box_ex_a_has_five_argument_stdcall_registration
cargo test --manifest-path runtime/Cargo.toml bootstrap_provider_registries_have_disjoint_addresses
cargo test --manifest-path runtime/Cargo.toml
cargo build --manifest-path runtime/Cargo.toml --release
```
Only after those pass should the user run `fish runtime/tools/recoil_level1_experiment.fish`
to verify the retail process advances beyond the earlier MessageBoxExA provider
failure. The probe's discovery bypass inventory remains diagnostic; do not
confuse bypassed imports with implemented providers.


### First opt-in retail trial wiring — 2026-12-25

The discovery dispatcher is now selectable in a normal release build on
`work/discovery-shadow`:

```fish
cargo build --manifest-path runtime/Cargo.toml --release --features discovery-dispatch
```

Mechanism:
- Added Cargo feature `discovery-dispatch`, disabled by default.
- In `main.rs`, default builds bind `dispatch` to `dispatch.rs`; feature
  builds bind `dispatch` to `dispatch_discovery.rs`.
- This compile-time module alias preserves the existing CPU's `super::dispatch`
  integration surface.
- The retail experiment script now requires branch `work/discovery-shadow` and
  builds/runs with `--features discovery-dispatch`.
- `RECOIL_DISCOVERY_MODE=1` remains the separate CPU unresolved-import bypass;
  it does not select the dispatcher.

Commits:
- `c4df4c6d` feature declaration.
- `4a67d6db` feature-selected dispatch module.
- `83bd430e` retail experiment script.
- `3e41ea8f` shadow handoff.

Run the experiment script from the shadow branch:
```fish
git switch work/discovery-shadow
git pull --ff-only origin work/discovery-shadow
fish runtime/tools/recoil_level1_experiment.fish
```

The script now does fmt, tests, release build with the discovery feature, then
runs the retail probe with that same feature plus the CPU discovery bypass.
Validation of this new wiring is pending. Preserve existing evidence directories.
No main branch, no force push, no CI. Do not claim the retail executable used
the shadow dispatcher until the probe log's preflight/build metadata and
execution evidence confirm it.


### Permissive provider-error continuation — 2026-12-25

The discovery CPU now has an opt-in "keep going" mode, enabled by the
experiment script:

- `RECOIL_DISCOVERY_MODE=1` — bypass imports registered as the synthetic
  zero-argument cdecl `UnimplementedTrap`, returning EAX=0 and logging identity,
  EIP, and up to eight raw stack dwords for later ABI investigation.
- `RECOIL_DISCOVERY_CONTINUE_ON_PROVIDER_ERROR=1` — when a registered provider
  returns `DispatchError`, log `DISCOVERY_PROVIDER_ERROR_BYPASS`, synthesize
  EAX=0, and continue using that provider's declared stack-cleanup convention.
- With continuation disabled, provider errors remain fatal as before.
- CPU instruction faults, invalid guest memory/control flow and other fatal
  emulator errors remain fatal. The script still has 100M instruction and 45m
  wall-time caps to prevent an infinite guest loop.

This is deliberately permissive and speculative. It can return semantically
wrong values and corrupt guest state later; logs preserve each original provider
error. It does not invent argument counts or calling conventions for unresolved
imports.

Commits:
- `cab145be` — CPU provider-error continuation and unresolved stack snapshot.
- `57fbb675` — experiment enables continuation and reports both bypass types.
- `7186cc24` — handoff update.

Next: pull `work/discovery-shadow` and run
`fish runtime/tools/recoil_level1_experiment.fish`. The script performs fmt,
tests, release build with `discovery-dispatch`, then retail probe with both
discovery variables and API tracing. Check final `PROBE_EXIT_STATUS`, first
fatal `Stop:` reason, and all `DISCOVERY_PROVIDER_ERROR_BYPASS` /
`DISCOVERY_BYPASS` records. No validation after these commits has yet been
performed. Preserve existing evidence directories. No merge to
`runtime/v0-bootstrap`, no main, no CI.


## DISCOVERY-SHADOW REPAIR LOOP — 2026-12-25 (latest user run)

Working branch: `work/discovery-shadow`  
Production branch remains isolated: `runtime/v0-bootstrap`  
Do not touch `main`, do not merge the shadow branch yet, do not force-push, and
keep `[skip ci]` at the end of every commit message.

### Latest experiment evidence

User supplied the run output from:
`/home/jaspreets/recoil-level1-experiment-20261225-180233`

- The previous `GetTickCount` stop no longer occurs.
- Guest instruction count reached 674,575.
- The run stopped with exit status 1:
  `guest address 0x000d90de is below image base`.
- Final register snapshot reported EIP `0x000d90de`, EAX `0x7fffeca8`,
  ESP `0x7fffec54`, EBP `0x7fffecb4`.
- Last observed API activity included `UnregisterClassA`,
  `InterlockedDecrement`, critical-section operations and TLS access.
- This may be a teardown path, but that is not established. Do not state that
  MFC teardown is confirmed.
- The probe has not established gameplay or a rendered Level 1 scene.

### Current diagnosis status

The error text establishes that execution attempted to use a guest address below
the mapped image base. The supplied output does **not** identify the instruction
that generated the target. It is not yet known whether the cause is a bad RET,
indirect CALL/JMP, corrupted function pointer, synthetic provider return, or
another control-flow defect.

Do not fix this by mapping low memory as executable, skipping the instruction,
or blindly changing EIP. That would conceal corruption and make later evidence
unreliable.

### Next implementation task: control-transfer provenance

On `work/discovery-shadow`, inspect the exact image-base validation path and
the CPU's near/far RET, indirect CALL and indirect JMP execution paths. Add
bounded diagnostic state that captures:
- previous instruction start EIP;
- decoded instruction bytes (bounded to x86's 15-byte maximum);
- control-transfer kind (RET/CALL/JMP/far transfer/other);
- target EIP and pre/post ESP;
- stack words around ESP (bounded, best-effort reads);
- relevant register values (EAX, ECX, EDX, EBP, ESP);
- if available, the most recent provider call identity and whether its return
  was synthetic.

Emit this provenance only when the next EIP is rejected as below-image or
otherwise outside the executable guest ranges. Keep normal execution overhead
small and logs bounded. Add focused regression tests for the diagnostic
capture and ensure normal invalid-target behaviour remains fail-closed.

Then use the captured evidence to repair the actual source of the invalid
target. Add a regression test for that underlying defect. Do not invent a
calling convention or stack cleanup for unresolved imports.

### Validation and handoff requirements

- Run `cargo fmt --manifest-path runtime/Cargo.toml -- --check`.
- Run `cargo test --manifest-path runtime/Cargo.toml`.
- Build the release runtime with `--features discovery-dispatch`.
- Do not claim tests/build passed unless the actual output is available.
- After the repair, update this file and
  `runtime/discovery/SHADOW_HANDOFF.md` with exact commit IDs, test counts,
  build status, probe evidence and remaining uncertainty.
- Ask the user to run
  `fish runtime/tools/recoil_level1_experiment.fish` and provide the new log.
- Repeat the repair loop until the first fatal failure changes. Preserve all
  existing evidence directories.

### Important distinction

The feature-selected dispatcher and permissive discovery policy are experimental.
They can synthesize zero return values and may drive semantically invalid guest
paths. Record every bypass and correlate it with control-flow provenance. A
later crash after a synthetic return is not automatically a CPU emulator bug;
trace causality before changing the interpreter.


### Fatal guest-fetch provenance instrumentation — 2026-12-25

Latest source change on `work/discovery-shadow`:
- Commit `83bfa8f82f2789847f2062df0d20af18a83ffd32` adds
  `Cpu.last_completed_instruction_eip`.
- On an unhandled instruction-step error, when
  `RECOIL_DISCOVERY_MODE` is set, CPU logs
  `DISCOVERY_FATAL_CONTROL_FLOW` with current EIP, previous completed
  instruction EIP, up to 15 bytes from that instruction, EAX/ECX/EDX/EBP/ESP,
  and original error.
- Regression test
  `records_last_completed_instruction_before_invalid_guest_fetch` executes a
  relative JMP to 0x1000, verifies the previous instruction EIP is retained,
  and verifies the following fetch still fails closed below the image base.
- No low memory mapping, instruction skipping, or EIP repair was added.

Handoff commit: `5a6db552c273ac032393e87a8bc10c8d4d4bea92`.

This is diagnostic provenance, not the underlying crash repair. It does not
yet identify RET versus indirect CALL/JMP or capture stack words/provider
synthetic-return causality. Validation is pending; no test/build success should
be claimed until the user runs it.

Next commands (Fish, from repository root):
```fish
git switch work/discovery-shadow
git pull --ff-only origin work/discovery-shadow
cargo fmt --manifest-path runtime/Cargo.toml -- --check
cargo test --manifest-path runtime/Cargo.toml records_last_completed_instruction_before_invalid_guest_fetch
cargo test --manifest-path runtime/Cargo.toml
cargo build --manifest-path runtime/Cargo.toml --release --features discovery-dispatch
```
If all pass, run `fish runtime/tools/recoil_level1_experiment.fish` and inspect
the `DISCOVERY_FATAL_CONTROL_FLOW` line in the new evidence. Use that to
identify the real invalid-target source before changing interpreter semantics.
Keep the production branch isolated; no main, no CI, no destructive cleanup.


## Latest discovery-shadow diagnostic batch — 2026-12-25

Working branch: `work/discovery-shadow`. The latest branch HEAD includes bounded provenance for both ordinary fatal interpreter errors and architectural guest faults.

- `a61b9f86b7225023a57c7f2ca3937f0761e1abb7`: ordinary fatal-control-flow diagnostics now include bounded stack words; architectural faults emit `DISCOVERY_GUEST_FAULT`; failed exception-delivery attempts emit `DISCOVERY_EXCEPTION_DELIVERY_FAILURE` with original-fault context.
- `470a0ee9883a1c9d5091a59abb4876906ea8a13a`: tests for bounded stack snapshots and failed guest exception delivery.
- `78d029d965edbf5d12464c3e7ff0d25d4d48cac5`: corrected the stack-overflow test fixture.
- `runtime/discovery/SHADOW_HANDOFF.md` contains the full implementation notes.

The stack snapshot is read-only and uses checked GuestMemory reads. No guest mapping, control-flow bypass, fabricated return address, or exception-policy relaxation was introduced.

**Not validated in this environment:** run formatting, both focused tests, the full runtime suite, and a release build with `--features discovery-dispatch` before another retail probe. Then rerun the same retail inputs and inspect the new diagnostic markers.

The `20261225-180233` evidence archive has not been attached in this chat. Obtain the complete archive, especially `04-level1-probe.log` and `recoil-frame.ppm`, before drawing conclusions about the origin of `0x000d90de`. Keep all work on `work/discovery-shadow`; never touch `main`, do not trigger CI before 2027-01-01, and retain `[skip ci]` on every commit.


## Latest DeepSeek retail Level 1 investigation — 2026-12-25

**Working branch:** `work/discovery-shadow`. This entry supersedes the earlier pending-`20261225-180233` investigation below. Preserve the older entries as history.

### Result

The DeepSeek session ran `fish runtime/tools/recoil_level1_experiment.fish` and produced evidence at:

`/home/jaspreets/recoil-level1-experiment-20261225-190011`

The probe executed **25,915,349 guest instructions**, then exited 1 at EIP `0x000d90de` with `guest address 0x000d90de is below image base`. This is not a Level 1 boot and is not proof of gameplay or a rendered mission. The framebuffer path exists in the evidence directory but was not inspected/confirmed in the supplied terminal session.

### Root-cause distinction

The trace/disassembly shows that `0x000d90de` is a secondary unresolved-import failure during cleanup, not the original video failure and not evidence that a valid guest return address should be fabricated:

- Previous instruction: `0x004b2d58: ff d6` (`call esi`).
- ESI was loaded from primary-executable IAT slot `0x004cc008`, confirmed as `ADVAPI32.dll!RegCreateKeyExA`.
- The import remained unbound, so the IAT value was the raw hint/name RVA `0x000d90de`; the indirect call therefore failed below the image base.
- The caller is registry-save routine `0x004b2bf0), reached via `0x00407e00` from cleanup `0x0042e930`. It runs after the engine's video-init failure. Do not treat the registry call as the primary cause or map `0x000d90de` executable.

Exact primary-executable ADVAPI32 IAT slots:
- `0x4cc000`: GetUserNameA
- `0x4cc004`: RegCloseKey
- `0x4cc008`: RegCreateKeyExA
- `0x4cc00c`: RegOpenKeyExA
- `0x4cc010`: RegQueryValueExA
- `0x4cc014`: RegSetValueExA

The registry routine opens HKCU/HKLM keys with RegOpenKeyExA; on missing keys it calls 9-argument stdcall RegCreateKeyExA; it then walks the registry-value list at `0x56bcd0`, calls RegQueryValueExA and RegSetValueExA (six-argument stdcall), and closes keys. Existing RegOpenKeyExA currently reports key-not-found, so the create path is expected. If these APIs remain on the successful retail path after correcting video startup, implement real registry state/semantics and output parameters with ABI tests; do not add guessed zero-return bypasses.

### Actual blocker: duplicate video initialization

The injected sequence `0x68,0x9c55@0x004f3e70` enters video startup twice:

1. Command `0x68` maps to handler `0x00430740`, which clears manager flags and tail-jumps to `0x0042e490`.
2. `0x42e490` calls `0x442c10`, then manager vtable +0xac -> `0x42e220`, which reaches `0x42e330` and `0x4a75f0`.
3. Campaign command `0x9c55` maps to `0x00431270`; it calls `0x42e4d0`, which calls `0x42e490` again.
4. The second `0x4a75f0` sees `ds:0x632154 == 1` and returns `0x5a560001`; retail then displays `Failed to initalize video device.`

The normal teardown path `0x42e430` includes `0x4a7740`, which resets `ds:0x632154`. Do not manually clear this state or call teardown synthetically. Determine the real retail route and lifecycle from callsites and screen/event traces.

Relevant additional `0x42e4d0` callsites: `0x43087c`, `0x430ee3`, `0x431a6c`, and the six campaign handlers `0x431270..0x431310`. Explicit `0x4a7740` callsites include `0x419a3d`, `0x42e478` (inside teardown), `0x430d14`, `0x431f38`, `0x443ab8`, and `0x4a7690` (video-init error path).

### Source and validation state

- DeepSeek's source work includes DirectDraw surface-interface ownership/version handling, an IDirectDrawClipper provider, and KERNEL32 GetCurrentDirectoryA. The uploaded session snapshot showed these as changes in `runtime/src/dispatch_discovery.rs`; the user subsequently reports pushing DeepSeek's changes. Confirm current branch HEAD, clean/dirty status and exact commit hashes locally before further edits.
- The session recorded `cargo fmt --check` and `cargo test --all-targets` with **740 passed, 0 failed** as its latest test baseline. No validation was rerun after the later disassembly/route investigation. Revalidate the current pushed tree before another probe.
- Session snapshot showed untracked `recoil-boot-logs/20261225-130112.zip` and `recoil-boot-logs/20261225-130112/`; preserve these and all other generated evidence.
- Latest probe analysis reports AVI stream open unavailable for `zipperlogo.avi` and `intro_01.avi`, despite retail files existing. Keep this as a separate media-provider limitation; it is not the current video-init failure.

### Next actions — in order

1. Confirm `work/discovery-shadow` HEAD, upstream sync, tracked/untracked state, and the pushed DeepSeek commit(s). Preserve all evidence and source changes.
2. Inspect the initial screen/event state before the first injected command. Trace the retail command-table routing and `0x430770` setup; inspect `0x430d14`, `0x430ee3`, `0x431f38`, and `0x431a6c` to establish the legitimate transition and teardown order.
3. Run controlled route experiments only after understanding their prerequisites. Compare the existing two-command sequence against a single campaign route on a fresh process if the screen state makes that valid. Never force `ds:0x632154`, synthesize a teardown, or write screen-manager state.
4. Fix the actual video lifecycle/route divergence with regression coverage. Re-run the probe and verify it passes the second video-init boundary.
5. If registry APIs are still reached on the corrected path, implement RegCreateKeyExA (9-arg stdcall), RegQueryValueExA and RegSetValueExA (6-arg stdcall), plus correct RegOpenKeyExA semantics as needed. Test stack cleanup, handles, output pointers, query sizing, values/types and Win32 errors. Bind primary-executable imports explicitly; do not let unresolved IAT RVAs become executable targets.
6. Inspect `recoil-frame.ppm`, screen/resource progression and all API bypasses. A screen callback alone is not a rendered/playable Level 1.
7. Run Fish validation commands from repo root:
   ```fish
   git switch work/discovery-shadow
   git pull --ff-only origin work/discovery-shadow
   git status --short
   git log --oneline -8
   cargo fmt --manifest-path runtime/Cargo.toml -- --check
   cargo test --manifest-path runtime/Cargo.toml --all-targets
   cargo build --manifest-path runtime/Cargo.toml --release --features discovery-dispatch
   fish runtime/tools/recoil_level1_experiment.fish
   ```
   Record exact outputs, evidence directory, hashes, test count and first remaining blocker. Do not claim validation passed without fresh output.

### Guardrails

Never touch `main`; preserve user changes and all evidence; no reset, rebase, force push or destructive cleanup; no CI before 2027-01-01; every commit message ends `[skip ci]`. Keep Fish syntax in user-facing commands. Do not map the unresolved import RVA, fabricate return targets, skip guest control flow, or weaken memory protections.


## DirectDraw framebuffer capture on fatal probe exit — 2026-12-25

### Finding

The 2026-12-25 19:00 experiment did create and operate DirectDraw surfaces before failing. The supplied trace includes:

- \`SetDisplayMode(640, 480, 16)\`.
- Several \`CreateSurface\` calls and surface Lock/Unlock calls.
- Multiple \`IDirectDrawSurface::Blt\` calls (provider method index 5).
- \`MENU_LOAD\`, \`MENU_SET\`, and \`MENU_DRAW\` records for the Recoil window/menu.
- The primary-surface identity and pixel buffer are held in \`crt.ddraw\`.

The missing \`recoil-frame.ppm\` was caused by a probe control-flow bug, not evidence that no surface existed: the boot-probe function matched \`stop_result\` and returned immediately on \`Err(error)\` before reaching its existing DirectDraw state/framebuffer dump. The experiment correctly set \`RECOIL_FRAMEBUFFER_OUT\`, but the fatal \`0x000d90de\` exit bypassed the writer.

The log therefore supports actual guest graphics-surface operations and menu construction/drawing. It does **not** yet prove that the primary surface contains a complete visible menu, that pixels were presented to a host window, or that Level 1 rendered.

### Capture fix

Commit \`55703e19fc25875155e8fd37931e21d9b42c8d4d\` moves stop-result reporting/early error return until after the existing DirectDraw surface diagnostics and primary-surface PPM dump. The guest execution path, DirectDraw implementation, memory permissions, and error result are unchanged. On a fatal guest stop, the probe should now still:
- report DirectDraw mode/surface/primary metadata;
- attempt a checked read of the primary pixel buffer;
- convert the supported surface format to P6 PPM;
- write to \`RECOIL_FRAMEBUFFER_OUT\` (or the existing default path);
- then report and return the original probe error.

This is a capture-order correction, not a rendering fix and not a Level 1 boot milestone. It has **not yet been compiled or run locally**.

### Next validation

From the repository root, use Fish:

\`\`\`fish
git switch work/discovery-shadow
git pull --ff-only origin work/discovery-shadow
git status --short --branch
cargo test --manifest-path runtime/Cargo.toml --all-targets
cargo build --manifest-path runtime/Cargo.toml --release --features discovery-dispatch
fish runtime/tools/recoil_level1_experiment.fish
\`\`\`

The experiment runner already exports \`RECOIL_FRAMEBUFFER_OUT="$OUT/recoil-frame.ppm"\`. After the run, inspect the exact new evidence directory printed by the script:

\`\`\`fish
set evidence ~/recoil-level1-experiment-<new-timestamp>
ls -lh $evidence/recoil-frame.ppm
file $evidence/recoil-frame.ppm
xdg-open $evidence/recoil-frame.ppm
grep -nE 'DirectDraw state:|DirectDraw surface|Framebuffer:|Stop:' $evidence/04-level1-probe.log
\`\`\`

Replace the timestamp placeholder with the actual directory name. Preserve the full evidence directory. If the capture reports no primary surface or a read failure, inspect the surface state and guest-memory address; do not fabricate pixels. If the PPM is written, inspect it before claiming a visible menu. The known duplicate-video-initialisation failure and secondary unbound registry IAT call remain unresolved.

### Current status / guardrails

- Current branch: \`work/discovery-shadow\`.
- Source capture-order fix: \`55703e19fc25875155e8fd37931e21d9b42c8d4d\`.
- Validation of that commit: pending; do not claim tests/build/probe passed.
- No source changes to DirectDraw semantics or production \`dispatch.rs\` were made in this capture fix.
- Never touch \`main\`; preserve all untracked evidence; no reset/rebase/force push; no CI before 2027-01-01; every commit message ends \`[skip ci]\`.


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


## Native candidate classification reuse

User local validation of 962eb99: six native tests passed, zero failed, one timing benchmark intentionally ignored. Commit 8ed9678 reuses positive candidate classification on unchanged code generations and limits cold opcode classification to two bytes. Live CPU stamp acquisition and translation eligibility remain unchanged; full bytes are still required for compilation. Existing code-write and scheduler differential tests cover the changed path. New patch not compiled or benchmarked here; compare with fetch-only 3.127 updates/s before claiming improvement. Checked memory/x87 decode reuse remains pending. Preserve legitimate user-supplied installation, upstream licensing and software mode; no retail assets or ownership bypass. Never touch main; [skip ci].


## Simple ModR/M decode fast path

Commit 0841c59 adds a bounded fast path for flat unpaged 32-bit register and base-only ModR/M forms. Retains checked byte fetch and cursor advance; excludes SIB, displacement, address override and wrapping cases. Effective addresses use live registers and existing downstream segment/memory checks. This is a decode shortcut, not a persistent decoded cache or native x87 implementation. Validate alongside 8ed9678 using native_block, modrm, decoder_, x87_ and paging tests before measuring performance. No compilation or speedup claimed yet. Preserve software mode, legitimate user-supplied game and upstream licensing; never touch main; [skip ci].


## Persistent operand expression cache

User reported final paging batch 11/11 passed after 0841c59; earlier filters inferred successful from stop-on-failure loop. Commits e20693a and 964ea3f add a lazy 1024-entry direct-mapped cache of base+disp8/disp32 ModR/M expressions, restricted to flat unpaged 32-bit executable primary PE pages, no stack overlays, no SIB or address override. Cache hits require current code generation, CS limit and instruction-length checks; effective addresses use live registers and existing memory checks. Added modrm_cached_displacement_uses_live_registers_and_code. Shared decoder benefits eligible x87 memory forms, but no full x87 cache or native x87 yet. Local compilation and tests pending; compare release fetch-only/native after validation. No measured gain claimed. Preserve software mode, legitimate user-supplied game, upstream licensing; no retail assets; never touch main; [skip ci].


## SIB operand expression cache

90d0445 extends cached expressions to optional base/index, scale and default segment, including SIB and absolute disp32. Live register arithmetic wraps as before; existing code generation, instruction length, segment and overlay guards retained. Added modrm_cached_sib_matches_uncached_addressing covering four forms and changed registers. Previous local paging batch 11/11 passed, preceding filters inferred successful from stop-on-failure loop. New patch uncompiled/unbenchmarked; run focused tests and compare gameplay before expanding further. Dedicated x87 decoding/native execution remains pending. Preserve user-supplied legitimate installation, upstream licensing, no retail assets, main untouched, [skip ci].


## Bounded native block chaining

Commits b955658, 495e89d, 83597b2 implement bounded chaining of up to 15 additional already-compiled register blocks after normal entry, within existing scheduler budget. Stops at mission update marker, cache miss, stale generation or eligibility failure; no new compilation or memory translation on chained edges. Added loop budget/code-write regression. Local compile/test and scheduler audit pending; no performance gain claimed. Prior chat reported fetch-only 3.783 updates/s and native 2.812, not independently rechecked here. Next validate chaining, then native memory/x87 coverage. Preserve interpreter and renderer, legitimate user-supplied installation, upstream licensing, no retail assets. Main untouched, [skip ci].


## Guarded heap MOV tier

1c68f00 and e678d6e add cached unprefixed 32-bit MOV load/store with live base/index/scale/displacement, DS/SS checks and heap-only backing; other regions fall back. Chained register blocks reacquire live CPU code stamp. This is predecoded Rust execution, not emitted native memory machine code. Differential SIB load/store and unbacked fallback test added. Prior chaining tests user reported 7 passed, 1 ignored. New tier compile/test and benchmark pending; single-instruction entries may cost more than interpreter, do not claim speedup. Next audit heap backing precedence and alignment semantics, then batch memory operations and x87. Preservation only, user-supplied legitimate installation, no retail binaries/assets, respect licensing. Main untouched, skip CI.


## Heap MOV batching

ce084b6 batches up to 32 consecutive recognized heap MOV instructions within same stamped code span and scheduler budget. Each operation retains live address/segment checks and precise partial exit; stops at gameplay marker. Regression covers dependent load, unbacked second access and budget exit. User reported previous tier 8 passed, 1 ignored; new batch untested. Still predecoded Rust, not machine-code memory emission. Benchmark before expanding; heap precedence/alignment audit remains pending. No retail assets bundled, legitimate user-supplied installation, preservation and upstream licensing. Main untouched, skip CI.


## Canonical RAM MOV and mixed chaining

User confirmed 9 passed, 1 ignored at 9bc43e1. DeepSeek unavailable; resumed remote source work. 6f02c08 switches MOV backing to GuestMemory backed_slice/write_slice, preserving low/stack/TEB/CRT/heap precedence, rejects cross-page and paged accesses, allows cached MOV blocks on chained edges, synchronizes fetch page hint. Added stack differential and cross-page fallback regression; updated unmapped fixtures. Local compile/test and equivalent gameplay A/B pending. No measured speedup. Mixed chaining is not fused native code. Audit remaining instrumentation and x87 before expansion. Preservation, legitimate user-supplied installation, no retail assets, respect licensing; main untouched, skip CI.


## Direct native i386 pivot

Active experiment branch work/native-x86, forked from work/discovery-shadow. Preserve interpreter baseline. Latest reported fetch-only 3.897 updates/s vs native tier 2.623; workloads differed, no causal attribution. First synthetic freestanding Linux ELF32 probe runtime/native32/probe.S exercises actual i386 execution, indirect stdcall import, stack cleanup and x87. Build with as --32 and ld -m elf_i386; run locally. Not a PE loader or game boot yet. Next implement isolated 32-bit process PE mapping with checked relocations and section permissions, FS/TEB and ABI thunks; design IPC or in-process i686 provider integration after auditing existing provider coupling. No retail code/assets bundled; user supplies legitimate installation; respect licensing. No main changes, skip CI. Local validation pending.


## Mixed-language reuse policy

User explicitly removed Rust-only requirement. Prefer existing mature components over new implementations: evaluate Wine as native i386 execution/Win32 substrate with our renderer as a replacement DLL/provider, versus standalone loader. C/C++/assembly/Rust allowed. Audit upstream license and per-file notices before importing; prefer unmodified external dependencies and narrow ABI bridges. Do not copy code until provenance, license compatibility and distribution obligations are established. Preserve interpreter as reference, legitimate user-supplied game, no retail binaries/assets. No new dependency imported or validated yet. Main untouched, skip CI.


## Native PE32 bridge checkpoint

17469bb adds runtime/tools/native_recoil.fish --probe and --baseline, original MIT C bridge and synthetic PE32 caller. Uses external Wine and i686 MinGW, separate native-wine prefix, existing installation configuration, no retail redistribution. Probe validates LoadLibrary/GetProcAddress and stdcall exports; baseline is stock Wine, not our renderer. Local tests pending. Next audit renderer/provider dependencies and extract reusable graphics core behind a narrow native COM adapter; do not claim integration before it exists. Preserve interpreter, hardware renderer, diagnostics and licensing. Main untouched, skip CI.


## Standalone native loader preflight

User approved standalone native runtime as ultimate goal; Wine only development reference. 0a0356c / 00320b2 reuse existing strict Pe and MappedImage implementations for native page protection planning, merged page permissions, reject W+X and non-executable entry page, report PE directories. Command cargo run --manifest-path runtime/Cargo.toml -- native-inspect /path/to/Recoil.exe. Unit test native_page_plan. No native mappings or guest calls yet; local compile and retail preflight pending. Next isolated i386 mapper and synthetic import/FS/TEB fixtures, then provider bridge. Preserve original renderer and interpreter, legitimate user-supplied game, no retail files, upstream licensing. Main untouched, skip CI.


## Native mapping checkpoint

85d93a8 fixes missing d3d2-prototype guard on ABI test. User confirmed native-inspect builds and retail image base 0x00400000 entry 0x004c6140 size 3969024 pages 969; page runs R/RX/R/RW/R, directories 1,2,12 only reported. Unit test result not separately supplied. 2666d29 adds synthetic i386 Linux map_probe.c: MAP_FIXED_NOREPLACE reservation at retail base, RW then RX, execute synthetic return-42 fixture, no retail execution. Build gcc -m32 -fPIE -pie runtime/native32/map_probe.c -o /tmp/recoil-map-probe; run it. Requires multilib. Next actual PE image transfer and import bridge. Preserve existing renderer and interpreter; legitimate game only, no retail redistribution, upstream licensing. Main untouched, skip CI.


## Native image transfer

User verified RECOIL_NATIVE_MAP_OK on Linux i386 synthetic mapping. New native-inspect optional output creates local RN32 package (never commit generated retail image); map_image.c validates header/page flags and maps at preferred base with final protections, does not execute entry. Local compile and mapping pending. Next import binding and FS/TEB synthetic fixtures. Preserve existing renderer/interpreter, legitimate game only, no retail redistribution, upstream licensing. Main untouched, skip CI.


## Native thread ABI checkpoint

User confirmed RECOIL_NATIVE_IMAGE_OK base=00400000 entry=004c6140 pages=969. Added runtime/native32/teb_probe.c synthetic Linux i386 set_thread_area FS descriptor, TEB self pointer and SEH sentinel reads, stdcall stack cleanup check. No retail calls. Build gcc -m32 -fPIE -pie -O0 -Wall -Wextra runtime/native32/teb_probe.c -o /tmp/recoil-teb-probe; run. Local validation pending. Next actual import inventory and ABI binding, full TEB/PEB and exception handling. Preserve existing renderer/interpreter; legitimate user-supplied game only, no retail redistribution, upstream licensing. Main untouched, skip CI.


## Native IAT checkpoint

User confirmed TEB/ABI probe passes. c81e09b adds actual retail import slot inventory to native-inspect using existing Pe::imports, checked IAT extents/alignment and VA arithmetic. f48deee adds synthetic native IAT function pointer binding and read-only protection probe. Local validation pending; actual retail IAT remains unbound. Next resolve import inventory against existing provider registry and native DLL exports; implement native ABI adapters without duplicating existing graphics. Standalone goal, Wine reference only. Legitimate user-supplied game, no retail files bundled, upstream licensing. Main untouched, skip CI.


Native IAT synthetic probe and retail inventory passed locally: 436 slots, 18 modules, MFC42 193, MSVCRT 88, USER32 49, KERNEL32 48. Prefer existing native DLL implementations for CRT/MFC, reuse existing graphics/provider logic; do not recreate MFC. Added duplicate slot rejection and module summaries; local validation pending. Next audit existing DLL loader and export resolution for native reuse. No retail files bundled; main untouched; skip CI.


Native DLL audit command implemented (11368bb): native-dll-audit GAME DLL... uses existing PE mapper and named/ordinal export parser, distinguishes direct/forwarded/missing/unsupplied, lists immediate DLL dependencies. No binding or execution yet. Validate against user-supplied MFC42/MSVCRT/MSVCP50; next multi-image mapping and relocation, recursive forwarders, provider adapters. Preserve renderer and interpreter. Legitimate installed game and DLLs only; no retail redistribution; respect upstream licensing. Main untouched, skip CI.


User DLL audit passed: direct=281 forwarded=0 missing=0 unsupplied=155. MFC42 base 0x5f400000 size 970752, MSVCRT base 0x78000000 size 294912. MFC imports 88 CRT,118 kernel,110 GDI,194 user; CRT imports 142 kernel. map_image.c now accepts multiple RN32 files and retains mappings until process exit, rejects collisions via existing fixed-noreplace. No execution or binding; validate all three local packages together. Next native binding and recursive dependency resolution. Preserve existing renderer, legitimate local game/DLLs only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


User verified RECOIL_NATIVE_MULTI_OK images=3, preferred bases game 00400000, MFC 5f400000, CRT 78000000. Native-bind command (09c477d) prebinds direct exports from supplied DLLs using existing loader fixups before protection, zeros pending slots, rejects overlap and duplicate slots; forwards pending. No execution permitted by current map helper. Validate game bound=281 pending=155, MFC bound=88 pending=422 with CRT supplied. Next recursive forwarders, Win32 provider reuse audit and initialization. Local compile pending. Preserve existing renderer/interpreter, legitimate user supplied game/DLLs only, no retail redistribution, upstream licensing. Main untouched, skip CI.


User verified native-bind 281/155, 88/422, 0/142 bound/pending. Added native-dependencies to deduplicate external module/symbol identities across supplied local PE files (inventory only, not export validation). Next compare against existing provider registry and evaluate reusable Win32 implementation. Preserve custom launcher, renderer and interpreter fallback; standalone native backend goal. Legitimate user-supplied game/DLLs only, no retail redistribution, respect upstream licensing. Local validation pending; main untouched, skip CI.


Verified native-dependencies unique=563 slots=719. Added registry comparison to same command; use --features discovery-dispatch to audit active discovery providers. Candidate registration is not native ABI readiness or semantic completeness; synthetic addresses must never be called natively. Next implement ABI bridge with validated memory/callback handling, prioritize CRT initialization. Preserve launcher, renderer and interpreter fallback. Legitimate user-supplied game/DLLs only, no retail redistribution, respect upstream licensing. Compile/validation pending. Main untouched, skip CI.


Provider audit verified 257 unique/394 slots registered, 306 unique/325 slots missing. Added NATIVE_PROVIDER_ABI metadata and synthetic i386 generated thunk probe (cdecl/stdcall, original stack frame, ECX, SysV stack alignment, W^X). Not connected to Rust providers; callbacks, thread actions, guest memory and variadic/thiscall need explicit handling. Next native GuestIo and provider bridge integration; do not call synthetic guest addresses. Preserve custom launcher and renderer/interpreter. Game preservation only, legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Local validation pending. Main untouched, skip CI.


Verified RECOIL_NATIVE_THUNK_OK and cargo check discovery-dispatch (50 warnings). Added native_memory.rs checked GuestIo staging adapter with owned byte regions and permission/bounds regression. This is NOT live native memory; allocation deliberately fails closed. Next replace staging backing with validated live mappings and connect provider invocation, callbacks and allocator. Preserve launcher, renderer and interpreter fallback. Legitimate user-supplied installed game only, no retail redistribution, respect upstream licensing. Local test pending. Main untouched, skip CI.


Staging native_memory regression passed (1/1). Added Linux i686 LiveMemory GuestIo owning RW mmap allocations, checked logical bounds, exact pointer identity, alignment <=4096, free/drop and native pointer roundtrip test. No arbitrary mapping registration, PE/stack/TEB access or provider invocation yet. Requires i686 Rust target for validation. Preserve custom launcher and existing renderer/interpreter. Preservation only; legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


User verified both native_memory tests on i686 Linux. Added real registry InterlockedIncrement provider integration regression against LiveMemory, pending validation; synthetic frame, not trampoline integration or concurrent atomicity proof. Future x86-64 host/worker separation and eventual recompilation are architectural goals only, not current scope. Keep reusable components pointer-width independent where practical. Preserve launcher and renderer/interpreter. Legitimate user-supplied game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified 3/3 i686 native_memory tests including existing InterlockedIncrement provider. Added test-only generated stdcall thunk -> Rust extern C dispatcher -> existing registry -> live heap, 100 calls. Trusted synthetic frame only, no production binding, PE/stack/TEB integration or callback/thread support. Local validation pending. Preserve launcher, renderer, interpreter fallback; x64 future only. Game preservation, legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified 4/4 i686 native_memory tests, including generated thunk to real Rust provider. Extracted reusable metadata-driven emitter for cdecl/stdcall, checked frame size and null dispatcher; added regression. Still no production dispatch, live PE/stack/TEB mapping integration, callbacks or retail execution. Next integrate actual mappings and generic provider dispatch. x64 future only; preserve launcher and renderer/interpreter. Legitimate user-supplied installed game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified 5/5 native_memory i686 tests. Added NativeDispatch context with checked frame reads, unique binding IDs, metadata-driven thunk generation and explicit provider allowlist (InterlockedIncrement only), scalar result handling and regression. No production trampoline callback integration or real stack/PE mappings yet. Future x64 only; preserve launcher, renderer and interpreter fallback. Legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI. Local test pending.


Verified 6/6 i686 native_memory tests. Added LiveMemory fixed-address image mapping with MAP_FIXED_NOREPLACE, per-page permissions, W^X rejection, checked cross-page accesses and owned cleanup; synthetic executable image regression pending. Actual RN32/retail image loading, stack/TEB and generic trampoline callback integration remain pending. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified 7/7 native_memory i686 tests. Added native-map CLI (Linux i686 discovery-dispatch) loading local RN32 images into LiveMemory with exact file length, layout and executable entry validation, fixed mapping and cleanup. Retail execution disabled; validate three locally exported game/MFC/CRT images next. Preserve launcher, renderer and interpreter; x64 future only. Legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


User verified native-map of all three actual images (00400000,5f400000,78000000), 369 direct bindings and 719 pending, execution disabled. Added loader-only aligned non-code IAT patch primitive with temporary RW and restored original page permissions; abort on restore failure. Synthetic regression pending. Not yet wired to import metadata or executable thunk arena. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified 8/8 i686 native_memory tests. Added owned RX thunk arena (RW staging, RX seal, INT3 padding) and synthetic mapped x86 code calling a patched IAT slot into generated stdcall thunk and host dispatcher 100 times. Pending local validation. Synthetic dispatcher only; next connect checked generic provider context and actual PE import metadata, stack and TEB. No retail execution. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified 9/9 i686 native_memory tests. Added NativeDispatch::install connecting approved registry identity, emitted thunk, RX arena and protected IAT patch, rolling back binding ID on error (failed arena retained until context drop). Regression checks install, duplicate rejection and checked invocation separately; dummy dispatcher address is never executed. Real callback, stack/TEB and retail metadata integration pending. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified 10/10 i686 native_memory tests. Added synchronous test bridge with managed native stack, thread-local active dispatcher, abort on invalid/reentrant callback, and actual mapped IAT call into checked InterlockedIncrement provider. Pending local validation; unsafe trusted synthetic entry only, no retail execution, stack guard pages, FS/TEB, callback reentry or threads yet. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified 11/11 i686 native_memory tests including managed stack and real checked IAT bridge. Added Linux i686 TEB descriptor using set_thread_area, NT_TIB self/exception/stack fields and FS read regression. Descriptor must be dropped before backing memory; FS restored before descriptor release. Pending local validation. Not yet integrated into bridge execution; PEB, SEH, TLS and full process environment pending. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


User verified 12/12 native_memory tests. Added minimal PEB allocation with ImageBaseAddress and TEB FS:30h pointer, plus managed-stack native leaf code regression reading FS:30h then PEB+8. FS restored before host code resumes; full provider bridge with FS active still pending, as are process parameters, loader lists, TLS and SEH. Local validation pending. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified 13/13 native_memory tests. Added run_with_teb and integrated synthetic regression reading FS:30h, passing PEB memory through mapped IAT to checked InterlockedIncrement, restoring host FS/stack. Pending local validation. Host callback currently runs with guest FS active (Linux i686 uses GS for TLS); no separate host stack, guard pages, SEH, threads or retail execution. Next prioritize retail metadata binding and process parameters. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified 14/14 i686 native_memory tests. Added native-bind-live CLI: maps original local PE files directly, validates import slots, patches supplied direct exports and approved InterlockedIncrement native provider, explicitly zeros unresolved slots. No RN32 intermediate required; no retail execution. Pending local compile and actual three-image binding validation. Only one provider identity approved; forwarders, other providers, process parameters and DLL attach pending. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified live retail binding: direct=369 provider=3 pending=716, all three images bound InterlockedIncrement. Expanded shared approval policy to nine audited single-thread providers (five interlocked operations and four process/thread ID or pseudo-handle queries). Added batch regression; local validation pending. Interlocked implementations are not atomic across threads; IDs are synthetic. Deferred TLS/last-error until TEB synchronization semantics addressed. No retail execution. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified live binding direct=369 provider=14 pending=705. Prior 15-test result not separately supplied. Added active TEB tracking and bidirectional FS:34h last-error synchronization around provider dispatch, approved GetLastError/SetLastError, regression checks both directions. TLS still pending; no retail execution. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified live binding direct=369 provider=19 pending=700. Expanded approval to HeapCreate/Alloc/ReAlloc/Free/Destroy, GetVersion/GetOEMCP; added native heap lifecycle regression including zeroing, copying, freeing and scalar queries. Existing heap provider flags/limits are partial and native realloc may move; TLS and process heap initialization still pending. Local validation pending, retail execution disabled. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified direct=369 provider=28 pending=691. Major startup batch expands allowlist by 21: TLS (64 inline slots, no expansion), single-thread recursive critical sections, code page conversions/queries, startup/version/time queries, DisableThreadLibraryCalls and module filenames. Added startup regression, actual module metadata, minimal PEB process parameters with UTF16 image path and quoted command line; native-bind-live now prepares stack/TEB/PEB/parameters and releases descriptor before exit. Pending compile and local tests. No full loader lists, dynamic export resolution, environment block, real Windows paths, static PE TLS, guard pages, multithreading or retail execution. Existing provider semantics partial; no claim of full Win32 compatibility. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified retail preflight direct=369 provider=68 pending=651 and NATIVE_PROCESS. GitHub transient fetch failure recovered. Added unique RX UD2 trap per unresolved slot, logging image/DLL/symbol/slot/trap and per-module counts; unresolved slots remain pending, never fake success. Regression inspects trap without executing. Local validation pending. No signal handler or retail execution yet; next isolated DLL attach probe, fault capture, dynamic exports and virtual memory. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified diagnostic preflight 369 direct, 68 providers, 651 missing (KERNEL32 240, USER32 243, GDI32 128). Added explicit native-bind-live --probe-crt option to attempt actual MSVCRT DLL_PROCESS_ATTACH on managed stack with TEB/PEB and stdcall wrapper. Synthetic ABI regression pending; default remains nonexecuting. Run only in separate process with timeout and debugger, trusted local binaries, no sandbox; missing imports trap, no automatic fault capture, no SEH or static TLS, no MFC/game entrypoint. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Actual CRT attach probe reached unresolved KERNEL32 VirtualAlloc, confirmed GDB EIP f78cc000 matching MSVCRT IAT 780360a4. Added native 64KiB aligned mmap allocations by trimming overmapping, approved existing VirtualAlloc/VirtualFree providers, reject non-PAGE_READWRITE protections, added allocation/release regression. Bootstrap limitation: reserve/decommit bookkeeping does not enforce host page protections; not full Win32 VM. Pending local tests and CRT rerun. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


CRT progressed beyond VirtualAlloc to GetStdHandle(-10), GDB confirmed UD2 at f78e9000, IAT 78036030. Approved standard handles/file type/handle count, wide empty environment and free providers, module lookup, native cached ANSI/UTF16 command line buffers; regression added. Standard handles synthetic, no host console I/O, empty environment, ANSI path uses UTF8 bytes (ASCII paths recommended). Local validation pending. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified 22 native tests pass and CRT progressed to GetStringTypeW (IAT 780360f4, GDB UD2 f78b8000). Enabled existing GetStringType A/W, CPInfo, ACP/OEMCP, multibyte/wide conversions, ANSI empty environment, LCMapString A/W; added native locale regression. Existing bootstrap codepage/classification limitations remain; pending local tests and attach rerun. Preserve custom launcher, renderer, interpreter, future x64; user-supplied legitimate game only, no retail redistribution, respect licensing. Main untouched, skip CI.


Native locale batch verified 23/23 tests and successful build. CRT attach now traps on KERNEL32 SetUnhandledExceptionFilter at IAT 0x78036014 (handler argument observed 0x78001e8a). Enabled existing stateful registration provider and added replacement/reset regression; deduplicated and formatted native provider allowlist. Registration only, not native SEH delivery. Pending 24-test validation and CRT attach rerun. Preserve launcher, interpreter, renderer, future x64; legitimate user-supplied game only, no retail redistribution, respect licensing. Main untouched, skip CI.


Verified actual native MSVCRT process attach returned EAX=1 and exited normally after exception-filter repair. Added --probe-mfc to run CRT then MFC attach in dependency order sharing stack, TEB, PEB, and provider state; no game entry execution. Local compile and MFC probe pending. Preserve launcher, renderer, interpreter, future x64. User-supplied legitimate game only; no retail redistribution; respect upstream licensing. Main untouched, skip CI.


24 native tests passed; CRT attach success repeated, MFC entry 5f406c92 reached and trapped on LoadLibraryA IAT 5f4cf330. Native LoadLibraryA now resolves only already mapped local modules (case insensitive), GetProcAddress resolves mapped named/ordinal direct exports, FreeLibrary retains mappings. Missing modules return zero, no fake interpreter pointers, forwarders not resolved. Local compile and MFC rerun pending. Preserve launcher, renderer, interpreter, future x64; legitimate user-supplied game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


### Native x86 loader compile repair (2026-12-28)
Local validation of b7270ee failed with E0308 at both dynamic export registration loops: ExportEntry is a struct, not Option<ExportResolution>. Commit 4a922fcc96175b75381b24935ba5a8ba731997ef uses a shared predicate on entry.resolution and validates nonzero in-image RVAs, with regression coverage for named, ordinal, forwarded and invalid exports. Existing mapped module handles and missing traps remain unchanged. Build/tests and MFC attach are pending local i686 validation; the old GDB output after the failed build is stale. Run native_image and native_memory tests, then build, then a fresh --probe-mfc log only on success. Previously unmapped DLL loading, forwarder resolution and actual unloading remain unimplemented. Preserve launcher and user-supplied legitimate game files; no retail assets/binaries bundled. Never touch main; [skip ci] on every commit.


Native validation at 393e26e: 2 native_image + 24 native_memory tests passed, i686 build successful, CRT attach EAX=1, MFC LoadLibraryA(msvcrt.dll) returned actual mapped base 78000000. Next deliberate missing trap: KERNEL32 SetErrorMode, MFC IAT 5f4cf2ac. Commit 139da48c66e2dbc2532d1bd25537441ae76983e1 enables existing stateful provider in native allowlist and tests previous mode return and reset. Local 25 native_memory tests and fresh MFC probe pending. No actual host error-dialog policy changes. Preserve launcher, legitimate user-supplied game only, no retail redistribution, respect licensing. Never touch main; skip CI.


Native x86: local validation at 975ba5a passed 25 native_memory tests and i686 build; MFC passed SetErrorMode and trapped at LocalAlloc IAT 5f4cf1f8. Source a4db443e8be608fbaad222ccef6138c81f654623 enables six local memory APIs with native fixed-pointer semantics, checked live allocation, zero-filled mmap backing, resize copy and release, error returns and regression native_memory_local_fixed_batch. Movable handles and modify flags rejected; resize currently moves fixed blocks even without LMEM_MOVEABLE, zero-size normalized to one byte, allocation ownership not separated from other live allocations; bootstrap limitations, not full Win32 fidelity. Validate 26 native_memory tests, i686 build and fresh MFC probe. Preserve launcher, legitimate user-supplied game only, no retail redistribution, respect licensing. Never touch main; skip CI.


Native x86: becd979 validated 26/26 native_memory tests and i686 build; MFC progressed to GlobalAlloc IAT 5f4cf1a4. Commit 2e99ce8324aefae98811297df0ff026083a3b647 adds six Global memory APIs, separate fixed/movable handle tracking, lock counts, resize preservation and regression native_memory_global_batch. Bootstrap limitations: no discard/modify flags, zero-size movable blocks use backing rather than discarded state, fixed resize without move permission fails, locked resize fails, no full Win32 fidelity. Validate 27 tests and fresh MFC probe. Preserve launcher, no main, [skip ci], legitimate user-supplied game only, no retail redistribution, respect licensing.


Native x86: 997d323 passed 27/27 native_memory tests and i686 build; MFC next traps at GlobalHandle IAT 5f4cf208, stack argument NULL. b61adb8 registers provider (interpreter fixed allocation fallback); bf1027e implements native reverse lookup of tracked global allocation base to handle, invalid/null returns zero and last error 6, extends global batch regression. Validate 27 tests and fresh MFC probe. MFC attach not complete. Preserve launcher, legitimate user-supplied files only, no redistribution, no main, [skip ci].


Native x86: 002a4fe validated 27 tests and build, MFC throws noncontinuable MSVC exception e06d7363 via MSVCRT RaiseException IAT 78036118. 56af769 and 05ce6c3 implement diagnostic exception record, bounded SEH chain walk and fail-closed RaiseException binding; expect 28 native_memory tests. Probe now deliberately aborts after NATIVE_EXCEPTION/NATIVE_SEH_CHAIN diagnostics; not actual delivery. Full register context capture, handler invocation, RtlUnwind and nonlocal transfer remain outstanding. Inspect exception arguments and handler addresses before implementing; no assumption GlobalHandle caused throw. Preserve launcher, no main, [skip ci], legitimate user-supplied game files only, no redistribution.


09c9830 validated 28/28 and build. MFC exception e06d7363 magic 19930520 ThrowInfo 5f4afa98 caller 5f41be2f, SEH chain empty. 306bfd8 adds bounded MSVC x86 type decoding, opt-in RECOIL_NATIVE_TRACE API arguments/results, synthetic FS registration preservation and metadata tests. Expect 30 tests. GDB disassemble 0x5f41bdf0..0x5f41be40 at abort and inspect NATIVE_CPP_TYPES and API trace. Actual context capture/delivery/unwind not implemented; no exception class confirmed yet. Preserve launcher, no main, [skip ci], legitimate user-supplied game only, no redistribution.


Native x86 0dd5e9c validated 30/30 serial native tests, i686 build, FS synthetic regression. Trace identifies CMemoryException caused by GlobalAlloc(0x2002,0x100) rejected error87; 51ff4f5 accepts GMEM_SHARE in alloc/realloc as single-process compatibility hint, extends global batch. 1e40652 uses width-preserving legacy wide casing (preserve original on expanding mappings), regression sharp-s; CRT 256->257 mapping was observed, exact input not dumped. Validate serial native_memory and lcmap_string_providers_case_map_and_size_strings, build and fresh traced MFC probe. Full NLS fidelity, cross-process sharing, SEH context/delivery/unwind outstanding. No main, launcher unchanged, [skip ci], legitimate user-supplied game files only, no redistribution.


7e36b5d validated 30/30 serial native tests, LCMapString regression, i686 build. MFC progressed past CMemoryException to USER32 RegisterWindowMessageA IAT 5f4cf518, caller 5f407b5d. 4d5f5e4 enables five USER32 bootstrap providers and native regression; 9c1a1f6 registers USER32 in live loader (previously kernel32 only). Expect 31 native tests; rerun guarded traced MFC probe. Cursor/icon handles synthetic, metrics fixed, no real window creation, remaining USER32 imports not audited exhaustively, MFC attach incomplete, full SEH pending. Preserve launcher, never main, [skip ci], legitimate user-supplied game only, no redistribution.


b50a57a validated 31/31 native tests and i686 build; MFC registered messages and queried metrics, next trap USER32 GetDC(NULL), IAT 5f4cf6e0 caller 5f407eb1. 22116d9 enables GetDC/ReleaseDC/GetSysColor/GetSysColorBrush/GetDeviceCaps/GetSystemPaletteEntries and screen DC regression; ec15a25 registers GDI32 in live loader. Expect 32 serial native tests and fresh traced probe. Existing synthetic caps/colors/palette, permissive ReleaseDC, no real host display; MFC attach and full SEH pending. Preserve launcher, no main, [skip ci], legitimate user-supplied files only, no redistribution.


Verified 32 native tests and CRT attach; combined MFC probe resolved msvcrt.dll to 78000000 and then trapped on GetCursorPos IAT 5f4cf688. Enabled 11 existing USER32 cursor/window query provider variants and added signed POINT roundtrip/null regression. Cursor and window state remain synthetic, not host input; local compile and MFC rerun pending. Preserve launcher, renderer, interpreter, future x64; legitimate user-supplied game only, no retail redistribution, respect licensing. Main untouched, skip CI.


### Native x86 allocator checkpoint (2026-12-28)
On `work/native-x86`, commit `e26dd50e007c9e2f8e0c440660908997bb4e4740` accepts LMEM_MOVEABLE for fixed LocalReAlloc, adds an MFC-shaped regression and reports bridge errors before abort. CRT attach returned 1; MFC attach entered and initial LocalAlloc(0,8) appeared successful. Reallocation failure remains a hypothesis pending live validation. General movable local handles and SEH delivery remain unimplemented. PC offline; compile/test/probe deferred. Next: build i686, run native_memory_local_fixed_batch, then native-bind-live --probe-mfc with user-supplied game/MFC/CRT. Preserve unrelated local log changes; never stage them accidentally. Game preservation only; legitimately acquired user-supplied installation, no retail assets/binaries bundled or ownership bypass; respect upstream licensing. Never touch main; commits end [skip ci].


## Native x86 continuation — 2026-12-28 (PC offline)

Active branch: `work/native-x86` only. Base confirmed `ad76873760d3becf0e456b15939d6e886449543d`. Source commits pushed:
- `c6274999dc433177dbd2012b897dfce200f0e751`: separate native local allocation ownership, fixed in-place resizing within existing mapped capacity, movable handles, lock counts, and expanded local allocator regression. Zero-size local requests still normalize to one byte; discard/modify semantics and full Win32 fidelity remain absent.
- `34c9addeb5b81c0e17a6c727fa8c698cc26c8b20`: native performance counter from monotonic elapsed time (10 MHz), selected existing software GDI/rectangle/class/cursor providers, OLE lifecycle and WINMM queries; explicit DirectSound failure clears the interface output. Added `native_memory_multimedia_and_gdi_bootstrap`. No audio playback or native Direct3D/DirectDraw COM integration yet.
- `f47d885598c323e557dd1e000499c6d3ccf7300e`: native live loader registers WINMM, DSOUND and OLE32.
- `5f099fd91be3289b2ce56976ed30e26d5ea0ff24`: native synchronous stdcall window callbacks, executable page validation, release mutable dispatch borrow before guest reentry, WM_NCCREATE/WM_CREATE phases with current WndProc re-read, cleanup on rejection. Added `native_memory_window_creation_reenters_provider` using synthetic executable instructions only.
- `c0056b7e5fc1596dc8eb296b78fd316723f8e92e`: native posted-message queue, Peek/Get distinction and WM_QUIT, filter and non-removing peek, existing limited TranslateMessage routing, no synthetic interpreter injection, CBT veto handling; added `native_memory_message_queue_without_synthetic_input`.

**Validation:** Source edits and remote commits confirmed; no fresh rustfmt, compiler, tests or retail probe performed. Last actual retail evidence remains CRT attach success then MFC allocator/bootstrap failure; the prior allocator fix and all above changes require local i686 validation. Native callback support is limited to synchronous 3/4-argument stdcall windows/hooks, not arbitrary callbacks, host event loop, native thread creation or SEH. No host keyboard/mouse capture, real window, rendering or audio playback. Existing shared window provider still has a CBT allocation leak when no hook is installed; native destruction/paint/timers and window focus behavior are incomplete. Native GetMessage fails closed if no queued event; no asynchronous source. Neither native entrypoint/gameplay nor MFC attach success may be claimed.

When PC is available, validate serially from the repository root (Fish):
```fish
git pull --ff-only origin work/native-x86
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features discovery-dispatch native_memory -- --test-threads=1
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features discovery-dispatch native_image -- --test-threads=1
cargo build --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features discovery-dispatch
```
Only on successful build, repeat existing traced `native-bind-live --probe-mfc "$game" "$mfc" "$crt"`. Capture full NATIVE_API and bridge error output. Next source priorities: COM vtable translation to native RX thunks with object lifetime and QueryInterface tests; mapped provider module/forwarder resolution; SEH context capture and exception dispatch/unwind (do not pretend RaiseException succeeds); timed native messages and real host input; DirectDraw/D3D and audio object integration. Preserve existing interpreter and launcher. Legitimately acquired user-supplied installation only; no retail files/assets bundled, no ownership bypass, respect upstream licensing. Never touch main; all commits end [skip ci].


### Native COM pointer publication follow-up

- `67f3b9f5dc6000e53aaae7727ded17362fe6a068`: added a GuestIo provider-pointer publication boundary in discovery dispatch. Default identity behavior preserves interpreter vtable semantics; DirectDraw root/view/surface/clipper/palette and DirectInput root/device vtable writes use it.
- `1fe0c5ab2edd2d8ade6702e041f5206c157e472e`: native LiveMemory translates provider identities through a checked map to RX thunks, with separate high binding IDs and registry ABI preservation. Enabled shared DirectDraw and DirectInput provider routing and synchronous DirectDraw enumeration callback. Native D3D2 prototype QueryInterface returns E_NOINTERFACE until its distinct publication path is adapted. Added `native_memory_com_vtables_are_executable_and_dispatch` (root AddRef/Release, IDirectDraw2 QueryInterface, DirectInput interface lifecycle through actual native thunks).
- `2006d2a067934b23365cf9652582fab9bd499997`: live loader registers DDRAW and prepares the COM method arena before binding imports.

These changes are **source implemented, not compiled or executed**. Existing software provider semantics are reused; no actual rendering, host input, host audio or retail attach/gameplay claim. Native DirectDraw surface/palette/clipper methods are admitted but need focused lifetime and framebuffer validation; inherited root/surface vtable allocation cleanup is incomplete. D3D2/D3D device/texture integration and complete SEH remain separate outstanding work. Run the serial i686 native tests above, then verify interpreter regressions under discovery-dispatch and default configuration, before the fresh user-PC MFC probe. No retail files or assets committed; no launcher edits; no main; skip CI.


## Native game-first continuation — 2026-12-28

User explicitly prioritized game execution and graphics, deferring audio. Keep the previously validated keyboard setup; this batch reuses the existing SDL2 `live::Window` / `live::Input` and DirectInput logic unchanged, not a new keyboard mapper. No new retail assets or binaries committed. Source commits (all [skip ci]):
- `edca8b40af217aff87acb4165f4abc8d45af4272`: D3D2 GuestAdapter publishes vtables through GuestIo::write_provider_pointer; interpreter default remains identity.
- `d88d602db5adab2c8046d92f545f39e983e25fbc`: native D3D2 COM thunk generation, removed previous native-only QI rejection, routes existing two/six-argument synchronous D3D enumeration callbacks; regression root vtable and retirement. Existing feature/env activation remains required (`d3d2-gpu-test`, `RECOIL_D3D2=1`).
- `1d2d987a8cda82918b9adfe316158b2623a55631`: opt-in actual game entry using same TEB/PEB/stack after DLL attachments; executable entry validation, file APIs routed to existing asset/overlay providers, Sleep and explicit ExitProcess termination; synthetic TEB reuse and file read tests.
- `b697ceb9e71647a885651aa56702fae956de4d18`: new `native-bind-live --probe-game`; deterministic dependency-first attachment of supplied modules, skips zero entry resource modules at attach stage, rejects cycles; canonical user installation root, logical guest C:\\ path, attachment order regression. Existing CRT/MFC-only modes and launcher unchanged.
- `0d5eed8052e4d86708aaa580836d3f91150659b5`: existing interactive window event pump, unchanged DirectInput keyboard/mouse state, timer/message wait integration, native primary surface BGRA conversion, existing menu/resource/GDI APIs; synthetic primary-frame regression. Pump is cooperative on import boundaries, not asynchronous during uninterrupted guest instructions.
- `d863434b40468bae75a737d1c5cb488e238aa714`: opt-in host window with `RECOIL_NATIVE_WINDOW=1`, requires interactive; optional RECOIL_FULLSCREEN.
- `254bf3c6d4cddaabc242d419cc4ec267c459f30e`, `51f0ed4a96480811878a60aa690fb0298abee01e`: stable opaque native provider-only module handles, dynamic named/ordinal GetProcAddress RX thunk cache, supplied PE modules take precedence, invalid FreeLibrary rejected, process-lifetime retention. Dynamic callable export regression.
- `e2537ac0d907a94fb1f5eb321d8f851a84637401`, `823cfab43a22b742c07923a2243376a791640d49`: native-only in-memory registry open/create/query/set/close, case-insensitive names, size/type/ERROR_MORE_DATA handling; unnamed manual/auto reset events and single/multiple waits, CompareFileTime, English default language ID. Native-specific registrations and existing MSVCP50 helpers and optional AVI unsupported-codec fallback. Registry/event regression. Registry is not persistent or seeded; no host registry access. Named events/security descriptors rejected; no actual native worker scheduling, infinite unsignaled wait fails closed. Optional video remains unavailable rather than fabricated; audio playback deferred.
- `daf639fa644aec64ad177ea20a2a903580ddbcde`, `c6b468de56dfe17c61773b5b4b7cc03e21373ee5`: bounded PE forwarded-export resolution against explicitly supplied modules or approved native provider thunks, cycle/depth limit and name/ordinal parser regression. Entryless resource images are permitted without executing them.

**Evidence vs implementation:** inspected the user-provided Recoil.exe import inventory locally with objdump; no retail content copied into repository. Native tests are authored, not compiled/run here. The user's earlier keyboard confirmation applies to their established setup; native integration itself is not validated yet. Last confirmed actual native execution remains CRT attachment with MFC blocked; no successful MFC/game entry, window or hardware rendering claim. The optional native game probe is source-complete at the entry transition, not a guarantee that startup completes. Native renderer remains prototype. Remaining known imported API gaps include native threads/SEH/unwind, SetCurrentDirectoryA and other file/path operations, dialog/network/shell paths; registry import/persistence and live D3D2 device/texture/surface lifetime validation. No ownership bypass, no distribution of user retail files. Native fails closed at unknown imports.

When the PC is back, first validate the existing serial tests, then the added D3D2/interactive configuration (i686 SDL2/OpenGL development libraries required if using interactive/GPU). Fish commands, from repository root:
```fish
git pull --ff-only origin work/native-x86
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features discovery-dispatch native_memory -- --test-threads=1
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features discovery-dispatch native_image -- --test-threads=1
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test native_memory -- --test-threads=1
cargo build --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test
```
Only after successful compilation and tests, repeat the existing `--probe-mfc "$game" "$mfc" "$crt"` with trace. If MFC returns successfully, use `env RECOIL_NATIVE_TRACE=1 RECOIL_NATIVE_WINDOW=1 RECOIL_D3D2=1 timeout 60s runtime/target/i686-unknown-linux-gnu/debug/recoil-runtime native-bind-live --probe-game "$game" "$mfc" "$crt"` plus other legitimately supplied dependency DLLs as needed. Keep logs untracked. For software fallback omit RECOIL_D3D2; for headless omit RECOIL_NATIVE_WINDOW. Never touch main; preserve interpreter and launcher; [skip ci] on every commit.


## Native startup, SEH, cooperative workers and graphics ownership — 2026-12-28

Base confirmed `46bcd0c94bf7cab7ea7b00daab75fc6055583a31`. Game-first priorities remain in force; existing native/interactive keyboard and mouse mapping, interpreter and launcher are unchanged. No added audio/video features.

Source commits pushed:
- `8cccd8ca3c8c893c487fef28fe5f7323191ecf10` and `8896fb5f74d5cbc0f687db1710d153dc67c2336e`: expose existing path normalization, add native C: guest working directory, Set/GetCurrentDirectoryA and GetFullPathNameA, normalize paths before invoking CreateFileA, FindFirstFileA, GetFileAttributesA and CreateDirectoryA. Only the mapped C: drive is supported; no UNC or other drive support. Also reject zero thunk binding ID (previous test expected rejection). Regression native_memory_current_directory_controls_game_file_reads.
- `602e3a1dae972e457acf088bc8e71f15a360cbff`, `7d7f3aecc0d02443a9bc86615fd06b3504493790`, `15bfae0b72f840ef04ab78d7050fc92710c4b2f2`: generic bounded registry configuration parser and opt-in RECOIL_NATIVE_REGISTRY path list. UTF-8 or UTF-16LE exports, ASCII ANSI strings, DWORD, binary and typed hex values, continuation lines, HKCU/HKLM/HKCR/HKU; reject unsupported deletion/non-ASCII ANSI strings rather than silently changing them. Imports are process-local only; no host registry access or persistent writes, no prepopulated retail values or licensing bypass. Test native_registry_import_utf16_and_typed_values. Set RECOIL_NATIVE_REGISTRY to the user's own exported configuration files, colon-separated on Linux, for --probe-game. No such files committed.
- `a1173a3baf750cc54de71b0ea116e4d8ad00e73f`: dedicated RaiseException thunk captures guest registers before ordinary bridge changes, builds x86 CONTEXT integer/control layout and logs it; opt-in RECOIL_NATIVE_SEH_SEARCH invokes bounded executable cdecl registration handlers. Only unchanged-context continuation for a continuable exception is supported. Noncontinuable continuation, changed contexts, nested/collided unwind and unhandled exceptions fail closed; no hardware signal conversion or RtlUnwind/longjmp/C++ unwind implemented. Test native_memory_exception_integer_context_layout verifies offsets and thunk entry/exit bytes, not live handler execution. Default remains diagnostic only.
- `5fed877d26998c5e6118babb4db0488111606bf0`: opt-in RECOIL_NATIVE_COOPERATIVE_THREADS creates thread records, supports suspended creation/resume, zero-time polls, GetExitCodeThread, infinite single-thread join executing a finite ready worker on a separate guest stack and TEB with shared PEB/provider state. Main TEB, thread ID and allocated TLS values are restored on return. Not parallel or preemptive, no general worker event waits, ExitThread nonlocal transfer or multi-thread waits; workers must return normally and no finite join scheduling. TLS slot free/reallocation during worker lifetime lacks generation tracking; not full thread ABI. Test native_memory_cooperative_worker_has_separate_teb_and_exit_code. Default remains disabled pending validation.
- `4df10382b15ff633d76a21a32354ede92c07a7a5`, `bf5997e0258ba4efed01897851be45694354625b`, `d10749402b26282fb41657935ee2e93f7c5cb304`: reclaim actual DirectDraw surface pixel and shared vtable allocations after final backing release, respecting D3D2 pins. Store ownership from successful creation rather than trusting guest-modifiable object memory; existing fixtures with external allocations are not freed. Test native_memory_d3d2_device_and_texture_keep_surface_alive_until_final_release exercises native COM calls, shared device/texture pins and final storage retirement. Root/clipper/palette cleanup and failure-path rollback still incomplete.

**Validation status:** all source changes committed remotely; no Rust compiler/Cargo in this execution environment, no fresh rustfmt, build, test, retail MFC attach or game execution. The last actual native retail checkpoint remains CRT attach successful, MFC incomplete. The SEH/worker modes are experimental and should not initially be enabled in the retail probe; run the existing serial i686 tests and synthetic regressions first. Run the D3D2 feature test for the new surface lifetime regression. Check both default interpreter and discovery-dispatch regressions before trusting the shared geometry cleanup. No claim of native gameplay or fixed graphics. Remaining: true native scheduling/thread exit and synchronization, full exception delivery/unwind, registry persistence/Windows codepage support, remaining file/dialog APIs, D3D2 actual device draw/texture rendering, MFC startup evidence. Audio/video, Android, launcher, modding deferred.

Validation commands from previous section remain authoritative. Additional focused tests: `native_registry_import_utf16_and_typed_values` under discovery-dispatch i686; `native_memory_d3d2_device_and_texture_keep_surface_alive_until_final_release` under d3d2-prototype i686. Once compiled and all local tests pass, fresh --probe-mfc before --probe-game; use optional registry file imports only with the user's authorized config. Keep logs untracked. Main untouched; every commit ends [skip ci]; user-supplied legitimate installation only, no retail binary/asset redistribution or ownership bypass, respect upstream licensing.


### Native retail validation — 2026-12-28

User validated 754/754 i686 d3d2-prototype tests. Interactive/GPU linking remains blocked by host-architecture C objects and missing 32-bit SDL2. Use the locally supplied legacy PE32 MSVCRT (preferred base 0x78000000), not Wine's CRT. Retail CRT attach returned 1; MFC passed GetCursorPos and LocalReAlloc with flag 2, then trapped at KERNEL32 lstrcpynA (IAT 0x5f4cf31c). Commit 8c2afb8 enables the existing shared provider in native dispatch. Rebuild and rerun MFC probe; this latest change is not yet locally tested. Keep experimental SEH and cooperative threads disabled initially.

Native retail follow-up: 8c2afb8 compiled and lstrcpynA returned its destination successfully. Next trap FindResourceA at IAT 0x5f4cf254, caller 0x5f402c21, module 0x5f400000, resource ID 0xe01, type RT_STRING (6). 4f79fb4 enables shared FindResourceA/LoadResource/LockResource/SizeofResource/LoadStringA providers; rebuild and validate retail MFC. No new regression tests or local build for this change yet.

Retail validation: 4f79fb4 compiled; FindResourceA returned 0x71000000, LoadStringA for 0xe000 returned zero (reason unverified). Next trap lstrcpyA at 0x5f4cf334, caller 0x5f4084d5. d7c3836 enables shared CrtStrcpy/CrtStrcmp and KernelLstrcatA/KernelLstrcmpiA providers for native dispatch. Rebuild and probe MFC; latest change untested, no new regression tests. ANSI comparisons retain existing byte/ASCII semantics.

Retail milestone: 4aad295 built successfully on i686 with d3d2-prototype. CRT and MFC both returned 1 from process attachment. --probe-game reached actual retail callers: FindWindowA at 0x0042e99f (recoilclass), LoadIconA at 0x0042e586, LoadCursorA at 0x0042e5a2, CreateSolidBrush at 0x0042e5af, followed by unidentified SIGILL. Next run GDB with --probe-game (not --probe-mfc) and match EIP to missing import trap. Optional MFC LoadLibraryA failed with 126 but attachment succeeded. Window creation and gameplay not yet validated; interactive linking remains blocked. No source changes in this checkpoint.


**Latest continuation:** See the interpreter/native startup parity audit at the top of this file; it supersedes older pending tasks.


Latest direction: native launcher integration checkpoint at the top supersedes archived priorities.


## Native launcher follow-up (2026-12-28)
- 5c138a8: route C: and D: guest paths through existing shared filesystem roots; other drives remain rejected. Regression extends native_full_path_syntax_does_not_authorize_storage with D:\\video\\intro_01.avi. No new host drive mapping or fabricated file results.
- 2507262: register successful FORMAT_MESSAGE_ALLOCATE_BUFFER results as fixed local blocks for LocalFree.
- 835902b: stop native dispatch after three identical automatic message-box responses (all native modes, not only headless); diagnostic guard, not a dialog UI implementation.
- All changes uncompiled and untested locally. Validate i686 d3d2-prototype tests, then bounded launcher probe; confirm actual file exists in user installation. Media detection and Mission 1 remain unverified. Interpreter remains reference; no ownership bypass or bundled assets.


### FormatMessageA repair (2026-12-28)
Commit `c7d0b78fe187f78b24698fc2f0c6d7e23e3d274c` corrects retail va_list indirection, argument arrays, numbered inserts, numeric formatting and raw ANSI strings. Synthetic template parser regression added; compilation, provider ABI integration tests and gameplay validation pending. Font fallback metrics and Signal Lost input provenance remain separate unresolved tasks. No retail assets bundled. Preserve legitimate user-supplied installation and upstream licensing.


### Briefing font and input diagnostics (2026-12-28)
User confirmed FormatMessageA ammunition fix in gameplay. Commits 4cb4d65, eb9d756, f8ffb48, e03b5fc add opt-in RECOIL_EUROSTILE_FAMILY local Fontconfig family override and bounded RECOIL_DINPUT_TRACE INPUT_KEY/DINPUT_KEY records correlated by sequence and timestamp. No change to GDI line metrics or retail panel visibility. Build and visual validation pending. Natural launch trace confirmed queue callers 0x442c63, 0x42eaf9, 0x41c55a, 0x42ee94; game acceptance 0x42eed0 and resource init 0x417810 reached. Difficulty/name storage remains unknown. No retail assets or fonts bundled.


### Retail save/load retention
User chose to retain retail save/load UI and serialization; no save states. `66621a6` adds native Home Load Game (Retail Menu), dispatching verified START without a NewGame request and handing off to the original graphical menu. User must choose Load there; direct dialog entry is not verified. `c3caff1` logs actual difficulty at selection readback, not mission initialization. Both changes await local compilation and gameplay validation. No Codex; preserve retail assets policy and branch isolation.


### Direct retail load investigation
User now requires fully native main menu and save selection, retaining retail serialization. Temporary retail redirect is not final. Live trace: handler 0x435a70 calls 0x4c0050 with ECX pointing to SavedGames\\as; first call succeeds, post-load 0x415630, state-zero branch stores persistent path at 0x4f3ec4 and sets 0x4f3ea8=1, pop(1), campaign 0x4f3e80 then game 0x4f3eb0. Second 0x4c0050 caller 0x42f081 fails native provider 237 GuestIo unmapped address. Commit 9baf44d logs provider identity/frame and memory bounds details; local rebuild and reproduction pending. Fix retail load before direct adapter. No Codex, no CI.

Provider 237 identified as kernel32.dll!EnterCriticalSection, MSVCRT caller 0x7800dd30, ECX=db2e4000, argument=0x20, unmapped read length 4. Investigate CRT object initialization and caller disassembly; do not ignore invalid lock. User reported loading-screen video regression with noisy diagnostics; source reverted exactly to c7a4950 in b886742. Video recovery not yet verified. Avoid hot-path logging.


### Save/load temporary stream repair (2026-12-28)
Retail tmpfile calls CreateFileA with CREATE_NEW and access 0xc0010000. Stale t1.* files caused NULL FILE* and fwrite -> EnterCriticalSection(0x20). Moving stale files aside restored loading locally. Commit b3c91d1 reports collisions as ERROR_FILE_EXISTS and unlinks newly created delete-on-close files while keeping their descriptors open. This is a narrow POSIX approximation, not general Windows delete-pending semantics; compilation and repeated load tests pending. Do not change CRT or graphics architecture. Green loading background and Controls crash remain open. Next: validate repeated save/load, then direct native Load Game, pause menu and settings/recovery restart. Preserve legitimate user-supplied installation, no retail assets/binaries bundled, respect upstream licensing.

### Native load startup timing
Commit `0e03e218`: defer load preflight for retail empty-stack sentinel 0xffffffff and null serializer, retaining existing timeout and invalid-index guard. User GDB idle menu confirmed top=1, active=1, pending=0, stack [0x4f3e70,0x4edc58], serializer non-null. Local compile and direct load validation pending. Preserve retail serialization and gameplay.

### Native load presentation
User confirmed save enumeration and `FRONTEND save loaded and campaign queued; waiting for retail game frame`, with audio playing but overlay remaining. Commit `f07c88d5` decouples overlay dismissal from saved path lifetime and cooperative thread identity, accepts gameplay state anywhere on bounded manager stack, retains nonuniform primary frame and existing timeout. Retail loader unchanged. Local compile and restored gameplay validation pending.

### Load presentation counter
User confirmed restored gameplay appears after 90-second overlay timeout even with f07c88d5. Commits 66ccffa1 and 7ea0b460 arm a primary-copy baseline only after successful retail load queueing; dismiss on a subsequent copy and nonuniform readable primary frame, independent of manager state. Timeout retained. Local validation pending; an intermediate nonuniform campaign frame could appear before gameplay, or a renderer without primary copies could still time out. No serializer changes.

### Reactive green load masking
User confirmed direct load works but green appears after first overlay dismissal. Commits 00f62385, 61092247, f9259b56 retain a bounded 90-second masking window after first valid fresh nonuniform non-green frame; subsequent near-uniform green BGRA frames substitute host loading artwork without retaining frontend input ownership. Detector regression added; thresholds and actual retail clear color require local validation. Mask expires by time, not sustained gameplay detection. No retail serialization changes.


### Experimental sprite offset correction
Opt-in `RECOIL_SPRITE_OFFSET_FIX=1` installs a startup-only in-memory hook at verified retail call 0x4b9911, clearing EBP+0xa944 and EBP+0xa948 before tail-transferring to 0x4a6840. Inspired by DustTheory/recoil-patch sprite initialization findings; no external DLL or assets. Hash and original call bytes required, RX restored before execution. No resolution, font, save or gameplay changes. Validate at 640x480 first; compilation and gameplay pending. Disable by omitting the flag.


### Native hardware profiling
RECOIL_HW_PROFILE=1 now lazily activates on GPU scene completion and samples scene-followed-by-primary-flip intervals after 12 warmup flips (default 120, configurable 12–120). This measures hardware frame throughput, not interpreter updates or SDL refreshes; guest timing unavailable (NaN), window timings not wired. May include 3D loading scenes; benchmark uninterrupted gameplay. No renderer changes. Local compilation/tests pending. Disable capture and verbose traces when benchmarking.


Native profiling follow-up: HW_NATIVE_TIMING reports actual cooperative scheduler idle sleeps, inclusive synchronous provider dispatch and window pump, pixel conversion and SDL presentation. Inclusive phases overlap existing GPU timings; do not sum them. Guest execution remains residual, not directly measured; worker execution and requested wait durations not separately attributed. No behavior changes. Local build/test pending.


Native provider hotspot profiling: HW_PROVIDER lists top 20 binding IDs by inclusive synchronous boundary time, API identity (including registered COM symbol), calls, per-frame cost, mean and max. Window pumping is included; deferred waits/callbacks are excluded. Final flip crossing measurement boundary may be omitted. Local compilation/test pending; benchmark with RECOIL_HW_PROFILE=1 and no verbose traces. No behavior changes.


Native performance: profile measured 9.475 FPS, Device slots 29/23 cost 68.727/27.880 ms per frame inclusive. First optimization batches inline TEB TLS mirroring into one checked read and one checked write per boundary, retaining allocated-slot and per-thread semantics and last-error handling. No provider bypass or rendering changes. Assumes contiguous mapped inline TEB (existing native allocation). Benchmark and existing TLS regressions locally; improvement not yet measured.


Hardware optimization follow-up: TLS batching benchmark 9.011 FPS versus 9.475 previously; no demonstrated gain. Device slots 23/29/30 now bypass redundant full registry pruning and surface pin reconciliation, retaining existing invoke argument/object validation and draw snapshots. required_surfaces depends on target and registered texture map, not bound texture or queued draws. All other methods retain lifetime synchronization. Slot 29 is DrawPrimitive; 30 is DrawIndexedPrimitive. Assumes ownership changes use existing synchronized live paths. Classification regression added; local compilation, lifetime tests and benchmark pending. No HUD or widescreen changes.


Performance checkpoint: a97617f measured 59.294 FPS at 60 cap and 80.584 FPS at 120 cap (12.41 ms). GPU texture cache already persists immutable snapshot IDs across frames. Next optimization caches linked shader uniform locations per EGL target and sampler parameters per cached texture, still applying all parameters on new uploads and changes, including uncached ID zero. Sampler uniform and active texture unit set once per scene. No cache identity, invalidation, draw order, or pixel semantics changes. Upload timing includes sampler setup, not just actual uploads. Local build, GPU regressions and benchmark pending; 120 FPS target not guaranteed.


GPU cache follow-up: f0cd576 measured 81.478 FPS at 120 cap (12.27 ms). Replace 128 direct-mapped entries with 512 entries, eight-way set associative LRU and 64 MiB estimated RGBA payload budget per EGL target. Oversized or zero-ID textures remain transient; existing snapshot identity and sampler updates retained. HW_TEXTURE_CACHE reports interval hits/uploads/evictions and resident estimated bytes every 120 scenes when profiling; intervals need not align with warmup. Budget excludes driver overhead. Local build, visual/GPU regression and benchmark pending.


Texture identity follow-up: de1ed3f measured 78.517 FPS, zero GPU evictions over 6480 scenes, resident ~7 MiB despite repeated uploads. Rust fallback and oversized packed snapshots previously used ID zero. Cache exact decoded RGBA snapshots by surface/keyed flag, dimensions and byte equality, shared global unique IDs with packed path. Bound fallback cache to 32 entries of <=1 MiB each, clear on capacity; larger textures remain transient. Queued Arc snapshots immutable. GPU counters now distinguish transient uploads. Decoding still occurs before comparison; performance gain not guaranteed. Regression covers equality, mutation, key separation and size bound. Local build/tests pending.


Presentation follow-up: 5d80e3c measured 110.539 FPS at 120 cap, upload 0.02 ms, zero transient uploads. Uncapped measured 49.818 FPS with conversion 8.67 ms and presentation 3.20 ms. Native service polls every 2 ms and uncapped refresh was always due. Coalesce uncapped gameplay refresh by primary identity/copy generation, with 16 ms periodic fallback for direct writes/palette changes; preserve frontend/menu/loading and capped behavior, input/audio pumping unchanged. Regression for generation and fallback. Direct writes may be displayed at fallback cadence; local visual/build/benchmark validation pending. No claim of 120 FPS yet.


## 2026-12-28: native hardware hot-path optimization pass

Baseline HEAD `2e2eb23a09b9b84c0035cc26a197a5d36a924401`; user confirmed uncapped hardware throughput 114.965 FPS / 8.70 ms (120 scenes/flips, provider 8.21 ms inclusive, pump 1.78 ms inclusive, readback 1.39 ms, transfer 0.98 ms, conversion 1.08 ms, present 0.56 ms, draw 0.41 ms, submit 1.80 ms). Target >=125 FPS / <=8.00 ms; inclusive phases overlap. No new performance measurement yet.

- Shared GuestIo defaults retain owned read and read/modify/write semantics. Native checked synchronous views avoid temporary copies for primary conversion, packed texture comparison, depth-clear scan, TLS import and argument decode; checked native u32 reads avoid heap allocation. Native RGB565 GPU writeback merges in place only after full read/write permission and span checks; row-sliced conversion preserves old truncation, vertical orientation, untouched pixels and padding. No guest reentry while a native view is held.
- Packed snapshots compare exact bytes, dimensions, pitch, alpha and key before decoding; cached payload becomes owned on a miss. Larger packed atlases up to 1 MiB decoded/512 KiB packed use the same cache, with 32 MiB aggregate packed+decoded cache budget and 128 entry limit (queued Arcs may independently retain snapshots). Oversized and non-packed formats retain existing fallback.
- GPU target reuses the RGBA readback allocation after successful scene transfer/capture. GLES state/uniform calls are coalesced only within ordinary scenes; first draw resets all state, diagnostic routes do not coalesce state, vertex pointers still set on every draw. Cached texture binding skips identical hits, but uploads and transient deletion invalidate/rebind as needed.
- SDL direct-surface exact BGRA32 unscaled path copies directly into locked pitch-aware window storage; existing SDL blit/scaling and software renderer remain fallback. No event-pump cadence, audio, input, scene/flip, pacing, or guest simulation changes. The interpreter reference remains on untouched work/discovery-shadow.
- Full synchronous GPU readback and guest RGB565 coherence remain required. Direct GPU presentation or deferred readback would need a separate verified synchronization contract covering CPU locks, GDI, blits, HUD and capture; not implemented. Guest timing remains unavailable. Existing HUD/loading issues not addressed. No retail content, ownership/media change, or new dependencies.

Regression additions: native_memory_checked_views_and_updates_preserve_bounds, packed_texture_view_compares_metadata_and_owns_queued_bytes, large_packed_atlas_reuses_exact_snapshot_without_decoding_again, gpu_cached_state_and_reused_readback_preserve_scene_pixels; retain existing readback/padding, texture mutation, depth/blend, native TLS and lifetime tests. Source-only review; no local compilation or retail test run. Validate on user PC with established i686 library environment:
```fish
git pull --ff-only origin work/native-x86
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test -- --test-threads=1
env RECOIL_HW_PROFILE=1 RECOIL_HW_FRAMES=120 fish runtime/tools/play_recoil.fish --frontend --hardware --fps 0
set log (/usr/bin/ls -t "$HOME/.local/state/recoil-runtime/logs/"play-* | head -n 1)
rg 'Frame cap|HW_PROFILE|HW_NATIVE_TIMING|HW_PROVIDER|HW_TEXTURE_CACHE' "$log"
```
Compare same mission/view/resolution, repeat runs, verify HUD, textures, loading/menu, save/load, audio/input and software path. No CI/Codex, only work/native-x86, commit [skip ci]; lawful user-supplied installation, no bundled retail assets or ownership bypass, upstream licensing respected.


### Exact SIMD conversion follow-up

First hot-path batch pushed as `dfe12545e4a062ac32997001daf8ddd80d73dd90`. Add runtime SSE2-detected x86/x86_64 row conversion in both directions: RGB565 -> BGRA uses exact rounded channel expansion (verified all 32/64 scalar channel inputs against multiply/shift formulas), and RGBA -> RGB565 preserves previous bit truncation, alpha ignore, orientation and region/pitch behavior. Eight pixels per vector iteration, unaligned accesses within validated row slices, scalar tail and portable fallback. Regressions `rgb565_bgra_simd_matches_scalar_for_every_word_and_pitched_tail` and `rgba_to_rgb565_simd_matches_scalar_with_tails_and_padding` compare scalar vs dispatched output. Rust tests/compilation, EGL/SDL and gameplay benchmark remain local validation tasks; no measured FPS gain claimed. No new dependency, no game asset or architectural changes.


### Native flip and geometry submission follow-up

SIMD batch pushed as `801805d8eb8c6763ce7a05cdbe87e1d289c8a476`. For same-size, paired-clipped, unkeyed non-overlapping DirectDraw copies, use a shared checked row-copy operation. Native preflights both complete spans and copies tight surfaces once, pitched surfaces row-by-row without per-row allocation or registry lookups. Reject invalid/overlapping native spans; other adapters retain the old checked per-row copies, and keyed, stretched and overlapping blits retain their existing snapshot/resampling paths. Successful flip/copy counters and pacing unchanged. D3D2 vertex/index reads now use checked views before constructing owned immutable submission data; fixed ABI reads maintain owned results. Added `native_memory_copy_rows_preserves_padding_and_preflights_entire_span`, with existing clipping, source-key, overlap and geometry regressions retained. No compiler or gameplay run; compare flip/submit and provider costs locally. No CI, no Codex, no other branch or asset changes.


## 2026-12-28: sampled HUD composition diagnostics (native x86)

Starting HEAD `6d1122b1fe3131e033d50567715e2a1593f5552d`. User reports 166.545 FPS uncapped after the optimization batches (previous 114.965 FPS baseline); performance work is parked. Software HUD is correct, hardware HUD background/panels missing; source color key is present (including explicit zero), and sprite-offset experiment did not resolve it. Prior composition grep was empty: the launcher forwarded RECOIL_COMPOSITION_TRACE only with RECOIL_CAPTURE_DIR. The independent flag now works with software and hardware, and the launcher writes an enable marker.

Diagnostic-only instrumentation: successful BeginScene, EndScene before GPU render, quantized top-down RGB565 GPU readback, guest after writeback, screen-sized DirectDraw color fills/Blt/BltFast before/after with source and rectangles/flags/key/caller, and Flip source/destination before/after. COMPOSITION lines carry primary-copy generation, surface handle, size, pitch, bpp, top quarter/middle half/bottom quarter and selected-rect signatures as FNV-1a packed-byte hash (hex)/nonzero pixel count (decimal), excluding padding. The GPU selected rectangle should match guest after writeback; outside-viewport bands may differ legitimately. Blit rectangles are individually clamped for observation, not a claim of exact paired clipping/resampling or that nonzero pixels equal HUD coverage. Sampling is generations modulo 120 = 0 or 1; per-thread per-generation cap of 128 blit/fill and 32 scene/flip operations prevents startup floods. Tracing off by default; no extra GPU sync, changes to rendering semantics, conversion, readback, interpreter fallback, ownership checks or retail assets. Trace mode adds CPU reads/hashing and is not for benchmarks. Software has no D3D scene/readback markers.

Added synthetic `composition_signature_ignores_padding_and_counts_pixels` and `composition_readback_quantization_matches_top_down_guest_words`. No local compilation/testing (user runs tests). Validate from branch in Fish:
```fish
git pull --ff-only origin work/native-x86
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test composition_ -- --test-threads=1
env RECOIL_COMPOSITION_TRACE=1 fish runtime/tools/play_recoil.fish --frontend --hardware --fps 60
set log (/usr/bin/ls -t "$HOME/.local/state/recoil-runtime/logs/"play-* | head -n 1)
rg 'COMPOSITION' "$log" | tail -n 160
```
Reach Mission 1 gameplay, keep HUD visible at least a few seconds, exit, then capture. Repeat software (omit --hardware) with a separate log if useful. Compare BLT_AFTER against BEGINSCENE/ENDSCENE_BEFORE on the same handle, GPU selected vs ENDSCENE_AFTER_WRITEBACK, then FLIP_SOURCE vs FLIP_AFTER for same-sized full copies. This identifies a stage of loss, not a confirmed cause or a HUD fix. Never upload retail pixel captures. No Codex, no CI, no main or reference-branch changes; user-provided lawful installation required.


## 2026-12-28: hardware HUD texture-state semantics follow-up

Starting HEAD `2b101bb60a529c36e58897c56e23130f1898a1d9`. User composition evidence: sampled GPU RGB565 readback and guest after-writeback match; Flip source and destination match. Post-scene blits still modify frame regions; this is not proof of which missing HUD pixels are affected. Software HUD works. The 166.545 FPS prior uncapped baseline remains the comparison point, not a measurement of this patch.

- Reviewed DirectDraw copy/key path (packed equality, including explicit zero keys; preserved destination on match); software renders guest pixels directly and does not share the GPU shader. Reviewed D3D2 texture decoding, shader alpha modes, depth functions/write mask, culling/Y flip, TL reciprocal W, scissor and sampler state. No changes to depth/cull/viewport, pixel-center convention or scene clearing in this batch; those remain candidates if HUD still fails. GPU clear before each scene can overwrite pre-scene guest color; fixing that needs separate evidence and synchronization design, not black masking.
- Legacy D3DTBLEND_MODULATE (2) uses modulated RGB and uses texture alpha for alpha-bearing formats, diffuse alpha for RGB textures. Previously shader always used diffuse alpha. Select an internal shader mode 9 only for draws with real alpha-mask textures, leaving guest Set/GetRenderState(21) unchanged and keeping immutable snapshots. Mode 4 still multiplies the two alpha values. References (semantics only, no third-party code copied): https://library.thedatadungeon.com/directx2/html/dire8uwp.content.htm and https://goma.googlesource.com/wine/+/refs/tags/wine-1.3.31/dlls/ddraw/device.c.
- Remove the categorical rejection of RGB color-keyed textures with linear min/mag filtering. Existing exact packed-color key expansion sets alpha zero before sampling; GLES filters RGBA, then shader rejects zero coverage and applies the selected combiner/alpha test. This matches the documented general approach (https://developer.download.nvidia.com/assets/gamedev/docs/ColorKey.pdf). Partial filtered coverage follows the existing blend/alpha mode, and historical driver-specific fringe/threshold behavior is not claimed identical. Genuine alpha textures combined with explicit keys and unsupported formats remain rejected. No evidence yet that retail actually requested the rejected combination. Existing HUD_D3D trace distinguishes guest blend vs shader blend.
- Regressions `hud_texture_state_preserves_modulate_alpha_and_filtered_rgb_keys` and `hud_texture_modulate_alpha_and_filtered_key_reach_gpu`: ARGB4444 alpha selection vs RGB, explicit zero key and unchanged linear state, guest state roundtrip, shader alpha rejection and partial bilinear coverage. Retain all existing texture-cache, blend/depth, scene and software tests. No new readback, texture upload, memory allocation in normal submission, or change to the previous performance optimization paths; runtime performance and graphical fidelity must still be verified locally.

Validation (Fish, established local i686 EGL/GLES libraries):
```fish
git pull --ff-only origin work/native-x86
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test hud_texture_ -- --test-threads=1
fish runtime/tools/play_recoil.fish --frontend --hardware --fps 60
```
Compare Mission 1 HUD and world against the working software path. If still absent, try existing isolated `RECOIL_D3D2_DIAGNOSTIC=depth` and `cull` independently; do not interpret those debug overrides as fixes. If neither changes HUD, investigate pre-scene color and exact geometry/viewport coverage next. No local build or gameplay run, no CI/Codex, no main/reference branch edits. Require user-owned installed retail game; no retail assets/binaries or ownership bypass; respect upstream licensing.


### HUD fragment isolation (353c5e49)
Hardware HUD remains black with depth and cull diagnostics; depth override restores the pale band. Added independent RECOIL_D3D2_DIAGNOSTIC modes alpha, blend, key, fog in d3d2_gpu.c. Test individually, starting with alpha. Default rendering unchanged; local compilation, gameplay and performance validation pending.


### Experimental native resolution
User visually confirmed HUD restored with RECOIL_D3D2_DIAGNOSTIC=preserve (922b0e14). acaca3dc/b69c6acf/f0b6c080 add hash-guarded startup video initialization hook at 0x004a7990 and one-shot --render-resolution option, based on DustTheory/recoil-patch address research. Test 1024x768 then 1920x1080 with preserve. No HUD asset adaptation, mode ID/menu changes or camera projection correction yet; no compile/test or performance validation. Original game files untouched, no bundled assets or ownership bypass. Main untouched, no Codex, [skip ci].


### Experimental HUD widening (2026-12-29)
Native branch through 389422f0 adds an opt-in named-image loader call-site patch at 0x46d904, enabled by RECOIL_HUD_WIDEN=1 with explicit render resolution and verified retail hash. Raw x86 thunk is NOT independently validated; do not enable until branch targets, name matching, pixel loops and CRT ABI are verified. Rust resize/metadata/adapter tests are separate from the executable thunk and do not prove its correctness. Keep RECOIL_D3D2_DIAGNOSTIC=preserve for HUD persistence. Default path unchanged. Full UI scaling and Signal Lost remain open. User runs local compilation and gameplay; no Codex, no CI, never main. Use legitimately acquired installed game only; no retail assets bundled or ownership bypass.


## Initial modern-resolution milestone — implementation checklist

Scope: original retail assets only; native backend remains an acceleration of the existing compatibility runtime. reRECOIL is a research reference, not a dependency. No replacement executable/assets, ownership bypass, new media requirements, or dgVoodoo dependency.

### P0 — DPI-based HUD scaling
- [x] Bounded percentage policy and unit-test source (4dfb693).
- [x] Runtime configuration and launcher forwarding (01b9431, 1436242).
- [x] Checked anchor-relative coordinate helper and test source (e75b9fd).
- [ ] Compile and run new policy/coordinate tests on i686; not yet validated.
- [ ] Verify scale caps per supported mode against reference; 900p threshold provisional.
- [ ] Map retail HUD-specific callers of sprite dispatcher and both rendering paths; verify addresses and ABI against retail hash.
- [ ] Connect effective scale to HUD-only layout, before clipping; preserve source rectangles and 3D geometry.
- [ ] Scale left/right/center and top/bottom anchored elements, fonts, rear-view display and reticle as appropriate.
- [ ] Verify 100% identity and configurable 100–300% with mode caps.

### P0 — Widescreen HUD composition
- [x] Native render-resolution initialization works in gameplay at 1024x768 and 1920x1080.
- [x] Framebuffer preservation restores HUD with RECOIL_D3D2_DIAGNOSTIC=preserve.
- [x] Experimental named-image widening thunk passed 10 HUD tests on i686 (f4b22a5); live 1080p widening did NOT fix green gaps.
- [ ] Trace actual named-image loader calls and rejection reasons; inspect direct locked-surface CPU drawing as well as Blt/D3D paths.
- [ ] Determine actual background layout and independently implement full-width composition using original assets; avoid stretching decorative end caps where possible.
- [ ] Make correct framebuffer persistence normal behavior after validation; preserve explicit clears and depth semantics.
- [ ] Retire or retain failed widening experiment only as an explicitly diagnostic option.
- [ ] Validate HUD across missions, weapon changes, damage, rear view, menus and transitions.

### P0 — Menu and briefing scaling
- [ ] Map menu, dialog, briefing, font and image layout routines.
- [ ] Apply consistent scale and anchoring, preserving original alignment.
- [ ] Transform input/hitboxes inversely where necessary; verify keyboard and mouse.
- [ ] Investigate recurring Signal Lost and missing briefing preview independently; cause not established.

### P1 — Widescreen projection
- [ ] Map retail camera projection/FOV and viewport setup.
- [ ] Correct aspect-dependent projection without changing simulation or original 4:3 behavior.
- [ ] Verify crosshair, rear-view projection, clipping and scripted cameras.

### Validation and release gates
- [ ] Run local i686 compilation and regression suite; user performs local commands, no Codex.
- [ ] Compare 640x480 and 1024x768 against retail/interpreter baseline.
- [ ] Validate 1920x1080, 2560x1440, 3840x2160; also 720p/800p/900p supported modes.
- [ ] Record screenshots, logs, actual gameplay performance and remaining defects.
- [ ] Preserve software renderer and default behavior when experiments disabled.
- [ ] Update both handoffs after each substantial batch; never touch main; every commit ends [skip ci]; no CI until 2027-01-01.

Deferred: replacement textures, HD HUD assets, custom archives and 32-bit replacement texture support belong to future mod support. Audio, timing and other rendering improvements are outside this initial milestone unless required to resolve a listed blocker.


## 2026-12-29 — reRECOIL compatibility batch 1: verified UI displacement and color load

Base HEAD `76cf0a116c7045c942c620d0b52b71334e5e59bd`. Handoffs and user-supplied 1080p `recoil-ui-full.txt` inspected. The latest trace has 40 UI_SCALE_BLT, 30 UI_GEOMETRY, 153 LOCK / 152 UNLOCK, no UI_FAST_CANDIDATE, and no VIEWPORT_CLEAR markers. In particular (412,414,559,443) became (0,288,294,346) at 200%; the quadrant heuristic confused an interior widget with a screen-edge anchor. CPU lock/unlock changes establish real guest writes, not which individual panel/font was drawn. A generic Blt caller is not sufficient to classify the owning layout or to change input hitboxes.

Reference research: supplied Play Recoil changelog (pasted 2026-12-28, 1.0.9.2 and 1.0.8.2 program/data changes; older retail/OEM/demo release history is historical context), installer manifest, extracted MIT license and executable consulted, never added to this repo. Supplied retail SHA256 22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0; reference SHA256 ac892709695641e39880e045be31e6e7a48a92bf7bde5332ccdba1ac85e6d57b matches installer manifest. Comparative objdump: retail .text at 0x401000 size 0xca9e8 vs reference 0x13fe72; identical VMAs do not correspond. Retail 0x4a69e0 implements clipped sprite rectangles, invokes Blt returning at 0x4a6b0d; direct wrapper at 0x48f500 returns from this call at 0x48f538. Verified stack offsets from native COM entry argument_base: +0x44 for wrapper return, +0x5c for direct call above wrapper; require a matching direct CALL rel32 to wrapper for origin trace. Lock 0x4a8085 and Unlock 0x4a80ce have parent return at argument_base+0x20/+0xc respectively. Reference executable has a DPI-scale diagnostic string but does not establish address equivalence or a retail patch site. No reference instructions, replacement assets, patched executable or game code imported.

### Per-fix checklist

- [x] **P0 UI DPI displacement (runtime defect):** replace quarter-screen heuristic with explicit axis-anchor helper; generic interior sprites scale about their own center, and only within a small (32px) edge margin choose a provisional edge anchor. Reject transformations outside the target instead of forcibly shifting sprites; the existing raw rectangle then remains. Explicit 100% identity and original resolution caps unchanged, still opt-in via RECOIL_UI_SCALE. Regression reproduces the actual traced rectangles and validates checked bounds. This is a safer experiment, NOT a completed semantic HUD/menu layout.
- [x] **P0 CPU/Blt evidence:** UI_SPRITE_ORIGIN now reports verified direct owner return above the generic wrapper; UI_SURFACE_LOCK/UNLOCK logs parent return. Bounded and trace-only. Need local trace with scale 100 and 200, including menu/briefing and gameplay (separate logs).
- [x] **P0 framebuffer persistence (runtime defect):** modern explicit render-resolution path now seeds guest color before GPU draws unless a successful guest color+depth clear was requested; one-shot pending clear flags consumed after successful scene, cleared on abort. Full viewport depth-only Clear supported by keeping guest color; color-only, partial or post-geometry clears remain unsupported (no shared nonuniform depth). `RECOIL_D3D2_DIAGNOSTIC=compose` enables normal explicit-clear-aware color composition even at original resolution, `clear` compares legacy implicit-clear behavior, existing `preserve` force override retained for isolated diagnosis. Retail-resolution default without explicit render override, software renderer, native acceleration/fallback unchanged. CPU writes before EndScene become the seed; GPU still clears depth independently as before. No claim of mid-scene CPU/GPU ordering or nonuniform depth import. Added pure policy/lifetime and synthetic GPU seed orientation/clip regression source. Modern composition adds guest decode/upload cost; previous 166.545 FPS baseline is not a measurement of this change.
- [ ] **P0 semantic anchoring / widened backgrounds and CPU HUD/fonts:** trace owner + map actual retail layout, hit-test and CPU pixel loops; the reference changelog describes GPU HUD rendering, flexible layout, scaled menus, and revised images; original assets retained. Existing experimental named-image widening did not fix gaps. Do not infer asset shape or copy reference HUD/data. Need UI origin traces and actual named image names/widths.
- [ ] **P0 menu/briefing/hitboxes:** reference documents left-aligned vertically centered menus, non-antialiased 100% text, scalable dialog/briefing and font selection; map retail widget layout and bounds together before applying transforms. Current experimental sprite scaling does not fix CPU text, menu hitboxes or preview. No global input scaling.
- [ ] **P0 transparency/occlusion:** reference reports a retail transparent polygon capacity issue and visibility defects, separate from runtime color-key/alpha and implicit color clearing. Existing key/filter fixes retained; no evidence yet for shared-world occlusion, depth retention or exact polygon cap patch. Preserve explicit depth/alpha/cull state; compare scene captures and reference retail behavior.
- [ ] **P0 Signal Lost and objectives:** no verified equivalent reference changelog entry for persistent Signal Lost; other objective panel/map/readout and camera/HUD state bugs are retail candidates. Need retail objective/lock text selection and call trace; no blind suppression of messages.
- [ ] **P1 camera FOV/projection and HUD map aspect:** reference calibrates FOV for new aspect groups and corrects independent X/Y map scale; no matching retail routine identified. TL coordinates already projected, so avoid scaling all 3D vertices.
- [ ] **P1 time and simulation:** reference describes 25 Hz-equivalent gameplay at up to 200 FPS and real-time weapon rates, damping, handling, heat/freezing, pickup motion, weather, AI, turret turning and mouse steering. Runtime frame cap only controls presentation/guest cadence; prove update step and time sources at 25/60/120 before changing simulation. No global sleep/time spoof or copied binary patch.
- [ ] **P1 weapons/AI/physics:** reference also describes collision nearest-hit and swept motion, underwater/mode handling, beam and projectile lifecycle, enemy targeting/range/activation, carrier/self-hit, fire timing, animation and pickup/reward issues. These are reported retail defects or fan changes, not confirmed runtime regressions. Need independent retail reproducer, routine mapping and synthetic regression per issue. Do not rewrite simulation architecture or change balance by assumption.
- [ ] **P1 input:** focus restoration, modifiers, mouse-only bindings, mouse steering, joystick axes/force feedback are reference retail candidates; compare runtime host events and original DirectInput/Win32 behavior first.
- [ ] **P2 audio/movie:** reference notes engine audio/channel sharing, objective ducking, sound state, audio device failure, movie/skip/focus and local codec issues. Validate existing compatibility providers on installed game; no bundled codec/music or ownership/media architecture changes.
- [ ] **Additional reference program fixes:** save/load lifecycle and validation, texture memory and display recovery, resource exhaustion/memory safety, difficulty and script crashes, network protocol/lobby, settings/localization and window behavior need distinct reproductions. New gameplay mechanics (brake, New Game+, reticle variants, aim assist, etc.) are features, not required compatibility fixes. Multiplayer protocol changes deferred; do not break retail compatibility. Older demo/OEM changes are not evidence of a defect in final retail.
- [ ] **Reference data sections:** mission geometry, visibility/placement/patrols, animation/model corrections, map outlines, sounds, revised HUD/32-bit images and true-color textures are data changes, not safe drop-in runtime fixes; do not distribute or reconstruct them. Deferred to separate mod support with lawful user-provided content.
- [ ] **Validation:** user runs all Rust/i686/EGL compilation and gameplay, no CI/Codex. Never touch main; only work/native-x86, every commit ends [skip ci]. Require legitimately acquired installed game.

```fish
git pull --ff-only origin work/native-x86
fish -n runtime/tools/play_recoil.fish
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test composition_ -- --test-threads=1
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test ui_sprite_rect -- --test-threads=1
env RECOIL_UI_SCALE=200 RECOIL_UI_TRACE=1 RECOIL_COMPOSITION_TRACE=1 RECOIL_SPRITE_OFFSET_FIX=1 fish runtime/tools/play_recoil.fish --frontend --hardware --fps 60 --render-resolution 1920x1080 --resolution 1920x1080
set log (/usr/bin/ls -t "$HOME/.local/state/recoil-runtime/logs/"play-* | head -n 1)
rg 'UI_SPRITE_ORIGIN|UI_SCALE_BLT|UI_SURFACE_|COLOR_LOAD|VIEWPORT_CLEAR|UI_GEOMETRY|HUD_BLT' "$log" > /tmp/recoil-ui-composition.txt
```

Repeat with UI scale 100, then original 640x480 with diagnostic compose and without any diagnostic, then software (omit --hardware). Keep logs separate. Compare normal modern composition against explicit diagnostic clear/preserve. Benchmark uncapped separately with traces disabled and RECOIL_HW_PROFILE=1 RECOIL_HW_FRAMES=120; test menu interaction, mission briefing, HUD/background, depth/transparent world and Signal Lost. No local compile/test or actual FPS run performed in this batch.


### reRECOIL batch 2 — presentation/hitbox and focus input parity

Batch 1 pushed and verified as `8c0a48682729e118a90b824475caab5cd27968df`. Source audit found a separate host/runtime bug: direct SDL surface presents an aspect-fit picture, but only the native frontend (not the legacy menu or uncaptured cursor) previously inverted that mapping. The software SDL renderer already translates absolute events through its logical size. Shared integer aspect-fit rectangle and inverse transform now cover both host menu modes and uncaptured cursor, account for differing window/surface pixel dimensions, reject clicks in bars, and leave captured relative DirectInput motion alone. SDL relative-motion scaling is disabled on the software SDL presenter to match device delta semantics across presenter scale changes (SDL2 documentation: https://wiki.libsdl.org/SDL2/SDL_HINT_MOUSE_RELATIVE_SCALING and https://wiki.libsdl.org/SDL2/SDL_RenderSetLogicalSize). Original same-size coordinates are identity. Retail menu widget/HUD-specific scaling is still unimplemented.

- [x] Runtime direct-surface absolute mouse/hitbox mapping and bars; regression source exercises 640x480 identity, 1920x1080 letterbox, high-DPI window/surface mismatch, 4:3 window with 16:9 frame, boundaries and zero size.
- [x] Runtime input focus/menu transition: clear stale buffered key-down events instead of replaying them on next poll; synthesize releases for both held keys and queued transitions (guest may already have consumed earlier press), clear motion and button snapshots as before. Regression tests focus release, fresh press, and existing quick click buffering. Does not fix retail modifier-binding logic or every focus/movie skip defect.
- [x] Mouse sensitivity presentation dependency: request raw relative motion from SDL software renderer; no new multiplier, no change in guest timestep. User must compare software/hardware steering at matching and mismatched host/render resolutions.
- [ ] Retail frame-rate independent simulation and native game timer changes are still blocked on per-frame guest update and reference mapping. Existing provider QPC uses 100ns monotonic elapsed ticks / 10MHz frequency in live runtime; timeGetTime/GetTickCount use process-relative monotonic elapsed milliseconds. Do not change these providers to fake retail simulation time. At 25 FPS use baseline comparison for investigations; 60/120/uncapped behavior not proven simulation-equivalent.
- [ ] DirectSound review: existing PCM buffer copies/duplicates have independent state, format and length validation, queue-only SDL output and a no-driver return on failed audio device. No evidence yet of which retail engine/beam/ducking/movie behavior needs correction, so no speculative audio or codec patches.
- [ ] All remaining batch 1 items (semantic retail UI, fonts, wider background, briefing, Signal Lost, projection, actual simulation, game audio/movie and gameplay bugs) remain open pending local validation and mapped retail routines.

Validation in Fish (existing i686 SDL setup):
```fish
git pull --ff-only origin work/native-x86
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test live_input_ -- --test-threads=1
fish runtime/tools/play_recoil.fish --frontend --hardware --fps 60 --resolution 1920x1080
```
Test original render size in a 16:9 window, click native frontend and legacy menus at edges and center, resize, use Alt+Tab while pressing movement or mouse button, then return, verify no stuck controls. Repeat software and explicit 1920x1080 render size. Compare captured steering at different window sizes. Use previous batch's trace command (with scale 100 and 200), and compare 25/60/120 FPS missions by wall-clock travel, weapon/AI rate, objective time. No local compilation or test run; no new dependency, retail assets/binaries, or game architecture change, no CI/Codex, main untouched.


### reRECOIL batch 3 — original-mode guard and explicit depth clear priority

Batch 2 pushed and verified as `2c770474684437839f8e7ad002118cf3a4753ed6`. Follow-up source review found two boundary cases in batch 1: an explicit original-size render override (e.g. 1024x768) was classified as modern, and a successful full-viewport depth clear could still be replaced by an old uniform value from the attached guest depth surface.

- [x] Automatic composition now only activates for an explicit render resolution exceeding 1024x768 in either dimension. Original-size overrides retain legacy default; use diagnostic compose to request normal preservation there.
- [x] Successful explicit viewport depth clear wins over attached-surface import (depth remains 1.0); when no explicit depth clear occurred, keep existing uniform-depth import. This is limited to the existing deferred full-viewport pre-geometry clear model; arbitrary interleaved clears and nonuniform depth contents still unsupported. Expanded pure regression coverage.
- [ ] Retail historical known-issues follow-up: the published final-retail section specifically identifies Easy/Hard archive-only lookup fallback, effects-volume linear/log gain mismatch, pickup instance exhaustion, old CPU time precision/zero-delta motion, paletted uniform-transparency software errors, and script texture-scroll crashes. These are additional targeted reproduction candidates, not proven compatibility-layer failures. The provided retail executable contains no plain ASCII Signal Lost label; message lookup/resource path must be investigated rather than removing a guessed draw. No fallback behavior or ownership/media changes made.
- [ ] All pending items in prior checklists continue; no local test or gameplay execution. Use `composition_` test filter and the same Fish commands from batch 1, including explicit 1024x768 both with and without diagnostic compose. Only work/native-x86, no CI/Codex, user-owned installed game required.


### reRECOIL batch 4 — valid extended-video selector and indexed texture transparency

Starting HEAD: `95866973ac6233f815cfc47993c9ff753b222647`. Static comparative investigation: retail mode setters accept only 2..7; the layout setter's default branch writes zero to the selected-mode field. The existing extended-resolution hook wrote synthetic IDs 8..13, which can reach that invalid branch and skip retail menu selection logic. This is a runtime-introduced compatibility issue, not a demonstrated retail bug.

- [x] Extended render overrides retain a valid high-resolution retail selector (7) while both checked mode setters install the independently requested dimensions. Validate both original entry signatures before changing code; only modern explicit modes add the second hook. 800x600/1024x768 and default startup keep prior behavior. Regression covers all supported modes and rejects unknown ones. This is a candidate fix for inconsistent UI geometry, not proof of a Signal Lost fix. Validate mode changes/menu transitions, HUD and software/hardware parity locally.
- [x] GPU conversion now supports an explicitly keyed indexed 8-bit surface, testing the raw palette index rather than RGB equality; palette edits and guest writes invalidate decoded snapshots correctly. Padded rows, duplicate RGB entries, keyed/unkeyed snapshots and out-of-range keys covered. No new advertised texture capability, no asset changes, no changes to packed RGB565 hot path. DirectDraw software color-key blits already compare packed source bytes. Retail paletted uniform-transparency bug is separate and remains unverified.
- [ ] P0 semantic HUD/menu anchoring, CPU HUD/font scaling, weapon panel, rear view, briefing, guest hitboxes, Signal Lost, full-screen background and occlusion: not completed; use fresh caller/parent traces and compare render/logic dimensions. P1 simulation/projection and P2 remaining fixes still open; do not equate renderer changes with gameplay fixes. No local build/test run, no CI or Codex, no retail redistribution. Existing verified retail image guard and ownership requirements remain.

Fish validation: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test extended_render_modes_keep_a_valid_retail_selector` and same command with `indexed_texture_key_uses_index_and_preserves_palette_changes`. Compare explicit 1920x1080 at scale 100/200 with 1024x768 and original default; test menu transitions and both renderers.


### reRECOIL batch 5 — host timer phase and pre-clamp audio output gain

Batch 4 pushed as `0f83a5d04a0242cfc0379336f2cb4eeb072724ba`. Two independently identified provider defects are addressed; neither is a claim that the retail executable's frame-dependent game simulation has been corrected.

- [x] The interactive Win32 WM_TIMER pump now advances a late timer to the first future deadline on its original interval phase, coalescing missed deadlines rather than accumulating lateness or replaying stale ticks. Earliest due timer wins rather than lowest handle/ID. Keeps one timer message per empty queue/pump, existing minimum interval and uncapped presentation unchanged. Regression covers late, exact, early and long-stall deadlines. Verify menu/mission timers at 25/60/120 FPS and focus changes.
- [x] DirectSound host output volume now applies to the floating-point mixed bus before i16 saturation instead of reducing already-clipped samples. The per-buffer DirectSound dB/pan and primary-device gain remain unchanged. Regression mixes two loud opposite-polarity samples and checks half/full/mute gain. This fixes runtime output clipping only, not the retail effects-volume linear/log mapping defect from the changelog.
- [ ] Retail-specific simulation timing, physics, weapons, projectile, AI, turret, camera, weather, particles, animation and zero-delta fixes remain unverified; changing QPC, timeGetTime or global frame rate is not an evidence-backed replacement. Movie skipping/sound effects gain and the remaining P0/P2 checklist items still need mapped call sites and test evidence. No replacement assets, no ownership/media modifications, no CI/Codex or local test execution.

Fish filters: `live_timer_coalesces_missed_ticks_without_deadline_drift`, `directsound_host_gain_precedes_mix_saturation`. Run with the existing i686 interactive,d3d2-gpu-test features. Compare RECOIL_AUDIO_VOLUME=50 vs 100 and muted audio with simultaneous effects; no gameplay claims before validation.


### reRECOIL batch 6 — true-color texture alpha and mask semantics

Batch 5 pushed as `2aeb451a57790bed7200e920bb54fb92f756f6aa`. The DirectDraw GDI staging converter intentionally returns opaque BGRA; the hardware texture fallback previously reused it for 24/32-bit surfaces, discarding a declared alpha channel and ignoring nonstandard RGB masks. This is a runtime defect for those accepted surface descriptors; the original retail gameplay path is primarily 16-bit.

- [x] Hardware texture snapshots of RGB 24/32-bit surfaces now decode declared disjoint contiguous color masks, preserve alpha when declared, and support a packed source key on non-alpha surfaces. Validate backing span and key width, skip pitch padding, reject ambiguous combined native alpha + coverage key as with 16-bit. Independent implementation; no retail data or new capabilities advertised, no change to the common packed 16-bit upload/renderer or GDI window staging.
- [x] Regression tests include partial/zero/full alpha, keyed/unkeyed snapshots, padded rows, 24-bit keys and invalid mask layouts. Source reviewed only; user compilation and GPU validation pending.
- [ ] Comparative timer inspection: retail imports timeGetTime and QPC; the supplied reference additionally imports multimedia timer period APIs and uses different timing routines. Our provider already exposes process-relative monotonic time, which avoids wall-clock/Windows uptime dependence but does not repair guest float accumulation, zero-delta movement or simulation formulas. Do not patch generic time APIs or copy reference binary code. Existing MCI/AVI providers intentionally return unavailable/unsupported and the original fallback is preserved; actual playback requires design approval/new backend and user-owned media, not an invented success. No claim that movie skipping or pure retail physics fixes have landed.
- [ ] Remaining P0 HUD/weapon/rear-view/menu/briefing/CPU font scaling and semantic hitboxes, Signal Lost, full-screen background and occlusion need updated caller evidence at valid mode 7. Remaining P1/P2 checklist unchanged. No local compilation, no CI/Codex, no main changes.

Fish filter: `wide_texture_snapshot_respects_alpha_masks_and_source_keys`; run full i686 test suite and normal 16-bit software/hardware comparisons first.


### reRECOIL batch 7 — measured retail text DPI scaling

Starting HEAD `1f3178a3b71296031c9ce3b5cfa95e56e10863fe`. Comparative disassembly: retail direct CreateFontA return 0x4babf9 stores the text object's font, its two indirect creators at 0x4ba8c7 and 0x4baa36 clone a LOGFONT via GetObjectA, DrawTextA CALCRECT at 0x4bacdf feeds the text sprite allocation, and GetTextExtentPoint32A at 0x4bb31c feeds the object's position and bounds. The reference changelog describes scaled menus/briefings/fonts; the supplied reference binary also has separate text measurement and draw routines, rather than a presentation-only scale. These findings support scaling the actual retail font selection, not stretching its raster after layout.

- [x] Explicit high-resolution UI scale now reaches the verified retail text object's fresh font creation. Signed LOGFONT height, width (including zero automatic width), rounding and safe size cap preserved; indirect clones retain the measured size rather than multiplying again. Default/100% and unrelated GDI callers unchanged. Font scaling is configured on native startup only after existing retail image hash and resolution hook validation, so interpreter behavior remains unchanged. Both fallback bitmap and local system-font metrics/drawing receive the same font.
- [x] Generic sprite scaling now excludes the audited text-object draw returns 0x4bb4fe and 0x4bb527 when verified native font scaling is active; the checked wrapper origin is recovered for this exclusion as well as tracing. No stack inspection added to the normal default render path. Unknown draw origins remain unclassified; other sprites keep existing experimental policy. Regression invokes CreateFontA, GetObjectA, CreateFontIndirectA, GetTextExtentPoint32A and CALCRECT using deterministic bitmap metrics, checks exact dimensions and clone identity, unrelated callers, caps and owner classification. Not compiled/run here.
- [ ] P0 full semantic anchoring, bitmap-only HUD, weapon panel, rear view and CPU pixel loops remain open. Text sizes are now integrated with retail measurement but scaling long labels may affect fixed-size dialog bounds or overlap icons; check menu and briefing, click labels and buttons, software/hardware parity and 100/200% traces. No claim of a complete guest hitbox transform, smoothing, Signal Lost fix or full widescreen layout. Existing retail resource data unchanged; no bundled fonts/assets, no ownership bypass. No local compilation, CI or Codex.

Fish: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test retail_text_font_scale_keeps_measurement_and_font_copy_consistent`; launch with prior 1920x1080 UI_SCALE=100 and 200, RECOIL_HUD_TRACE=1 and RECOIL_UI_TRACE=1; compare UI_FONT_SCALE, HUD_FONT_CREATE/RESOLVE, UI_SPRITE_ORIGIN, UI_SCALE_BLT and visual/click behavior. Disable system fonts with RECOIL_SYSTEM_FONTS=0 for comparison.

### Expanded reRECOIL batch 8 — HUD background loader coverage (source integrated, local validation pending)
- [x] P0 widescreen background hook: comparative retail disassembly shows the shared loader at 0x46d900 tries the archive at 0x46d904 (0x46dd30), then the fallback at 0x46d911 (0x46d940), before common normalization. The previous opt-in hook only covered the first call. Independently implemented signature-checked wrappers for both, preserving original loader order, null and allocation-failure behavior. Both signatures checked before changing either call.
- [x] P0 exact asset selection: retail archive lookup uses case-insensitive comparison; match the eight ASCII characters of topstrip/iconback case-insensitively and require a terminator. Widen only above 1024 pixels; original 640/800/1024 modes remain untouched. Owned packed indexed/16-bit buffers only; no new or replacement assets. Existing RECOIL_HUD_WIDEN opt-in and verified executable gate remain.
- [x] Regression coverage: synthetic executable page validates both rel32 call targets and rejects mismatching fallback without changing primary; x86 thunk smoke test exercises mixed case, indexed and packed pixels, original width, exact name and allocation failure. Helper tests cover original modes. Not compiled or executed in connector session.
- [ ] P0 verify real HUD strips, spacing and fallback selection in local gameplay at 1280x720/1920x1080 with RECOIL_HUD_WIDEN=1; auxiliary/compressed images, weapon/rear-view layout, CPU HUD widgets, menus and matching hitboxes remain separate and unverified. No claim that the visual HUD defect is resolved.
- [ ] P1/P2 remaining checklist unchanged: avoid speculative guest physics/timing patches until individual retail callers and local traces establish semantics. No architecture change, no retail binaries or assets committed.

### Expanded reRECOIL batch 9 — DirectDraw destination-key composition (source integrated, local validation pending)
- [x] P0 runtime transparency/occlusion defect: stored destination keys were ignored/rejected in Blt/BltFast. Implemented destination-key matching against existing destination pixels, alongside source-key rejection, in both paired row and clipped/stretch paths. Preserve original pixels, overlap snapshot, pitch padding, and unkeyed non-overlap fast copy. Fill+key combinations rejected; missing requested key returns DDERR_NOCOLORKEY.
- [x] DDSURFACEDESC destination key accepted at creation and both single-value keys returned by GetSurfaceDesc with corresponding flags. Existing SetColorKey/GetColorKey semantics retained; color ranges and override flags remain unsupported. Behavior checked against Microsoft DirectDraw API documentation (SetColorKey/BltFast), not copied third-party implementation.
- [x] Regression source: provider Blt/BltFast with both keys and missing-key error, clipped stretch, padding, and descriptor create/roundtrip. Not compiled or run here.
- [ ] No evidence yet of destination-key draw flags in the captured retail HUD path; this is a runtime API fix, not a verified fix for HUD transparency, 3D occlusion or Signal Lost. Local differential rendering tests still required. P1/P2 gameplay fixes remain deferred where no individual verified routine/caller or reproducible timing evidence exists; preserve existing architecture and defaults.

### Expanded reRECOIL batch 10 — Win32 DrawText accelerator width and raster semantics
- [x] P0 provider text layout: verified retail uses DrawTextA CALCRECT (0x400) and CALCRECT|NOPREFIX (0xc00) in its text-object routines. Existing implementation counted all ampersands as ink, inconsistent with Win32 default prefix processing. Implemented literal escaped ampersands, NOPREFIX, HIDEPREFIX, and measured accelerator positions across wrapping/CRLF; same layout feeds CALCRECT and both font renderers. Clipped measured-cell underline rendered on bitmap and system font paths. GetTextExtentPoint32A still measures literal bytes (correct separate API). No invented guest hitbox transformation.
- [x] Regression source runs wrapping and flags, CALCRECT width for the same marked string under both retail flag combinations, and checks actual fallback raster underline versus hidden mode. No local compilation or test execution here. Underline position is a cell-baseline approximation, not exact font-specific native metrics. No expanded DBCS/prefix-only support or retail text replacements.
- [ ] Local menu/briefing comparison still required, especially legacy labels at 100/200%, hitboxes, CPU-only HUD, fixed dialog geometry, Signal Lost and full semantic anchoring. P1/P2 individually mapped game defects remain pending per prior checklist; no speculative guest simulation changes, no architecture/ownership changes.

### Expanded reRECOIL batch 11 — verified-scale legacy Win32 menus and matching hitboxes
- [x] P0 host legacy Win32 menu overlay: scale font cell geometry, bar, popup, separators, margins and hit rectangles using the verified native UI scale (render size policy still caps original modes at 100%). Use one row layout for rendering, hover and click. Escaped ampersands occupy one cell and accelerator underline is rendered, using shared GDI prefix parsing. Existing frontend and raw relative mouse motion untouched.
- [x] P0 nested menus: fix stale submenu path when selecting a sibling; toggle an already open branch; flip nested popups left where needed and keep the popup origin in the viewport. Oversized menus still clip rather than scroll. Scaled framebuffer DrawMenuBar fallback uses same cell geometry; original-size framebuffer fallback retained. Only bar pixels are changed, packed surface padding and other pixels preserved by GDI conversion.
- [x] Regression source checks exact 200%/original-mode rectangles, edge hit-testing, escaped ampersand width, nested popup positions and sibling/repeated selection. Static comparative import check: both supplied executables use SetMenu and GetSystemMetrics, reference also imports GetMenu/GetCursorPos/ScreenToClient; its changelog describes scaled in-game menus/briefing. This batch fixes a runtime's independent legacy Win32 menu path, not those retail custom screens. No local build or tests.
- [ ] P0 retail custom menu/briefing/weapon panel/rear view/CPU HUD placement and hitboxes, Signal Lost, 3D occlusion remain open; require caller/geometry evidence. Do not treat host menu fixes as verified game screen fixes. P1/P2 remaining checklist unchanged. No architecture, ownership or assets changes. User runs local tests; no CI/Codex.
Fish filter: `legacy_menu_dpi_rows_match_hitboxes_and_replace_sibling_path`. Compare original size and explicit 1920x1080 at RECOIL_UI_SCALE=100/200; test top/sibling/deep popup selection and edge clicks without changing raw captured steering.

### Expanded reRECOIL batch 12 — CPU/GDI framebuffer channel masks
- [x] P0 runtime color/fidelity: wide 24/32-bit GDI staging and presentation now decode declared RGB masks instead of assuming byte-ordered BGR; reject overlapping, sparse, missing or out-of-word masks. Preserve conventional BGR decode shortcut and existing SIMD RGB565 path.
- [x] CPU-drawn text/menu/DC writeback packs channels into the actual destination masks, preserves unused bits of changed wide pixels and native alpha/packed bytes of untouched pixels, plus pitch padding. A newly drawn GDI pixel uses the supplied staging alpha (normally opaque), not texture alpha blending. This completes the CPU counterpart of batch 6's wide GPU texture handling; original 16-bit paths are unchanged.
- [x] Regression source exercises swapped RGB byte order in 24/32-bit, non-byte-aligned 10:10:10:2, alpha and unused bits, padding and invalid masks. Not compiled/run; retail gameplay is predominantly 16-bit, so this is not evidence that it fixes Signal Lost or original HUD occlusion. Relevant to the changelog's true-color rendering feature without advertising new capabilities or copying assets.
- [ ] P0 custom CPU HUD loops, semantic anchor/weapon/rear-view layouts, game menu/briefing hitboxes and Signal Lost remain open. P1/P2 checklist remains unchanged where individual routines/callers are unmapped. User tests with `directdraw_wide_dc_honors_masks_and_preserves_padding_and_unused_bits`; compare original 16-bit parity. No architecture, licensing, CI/Codex or main changes.

### Expanded reRECOIL batch 13 — DirectSound partial PCM unlock
- [x] P2 runtime audio defect: DirectSound Unlock reports bytes actually written, which may be less than the reserved Lock region (Microsoft IDirectSoundBuffer::Unlock contract). Previous provider required exact lengths and rejected legitimate partial streaming updates. Accept bounded counts for each original pointer, including zero-byte commits; read both ranges before publishing to shared PCM snapshot. Reject changed pointers/oversized counts without clearing the lock or altering PCM.
- [x] Regression source covers wrapped region partial commits, invalid count/pointer preserving snapshot and lock, duplicate lock exclusion, playback through shared duplicate storage and zero-byte commit. No local compilation/run. Host queue architecture, original buffer formats, gain and playback timing unchanged.
- [ ] This is a DirectSound provider fix, not proof of fixing reference changelog retail sound-group bursts, linear/log effects gain, focus recovery, movie skip or MCI/AVI playback. Both supplied binaries reference DSOUND.dll and use MCI/AVI imports; reference also imports timeBeginPeriod. Existing unavailable-device/media fallbacks retained. No fabricated success, media/ownership bypass, new architecture or redistributed assets. Remaining P0/P1/P2 checklist still open where evidence is missing. Fish filter: `directsound_unlock_commits_only_written_bytes_in_both_wrapped_regions`.

### Expanded reRECOIL batch 14 — native bitmap atlas font DPI (integrated, unverified locally)
- [x] P0 comparative retail evidence: the font-only call at 0x46f0ab invokes the generic image loader, then the caller applies its font key flag and parses glyph columns at 0x46f130. Both the measurement routine at 0x46f260 and raster loop at 0x4c7f00 use those parsed glyph rectangles plus the same image height/space metrics. The reference changelog explicitly scales bitmap HUD/menu text at modern modes. Independently scale the owned packed 16-bit atlas BEFORE the retail parser, not individual glyphs or a finished text sprite; both dimensions use the verified effective UI percentage and the source column/key values are preserved by nearest-neighbor sampling.
- [x] Native startup installs a checked rel32 wrapper at this single call site only when UI scale exceeds 100, reusing existing executable-page patch/guest CRT allocation design. Original modes and 100%, interpreter, user installation, and unrelated image loaders stay unchanged. Validate dimensions, pitch, ownership, packed format and absent auxiliary buffers; unknown layout, null or allocation failure leaves original image intact. Publish fully initialized replacement before freeing original. No replacement assets or copied reference code.
- [x] Regression source invokes the actual x86 wrapper using a synthetic two-row keyed-column atlas and stub guest allocator: 150% rounded 3x2 to 5x3, both axes, exact packed colors/column separation, original width/height preservation at 100%, unsupported flags, OOM and null loader. Not compiled/run. No claim that all retail font images meet the strict header guard or that the original parser succeeds after scaling on actual assets; test menu, briefing and HUD at 100/150/200% with user-owned installation. In particular the parser derives space from atlas width, so spacing may differ slightly from exact scale; fixed-size caller rectangles still need local validation.
- [ ] P0 full semantic HUD anchoring, weapon and rear-view panels, custom menu/briefing hitboxes, Signal Lost and 3D occlusion still open. P1/P2 game-specific simulation/audio/script bugs need individual routine evidence and local parity runs. No architecture changes or CI/Codex. Fish filter: `font_atlas_native_thunk_scales_both_axes_and_preserves_failed_load`; launch with prior UI flags and look for NATIVE_BITMAP_FONT_SCALE. If glyph parser errors or text overlaps, revert to UI_SCALE=100 for clean comparison.


### Expanded reRECOIL batch 15 — stopped DirectSound cursor (recorded retrospectively)
- [x] Commit `3a1feb2204d2afebd7c5d7573358c1c5697effb5`: stopped buffers now report the current byte position for both play and write cursors, and FROMWRITECURSOR Lock uses the same position; playing buffers retain the existing 20ms lead. Regression `directsound_stopped_write_cursor_matches_lock_origin` added. Source only; this is not a hardware playback-clock implementation.

### Expanded reRECOIL batch 16 — DirectDraw palette lifetime and surface availability
- [x] Runtime palette attachment now holds exactly one reference per surface, repeat SetPalette is idempotent, replacement/detach and final surface destruction release the old reference, and final provider-owned palette release reclaims the tracked vtable and object. No guest-modifiable pointer used for reclamation. Regression `directdraw_palette_attachment_balances_references_and_allocations` covers repeated attachment, replacement, detach and final destruction.
- [x] Runtime Blt (including fills), BltFast and Flip reject lost/locked/DC-held backing surfaces before copying; existing successful unlocked copy and frame accounting are unchanged. SetColorKey(NULL) removes the selected stored key, and GetColorKey returns DDERR_NOCOLORKEY for absent valid selections. Regression `directdraw_blits_respect_busy_lost_and_removed_keys` checks no framebuffer mutations on blocked copies and normal success after release. References: Microsoft DirectDraw SetPalette, SetColorKey, GetDC and Lock API semantics; no retail code/assets imported.
- [ ] Not compiled/tested locally; monitor actual retail lock/restore sequences and HUD before asserting parity. Range/override keys, complete attachment/clipper/DC ownership, true flip chain rotation, full 3D occlusion, dynamic lost-surface restoration remain separate. This is common runtime API correctness, not evidence that a particular reference changelog retail bug is fixed.
- [ ] Existing P0/P1/P2 checklist above remains authoritative for unresolved game-specific work. Prior comparative disassembly and UI trace results are recorded in batches 1/7/8/14; no new executable mapping or gameplay validation in this batch. Preserve original resolutions, existing architecture, software/hardware paths and legitimately acquired local game; no bundled retail content, ownership bypass, main, CI or Codex.


### Expanded reRECOIL batch 17 — DirectSound focus-aware mixing
- [x] Normal secondary sound buffers now become inaudible when the SDL window loses input focus while their software playback cursors continue; GLOBALFOCUS and STICKYFOCUS buffers remain audible. Refocus does not restart playing or already expired one-shots. Window event queue is drained before mixing the next chunk. No new audio dependency, device/thread architecture, or change to buffer gain, format, locking or foreground behavior.
- [x] Regression `directsound_focus_mutes_normal_buffers_without_resetting_cursors` tests mixed ordinary/global/sticky buffers, position advancement, natural expiry while muted and resume without stale one-shots. Microsoft DSBCAPS/BufferDescriptionFlags define the focus distinctions. SDL does not know whether the other application uses DirectSound or exclusive WRITEPRIMARY; sticky/global behavior is an approximation. Previously queued samples can remain audible for the existing roughly 20–32ms queue latency; no destructive flush or cursor rewind.
- [x] Re-read supplied 1,319-line changelog and latest UI trace (30 UI_GEOMETRY, 40 UI_SCALE_BLT, 153 lock/152 unlock, 256 HUD_D3D, 331 COMPOSITION). Local hashes of the supplied retail/reference executables match the earlier comparison in batch 1. Both import QPC, timeGetTime, MCI and AVI stream APIs; reference adds timeBeginPeriod and AVIStreamFindSample. That is an API-level comparison, not proof of new routine equivalence. Changelog audio fixes include sound group overrun, shared beam ownership, post-load engines, resume gain, objective missing sound, animation sounds, movie/codec and focus recovery; those game-level issues remain separate from window focus handling and require specific routine evidence. No extracted code or content committed.
- [ ] Local compile/run not performed. Alt+Tab with ordinary and background sounds; verify resumed loops, one-shot expiry, silent fallback, menus and unchanged gameplay. Compare with user trace, do not claim retail effects-gain or movie recovery fixed. P0 semantic placement, CPU HUD, rear view, weapon panel, custom menus/briefing, original projection, Signal Lost, occlusion and timing/physics/AI/script patches still require verified individual routines or local evidence; full P0/P1/P2 checklist above remains open. No CI, Codex, main, new media architecture, or bundled retail files.


### Expanded reRECOIL batch 18 — DirectDraw-owned GDI staging teardown
- [x] Final DirectDraw surface destruction now frees abandoned GetDC staging memory and its host GDI bitmap, DC and brush selection, without writing pixels into the dying surface. Normal ReleaseDC uses the same cleanup after successful packed-pixel writeback. Generic DeleteDC/DeleteObject cannot invalidate the DirectDraw-owned DC/bitmap; cleanup invalidates any remaining memory-DC references to that staging bitmap.
- [x] Regression `directdraw_dc_teardown_reclaims_staging_and_rejects_generic_deletion` checks both destruction and normal release, correct writeback only on ReleaseDC, generic deletion refusal and absence of remaining allocations/handles. No new renderer/resources; existing successful software/GPU paths unchanged.
- [ ] Not compiled or locally exercised. This is provider lifetime hardening, not confirmation of fixed CPU HUD placement, retail font layout/Signal Lost or 3D visibility. Remaining P0/P1/P2 game-specific issues are still gated by evidence; prior broad changelog categories and exact verification requirements are retained. No CI/Codex/main, bundled assets, or ownership changes.


### Batch 19 — coverage-correct filtered RGB color keys (2026-12-29)
- [x] GPU texture cache now clears hidden RGB only on keyed snapshots (packed, wide, indexed and fallback cache paths). The fragment shader restores straight RGB after coverage-weighted filtering; fully keyed samples still discard before depth writes. Alpha-test/blend state and non-keyed textures are unchanged. Guest bytes, software renderer and original modes are unchanged.
- [x] Updated cache regressions for packed, wide and indexed color keys; GPU regression covers fully keyed, mixed, and fully opaque footprints. The old mixed-key test expected hidden RGB to bleed into the visible sample; it now checks coverage without color contamination.
- [ ] Compilation, GPU execution and gameplay validation deferred to the owner. This is an independently implemented runtime rendering correction, not an identified retail executable patch; its effect on actual HUD appearance remains unverified.
- [ ] Remaining P0 semantic HUD/layout, CPU drawing, menus/briefing/hitboxes, rear view, projection, Signal Lost and P1/P2 retail-routine timing/audio/movie items retain their prior per-fix status. Do not infer completion from this batch. No assets or executable bytes added.


### Expanded reRECOIL batch 20 — DirectSound fractional-rate mixer
- [x] Existing host PCM mixer now interpolates between adjacent source frames for fractional playback positions, including changed guest frequency and common 22.05/44.1 kHz inputs at the existing 48 kHz output rate. Exact integer samples, gains, pan, sample formats, loops, one-shot duration, and cursor advancement are preserved. Loop interpolation wraps within shared storage; one-shot interpolation clamps its last endpoint rather than borrowing from the beginning. No new dependency or playback architecture.
- [x] Regression `directsound_fractional_rate_interpolates_stereo_and_loop_boundary` covers 8-bit stereo, half-rate interpolation, loop wrap and one-shot expiry; existing 16-bit duplicate/frequency test now expects interpolated samples. Source review only, no compilation or audio listening tests.
- [ ] This is host audio quality/compatibility work, not a measured retail sound-gain, streaming latency or focus recovery fix. Downsampling still lacks an anti-alias filter. Remaining P0/P1/P2 game-specific checklist status is unchanged; no retail assets or code copied.


### Expanded reRECOIL batch 21 — verified DirectDraw color-fill ABI correction
- [x] P0 runtime defect: DDBLT_COLORFILL incorrectly read DDBLTFX+48 (Z-source union) rather than the PE32 fill union at +80. The supplied UI trace records unrelated stack values `0x780014d6` and `0x4a9bd8` as fill colors at retail return addresses 0x004a832d/0x004a825b. Local disassembly verifies retail initializes dwSize=100 and writes the fill value at +80 before both calls. The supplied reRECOIL executable's analogous color-fill path at 0x504de3–0x504df5 also stores at +80 (after accounting for pushes), including a separate 32-bit color conversion. Microsoft DDBLTFX layout confirms the shared fill color/depth field: https://learn.microsoft.com/en-us/windows/win32/api/ddraw/ns-ddraw-ddbltfx .
- [x] Correct the provider's actual Blt color-fill path, validate declared size covers the field and reject nonzero source and overflow before writing. Existing pixel-format packing, clipping, depth-fill path, and original modes are unchanged. No executable patch or copied reference implementation.
- [x] Regression `directdraw_colorfill_uses_actual_pe32_ddbltfx_fill_union` invokes the provider with a poisoned +48 value and valid +80 RGB565, then verifies both rows and nonmutation on malformed size/source. Not compiled or run. Expect valid fill colors in COMPOSITION trace, not former pointer-like values; HUD/Signal Lost and occlusion improvement still requires gameplay evidence.
- [ ] Remaining semantic HUD/layout, projection, game-specific P1/P2 patches retain previous status; this is a verified provider ABI defect, not confirmation of the reference executable's game-level fixes.


### Expanded reRECOIL batch 22 — DirectDraw GetCaps ABI width
- [x] Surface GetCaps now writes precisely DDSCAPS (4 bytes) for IDirectDrawSurface 1–3, and DDSCAPS2 (16 bytes, unsupported caps3/4 zero) for Surface4. Previous provider always wrote 8 bytes, overrunning old callers' one-DWORD structure and leaving newer callers' trailing fields uninitialized. Applies to both execution backends without altering actual surface capability bits. Microsoft structure definitions: https://learn.microsoft.com/en-us/windows/win32/api/ddraw/ns-ddraw-ddscaps and https://learn.microsoft.com/en-us/windows/win32/api/ddraw/ns-ddraw-ddscaps2 .
- [x] Regression `directdraw_surface_getcaps_respects_interface_structure_size` invokes all four registered interface views with canary bytes and validates both returned flags and untouched adjacent storage. Source only, not compiled or run.
- [ ] Runtime ABI hardening, not proof of any particular changelog retail bug. Previous game-specific P0/P1/P2 statuses unchanged. No executable changes, new architecture, retail content or CI.


### Expanded reRECOIL batch 23 — transient DirectDraw key overrides
- [x] Blt now accepts DDBLT_KEYSRCOVERRIDE and DDBLT_KEYDESTOVERRIDE with PE32 DDBLTFX source/destination color-key fields. Inclusive packed-pixel ranges are applied to the actual clipped/scaled/overlapping blit paths without changing persistent surface keys. Reject null/short effects, inverted or out-of-format key ranges, conflicting persistent+override flags and fill+key combinations. Existing single-key and opaque paths retain their behavior; BltFast uses persistent keys as before. Reference: https://learn.microsoft.com/en-us/windows/win32/api/ddraw/nf-ddraw-idirectdrawsurface7-blt .
- [x] Regression `directdraw_blt_effect_keys_are_temporary_inclusive_ranges` calls actual provider with simultaneous ranges including endpoint matches and destination occlusion, verifies no persistent state changes and failure nonmutation. Not compiled/run. Existing keyed/overlap regressions exercise shared copy code.
- [ ] Persistent SetColorKey ranges and GPU alpha+key coverage remain separate unsupported features. No evidence that retail invokes these override flags; this is runtime compatibility, not a claim that the actual HUD or any game-specific P0/P1/P2 checklist item has been completed. No assets/architecture/CI changes.


### P0 batch 24 — reticle sizing at owned-image load (P0.1/P0.3/P0.5)
- [x] Verified local retail HUD configuration RETICULE lookup at 0x4107d2, three loader calls at 0x4107ee/0x4107fe/0x41080e, and midpoint computation at 0x410840–0x41086e used again at 0x4112ee–0x411301 to center the sprite on the projected point. Supplied reference RETICULE lookup at 0x41b440 and independent loaders at 0x41b45c/0x41b46c, changelog documents reticle images. No reference implementation or asset copied.
- [x] Extend existing validated native packed-image scaling thunk to the three RETICULE loader sites, before original sprite creation and midpoint calculation. All four font/reticle signatures are preflighted before patching; both code pages made writable before any changes, then restored. 100% no-op; unsupported formats/null/OOM retain original image. No replacement reticle asset, projection or simulation changes.
- [x] Avoid generic post-layout scaling for verified measured object draw returns 0x4b3fe5/0x4b4023 and bitmap glyph return 0x4c7f9b, along with the prior GDI text cases. This prevents double scaling and preserves object bounds; unclassified paths retain existing experimental fallback. Some previously heuristically enlarged object sprites will now remain at native size pending explicit owner layout scaling. No claim of full semantic anchoring.
- [x] Regression source checks all four sites, atomic signature rejection, 100% identity, shared thunk target and measured-origin exclusion; existing synthetic image scaling exercises actual native thunk. No local compilation or gameplay validation. Strict packed 16-bit guard means a real indexed or auxiliary-image reticle may fall back unscaled; original pixels and ownership remain unchanged. Other P0 subphases remain open. No DirectSound/P1/P2 changes.


### P0 batch 25 — submit-time viewport clipping (P0.4/P0.8)
- [x] Native D3D2 queued draws now capture their validated viewport at submission, rather than using the final viewport for every primitive. Single-viewport transfer uses the drawn viewport even if selection changes afterward; mixed viewport scenes without explicit clears transfer the bounding union once, seed current guest color to preserve gaps, and use per-draw GLES scissor with redundant changes suppressed. This extends the existing queue and renderer, not a new execution architecture.
- [x] Track viewport identity of pending explicit clears; reject unsupported mixed-viewport-with-clear rather than silently clearing the wrong rectangle. Interleaved clears and nonuniform shared depth remain unsupported; no claim that retail rear-view/Signal Lost is fixed without local evidence.
- [x] GPU regression `mixed_viewports_keep_per_draw_clip_and_seed_gaps` checks red/blue disjoint draws and untouched green gap, plus single viewport and incompatible clear policy. Source only, no build/gameplay validation. Existing same-viewport tests remain; software path unchanged. Source audit verified old EndScene override directly; prior UI trace contains no viewport-clear markers, so actual retail rear-view sequence remains unverified. Remaining P0 checklist open, no P1/P2/audio or asset changes.


### P0 batch 26 — ordered viewport clear and occlusion
- P0.4/P0.8: accept supported full-viewport color/depth clears after queued geometry, retain order, capture viewport, scissor GL clears, restore cached state and retain the other buffer. Clear records do not inflate geometry statistics. No change to software renderer or guest code.
- P0.9: synthetic GPU regression covers a depth-only clear allowing subsequent far geometry only in the selected half, and a color-only clear preserving occlusion. Also correct the batch 25 malformed Rust result signature.
- Still open: partial rectangle-list clears, mixed initial explicit clears, nonuniform guest depth import and actual rear-view/Signal Lost gameplay confirmation. No local compilation, EGL tests or gameplay executed. P0.1–P0.7 semantic/UI items not proven by these provider changes.


### P0 batch 27 — mixed viewport initial clear composition
- [x] P0.4/P0.8: include the initial pending clear's viewport in the mixed transfer union and replay it in order after seeding guest color, instead of rejecting a clear followed by geometry in another viewport. Import the same supported uniform attached depth for the uncleared region; the selected depth clear resets only its rectangle. The single-viewport fast path is unchanged.
- [x] P0.9 synthetic GPU test verifies initial color clear changes only its selected half while a depth clear in the other half preserves incoming color. Source review only; owner compilation and GPU validation pending.
- [ ] Multiple different pending clear rectangles before geometry and nonuniform shared depth remain unsupported. Retail rear-view and Signal Lost still need gameplay confirmation. P0 semantic HUD, CPU drawing, weapon panel and custom menu/briefing/hitboxes remain as previously recorded; no P1/P2/audio/asset changes.


### P0 batch 28 — connect ordered clear to guest provider
- [x] P0.4/P0.8: remove unconditional guest rejection of color-only Clear after geometry; the depth-preserving ordered command is now reachable. Same-viewport initial color+depth clear requests merge before drawing; differing full viewport depth/combined clears within an active scene queue in order even before geometry. Initial color-only without known depth clear remains rejected. Multiple partial rectangle-list clears remain unsupported.
- [x] P0.9 test exercises the actual shared Clear policy used by COM dispatch, verifies initial depth/color merge, second viewport clear ordering, live color-only request and geometry-only statistics. No compilation or gameplay validation. Other P0 items unchanged.


### P0 batch 29 — preserve original HUD strip edge artwork
- [x] P0.2: extend only the middle band of the existing opt-in `topstrip`/`iconback` original-image widening path. Keep the outer quarters pixel-exact, preserving edge details and keyed/paletted values; no replacement assets. Existing exact loader names, width gates, allocator ownership and original modes unchanged. This is an independent extension policy, not a recreation of reference art. The middle band can still stretch detail; actual strip artwork and gameplay need validation.
- [x] Regression for indexed pixels and preserved edge samples; existing native thunk 2-pixel input checks full copy and OOM. Compilation and gameplay not run.


### P0 batch 30 — semantic scale for measured mode and weapon groups
- [x] P0.1/P0.3: retail MODES lookup at 0x410c9e initializes three owned states at 0x40f089/0x40f097/0x40f0a5, signed offsets at +0xd8/+0xdc and right/bottom anchored layout at 0x40f130. WEAPON lookup at 0x410c55 initializes seven states at 0x413eda..0x413f2e, offsets +0x388/+0x38c and center-X/top-relative layout at 0x414070. Reference lookup sites 0x41b8d8/0x41b93d instantiate different layout objects; reference changelog calls out changed weapon/mode panels. Independently implement scaling on the retail-owned input group rather than copying reference layout or assets.
- [x] New signature-checked startup hooks intercept the two initializer layout calls only. The native thunk stages all owned packed/indexed image allocations, verifies distinct storage, copies exact packed samples at rounded scaled dimensions, then publishes dimensions and scales signed anchor offsets before tail-calling original layout. On unsupported headers/OOM, free staged allocations and keep every original header/offset. Original 100% modes untouched; no per-frame dispatch. All pages preflight before patching. Existing interpreter path is unchanged; hardware/software native callers share the guest layout.
- [x] Regression source checks actual native thunk success, original offset/pixel rollback on OOM, exact output and release ownership; standalone new thunk assembled with GNU as --32, no Rust build/gameplay. Weapon text fixed-size inset/height, health/timer CPU paths, other UI groups and custom screen hitboxes are not proven by this patch. Reference art and original asset archives were not copied. No P1/P2 changes.


### P0 batch 31 — correct baseline-relative HUD anchors
- [x] Follow-up comparative disassembly of retail initialization 0x40f94d–0x40f96d proves the globals at 0x4e61f0/0x4e61f4 hold width-640 and height-480, not absolute dimensions. Correct batch 30 group offsets: mode uses displacement from (640,480), weapon from (320,0); scale the displacement with symmetric rounding then add the baseline anchor back. Original layout then adds the existing extra-width/height deltas. This fixes the off-screen shift in batch 30 for positive layout coordinates. Test at 200% maps (638,479) to (636,478) before the retail size delta, while OOM still preserves original offsets. No local runtime validation.


### P0 batch 32 — ordered partial viewport clear rectangles
- [x] P0.4/P0.8: actual guest viewport Clear provider parses bounded signed D3DRECT lists and appends validated per-rectangle color/depth commands in submission order. Invalid/overflow/outside-viewport lists fail atomically; original full viewport clear retains fast path. Partial clears require a live scene and known initial clear or queued work; initial standalone partial clears and out-of-viewport clipping still not supported. Nonuniform attached guest depth persistence and retail Signal Lost/rear-view confirmation remain open.
- [x] Regression on shared dispatch policy covers multiple distinct rectangles, invalid-tail atomicity, ordering and clear-only submission statistics. Existing scissor regressions exercise GL color/depth isolation. No compilation or gameplay executed.


### P0 batch 33 — timer text layout and clipping scale
- [x] P0.3/P0.5: retail timer registration HUDTimer (0x40f995) points to object 0x4ea654. STATS layout at 0x41097c reads x/y through 0x413ad0 and adds width-640 to x. Timer constructor at 0x40efe5–0x40f020 initializes a 60x15 text rectangle. Signature-check both call sites, run original parser and scale its right/top-relative position, then scale the constructor's rectangle to the existing UI font DPI before the original callback. No clock/simulation changes. Preserve no-op 100% and unsupported coordinate behavior.
- [x] Synthetic native thunk regression uses a mock original parser, checks position (570,12)->(500,24) at 200%, 180x45 rectangle at 300% and original continuation return. New assembly checked with GNU as --32, full Rust/GPU/gameplay tests not run. Other CPU HUD statistics and actual timer visibility in custom layouts remain unverified.


### P0 batch 34 — center statistics and ammunition text clip size
- [x] P0.3/P0.5: disassembly at 0x4108c4–0x41092e verifies first STATS label is centered using (width-640)/2 and a fixed +/-20 horizontal/+10 vertical rectangle. Apply the same checked original-parser wrapper with center anchor 320, scale the fixed half-width and height. Weapon text rect at 0x414100 uses 12-pixel height; scale it with DPI (existing left/right image-derived bounds retained). All five signatures validated before writing either code page, immediate values remain signed-byte-safe through 300%. This adjusts the existing text, not gameplay stats or ammo counts; on unsupported group image scale the text rectangle may still be larger than artwork.
- [x] Native fixture checks failed signature leaves bytes untouched and 300% scaled constants; parser mock tests both center/right anchors. Standalone assembly validated; no Rust compilation or runtime tests.


### P0 batch 35 — provider sprite scaling honors effective DPI
- [x] P0.1/P0.5: fallback Blt scaling now uses only the launcher's validated CrtState effective DPI, never re-parses RECOIL_UI_SCALE per draw. This preserves interpreter/default behavior and the original-resolution cap even when UI diagnostics are enabled. Measured object/text/reticle origins remain excluded; the unclassified fallback is still experimental, not semantic layout. Regression covers 100/200%, retail caps, measured origins and self-copy.
- [ ] P0.1–P0.3: complete per-object semantics and shield/health gauge local coordinates; weapon/modes, timer, center stats, ammo rect and reticle have integrated paths, but actual layout/artwork is unverified. Background widening is opt-in and center stretch may distort.
- [ ] P0.4: identify and validate the rear-view-specific object, projection and texture/viewport lifecycle (ordered rectangle clears are implemented).
- [ ] P0.5: verify remaining CPU HUD and font paths/layout; measured bitmap/text scaling and selected native layouts implemented, not universal.
- [ ] P0.6–P0.7: menu/briefing and matching hitboxes must share actual container/config coordinate transforms. Do not apply visual-only sprite scaling to interactive objects as a claimed fix.
- [ ] P0.8: verify Signal Lost and occlusion on owner-supplied retail installation; ordered partial clears, key/alpha and framebuffer provider changes are not proof that all retail effects work. Initial standalone partial clears and nonuniform attached guest-depth import remain unresolved.
- [ ] P0.9: full compile/regression and gameplay validation deferred per user instruction. No test success claimed.

### P0 batch 36 — deferred viewport clears
- P0.4/8 ordered depth and combined rectangle clears now survive BeginScene once, including subsequent full clears. Abort discards deferred commands. Preserve guest color on leading partial clears. Color-only initial clears with unknown depth and nonuniform guest depth remain open. Retail rear-view and Signal Lost unverified. Other batch 35 gaps unchanged.
- Deferred fish check `cargo test --manifest-path runtime/Cargo.toml viewport_rectangle_clear_list_is_ordered_and_atomic`. No build or gameplay run.

### P0 batch 37 — viewport-edge clear clipping
- P0.4/8 guest Clear intersects signed rectangles with the current viewport, skips disjoint regions and rejects inverted bounds before submission. This supersedes batch 32's outside-viewport limitation. Retail effects and all remaining batch 35/36 issues still unverified.
- Deferred fish checks `cargo test --manifest-path runtime/Cargo.toml viewport_rectangle_clear` and `env RECOIL_UI_SCALE=200 RECOIL_HUD_WIDEN=1 fish runtime/tools/play_recoil.fish --frontend --hardware --fps 60 --render-resolution 1920x1080 --resolution 1920x1080`.


### P0 batch 38 — preserve depth for initial color-only viewport clears
- [x] P0.4/P0.8: initial color-only D3D2 viewport clears (full or partial rectangle lists) are now accepted only when existing depth can be reproduced safely. `attached_guest_depth` classifies missing/non-Z attachments as `Default`, accepts a single attached 16-bit Z surface matching target dimensions/pitch and readable row-major uniform contents as `Uniform(depth/65535)`, and returns `Unsupported` for nonuniform, unreadable, wrong-format/size/pitch, locked/lost, missing or multiple distinct Z attachments. The guest Clear provider evaluates this only when `clear_needs_preserved_depth` says no geometry and no pending depth clear for the same viewport already establishes depth; rejection returns `0x80004001` without mutating pending clear state. A pending depth clear for the same rectangle makes a subsequent color-only clear safe because depth was explicitly reset.
- [x] Preserve existing behavior: full-viewport clears continue through the pending full-target fast path (no guest framebuffer seed/copy); full initial color-only clears import the uniform attached depth into the GPU clear depth instead of resetting to `1.0`. Partial initial color-only clears queue ordered scissored clear commands, seed current guest color only for the requested region path, preserve pixels outside the rectangle through region writeback, and preserve pixels/depth inside the region. `preserve_guest_depth` tracks this dependency across `BeginScene`, clears on `EndScene`/`AbortScene`, and `flush_scene_region` revalidates attached depth before rendering; if it became nonuniform/unsupported between Clear and EndScene, flush fails before writeback instead of silently resetting depth. Geometry/live-scene clears keep ordered scissored color-only semantics and preserve GPU depth. No software renderer, resolution, native execution, asset or ownership changes.
- [x] P0.9 source regressions added: `attached_guest_depth_accepts_only_uniform_supported_z_surface` (default, uniform, nonuniform, unsupported format/lock/pitch/dimensions, duplicate/multiple Z, missing attachment, read failure), `initial_color_only_clear_requires_preservable_depth_and_orders_deferred_clear` (rejection/acceptance, pending depth clear, deferred rectangle order, end/abort reset), `abort_clears_initial_color_only_preservation_state`, and `adapter_initial_color_only_clear_checks_attached_depth_and_partial_rects` (actual guest Clear provider with attached depth changes). GPU-source regressions under `d3d2-gpu-test`: `initial_partial_color_only_clear_preserves_outside_pixels_and_existing_depth` (existing uniform depth occludes far geometry, near geometry passes, outside pixels preserved), `initial_full_color_only_clear_preserves_existing_depth_fast_path` (full fast path imports uniform depth and writes clear color), `deferred_partial_color_clear_order_reaches_gpu_and_clears_depth_on_request` (deferred queue ordering and later depth reset), and `flush_rejects_mutated_nonuniform_attached_depth_without_writeback`.
- [ ] Remaining limitations: nonuniform attached guest depth still has no import/shared-depth representation, so initial color-only clears over it are rejected rather than approximated; unreadable/multiple/ambiguous Z attachments are conservatively rejected; only 16-bit matching-size Z surfaces are accepted; GPU depth persistence across separate EndScene calls still relies on uniform/default depth replay, not full depth-surface sharing. Compilation, GPU tests and retail gameplay validation were deliberately deferred per instruction. P0 semantic anchoring/CPU HUD/menu briefing/weapon/rear-view/Signal Lost verification and P1/P2 items remain open as recorded above.
- [ ] P0 status after batch 38: ordered color/depth clears and partial rectangle scissoring implemented (source, gameplay unverified); initial full/partial color-only clears supported for default/uniform attached depth only; nonuniform depth import and rear-view/Signal Lost gameplay confirmation still open; compilation/GPU/retail validation pending.
- Deferred Fish validation commands:
```fish
cargo test --manifest-path runtime/Cargo.toml attached_guest_depth
cargo test --manifest-path runtime/Cargo.toml initial_color_only_clear
cargo test --manifest-path runtime/Cargo.toml abort_clears_initial_color_only
cargo test --manifest-path runtime/Cargo.toml viewport_rectangle_clear
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test initial_partial_color_only_clear -- --test-threads=1
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test initial_full_color_only_clear -- --test-threads=1
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test deferred_partial_color_clear_order -- --test-threads=1
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test flush_rejects_mutated_nonuniform -- --test-threads=1
env RECOIL_UI_SCALE=200 RECOIL_HUD_WIDEN=1 fish runtime/tools/play_recoil.fish --frontend --hardware --fps 60 --render-resolution 1920x1080 --resolution 1920x1080
```


### P0 batch 39 — ordered depth recognition, HUD layout follow-through

- [x] D3D2 Clear now shares a single depth-dependency decision between the guest adapter and both queue paths. A pending or deferred earlier depth clear containing each requested rectangle is sufficient for that later color-only clear; uncovered rectangles still require reproducible guest depth. No inferred union coverage, no assumption that adjacent rectangles cover gaps, no loss of an earlier import dependency. Existing live-geometry policy and full-clear fast path retained.
- [x] Abort restores the previous implicit clear color, discards queued clears and their dependency flags; successful EndScene commits the pending color. Attached uniform depth rejects active DCs and short reads. Moved batch 38 synthetic surface/GPU fixtures into the existing test module where Memory, RefCell, DdrawPixelFormat and sibling gpu_test are in scope (source-level test/build correction). Existing diagnostic preserve override retained.
- [x] Verified retail weapon layout 0x4140f6/0x4140fd/0x414100 and 0x41415d/0x41416c: scale count left/right insets, text height and right/bottom icon inset using effective DPI. Retains original image-derived bounds and existing group anchor. Added seven-state packed image transaction regression covering mixed 8/16-bit synthetic states, skipped embedded fields, center/top-relative anchor and allocation rollback.
- [x] Timer layout: retail 0x4109bf virtual slot +0x18 (0x4bcd40) copies all four RECT fields; STATS initialization overwrites only left/top at 0x4109b0/0x4109b9, leaving the previous label's right/bottom. Signature-check and complete the 60x15 DPI-scaled rectangle from the already anchored left/top before the same virtual call. Constructor scaling and original clock unchanged. Native test checks the actual stack/thiscall transfer and signature failure atomicity.
- [x] Bitmap/reticle path: retain strict packed 16-bit font-atlas parser input; separately instantiate the existing startup image-resize thunk for the three reticle call sites, supporting packed 8-bit indices/palette metadata as well as 16-bit samples. Retail 0x4107ee/0x4107fe/0x41080e and 0x46d900/0x46dd30 verify shared loader and indexed metadata; reticle measures original loader output after binding. Added regression source assertions for exact nearest-neighbor samples, preserved palette and OOM rollback on synthetic headers. Unsupported/auxiliary images unchanged. Separate reticle state allocations are not an all-state transaction.
- [ ] Health/shield inspected from owner-supplied executable: 0x40eb2d -> 0x413d30 parent binding and right/bottom offsets, 0x40eb72 -> 0x413990 text relative to actual parent, 0x40ec20 -> 0x413c10 inclusive gauge coordinates and measured local extent at +0x138/+0x13c. Need verify gauge dynamic fill, configuration schema and transactional parent/child allocation/placement together before modifying this group. No speculative patch.
- [ ] Remaining: nonuniform depth import and depth sharing between scenes; actual retail rear view/Signal Lost; group-wide fallback coordination (fixed DPI text insets may not match unscaled art if a group allocation fails); full CPU HUD/font coverage, remaining semantic objects, widescreen backgrounds, custom menu/briefing/hitbox synchronization. No P1/P2 work or retail redistribution. No actual compilation, regression execution or gameplay performed.

P0 implementation status (Done means the measured source path is integrated, not gameplay validated):

| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects and group fallback |
| Widescreen backgrounds | Partial | Aspect-aware composition and visual check |
| Weapon panel | Partial | Group fallback and other panel placement |
| Health/shield | Partial | Parent/text/gauge coordinated transaction and dynamic fill |
| Ammunition | Partial | Fallback coordination; actual count/layout validation |
| Timer | Done | Validate constructor and STATS rectangle in retail |
| Reticle | Done | Validate packed inputs, alternate state centering and failure behavior |
| Rear-view | Partial | Identify verified rear-view object/lifecycle |
| CPU HUD | Partial | Remaining CPU-painted components |
| Bitmap text | Partial | Remaining fonts/layouts and DPI validation |
| Custom menus | Partial | Retail custom containers |
| Briefing | Partial | Retail layout/container |
| Hitboxes | Partial | Match retail visual transforms |
| Signal Lost | Pending | Identify effect-specific failure and route |
| Transparency | Partial | Additional retail effect validation |
| Depth/occlusion | Partial | Nonuniform import/shared depth; ordered clear subset integrated |

2 Done, 13 Partial, 1 Pending. Regression execution and retail validation remain deferred. New and expanded regression sources:

```fish
git switch work/native-x86
git pull --ff-only origin work/native-x86
cargo test --manifest-path runtime/Cargo.toml d3d2::tests
cargo test --manifest-path runtime/Cargo.toml deferred_depth_clear_recognition
cargo test --manifest-path runtime/Cargo.toml scene_abort_restores
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu timer_ui
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu hud_stats_text_patch
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu ui_group_transaction
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu ui_image_loader
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu font_atlas_native_thunk
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test d3d2::tests -- --test-threads=1
env RECOIL_UI_SCALE=200 RECOIL_UI_TRACE=1 RECOIL_D3D2_DIAGNOSTIC=compose fish runtime/tools/play_recoil.fish --frontend --hardware --fps 60 --render-resolution 1920x1080 --resolution 1920x1080
```


### P0 batch 40 — nonuniform attached depth import

- [x] Valid readable matching 16-bit guest Z attachments are now classified as uniform or nonuniform. Clear dispatch accepts both without allocating a snapshot. Explicit depth-preserving and mixed-viewport flushes recheck the attachment and capture nonuniform samples as tightly packed top-down u16 values (ignore pitch padding). Uniform/default scalar fast paths and ordinary legacy nonuniform fallback retained. Reject unsupported/missing/active-DC/locked/lost depth when explicit preservation requires it.
- [x] GLES2 uses bounded pixel-center GL_POINTS batches with color writes disabled and depth compare ALWAYS before ordered scene replay; skip max-depth samples already established by the initial clear. No new context, extensions, depth texture dependencies or framebuffer format changes. Guest color seed does not alter depth, and later explicit depth clears still take priority within their scissor. Clear flags and GPU error handling remain intact. No GPU-to-guest Z readback or guarantee of cross-EndScene GPU depth persistence; ordinary legacy nonuniform import remains unchanged to avoid unmeasured cost.
- [x] Added source regression coverage for pitched nonuniform snapshot/classification and clear provider, exact checkerboard occlusion, top-down orientation, depth-reset rectangle ordering and busy-depth rejection without color writeback. Compilation/GPU execution deferred. Existing depth/occlusion and rear-view task statuses remain Partial (source import implemented, shared depth and retail sequence outstanding). Other P0 statuses unchanged from batch 39.

Deferred Fish checks:
```fish
cargo test --manifest-path runtime/Cargo.toml attached_guest_depth
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test nonuniform_depth_seed -- --test-threads=1
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test flush_rejects_busy_attached_depth -- --test-threads=1
```

### P0 batch 41 — transactional weapon panel/count layout
- [x] Select the original weapon-layout routine on group allocation failure and a private, DPI-adjusted in-memory copy on success. The supported layout routine is checked by its full fingerprint and each immediate is checked before adjustment. The copy is made at runtime exclusively from the user's mapped, verified installation; no retail bytes are bundled. Original game code is not modified by this operation. Existing seven-state group ownership/rollback, right-bottom anchoring, original clock and font path are retained.
- [x] Added regression source coverage for atomic checked layout adjustment and distinct success/failure layout dispatch through the native group thunk. The fixed text insets no longer diverge from image-group success/failure. Global font scaling remains independent of this allocation transaction, and actual panel/count layout and other semantic paths still need validation. Weapon panel and ammunition remain Partial until the residual font coordination/coverage is addressed; all other P0 statuses unchanged.
- No compilation or gameplay run. Fish: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu weapon_layout_insets` and `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu ui_group_transaction`.

### P0 batch 42 — CPU paint to actual packed RGB surfaces
- [x] GDI BitBlt/StretchBlt window-surface path now honors validated 24/32-bit RGB masks and preserves unused destination bits (including RGB555's high bit), rather than assigning BGR/BGRA bytes unconditionally. Read only affected clipped spans for formats with unused bits; fully specified packed formats and paletted paths do not add a destination read. Source bitmap dimensions, address arithmetic and invalid wide masks checked. Existing 16-bit alpha-mask behavior remains intact. GDI text/DirectDraw DC staged writeback likewise keeps unassigned RGB555 bits even for changed pixels.
- [x] Extended source regressions for reversed RGB order in 24/32 bpp, clipped writes, preservation of row padding/outside pixels and unused bits, ARGB1555, and rejecting overlapping masks without destination mutation.
- P0 CPU HUD, bitmap text, transparency, custom menus and briefing continue Partial: the shared CPU paint path is corrected, but the retail object-specific layout/coverage and visual checks remain. No P1/P2 changes, retail content or gameplay validation.
- Fish: `cargo test --manifest-path runtime/Cargo.toml gdi_blit_to_window_surface` and `cargo test --manifest-path runtime/Cargo.toml directdraw_hud_dc_preserves`.

### P0 batch 43 — guest screen/client coordinates
- [x] Absolute SDL frame-relative mouse positions are converted to the root guest window's screen coordinates before storing GetCursorPos state. Native menu hit tests still consume frame-relative points; relative DirectInput is untouched. ClientToScreen, ScreenToClient and GetWindowRect now resolve nested WS_CHILD origins from the same stored window geometry (not popup owner coordinates); GetClientRect stays local. Missing parents/cycles are rejected. The existing no-nonclient-border model is unchanged.
- [x] Regression source exercises live cursor translation and actual User32 provider calls with a negative root origin, nested child positions, owned popup, cycle and missing parent. Existing render/presentation mapping and letterbox rejection are unchanged. No retail object geometry is guessed.
- Fish: `cargo test --manifest-path runtime/Cargo.toml live_cursor_and_nested_guest_hitboxes`.

Current P0 implementation table (validation separately deferred; supersedes older snapshots):

| Task | Status | Remaining implementation dependency |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional measured semantic objects, font fallback |
| Widescreen backgrounds | Partial | Aspect-aware composition beyond existing edge-preserving stretch |
| Weapon panel | Partial | Measured image/layout transaction integrated; global font fallback and other paths |
| Health/shield | Partial | Coordinated parent/text/gauge resize and dynamic fill |
| Ammunition | Partial | Local layout transaction integrated; font fallback and remaining paths |
| Timer | Done | Retail validation deferred |
| Reticle | Done | Retail validation deferred |
| Rear-view camera | Partial | Identify verified rear-view lifecycle; ordered clear and attached depth import integrated |
| CPU HUD | Partial | Actual CPU-painted object coverage beyond corrected shared GDI paint paths |
| Bitmap text | Partial | Remaining font/parser/layout coverage |
| Custom menus | Partial | Retail custom container transforms |
| Mission briefing | Partial | Retail briefing container transform |
| Hitboxes | Partial | Shared screen/client provider fixed; custom retail hitboxes must track corresponding object geometry |
| Signal Lost | Pending | Identify effect-specific failure and route |
| Transparency | Partial | Shared GPU/CPU mask/key handling improved; remaining effect-specific behavior |
| Depth and occlusion | Partial | 16-bit nonuniform import integrated; GPU-to-guest Z synchronization and cross-scene depth sharing |

2 Done, 13 Partial, 1 Pending. No compilation, regression execution or gameplay validation. Users supply legitimately acquired game installation; no retail resources bundled. No P1/P2 changes.

### P0 batch 44 — persist exact explicit depth resets across scenes
- [x] Factor shared matching 16-bit attached-depth validation. EndScene prepares an exact depth-clear writeback for explicit depth-reset rectangles after the last possible depth-writing draw, including a pending initial reset when no depth-writing draw follows. Validate the entire plan and readable backing before GPU/color writeback; reject ambiguous, locked/lost/DC-active, aliased or invalid depth attachments for this exact writeback. No extra surface read for ordinary geometry scenes with no known reset suffix.
- [x] After successful GPU color writeback, publish only the known reset rectangles as 0xffff in guest Z memory; preserve other pixels and pitch padding. The next explicit preservation scene can import those values using batch 40. The routine does not replace unknown rasterized depth with a guessed constant; full GPU-to-guest rasterized Z synchronization remains open. Software/interpreter compatibility and ordinary full-viewport rendering path retained. Source-only regression for suffix ordering, non-depth-writing draws, busy attachment and pitch padding; GPU regression for reset in one EndScene and occlusion in the next.
- P0 depth/occlusion and rear-view remain Partial (explicit depth-reset persistence now integrated, arbitrary rasterized Z sharing/retail lifecycle outstanding). Other P0 statuses unchanged: 2 Done, 13 Partial, 1 Pending. No CI, compilation or gameplay run. No retail data added.
- Fish: `cargo test --manifest-path runtime/Cargo.toml depth_clear_writeback_only`; `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test explicit_depth_clear_survives -- --test-threads=1`.

### P0 batch 45 — independent color key and binary alpha for nearest sampling
- [x] Permit keyed ARGB1555 draws when both texture filters are nearest. Encode exact packed key match, non-key alpha-zero, and non-key alpha-one as three distinct GPU snapshot alpha codes; the shader discards only the key, restores original binary alpha before texture blending and alpha test, and never unpremultiplies the non-key RGB. Key-disabled snapshots retain raw alpha. Existing cache identity and RGB-key bilinear path unchanged, no supplementary texture/channel upload or additional copy on ordinary formats.
- [x] Focused source regression checks queued immutable snapshots, exact key including the native alpha bit, cache reuse, key-disabled behavior and rejection of filtered alpha keys. GPU regression checks keyed fragments do not occlude, non-key zero-alpha fragments can still write depth if alpha testing is disabled, and alpha testing uses the original binary value.
- Transparency stays Partial: filtered alpha-plus-key formats need independent coverage (not approximated); no proof that retail Signal Lost or other effect uses this state. No P1/P2 changes, original resolutions and software path preserved. No compilation or gameplay performed.
- Fish: `cargo test --manifest-path runtime/Cargo.toml keyed_argb1555_nearest_keeps`; `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test keyed_argb1555_nearest_shader -- --test-threads=1`.

### P0 batch 46 — DPI-aware aspect-preserving widescreen strips
- [x] The opt-in verified native topstrip/iconback loader now receives the existing effective UI percentage and render height. Uniform nearest-neighbor scale of both edge bands and vertical dimension preserves the edge artwork aspect ratio; only the center band absorbs remaining display width. The exact packed source pixels and indexed palette are retained; no new assets. Publish width/height/row stride/count/pointer only after complete allocation/copy, preserve original image on OOM, unsupported layouts, nonpositive center span or vertically oversized DPI result. 100% behavior and <=1024 width gate unchanged.
- [x] Expanded actual native-thunk source regression: 200% edge samples, vertical duplication, center interpolation, coherent metadata, OOM rollback and rejecting vertical overflow before allocation. Reset allocator logs between independent existing 100% fixtures to avoid stale success counts. Both original loader call sites retain existing signature checks. No build or visual validation yet.
- P0.2 Widescreen backgrounds: Done for the two identified HUD-strip assets and the existing opt-in widening path; other custom screen/menu/briefing layouts remain separate Partial items. Actual retail art/placement at 100/150/200% must be checked after compile. No replacement assets or retail bytes added.

Updated P0 implementation status (validation separately deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects and font fallback |
| Widescreen backgrounds | Done | Validate original topstrip/iconback opt-in composition at multiple DPI values |
| Weapon panel | Partial | Global font fallback and other paths |
| Health/shield | Partial | Coordinated parent/text/gauge resize and dynamic fill |
| Ammunition | Partial | Font fallback and remaining paths |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle and arbitrary rasterized Z sharing |
| CPU HUD | Partial | Retail CPU-painted object coverage |
| Bitmap text | Partial | Remaining font/parser/layout coverage |
| Custom menus | Partial | Retail custom container transforms |
| Mission briefing | Partial | Retail briefing container transform |
| Hitboxes | Partial | Custom retail hitboxes matching object geometry |
| Signal Lost | Pending | Identify actual effect-specific failure |
| Transparency | Partial | Filtered alpha+key and effect-specific behavior |
| Depth and occlusion | Partial | Exact reset writeback integrated; arbitrary rasterized Z sync outstanding |

3 Done, 12 Partial, 1 Pending. Source changes only; compilation, regression execution and gameplay remain deferred.
Fish: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu hud_native_thunk_executes_indexed_copy_and_oom`; `env RECOIL_HUD_WIDEN=1 RECOIL_UI_SCALE=200 RECOIL_UI_TRACE=1 fish runtime/tools/play_recoil.fish --frontend --hardware --fps 60 --render-resolution 1920x1080 --resolution 1920x1080`.

### P0 batch 47 — ammunition font follows committed weapon-panel layout
- [x] Comparative verification in the supplied retail executable: weapon initialization calls its embedded text object's virtual font setter at 0x00413fb7 (return 0x00413fbd); the setter's CreateFontA returns at 0x004babf9. At that call, fourteen arguments precede the saved parent ESI and outer return. The weapon text object is at parent+0xe0, vtable 0x004d3a88; the existing verified layout setter publishes its text RECT with original height 12 or the rounded DPI height.
- [x] The existing GDI provider now selects font DPI from that exact committed rectangle for this caller, preserving original font dimensions if the transactional seven-image panel group falls back or if geometry is invalid. Other font callers, indirect font copies, and 100% remain unchanged. Source regression invokes registered CreateFontA for original, resized, invalid and unrelated layouts; existing measurement/copy tests retained.
- Weapon panel and ammunition: Done for the identified seven-state panel and its formatted count, including allocation rollback; render/gameplay validation still required. Unidentified CPU HUD and bitmap text paths remain separately Partial. No new retail code or data distributed.

Updated P0 implementation status (validation separately deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects |
| Widescreen backgrounds | Done | Validate original topstrip/iconback opt-in composition |
| Weapon panel | Done | Validate seven-state image group, DPI and OOM fallback |
| Health/shield | Partial | Coordinated parent/text/gauge resize and dynamic fill |
| Ammunition | Done | Validate formatted count and alignment for all weapon states |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle and arbitrary rasterized Z sharing |
| CPU HUD | Partial | Retail CPU-painted object coverage |
| Bitmap text | Partial | Remaining font/parser/layout coverage |
| Custom menus | Partial | Retail custom container transforms |
| Mission briefing | Partial | Retail briefing container transform |
| Hitboxes | Partial | Custom retail hitboxes matching object geometry |
| Signal Lost | Pending | Identify actual effect-specific failure |
| Transparency | Partial | Filtered alpha+key and effect-specific behavior |
| Depth and occlusion | Partial | Exact reset writeback integrated; arbitrary rasterized Z sync outstanding |

5 Done, 10 Partial, 1 Pending. No compilation, regression execution, CI or gameplay performed.
Fish: `cargo test --manifest-path runtime/Cargo.toml weapon_font_follows_committed_panel_geometry`; `cargo test --manifest-path runtime/Cargo.toml retail_text_font_scale_keeps_measurement_and_font_copy_consistent`; `env RECOIL_UI_SCALE=200 RECOIL_HUD_WIDEN=1 RECOIL_UI_TRACE=1 RECOIL_HUD_TRACE=1 fish runtime/tools/play_recoil.fish --frontend --hardware --fps 60 --render-resolution 1920x1080 --resolution 1920x1080`.

### P0 batch 48 — bitmap-font space advance tied to atlas resize
- [x] Verified the supplied executable's font record initializer and parser call at 0x0046f0ab / 0x0046f0c7. The original parser at 0x0046f130 derives its space advance as floor(atlas_width / 95) - 1. Applying this formula after increasing the atlas size scales the one-pixel subtraction incorrectly (e.g. width 190 at 200%: original space 1 becomes 3 instead of 2).
- [x] Existing native atlas thunk computes the original advance and rounds it once at effective DPI; only a successfully published replacement returns that advance. A guarded call-site wrapper passes the value in the caller's own font record, and the parser wrapper retains the original parser's result/count/glyph rectangles, correcting the space field only when all 95 entries parse. Failure/OOM leaves retail spacing intact. No global mutable scratch, changes to the interpreter or resource layout, or additional framebuffer copies. Original 100% bypass preserved; reticles do not use the parser wrapper.
- [x] Regression source invokes actual generated x86 loader and parser wrappers with a synthetic atlas: OOM, original width, 200% space advance, partial parse failure; preflight test verifies malformed parser signature leaves all loader call sites untouched. Existing packed-color/blank-column and GDI measurement tests remain.
- Bitmap text: Done for identified native bitmap-atlas and measured GDI text paths, including space metrics and fallback. Unidentified CPU drawing, custom container sizing and interactive geometry remain separate Partial tasks; real font assets and fractional DPI glyph appearance still require local validation.

Updated P0 implementation status (validation separately deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects |
| Widescreen backgrounds | Done | Validate original topstrip/iconback opt-in composition |
| Weapon panel | Done | Validate seven-state group and fallback |
| Health/shield | Partial | Coordinated parent/text/gauge resize and dynamic fill |
| Ammunition | Done | Validate count alignment and weapon states |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle and arbitrary rasterized Z sharing |
| CPU HUD | Partial | Retail CPU-painted object coverage |
| Bitmap text | Done | Validate known atlas/GDI text paths, space and glyph spacing at fractional DPI |
| Custom menus | Partial | Retail custom container transforms |
| Mission briefing | Partial | Retail briefing container transform |
| Hitboxes | Partial | Custom retail hitboxes matching object geometry |
| Signal Lost | Pending | Identify actual effect-specific failure |
| Transparency | Partial | Filtered alpha+key and effect-specific behavior |
| Depth and occlusion | Partial | Arbitrary rasterized Z sync outstanding |

6 Done, 9 Partial, 1 Pending. Source implementation only; no compilation, regression execution, CI or gameplay performed. No retail assets distributed.
Fish: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu font_space_advance_follows_successful_atlas_resize`; `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu ui_image_loader_checks_all_reticle_sites_before_patching`; `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu font_atlas_native_thunk_scales_both_axes_and_preserves_failed_load`. Compare opt-in scale 100, 150 and 200 in the menu/briefing/HUD with the same original installed game.

### P0 batch 49 — SHIELD background, label and live fill share one DPI transaction
- [x] Verified the owner-supplied retail initializer 0x0040eb00 (SHIELD config selected at 0x00410b69): owned parent at +0x1c, text at +0xd8, four-vertex gauge at +0x37c. Parent bind 0x413d30 receives screen deltas relative to 640x480; child binds 0x413990/0x413c10 use local offsets, and gauge stores its measured height/width at +0x138/+0x13c. The live update 0x411f10 clamps the fraction, multiplies by the stored height, and adjusts two vertices against the existing bottom. No simulation or value/threshold changes.
- [x] Opt-in native bootstrap verifies the full initializer fingerprint before modifying its three call sites. The parent wrapper preflights ownership, object types and child configuration extents; reuses the existing indexed/packed owned-image resize; preserves right/bottom anchor displacement and initial text font on allocation/format failure. Only after replacement publication does it reposition the parent and recreate its original font through the existing GDI provider at effective DPI. The initializer's private, otherwise unused-until-gauge-output stack local carries the committed DPI to the two child binders. They construct temporary local config fields (original text pointer retained, inclusive rectangle endpoints transformed through exclusive edges), then call the original layout routines, including their dynamic gauge extent writes. No permanent config mutation, global scratch, retail-image redistribution or per-frame work.
- [x] Regression source exercises the actual parent and both child wrappers via synthetic original binder/allocator/font stubs: allocation fallback, invalid gauge preflight, right/bottom displacement, font gated by commit, 100/150/200% local coordinates and inclusive bounds, unchanged input data. Existing GDI provider regression covers original-scale early SHIELD font as well.
- Health/shield: implementation Done for the verified SHIELD panel and live fill/label; real asset headers, 100/150/200% placement and depletion/recharge must still be validated. Other semantic HUD objects and CPU-only widgets remain Partial. No P1/P2 changes.

Updated P0 implementation status (validation separately deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Other semantic objects |
| Widescreen backgrounds | Done | Validate original topstrip/iconback opt-in composition |
| Weapon panel | Done | Validate seven-state group and fallback |
| Health/shield | Done | Validate SHIELD original assets, scale, depletion/recharge and fallback |
| Ammunition | Done | Validate count alignment and weapon states |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle and arbitrary rasterized Z sharing |
| CPU HUD | Partial | Retail CPU-painted object coverage |
| Bitmap text | Done | Validate atlas/GDI paths and fractional spacing |
| Custom menus | Partial | Retail custom container transforms |
| Mission briefing | Partial | Retail briefing container transform |
| Hitboxes | Partial | Custom retail hitboxes matching object geometry |
| Signal Lost | Pending | Identify actual effect-specific failure |
| Transparency | Partial | Filtered alpha+key and effect-specific behavior |
| Depth and occlusion | Partial | Arbitrary rasterized Z sync outstanding |

7 Done, 8 Partial, 1 Pending. Compilation/regression execution/gameplay deferred, no CI.
Fish: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu shield_ -- --test-threads=1`; `cargo test --manifest-path runtime/Cargo.toml weapon_font_follows_committed_panel_geometry`; `env RECOIL_UI_SCALE=200 RECOIL_HUD_TRACE=1 RECOIL_UI_TRACE=1 fish runtime/tools/play_recoil.fish --frontend --hardware --fps 60 --render-resolution 1920x1080 --resolution 1920x1080`.

### P0 batch 50 — shared custom-screen vertical origin and TARGET markers
- [x] Verified TARGET's five independently owned image loads at 0x00410b8a..0x00410bca. Reuse the existing guarded native image resize before binding; target-arrow/marker placement reads selected image width/height after binding (0x00412117..0x00412274 and 0x004123cd..0x00412429), including edge bounds. No per-frame transforms or replacement pixels; individual resize failure retains original measured dimensions. Extend atomic loader-site preflight and regression to all five sites.
- [x] Shared custom-screen constructor 0x004b9540 selects vertical origin -40/0/60/144 for retail 400/480/600/768 heights. Extended mode 7 previously retained 144 at every height. Derive the same 480-high centering formula from actual render height and change only the verified mode-7 immediate at 0x004b96cc; leave 800x600, 1024x768 and unmodified retail startup untouched. Main menus and briefing (0x00403a92) use this constructor/loader; common image, button and text positioning (0x004b9bf2, 0x004b9cbf, 0x004b9dfa, 0x004ba165) reads the shared offset, so this introduces no separate mouse coordinate transform. Regression covers original/extended modes, exact instruction neighbors and signature rejection.
- Custom menus, briefing and hitboxes remain Partial: a shared vertical-origin correction is not full DPI scaling. Need ownership-aware image/state resizing, horizontal/aspect layout and measured text/hitbox checks for actual controls. HUD anchoring/CPU HUD remain Partial (additional gameplay widgets and CPU-painted paths). No game resources distributed.

Updated P0 implementation status (validation separately deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects; five TARGET marker sizes now use measured placement |
| Widescreen backgrounds | Done | Validate original topstrip/iconback opt-in composition |
| Weapon panel | Done | Validate seven-state group and fallback |
| Health/shield | Done | Validate SHIELD original assets, scale, depletion/recharge and fallback |
| Ammunition | Done | Validate count alignment and weapon states |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle and arbitrary rasterized Z sharing |
| CPU HUD | Partial | Retail CPU-painted object coverage |
| Bitmap text | Done | Validate atlas/GDI paths and fractional spacing |
| Custom menus | Partial | Vertical origin corrected; DPI/image states/horizontal layout outstanding |
| Mission briefing | Partial | Vertical origin corrected; background and text geometry outstanding |
| Hitboxes | Partial | Shared origin corrected; complete custom-control geometry verification |
| Signal Lost | Pending | Identify effect-specific failure |
| Transparency | Partial | Filtered alpha+key and effect-specific behavior |
| Depth and occlusion | Partial | Arbitrary rasterized Z sync outstanding |

7 Done, 8 Partial, 1 Pending. Compilation, regression execution and gameplay deferred; no CI.
Fish: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu custom_screen_origin_matches_extended_render_height -- --test-threads=1`; `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu ui_image_loader_checks_all_reticle_sites_before_patching -- --test-threads=1`; compare main menu, briefing and target markers at 1024x768, 1920x1080 with 100/150/200% DPI using original installed game.

### P0 batch 51 — filtered ARGB1555 key coverage and material alpha
- [x] Remove the linear/mixed filter rejection for verified packed ARGB1555 only. Immutable snapshot stays identical (exact key=0, non-key zero alpha=1, non-key full alpha=255). Nearest retains single-texture decode. Filtered draw mode 3 derives RGBA coverage/premultiplied RGB and one GL_ALPHA plane from that snapshot on GPU-cache upload. Both use identical filtering/address modes; zero coverage discards, RGB is normalized by coverage to avoid key-color fringes, and separately filtered native alpha (including zero key coverage) drives blend and alpha test. Non-key alpha-zero does not become key discard.
- [x] Cache tracks both GL objects and combined bytes; encoding changes for the same snapshot invalidate the GPU representation, both planes share eviction and transient cleanup, allocation failure returns without guest writeback. Ordinary RGB/nearest paths have no new texture allocation/upload or extra framebuffer copy. Actual performance not measured.
- [x] Regression source covers immutable submission/cache reuse through mixed-filter transition and key disable, filtered material alpha, edge coverage, key discard/depth, alpha-test rejection, sampler-state changes and switching one cached ID back to nearest. No execution yet.
- Transparency remains Partial: other alpha+key formats conservatively unsupported and Signal Lost remains unlocated. No change to software, interpreter, or unrelated P1/P2 behavior.

Updated P0 implementation status (validation separately deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects |
| Widescreen backgrounds | Done | Validate original topstrip/iconback opt-in composition |
| Weapon panel | Done | Validate seven-state group and fallback |
| Health/shield | Done | Validate SHIELD original assets, scale, depletion/recharge and fallback |
| Ammunition | Done | Validate count alignment and weapon states |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle and arbitrary rasterized Z sharing |
| CPU HUD | Partial | Retail CPU-painted object coverage |
| Bitmap text | Done | Validate atlas/GDI paths and fractional spacing |
| Custom menus | Partial | DPI/image states/horizontal layout outstanding |
| Mission briefing | Partial | Background and text geometry outstanding |
| Hitboxes | Partial | Complete custom-control geometry verification |
| Signal Lost | Pending | Identify effect-specific failure |
| Transparency | Partial | ARGB1555 nearest and filtered integrated; other alpha+key formats/effect-specific verification |
| Depth and occlusion | Partial | Arbitrary rasterized Z sync outstanding |

7 Done, 8 Partial, 1 Pending. Compilation, regression execution and gameplay deferred; no CI.
Fish: `cargo test --manifest-path runtime/Cargo.toml keyed_argb1555_keeps_native_alpha_distinct_across_filter_changes`; `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test keyed_argb1555_ -- --test-threads=1`; compare hardware keyed HUD and software at original and extended resolutions.

### P0 batch 52 — ordinary viewport draws import existing nonuniform guest Z
- [x] EndScene previously classified a nonuniform attached Z surface, but populated the sample array only for explicit preservation or mixed viewports. An ordinary single-viewport scene without a depth clear silently seeded default max Z instead. Always request exact samples when importing existing depth; matching uniform surfaces still use the scalar fast path. A leading ordered depth reset covering the transfer region bypasses the import entirely. Mixed viewport preservation rejects unsupported/busy depth instead of implicitly clearing gaps. Existing unclassified legacy fallback remains unchanged for ordinary scenes without explicit preservation.
- [x] GPU regression source exercises checkerboard attached depth through the actual ordinary EndScene path with no explicit clear or special preservation flag; occluded pixels retain blue while passing pixels become red. Existing partial/initial-clear, orientation and abort tests retained. Exact arbitrary rasterized Z export/shared GPU-to-guest depth is still outstanding, as is retail rear-view sequencing; do not claim either complete.
- Nonuniform import may cost more than the incorrect reset, while ordinary uniform/explicit full-clear paths retain the existing fast paths. Benchmark locally.

Updated P0 implementation status (validation separately deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects |
| Widescreen backgrounds | Done | Validate original topstrip/iconback opt-in composition |
| Weapon panel | Done | Validate seven-state group and fallback |
| Health/shield | Done | Validate SHIELD original assets, scale, depletion/recharge and fallback |
| Ammunition | Done | Validate count alignment and weapon states |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle and arbitrary rasterized Z sharing |
| CPU HUD | Partial | Retail CPU-painted object coverage |
| Bitmap text | Done | Validate atlas/GDI paths and fractional spacing |
| Custom menus | Partial | DPI/image states/horizontal layout outstanding |
| Mission briefing | Partial | Background and text geometry outstanding |
| Hitboxes | Partial | Complete custom-control geometry verification |
| Signal Lost | Pending | Identify effect-specific failure |
| Transparency | Partial | ARGB1555 nearest/filtered integrated; other alpha+key formats/effect-specific verification |
| Depth and occlusion | Partial | Ordinary/explicit guest-Z import integrated; arbitrary rasterized Z export outstanding |

7 Done, 8 Partial, 1 Pending. Compilation, regression execution and gameplay deferred; no CI.
Fish: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test ordinary_single_viewport_imports_existing_nonuniform_guest_depth -- --test-threads=1`.

### P0 batch 53 — preserve provably cleared Z outside later viewport writes
- [x] Extend exact depth-clear writeback to retain parts of earlier clear rectangles outside later depth-writing clips. Reverse ordered traversal tracks a conservative bounding union of later write clips and subtracts it into at most four disjoint strips per clear. A full-viewport write still terminates the scan immediately; no per-pixel raster prediction, new GPU copy or depth readback. Overlapping unknown rasterized depths remain untouched, including target padding. This is useful for disjoint gameplay/rear-view viewport sequences but is not a substitute for actual rasterized depth export.
- [x] Source regression checks a full reset followed by a central depth-writing viewport, all four surviving strips, untouched unknown Z and padding, disjoint and fully covered clips. Existing suffix/initial/deferred clear regressions remain. Not compiled/executed.

P0 status unchanged (validation deferred): 7 Done, 8 Partial, 1 Pending.
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects |
| Widescreen backgrounds | Done | Validate original topstrip/iconback opt-in composition |
| Weapon panel | Done | Validate seven-state group and fallback |
| Health/shield | Done | Validate SHIELD original assets, scale, depletion/recharge and fallback |
| Ammunition | Done | Validate count alignment and weapon states |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle and arbitrary rasterized Z sharing |
| CPU HUD | Partial | Retail CPU-painted object coverage |
| Bitmap text | Done | Validate atlas/GDI paths and fractional spacing |
| Custom menus | Partial | DPI/image states/horizontal layout outstanding |
| Mission briefing | Partial | Background and text geometry outstanding |
| Hitboxes | Partial | Complete custom-control geometry verification |
| Signal Lost | Pending | Identify effect-specific failure |
| Transparency | Partial | Other alpha+key formats/effect-specific verification |
| Depth and occlusion | Partial | Known reset regions and guest-Z import integrated; arbitrary rasterized Z export outstanding |

Fish: `cargo test --manifest-path runtime/Cargo.toml depth_clear_writeback_`. No compilation, CI, gameplay, P1/P2 or retail asset changes.

### P0 batch 54 — exact color-key and alpha planes for remaining supported masked RGB textures
- [x] Extend the filtered ARGB1555 two-plane shader to other already-supported masked RGB 16/24/32-bit alpha formats, for nearest and linear/mixed filters. Compare the whole original packed key before expansion, preserving native alpha including 0 and 1 separately from key coverage; validate contiguous nonoverlapping masks, pitch, dimensions, lifetime and source key range. Store coverage RGBA plus the material-alpha plane in an immutable cached snapshot (5 bytes/texel, accounted in scene/decoded/upload budgets). Mode 4 uploads both planes directly from that snapshot; no intermediate conversion allocation in C. RGB565, indexed keys, unkeyed RGB and the packed ARGB1555 fast paths remain unchanged.
- [x] Source regressions cover full packed key identity including alpha, 32-bit alpha 0/1/2, 16-bit ARGB4444, guest padding, invalid key, filter changes, immutable cache reuse and GPU alpha precision, key discard/depth and filtered blending. No tests executed.
- Transparency: Done for the identified supported-format DirectDraw/D3D2 color-key/alpha provider implementation (including nearest and filtered packed-alpha draws). Actual retail appearance/fidelity and performance still require validation. Unknown effect-specific Signal Lost behavior remains its own Pending task. No claims about unimplemented texture formats, gameplay bugs or unsupported assets.

Updated P0 implementation status (validation separately deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects |
| Widescreen backgrounds | Done | Validate original topstrip/iconback opt-in composition |
| Weapon panel | Done | Validate seven-state group and fallback |
| Health/shield | Done | Validate SHIELD original assets, scale, depletion/recharge and fallback |
| Ammunition | Done | Validate count alignment and weapon states |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle and arbitrary rasterized Z sharing |
| CPU HUD | Partial | Retail CPU-painted object coverage |
| Bitmap text | Done | Validate atlas/GDI paths and fractional spacing |
| Custom menus | Partial | DPI/image states/horizontal layout outstanding |
| Mission briefing | Partial | Background and text geometry outstanding |
| Hitboxes | Partial | Complete custom-control geometry verification |
| Signal Lost | Pending | Identify effect-specific failure |
| Transparency | Done | Validate supported-format key/alpha, shader/cache and retail HUD; unknown effect-specific Signal Lost tracked separately |
| Depth and occlusion | Partial | Known reset regions and guest-Z import integrated; arbitrary rasterized Z export outstanding |

8 Done, 7 Partial, 1 Pending (50% implementation completion). No compilation, regression execution, gameplay, CI, P1/P2 or retail asset changes.
Fish: `cargo test --manifest-path runtime/Cargo.toml keyed_masked_alpha_formats_keep_all_alpha_values_and_exact_keys`; `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test keyed_masked_alpha_planes_shader -- --test-threads=1`.

### P0 batch 55 — conditional exact 16-bit rasterized depth export
- [x] The existing GLES2 target now detects a non-multisampled, actual 16-bit depth buffer and the whole-token GL_NV_read_depth extension. Only supported targets with a matching guest Z16 attachment and a depth-writing draw request rasterized depth readback, scoped to the scene transfer rectangle. No config/profile changes or additional readback on unsupported targets, clear-only scenes or targets without compatible attached Z.
- [x] EndScene validates guest backing and color/Z non-aliasing, imports existing Z as before, and publishes the bottom-up exact u16 samples in guest row order only after successful GPU/color readback. Preserve pitch padding and pixels outside the clip; odd widths use pack alignment 1 only during the depth read. A driver that rejects the optional depth read disables that capability and falls back to the existing provably-known clear-region writeback; uninitialized samples are never published.
- [x] Regression source verifies odd-width subrectangle orientation, untouched padding/outside pixels, rejection without mutation on malformed sample count, and cross-scene occlusion using actual rasterized Z on capable EGL targets (explicit capability skip otherwise). Compilation and execution deferred.
- Remaining: portable arbitrary Z export on targets without an exact readable Z16 buffer, verified retail rear-view sequencing, and FPS measurement on capable drivers. The optional depth transfer and later nonuniform import can add cost; no claim of measured performance or universal depth support.

P0 implementation status (validation separately deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects |
| Widescreen backgrounds | Done | Retail validation |
| Weapon panel | Done | Retail validation |
| Health/shield | Done | Retail validation |
| Ammunition | Done | Retail validation |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle and portable shared Z |
| CPU HUD | Partial | Additional CPU-painted objects |
| Bitmap text | Done | Retail validation |
| Custom menus | Partial | DPI/image states/horizontal layout |
| Mission briefing | Partial | Background and text geometry |
| Hitboxes | Partial | Matching custom-control geometry |
| Signal Lost | Pending | Identify effect-specific failure |
| Transparency | Done | Retail/provider validation |
| Depth and occlusion | Partial | Exact Z16 export integrated on compatible targets; portable fallback still only known clears |

8 Done, 7 Partial, 1 Pending (50%). Fish validation: `cargo test --manifest-path runtime/Cargo.toml raster_depth16_readback_preserves_outside_and_padding`; `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test raster_depth16_readback_preserves_occlusion_across_scenes_when_supported -- --nocapture --test-threads=1`. Benchmark uncapped hardware at original and extended resolutions. Keep user-supplied legitimate installation; no retail assets, no CI, no P1/P2.

### P0 batch 56 — paired mission briefing WORDWRAP and font DPI
- [x] Verified in the user-supplied retail executable: the shared explicit binder at 0x004ba0e0 reads WORDWRAP, builds a local zero-origin RECT, calls virtual +0x6c (0x0040bec0 for text) and creates the font through 0x004babb0. The briefing's MISSION_NAME, OBJECTIVE_SUMMARY and OBJECTIVE_DESC return sites are 0x00403abd/0x00403ad1/0x00403ae5; their plain-text vtable is 0x004d3a88. The later text measurement/raster routine consumes the object's WORDWRAP RECT.
- [x] At the existing CreateFontA provider, pair the opt-in DPI increase with the verified wrap extent for those three wrapped controls only. Check the exact outer/binder return chain, saved and explicit object identity, vtable, wrap flag, original local RECT, and actual primary/display dimensions; round both extents once and keep the retail origin. If the larger rectangle cannot fit or the layout cannot be established, retain the original font instead. Already scaled extents are not multiplied again. Unwrapped/unrelated controls, indirect font copies, 100% and other font paths retain their existing policy.
- [x] Integrated provider regression source covers fractional DPI rounding, matching font and wrap, unchanged origin, repeat calls, off-screen fallback, 100%, and unrelated binders. No compilation or regression execution.
- Remaining: complete briefing background/locator layout, text/control overlap and hitbox checks with actual configuration/retail gameplay; this narrow implementation does not establish all custom-screen DPI geometry.

P0 implementation status (validation deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects |
| Widescreen backgrounds | Done | Retail validation |
| Weapon panel | Done | Retail validation |
| Health/shield | Done | Retail validation |
| Ammunition | Done | Retail validation |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle and portable shared Z |
| CPU HUD | Partial | Additional CPU-painted objects |
| Bitmap text | Done | Retail validation |
| Custom menus | Partial | DPI/image states/horizontal layout |
| Mission briefing | Partial | Verified title/summary/description wrapped typography integrated; whole-screen geometry/background and overlap checks outstanding |
| Hitboxes | Partial | Matching custom-control geometry |
| Signal Lost | Pending | Identify effect-specific failure |
| Transparency | Done | Retail/provider validation |
| Depth and occlusion | Partial | Portable arbitrary rasterized Z |

8 Done, 7 Partial, 1 Pending (50%). Fish validation: `cargo test --manifest-path runtime/Cargo.toml briefing_wordwrap_and_font_scale_together_at_verified_binder`; compare briefing at 100% and 150%/200% with original and extended resolutions, including long objective text and navigation. No P1/P2, CI, retail executable or asset distribution.

### P0 batch 57 — retain cleared Z between disjoint later viewport draws
- [x] On the portable known-clear writeback path, track up to eight distinct, non-contained later depth-writing clips and subtract their actual rectangles instead of their enclosing bounding box. This retains exactly known cleared gaps between separate viewports while never publishing unknown rasterized pixels. A single full-viewport write still exits the reverse scan immediately; the tracker uses a fixed stack array, and only multiple clips require temporary fragment vectors. Cap fragments at 64 and collapse excessive clip complexity to the previous conservative bounding-box behavior.
- [x] Regression source covers a full clear followed by two disjoint depth-writing views, exact gap publication, preserved unknown samples and padding, and conservative bounded fallback after too many clips. Existing partial/ordered clear and exact-Z16 tests retained. Not compiled/executed.
- No new GPU transfer/readback or changes to software rendering. Arbitrary portable Z export and retail rear-view lifecycle still outstanding; depth and occlusion remains Partial.

P0 implementation status (validation deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects |
| Widescreen backgrounds | Done | Retail validation |
| Weapon panel | Done | Retail validation |
| Health/shield | Done | Retail validation |
| Ammunition | Done | Retail validation |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle and portable shared Z |
| CPU HUD | Partial | Additional CPU-painted objects |
| Bitmap text | Done | Retail validation |
| Custom menus | Partial | DPI/image states/horizontal layout |
| Mission briefing | Partial | Wrapped typography integrated; full background/control geometry outstanding |
| Hitboxes | Partial | Matching custom-control geometry |
| Signal Lost | Pending | Identify effect-specific failure |
| Transparency | Done | Retail/provider validation |
| Depth and occlusion | Partial | Portable arbitrary rasterized Z |

8 Done, 7 Partial, 1 Pending (50%). Fish validation: `cargo test --manifest-path runtime/Cargo.toml depth_clear_writeback_`; run prior Z16 and briefing regression commands. No compilation, regression execution, gameplay, CI, P1/P2 or retail asset changes.

### P0 batch 58 — map Signal Lost to the briefing text and correct message buffer allocation
- [x] Comparative evidence: supplied reference's message-name table maps MSG_SIGNAL_LOST to integer 0x110. In the owner retail executable, the briefing loop at 0x00404280 calls the normal message lookup at 0x004a5bf0 with that ID (0x00404366), sets the embedded text at +0xb394 and makes it visible. This is the TRANSMISSION_HALTED control constructed by 0x004ba740 and bound at 0x00403b1c (return 0x00403b21); it is not an assumed special D3D shader. The original lookup passes 256 as nSize with FORMAT_MESSAGE_FROM_HMODULE|FORMAT_MESSAGE_ALLOCATE_BUFFER.
- [x] Extend the verified paired wrap/font DPI path to that specific plain-text control. Correct the existing module FormatMessageA allocate-buffer route to honor nSize as the minimum allocated character count as well as the actual message plus terminator, validate the output address, and release the allocation if its publication fails. Use only the installed game's resources; no hardcoded replacement message or bundled resources.
- [x] Regression source extends the actual font provider test to the Signal Lost binder and checks synthetic allocated message terminator, allocation size and invalid output nonallocation.
- Signal Lost advances Pending -> Partial: identified retail text/lifecycle and integrated relevant provider/UI fixes. Actual reason for the reported visual defect still needs a live transmission-completion comparison, including message-resource loading, text visibility, background/image state and color/depth composition. Do not equate the identified text control with a proven fix for the entire effect.

P0 implementation status (validation deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects |
| Widescreen backgrounds | Done | Retail validation |
| Weapon panel | Done | Retail validation |
| Health/shield | Done | Retail validation |
| Ammunition | Done | Retail validation |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle and portable shared Z |
| CPU HUD | Partial | Additional CPU-painted objects |
| Bitmap text | Done | Retail validation |
| Custom menus | Partial | DPI/image states/horizontal layout |
| Mission briefing | Partial | Wrapped text integrated; full background/control geometry |
| Hitboxes | Partial | Matching custom-control geometry |
| Signal Lost | Partial | Text lookup/binder mapped and DPI/buffer fix integrated; visual effect not established |
| Transparency | Done | Retail/provider validation |
| Depth and occlusion | Partial | Portable arbitrary rasterized Z |

8 Done, 8 Partial, 0 Pending (50% implementation-complete). Fish: `cargo test --manifest-path runtime/Cargo.toml briefing_wordwrap_and_font_scale_together_at_verified_binder`; `cargo test --manifest-path runtime/Cargo.toml format_message_allocated_buffer_honors_retail_minimum_and_terminator`; verify briefing at completion/skip with owner-installed localized message resources. Compilation, regression execution and gameplay remain deferred. No CI, Codex, main, P1/P2 or bundled retail assets.

### P0 batch 59 — exact Z16 export through optional GLES2 depth textures
- [x] Extend batch 55's exact depth readback with a driver-independent (non-NV-specific) path using the standard GL_OES_depth_texture extension. Prefer existing direct NV_read_depth; otherwise lazily create a color RGBA8 + depth texture FBO for scenes that already request arbitrary guest Z16 export. Check FBO completeness, actual depth and color channel bits, nonmultisampled buffers, fragment highp precision, and seven exact clear/sample/byte-pack probes before using the alternate target. See Khronos OES_depth_texture specification (https://registry.khronos.org/OpenGL/extensions/OES/OES_depth_texture.txt).
- [x] Read scene color before packing depth into two 8-bit channels on the existing pbuffer; source texture is detached from the active framebuffer. Pack only the scene clip with nearest sampling, dithering/blending/depth disabled, restore normal bindings/state for next scene, keep reusable CPU scratch, decode exact bottom-up Z16 into batch 55's existing guest writeback. No extra FBO/readback for scenes without matching attached guest depth and depth-writing geometry. Optional setup/readback failures disable the path and retain known-clear fallback, never publish uninitialized samples.
- [x] Added GPU regression source for exact nonuniform seed values including 0/1/255/256/32769/65534, odd-width subrectangle orientation, independent color readback and switching back to ordinary rendering. Run with `RECOIL_D3D2_DEPTH_PACK=1` to select the texture path (capability skip if unsupported); `=0` disables packed fallback for comparison. Existing cross-scene occlusion test exercises the same exporter.
- Remaining: unsupported GLES2 implementations without exact readable/sampleable depth16 still only export known clear regions; no portable guarantee on every driver. Benchmark on owner hardware, check FPS and rear-view lifecycle. Existing interpretation/software path untouched. This is an integrated extension-based portable subset, not universal support.

P0 status (validation deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects |
| Widescreen backgrounds | Done | Retail validation |
| Weapon panel | Done | Retail validation |
| Health/shield | Done | Retail validation |
| Ammunition | Done | Retail validation |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle |
| CPU HUD | Partial | Additional CPU-painted objects |
| Bitmap text | Done | Retail validation |
| Custom menus | Partial | DPI/image states/horizontal layout |
| Mission briefing | Partial | Full background/control geometry |
| Hitboxes | Partial | Matching custom-control geometry |
| Signal Lost | Partial | Visual effect/lifecycle not established |
| Transparency | Done | Retail/provider validation |
| Depth and occlusion | Partial | Exact export on NV/OES-capable targets; unsupported-driver fallback and practical fidelity/performance |

8 Done, 8 Partial, 0 Pending (50%). Fish validation (deferred): `env RECOIL_D3D2_DEPTH_PACK=1 cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test depth16_readback_ -- --nocapture --test-threads=1`; repeat without flag and benchmark with `RECOIL_D3D2_DEPTH_PACK=0`. No compilation, regression execution, gameplay or CI run. No retail assets distributed; require legitimate owner-provided installation.


### P0 batch 60 — clipped CPU text staging
- [x] Window-DC DrawTextA now stages only the visible intersection of its clipping rectangle with the primary surface. Word wrapping, alignment and line origins still derive from the original bounds; memory DCs, full-surface clipping and DT_NOCLIP keep their existing bulk paths.
- [x] Share existing packed pixel decoding/encoding with GetDC/ReleaseDC. Read only clipped packed rows, retain exact unchanged pixels and padding, and write only rows with changed color. No conversion of the rest of the frame for ordinary clipped labels. Empty/off-screen rectangles return layout height without framebuffer access.
- [x] Regression source compares clipped right-aligned text at the bottom/right of a padded 32-bit primary against the bitmap DC raster, verifies untouched pixels/padding and off-screen text. Existing RGB565, paletted, masks, wrap and accelerator tests retained. No tests compiled or executed.
- CPU HUD remains Partial: this integrates a safe CPU text composition/performance improvement, not proof of all CPU-painted retail objects or custom-screen geometry. Existing layout policies, software renderer, native/interpreter separation and original resolutions retained.

P0 implementation status (validation deferred): 8 Done (widescreen backgrounds, weapon panel, health/shield, ammunition, timer, reticle, bitmap text, transparency); 8 Partial (HUD semantic anchoring, rear-view camera, CPU HUD, custom menus, mission briefing, hitboxes, Signal Lost, depth/occlusion); 0 Pending, 50% implementation-complete. Remaining dependencies as in batch 59.
Deferred Fish regression: `cargo test --manifest-path runtime/Cargo.toml draw_text_`; `cargo test --manifest-path runtime/Cargo.toml draw_text_window_region_matches_bitmap_and_preserves_packed_padding`; repeat batch 59 exact depth regressions and compare CPU HUD/briefing at original and extended modes. No compilation, CI, gameplay, P1/P2 or retail asset distribution.


### P0 batch 61 — bulk Z16 texture seed on exact portable path
- [x] On the batch 59 OES-depth-texture target only, check exact ushort subimage import with the same seven value probes as export. On capable drivers, replace per-pixel point submission with one tightly packed depth texture subimage upload, flipping guest top-down rows into GL bottom-up order and copying only the active clip. Reuse the depth-pack scratch allocation; restore unpack alignment and FBO/texture bindings.
- [x] Optional upload failure disables only the upload optimization. Restore the scene FBO, reset the affected depth clip (not color), then run the existing point seed. Probe failure retains point import with exact export. RECOIL_D3D2_DEPTH_UPLOAD=0 chooses the original point importer for comparison. The NV direct readback, no-export, uniform depth, and unsupported-driver paths retain existing behavior.
- [x] Extended exact-readback regression to a second nonuniform odd-width seed replacing earlier samples with max-depth values in both rows, checking scene color remains unchanged. Prior cross-scene occlusion regression remains applicable. Source/static review only; compilation, driver support and performance remain unverified.
- Depth/occlusion remains Partial: exact import/export integrated on capable drivers, known-clear fallback on unsupported drivers; retail rear-view/Signal Lost sequencing and performance require future owner validation.

P0 implementation status (validation deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects |
| Widescreen backgrounds | Done | Retail validation |
| Weapon panel | Done | Retail validation |
| Health/shield | Done | Retail validation |
| Ammunition | Done | Retail validation |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle |
| CPU HUD | Partial | Additional CPU-painted objects; clipped text staging integrated |
| Bitmap text | Done | Retail validation |
| Custom menus | Partial | DPI/image states/horizontal layout |
| Mission briefing | Partial | Full background/control geometry |
| Hitboxes | Partial | Matching custom-control geometry |
| Signal Lost | Partial | Visual effect/lifecycle not established |
| Transparency | Done | Retail/provider validation |
| Depth and occlusion | Partial | Unsupported-driver fallback and practical fidelity/performance |

8 Done, 8 Partial, 0 Pending (50% implementation-complete). Deferred Fish: `env RECOIL_D3D2_DEPTH_PACK=1 cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test depth16_readback_ -- --nocapture --test-threads=1`; repeat with `RECOIL_D3D2_DEPTH_UPLOAD=0` and compare original point seed; run batch 60 text tests. Benchmark with/without optional depth export/seed on owner hardware. No builds, CI, P1/P2, retail assets or ownership changes.


### P0 batch 62 — shared horizontal custom-screen origin
- [x] Verified owner executable stores both custom-screen origins at 0x004b96c6 (object+0xa944=0, +0xa948=144 in selector 7). Graphic binder 0x004b9bf2, animated button binder 0x004b9cbf, generic text binder 0x004b9dfa, explicit briefing binder 0x004ba165 and nested-control setup 0x004b5a25 use the same two fields. The button binder adds the origin before its virtual position call, not after draw submission.
- [x] Extend the existing extended-resolution-only origin hook with a guarded 16-byte instruction signature and small no-register/no-flags store thunk. Keep the prior y=(height-480)/2 and add x=(width-1024)/2 relative to selector 7's original 1024-wide canvas. This is a layout policy preserving relative reference-mode positions, not independently scaling artwork or inventing a new control rectangle. Keep original selectors untouched. All listed object position consumers receive the same translation.
- [x] Extended existing native regression to check both origin stores, untouched original modes and bytes outside the patch, signature mismatch atomicity, and execute the actual patched site against a synthetic object with neighboring sentinels.
- Custom menus, mission briefing and hitboxes remain Partial: shared origin alignment is integrated; animated state ownership/size, DPI-dependent image and text geometry, full-screen background coverage, independently positioned controls and actual pointer hit testing still need evidence/retail comparison. No claim of complete custom-screen scaling. The new horizontal centering policy needs gameplay validation at extended aspect ratios.

P0 status (validation deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects |
| Widescreen backgrounds | Done | Retail validation |
| Weapon panel | Done | Retail validation |
| Health/shield | Done | Retail validation |
| Ammunition | Done | Retail validation |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle |
| CPU HUD | Partial | Additional CPU-painted objects |
| Bitmap text | Done | Retail validation |
| Custom menus | Partial | Shared origin XY integrated; DPI/image state/layout coverage |
| Mission briefing | Partial | Shared origin XY and paired text integrated; full background/control layout |
| Hitboxes | Partial | Shared origin before button positioning; other scaled bounds and pointer comparison |
| Signal Lost | Partial | Visual effect/lifecycle not established |
| Transparency | Done | Retail/provider validation |
| Depth and occlusion | Partial | Unsupported-driver fallback and practical fidelity/performance |

8 Done, 8 Partial, 0 Pending (50%). Fish regression: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu custom_screen_origin_matches_extended_render_height -- --nocapture`; run batch 56/58 briefing, batch 60 CPU text, batch 59/61 depth tests when hardware is available. Visual checklist: compare original 800x600 / 1024x768 against 1280x720 / 1920x1080, verify full backgrounds and click each displayed custom menu/briefing control, including nested controls. Defer build, tests and gameplay; no CI, main, P1/P2, bundled game files or ownership bypass.


### P0 batch 63 — correct custom-screen anchor policy and isolate depth packing state
- [x] **Supersedes batch 62's horizontal translation.** Rechecked supplied reRECOIL changelog (Pasted text 20261228-192332, resolution/menu entry): menus at new resolutions explicitly retain left alignment and vertical centering. Owner selector-7 constructor already has x=0. Preserve that original store and the prior y=(height-480)/2 policy, verifying the full adjacent XY signature; modify only the original Y immediate. Remove batch 62's unnecessary horizontal thunk. Do not claim all controls scale or that a centered 1024-wide canvas is the desired design. The five verified shared-origin readers from batch 62 remain relevant for subsequent ownership-aware DPI work.
- [x] Updated native regression to require byte-for-byte preservation of the x-anchor store and original modes, exact y at extended modes, and no mutations on a signature mismatch in either store.
- [x] Preserve the normal GLES2 dithering state during optional Z16-to-color byte packing, including error paths and first-use precision probes. Exact depth pack still disables dithering only for its own pass. The existing depth seed/color/target-switch regression remains the relevant driver check.
- P0 custom menus, briefing, hitboxes and depth remain Partial; no status promotion. Current missing evidence: full owner-installed custom screen image/config and state geometry, semantic NANITE/SENSOR child placement and CPU draws, retail rear-view and Signal Lost lifecycle, and exact depth support/performance on actual drivers. No speculative changes to those unmapped parts.

P0 status (validation deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects |
| Widescreen backgrounds | Done | Retail validation |
| Weapon panel | Done | Retail validation |
| Health/shield | Done | Retail validation |
| Ammunition | Done | Retail validation |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle |
| CPU HUD | Partial | Additional CPU-painted objects |
| Bitmap text | Done | Retail validation |
| Custom menus | Partial | Left anchor preserved; DPI/image state/layout coverage |
| Mission briefing | Partial | Shared vertical origin and paired text; full background/control layout |
| Hitboxes | Partial | Matching scaled custom-control bounds and pointer comparison |
| Signal Lost | Partial | Visual effect/lifecycle not established |
| Transparency | Done | Retail/provider validation |
| Depth and occlusion | Partial | Exact NV/OES path; unsupported-driver fallback and practical fidelity/performance |

8 Done, 8 Partial, 0 Pending (50%). Deferred Fish: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu custom_screen_origin_matches_extended_render_height -- --nocapture`; `env RECOIL_D3D2_DEPTH_PACK=1 cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test depth16_readback_ -- --nocapture --test-threads=1`; repeat with RECOIL_D3D2_DEPTH_UPLOAD=0 and compare color with default no-export. Prior CPU text, briefing and Signal Lost tests still required. No compilation, regression execution, gameplay, CI, P1/P2, bundled retail assets or ownership changes.


### P0 batch 64 — NANITE shared image and anchor
- Verified retail NANITE initializer 0x0040f2e0, call 0x00410331, root vtable 0x004ce870, three bitmap children at +0x3c/+0xf8/+0x1b4 (0x004d3428). First owns image; other two share its header. Root RECT is installed by 4b4190/4b41b0 and position from last child. Screen width delta is assigned at 40f957. 
- Integrated verified callsite hook: after original initialization preflight root/children, one owning image and two nonowning aliases, supported noncentered bitmap objects, measured coordinates and rect. Scale relative to actual horizontal center, preserve top anchor; resize one existing packed image, publish all positions and root rect only if allocation commits. Original 100% path and fallback unchanged; no asset copies committed.
- Regression source exercises actual thunk with mock owner/shared aliases, allocation failure and signed center coordinates; independently assembled thunk with GNU as --32, no Rust build/test/gameplay. Sensor viewport/background/map outline separate; do not classify either full HUD anchoring or CPU HUD as Done.
- Validation: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu nanite_shared_image_scales_positions_and_rect_transactionally -- --nocapture`; compare NANITE visibility 100/150/200% and transition/reload. P0 8 Done, 8 Partial (50%); latest table batch 63 still applies. No CI, main, P1/P2, retail assets or ownership bypass.


### P0 batch 65 — measured NOCLIP CPU text
- Use common signed horizontal/vertical text origins for window and bitmap drawing. A too-small single-line RECT now centers/bottom-aligns instead of silently top-aligning.
- For DT_NOCLIP window DCs derive a tight region from the laid-out cell extents and actual resolved glyph bearings/bitmap dimensions, including opaque cells/accelerators; clip only to physical target. Stage just that packed rectangle using batch 60 path; full-surface regions keep bulk conversion. Memory DC behavior otherwise unchanged.
- Extended window-vs-bitmap regression with tiny right/vertically aligned NOCLIP RECT extending outside its bounds and screen, checking all RGB values and unchanged packed pixels/padding. Source only, no compilation/test run.
- CPU HUD remains Partial (remaining direct retail-painted sensor and other object layouts). P0 8 Done/8 Partial, 50%. Deferred Fish: `cargo test --manifest-path runtime/Cargo.toml draw_text_window_region_matches_bitmap_and_preserves_packed_padding`; `cargo test --manifest-path runtime/Cargo.toml draw_text_a_`. No CI, P1/P2, bundled resources or architecture change.


### P0 batch 66 — explicit menu text DPI
Expanded the existing scoped word-wrap/font transaction to all 20 verified direct return sites of the retail explicit text binder 0x4ba0e0 (owner-supplied executable). Retains object identity, vtable, fit, original dimensions, repeated-call and 100% checks. Integrated GDI provider regression covers non-briefing caller 0x40a874, oversized wrap fallback and unknown caller. Custom menus remain Partial: animated image/button ownership and full control layout/hitboxes remain unresolved. P0 status remains 8 Done / 8 Partial; no compilation or gameplay tests executed. Validate `cargo test --manifest-path runtime/Cargo.toml explicit_text_wordwrap_and_font_scale_together_at_verified_binders`.


### P0 batch 67 — scaled menu hitboxes and composition
Shared legacy-menu rows now stop following disabled/separator ancestors even when their old popup path is still open. Clicks outside the presented canvas dismiss the path rather than activating clipped rows. Scaled DrawMenuBar stages only its actual bar region using the existing format-preserving row writer (no full-frame conversion); original 100% rendering path is unchanged. Expanded live menu regression covers dynamically disabled ancestors. Custom retail menus, briefing and hitboxes remain Partial: animated object scaling and retail control transforms still need evidence; no claim of full custom menu completion. P0 remains 8 Done / 8 Partial. Validate `cargo test --manifest-path runtime/Cargo.toml legacy_menu_dpi_rows_match_hitboxes_and_replace_sibling_path` and `cargo test --manifest-path runtime/Cargo.toml draw_menu_bar_rasterizes_attached_menu_captions_into_primary_surface`.


### P0 batch 68 — multi-viewport camera lifecycle
Allow SetCurrentViewport during an active scene only for a valid attached viewport with target-bounded geometry and supported depth range. Existing per-command TL clip snapshots and mixed-region composition retain earlier queued draw/clear coordinates. Reject invalid transitions before mutation; validate Clear against the selected target before enqueue. Added provider-input regression for switching between disjoint viewports, rejected out-of-bounds selection, clear ordering and union. Rear-view remains Partial: actual retail rear-view camera position/projection and sequence require further evidence; this removes a provider lifecycle restriction rather than asserting the entire camera is fixed. P0 8 Done / 8 Partial. Validate `cargo test --manifest-path runtime/Cargo.toml active_viewport_switch_preserves_submitted_clip_and_clear_order` and mixed viewport GPU tests; no tests run.


### P0 batch 69 — Signal Lost message resource path
Verified owner 0x4a5b60 uses FormatMessageA flags 0x900, then strips final CRLF, copies and frees the result. Bound MESSAGE_RESOURCE_DATA header, block and entry traversal by PE resource size; reject invalid preceding lengths, invalid offsets and truncated text without publishing a buffer. Missing IDs report 317; malformed data reports 13; too-small fixed buffers fail rather than report a truncated string as success. Added end-to-end synthetic PE message resource/provider regression with ID 0x110, allocation/free, missing ID and truncated entry cases. Signal Lost remains Partial: no live reproduction establishes the full visual effect. P0 8 Done / 8 Partial. Validate `cargo test --manifest-path runtime/Cargo.toml signal_lost_message_provider_respects_resource_size_and_missing_entries`.


### P0 batch 70 — depth export fallback
If the NV direct Z16 read rejects the actual format despite advertising support, retain independently eligible OES packing as a one-shot fallback (respecting RECOIL_D3D2_DEPTH_PACK=0/1). Retry the same immutable commands and initial color/depth seed before any guest publication; normal successful direct path still makes one submission. Failed alternate retains existing known-clear-only writeback, never publishes invalid depth samples. Added bounded retry regression; existing odd-width seeded readback and cross-scene occlusion tests exercise exact paths. Depth remains Partial: unsupported drivers cannot export arbitrary raster depth; driver behavior/performance needs local validation. P0 8 Done / 8 Partial. Validate `cargo test --manifest-path runtime/Cargo.toml --features d3d2-gpu-test depth_export_retry_is_bounded_and_never_retries_color_failure` and `env RECOIL_D3D2_DEPTH_PACK=1 cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test depth16_readback_ -- --nocapture --test-threads=1`.


### P0 batch 71 — integration review and viewport clear boundary
- Cross-reviewed batches 64–70 source integration: new native thunk installation, DC staging and guest message lifetimes, menu geometry, per-command viewport clips, and GPU exact-depth retry. Fixed an interaction introduced by allowing active viewport switches: a live main-view draw no longer authorizes a color-only clear in an unrelated viewport without preservable depth. The existing single-viewport live path is retained. Added regression covering rejection, same-view success, safe import and abort. Expanded the message provider test for fixed buffer capacity/terminator.
- No Rust/C compilation, regression execution or gameplay validation performed (owner PC unavailable). NANITE thunk assembler accepted in isolation only. All other evidence is static. The remaining sensor layout, animated menu/briefing ownership, and retail-specific rear view/Signal Lost sequences are not asserted complete.

| P0 task | Implementation | Remaining dependency |
|---|---|---|
| HUD semantic anchoring | Partial | SENSOR viewport/map/gauge/objective and complete child layout |
| Widescreen backgrounds | Done | Visual validation |
| Weapon panel | Done | Visual validation |
| Health/shield | Done | Visual validation |
| Ammunition | Done | Visual validation |
| Timer | Done | Visual validation |
| Reticle | Done | Visual validation |
| Rear-view camera | Partial | Retail camera placement/projection/lifecycle; provider switch integrated |
| CPU HUD | Partial | Remaining retail-specific CPU object geometry/composition |
| Bitmap text | Done | Visual validation |
| Custom menus | Partial | Animated button/image ownership and control layout |
| Mission briefing | Partial | Original resource/config geometry and complete scaling |
| Hitboxes | Partial | Retail animated controls; legacy menu geometry improved |
| Signal Lost | Partial | Actual transmission-completion visual failure not reproduced |
| Transparency | Done | Visual validation |
| Depth and occlusion | Partial | Unsupported exact depth drivers and actual driver performance/scene sequences |

8 Done / 8 Partial / 0 Pending, 50% implementation-complete; no new Done promotion. Validation separate. Cumulative Fish commands (no CI, no Codex, original mode retained; only owner-supplied valid install):
```fish
git switch work/native-x86
git pull --ff-only origin work/native-x86
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu -- --test-threads=1
env RECOIL_D3D2_DEPTH_PACK=1 cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test depth16_readback_ -- --nocapture --test-threads=1
env RECOIL_D3D2_DEPTH_PACK=0 cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test depth16_readback_ -- --nocapture --test-threads=1
env RECOIL_UI_SCALE=150 fish runtime/tools/play_recoil.fish --frontend --hardware --fps 60 --render-resolution 1920x1080 --resolution 1920x1080
```
Repeat gameplay for 100/200% UI and legacy 1024x768, software and hardware; inspect NANITE/SENSOR, mission briefing/menu clicks, rear-view, Signal Lost, overlapping depth and performance.


### P0 batch 72 — SENSOR coordinate consistency
Verified retail SENSOR initializer call at 0x4103ff, routine 0x410d10 halves x/y and w/h independently in its reduced-resolution path, while the exclusion rectangle consumer 0x42f3cd halves the endpoints. For odd origins and odd extents the two disagree by one pixel. Install a signature-guarded native wrapper only at extended resolutions; adjust the internal width/height inputs only for that parity case and restore exact full-resolution right/bottom fields after the original routine. Retain original mode, unscaled geometry, projection initialization and CPU/software behavior. Added actual native thunk regression with mock original and full/half bounds; thunk assembled with GNU as --32 only. No compilation/gameplay tests. This fixes a known SENSOR clip mismatch, not full SENSOR DPI scaling. P0 remains 8 Done / 8 Partial pending scope review. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu sensor_half_edges_keep_full_rect_and_agree_with_endpoint_clip -- --test-threads=1` and compare sensor map edges.


### P0 batch 73 — static screen images and absolute pointer
Verified owner executable static-image binder 0x4b9c1a, explicit position site 0x4b9c3c and retail bounds recompute 0x4b9c5e. At explicit UI scale >100%, resize independent owned noncentered packed images only where the enlarged extent fits the target; keep retail position and bounds recompute, shared/animated/unsupported images unchanged. Live absolute motion and button paths now publish off-canvas (-1,-1) to guest cursor rather than retain stale last in-canvas location. Relative capture and original mode are unchanged. Added actual thunk ownership/fit/position and cursor invalidation regressions; assembly only checked with GNU as --32, no product build or gameplay. Custom menus, briefing and animated hitboxes remain Partial; full animation/layout overlap needs owner resource evidence. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu static_menu_image_scales_only_owned_fitting_images -- --test-threads=1`; `cargo test --manifest-path runtime/Cargo.toml --features interactive absolute_pointer_leaving_canvas_invalidates_guest_cursor`; compare 100/150/200% and letterbox click behavior.


### P0 batch 74 — CPU font clipping and implementation/validation split
Optional system-font glyphs can extend above their nominal line cell. Use the font's actual maximum upper bearing overhang when deciding whether later lines can intersect the destination clip. This retains outlying pixels in both packed window regions and memory bitmaps; the fallback bitmap rasterizer retains the existing zero-overhang early exit. Added deterministic synthetic glyph clipping regression, independent of installed font packages. Validate `cargo test --manifest-path runtime/Cargo.toml system_font_ink_above_cell_survives_bottom_clip`.

CPU HUD is now **Done — validation needed** for the runtime CPU drawing/composition providers (surface/window DC, packed-region writeback, text measurement and raster, CPU/GPU order). Additional retail-specific widget positioning remains tracked under HUD semantic anchoring, rather than duplicating CPU HUD provider work. Signal Lost is **Done — validation needed** for the identified transmission text/message provider and scaled text binder; actual persistent-symptom resolution is explicitly not established until gameplay. Reopen if the original symptom reproduces, capturing the briefing state transition rather than suppressing retail messages.

| P0 task | Implementation | Remaining dependency |
|---|---|---|
| HUD semantic anchoring | Partial | Complete SENSOR/map/objective component DPI and relative placement |
| Widescreen backgrounds | Done | Validation needed |
| Weapon panel | Done | Validation needed |
| Health/shield | Done | Validation needed |
| Ammunition | Done | Validation needed |
| Timer | Done | Validation needed |
| Reticle | Done | Validation needed |
| Rear-view camera | Partial | Actual retail viewport placement/projection/lifecycle evidence |
| CPU HUD | Done | Validation needed; retail widget geometry tracked in HUD anchoring |
| Bitmap text | Done | Validation needed |
| Custom menus | Partial | Animated states and whole-screen layout/overlap |
| Mission briefing | Partial | Full background/control layout/config evidence |
| Hitboxes | Partial | Matching animated control bounds; pointer mapping integrated |
| Signal Lost | Done | Validation needed; identified provider fix only, persistent symptom unconfirmed |
| Transparency | Done | Validation needed |
| Depth and occlusion | Partial | Drivers lacking exact Z16 import/export, actual scene sequences |

10 Done / 6 Partial / 0 Pending (62.5% implementation-complete under the above scope). Every Done item needs deferred owner-PC validation. No Rust/C product compilation, regression execution or gameplay was performed. Both handoffs updated. Remaining partial items have actual code/evidence dependencies, not just unrun tests. Prior cumulative Fish commands still apply; add batch 72–74 targeted commands. No CI, P1/P2, main, replacement assets or ownership changes.


### P0 batch 75 — portable depth preservation
Added an independent GLES2 D16 depth export mode (3) after NV direct and OES packing. Keep normal shader and fast paths unchanged; only when arbitrary depth output is requested on fallback drivers, replay the exact submitted commands in a separate shader that uses the same alpha/color-key discard logic and writes encoded depth instead of visible color. Replay preserves imported Z16 seed, depth comparison/write state, clipping, ordered depth clears, and ignores color-only clears/non-depth-writing draws. Preserve normal color readback; use core D16 renderbuffer/RGBA8 FBO if default pbuffer has wider depth. Gate on non-MSAA/highp/exact bit formats and actual raster equality/byte probe; fail closed and keep existing conservative known-clear fallback if a driver cannot satisfy exact semantics. No general support claim on low-precision/multisampled drivers. Bound alternate retries to three total attempts; no retry after color failure. Added focused GPU regression covering no-write, key/alpha rejection, split depth/color clear, readback and subsequent normal color; existing odd-width seed and cross-scene occlusion tests apply. **Depth and occlusion: Done — validation needed for supported exact D16 provider paths; incapable drivers still deliberately decline arbitrary export**. No local compilation, tests or gameplay executed. Validate `env RECOIL_D3D2_DEPTH_REPLAY=1 cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test depth16_readback_ -- --nocapture --test-threads=1`; A/B `RECOIL_D3D2_DEPTH_REPLAY=0`, previous default and forced OES mode, compare color and profile. P0 11 Done / 5 Partial. No CI, main, P1/P2 or retail assets.


### P0 batch 76 — background-video DPI
Verified owner config key BACKGROUND_VIDEOS 0x4e47f4, loader 0x4bfd40, animation vtable 0x4d4248, draw 0x4bfead and restore bounds 0x4bff94; the latter is a visual/restore rectangle, not proof of clickable BUTTONS behavior. AVI constructor 0x46413d–0x464185 allocates decoded pixels, byte count, width/height and stride, clears palette/alpha/surface. Install both checked sites together for explicit DPI >100. Shared plan permits only decoded packed 16-bit frames, valid storage and dimensions, enlarged rectangle fitting actual target and parent background. Preallocate bounded runtime-owned scratch once; nearest sample current frame in both axes, pass a temporary header to the original drawer, retain original decoder state/pixels/timing. Bounds use the same plan; original 100%, compressed/other/oversized/clipped paths retain retail semantics. Scratch allocation refusal leaves both hooks untouched. Actual native thunk regression covers scaled pixels, next decoded frame, unchanged original header and fitting/nonfitting restore rectangle. Assembly accepted with GNU as --32; no Rust compile or gameplay run. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu decoded_menu_animation_uses_same_scaled_restore_bounds_and_pixels -- --test-threads=1`. P0 remains 11 Done / 5 Partial; buttons, full config layout and independent SENSOR/retail camera still separate. No retail assets distributed.


### P0 batch 77 — inset viewport lifecycle
The Direct3D2 viewport adapter previously required the viewport being cleared to be current, preventing a legal clear-before-select sequence. Resolve its uniquely attached device (retain unique current selection for ambiguous multiple attachments), preflight that viewport against the actual target, and queue its exact rectangle without changing selection. SetViewport2 can now resize/reposition an active current viewport after all affected target/depth-range checks; earlier commands retain their clip snapshots. Permit detaching a noncurrent viewport during a scene without invalidating queued commands; still reject detaching the current viewport. Added integrated adapter regression for a preselection clear, viewport switch, active resize, invalid resize rejection, detach, ordered region union and abort. Validate `cargo test --manifest-path runtime/Cargo.toml attached_inset_clear_and_resize_keep_scene_order_and_selection`. No compile/test/gameplay performed. Rear-view provider lifecycle is closer to complete; exact retail placement/projection and sequencing remain unverified, not a claim that retail camera layout is implemented. P0 remains 11 Done / 5 Partial. No P1/P2, CI, main or retail assets.


### P0 batch 78 — plain bitmap button state transaction
Owner executable shared BUTTONS binder 0x4ba070 calls virtual +0x7c then +0x80 at 0x4ba0a6. The plain binder 0x4b59f0 loads normal, pressed, rollover and disabled bitmap headers at +0xdc/e0/e4/f4; direct hit getter 0x4b5350 derives bounds from current bitmap, and normal position 0x4b3dd0 is shared. Hook the verified postbind instruction for explicit DPI only. Scope to the verified plain class methods, independent current normal image, no label children, no centering/pending draw, same-size optional states, target-fitting extents and (if present) exact original restore rectangle fitting the parent. Reuse the existing multi-image allocation transaction in an anchor-free compact-list mode; abort all if any state is unsuitable, aliases another backing allocation or an allocation fails. Refresh the enlarged bounds and restore rectangle only after all states commit; keep retail coordinates and original virtual callback. Added actual native thunk regression for all four states, failed allocation, mismatched states, parent fit and matching draw/restore bounds. GNU as --32 accepted both assembly sections; no Rust build, regression execution or gameplay. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu leaf_button_scales_all_bitmap_states_and_restore_bounds_atomically -- --test-threads=1` and existing `ui_group_transaction_keeps_pixels_and_anchor_atomic`. Custom menus/briefing/hitboxes remain Partial for controls with child labels, explicit MOSURECT, sliders/radio/list classes and whole-screen layout. No claim of universal DPI. P0 remains 11 Done / 5 Partial; no P1/P2, CI, main or retail assets.


### P0 batch 79 — explicit mouse rectangles
Extended the same button transaction to verified alternate binder 0x4b8850 / vtable 0x4d3850 and hit getter 0x4b8af0. Its cached MOUSERECT at +0x15c..168 and enabled/disabled state aliases +0x16c..178 are separate from ordinary dynamic bounds. Validate documented aliases and the explicit rect inside original visual bounds, scale each endpoint relative to unchanged image origin using the same rounded percentage, then publish only after the shared bitmap transaction succeeds. Out-of-image or degenerate regions retain original visual/hit geometry. Added actual thunk regression for custom inset rectangle, rejection and shared aliases; both assembly sections accepted by GNU as --32. No Rust compilation, tests or gameplay. Same batch 78 test command. Hitboxes are now implemented for identified scaled bitmap paths, along with earlier legacy menus and absolute pointer mapping; controls outside supported DPI scope retain original position/hit geometry. Remaining custom control families/labels and whole-screen layout are implementation dependencies, not just validation. P0 status still 11 Done / 5 Partial pending those dependencies. No P1/P2, CI, main, retail assets.


### P0 batch 80 — SENSOR rebuild parity
Verified both direct calls to 0x410d10 in the owner executable: initial 0x4103ff and map-bounds rebuild 0x4100a9 (routine 0x40ff80, invoked from 0x40ff50/0x412e8e). Previously only initialization used the parity-safe endpoint wrapper, so subsequent rebuild could reintroduce the one-pixel disagreement. Preflight both signatures before mutation and patch their shared executable page to the same existing thunk, retaining the full-resolution rectangle and original-mode behavior. Added installer regression proving bad second signature leaves first unchanged and both valid calls resolve to the same new entry; existing native thunk test covers full/half bounds. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu sensor_ -- --test-threads=1`. No compilation or regression/gameplay execution. Full sensor layout DPI still separate; 11 Done / 5 Partial. No P1/P2, CI, main or retail assets.


### P0 batch 81 — centered bitmap button geometry
Verified the existing position setter 0x4b3dd0 uses the +0x48 center flag and subtracts floor(width/2), floor(height/2). Extend the guarded plain/explicit bitmap-state transaction to centered leaves. Compute new top-left from the same integer center before allocating; reject off-canvas/parent-overflow rectangles and commit the position, restore region, dynamic hit bounds and explicit inset MOUSERECT only after all states have scaled successfully. Noncentered semantics remain unchanged; child labels and unsupported states remain outside this transaction. Extended actual native thunk regression for centered explicit bounds, rollback, and canvas-edge rejection. GNU as --32 accepted the updated section; no Rust compilation, regression run or gameplay. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu leaf_button_scales_all_bitmap_states_and_restore_bounds_atomically -- --test-threads=1`. P0 remains 11 Done / 5 Partial; centered leaf geometry integrated, full screen/label layout still separate. No P1/P2, CI, main or retail assets.


### P0 batch 82 — inset clear-only scene flush
EndScene previously resolved the current viewport even when all queued commands already carried validated rectangles, rejecting an otherwise valid attached inset clear if the unused selection was not initialized. Determine the flush union from the recorded clear/draw rectangles when all commands have snapshots; validate that union against the actual render target. For empty scenes or unsnapshotted commands retain the selected-viewport fallback and its validation. Integrate in the live GPU EndScene adapter without changing the queue, mixed-region seeding or depth behavior. Added regression that routes an attached inset clear through the guest adapter with an unset selected viewport, checks the exact flush region and selection, then checks abort and empty-scene rejection. `cargo test --manifest-path runtime/Cargo.toml attached_inset_clear_only_scene_uses_recorded_region`. Rust compilation/gameplay deferred; exact retail rear-view layout remains Partial. 11 Done / 5 Partial, no P1/P2, CI, main or retail assets.


### P0 batch 83 — labelled bitmap buttons
The owner executable's shared button binder constructs four text-state vectors, +110/+114, +120/+124, +130/+134, and +140/+144 (fourth previously omitted from the empty-label check), each using the text object vtable 0x4cd388 and position setter 0x404cd0. Extend ordinary bitmap-button transactions to bounded, unique, positioned nonwrapped labels without independent restore surfaces. Measure dirty labels with the verified existing +90 virtual method and preflight their already DPI-adjusted raster extents within the enlarged image; calculate every new position relative to the same image origin/center. Only after all owned bitmap states commit, publish child positions through their original setter, retaining the original text, font, state changes and rendering. Reject alternate explicit controls with label-derived hit geometry instead of double-scaling measured bounds; those require their own policy. Regression extends the real thunk test to a fourth-vector child, measured fit, allocation rollback, and oversized label rejection. GNU as --32 accepted the section; no product compilation or tests/gameplay run. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu leaf_button_scales_all_bitmap_states_and_restore_bounds_atomically -- --test-threads=1`. P0 11 Done, 5 Partial; labels integrated for the ordinary bitmap path, other layout families still outstanding. No P1/P2, CI, main or retail assets.


### P0 batch 84 — aligned button labels and alternate hit rectangles
The retail text draw paths at 0x4bb2a0/0x4bb460 interpret +0x144 as left, center, or right. The bitmap transaction now checks actual aligned raster bounds and keeps the anchor independently. The alternate binder's non-null current bitmap path (0x4b88dd) computes bitmap-based bounds, so verified labelled bitmap states are eligible without re-scaling the text-derived rectangle of text-only controls. Native regressions cover right-aligned rejection/success, center-aligned odd widths and alternate explicit mouse rectangles. Original mode and unknown layout fallbacks retained. P0 status unchanged (11 Done, 5 Partial); no local compilation or gameplay validation. Run `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu leaf_button_scales_all_bitmap_states_and_restore_bounds_atomically` later.


### P0 batch 85 — text-only control hit geometry
At 0x4b539f and 0x4b890e the ordinary getter and explicit binder use the normal-state label vector when no bitmap is present. Their original height accumulation and anchor-only calculations do not match independently positioned scaled raster bounds. Install a signature-guarded native thunk at these two branches only for explicit DPI >100: measure dirty supported labels, union signed half-open raster bounds using the same alignment as drawing, publish only after complete preflight, and leave the alternate binder's subsequent explicit MOUSERECT overrides intact. Unsupported wrapped/malformed layouts fall back to retail. Added native regression for measured gap-separated centered/right labels, invalid alignment, overflow and signed positions. GNU as --32 accepted the thunk without relocations; product compilation/tests/gameplay deferred. `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu text_button_bounds_use_aligned_raster_union -- --test-threads=1`. Hitboxes: Done for the identified native DPI-scaled control paths (bitmap/animation/text-only; unsupported controls retain original behavior); validation needed. P0 12 Done / 4 Partial, including semantic HUD, rear-view, custom menus and mission briefing. No P1/P2, CI, main or retail assets.


### P0 batch 86 — common menu and briefing coordinate transform
Locally decoded the owner-supplied InstallShield CAB's common zrdr.zbd and image directory (no assets committed). Verified MAINMENU and CAMPAIGN layouts use a 640x480 left-anchored logical region, original vertical centering, explicit local control positions, and narrow 768-high background strips at local y=-144. Apply a shared signed, symmetric position transform about the original vertical center when the scaled logical region fits. Integrate into the transactional bitmap-button anchor, owned static image (publish transformed position only after successful matching resize), and the existing decoded video/background-text/explicit primitive setters. Allow only the verified narrow backdrop-strip geometry to overhang vertically as in original modes; retail clipping remains responsible. Keep 100% and too-small-canvas behavior. Added actual native coordinate regression including negative backdrop y, fractional rounding and no-fit identity. Existing image/button thunk regressions still exercise rejection and rollback. GNU as --32 accepted changed assembly; no product compilation or gameplay. `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu custom_menu_coordinates_share_scaled_logical_canvas -- --test-threads=1`. Menu/briefing remain Partial until special progress/primitive geometry and actual shared layout integration are accounted for; 12 Done / 4 Partial. No P1/P2, CI, main or retail assets.


### P0 batch 87 — briefing transport progress control
Original CAMPAIGN configuration identifies TRANSPORT_PROGRESS as a normal and fill bitmap pair. Retail class 0x4cc910 uses binder 0x4b85c0, owned fill +0x150, normal alias +0x16c and fraction callback 0x4b86b0. Extend the existing DPI button transaction to precisely this class: matched independent normal/fill headers resize atomically and move via the shared logical canvas transform; after success refresh bounds and call the existing fraction method with the unchanged ratio so both fill/unfill clip rectangles use the new extents. Tests exercise synthetic exact class layout, allocation rollback, correct pixel replication, scaled position and normalized fill coverage. GNU as --32 checked the changed section; no product build or tests/gameplay. `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu briefing_progress_pair_resizes_and_recomputes_fraction -- --test-threads=1`. 12 Done / 4 Partial; remaining briefing dependencies include borrowed objective pictures and locator radius; no P1/P2, CI, main or game assets.


### P0 batch 88 — text-only custom control placement
At the verified successful shared binder epilogue 0x4b6fa1, transform all four lists of independently positioned text-only controls through the existing logical canvas layout, before the alternate binder calculates measured hit bounds. Preflight state uniqueness, supported raster alignment, dirty text measurement and target fit; publish all label positions together via retail setters. Any bitmap state, independent restore surface, unknown caller or alternate explicit MOUSERECT keeps its original layout; the existing bitmap and measured-hit paths remain separate. Native regression covers two state vectors, an oversized label rejecting all moves, right/center alignment, and mixed bitmap refusal. GNU as --32 accepted the thunk with no relocations. Product compilation and gameplay deferred. `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu text_only_menu_labels_share_canvas_and_commit_all_states -- --test-threads=1`. P0 remains 12 Done / 4 Partial (semantic HUD, Target Window, custom menus, briefing); actual special controls and owned/borrowed image layouts still need integration. No P1/P2, main, CI or retail assets.


### P0 batch 89 — SENSOR monitor, inset and objective anchor
The owner-installed common HUD configuration identifies the 134x118 bottom-left SENSOR image, 21x21 centered overlay at (60,58), 100x100 viewport at (10,8), and inclusive monitor crop (121,63,126,105). Hook 0x410465 after both owned image binds, before the primitive consumes the crop. Require the exact original ownership, geometry and config; use the existing group allocation transaction, preserve the monitor's bottom-left edge, move the overlay around its scaled center, publish the new root/viewport rectangles and full/half render projection coordinates through the existing edge wrapper, and pass a private scaled crop node to the original primitive binder. On allocation failure no coordinates are published. The later objective-tab bind at 0x410512 shifts by the committed monitor width delta (tab remains 15px from right edge); its existing retracting panel geometry is computed from the adjusted origin. Original objective panel dimensions and retail timing remain unchanged. Regression exercises refusal, group success, root/overlay, exact viewport and inclusive crop, original config immutability and tab anchor. GNU as --32 accepted with no relocations; no compile or gameplay. `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu sensor_hud_moves_monitor_overlay_viewport_crop_and_objective_together -- --test-threads=1`. The named lower-left window and objective transition are now integrated with DPI; verified retail map/view initialization and rebuild continue using shared provider. The manual identifies the lower-left Target Window, not an independent rear-view camera. Remaining semantic HUD concern is any independent objective screen/text geometry not covered by the original panel; custom menus/briefing remain partial. No P1/P2, CI, main or retail assets.


### P0 batch 90 — options music and sound sliders
Original OPTIONSPANEL config uses the same fill/unfill bitmap family as transport progress. Vtables 0x4cdbc8 and 0x4cdcd8 have the same binder, dynamic hit getter, position setter and fraction clip method; their distinct +0x80 initialization callbacks read the actual persisted sound/music levels. Extend the existing pair transaction to those exact subclasses, retaining the original normalized callback and pointer fraction behavior. Regression extends the actual transport thunk fixture to both options subclasses, ensuring resized art/bounds, saved volume callback after scaling, and correct normalized fill length. GNU as --32 accepted the section with no relocations. No product compilation or gameplay. `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu briefing_progress_pair_resizes_and_recomputes_fraction -- --test-threads=1`. Other check/cycle/list controls and briefing objective pictures remain separate. The previous batch's identified Target Window position/viewport/crop, init and rebuild and ordered provider scene lifecycle constitute implementation-complete for the documented inset (validation needed; no independent rear-view feature exists in the supplied manual). P0 13 Done / 3 Partial (HUD semantic anchoring, custom menus, mission briefing). No P1/P2, CI, main or retail assets.


### P0 batch 91 — briefing wrap and circular locator
The original CAMPAIGN definitions specify an objective-description WORDWRAP region (160x134), and LOCATOR objects are a distinct circular subclass with logical radius 30 decaying to 3. At 0x4ba1ad, scale the bounded local wrap extent consumed by verified text setter 0x40bec0; all other primitive methods and unsupported shapes remain unchanged. At the exact locator draw, restore-bounds and hit call sites, use the same rounded DPI radius, while retaining the logical radius and squared value for the unmodified animation state machine and clock. Draw temporarily substitutes and restores its radius; old-region restoration and hit test use the adjusted geometry, including strict edge exclusion and overflow checks. All sites preflighted before mutation. Native regression exercises scaled wrap and oversized fallback, matching draw/hit/restore rectangle, and unchanged min/max logical radius. GNU as --32 accepted with no relocations. No Rust build or gameplay. `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu briefing_wrap_and_locator_scale_raster_geometry_not_animation_state -- --test-threads=1`. P0 remains 13 Done / 3 Partial; borrowed mission objective image and custom control subclasses remain. No P1/P2, CI, main or retail assets.


### P0 batch 92 — Borrowed campaign objective picture
The original objective-picture class at 0x004cc898 now uses a guarded temporary packed image for the synchronous draw/fade routine (0x004038a0), with matching restore bounds at 0x00404977. Both hooks are signature checked; original shared headers and pixels remain untouched, including palette metadata. Scratch memory is bounded by output dimensions, allocated once, and the original draw/bounds path remains for unsupported formats, invalid geometry or allocation failure. Regression covers byte and word pixels, nearest-neighbor content, matching bounds, unchanged owner/header and out-of-bounds fallback. Assembly syntax checked; native Rust compile and gameplay remain deferred. Campaign picture path is implemented; in-game objective/briefing panel and specialized menu controls remain source-audit dependencies. P0 remains 13/16 implementation-complete, with semantic anchoring, custom menus and mission briefing partial (not due to validation).


### P0 batch 93 — OBJECTIVE panel and text geometry
The five verified original OBJECTIVE config calls (0x41054b, 0x4105a1, 0x4105d1, 0x41063b, 0x410698) use one exact full-group preflight and temporary scaled config nodes. Panel extent, title/body text offsets, inclusive primitive ends and the bottom-anchored notice now scale together only when the SENSOR width transaction succeeded and the combined panel fits. Retail calls still own panel animation state, timing, color, and clipping; shared configuration remains unmodified. Original tab keeps its 15-pixel overlap as documented in batch 89. Regression covers original/scaled dimensions and notice position, source immutability, and rejection of a modified child node. GNU as --32 accepted all entrypoints without relocations. Deferred: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu objective_layout_scales_panel_text_and_crop_only_with_committed_sensor -- --test-threads=1`. This closes the mapped independent objective layout gap; the original CAMPAIGN screen implementations (backgrounds, controls, progress, objective images, locator and word-wrap) are implementation-complete, with gameplay validation needed. Mission briefing Done for the original CAMPAIGN screens. HUD semantic anchoring remains Partial for any independently bound BRIEFING/HUD or tab-art path; custom menus remain Partial for specialized control classes. 14/16 Done (87.5%).


### P0 batch 94 — options checkbox DPI
The verified 0x4b7340 checkbox class (cached hit getter 0x4b70b0 and state method 0x4b70c0) uses the original 33x23 rollover bitmap and separately owned checked-text child. Extend the existing postbind group transaction to that exact rollover-only shape, preserving normal/checked aliases, saved setting callbacks and ownership. Use the common canvas anchor, measured raster offsets and a matching cached hit rectangle; publish the enlarged image, child and geometry together. Other checkbox formats, non-original cached regions or unsupported parents retain retail behavior. Regression covers allocation failure, matching hitbox and checked mark location, replicated pixels, unchanged alias state and exactly one original callback per invocation. GNU as --32 accepted the section, no relocations. Deferred: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu checkbox_rollover_checked_label_and_hitbox_commit_together -- --test-threads=1`. P0 stays 14/16 Done, 2 Partial (HUD anchoring and specialized menu classes); no P1/P2, CI, main or retail asset changes.


### P0 batch 95 — options text cycles
Verified cycle binder 0x4b82e0, state method 0x4b5740, 20-entry text list +0x168 and preview-image list +0x1b8. The original rollover-only text cycle family now transactionally resizes its owned rollover and repositions all existing choice labels after measured-fit/uniqueness preflight, with no change to the existing choice indices or callbacks. Its idle hit getter uses the committed rectangle only if it exactly matches the current rollover geometry. Image-preview cycles are explicitly excluded from this transaction; no guessed format or allocation. Regression exercises two choices, failure rollback, each scaled label position, unchanged choice count/callback, idle hit result and malformed rectangle fallback using the actual getter entry. GNU as --32 accepted both sections without relocations; product tests and gameplay deferred. `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu text_cycle_scales_every_option_and_idle_rollover_hitbox -- --test-threads=1`. P0 remains 14/16 implementation-complete; resolution preview, radio/list/edit controls and remaining HUD anchoring are separate source dependencies.


### P0 batch 96 — resolution preview image cycles
The verified cycle bitmap builder 0x4b8200 creates independent 0x4d3428 image children at +0x1b8; their original absolute screen positions can include negative offsets relative to the button. Extend the existing bounded compact image group to 21 headers (rollover plus at most 20 previews), with a contiguous compact layout distinct from the original fixed HUD layout. Preflight every choice's owned image and signed logical canvas placement, including mixed text/image states; publish all resized buffers and child positions only after successful full allocation. Preserve choice indices, visibility and existing callbacks; original/unfit/unsupported states remain unchanged. Regression uses six independent previews (including the compact-array boundary beyond five), tests rollback after five allocations, exact positions and independent pixels for all seven headers. GNU as --32 accepted both sections with no relocations. Deferred: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu resolution_cycle_previews_commit_all_owned_images_and_positions -- --test-threads=1`. P0 14/16 Done; remaining custom radio/list/edit controls and general HUD semantic anchoring still require source integration. No main, CI, P1/P2, bundled assets or gameplay validation.


### P0 batch 97 — Complete mapped semantic HUD anchoring
- The objective tab's independently owned bitmap and its moving primitive now share the scaled semantic anchor; resize is transactional, original coordinates survive failure, and the motion wrapper runs the original routine first and adjusts only the identified scaled primitive. The native installation is guarded by the original executable signature and existing canvas policy. Original modes remain unchanged.
- Added focused objective_tab_art_and_moving_primitive_keep_scaled_anchor regression (not executed). Assembly syntax checked separately; full compilation and gameplay remain deferred.
- P0 HUD semantic anchoring: **Done — validation needed** for mapped original HUD elements. Widescreen backgrounds, weapon panel, health/shield, ammunition, timer, reticle, Target Window, CPU HUD, bitmap text, mission briefing, hitboxes, Signal Lost, transparency, depth and occlusion remain Done — validation needed. Custom menus remain Partial (specialized radio/list/edit controls require review). P0 15/16 implemented (93.75%); validation is separate.
- Fish validation: cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu objective_tab_art_and_moving_primitive_keep_scaled_anchor; then exercise objective tab opening/closing at 100% and 200% with the existing hardware/software launch matrix.


### P0 batch 98 — Radio option groups
The owner common configuration confirms RADIO groups in difficulty, controls and channel selection. Their children use 0x4b8850 but bypass the top-level +0x80 initialization call replaced by the existing DPI transaction. At the verified 0x4b8c9c group call, replay the original two binder arguments, invoke the shared bitmap/label/cached-hit transaction on the child and reproduce the original child load before the parent writes selection metadata. Both patch sites are preflighted before publication. Selection and non-owning bitmap aliases are untouched; an unsupported geometry or failed allocation preserves that child's original state. Regression invokes the actual wrapper with original calling convention and verifies bind arguments, three owned states, rollback, scaled hit bounds, aliases and unpublished selection fields. Not compiled or run. Fish: cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu radio_child_binder_runs_owned_art_transaction_before_selection -- --test-threads=1. P0 15/16 Done; custom menus still Partial for command lists and editable fields.


### P0 batch 99 — Controls command lists
The owner COMMANDPANEL configuration contains a text-only command column and four independent key/mouse/joystick bitmap columns, all with seven rows, two above, spacing 15 and offsets (0,-25)/(0,18); bitmap offset (-7,-3). The verified allocator call 0x4b8f54 now runs guarded preparation before retail allocates and positions the list rows. Transform selected anchor and row geometry; the three original owned state headers, matching cached hit bounds and optional restore bounds commit only after full group allocation succeeds. Preserve row count/selection, fonts, allocation and callbacks. Unsupported geometry/ownership/unfit canvas retains original behavior. Added command_list_scales_owned_states_anchor_and_row_spacing_together with bitmap rollback, consistent scaled art/anchor/restore/hit rectangles, row offsets, text-only and malformed config cases. GNU as --32 syntax checked (no relocations); Rust compilation and gameplay deferred. Fish: cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu command_list_scales_owned_states_anchor_and_row_spacing_together -- --test-threads=1. P0 still 15/16; editable menu fields remain the main custom menu source dependency.


### P0 batch 100 — Command selector and editable name
The original controls command-set selector (0x4cd640) binds normal/rollover art before populating its choices at 0x40a8ca. Extend the existing postbind transaction to its verified initially empty, owned configuration with TEXTOFFSET 10,6; commit the base anchor and future label offsets together with resized art. The original NAME field (0x4d0290) already uses the common bitmap/label binder; extend successful commits to the verified original caret primitive (0x4d3500): at 200% or higher, choose the next visible symmetric width (zero-to-one half-width), retaining the measured text endpoint, character buffer, cursor index, focus and blink state. Unknown geometry stays unchanged. Added command_set_future_labels_and_name_caret_follow_committed_button_layout for failed allocation rollback, future choice origin, empty editable-label placement and caret state preservation. GNU as --32 checked section syntax; Rust compilation, regression execution and gameplay remain deferred.

**P0 implementation checkpoint: 16/16 (100% of mapped original P0 tasks), validation needed.** Custom menus are Done for identified original controls; unknown/modded control definitions retain their original behavior. This is not a claim of full Windows GDI emulation, arbitrary nonuniform depth import, or runtime validation. Target Window is the mapped original camera feature, not a newly invented separate rear-view view. Remaining provider limitations documented earlier remain explicit; new retail evidence can reopen a task.

| P0 task | Implementation | Validation |
|---|---|---|
| HUD semantic anchoring | Done | Needed |
| Widescreen backgrounds | Done | Needed |
| Weapon panel | Done | Needed |
| Health/shield | Done | Needed |
| Ammunition | Done | Needed |
| Timer | Done | Needed |
| Reticle | Done | Needed |
| Rear-view/Target Window | Done | Needed |
| CPU HUD | Done | Needed |
| Bitmap text | Done | Needed |
| Custom menus | Done | Needed |
| Mission briefing | Done | Needed |
| Hitboxes | Done | Needed |
| Signal Lost | Done | Needed |
| Transparency | Done | Needed |
| Depth and occlusion (safe supported subset) | Done | Needed |

Deferred Fish validation:
```fish
cd ~/Desktop/HW/reco-recomp
git switch work/native-x86
git pull --ff-only origin work/native-x86
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu -- --test-threads=1
env RECOIL_UI_SCALE=200 RECOIL_UI_TRACE=1 RECOIL_D3D2_DIAGNOSTIC=preserve RECOIL_SPRITE_OFFSET_FIX=1 fish runtime/tools/play_recoil.fish --frontend --hardware --fps 60 --render-resolution 1920x1080 --resolution 1920x1080
```
Repeat hardware/software at original modes and 100% DPI, and test menus, options, difficulty and control changes, editable name/caret, briefing, gameplay HUD, objective tab, Target Window, Signal Lost, transparency and depth. Benchmark uncapped after correctness checks. No P1/P2, main, CI, bundled assets or architecture change. Legitimately acquired installed game required.

### P2 batch 101 — Multimedia implementation audit
Branch `work/native-x86`, starting HEAD `472282a`. Audit only; no multimedia implementation, compilation or execution.

Existing functionality:
- DirectSound legacy PCM: primary/device/buffer COM thunks, duplicate/refcounts, 8-bit unsigned/16-bit signed mono/stereo buffers, wrapped Lock/Unlock partial commits, independent cursors, play/stop/loop/status/position, volume/pan/frequency, mixing, focus mute and host gain through SDL queue.
- WINMM: `timeGetTime`; `auxGet*` report no device; `mciSendCommandA` always reports `MCIERR_INVALID_DEVICE_ID` with optional trace; `mciGetErrorStringA` returns bounded messages.
- AVIFIL32: lifecycle no-ops; `AVIStreamOpenFromFileA` resolves case-insensitive root/`Video/` assets, clears output, returns `AVIERR_UNSUPPORTED` for existing clips or `AVIERR_FILEOPEN` for missing; release no-op; info/format/read fail unsupported; length returns `u32::MAX`.
- MSVFW32: `ICLocate` returns 0; `ICSendMessage`/`ICDecompress` return `ICERR_UNSUPPORTED`; `ICClose` returns 0.
- Native DPI image thunks only scale already-decoded packed frames; no decoder. Movie fallback deliberately drives retail null-controller route.

Missing functionality:
- No RIFF/AVI container parsing, stream objects, sample tables, frame extraction or decoded video output; no Cinepak/Indeo5 decoder or host codec integration; no movie playback/skip path. No actual MCI/CD-audio transport (`mciSendString`, `waveOut*`, `mmio*`, `DrawDib*`, `PlaySound` providers absent where not imported).
- No audio stream demux from AVI, MCI/CD playback, dialogue/music decoder, focus-aware movie audio or retail channel/ducking fixes.

Exact next task (batch 102): add a standalone bounded read-only RIFF/AVI container parser plus synthetic AVI fixture regressions (stream header, sample table, frame offsets/sizes, malformed/truncated rejection); do not change the verified compressed-AVI open fallback, add proprietary codecs, or bundle media. P2 audio/movie checklist remains open.

### P2 batch 102 — Bounded RIFF/AVI parsing foundation
Added standalone `runtime/src/avi.rs` (registered as `mod avi`) with no dependencies and no provider changes. Parses the `RIFF`/`AVI ` envelope, iterates bounded chunks (8-byte headers, declared payload plus odd-byte pad), and exposes `LIST` containers as typed child iterators. Rejects short headers, wrong signatures, undersized RIFF sizes, truncated headers/payloads/padding, invalid LIST payloads and arithmetic overflow. Synthetic regressions cover padded chunks, nested LIST children, signature rejection, truncation and overflow. No stream metadata, frame indexing, codecs, provider integration, compilation or test execution. Existing AVIFIL32 failure behavior unchanged.

Next: batch 103 bounded AVI stream metadata (`avih`/`strh`/`strf`) parsing over this iterator, fixtures only, still no codec/provider change.

### P2 batch 103 — AVI main header parsing
Extended `runtime/src/avi.rs` using the bounded chunk iterator to locate `LIST hdrl` and decode its unique 56-byte `avih`. `AviMainHeader` exposes frame duration, total frames, stream count, width, height, raw flags plus HASINDEX/MUSTUSEINDEX/ISINTERLEAVED/TRUSTCKTYPE helpers and checked duration calculation. Rejects missing/duplicate/malformed headers, zero duration/frames/streams/dimensions and width*height overflow. Synthetic fixtures cover traversal, fields/flags, missing/duplicate rejection, bad lengths, zero fields and multiplication overflow. No stream headers, sample indexing, codecs or provider changes; AVIFIL32 behavior unchanged. No compilation or tests run.

Next: batch 104 bounded stream header/layout parsing with synthetic fixtures.

### P2 batch 104 — AVI stream metadata parsing
Extended `runtime/src/avi.rs` with `parse_streams`: walks `LIST hdrl` → `LIST strl`, requires unique `strh`/`strf`, validates declared stream count, parses 64-byte `strh` (type, codec FourCC, scale/rate/start/length/sample size), and rejects invalid timing/overflow. `StreamFormat` distinguishes `Video(BitmapInfoHeader)` and `Audio(WaveFormat)` (plus raw `Other`), preserving full `strf` bytes and trailing codec-specific extras. Video validates biSize/dimensions/planes; audio validates WAVEFORMAT/WAVEFORMATEX base fields and cbSize bounds. Added synthetic video/audio/malformed fixtures. No indexing, decode, codecs or provider integration; AVIFIL32 unchanged. No compilation/tests run.

Next: batch 105 only after review, likely bounded stream-sample index parsing with fixtures.

### P2 batch 105 — AVI sample indexing
Extended `runtime/src/avi.rs` with absolute chunk payload offsets and `parse_samples`. Walks root `LIST movi`, recurses `LIST rec ` (depth bounded at 8), validates two-digit stream IDs against parsed streams and expected suffixes (`vids`: `dc`/`db`, `auds`: `wb`), and records `AviSample` payload offset, size, stream index, kind and chunk ID in file order. Sample count is bounded at 1,000,000; rejects missing/duplicate `movi`, malformed IDs/types, out-of-range streams, truncated chunks and arithmetic overflow. Synthetic fixtures cover interleaved video/audio, nested records, depth bounds and malformed cases. No `idx1`, decoding, codec, playback or provider changes. No compilation/tests run.

### P2 batch 106 — AVI legacy idx1 index support
Extended `runtime/src/avi.rs` with optional root-level `idx1` parsing and sample index resolution. `AviSample` now carries optional `index_flags` and video-only `is_keyframe()` using `AVIIF_KEYFRAME`. Each 16-byte `idx1` entry is validated for ID, flags, offset and size; offsets resolve across `movi`-payload-relative, first-child-relative and absolute file conventions, rejecting malformed lengths, duplicate/missing/mismatched entries, invalid or ambiguous offsets, over-limit indexes and arithmetic overflow. Sequential sample indexing remains unchanged when `idx1` is absent. Added synthetic fixtures for valid indexes/keyframes, offset conventions, absent indexes and malformed/ambiguous entries. No OpenDML indexes, codecs, playback or AVIFIL32 provider changes; no compilation or tests run.

### P2 batch 107 — AVI stream handles and lifecycle
Added owned AVI state to `CrtState` and connected `AVIFile` startup providers to the completed parser. `OwnedAviFile::parse` validates `avih`/`strh`/`strf`/`movi`/`idx1`, owns full file bytes, samples and stream format bytes; `select_stream` selects the first stream for null type or zero-based stream index within a type (including multi-stream files). `AviState` allocates bounded synthetic handles (`0x7500_0000`, max 1024) with reference counts, checked overflow, idempotent/safe release for unknown handles and cleanup at zero. `AVIStreamOpenFromFileA` preserves `resolve_avi_asset` case-insensitive root/`Video/` resolution, clears output, returns `AVIERR_BADPARAM`/`AVIERR_FILEOPEN`/`AVIERR_BADFORMAT`/`AVIERR_MEMORY` as appropriate, and rolls back allocation on failed output write. `AVIStreamRelease` decrements the checked handle and returns remaining references (0 for invalid/exhausted handles). Added synthetic lifecycle tests for open/select/refcount/release, case-insensitive paths and malformed/missing/null-output/invalid-handle rejection. Metadata/read APIs remain unsupported, no codec/playback changes, no compilation or test execution.

### P2 batch 108 — AVIStreamInfoA provider
Implemented `AVIStreamInfoA` over `AviState` and parsed stream metadata. Added 32-bit `AVISTREAMINFOA` layout (140 bytes; `RECT` at offsets 52..68) serialization from `OwnedAviStream`: stream type/handler FourCCs, flags, scale, rate, start, length, sample size and video frame rectangle from parsed video dimensions; remaining fields zero. The provider validates handle (`AVIERR_BADHANDLE`), non-null output (`AVIERR_BADPARAM`) and signed `lSize` (`AVIERR_BADSIZE`), builds the full record before one checked guest write, accepts larger buffers without touching trailing bytes and returns `S_OK`/appropriate `AVIERR_*` HRESULT. Added synthetic video/audio metadata and invalid-handle/null-pointer/short-size/no-partial-write tests. `AVIStreamLength`, format reading, sample reading, codecs and playback remain unchanged/unsupported; no compilation or test execution.

### P2 batch 109 — AVIStreamLength and AVIStreamReadFormat providers
Implemented shared AVIFIL32 `AVIStreamLength` and `AVIStreamReadFormat` over `AviState` and preserved raw stream metadata. `AviStreamHandle` now exposes signed-length sample counts, raw `strf` bytes including codec extras, and declared sample-range checks. `AVIStreamLength` returns the header length as a signed 32-bit `LONG` bit pattern and 0 for invalid/released handles. `AVIStreamReadFormat` validates handle (`AVIERR_BADHANDLE`), signed sample position within `[start, start+length)` (`AVIERR_BADPARAM`) and non-null size pointer (`AVIERR_BADPARAM`); null-format or non-positive-size queries write required length (`S_OK`); short buffers copy the fitting prefix, update required length and return `AVIERR_BUFFERTOOSMALL`; sufficient buffers copy only format bytes and return required length. Added synthetic tests for video/audio formats with codec extras, >32-bit signed length, size queries, insufficient buffers, invalid handle/position/size pointer, released handles and bounded guest writes. `AVIStreamRead`, codecs and playback remain unsupported; no compilation or test execution.

### P2 batch 110 — AVIStreamRead provider
Implemented shared AVIFIL32 `AVIStreamRead` over `AviState` and indexed sample chunks. Variable-sized streams (`dwSampleSize == 0`) return one raw compressed sample chunk per call; fixed-size streams concatenate indexed chunk payloads and read sample-aligned byte ranges across chunk boundaries. Supports null-buffer size queries, `AVISTREAMREAD_CONVENIENT` (`-1`), explicit/zero counts, end-of-stream clamping, signed-position/count/buffer-size validation, and clears supplied count outputs for valid handles. Returns `AVIERR_BADHANDLE`, `AVIERR_NODATA`, `AVIERR_BADPARAM`, `AVIERR_BADSIZE`, `AVIERR_BUFFERTOOSMALL` or `S_OK`; variable short buffers write nothing, fixed short buffers copy only available bytes and report floor sample counts. Added synthetic multi-chunk video/audio fixture tests for reads, queries, convenient reads, boundary/end cases, short buffers, invalid pointers/positions/args and released handles. `AVIStreamRead` returns original compressed bytes without decoding; codecs, presentation and playback remain unimplemented; no compilation or test execution.

### P2 batch 111 — Retail movie codec audit
Audit only on `work/native-x86` at `662e4f7`; no source, dependency, codec or provider changes, build, tests or playback.

Locally installed retail AVI inventory:
- `intro_01`, `m01_01`..`m06_01`, `outro_01`: video `IV50` (Indeo 5), 320x240, 30 fps, 24-bit, `strf` 40 bytes, variable samples (`dwSampleSize=0`); audio PCM mono 16-bit 22050 Hz (`wFormatTag=1`, block align/sample size 2 bytes), sparse interleaved audio chunks.
- `zipperlogo`: video `cvid` (Cinepak), 320x240, 30 fps, 24-bit, variable samples, 101 frames (72 keyframes); audio PCM stereo 16-bit 44100 Hz (sample size 4 bytes), 4 chunks.
- `pumpa`/`pumpb`: video-only `cvid`, 90x43, 6 fps, 24-bit, variable samples, 6 frames each.

Current MSVFW32 providers remain fail-closed: `ICLocate` 0, `ICSendMessage`/`ICDecompress` `ICERR_UNSUPPORTED` (-1), `ICClose` 0; no codec/HIC state. Retail `Recoil.exe` imports only those four MSVFW32 APIs. Exact recovered movie sequence in the AVI player (`0x463ef0`/`0x464040`/`0x464432`, IAT thunks `0x4c639c/a2/ae/d2`):
1. `ICLocate(fccType='vidc', fccHandler=stream fccHandler 'IV50', lpbiIn=stream video strf, lpbiOut=constructed output BITMAPINFOHEADER, wFlags=ICMODE_DECOMPRESS(2))`; output format uses display bit depth (24bpp -> BI_RGB, else BI_BITFIELDS) and computed `biSizeImage`.
2. `ICSendMessage(hic, 0x400c/ICM_DECOMPRESS_BEGIN, lpbiIn, lpbiOut)`.
3. Per frame `ICDecompress(hic, 0, lpbiIn, compressedSample, lpbiOut, outputBits)`.
4. Close sends `ICSendMessage(hic, 0x400e/ICM_DECOMPRESS_END, 0, 0)` then `ICClose(hic)`.

Locally supplied user files: `/home/jaspreets/Development/recoil-recomp/game/Ir50_32.dll` (PE32, 739328 bytes, base `0x10000000`, exports `DriverProc` and `DllMain`; sha256 `56760e0e...`) and `MSVFW32.DLL` (PE32, 129536 bytes, old Microsoft VFW runtime exporting `ICLocate`/`ICSendMessage`/`ICDecompress`/`ICClose`; sha256 `4cbdbf18...`). Both are i386 PE32 with normal import/export tables and no obvious W+X section flags, but cannot be used as drop-ins: existing native bind maps only explicitly supplied paths, does not auto-load arbitrary side DLLs via `LoadLibraryA`, and unresolved imports become traps. Static comparison found many unprovided imports in `Ir50_32.dll` (42/161 names absent from runtime provider source, including file mapping/semaphore/GetSystemInfo/Locale/Registry/User32 dialog APIs) and `MSVFW32.DLL` (121/232 absent, including 16-bit thunk helpers, private-profile APIs, GDI/USER32/DCIMAN32/COMCTL32/SHELL32/MPR/WINMM driver APIs). Supplying MSVFW32 would also run its own registry/config codec discovery, which is not wired. No proprietary codec or media is bundled; users must supply licensed files.

Smallest actionable batch 112 task: implement the runtime-side MSVFW32->native codec driver bridge without a decoder: explicitly register an opt-in user-supplied codec PE (look up its direct `DriverProc` export), add bounded HIC state and `ICLocate` validation for `vidc`/`IV50` + `ICMODE_DECOMPRESS`, marshal `ICSendMessage` (`ICM_DECOMPRESS_BEGIN`/`END`) and `ICDecompress` into `DriverProc` calls through the existing guest-call boundary, and test with a synthetic codec fixture while failing closed when no supplied codec exists. Defer filling `Ir50_32.dll` import/dependency gaps, real movie playback, and audio playback; no bundled binaries/assets.

### P2 batch 112 — MSVFW32 codec registration and HIC lifecycle foundation
Implemented on `work/native-x86` at `68e4479`; no compilation, tests, gameplay, codec execution, DLL-import work, side-DLL loading, or decoding performed.

Added `runtime/src/vfw.rs` (`mod vfw`) with a bounded codec registry (64 entries, keyed by `(streamType, handler FourCC)`), explicit `register_codec` requiring a nonzero module base, direct `DriverProc` address and executable-mapping predicate, bounded synthetic HIC allocation (`0x7600_0000`, max 1024, step 4), lookup/release, and `Located`/`DecompressInitialized`/`Decompressing` lifecycle transitions (`begin_decompress`, `end_decompress`, `begin_frame`, `end_frame`, `ready_to_decompress`) without invoking any driver.

`CrtState` now holds `msvfw: VfwState`. MSVFW32 providers use it: `ICLocate` validates `vidc` + `ICMODE_DECOMPRESS`, registered handler, non-null/readable 40-byte `BITMAPINFOHEADER` input/output (size >=40, width>0, height!=0, planes==1, bit count 1/4/8/16/24/32), then allocates a HIC or returns 0; `ICSendMessage` tracks `ICM_DECOMPRESS_BEGIN` (`0x400c`) / `ICM_DECOMPRESS_END` (`0x400e`) with format-pointer checks and returns bounded `ICERR_*` errors (unknown messages unsupported); `ICDecompress` validates handle/state/formats/flags/data pointers and remains fail-closed `ICERR_UNSUPPORTED` (no `DriverProc`, no frame decode); `ICClose` releases known HIC and returns 0 idempotently. Without a compatible registered codec `ICLocate` returns 0 and no HIC can be allocated.

Explicit opt-in registration wiring added: `NativeDispatch::register_msvfw_codec_export` resolves an already-mapped module's direct `DriverProc` export and validates it with `LiveMemory::is_executable`; `native_bind_live` reads optional `RECOIL_MSVFW_CODEC=module.dll:vidc:IV50` (4-char FourCC fields), requires the module already supplied in the native paths, and registers its direct `DriverProc`. No path discovery or side-DLL loading was added.

Synthetic tests added (not run): `vfw::tests` covers registration/driver validation/duplicate/registry-full bounds, locate mode/stream/handler/format rejection, bounded HIC capacity, full lifecycle transitions, invalid handles and release; dispatch tests cover fail-closed no-codec behavior, malformed headers/wrong flags/streams/handlers, synthetic codec registration, HIC begin/end/decompress/close lifecycle and invalid-input error paths.

Deferred: actual `DriverProc` guest-call marshalling, filling `Ir50_32.dll`/`MSVFW32.DLL` import gaps, codec discovery/registry, movie/audio playback, and validation.


### P2 batch 113 — finish DeepSeek's native bridge
Add five-argument stdcall, route the structured VFW call through the active native bridge, reserve HIC across reentrant callbacks and commit begin/end only after actual zero return. Preserve raw signed driver errors and return unsupported from the synchronous/non-callback adapter. Registration alone is not open authorization: zero driver ID cannot execute. Validate readable bitmap headers on BEGIN and return bad parameter instead of guest I/O trap on unreadable headers. Close cannot remove a reserved handle. Synthetic x86 regression exercises repeated RET 20, negative result, reservation and successful END; not run. No interpreter CPU exists in this branch's current runtime/src tree; shared provider remains structured and fail-closed at non-callback boundary. Driver module attach, DRV_OPEN/close and frame dispatch still pending. P2 progress remains conservatively 48% until the real lifecycle is integrated. P0 unchanged, P1 not started. Deferred: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu vfw -- --test-threads=1`. No retail media or codecs distributed.


### P2 batch 114 — guarded codec open/query/close
Native ICLocate now reserves one HIC per explicitly registered module, requiring successful DLL_PROCESS_ATTACH, then marshals the documented 36-byte PE32 ICOPEN through DRV_LOAD, ENABLE, OPEN and ICM_DECOMPRESS_QUERY. Return the HIC only after successful query; rollback closes/disables/frees, or quarantines the live ID if rollback CLOSE fails. Native ICClose reserves the instance, ends active decompression before CLOSE and releases global driver state only after successful CLOSE; nested calls cannot close/open a reserved instance. Native image opt-in now rejects unresolved import traps in codec and supplied dependency closure before any process attach (default non-codec path unchanged). Added synthetic open/query/rejection/close tests; not compiled/run. Limitations: one concurrent HIC/module, explicit codec only, dynamic dependency/forwarder availability and real Ir50 imports remain unverified, decompression frame dispatch still pending. Non-callback adapter returns zero for locate and unsupported for live calls. `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu vfw -- --test-threads=1`. P2 registration/dispatch/lifecycle implemented for guarded subset, AVI/movie playback still Partial; no proprietary binaries.


### P2 batch 115 — frame dispatch
Shared ICDecompress now produces a structured frame request only for a successfully opened and begun instance with validated format headers and known compressed byte size. Native validates input/read and output/write spans without copying, rejects overlaps, reserves the HIC, marshals the 24-byte PE32 ICDECOMPRESS (flags, input header/data, output header/data, ckid=0) through ICM_DECOMPRESS/DriverProc, frees scratch and restores the ready state on all ordinary returns. Correct legacy signed ICERR_BADHANDLE=-8, BADPARAM=-6 and map internal not-ready to ICERR_ERROR=-100. Output supports bounded RGB/bitfields, 16/24/32-bit DIB row alignment; zero/ambiguous compressed size remains fail-closed. Added synthetic frame marshalling, bad spans, reservation and format-size tests; not compiled/run. Real codec dependency gaps and stream-size propagation are still blockers. P2 native call/driver lifecycle/frame marshalling Done for documented bounded subset; actual movie playback Partial, CD audio/MCI Pending. Deferred `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu vfw -- --test-threads=1`.


### P2 batch 116 — retail frame ABI and sample byte count
Rechecked supplied Recoil.exe: 0x4643dd reads one variable video sample to the movie buffer with both count outputs NULL; 0x464432 calls ICDecompress and 0x464437 explicitly adds ESP,24. Unlike DriverProc, the exported ICDecompress provider must be cdecl. Corrected convention. AVIStreamRead now records a one-use exact compressed byte count for a successful video read, keyed to buffer and handler; invalidated on next non-null read, consumed once on decode. The native request prefers this count over static strf biSizeImage, temporarily updates the writable input header field and restores it on return (including failures). No compressed bytes retained or copied. Regression covers ABI, one-shot/mismatch/clear, size derivation and synthetic driver reading the temporarily published buffer length with restoration. Existing movie player also directly creates/streams its own PCM DirectSound buffers (0x4641a0/0x464540) and consumes decoded DIBs, so avoid a separate playback architecture. No build/test/gameplay execution. Real codec import gaps, movie null-controller routing and CD-audio transport remain outstanding. `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu vfw -- --test-threads=1`.


### P2 batch 117 — retail no-codec fallback and opt-in launcher
Retail 0x464099/0x4640e5 ignores ICLocate/BEGIN failures and still sets the movie active flag at 0x464191. Native now guards the exact original video AVI-open call (0x463f15 return address, original code bytes and image base), releasing an opened stream and clearing the output on an unavailable registered/attached codec. Generic AVIFIL32 consumers still receive compressed streams. Add optional Fish `--codec FILE FOURCC` to pass one explicitly supplied local codec into existing mapped module list and registration, preserving executable mode and existing persisted install config. No auto-download or ownership bypass. Synthetic exact call signature and availability tests added; Fish syntax/runtime validation deferred (fish absent in cloud). Query failure after successful open remains a distinct retail path limitation; do not claim playback/skip validation. Validation: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu vfw -- --test-threads=1`; `fish -n runtime/tools/play_recoil.fish`; `fish runtime/tools/play_recoil.fish --frontend --hardware --codec /path/to/owned/Ir50_32.dll IV50` only once dependency imports are implemented. Default without codec should retain retail fallback.


### P2 batch 118 — codec dependency and optional CD fallback
Implement GetSystemInfo, one of the recorded missing Indeo imports, as the exact 36-byte Win32 guest SYSTEM_INFO (x86 architecture, one cooperative CPU, 4 KiB pages and 64 KiB granularity matching existing allocator), through shared dispatch and native approval. Regression tests layout and adjacent sentinel. Retail MCI path observed at 0x4a2133 sends OPEN with device zero and type flag 0x2000; distinguish unavailable device (MCIERR_DEVICE_NOT_INSTALLED) from commands on invalid device IDs, with regression. No audio source or CD transport is fabricated. Remaining codec dependencies require exact supplied codec binaries/import audit and compatible providers; absent local CD track source/TOC means actual CD playback remains blocked, not Done. No compiler, regression or gameplay execution. Validation: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu codec_get_system_info_returns_exact_win32_layout -- --test-threads=1` and `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu winmm_optional_audio_devices_fail_without_trapping_guest_startup -- --test-threads=1`.


### P2 batch 119 — repair movie PCM buffer sizing
Read only metadata from the supplied Video archive: all IV50 video streams declare suggested size 230400, mono PCM streams 44108, zipperlogo stereo PCM 176416, pump animations 11696. Retail 0x464073 reads AVIStreamInfoA +40 to select compressed buffer capacity; 0x464261 reads the same field for audio half-buffer allocation before filling the DirectSound ring. Prior provider zeroed that field, so PCM capacity became zero even with a working codec. Preserve strh priority/language, initial frames, suggested size and quality at their exact shifted AVISTREAMINFOA offsets. Bound suggested size to 64 MiB; synthetic shared-provider fixtures now assert nonzero video/audio buffer values and metadata. No media bytes published, no compilation or tests run. `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu avi_stream_info_reports_video_and_audio_metadata -- --test-threads=1`.

Current P2 implementation table (12 tracked work packages, validation separately deferred):
| Work package | Implementation | Remaining |
|---|---|---|
| DirectSound PCM core | Done | Runtime validation |
| AVI container/index | Done | Runtime validation |
| AVI stream metadata and raw sample reads | Done | Runtime validation |
| Explicit VFW registration | Done | Runtime validation; one opt-in codec |
| Native DriverProc bridge | Done | Runtime validation; no standalone interpreter in this branch |
| VFW open/query/close | Done | Runtime validation; one live HIC/module, explicit attached codec |
| VFW begin/end/frame | Done | Runtime validation; bounded supported formats |
| Codec import dependency resolution | Partial | Actual Ir50_32.dll/ICCVID imports and unsupported APIs; DLLs absent in current supplied project archives |
| Movie presentation and PCM streaming | Partial | Retail DIB/DirectSound paths now supplied correct metadata; real codec needed; failed ICLocate/BEGIN after stream open remains a separate retail error path |
| Movie synchronization/skip | Partial | Real playback trace and focused consumer evidence |
| MCI/CD audio | Partial | Correct unavailable-device fallback implemented; no available owned CD track source/TOC or real transport |
| Other retail P2 changelog bugs | Pending | Comparative routine evidence for pickup/script/palette/difficulty and timing fixes |

P2 7/12 implementation-complete (58.3% by this explicit checklist, previously informal 48%); P0 100%, P1 untouched 0%. No validation counted as Partial. No CI/main/Codex or replacement assets. Preserve existing media/ownership policy.


### P2 batch 120 — AVI index candidate validation
Observed in the user-supplied Video archive: all 11 AVI files use movi-relative idx1 chunk headers, but intro_01, m01_01 and m04_01 each have a spurious alternate header-address collision. Reject alternate candidates whose chunk ID or declared length does not match before ambiguity checking; retain genuine ambiguity, duplicate and mismatch rejection. Regression covers the false-collision case alongside existing malformed-index tests. AVI container/index implementation Done; other P2 statuses unchanged (7/12 implementation-complete, validation deferred). No original media committed. Validate locally with `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu avi_idx1`.


### P2 batch 121 — failed codec rollback isolation
A failed QUERY with an unsuccessful DRV_CLOSE retains its driver ID, but previously looked like an ordinary Located HIC. Introduce explicit Quarantined state, reject guest begin/frame/close and release, keep module admission blocked until process teardown. Native failed-open rollback uses this state; successful opens and successful rollback keep existing behavior. Add state and native synthetic DriverProc regression tests. No compiler or gameplay run. P2 table unchanged: VFW lifecycle Done for bounded subset, actual codec dependency/playback Partial. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu vfw -- --test-threads=1`.


### P2 batch 122 — repeat-frame movie interoperability
Metadata audit of supplied AVI files found 32 legitimate zero-byte video samples (3 at the end of mission 1 briefing, 29 immediately after the first title-logo image). Retail 0x4643dd reads one sample with no count outputs, then 0x464432 decodes into the same persistent DIB and treats nonzero return as error. Preserve a one-shot known-zero read distinctly from an unknown compressed length. Native accepts repeat only for an initialized, idle HIC with a previous successful decode to the same output pointer and size; retain pixels, do not invoke DriverProc or modify input; reject missing previous frame, changed output, unknown zero length. Invalidate previous decode record on new decode, failure and begin/end. Added synthetic zero-byte AVI read/count/sentinel, sizing, first/repeated/changed-buffer native regressions. No movie bytes published; no compilation/tests/gameplay run. P2 table remains 7/12, movie presentation/PCM still Partial until codec imports and consumer behavior are supported. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu avi_empty_video_sample` and `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu vfw -- --test-threads=1`.


### P2 batch 123 — local mixed-mode CD audio
Retail MCI OPEN/STATUS/SET/PLAY/STOP/SEEK/CLOSE and MM_MCINOTIFY consumer verified in uploaded Recoil.exe (0x4a2133–0x4a278a). Implement opt-in RECOIL_CD_AUDIO_DIR with four local RIFF PCM tracks named track2.wav–track5.wav, exact 44.1 kHz stereo CD sectors, original five-track numbering including non-playable data track, original data length from supplied disc metadata (override RECOIL_CD_DATA_FRAMES if different), MSF/TMSF, range playback, AUX volume, bounded file reads into existing SDL/DirectSound mixer, completion notification after queued playback and abort/failure handling. No codec or track data committed. Synthetic WAV regression exercises OPEN, format/status, numbered boundaries, stereo resampling output, completion and cancellation. Only retail-observed command subset supported (no generic CD drive, synchronous PLAY or physical disc access); queued audio can have up to roughly two chunks of stop latency. Validation deferred: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu cd_audio_preserves_track_numbers_and_sector_lengths`; `env RECOIL_CD_AUDIO_DIR=/path/to/owned/tracks RECOIL_MCI_TRACE=1 fish runtime/tools/play_recoil.fish --frontend --hardware --audio`. P2 status: MCI/CD audio Done for observed retail transport; 8/12 implementation-complete (66.7%), P0 100%, P1 untouched 0%. Remaining: codec dependencies Partial, movie presentation/PCM Partial, synchronization/skip Partial, other retail P2 Pending. Original supplied PE32 Indeo import audit now confirms outstanding KERNEL32/USER32/ADVAPI32/OLE32/WINMM APIs; retain fail-closed codec admission until resolved. No tests executed.


### P2 batch 124 — verified Indeo leaf dependencies
Audited original user-supplied PE32 Ir50_32.dll SHA256 56760e0ea8c8709f4a0c34bee7289a87188aedd8bddfd05f8f62bee2f3f91238 using PE import metadata. Implement shared/natively approved DefDriverProc, LocalHandle (native movable block lookup), FreeResource (image lifetime), FlushFileBuffers, CoTaskMemAlloc/Free (owned guest allocations), CoFreeUnusedLibraries (no loaded COM server), StringFromGUID2 (exact UTF-16), IsRectEmpty, MapWindowPoints (existing non-mirrored window coordinates), and LoadStringW (bounded PE resource copy/pointer). Tests exercise GUID buffer bounds/format, point translation, rect, task memory, driver defaults and resource lifetime. Source-only static review; no tests compiled/executed. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu codec_leaf_providers_use_guest_memory_and_coordinates`. Remaining actual codec imports include mapping/semaphore objects, registry CRUD, locale/profile functions, unwind/termination, dialog/control helpers and formatting. Codec remains fail-closed until complete; do not enable an uninitialized driver.

| P2 work package | Implementation |
|---|---|
| DirectSound PCM core | Done |
| AVI container/index | Done |
| AVI stream metadata and raw sample reads | Done |
| Explicit VFW registration | Done |
| Native DriverProc bridge | Done |
| VFW open/query/close | Done |
| VFW begin/end/frame | Done |
| Codec import dependency resolution | Partial |
| Movie presentation and PCM streaming | Partial |
| Movie synchronization/skip | Partial |
| MCI/CD audio | Done (retail command subset) |
| Other retail P2 changelog bugs | Pending |

P2 8/12 (66.7%); P0 100%; P1 untouched 0%. Validation separately deferred. No proprietary assets, codec binaries or audio committed.


### P2 batch 125 — Indeo registry dependency closure
The supplied original PE32 imports seven additional ADVAPI32 entry points. Register the native legacy RegOpenKeyA/RegCreateKeyA aliases, RegSetValueA/RegQueryValueA unnamed strings, RegDeleteValueA, nonrecursive RegDeleteKeyA, and RegEnumKeyExA with the existing process-local registry. Preserve existing native provider addresses and case-insensitive path semantics; do not read/write the host registry. Reject insufficient buffers and stale deleted handles, maintain exact byte counts for legacy strings and key enumeration. Enumerated names remain case-normalized, no persistent registry/class/timestamp/security model; unsupported features are not claimed. Synthetic native fixture covers creation/open, size negotiation, enumeration exhaustion, child deletion constraints, default-value deletion and invalidated handles. No compilation/tests/gameplay. Validation: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu native_codec_registry_legacy_default_values_and_delete -- --test-threads=1`. P2 8/12 Done (66.7%), codec dependencies/movie presentation/movie synchronization Partial, other retail P2 Pending; MCI done for scoped retail subset. P0 100%, P1 untouched 0%. Remaining dependency work starts with Indeo's verified named pagefile mapping and semaphore usage, then locale, profile, unwind and controls. Previous full status table unchanged.


### P2 batch 126 — Indeo named synchronization and mapping
The supplied Ir50_32.dll calls OpenFileMappingA(FILE_MAP_WRITE) then CreateFileMappingA(INVALID_HANDLE_VALUE, NULL, PAGE_READWRITE, 0, size, name) and a zero-offset writable whole view at preferred VA 0x10040ad2/0x10040aec/0x10040b08; CreateSemaphoreA(NULL,1,1,name) at 0x10040ccb and ReleaseSemaphore(handle,1,NULL) at 0x10040d53. Implement guest-process-local named objects, coherent zeroed backing, independent handle/view references and cleanup after last reference; bounded allocation, exact whole-offset views only. Integrate counted semaphore readiness/consumption into existing native cooperative wait scheduler (including wait-all atomicity and alias rejection), named reuse, release overflow and CloseHandle. No host IPC, file-backed/partial/readonly mappings or cross-process objects; unsupported cases fail. Native regression exercises admission, sharing, lifetime, invalid access, semaphore aliases, exhaustion, overflow, wait-all and close. No compilation or gameplay. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu native_codec_mapping_and_semaphore_lifetime -- --test-threads=1`. P2 still 8/12 Done (66.7%); dependencies Partial, presentation/PCM Partial, synchronization/skip Partial, other retail P2 Pending. P0 100%, P1 untouched 0%. Next: remaining locale/profile/runtime APIs and dialog/control compatibility. Do not enable codec until dependency closure.


### P2 batch 127 — CRT locale and Win32 controls
Original codec CRT probes GetLocaleInfoA/W with LCID 0 and ILANGUAGE (0x100798c0/0x100799f0); its callers request fixed US-English date/day/month/currency/decimal/grouping fields and codepages. Implement bounded ANSI/UTF-16 locale output and number-return capacity using the existing guest CP1252/OEM437 profile; other locales/types fail. Implement TerminateProcess only for current guest pseudo-handle using existing guest-exit boundary (never host process), wvsprintfA using existing formatter with actual va_list pointer, MoveWindow geometry/paint, signed/unsigned dialog integers, radio/check state and BM_GETCHECK/BM_SETCHECK integration with existing windows. Clear check state on destruction. Focused regression covers locale length queries and sentinel, UTF16/ANSI/numeric results, integer conversion and overflow, radio/check state, and va_list formatting. Dialog resource creation/modal callback lifecycle is still separate; no claim of GUI completeness. Existing formatter supports bounded ASCII subset. Validation deferred: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu codec_locale_and_dialog_controls_use_guest_state`. P2 8/12 Done (66.7%); P0 100%, P1 untouched 0%; same full table as 124. Remaining verified imports: WritePrivateProfileStringA, GetShortPathNameA, RtlUnwind, WinHelpA, CreateDialogParamA, DialogBoxParamA, EndDialog. No build/test execution or bundled data.


### P2 batch 128 — codec profile and short-path registration helpers
Original codec installation/removal routines at preferred 0x1004b7c5/0x1004bdc6 call WritePrivateProfileStringA for [drivers32] VIDC.IV50 in system.ini. Provide isolated bounded ASCII INI edits and atomic writes only under runtime-owned Windows/system.ini, preserving unrelated keys/sections; refuse escape, symlink file, unsupported paths and bad fields. Never change host Windows config or user game files. GetShortPathNameA returns an existing guest path unchanged for the virtual long-name-only volume (no fabricated DOS aliases), size query and insufficient buffer handled. WinHelpA explicitly reports unavailable viewer (no host launch). Add synthetic profile preservation/delete/invalid-input regression. No compilation/tests/gameplay. Validation: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu codec_system_profile_preserves_unrelated_keys_and_sections`. Actual remaining Indeo import blockers: RtlUnwind (native SEH unwinding is currently explicitly unsupported), CreateDialogParamA, DialogBoxParamA, EndDialog (no dialog-template/modal lifecycle). WinHelp unavailable by design. P2 8/12 Done (66.7%); P0 100%, P1 untouched 0%; codec dependencies/movie presentation/movie synchronization Partial, other retail P2 Pending. Keep codec admission closed rather than falsely initializing driver. Validation separately deferred.


### P2 batch 129 — fail-closed native codec lifecycle recovery
Handle native DriverProc boundary errors during load/enable/open/query/end/close/disable/free without issuing further teardown into a potentially corrupted module. Permanently quarantine the affected module for the guest process, preserve unknown live HICs and reject new/reentrant decompression admission. Normal signed driver rejection retains the existing rollback path. Add synthetic state regression `module_quarantine_rejects_existing_and_future_locate_requests`. Validate later: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu module_quarantine_rejects_existing_and_future_locate_requests` and existing `vfw_open_query_close_requires_attached_module_and_rolls_back`. No compilation/tests/gameplay. P2 8/12 Done (66.7%); dependencies, presentation/PCM and synchronization/skip Partial; other retail fixes Pending. P0 100%, P1 unchanged (0%). Codec admission still requires verified unwind and dialog callback lifecycle; no assets or codec binaries committed.


### P2 batch 130 — native decode fault recovery
Extend batch 129 quarantine to actual begin/end/frame callback boundary failures, after releasing call reservations, restoring temporary biSizeImage and invalidating failed decoded output. Signed codec return errors remain distinct from boundary failures; ordinary allocation failures do not quarantine the module. Existing initialized HIC cannot start another frame, repeat, end or close after quarantine. Added synthetic initialized-HIC regression `module_quarantine_blocks_existing_initialized_decoder`. Validate later with `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu module_quarantine` and `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu vfw_frame_marshalling_checks_output_and_restores_state`. Codec remains closed pending unwind/dialog lifecycle. P2 8/12 Done (66.7%), three Partial, one Pending; P0 100%, P1 unchanged 0%. No assets, tests not executed.


### P2 batch 131 — verified targeted x86 RtlUnwind
Original supplied Indeo PE32 calls its RtlUnwind thunk at preferred VA 0x10073507 and 0x10073803, passing TargetIp equal to each stdcall continuation (0x1007350c/0x10073808). Register RtlUnwind with the shared provider registry and route native calls through captured-register thunk. Implement bounded active-TEB chain validation, targeted non-exit unwind, live supplied/synthetic exception record with EXCEPTION_UNWINDING, cdecl guest registration handler calls, ContinueSearch disposition, verified per-frame unlink and retained target frame. Return caller-specified EAX while preserving the continuation stack/registers. Reject noncontinuation targets, missing/invalid frames, nested search, collided unwind, modified context and exit unwind; interpreter explicitly rejects unsupported SEH rather than returns success. This is the direct targeted subset, not full Win32 SEH or unwind from a handler executing inside the existing search bridge. Synthetic regression checks real guest handler calls with unwind flag, two unlinks, target preservation, invalid targets and state restoration. Validation deferred: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu native_targeted_unwind_calls_handlers_and_preserves_target -- --test-threads=1`. Do not enable codec yet: three missing dialog imports and normal initialization/playback evidence remain; full exception recovery additionally needs a safe search-to-unwind context transfer. P2 remains 8/12 Done (66.7%), three Partial, one Pending; P0 100%, P1 unchanged 0%. No compilation/tests/gameplay or assets committed.


### P2 batch 132 — legacy modeless hidden dialogue resource path
Supplied Indeo RT_DIALOG resources 102/107/108/109/110 are standard initially hidden WS_CHILD templates with classic 8pt MS Sans Serif, built-in button/edit/static/combobox classes, no menus/custom classes or extra creation data. Implement bounded standard-template parsing, PE resource lookup, hidden child/control publication in existing USER32 state, numeric control IDs, virtual classic dialog units, WM_INITDIALOG callback through native and shared callback paths, validation of native caller callback target, and cleanup of child controls when hidden dialog/parent is destroyed. Native returns NULL if initialization destroyed the dialog. Unsupported visible/top-level/extended/custom templates fail; this does not provide generic GUI drawing, complete combo/edit semantics, actual font metrics, modal event routing or focus/default-dialog processing. Synthetic PE resource regression covers real CreateDialogParamA dispatch, callback args, control ID, visibility, malformed template and destruction. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu hidden_dialog_template_creates_controls_and_cleans_up`. Original modal resource IDs 101/103 require visible interaction (DialogBoxParamA/EndDialog) not provided by the current virtual window registry. Keep codec admission fail-closed; no proprietary data committed. P2 remains 8/12 Done (66.7%), codec dependencies, presentation/PCM and sync/skip Partial, other retail fixes Pending; P0 100%, P1 unchanged 0%. Validation deferred.


### P2 batch 133 — whole-sample AVI PCM reads
Correct fixed-size AVIStreamRead data path to copy whole sample units rather than split a PCM frame at an undersized buffer boundary. Follow documented AVIStreamRead behavior (Microsoft Learn https://learn.microsoft.com/en-us/windows/win32/api/vfw/nf-vfw-avistreamread): short successful whole-sample read when some samples fit, AVIERR_BUFFERTOOSMALL when no single sample fits. Preserve zero-length/EOF and NULL-buffer size queries; do not touch leftover destination bytes. Update existing synthetic AVI fixture regression for two/four-byte spare capacities, explicit and convenient buffers smaller than one sample, exact byte/sample counters and untouched sentinel. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu avi_stream_read_serves_variable_video_and_fixed_audio_samples`. This improves PCM transport, not yet end-to-end decoded movie presentation/AV sync. P2 remains 8/12 Done (66.7%); codec dependencies, presentation/PCM, sync/skip Partial, other retail bugs Pending; P0 100%, P1 unchanged 0%. No build/test/gameplay execution. Codec remains fail-closed pending modal UI dependency and verified initialization.


### P2 batch 134 — VFW error and stream metadata hygiene
Reject stale/null ICClose HICs with ICERR_BADHANDLE rather than fake success. Clear pending one-shot AVI compressed sample metadata on closing a valid HIC to avoid stale length reuse after instance recycling. Invalid/unready/non-open ICDecompress requests no longer consume a pending video sample's exact length; valid opened frame attempts retain the conservative one-shot policy. Existing synthetic HIC lifecycle regression extended for invalid HIC decode, retained sample token, close invalidation and duplicate close. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu msvfw32_synthetic_codec_registration_and_hic_lifecycle`. P2 8/12 Done (66.7%), 3 Partial, 1 Pending; P0 100%, P1 unchanged 0%. Remaining dependencies: visible modal dialog rendering/input and EndDialog lifecycle, safe nested/exit SEH if used, actual successful codec attach/query/begin/consumer path, exact retail timing and remaining changelog signatures. No compilation or gameplay, no proprietary data.


### P2 batch 135 — modal dialog lifecycle and remaining Indeo import names
Supplied original codec RT_DIALOG 103 contains only a standard default pushbutton and static text, while RT_DIALOG 101 contains checkboxes, edit and combo controls. Implement shared DialogBoxParamA and EndDialog registrations, native interactive standard pushbutton/static-only modal creation through existing PE resource and guest window providers, owner disable/restore, WM_INITDIALOG/WM_COMMAND/WM_CLOSE and destruction callback lifecycle, signed EndDialog result, bounded SDL presentation and keyboard/mouse hit selection with the existing glyph renderer. Use actual guest resource text; no copied resources. No fake confirmation. Unsupported modal templates (including codec configuration resource 101), nested modal and interpreter/headless modal invocation return explicit failure; static glyph rendering is not a generic GDI dialog renderer and does not reproduce custom artwork. Existing hidden modeless behavior retained. Extend synthetic resource regression for modal owner/focus, EndDialog duplicate/error/cleanup, signed result and reject unsupported edit control. All four previously absent Indeo import names now resolve, with scoped semantics; explicit supplied codec admission still requires the existing complete import graph, successful DllMain attach and successful DriverProc load/open/query/begin sequence; no claim these have been validated. P2 dependency package remains Partial (full complex-control and nested SEH behavior unsupported); movie presentation/PCM and sync/skip Partial, other retail bugs Pending; 8/12 Done (66.7%), P0 100%, P1 unchanged 0%. Validation: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu hidden_dialog_template_creates_controls_and_cleans_up`; interactive local build and legitimate codec playback deferred. No compilation/tests/gameplay or bundled binary/assets.


### P2 batch 136 — verified retail movie failure cleanup
Retail input SHA256 22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0; original initialization ignores ICLocate failure after 0x464099 and ICM_DECOMPRESS_BEGIN failure after 0x4640e5. On explicit local codec launch and exact full image hash only, preflight all original call/continuation/epilogue/critical-section signatures before placing startup-only native guards. Success preserves flags, displaced instructions and original continuation. Failure releases only already allocated video fields via retail destructor's verified free/IAT calls, closes a located HIC if begin failed, releases AVI video stream and returns via existing inactive-controller error epilogue without marking playback-active. Audio fields untouched. Original frame routine enters critical section at 0x464410, leaves only on success at 0x464462; guard the verified failure epilogue 0x46445a to leave before returning zero. No alteration of retail disk file, unverified images or interpreter path. Synthetic image regression checks rejection before writes, all three patched sites and both conditional cleanup targets. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu movie_error_guards_preflight_and_branch_to_cleanup -- --test-threads=1`. Native movie runtime remains unvalidated; exact frame presentation/audio transport and skip timing still Partial, codec dependency package Partial due unsupported complex controls and nested SEH. P2 8/12 Done (66.7%), P0 100%, P1 unchanged 0%. No build/test execution or proprietary assets.


### P2 batch 137 — movie PCM ring-buffer tail hygiene
Original video playback audio constructor/refill calls at 0x46429a, 0x46433a, 0x4645a1 and 0x464603 pass NULL byte/sample outputs and advance by the requested locked segment, even on short reads. Add exact native caller/signature gate with existing AVI stream metadata; only count-less PCM mono/stereo 8/16-bit requests with matching block alignment and byte extent are handled. Copy complete available samples and fill the missing tail/EOF with format-appropriate silence (8-bit 0x80, 16-bit zero), atomically preflight the destination and preserve adjacent bytes. Generic AVIFIL32 sample semantics unchanged. This prevents stale audio replay on short/EOF ring refills without fabricating media or unconditionally resetting the whole buffer. Regressions: synthetic PCM fixture crossing EOF, past-EOF fill, untouched sentinel, count-bearing/non-audio exclusion and exact native caller signature. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu avi_stream_read_serves_variable_video_and_fixed_audio_samples` and `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu retail_movie_pcm_guard_matches_only_verified_call -- --test-threads=1`. P2 still 8/12 Done (66.7%), three Partial and one Pending; P0 100%, P1 unchanged 0%. No compilation/test/gameplay execution; no proprietary content committed.


### P2 batch 138 — inactive movie and rational frame clocks
Verified original constructor clears active field +0x3c at 0x463d9b and sets it only after successful video initialization at 0x464191. Both movie updates used the integer FPS quotient at +0xec (0x4640f4/0x464104); replace exact instruction ranges 0x4636f4 and 0x4bfe54 on the existing verified-image explicit codec path. Nonlooping update returns failure without reading uninitialized stream data or touching x87 for inactive/null controller, looping update skips frame decode but preserves ordinary object update. Use original positive stream dwRate/dwScale (+0x68/+0x64) fraction rather than truncated integer FPS, guard signed-invalid rate/scale and looping zero/invalid length before x87 or integer division. Preserve flags, stack and original timing continuations. Synthetic native guard regression checks all patch sites and branch targets, fraction opcodes, no x87 operation before guarded success, and preflight rejection before mutation. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu movie_clock_guards_use_fraction_and_skip_before_x87 -- --test-threads=1` and existing movie_error_guards_preflight test. Not a full A/V clock or delta-frame replay solution; codec-dependent playback not locally validated. P2 8/12 Done (66.7%), three Partial, one Pending; P0 100%, P1 unchanged 0%. No compilation or gameplay.


### P2 batch 139 — bounded IV50 frame dependency replay
Retail frame update 0x4643dd reads exactly one absolute AVI sample, then ICDecompress at 0x464432, even when wall-clock frame jumps across delta frames. Tag only IV50 video reads from the exact verified instruction signature with stream handle + relative sample index, alongside the existing one-shot sample length. Native VFW tracks the last successfully decoded/repeated sample and output allocation, clears on failed/ended/restarted lifecycle, and replays intermediate samples through the existing initialized HIC and persistent output buffer before the requested frame. Sequential calls need no replay; duplicate target with unchanged output repeats without codec invocation; backward/large seek restarts via existing END/BEGIN and nearest indexed keyframe (or stream beginning). Cap recovery at 256 frames and 64 MiB intermediate payload, preflight target buffer, use one temporary guest scratch allocation and always release it; do not overwrite original compressed target. Unrecoverable/unindexed large seeks fail explicitly; generic VFW and interpreter behavior unchanged. Tests: AVI indexed keyframe selection, synthetic three-frame IV50 fixture and fake native driver proving three calls for initial seek, duplicate suppression, backward restart, unchanged input/header and successful cursor. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu vfw_movie_seek_replays_missing_frames_and_restarts_backward -- --test-threads=1` and `cargo test --manifest-path runtime/Cargo.toml avi_idx1_resolves_offsets_and_marks_video_keyframes`. Full runtime movie/audio master-clock sync, skip/cleanup, complex dialogs, nested SEH and unverified retail defects remain incomplete; P2 8/12 Done (66.7%), three Partial and one Pending, P0 100%, P1 unchanged 0%. No compilation/test/gameplay execution, no proprietary media committed.


### P2 batch 140 — Easy/Hard vehicle and pickup archive lookup
Changelog explicitly reports Easy/Hard using Normal data. Comparative original selectors 0x41ddf0 (puppies) and 0x41fe50 (vehicle), and reference equivalents 0x4347d0/0x43ce30, select the correct variant names but original existence checks call 0x48cd40 with NULL archive argument, consulting a different archive object than the immediate actual loader. Both original callers immediately pass the returned name to 0x48cdc0, which resolves via the mounted-archive list 0x56b184 through 0x48d1c0. The latter returns -1 on miss and seeks the existing archive handle on success (no new handle or allocation); actual loader immediately repeats search/seek. On exact original hash interactive native launches, redirect only the two verified existence calls to the same existing loader search, converting -1 to false and all valid search results to true. Keep Normal fallback when a variant is absent; no new assets, no disk executable mutation, no interpreter changes. Supplied zrdr archive independently contains puppies_easy/hard entries. Synthetic x86 test checks zero/nonzero valid handle vs -1 and rejects incomplete signature mapping before writes. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu difficulty_archive_lookup_uses_loader_search_and_miss_sentinel -- --test-threads=1`. This implements the stated pickup/vehicle selector correction, not unrelated AI path or replacement data. Other retail changelog package now Partial rather than Pending: difficulty lookup implemented; pickup exhaustion, script scrolling, paletted transparency and remaining timing/retail defects still require verified routine evidence. P2 8/12 Done (66.7%), four Partial; P0 100%, P1 unchanged 0%. No compilation/test/gameplay execution.


### P2 batch 141 — supplied Cinepak compatibility dependencies
The local media metadata shows intro/mission/outro IV50 at 30fps, pumpa/pumpb Cinepak at 6fps and zipperlogo Cinepak at 30fps. The supplied Wine PE32 iccvid.dll exports DriverProc and directly imports ucrtbase/ntdll helpers; disassembly at 0x10003c68/0x10003aa6 accesses PEB.ProcessHeap, and debug wrappers at 0x10004171 use options=6/NULL locale. Publish a real shared provider-backed process heap at native PEB+0x18 before attach, expose stable GetProcessHeap and reject destroying that heap; support bounded GetModuleHandleW through existing mapped module dictionary. For explicitly supplied iccvid.dll only, register the exact 15 UCRT and one NTDLL imports, using existing guest CRT allocations/string/memory providers plus empty guest getenv, opaque stdio tokens and bounded actual diagnostic writes, strcspn, and scoped x86 va_list formatting with standard snprintf/legacy _vsnprintf truncation behavior. Expose only these approved module exports; no fabricated Wine debug symbols (supplied DLL has a verified fallback after GetProcAddress miss), host CRT pointers, or proprietary DLL bundling. Unsupported format options/conversions fail explicitly. Tests cover wide module lookup, process heap lifetime, standard vs legacy truncation and sentinel, and native PEB heap publication. Validate `cargo test --manifest-path runtime/Cargo.toml cinepak_crt_imports_and_process_heap_are_bounded` and `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu native_memory_teb_peb_bridge -- --test-threads=1`. Single-codec admission remains opt-in; both supplied codecs have preferred base 0x10000000, so simultaneous multi-codec needs reuse of existing PE relocation support in native live loader. Not runtime validated; codec dependency package stays Partial, P2 8/12 Done (66.7%), four Partial; P0 100%, P1 unchanged 0%.


### P2 batch 142 — explicit simultaneous Indeo/Cinepak registration
Both supplied PE32 codecs have preferred ImageBase 0x10000000. Extend existing explicit codec option to a bounded comma-separated list, preserving old single option; fish --codec FILE FOURCC is repeatable. Keep retail executable, MFC/CRT and other fixed native images at preferred bases. Only opted-in conflicting codec images receive a deterministic aligned free image-range candidate (0x60000000..0x6f000000); apply existing validated PE32 HIGHLOW/ABSOLUTE relocation before mapping, never overwrite an occupied host address. Use actual mapped base consistently for export lookup/forwarders, IAT writes and DLL entry attach, while structural IAT bounds check still uses the original PE layout. Verify all registered codecs' dependency graphs before any attach and install exact retail movie guards once. Extend existing bounded movie seek metadata/replay to supplied Cinepak media (zipperlogo contains delta and zero-length samples), and never use an empty indexed sample as a restart keyframe. Generic/non-opted-in modules unchanged. Static regression covers two conflicting actual-size layouts, preservation of fixed bases, occupied candidate skip, duplicate handlers and paths. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu native_image_explicit_codecs_plan_only_relocates_conflicts`; launch with `fish runtime/tools/play_recoil.fish --frontend --hardware --codec /path/to/Ir50_32.dll IV50 --codec /path/to/iccvid.dll cvid` (both user-supplied). A real host address collision still fails explicitly; complex dialog controls, nested SEH, decoded presentation/audio clock and remaining changelog bugs remain incomplete. No compilation or gameplay tests. P2 8/12 Done (66.7%), four Partial; P0 100%, P1 unchanged 0%.


### P2 batch 143 — scripted texture scrolling off
The original script routes both Object3DSetScroll and Object3DSetScrollAlways off commands to 0x4c58c0; its call to 0x447f00 passes a null output pointer even for valid nodes. Verified node model field +0x3c and actual scroll setter at 0x4760f8 (flag bit 0x20, rates +0x24/+0x28). On exact original interactive native image, preflight original 32-byte routine/padding, getter, setter and both callsites; independently replace only the off routine with null-safe model lookup, clear only the enable bit and zero both rates, preserve other fields and callee cleanup. Repeated off is harmless; on path and interpreter unchanged. Synthetic x86 regression tests null node/model, flag and field preservation, repeated calls, and rejects missing signatures before mutation. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu script_scroll_off_ignores_null_and_preserves_unrelated_model_fields -- --test-threads=1`. Script scroll crash fix implemented; other retail package remains Partial (pickup exhaustion, remaining palette/retail timing and additional changelog evidence). P2 8/12 Done (66.7%), four Partial, P0 100%, P1 unchanged 0%. No compilation, gameplay validation, or proprietary files committed.


### P2 batch 144 — pickup instance exhaustion
Comparative retail 0x41dab0/0x41db98 and reference 0x433cf0/0x433e19 show the original generates pu%03d%02d but parses the entire numeric tail and divides by 100, so instance 100 alters the type. Keep generated names unchanged; implement independent fixed-three-digit type and variable decimal instance parsing, bounded by the 24-byte node name, valid types 0..39, nonempty decimal instance <= INT_MAX-1 (original subsequent increment). Invalid input exits through existing failure path; success retains model setup, IDs, and next-instance counter. Install only on verified original interactive native image with exact parser, generator string and relevant call/continuation signatures. Synthetic x86 regression covers 99→100, large instances, maximum safe counter, malformed/unterminated names, and missing signature rejection. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu pickup_parser_keeps_type_after_ninety_nine_instances -- --test-threads=1`. No claim that every save/network pickup defect is fixed; original generator and serialized names unchanged. Other retail fixes still Partial (paletted transparency and remaining timing/retail defects); P2 8/12 Done (66.7%), four Partial, P0 100%, P1 unchanged 0%. Compilation and gameplay validation deferred.


### P2 batch 145 — skippable cinematic buffered keyboard handling
Retail controller 0x463000 tests skip-enable at +0x10 and calls 0x46fa10 at 0x46301d, then normal input handler 0x471de0 drains remaining events on no reported press. The one-event helper returns zero for a release/modifier, so a queued subsequent press can be swallowed. Preserve original nonblocking behavior at all other callers and original blocking behavior; at verified cinematic return address 0x463022 only, retry when a nonpress event was actually received, stop at empty queue or first nonzero press. On actual skip, call original keyboard drain/reset 0x46f450 (which clears key-state table but not callback pointers), then execute the existing virtual scene cleanup and continuation. This avoids carrying the consumed Escape press into the pause menu. Signature preflight covers caller/control paths and reset routine; exact original interactive native only. Synthetic x86 regression exercises empty queue, release-before-press retry, ordinary caller, blocking caller and success. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu scene_skip_drains_nonpress_events_only_for_scene_caller -- --test-threads=1`. Skippability flags themselves and finale-specific controller admission unchanged; no claim of full movie/audio synchronization. P2 8/12 Done (66.7%), four Partial; P0 100%, P1 0%. No compilation or gameplay validation.
 
Current implementation table (validation excluded):
| P2 work package | Status | Remaining implementation |
|---|---|---|
| DirectSound PCM core | Done | — |
| AVI container/index | Done | — |
| AVI metadata/raw reads | Done | — |
| Explicit VFW registration | Done | — |
| Native DriverProc bridge | Done | — |
| VFW open/query/close | Done | — |
| VFW begin/end/frame | Done | — |
| MCI/CD audio | Done | — (retail command subset) |
| Codec dependency resolution | Partial | Complex dialog controls and general nested SEH paths; actual codec admission/attach trace needed to establish remaining behavior |
| Movie presentation/PCM | Partial | Confirm integration of codec outputs and retail presentation; outstanding output/queue lifecycle evidence |
| Movie synchronization/skip | Partial | Audio-master synchronization and finale admission; scoped key skip now implemented |
| Remaining retail fixes | Partial | Difficulty, scroll-off and pickup count fixed; paletted transparency and other verified timing/retail defects outstanding |


### P2 batch 146 — campaign-finale skipping
Verified GRANDPRIZE scene (fmv.zrd) called at 0x42f748–0x42f76f with a zero skip flag at 0x42f75e, in contrast to MISSIONOVER at 0x42f974 which already passes one. The controller at 0x462f50 stores the argument at +0x10; 0x463000 consumes it as the skip-enable flag. After the GRANDPRIZE call returns, the original victory sequence continues to the credits controller; no new content or control flow is required. Change only the one byte on verified original interactive native image, after exact full call-chain bytes and script/archive names are checked. Existing batch 145 skip handling applies. Regression maps synthetic executable/data pages, checks fail before mutation if strings missing, verifies only the exact flag changes and MISSIONOVER is unchanged. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu finale_skip_changes_only_grandprize_controller_flag -- --test-threads=1`. Movie sync/skip remains Partial specifically for audio-master sync and interruption/recovery; finale admission and buffered skip implementation done, validation deferred. P2 8/12 Done (66.7%), four Partial; P0 100%, P1 unchanged 0%. No compilation or gameplay execution.


### P2 batch 147 — partial movie initialization cleanup
Verified original 0x463ef0 controller and inactive destructor: early AVI stream/format/info errors skip allocated stream/header cleanup; null allocations at 0x463f67, 0x4640b3 and 0x46413d are not checked. On explicit verified retail codec runs, initialize stream/HIC fields before publication, bound input format allocation to 40 bytes–1 MiB, guard both header allocations and compressed/decoded buffers, and route early failures through stage-aware release of only initialized fields. Send DECOMPRESS_END only after successful BEGIN, close HIC, free owned allocations, release stream, preserve original AVIFileExit and stack epilogue; inactive controller remains unpublished. Existing ICLocate/BEGIN and decode guards remain. Regression checks exact patch preflight, stack adjustment, END vs no-END cleanup and all six signatures. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu movie_allocation_guards_release_partial_state_and_end_only_after_begin -- --test-threads=1`. No compilation/gameplay execution. P2 remains 8/12 Done (66.7%), four Partial: complex dialog/nested SEH, presentation/PCM lifecycle, audio-master synchronization, and remaining retail bugs. P0 100%, P1 0%.


### P2 batch 148 — movie output and wrapped PCM cursor
Retail 0x464628 used first lock length at ESP+0x14 to advance the cursor after reading the second segment (length ESP+0x10). Use second length in EAX and retain first length in ECX for the existing Unlock ABI. The nonlooping update 0x463709–0x463779 previously presented stale output even on decode failure or EOF. Bound the target before decode, skip presentation on genuine failure, and execute the paired render unlock on the original locked path. The three successful frame epilogues returned the internal next-frame cursor, which wraps to zero after the last decoded frame; all verified callers either test BOOL or ignore it. Return true for successful frames without changing the cursor; elapsed-time EOF ends the nonlooping scene after the final frame. Exact verified retail explicit-codec startup only; generic providers and looping caller behavior preserved. Regression checks seven signatures, branch targets, success vs failure and distinct wrapped lengths. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu movie_output_guards_skip_failed_frames_and_advance_wrapped_second_length -- --test-threads=1`. P2 8/12 Done (66.7%), four Partial (codec controls/SEH, PCM lifecycle, audio-master sync, other retail); P0 100%, P1 0%. No build, tests or gameplay execution.


### P2 batch 149 — optional movie audio initialization failure cleanup
Verified original audio constructor 0x4641a0 and destructor 0x463dd0: failures before active flag +0x130 leave audio stream/header/PCM allocations unreleased, zero dwSampleSize is divided by, and null sound factory return is marked active. Initialize PCM pointer, guard format/PCM allocations, positive sample divisor and sound-object creation; on failure release the initialized sound object if present, owned PCM/format buffers and AVI audio stream, leave video initialization independent and audio inactive. The movie-only sound factory 0x4a3850 now returns via its existing SEH epilogue on failed allocation before constructing locals. No fake audio success. Exact-original explicit-codec activation only; existing successful path preserved. Regression checks nine exact signatures, cleanup suffix and divisor guard. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu movie_audio_guards_leave_unpublished_audio_silent_on_init_failure -- --test-threads=1`. Outstanding: malformed large sample extent/overflow, audio-master clock, complex dialogs/nested SEH and remaining verified retail bugs. P2 8/12 Done (66.7%), four Partial; P0 100%, P1 0%. No build/tests/gameplay execution.


### P2 batch 150 — shared palette attachment ownership
Comparative original archive image paths 0x46ddd0/0x46d9ea and reference 0x4c425e/0x4c4a1b: original primary blindly frees existing palette, fallback overwrites it without release or updating palette count. The image destructor at 0x46ecf0 proves palette ownership flag 0x80, external flag 0x10 and independent alpha-mask ownership 0x40. On verified original interactive native image, replace both attachment sites with a bounded ownership-aware attach: release only old nonshared, owned, distinct palette storage, preserve transparency and alpha-mask flags/pointer, clear palette ownership only, set count 256 and publish shared table entry. Null descriptor bypasses attachment. Original loader selection and existing HUD wrappers unchanged. Regression checks both exact sites and ownership/mask instructions. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu palette_attachment_guards_preserve_alpha_flags_and_shared_storage -- --test-threads=1`. Does not claim the separate RGB565 uniform transparency conversion bug or all transparency semantics are fixed. P2 8/12 Done (66.7%), four Partial; P0 100%, P1 0%. No compilation/test/gameplay execution.


### P2 batch 151 — two-track CD division guard
Both original mission entry/resume sites 0x42f1ea/0x42f8c0 calculate a random selection using IDIV(track_count-2), which divides by zero when precisely one audio track (track 2) exists. Verified count query 0x4a2930 returns zero when CD audio is unavailable. Preserve original selection for count >2; count=2 yields remainder zero and selects actual track 2 through the existing +2; count<2 skips playback and resumes the existing mission path with correct stack cleanup. No fake tracks, no MCI provider changes. Exact verified original interactive native only. Regression checks both signatures, branch destinations, unchanged larger-disc arithmetic and one-track selection. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu cd_selection_guard_handles_single_audio_track_and_no_audio -- --test-threads=1`. P2 8/12 Done (66.7%), four Partial; P0 100%, P1 0%. No compilation/gameplay execution.


### P2 batch 152 — queue-consumed PCM master clock
Verified cinematic update 0x463704 converts rational wall time; original audio object +0x1d0 owns DirectSound buffer at +0x4c (verified 0x4a3661), with AVI audio rate/scale/length in +0x150/+0x14c/+0x158. Track absolute host frames submitted and each buffer's actual Play start through existing mixer, resetting on Stop/release/restart; subtract SDL queued bytes to exclude unconsumed audio and preexisting queued frames. At verified original explicit codec cinematic conversion, retain original x87 wall-frame computation, then use a startup-only stdcall provider (no public Win32 export) to select a rational video frame based on consumed PCM while live DirectSound audio exists, clamp to previous displayed frame, and fall back to elapsed-time clock for silence, missing/stopped audio, invalid metadata or PCM end. Existing delta replay, frame guards and skip lifecycle apply; looping world movies unchanged. Regression checks queue lead, Play/Stop/release, rational 30000/1001 target, PCM end and exact thunk ABI. Validate `cargo test --manifest-path runtime/Cargo.toml movie_audio_clock_excludes_preexisting_and_queued_frames`, `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu movie_audio_frame_uses_consumed_rational_clock_and_falls_back_at_pcm_end`, `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu movie_audio_clock_thunk_preserves_original_conversion -- --test-threads=1`. No compilation/playback run. SDL device-internal latency and focus/interruption recovery still require validation and, if evidence shows gaps, further changes. P2 8/12 Done (66.7%), four Partial: dependencies, movie presentation/PCM, synchronization/skip (now queue-clock implemented, recovery still incomplete), remaining retail fixes. P0 100%, P1 0%.


### P2 batch 153 — continuous movie clock fallback and recovery
Keep a per-cinematic clock keyed by controller and reset at the original first-frame sentinel. Track the selected frame, wall target and raw consumed audio target; use consumed frame deltas across active audio, wall deltas after audio ends or is unavailable, and rebase on recovery/restart rather than jumping ahead or replaying displayed frames. Silent movies retain the wall clock. Clamp invalid/saturated targets; no new ABI, no changes to looping world movies. Regression covers stalled queue, fallback, resumed audio, counter reset, new scene, silent playback. Movie synchronization/skip source implementation Done, runtime validation deferred. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu movie_sync_clock_recovers_without_jumps_or_replaying_frames -- --test-threads=1`. P2 9/12 Done (75%), three Partial: codec dependencies, movie presentation/PCM lifecycle, remaining retail fixes. P0 100%, P1 0%. No compilation, test execution or gameplay.


### P2 batch 154 — bound retail PCM format and buffer extents
Verified original format calloc at 0x4641f1, ring half-size at 0x464261, whole-stream signed multiplication at 0x464307. Extend existing stage-aware cleanup guards to reject truncated or excessively large format headers, zero or oversized ring halves, halves that do not contain whole AVI samples, and zero/negative/overflowed or oversized whole-stream byte counts before allocation. Match the existing 16 MiB DirectSound secondary-buffer limit (two equal halves at most 8 MiB each). Keep original accepted path and video-only fallback; no fake PCM. Regression extends every-site signature fixture and verifies bound/division/overflow branch instructions. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu movie_audio_guards_leave_unpublished_audio_silent_on_init_failure -- --test-threads=1`. P2 9/12 Done (75%); presentation/PCM, complex codec dependencies and remaining retail fixes still Partial. No compilation or gameplay.


### P2 batch 155 — real Indeo control messages
Supplied Ir50_32.dll dialog 101/107 contains two dropdowns and numeric edit. Verified CB_ADDSTRING (0x143) at codec RVA 0x443eb, CB_SETCURSEL (0x14e) at 0x44600, CB_GETCURSEL (0x147) at 0x4473a, EM_SETSEL (0xb1) at 0x44cf8. Implement bounded per-dialog combo items, synchronous selection/query/reset and edit selection through the shared SendMessageA provider, and remove state on HWND destruction. Preserve fail-closed unsupported messages and ordinary guest window callbacks. Hidden pages can initialize now; visible modal still requires rendering and actual input control integration. Test exercises provider selection, string case, state and destruction. Validate `cargo test --manifest-path runtime/Cargo.toml codec_dialog_combo_and_edit_messages_keep_control_state`. P2 9/12 Done (75%), three Partial. No compilation or gameplay.


### P2 batch 156 — visible Indeo configuration controls
Use supplied codec resource 101 style evidence to admit group boxes (BS_GROUPBOX), auto-checkboxes, dropdown combos (CBS_DROPDOWN), and single-line numeric edits (ES_NUMBER), still rejecting unsupported classes/styles before publishing HWNDs. Render outlines, check state, closed combo and drop list, numeric text and disabled state using the existing modal host; share control state with the providers. Mouse and keyboard update real selections/checks/numeric values and emit BN_CLICKED, CBN_SELCHANGE and EN_CHANGE WM_COMMAND. Escape, cancel, Enter and focus lifecycle retained. Dropdown keyboard navigation reaches all items (visible list capped to 12). Tests cover modal resource admission and numeric/selection state, no build or GUI run. General nested dialogs, custom bitmap paint, arbitrary editable combos and general nested SEH remain explicitly unsupported; admission/attach trace still deferred. Validate `cargo test --manifest-path runtime/Cargo.toml hidden_dialog_template_creates_controls_and_cleans_up` and `cargo test --manifest-path runtime/Cargo.toml codec_dialog_combo_and_edit_messages_keep_control_state`. P2 9/12 Done (75%), three Partial.


### P2 batch 157 — prime both PCM ring halves
Verified original streaming constructor fills only the first half at 0x464284 and marks the second half for the first frame-driven refill. With queued host audio, delayed first frame or short movie audio could expose the unprimed half (including non-silent zero bytes for 8-bit PCM). Initialize the full ring via the existing signature-scoped padded PCM read, retain the half size in controller state, advance initial AVI sample cursor across both halves and set refill state to wait for the first crossing before rewriting the consumed first half. Existing ring bounds and wrapped refill rules remain; whole-clip path unchanged. Tests check all signatures, doubled initial byte extent, doubled initial sample cursor and first-refill flag. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu movie_audio_guards_leave_unpublished_audio_silent_on_init_failure -- --test-threads=1`. Movie presentation/PCM source package Done for verified retail path (decode lifecycle, DIB presentation, PCM read/padding, ring, failure cleanup); codec admission and runtime playback still require validation. P2 10/12 Done (83.3%); codec dependencies and remaining retail fixes Partial. P0 100%, P1 0%. No build/tests/gameplay.


### P2 batch 158 — owned modal nesting
Actual Indeo imports call DialogBoxParamA for configuration resource 101 at RVA 0x400c7 and About resource 103 at 0x4025b. Existing native synchronous modal bridge already supports reentrant guest callbacks; extend shared modal state to suspend the current owner for a directly owned child, bounded to four active modal levels. Restore prior enabled/focus/foreground state and active modal on child cleanup; unrelated nested requests and destruction of suspended owners fail safely. Existing native cleanup/reset rerenders resumed owner, no synthetic confirmation. Extend resource test for nested EndDialog and original parent disabled until outer close. Validate `cargo test --manifest-path runtime/Cargo.toml hidden_dialog_template_creates_controls_and_cleans_up`. Actual Indeo RtlUnwind calls at RVA 0x73507/0x73803 target their real return addresses, supported by targeted unwind, but exception-handler initiated global unwind and nonlocal context transfer still require a safe guest bridge design/trace; not silently stubbed. P2 10/12 Done (83.3%), codec dependencies and remaining retail fixes Partial. No compilation, playback or GUI validation.


### P2 batch 159 — release consumed retail sound snapshots
Verified 0x49fff0 creates owned snapshot lists; 0x4a0500 stops referenced sounds without freeing the list, 0x4a0590 resumes without freeing, 0x4a05f0 releases owned nodes/sentinel/root. Four original stop-and-discard callsites lose the snapshot immediately; two resume sites retain it without releasing or clearing the owner field; mute/unmute 0x4a0670 traverses a newly created temporary snapshot in EBX and drops it at either return. Insert exact-signature, verified original interactive-only cleanup wrappers at those eight sites, preserve stop/resume return values and original mute return/stack, clear the two consumed owner fields, leave 0x4155df (already releases) and long-lived snapshots untouched. Source regression checks distinct calls, null guard, owner field, destructor and epilogue. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu sound_snapshot_cleanup_only_releases_consumed_lists -- --test-threads=1`. P2 10/12 Done (83.3%), codec dependencies and remaining retail fixes Partial. No local compilation/gameplay.


### P2 batch 160 — DirectSound menu-resume logarithmic gain
Verified original snapshot saves linear slider at list sentinel +0x10 (0x4a0074/0x4a009d). Resume 0x4a059b subtracts linear slider values; 0x4a04d1 multiplies the difference by 10000, 0x4a040e adds it to the logarithmic DirectSound volume. Supplied reference independently recomputes multiplicative gain (0x4f3bb0), confirming mismatch. On the verified retail DS mode only, calculate the difference between original gain helper 0x49f9a0 applied to current and saved slider values, convert to the original resume delta units, preserve legacy non-DS path and bound resulting DirectSound argument to valid [-10000,0]. No backend volume changes. Original snapshots lack recoverable pre-mute per-source gain where already saturated; a zero-slider transition cannot restore that lost information exactly. Regression checks both conversion calls, DS-only branch, legacy instructions and clamps. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu sound_resume_gain_uses_log_delta_and_bounded_directsound_volume -- --test-threads=1`. P2 10/12 Done (83.3%), remaining retail fixes and codec dependency behavior Partial. No compilation/playback.


### P2 batch 161 — return ordinary file I/O errors to retail
Shared CRT fread/fwrite no longer abort guest dispatch on host I/O errors; report complete items, preserve error/EOF distinction, avoid zero-size guest accesses and retry interrupted transfers. Win32 ReadFile/WriteFile initialize output counts, report ordinary access/handle/read/write errors as FALSE and set last_error (including disk-full on Linux). fclose reports flush failure. This is an independently verified provider defect relevant to retail save failure paths, not a claim that retail save dialogs now report every warning. Regression uses /dev/full to exercise actual dispatch without writing retail data. Deferred: cargo test --manifest-path runtime/Cargo.toml retail_file_io_errors_return_guest_failure_without_dispatch_abort. P2 10/12 Done (83.3%), codec dependencies and remaining retail fixes Partial.


### P2 batch 162 — admit actual codec pointer probes safely
The supplied Indeo import inventory includes IsBadReadPtr, IsBadWritePtr and IsBadCodePtr. They were registered shared stubs but missing from native admission, causing unresolved imports before codec attach. Native implementation now probes the existing LiveMemory mapped extent and page permissions without reads, writes or allocation; zero-sized data ranges succeed, null/overflow/invalid ranges fail, executable probes distinguish RW allocations from RX images/thunks. Shared interpreter behavior is unchanged. Native regression binds all three names and checks bounds, overflow, permissions and no mutation. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu native_codec_pointer_probes_check_guest_permissions_without_mutation -- --test-threads=1`. Codec normal static import path advanced; exception-handler initiated nonlocal unwind remains unsupported. P2 10/12 Done (83.3%).


### P2 batch 163 — restore muted retail asset/save warnings
Original 0x404e80 is an immediate RET, with 430 direct callers, including GameZ/save write failures (e.g. 0x454493). Verified original interactive image only: signature-check the stub and redirect to a wrapper preserving general registers, flags and cdecl stack, pass original argument frame to a checked guest formatter. Output category, source, line and message to runtime log, fall back to literal format for unsupported varargs and never abort on malformed warning. No modal pause or alteration of game return behavior. Regression checks formatting, fallback and overflow. Validate `cargo test --manifest-path runtime/Cargo.toml retail_warning_formats_checked_guest_varargs_and_falls_back`. P2 10/12 Done (83.3%); remaining retail-specific behavior and exceptional codec unwind Partial.


### P2 batch 164 — complete static codec admission regression and current phase table
Source inventory: 180 distinct named imports across the supplied PE32 Indeo/Cinepak DLLs; add a regression using the actual native registry initialization and admission predicate for every import identity. The pointer probes were the concrete missing approval found in the static review. Retain interactive feature gating for movie clock installation. No binary/code/resources bundled.

Current implementation status (supersedes older tables; verification is separate):
| P2 package | Implementation | Remaining |
|---|---|---|
| DirectSound PCM core | Done | Local validation |
| AVI container/index | Done | Local validation |
| AVI metadata/raw reads | Done | Local validation |
| Explicit VFW registration | Done | Local validation |
| Native DriverProc bridge | Done | Local validation |
| VFW open/query/close | Done | Local validation |
| VFW begin/end/frame | Done | Local validation |
| MCI/CD audio | Done | Local validation with owned tracks |
| Codec dependency resolution | Partial | Handler-initiated global unwind/nonlocal context transfer through live native SEH bridge; custom GDI dialog drawing outside supported templates |
| Movie presentation/PCM | Done | Local validation with owned codecs |
| Movie synchronization/skip | Done | Local validation |
| Remaining retail fixes | Partial | RGB565 uniform paletted alpha path lacks verified routine mapping; remaining exact pre-mute source gain and unverified changelog-specific routines |
P0 100%; P1 0% (unchanged/out of scope); P2 10/12 = 83.3% implemented, 2 Partial. Do not count deferred tests as incomplete implementation. No compilation or gameplay executed.
Fish validation:
```fish
cd ~/Desktop/HW/reco-recomp
git pull --ff-only origin work/native-x86
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu native_supplied_codec_static_imports_are_admitted -- --test-threads=1
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu native_codec_pointer_probes_check_guest_permissions_without_mutation -- --test-threads=1
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu movie_ -- --test-threads=1
cargo test --manifest-path runtime/Cargo.toml retail_file_io_errors_return_guest_failure_without_dispatch_abort
cargo test --manifest-path runtime/Cargo.toml retail_warning_formats_checked_guest_varargs_and_falls_back
env RECOIL_CD_AUDIO_DIR=/path/to/owned/tracks fish runtime/tools/play_recoil.fish --frontend --hardware --codec /path/to/Ir50_32.dll IV50 --codec /path/to/iccvid.dll cvid
```



### P2 batch 165 — PCM playback epoch cleanup

Source commit `7a18465cf18e1f59c0352eda14e765b4591200d0`: retire playback clock entries when one-shot buffers naturally finish, retaining active looping clocks. Added `directsound_natural_completion_retires_only_finished_playback_epochs`. Compilation and tests deferred. This is a source-only cleanup, not the retail saturated pre-mute gain fix. RGB565 and exact gain restoration still require verified retail disassembly; P2 remains 10/12 (83.3%). Next: verified retail gain snapshot layout or actionable codec dialog/SEH work. Preserve user-supplied assets policy and existing architecture.


### P2 batch 166 — host audio failure cleanup

Source commit `61e9e92a79aed0aecd021df6368aace44dc9cc8e`. Host queue failure now stops buffers, clears playback epochs and fails CD transport through a shared cleanup method. Synthetic regression checks clock retirement and PCM storage retention. Tests deferred. Retail executable inspection unavailable in this session (container ClientError); exact pre-mute gain and RGB565 fixes remain open. P2 10/12 implementation packages (83.3%), unchanged. Next actionable codec dependency or verified retail fix.


### P2 batch 167A — paint context ownership

Source commit `1bd321eda9a0a43a796707084fd46f02c42f5d11`. BeginPaint writes a complete initialized PAINTSTRUCT before publishing a DC; EndPaint rejects null, stale and wrong-window contexts instead of removing an arbitrary DC. Added `dialog_end_paint_requires_matching_window_and_context`. Compilation/tests deferred. Custom GDI drawing and redraw integration remain open; P2 10/12 (83.3%). Next 167B: inspect existing GDI drawing target and modal presentation integration. No retail assets bundled.


### P2 batch 167B — window-owned GDI context cleanup

Source commit `a60d14005712075585a7472a49b2bbe8e84b380a`. Shared window destruction retires owned window DCs and paint contexts while preserving unrelated and memory DCs. Added `dialog_destroy_retires_owned_window_dcs_only`. This is lifecycle groundwork, not custom drawing completion. Next split: modal drawing target, coordinate clipping, text raster integration, redraw callbacks, regression review. P2 10/12 (83.3%). Compilation and tests deferred; no retail assets bundled.

### P2 batch 167B.2–B.4 — isolated modal GDI client drawing

Window DCs belonging to live modal roots and direct controls (including suspended owners) use bounded retained BGRA client layers, not the game primary. Existing DrawTextA raster and memory-bitmap SRCCOPY destination path share the layer; host scales and clips it to the panel/control and displays untouched pixels transparently. DestroyWindow retires the layer. Added dialog_modal_canvas_text_blit_and_composition_are_isolated. This is not arbitrary owner-draw support or full Win32 GDI; next integrate paint/redraw callbacks and DC lifecycle, then assess additional codec APIs and verified retail fixes. P0 100%; P1 0%; P2 10/12 (83.3%), unchanged: codec dependencies and retail fixes Partial. Compilation/tests deferred; cargo test --manifest-path runtime/Cargo.toml dialog_modal_canvas. User supplies legitimately acquired installation; no retail assets bundled or ownership bypass.

### P2 batch 167C–D — modal invalidate/paint dispatch and DC lifetime

Initial root WM_PAINT is queued; InvalidateRect coalesces clipped client dirty bounds and erase requests. UpdateWindow delivers pending modal paint synchronously through existing native GuestCallSequence. Modal loop dispatches child WM_PAINT to subclass procedures and handles standard host-drawn controls without invoking their synthetic default code. BeginPaint validates the pending region only after writing PAINTSTRUCT, clears only the requested retained region, and clips subsequent text and SRCCOPY to its paint DC. EndPaint and destruction retire clip/brush state; ReleaseDC cannot retire a paint DC. Added dialog_modal_invalidation_coalesces_and_erase_is_clipped. Dirty region is a bounding rectangle, not a full Win32 HRGN; standard control rendering remains host-owned. Compilation/runtime validation deferred. Validate cargo test --manifest-path runtime/Cargo.toml dialog_modal; test nested codec About/configuration on owned codecs. P2 remains 10/12 (83.3%); remaining codec nonlocal unwind, custom drawing APIs beyond DrawTextA/SRCCOPY and retail evidence-specific fixes remain Partial. No bundled retail assets or ownership bypass.

### P2 batch 168 — custom bitmap resource bounds and modal source clipping

Shared LoadBitmapA validates BI_RGB header, plane count, signed height, bounded geometry, palette extent/index and pitched rows before guest allocation; malformed resources return null/ERROR_INVALID_DATA. Existing 1/4/8/16/24/32bpp decode retains valid pixel semantics. Modal SRCCOPY skips out-of-range source samples rather than extending edge pixels; regular primary path unchanged. Added dialog_bitmap_resource_rejects_malformed_geometry_and_palette and an out-of-range source assertion in the modal composition regression. No build/tests run. P2 10/12 (83.3%); arbitrary unsupported owner-draw APIs, handler-initiated nonlocal SEH unwind, exact retail saturated source gain and uniform paletted RGB565 remain open. No copied retail resources or binaries.

### P2 batch 169 — native SEH search scratch and continuation checks

Use one owned scratch allocation for exception record, x86 CONTEXT and dispatcher slot. Set search-active only after successful setup, clear it and release scratch on all ordinary success/error returns. Reset dispatcher slot before each handler, reject stale TEB/registration-chain continuation and malformed context length before allocation. Regression native_seh_search_releases_scratch_and_resets_state_on_all_return_paths captures the real synthetic handler scratch pointer and checks it was freed after both success and unhandled failure. No nonlocal control transfer implemented: abandoning active Rust bridge frames would need a dedicated safe transfer design and actual handler trace. Existing return-address targeted RtlUnwind remains. Local static inspection of supplied original SHA256 22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0 confirms source volume field +0x24 receives converted gain at 0x49fc21 and 0x4a122a; 0x4a1216 multiplies source by global slider before conversion. Once saturated, exact original linear source gain cannot be inferred from that field. Need verified source-gain provenance/voice lifetime across creation, setter and resume before restoring zero-slider transitions. Uniform-paletted RGB565 routine mapping still unverified. P2 10/12 (83.3%), two Partial; no build, test or gameplay execution, no bundled retail binaries/assets or ownership bypass.

### P2 checkpoint — batch 170 static integration review and evidence gates

Verified branch source commits (all [skip ci]):
- 5d2ea0411ebc5ee4c0f17ff62b03ae9f409abfc3: modal client target, DrawTextA, clipped composition, bitmap SRCCOPY.
- dd4b53868d5428f46f9552a4c87b601bda3a1168: paint invalidation, callbacks, brush/DC cleanup.
- 8bf810f380cea42ba82b5e3cb8d979ab86dc0eaf: bitmap resource validation/source clipping.
- bf02f5093b9411ab1ca9a3b2448cee85031cddd2: native SEH scratch lifetime/continuation checks.

| P2 package | Implementation | Remaining |
|---|---|---|
| DirectSound PCM core | Done | Local validation |
| AVI container/index | Done | Local validation |
| AVI metadata/raw reads | Done | Local validation |
| Explicit VFW registration | Done | Local validation |
| Native DriverProc bridge | Done | Local validation |
| VFW open/query/close | Done | Local validation |
| VFW begin/end/frame | Done | Local validation |
| MCI/CD audio | Done | Local validation with owned tracks |
| Codec dependency resolution | Partial | Targeted RtlUnwind and modal drawing implemented within stated scope; live handler-initiated nonlocal transfer needs safe bridge design and trace; additional owner-draw APIs need actual call evidence |
| Movie presentation/PCM | Done | Local validation with owned codecs |
| Movie synchronization/skip | Done | Local validation |
| Remaining retail fixes | Partial | Source gain capture/recompute implemented for verified DirectSound paths (local validation pending); uniform paletted RGB565 palette-index defect corrected (local validation pending); other unverified changelog behavior |
P0 100%, P1 0%, P2 10/12 (83.3%). Tests are deferred, not counted as incomplete implementation. The two partial packages remain genuinely incomplete.

Read-only supplied retail original has recorded hash 22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0, stripped symbol table. Original play paths 0x49fd29..0x49fd43 and 0x49fd80..0x49fd97 compute product with global slider and per-call source multiplier before the 0x49fa10 conversion/voice choice; 0x49fc21 stores only converted result on selected voice. Setter 0x4a1216..0x4a122a overwrites it with converted product too. Need trace or verified complete voice provenance (including reused duplicates) before adding a base-gain cache. The archive's two Recoil executables both hash to 46dc73ecde67e2592919fabc52445cf7add834674afcedbe85f2b1905f5ca1de, not the previously recorded comparative reference ac892709695641e39880e045be31e6e7a48a92bf7bde5332ccdba1ac85e6d57b; do not apply reference addresses to the original. No verified uniform-alpha mapping from the present original. Nonlocal SEH would abandon Rust host frames; do not remove current search/target-IP guards without designing and validating a safe transfer boundary. Need actual codec/retail traces to choose additional owner-draw APIs, not broad speculative stubs.

Local Fish validation (no CI):
```fish
git pull --ff-only origin work/native-x86
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu dialog_ -- --test-threads=1
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu draw_text_a_ -- --test-threads=1
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu native_seh_ -- --test-threads=1
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu native_targeted_unwind -- --test-threads=1
```
Use existing 32-bit interactive feature/dependency environment for codec dialog and movie validation. Verify real config and nested About, redraw/close, original gameplay regression and absence of primary surface damage. No compilation/gameplay ran here; user supplies legitimately acquired installed game and codecs. No retail assets, binaries or ownership bypass; respect licensing. Never touch main or work/discovery-shadow.


### Batch 171 — Source gain provenance and saturated slider recovery

At the two verified retail play call sites, retain the original source and per-call multiplier before guest selection, then associate them with the returned voice and live DirectSound buffer. The verified volume setter replaces the source operands; final buffer Release removes provenance; duplicates do not inherit stale voice state. The resume thunk uses the current slider and original retail volume conversion, including recovery after the slider was zero or the old volume saturated. Missing or invalid provenance retains the bounded delta fallback. The product uses f64 intermediates with a final f32 conversion, not a claim of bit-exact guest x87 multiplication. Hook signatures and original stdcall cleanup are retained; only the hash-gated retail interactive path is affected. Regression checks cover saturation, zero, setter replacement, voice mismatch, duplicate isolation, release and thunk ABI bytes. Native gameplay and compilation remain unvalidated; run `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu retail_source_gain` and `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu sound_resume_gain` locally, then exercise slider zero/full and overlapping voices across pause/resume. P2 remains 83.3% (10/12): unverified retail changes, nonlocal SEH transfer and owner-draw trace evidence are unresolved. Existing providers and installation requirements remain unchanged.


### Batch 172 — RGB565 paletted uniform-transparency fix

Read-only inspection of the hash-gated original located both keyed indexed uniform-alpha dispatch variants at 0x49c020/0x49c230 (selected through 0x4901d3/0x49024b). In each partial-alpha branch the original discards AX (source index), sign-extends destination RGB565 to EDI and indexes the source palette with EDI, allowing an out-of-bounds palette read. The opaque branch demonstrably indexes by the actual texel. Exact byte-pattern scan found just those two defective lookup sequences in the original .text. In-place, length-preserving changes at 0x49c070/0x49c280 zero-extend source texel into EAX, and 0x49c0a2/0x49c2b2 read the palette with that index while retaining the destination in EDI/ECX. Preflight all four original signatures before a single page protection change; no per-pixel host call, no extra allocations, no modification to disk executable or other rendering paths. Existing key, alpha threshold, blend math and software/hardware architecture unchanged. Synthetic x86 regression exercises installed instruction pairs with palette indices 7/255 and destination colors including 0xffff and rejects missing signatures without partial mutation. Source-only; run `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu paletted_uniform_alpha_uses_texel_not_destination_for_rgb565 -- --test-threads=1` and validate original software rendering locally. P2 retains 10/12 (83.3%) pending remaining unverified retail changelog/timing behavior and codec exception-transfer/owner-draw evidence; both previously mapped gain and palette defects now have integrated fixes. No reference executable required for this defect; no retail binaries/assets bundled.


### Batch 173 — Codec GDI system-palette compatibility

The supplied codec's recorded static import inventory explicitly includes GDI32 GetSystemPaletteEntries. The existing implementation falsely reported success and wrote black entries regardless of HDC, requested start or actual display format. Route it through the live shared DirectDraw indexed primary palette, return count for NULL output, clip reads to the existing 256-entry table, reject invalid DC/lost primary/true-color or missing palette without mutating guest output, and reflect available palette in SIZEPALETTE/RC_PALETTE. No synthetic palette or unrelated texture palette. Synthetic codec_system_palette_entries_use_live_primary_and_requested_range checks invalid DC, true-color/no-primary, size query, clipped range, output sentinel and live palette edit. Compilation/tests deferred. Existing GDI provider, modal layers and native rendering architecture retained. Validate `cargo test --manifest-path runtime/Cargo.toml codec_system_palette_entries_use_live_primary_and_requested_range`. Static import inventory still does not prove arbitrary owner-draw calls or exceptional nonlocal SEH; no additional speculative GDI stubs. P2 remains 10/12 (83.3%) with codec dependency and unverified retail-specific changelog packages Partial. Batch 171 source commit 102024b16f541253b30df479569cd593c92906b3; batch 172 source commit 99a77c2889206a5c8a694dc1e2c2f5487664065e; both verified pushed to work/native-x86. No bundled retail assets, ownership bypass, CI or compilation.


### Batch 174 — Codec GetObjectA metadata and bounded writes

GetObjectA is another actual codec GDI import. Shared metadata provider now reports required size on NULL output; serializes supported BITMAP, LOGFONTA and LOGBRUSH objects; returns failure for unknown/unsupported handles and undersized buffers without writing fabricated zeros or partial structures. Preserve existing bitmap backing address and font semantics. Regression codec_gdi_get_object_reports_real_layout_and_rejects_invalid_handles covers size query, malformed/unsupported handles, output sentinel, real bitmap geometry and solid/null brushes. Local compilation and test deferred: `cargo test --manifest-path runtime/Cargo.toml codec_gdi_get_object_reports_real_layout_and_rejects_invalid_handles`. Batch 173 verified pushed source commit ab12db80dbee7a5c5814b8bb4aa2bdddd025c9ec. P2 remains 10/12 (83.3%) pending nonlocal exception transfer with runtime trace, owner-draw behavior beyond statically recorded calls, and unverified retail timing/changelog behavior. No changes to other branches or retail binaries/assets.


### Batch 175 — Checked same-stack SEH continuation

ContinueExecution previously rejected every change to the captured x86 CONTEXT. Accept edits to the seven captured integer registers, executable return EIP and arithmetic status flags only; require unchanged ESP, segments, context flags, other state, active TEB and SEH chain. Publish the validated saved-register image and return address into the original exception thunk only after the Rust search callback returns normally and scratch storage is freed. Preserve the ignored PUSHAD ESP slot, original RET 16 cleanup and reject stale saved register frames/noncontinuable exceptions without publishing changes. Regression native_seh_resume_publishes_only_checked_same_stack_registers uses a synthetic cdecl handler and checks accepted EAX/EIP/CF, rejected ESP/segment/flag/nonexecuting-IP/context changes, unchanged registration and noncontinuable exception. Not arbitrary stack-changing nonlocal unwind, collided unwind, context segment/x87 restoration, or a claim of actual codec recovery. Local validation: cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu native_seh_resume_publishes_only_checked_same_stack_registers -- --test-threads=1. P2 remains 10/12 (83.3%) because handler-initiated stack-changing transfers and other evidence-dependent retail/codec behavior remain open. Batch 174 verified HEAD ceda1df54be952a4edbad7bb5a0aeff4f9833dad. No compilation, gameplay, CI, assets or ownership bypass.


### Batch 176 — Codec modal MoveWindow/SetWindowPos redraw geometry

Both are recorded codec imports. MoveWindow previously posted WM_PAINT with no modal dirty region, so BeginPaint returned an empty rectangle. Connect the repaint option to the existing modal invalidation and synchronous guest callback; SetWindowPos reconciles client geometry, queued invalidation, retained canvas contents and active paint clipping, honors modal SWP_NOREDRAW and show/hide, rejects negative/overflow geometry. Resize retains overlapping client pixels in the existing bounded compositor (new pixels transparent); requested repaint invalidates the new client. Existing nonmodal paint notification path and provider architecture retained. Regression codec_modal_geometry_reconciles_canvas_dirty_region_and_paint_callback checks clipped dirty regions, no-redraw retention, real synchronous callback, BeginPaint/EndPaint and geometry overflow. Full Win32 position-change notification/z-order behavior not implied. Local validation: cargo test --manifest-path runtime/Cargo.toml codec_modal_geometry_reconciles_canvas_dirty_region_and_paint_callback. Batch 175 source commit 81d29568e5f978b42ffa7a0d85b80559b77ec472. P2 stays 10/12 (83.3%) because arbitrary nonlocal unwind and evidence-dependent retail/codec behavior remain Partial; no test run, compilation, CI or asset redistribution.


### Batch 177 — Verified retail simulation tick precision

Original GetTickCount wrapper at 0x4a59d0 feeds clock reset 0x4a5670 and update 0x4a56d0. The previous absolute time at 0x4e2fb0 is stored as f32, then subtracted from the newer x87 absolute timestamp, causing quantization/cancellation and incorrect deltas as uptime increases. Direct reference scan finds only reset store, update subtraction and final store. Preserve the private word as raw u32 milliseconds, subtract modulo 2^32 before original 0.001f32 x87 conversion, leave public absolute/current, scaled, accumulated and capped fields and existing zero delta behavior intact. Hash-gated interactive native patch validates all three sites, timer call signatures and data before enabling writes; no extra provider calls or frame-rate changes. Synthetic x86 regression simulation_tick_delta_retains_milliseconds_and_wraps_without_fake_time exercises identical ticks, 16ms, 1ms at 4 billion ticks and wraparound. Local validation: cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu simulation_tick_delta_retains_milliseconds_and_wraps_without_fake_time -- --test-threads=1. No claim of correcting all guest physics or accumulated-float consumers. Batch 176 source commit 91f6c846912416743b5ea6d7645129dc117ac70f. P2 10/12 (83.3%) until remaining changelog-specific behavior and exceptional codec control transfer are resolved; no build, tests, gameplay or CI performed.


### Batch 178 — Codec window-long identity and stale HWND rejection

Recorded codec GetWindowLongA/SetWindowLongA imports now share GWL_ID with existing dialog control identity, including GetDlgCtrlID/GetDlgItem, rather than a disconnected slot. Both reject unknown HWND with ERROR_INVALID_WINDOW_HANDLE; SetWindowLongA can no longer resurrect removed windows by inserting a procedure. Existing valid procedure/style/user-data slots retained. Regression codec_window_long_control_id_matches_dialog_lookup covers reassignment and stale handle, and existing subclass fixture now registers a live window. Local validation: cargo test --manifest-path runtime/Cargo.toml codec_window_long_control_id_matches_dialog_lookup. Batch 177 source commit 62c82cb1539034af49d6082c9ce5875af78a802d. Supplied changelog confirms vehicle movement on zero/short delta as separate from absolute timestamp precision, plus other gameplay-specific issues (destroyed-vehicle mine triggers, turret effect/aim, HOVER state and silent warnings); those require verified mapping and a behavioral fixture before changing native simulation or mission data. Existing guarded division at 0x44ad06 is not evidence of the unguarded movement path. P2 remains 10/12 (83.3%); arbitrary nonlocal unwind and codec call sequences need actual codec evidence/bridge design; no compilation/tests/gameplay/CI run.


### Batch 179 — Codec GetDC/ReleaseDC ownership

The recorded codec imports GetDC and ReleaseDC now distinguish acquired window/screen contexts from compatible memory DCs. GetDC accepts the existing desktop pseudo-window and NULL screen target. ReleaseDC rejects stale/unknown handles, brushes/bitmaps, mismatched owners, memory DCs, BeginPaint contexts and DirectDraw staging contexts without deleting anything; matching window/screen contexts and their selected brush tracking are retired normally. Expanded mfc_system_colors_and_desktop_dc_are_available regression verifies screen/desktop, wrong-owner, duplicate release, invalid object and memory DC lifetime. Local validation: cargo test --manifest-path runtime/Cargo.toml mfc_system_colors_and_desktop_dc_are_available. Batch 178 source commit e83d5723263acfa6a031feb23b10e379a4ca33c4. No compilation or gameplay run. P2 remains 10/12 (83.3%); no broad unsupported codec behavior claimed.


### Batch 180 — Codec desktop rectangle routing

GetDesktopWindow/GetWindowRect/GetClientRect are recorded codec imports. The desktop pseudo-window now reports the existing logical guest display rectangle with origin zero and bounded nonzero dimensions, not a failed lookup into regular HWND storage. Parent-origin walks can terminate at the desktop; no host-monitor geometry or fabricated HWND is inserted. Regression codec_desktop_geometry_uses_guest_display_dimensions checks 640x480 and 1920x1080, child coordinates and invalid-size output preservation. Local validation: cargo test --manifest-path runtime/Cargo.toml codec_desktop_geometry_uses_guest_display_dimensions. Batch 179 source commit ee99790ad61d429b4e7a0cd33e521decc8a3690f. No compilation or runtime validation.

#### P2 checkpoint after batch 180

| Package | Implementation | Remaining evidence gate |
|---|---|---|
| DirectSound PCM core | Done | Local validation |
| AVI container/index | Done | Local validation |
| AVI metadata/raw reads | Done | Local validation |
| Explicit VFW registration | Done | Local validation |
| Native DriverProc bridge | Done | Local validation |
| VFW open/query/close | Done | Local validation |
| VFW begin/end/frame | Done | Local validation |
| MCI/CD audio | Done | Local validation |
| Codec dependency resolution | Partial | All recorded static import names admitted; handler-initiated stack-changing SEH requires exact live handler/target/stack trace and safe host-frame transfer; further owner-draw behavior requires actual callback/operation evidence |
| Movie presentation/PCM | Done | Local validation |
| Movie synchronization/skip | Done | Local validation |
| Remaining retail fixes | Partial | Raw tick precision fixed; zero/short-delta vehicle physics consumer not mapped; other historical gameplay-specific changes lack confirmed source mapping and behavioral fixtures |

P0 100%, P1 0%, P2 10/12 (83.3%). Batches 175–180 only on work/native-x86. Supplied retail PE disassembly has many direct delta consumers, including guarded division at 0x44ad06; this does not establish which update advances vehicles on zero elapsed time. Do not clamp/fabricate time or skip entire guest frames. Supplied changelog explicitly separates movement, long-uptime precision, proximity mine active state, turret aim/effects, HOVER transitions and silent warnings; a changelog symptom isn't a verified instruction mapping. Need local original-game traces/repro fixtures of these states (vehicle update caller with tick/delta/position, entity state and relevant call stacks) before patching the simulation. Supplied tar archives were checked for named Indeo/Cinepak DLLs and none matched; runtime requires locally provided owned codec DLLs. Existing stackful provider/callback bridge uses Rust host frames on the guest stack; general nonlocal RtlUnwind into a codec handler cannot simply set ESP/EIP without dropping live host frames. Obtain a live codec exception trace with handler/target/active call boundaries, and configuration/About UI callback log before extending the bridge or adding undocumented drawing operations. No claims of 100%, no CI, no compilation/test execution or gameplay. No retail binaries/assets redistributed; preserve existing providers and licensing.


### Batches 181–182 — Native unwind evidence capture

Source commits c3314c73bc3f2a05fb18fa63d2b44a6902cf2c67 and ea99347dbdcc7ff7d3a46b9d3d238852d0f3a745 add NATIVE_SEH_UNWIND_REQUEST before rejection guards, plus NATIVE_SEH_UNWIND, NATIVE_SEH_UNWIND_HANDLER and NATIVE_SEH_UNWIND_DISPOSITION. Capture target frame/IP, caller, ESP, TEB, active search state and handler outcomes from local codec reproduction. No change to transfer semantics. Existing targeted unwind regression should be rerun locally; no new regression or compilation performed. P2 remains 10/12 (83.3%). Resume batch 183; remaining evidence gates from batch 180 still apply.


# Current Instant execution backlog — supersedes earlier next-task pointers

P0 recorded implementation 100%; P1 0%; P2 10/12 (83.3%). Implementation is not validation. Source checkpoint 2db7d9abac2d3e8caed9ded891b0bc16782d8200. Proposed tasks are not confirmed defects; merge overlaps, require evidence before retail patches, and never inflate percentages.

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
- [ ] 185H Propagate through supported boundaries
- [ ] 185I Release host resources
- [ ] 185J Restore registers
- [ ] 185K Restore flags
- [ ] 185L Resume safely
- [ ] 185M Test successful transfer
- [ ] 185N Test rejected and cross-thread transfers

### 186 — Handler unwind (P2)

- [ ] 186A Integrate handler RtlUnwind
- [ ] 186B Handle termination
- [ ] 186C Verify nested exceptions
- [ ] 186D Verify collided unwind
- [ ] 186E Test cleanup

### 187 — Owner drawing (P2)

- [x] 187A Audit styles (source admission reviewed; owner draw remains blocked)
- [ ] 187B Define MEASUREITEMSTRUCT
- [ ] 187C Route WM_MEASUREITEM
- [ ] 187D Define DRAWITEMSTRUCT
- [ ] 187E Route WM_DRAWITEM
- [ ] 187F Integrate modal DC (standard nested DC integrated; owner-draw callbacks unverified)
- [ ] 187G Clip controls (standard ancestor clipping integrated; owner-draw unverified)
- [ ] 187H Selection/focus states (standard radio/input integrated; owner-draw unverified)
- [ ] 187I Disabled states (standard ancestor disabled state integrated; owner-draw unverified)
- [ ] 187J Redraw invalidation (nested WM_PAINT and native MoveWindow integrated; owner-draw unverified)
- [ ] 187K Regression

### 188 — Dialog lifecycle (P2)

- [x] 188A Initialization ordering (source reviewed)
- [x] 188B Command ordering (supported root queue / host command source reviewed)
- [x] 188C Modal termination (source reviewed)
- [x] 188D Nested lifetime (subtree cleanup)
- [x] 188E GDI cleanup (subtree retirement)
- [x] 188F Failure cleanup (init error and stale teardown callback)

### 189 — Codec audit (P2)

- [x] 189A Static imports (recorded batch 180 inventory; local codec validation pending)
- [ ] 189B Dynamic dependencies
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

### 196 — Projection (P1)

- [ ] 196A Locate initialization
- [ ] 196B Horizontal FOV
- [ ] 196C Vertical FOV
- [ ] 196D Aspect calculation
- [ ] 196E Aspect-aware projection
- [ ] 196F Preserve 4:3
- [ ] 196G Clipping
- [ ] 196H Regression

### 197 — Secondary cameras (P1)

- [ ] 197A Map rear view
- [ ] 197B Correct rear aspect
- [ ] 197C Map targeting camera
- [ ] 197D Correct targeting aspect
- [ ] 197E Crosshair alignment
- [ ] 197F Scripted cameras
- [ ] 197G Map minimap XY
- [ ] 197H Correct map scaling
- [ ] 197I Regression

### 198 — Timing foundation (P1)

- [ ] 198A Map update entry
- [ ] 198B Elapsed sources
- [ ] 198C Fixed-step consumers
- [ ] 198D Variable-step consumers
- [ ] 198E Separate presentation cadence
- [ ] 198F Preserve cap
- [ ] 198G 25 Hz equivalence
- [ ] 198H Deterministic fixtures
- [ ] 198I Compare 25/60/120/200 FPS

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

- [ ] 211A Enumeration
- [ ] 211B Acquisition
- [ ] 211C Axis normalization
- [ ] 211D Ranges
- [ ] 211E Dead zones
- [ ] 211F Buttons
- [ ] 211G POV
- [ ] 211H Force feedback audit
- [ ] 211I Verified missing force feedback
- [ ] 211J Regression

Evidence gates: nonlocal transfer must not abandon active Rust frames; codec owner drawing requires actual callback evidence; retail fixes require verified routine mapping and behavioral fixtures. Do not invent addresses or implement speculative balance changes. Existing P2 batch 180 gates remain applicable. Shared P1/P2 fixes are implemented once.

## Next chat prompt (copy verbatim)

Continue JaspreetSingh199/reco-recomp on work/native-x86 only. Read the latest source and both handoffs, including the 2027-01-01 P2 evidence gates. First run local native i686 compilation and focused regression validation, then collect the exact codec and retail behavior evidence for remaining unchecked P2 items 185H–N, 186, 187B–K, 189B–D/F and 190–195. Keep same-stack unwind safe; do not abandon host frames or speculate about simulation. Repair verified failures in independent commits with [skip ci], update both handoffs and progress, and never inflate completion. User-supplied legitimately acquired installation required; no bundled retail assets, no ownership bypass, no CI, no main or work/discovery-shadow changes. Do not begin unrelated features.


185A mapped; 185B/C partial source commit 8d85353850589282ab26358f027edfcec8a1f57d tracks synchronous call_guest_abi frames by dispatcher and TEB with scoped cleanup and interleaved-thread regression. Direct SEH handler calls not yet tracked; no stack transfer or local compilation/tests. P2 83.3%, P1 0%. Next integrate direct SEH calls and review coverage before ticking B/C.


185B/C source complete for shared synchronous callback bridge and direct SEH search/unwind handler calls: 75c28fb433e35a6b94be438f4a61283ca5d88b2b. Added dispatcher isolation/recursive target regression; local filters callback_frames_. No compilation or test execution. Tracking is not a nonlocal transfer mechanism. P2 83.3%, P1 0%. Next 185D.


185D partial: 0ec2ad208a7d0e80d56df55b8a23a393a08f30fa introduces NativeUnwindRequest and integrates same-stack guard validation with regression native_unwind_request_rejects_unsupported_transfers. Persistent pending state and propagation not implemented; no unsafe transfer enabled. No local tests/build. P2 83.3%, P1 0%. Next pending-state lifecycle or independent 185E validation.


185D source complete for owned single-consumption pending unwind state across existing provider boundary: 3326d9873c36405803fe97cd6d501d1f22110405. Validates active TEB before consuming request/context/chain. Regression pending_native_unwind_rejects_changed_owner. No persistent cross-fiber queue or nonlocal transfer enabled; those propagation semantics remain later tasks. No compilation/tests. P2 83.3%, P1 0%. Next 185E.


185E source complete for existing same-stack pending unwind: 14c21731e48b7f78aa599291bb7d7753b04c0644 validates capture and resume bounds against active TEB, checked arithmetic, alignment and context ESP. Regression pending_native_unwind_checks_stack_bounds. Future nonlocal destination stacks need additional validation when implemented. No compilation/tests. P2 83.3%, P1 0%. Next 185F.


## 2027-01-01 — Native source modularization (source-only)

User requested mechanical modularization before continuing functional P2/P1 work. On work/native-x86 from 6a31808344809f305fdb3b439ab267453c080346, native_memory.rs is reduced from 15,680 to 248 lines. Existing tests/live/bridge/teb modules retain their paths, visibility and cfg gates; same-scope include fragments separate assembly, mapping/patches, dispatch, SEH, fibers, callbacks and regression groups. Split inherent impls duplicate only the original wrapper/cfg. Programmatic recursive source reconstruction exactly matches the original; no local Rust compiler available, no compilation/tests/gameplay or CI run. See runtime/docs/NATIVE_MODULE_MAP.md for the source map and local validation commands. No changes to P0/P1/P2 status (P0 recorded 100%, P1 0%, P2 10/12 = 83.3%); 185F remains next, now in native_memory/pending_unwind.rs and native_memory/bridge/entry.rs. Resolve reported baseline compiler errors in a separate batch. Preserve the existing providers, software rendering, native performance and evidence gates. Local pi worktree changes were not part of the remote baseline; do not assume they have been integrated. No retail assets or binaries bundled.


## 2027-01-01 — 185F/G same-stack unwind preflight

Source adds nonzero caller-matching target EIP, exact captured context EIP and executable guest mapping checks, plus registration interval/order/non-overlap and current-chain ownership checks before invoking any unwind handler or mutating the chain. Existing same-stack and active TEB guards retained. Regression filters pending_native_unwind_validates_target_ip and pending_native_unwind_validates_registration_ownership; also run native_targeted_unwind and pending_native_unwind. Remote baseline still had the reported missing bridge LiveMemory import and interactive-only window_screen_origin used by headless providers; corrected both in source. No arbitrary nonlocal transfer, exit unwind, collided unwind or host-frame abandonment implemented. No compilation or tests executed here; local validation required. P2 package count remains 10/12 (83.3%). P1 unchanged. Continue 185H–N only for supportable checked same-stack behavior; general nonlocal transfer remains evidence/design gated. Preserve original providers, licensing and the user-supplied installation requirement.


## 2027-01-01 — 188 dialog lifecycle and 187/189 audit

Reviewed existing narrow standard modal/hidden resource admission, prepublished control state and WM_INITDIALOG, root-queue/host WM_COMMAND order, EndDialog first-result semantics, owner disable/restore and nested modal limit. Fixed nested hidden/owned dialog subtree retirement (cycle-safe child-first cleanup), modeless initialization error cleanup, and stale procedure reuse between WM_DESTROY and WM_NCDESTROY. Existing DC/paint/canvas/queue retirement reused for every removed HWND; unrelated owner/sibling state preserved. Added dialog_subtree_cleanup_retires_nested_controls_and_preserves_owner; rerun hidden_dialog_template_creates_controls_and_cleans_up, dialog_destroy_retires_owned_window_dcs_only, dialog_end_paint_requires_matching_window_and_context. Actual native callbacks/gameplay not exercised here. Existing supported standard lifecycle source is reviewed, not general owner-drawn behavior. 187A: parser admits push/default/check/group, limited static styles, simple dropdown and numeric edit, deliberately rejects owner-draw styles; no measured owner-draw callback proof. 189A: prior batch 180 recorded all static import names admitted; no actual codec DLL/call trace here to independently validate the dynamic dependency closure, About/config callbacks or exact codec-specific behavior. 189E open/close existing reserve/query/close/quarantine flow and synthetic tests reviewed; real codec validation pending. P2 remains 83.3% (10/12); no compilation/tests/gameplay/CI. 185H–N/186 general nonlocal/handler transfer still requires evidence and a host-frame-safe architecture; 190–195 require mapped retail behavior fixtures. Do not fabricate unsupported return values or change game simulation speculatively.


## 2027-01-01 — Actual installer codec evidence (185/187/189)

Read-only metadata inspection of the user-supplied InstallShield data1.cab succeeded using the open-source unshield utility built in temporary storage. The archive contains Ir50_32.dll (739328 bytes, SHA-256 56760e0ea8c8709f4a0c34bee7289a87188aedd8bddfd05f8f62bee2f3f91238) and MSVFW32.DLL (129536 bytes, SHA-256 4cbdbf180f4619916e181c7d62bcdd38e46845c56a9699e23bace922ec0635c5). No binaries committed or distributed. Actual Indeo PE imports include six module families WINMM, KERNEL32, USER32, GDI32, ADVAPI32, OLE32; recorded inventory consistent. The inspected seven standard RT_DIALOG templates (101,102,103,107,108,109,110) contain no BS_OWNERDRAW, SS_OWNERDRAW or owner-draw combo/list styles. Modal resources 101/103 use ordinary controls; hidden pages include SS_BITMAP and radio buttons. This does not rule out dynamic callback behavior; do not implement arbitrary WM_MEASUREITEM/WM_DRAWITEM without call evidence. Dynamic LoadLibrary/GetProcAddress call-site operands resolve to ir50_qc.dll / ir50_qcx.dll (CompressQuery), ir50_lcs.dll (SetRTEKey), OleAut32.dll (LoadRegTypeLib), kernel32.dll (IsTNT), user32.dll (MessageBoxA). The three Indeo side DLLs are not listed in the installer archive. Whether the optional paths execute during decoding/configuration needs a trace; no fabricated modules or exports. Two direct calls to the codec RtlUnwind import thunk use the normal return address as TargetIp, consistent with the checked same-stack path. This is not proof that subsequent guest CRT control flow cannot abandon host frames or that recursion during active search is safe. Actual codec runtime observation remains blocked here by lack of Rust/i686 runtime and Wine; use the legitimately acquired installed codec and existing diagnostic/launch workflow locally. P2 remains 10/12 (83.3%).

Same-stack integration regression: complete_pending_unwind now shared by the actual bridge arm and synthetic regression pending_native_unwind_boundary_rejects_before_mutation_and_returns_normally. Rejections cover wrong TEB, non-executable IP, truncated capture, stale handler and active search with unchanged registration/record; then successful normally returning handler path, preserved target and cleared search state. No compilation/test execution, no unsafe nonlocal transfer enabled.


189F static regression: added installed_indeo_static_import_inventory_is_admitted using all 161 named imports (WINMM 2, KERNEL32 92, USER32 42, GDI32 6, ADVAPI32 12, OLE32 7) from the actual installer codec, checking native admission with existing provider registration, no retail DLL fixture. Game executable static ICSendMessage call sites observed only ICM_DECOMPRESS_BEGIN and ICM_DECOMPRESS_END, not configuration/About messages; codec itself explicitly invokes DialogBoxParamA for resources 101 and 103. Thus these optional UI paths are not verified requirements for ordinary movie decompression; actual optional callbacks and dynamic dependencies remain unvalidated. Use local cargo test filter installed_indeo_static_import_inventory_is_admitted. No compilation/test execution in this environment. P2 83.3%, no unsupported owner-draw implementation or gameplay simulation claims.


## 2027-01-01 — Remaining P2 evidence gates and local validation

Previous source commits: 60e011fad3d956c316650d25017e5b22cadf98be (185F/G and two baseline compiler fixes), 93f4e4524626f94c0a852c0733fbc3c1de448be6 (188 lifecycle), d18bd9b24061374f9047402f3c13625ce94531f1 (checked unwind integration and installer evidence), c883b6a9dda1423efe5976afda84b780c675cf6f (189 static import regression). Added native_unwind_releases_scratch_after_rejected_dispositions to exercise runtime-owned record lifetime and search-state reset across normally returning unsupported dispositions and successful unwind. This is rejection coverage, not implementation of nested/collided unwind or nonlocal transfer. The older unavailability statement for the codec DLL is superseded by the InstallShield extraction evidence above.

Local validation (from repository root, using installed i686 dependencies): cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-prototype --no-run; then repeat with test filters pending_native_unwind, native_targeted_unwind, native_unwind_releases_scratch, installed_indeo_static_import_inventory_is_admitted, dialog_subtree_cleanup and -- --test-threads=1. Also check the headless feature set per existing build instructions. Runtime evidence to collect: actual native codec playback/open/close and any optional configuration/About path, NATIVE_SEH_UNWIND_REQUEST and NATIVE_SEH_DISPOSITION lines, module/lookup failures, exact failing callback/TEB and host callback nesting. Existing same-stack checks must remain fail-closed. Owner-draw callbacks not present in static codec dialog resources: only implement if dynamic trace demonstrates requirement. Retail simulation (190–195) still requires reproducible vehicle delta/position, destroyed-entity mine, turret aim/effect, HOVER transition and warning-audio observations plus verified guest consumer mapping. Do not modify retail code or assets speculatively. No local compiler, Wine, gameplay or CI run here. P2 remains 10/12 (83.3%), not 100%; P1 unchanged. No retail binaries or assets committed.


186E incremental source fix 347ffca5436cb48d1fe9f18a47010e109a884997: preserve primary SEH search/unwind errors when scratch free also fails. Existing cleanup regressions remain applicable; dual failure not independently tested. Local compilation pending; 186E not fully validated. P2 remains 83.3%.


186E cleanup source and focused regression completed in a77cdd93a87702364825e8418be29925acca2c21. Shared finish_seh_cleanup covers both search and unwind; native_seh_cleanup_preserves_both_failures exercises all four result combinations. Local compilation and execution pending; no claim of general nonlocal unwind support. P2 package completion unchanged at 83.3%.


### P2 SEH checkpoint — 2027-01-01
264f4b7 checks active TEB at unwind completion; 005a60a rejects stale search snapshots before callbacks. Added native_seh_search_rejects_stale_snapshot_before_callback and native_unwind_rejects_invalid_caller_records_before_unlink. Source and regression fixtures only; local i686 execution pending. Run focused native_seh_search and native_unwind tests with existing native features. General nonlocal/nested/collided unwind remains unsupported; P2 package count unchanged. Modularization policy in AGENTS.md (4c1d800). Continue independent actionable P2 work, not speculative retail fixes.


## 2027-01-01 — P2 standard codec page presentation and native redraw integration

Seven independent source commits on work/native-x86, verified ahead of ee05cc5:
- 68817b54cb1b081009f00675f680801f0c67361a: transitive live WS_CHILD modal ownership; cycle/owned-popup rejection, ancestor-relative clipping and hidden/disabled ancestor state. Nested DCs stay off the gameplay primary.
- 7e868f5047fb930a4694335ff910088ea166cf52: nested WM_PAINT queue selection and host-generated WM_COMMAND routing to the immediate page parent; unrelated messages retained.
- d960f96eb8a4bb2602ddffd4b57f40dcffb53a87: parent-first host layout/composition with ancestor clipping for labels, canvases and hit testing; bounded geometry, root-only OK/Cancel shortcuts, manual radio interaction.
- 4f72403c41cfc45ab84708330cd7c00d7458c9f0: SS_BITMAP ordinal/name resource loading from the mapped guest module, bounded host-owned decoded pixels, separate retained GDI overlay and subtree retirement; no invented GDI handles or bundled bitmaps.
- 449f9bf7192794aca1ce56f8b5a17029346eb89c: standard auto-radio sibling group selection (WS_GROUP), unrelated groups and pages unchanged.
- 0c5f19228f8febb57536c4210cb7489397634700: host bitmap presentation and auto-radio input integration.
- a79c05675241193faba488e05cea41378ee1ef1f: native callback admission of MoveWindow synchronous repaint, previously rejected despite the provider returning a GuestCallSequence.

Focused regression source: codec_modal_nested_page_owns_drawing_and_paint_messages, codec_static_bitmap_resource_is_composited_and_retired_with_page, codec_modal_auto_radio_selection_stays_within_page_group, native_codec_move_window_routes_synchronous_modal_repaint. Also rerun codec_modal_geometry_reconciles_canvas_dirty_region_and_paint_callback, dialog_modal_canvas_text_blit_and_composition_are_isolated, dialog_subtree_cleanup_retires_nested_controls_and_preserves_owner and hidden_dialog_template_creates_controls_and_cleans_up. Use cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-prototype <filter> -- --test-threads=1; test headless separately. No compiler available here (command -v rustc/cargo returned no executable); no tests, gameplay or CI executed.

187F–J standard-control infrastructure is extended, but the owner-draw-specific structures/callbacks/state remain unchecked: actual seven Indeo templates contain no owner-draw controls. 189C/D standard configuration/About page support improved, still needs real codec trace. SS_BITMAP support uses template geometry and a bounded resource-backed static image; no general STM_SETIMAGE, full control style support or pixel-perfect Win32 layout claimed. 189F synthetic coverage expanded, runtime regression review pending. 185H–N/186 need evidence of nonlocal or exceptional transfer and a host-frame-safe implementation; 190–195 need actual retail behavioral fixtures/mapped consumers. No arbitrary simulated retail changes; existing documented absolute timestamp precision fix is distinct from zero-delta vehicle behavior. P2 remains 10/12 packages (83.3%), P1 unchanged. Preserve modularization policy and original compatibility providers; no retail binaries/assets or ownership bypass.


P2 small batch 786d33e086d9ed9354504f562a25f05044f3cde8: queued WM_COMMAND for nested modal guest pages now delivered in queue order alongside WM_PAINT; default-control sentinel and unrelated windows excluded. Extended codec_modal_nested_page_owns_drawing_and_paint_messages regression. Source only, local i686 validation pending; P2 remains 83.3%. Continue bounded independent batches.


### P2 bounded SEH continuation checkpoint
6c50b3c checks original and live noncontinuable flags before resuming. Regression native_seh_rejects_handler_marked_noncontinuable_record added; local execution pending. Restricted same-stack architecture unchanged; P2 remains 10/12 packages. Continue independent actionable P2 tasks.


### P2 target registration checkpoint
20431ba snapshots target registration bytes and rejects handler modifications before unlinking the current frame. Added native_unwind_rejects_modified_target_registration. This detects mutation, not rollback of guest writes. Local regression execution pending; same-stack restriction and 10/12 package count unchanged.


### P2 190/191 timing consumer research
Verified supplied retail SHA256 22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0. At 0x4a56d0 raw delta stored 0x56b42c, scaled/capped delta 0x56b424, accumulated raw/scaled 0x56b430/0x56b428. Candidate object-state consumer: 0x4050b5, 0x405119, 0x405142 multiply scaled delta and converge at 0x40514d–0x405153 accumulating [ebx+0x4fc]. Alternate path 0x4050ef–0x4050f8 multiplies integer local by constant without explicit delta. At 0x4053ff–0x40543e scaled delta feeds a coefficient and blend into [ebx+0x4f8]. Object identity and field semantics unverified. Next trace these sites with player movement, EBX identity, delta and before/after fields; compare zero/short intervals. Do not clamp global delta or patch alternate path without evidence. 190A/B partial research, no runtime changes, no tests, P2 unchanged.


### 190A caller and object ownership mapping
Retail objdump verified SHA256 22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0. Direct calls to 404e90 at 426507/426554/426667 occur inside linked-object traversal (42640f loads ESI=[EDI+4], 426583 advances EDI=[EDI]); all gated by payload +510 nonzero. Payload +60 distinguishes types/states 1–6; wrapper compared to global 4f36a4 and special wrappers 4f3a88/4f3770. 404e90 loads payload [ECX+4], dispatches seven modes via +58c and jump table 405024; 404f7e calls 405040, which loads EBX=[ECX+4] and accesses secondary wrapper [ECX+8]. Thus prior +4fc/+4f8 consumers are mode-specific entity payload updates, not established universal player movement. Direct calls to outer 426350 at 429c75/429ca7/429cb5. Next resolve 4f36a4 assignment at 4209cb and input path 425a20, distinguish entity mode and actual player position before patching. 190A partial, no runtime changes/tests; P2 unchanged.


### P2 190/191 caller classification
Retail objdump verified SHA256 22423e0bb090b6be6e10bca7c1d851da7e3708c30d27687369d40f93987d0 (corrects typo in preceding checkpoint). Direct callers of 404e90: 426507,426554,426667, all gated by object state +510 nonzero. Dispatcher reads wrapper ECX+4 state, selects seven modes via state+58c at 404f69–404f75; mode1 calls 405040 at 404f7e. Handler EBX=[wrapper+4], second linked state via wrapper+8. Delta accumulates +4fc and subtracts into +508 at 4051e9; +4f8 is initialized via vector operation 404eec and smoothed at 40543e. Vector normalization, sin/cos and mode selection suggest camera/controller rather than direct vehicle translation, not proven class identity. 4703a0 returns 561c80 (input-state candidate); alternate integer increment may be input displacement rather than elapsed-rate. Do not patch. Next identify actual position integration through object update calls 4399c0/439ba0 and confirm field identity. 190A/B and 191A partial, no runtime changes or tests, P2 unchanged.


### P2 190/191 object update classification
Direct retail objdump: 4399c0 checks state+f34, active flag +48 and accumulated scaled time 56b428 against +58; at 439a39 multiplies +4c by scaled delta 56b424, dispatches 43bcc0 for distinguished wrapper global 4f3a88, otherwise 43b870. Both callees inspect state+60, source flags and amount; 43bd77 calls 43b5d0 with negated amount, 43b93c can zero +f34. These are likely damage/status paths, not established position integration. 439ba0 dispatches state+5e0; 439c02/439c4c accumulate scaled delta into +f28, 439c38 sets state4 and 439cc5 sets state8 with timer reset. State purpose unverified. Next inspect 43b5d0 and initialization/xrefs of 4f3a88, then locate actual coordinate writes. No runtime patch or tests; 190/191 partial, P2 unchanged.


### P2 190/191 paired update classification
Direct objdump of supplied Recoil.exe SHA256 22423e0bb090b6be6e10bca7c1d851da7e3708c30d27687369d40f93987d0 confirms paired calls 41ba0d/41ba14 and 4264f1/4264f8 to 439ba0/4399c0. 439ba0 dispatches state+5e0 via tables 43a3bc/43a3a0, accumulates scaled delta into +f28 at 439c02 and 439c4c, +f2c at 439d29; transitions to 4,8,16 at 439c38/439cc5/439d5e. Calls 44e300,44df00,44e030 with linked object from [state+f20]+c. 4399c0 checks state+48, deadline +58 against accumulated scaled time, multiplies +4c by delta at 439a3c and dispatches 43bcc0 or 43b870 depending on wrapper equality with global 4f3a88. These are timed state/effect candidates, not proven vehicle position integration. Next map 44e300 and 43bcc0/43b870 semantics and callers/writers of 4f3a88. No runtime patch or tests; P2 unchanged.


### P2 190/191 Object3D and effect classification
Local objdump and raw PE string extraction verified SHA256 22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0. 44e300 diagnostics reference Object3d.c (4ddeac), null node (4dd9d4), null class data (4dd9bc); writes three arguments to [node+38]+54/58/5c, tests flag bit3 and float comparisons. Exact vector meaning unverified. 43bcc0 excludes state+5a0 nonzero and +60 modes4/5; 43b870 excludes mode4 and linked self-object; both route effect flags bits12/21 to 43b730/43b790. 43b730 initializes +48/+4c/+50/+54/+58 and replaces resource handle +5c via 45c040/45df70. Global 4f3a88 direct MOV writers 41fcf5,420a18,420dfb; next inspect their surrounding initialization to identify distinguished object. No vehicle translation proven, no runtime patch/tests; P2 unchanged.


### P2 190/191 object subsystem evidence
Local objdump verified retail SHA256 22423e0bb090b6be6e10bca7c1d851da7e3708c30d27687369d40f93987d0. 44e300 diagnostics reference Object3d.c at 4ddeac and null node/class data strings at 4dd9d4/4dd9bc; writes three arguments to [node+38]+54/58/5c, sets dirty flags and calls 44d990. 43bcc0 rejects state+5a0 nonzero and state+60 values4/5; 43b870 rejects state+60=4 and linked self-reference at 43b8d2. Both inspect source flags bits12/21. 43b5d0 adds or replaces state+f34, clamps against class+398 and zero, multiplies by class+39c into global4f3754 and calls411f10. Direct global4f3a88 writers 41fcf5,420a18,420dfb; last assigns wrapper when newly assigned object ID equals1. 420a18 also follows writes of state+444 to globals4f3ab0/4f3718/57da28. Next inspect 44e270 position getter candidate and callers writing its corresponding vector, plus 411f10 to classify effect. No verified vehicle integration or patch; P2 unchanged; no tests.


### P2 Object3d classification
Direct local objdump and PE string mapping: 44e300 references 4ddeac (D:\\Proj\\GameZRecoil\\zClass\\Object3d.c), 4dd9d4 (Null node pointer.), 4dd9bc (Null class data pointer). At 44e347/44e34c/44e356 writes three arguments to [node+38]+58/+54/+5c; sets flags and calls 44d990. Not proven position/velocity. 43bcc0 and 43b870 check state+60==4 (43bcc0 also 5); 43bcc0 additionally checks +5a0 and applies negated scalar via 43b5d0 at 43bd77. Candidate distinguished object global 4f3a88 direct MOV writers 41fcf5,420a18,420dfb. Next inspect writer contexts and 43b5d0 to establish identity and scalar semantics. No runtime patch/tests, P2 unchanged.


### P2 broad retail mapping 190–195
Actual objdump and PE data mapping of supplied executable SHA256 22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0. 190: VehicleList string 4dc2d4 referenced 41f5be; vehicle.zrd 4dc35c referenced 41fe63/41fe83. Distinguished wrapper 4f3a88 cleared 41fcf5, assigned ESI 420a18, assigned wrapper for index1 420dfb. 43b5d0 adds/replaces state+f34, clamps to zero and linked definition+398, multiplies by definition+39c and sends to 411f10 (normalized HUD-like presentation, not movement). 192: MineData%03d at 4dd224 referenced 43cd66 in numbered resource construction loop; DummyMineData 4dd234 at 43cca5; trigger not established. 193: turret.cpp string 4dd19c referenced 437b25 in failed resource lookup diagnostic; success stores 4f3fd4 at 437b54; aiming/effects not established. 194: 42aadb reads linked definition+ a4, jump table 42ac6c maps 0 BASIC,1 FLY,2 SUB,3 TRACK,4 HOVER,5 AMPHIB; 422787 writes 4 to [ebx+a4]. This is type classification, not proven dynamic transition. 195: lock-on/no-ammo resource names 4e4590/4e4580 loaded 4b1231/4b1251 via 48cf70 and 4a0990; handles stored 779a74/779a8c at 4b124c/4b126c. Only direct handle readers found 4b04fc/4b0600, both call 49f960 with float1 at 4b0507/4b060b; lock-on cooldown compares 56bcac against 779a78 then updates deadline; no-ammo wrapper called 43c2bb. 195A source mapping complete for these two warnings; silence cause pending. No speculative fixes, no tests, P2 10/12 unchanged. Next inspect shared 49f960 and trace actual handles, 422787 context, mine trigger and turret update consumers. Preserve source-only preservation workflow.


### P2 195B warning playback gates
Direct objdump of supplied Recoil.exe: 49f960 returns zero if 56b2a4,56b2a0 or ECX is zero. Resource type [ecx]==1 dispatches 4a5230 -> 4a5250; otherwise 49fcf0 repeats gates, requires [ecx+0c]&8 at 49fd1d, resets +30 and multiplies resource gain +10 by *[56b3c4] and requested gain before 49fa10. Global writers: 4a12d5 sets 56b2a0=1; 4a12e1,4a148b,4a1fbc,4a1ff3 write 56b2a4. Type1 path checks global 56b420 and calls 4a5350 if zero; checks resource+0c and lookup 48cbd0 before proceeding. Next trace warning handles, resource type/flags, both globals and effective gain at actual playback; no verified silence cause yet. No runtime changes/tests, P2 unchanged.


### 195B warning playback gates
Direct objdump of supplied Recoil.exe: 49f960 returns zero if 56b2a4,56b2a0 or ECX is zero. Type [ECX]==1 dispatches 4a5230 then 4a5250; other types dispatch 49fcf0, which repeats gates and requires bit8 in byte [ECX+c] at 49fd1d. Gain at 49fd29–49fd40 is [ECX+10] * *[56b3c4] * requested gain, then calls 49fa10. Type1 path can reject at 4a5285 following 48cbd0 lookup. Global writers 4a12d5 (56b2a0=1), 4a12e1/4a148b/4a1fbc/4a1ff3 (56b2a4). Trace warning handle type, flags, globals, gain and downstream return before fixing; actual silence cause not established. No runtime changes/tests; P2 unchanged.


### 195B diagnostic checkpoint
446f2d8 extends existing RECOIL_WARNING_AUDIO_TRACE snapshots with low-byte flags and estimated source*master gain for non-type-1 objects (requested gain 1 at mapped warning sites). This is a snapshot, not actual playback return or buffer telemetry. Run existing hardware frontend with RECOIL_WARNING_AUDIO_TRACE=1 and reproduce warnings; collect WARNING_AUDIO_SNAPSHOT and RETAIL_WARNING. No compile/tests executed; no root cause established. P2 unchanged.
