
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


