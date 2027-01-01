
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

Active branch work/native-x86 only; rollback reference `64927f51b96824dd81d3b6e2b46931389a5d3270` (native-only launch); user-confirmed gameplay/FPS at `026ed71da0583b37cff7e0de53fd5f8a2e5acbc3`. See [native frontend evidence and validation](../docs/NATIVE_FRONTEND_REPLACEMENT.md) (repo-relative). Read consolidated knowledge at `78ba94308cefd283c46eb8eaeb819db61d326901` and the retail startup/menu documentation. The observed Start command 0x68 maps to 0x430740 and normal engine initialization; 0x9c55 replay after Start previously caused duplicate video init. Mission/screen/save/teardown candidates are not independent callable APIs.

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

# Recoil discovery shadow implementation handoff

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
Repository: JaspreetSingh199/reco-recomp
Working branch: work/discovery-shadow
Base: runtime/v0-bootstrap (branch was created from this ref)

## Isolation guarantee

The production `runtime/src/dispatch.rs` is unchanged. The experimental full copy is
`runtime/src/dispatch_discovery.rs`. It is intentionally not declared as a module
in `runtime/src/main.rs` or any other production module, so it cannot change the
retail executable yet.

## Implemented in the shadow copy

1. `KERNEL32!GetTickCount`
   - Added `InternalProvider::KernelGetTickCount`.
   - Registered as zero-argument stdcall at synthetic guest address `0x7ffe_0f38`.
   - Uses the existing `CrtState.time_origin` monotonic clock, matching the
     existing `WINMM!timeGetTime` clock source.
   - Added a regression test for registration, ABI, return type and monotonicity.

2. `USER32!MessageBoxExA`
   - Added `InternalProvider::UserMessageBoxExA`.
   - Registered as five-argument stdcall at `0x7ffe_0430`.
   - Shares the existing guest-string logging/neutral IDOK behaviour with
     `MessageBoxA`; the fifth `dwLanguageId` argument is accepted by the
     declared ABI and does not change the dialog result.
   - Added a regression test for exact five-argument stdcall registration.

3. The existing provider-registry disjoint-address test remains in the shadow
   copy and includes both new addresses through the registration functions.

## Important limitations / validation status

- The shadow file is included from `runtime/src/main.rs` behind `#[cfg(test)]`
  and an explicit `#[path]` attribute. This makes it compile as an isolated test
  module while keeping it out of normal/release executable builds.
- The copied file has not been run through rustfmt, compiled, or tested in this
  environment. The tests are authored but not validated.
- The zero-argument GetTickCount test checks monotonicity, not deterministic
  fixed values. The clock naturally advances with elapsed runtime time.
- MessageBoxExA currently uses the same noninteractive diagnostic behaviour as
  MessageBoxA. It logs the text/caption and returns IDOK (1); it does not display
  a host dialog. The fifth argument is accepted but unused.
- The shadow discovery bypass remains a separate concern in `cpu.rs`; this
  copy does not silently alter CPU execution or production module wiring.

## Validation plan

From the shadow branch, after reviewing the file:

1. Run `cargo fmt --manifest-path runtime/Cargo.toml -- --check`.
2. Run `cargo test --manifest-path runtime/Cargo.toml dispatch_discovery::tests::get_tick_count_uses_monotonic_runtime_clock_and_zero_arg_stdcall`.
3. Run `cargo test --manifest-path runtime/Cargo.toml dispatch_discovery::tests::message_box_ex_a_has_five_argument_stdcall_registration`.
4. Run `cargo test --manifest-path runtime/Cargo.toml dispatch_discovery::tests::bootstrap_provider_registries_have_disjoint_addresses`.
5. Run the full `cargo test --manifest-path runtime/Cargo.toml` suite.
6. Review the diff against production `dispatch.rs`.
7. Only then decide whether to port the changes into production dispatch.

## Latest isolation improvement

Commit `52650f6919fa14c2ef323d90c454d4ce39d865e3` adds the shadow file to the
`main.rs` module tree only under `#[cfg(test)]`. This allows Cargo's test build to
type-check and run its tests without adding the shadow provider implementation to
the release/retail executable. The test build is still unverified until the user
runs the commands above.

## Retail discovery follow-up

After an explicitly reviewed integration, run the existing retail experiment with
`RECOIL_DISCOVERY_MODE=1`. Keep the unresolved-import inventory separate from
provider-registration failures. A discovery stub returning zero is synthetic
and must not be treated as a successful API implementation.

## Branch safety

- Never touch `main`.
- Keep this work on `work/discovery-shadow` until explicit integration.
- Preserve user changes; no reset, rebase, or force push.
- No CI before 2027-01-01.
- Commit messages end with `[skip ci]`.


## User validation result and repair — 2026-12-25

The first local validation attempt reported:
- `cargo fmt --check` failed on three formatting regions in the shadow file.
- The shadow-focused tests compiled; 89 passed and the GetTickCount invocation test
  failed with `InvalidReturnAddress` because its synthetic call frame used a zero
  return address. Production dispatch correctly rejects that invalid frame.
- The subsequent full-suite output was not a clean pass and must not be described
  as one.

Repairs committed:
- `60eb5b3592c83876c743efe7847b42bb49f0b4a0` gives the test a non-zero synthetic
  return address and formats the affected assertions/frame.
- `7b7525d342cc1363db2b5296cefa312801de0ee6` formats the elapsed-clock return arm.

Re-run formatting, focused tests, then full tests. The retail probe's
`MessageBoxExA` failure is separate: the latest probe used the production runtime
and reports `ProviderNotRegistered`. The shadow provider file is test-only and
does not affect the release probe. Do not claim the probe is fixed by these
shadow test repairs; production integration remains a separate reviewed step.


## Additional known message-loop gaps implemented in shadow — 2026-12-25

The user asked to implement the remaining concrete gaps already identified in
the earlier startup-loop audit. The following changes are now in the shadow
dispatcher:

1. `GetMessageA` now returns zero when it removes a `WM_QUIT` record, while
   still copying the MSG fields to guest memory. Ordinary dequeued messages and
   `PeekMessageA` retain nonzero success semantics.
2. `TranslateMessage` is no longer an unconditional zero-return stub. It
   translates a conservative ASCII-compatible subset of `WM_KEYDOWN` and
   `WM_SYSKEYDOWN` virtual keys into queued `WM_CHAR` messages, preserving
   the original lParam. Unsupported keys/messages return zero without queuing.
3. Added tests for WM_QUIT return/removal and ASCII WM_CHAR generation.
4. Corrected the exact rustfmt layout previously reported for the shared
   `timeGetTime/GetTickCount` provider expression.

Commits:
- `5bd5334ed3edca82980c1a60d28730e00c5903af` — implement GetMessage/TranslateMessage semantics.
- `6aed6c389becc3ada60b6ab6ef08bed699d3a47b` — add message-loop regression tests.
- `12ba540d6b2dc6a1d6f6a628e3da8d029a370ef3` — correct rustfmt clock layout.

Known boundaries that are not honestly implementable as isolated provider
stubs without changing runtime architecture or obtaining new retail evidence:
- Empty-queue blocking GetMessage / WaitMessage needs a persistent guest session,
  a host event source, and a wake/resume contract. Returning a fabricated message
  or spinning would be incorrect.
- Real DirectInput keyboard/mouse state needs a host input backend and lifecycle
  bridge. The existing headless provider intentionally returns neutral state.
- Direct3D/D3D6/GPU rendering is not present in this dispatcher. Earlier audit
  found no Direct3D provider boundary and no evidence yet that the retail path
  reached a Direct3D call. First trace actual DirectDraw/D3D calls after the
  message-loop and startup path advances; do not invent a D3D API surface.
- DirectDraw unsupported flags/ROP variants must be implemented only against
  observed call flags and the retail pixel semantics. Existing known partial
  cases include Blt/BltFast colour-key/ROP support; broad acceptance of unknown
  flags would conceal real incompatibilities.
- The latest retail probe's `MessageBoxExA` failure still needs production
  integration. The shadow implementation is not linked into release builds.

Validation: user-provided output from the prior checkpoint reports 90/90
shadow tests and 729/729 full runtime tests passing, but rustfmt failed on the
clock expression. The three commits above were made after that output and have
not yet been run through rustfmt or tests. Do not claim these new tests pass
until the user reruns validation.


## Production-path provider port — 2026-12-25

The two providers that were validated in the shadow copy have now also been
ported into the production dispatcher **on this isolated branch**
(`runtime/src/dispatch.rs`). This is not a merge into `runtime/v0-bootstrap`.

Changes in production dispatch:
- Added `InternalProvider::KernelGetTickCount`, registered as KERNEL32
  zero-argument stdcall at `0x7ffe_0f38`, returning elapsed monotonic milliseconds
  from the existing `CrtState.time_origin`.
- Added `InternalProvider::UserMessageBoxExA`, registered as USER32 five-argument
  stdcall at `0x7ffe_0430`. It shares the existing diagnostic MessageBox
  behaviour: read guest text/caption, log them, return IDOK (1). It is not a
  host-visible dialog.
- Added production-dispatch regression tests for GetTickCount ABI/monotonicity
  and MessageBoxExA's exact five-argument stdcall registration.
- The existing production provider-address disjointness test includes both
  registration functions and will detect collisions.

Commit: `29a2f334a78dce1f8c64f101b00624925a690db7`.

This changes the release dispatcher on `work/discovery-shadow`; unlike the
test-only shadow copy, these two registrations are now in the normal runtime
path when this branch is built. The CPU's `RECOIL_DISCOVERY_MODE` bypass remains
a separate diagnostic mechanism and must not be confused with dispatcher
selection.

Validation is pending. Run formatting, the two new focused production tests,
the production address-disjointness test, the full runtime suite, and release
build before running the retail experiment. Do not claim the retail blocker is
cleared until the probe demonstrates it advances past the prior
`MessageBoxExA` call.


## Opt-in release dispatcher wiring — 2026-12-25

The discovery dispatcher can now be selected by a dedicated Cargo feature on
`work/discovery-shadow`. This is the first actual retail-executable trial path;
previously the module was only included by `#[cfg(test)]`.

Implementation:
- `runtime/Cargo.toml`: added opt-in feature `discovery-dispatch` (not default).
- `runtime/src/main.rs`: normal builds use `mod dispatch`; builds with
  `--features discovery-dispatch` bind the module name `dispatch` to
  `dispatch_discovery.rs`. CPU/runtime code continues using the same
  `super::dispatch` API surface, so this swaps the implementation at compile
  time without duplicating CPU dispatch logic.
- `runtime/tools/recoil_level1_experiment.fish`: now refuses to run unless the
  checked-out branch is `work/discovery-shadow`; builds and runs with
  `--features discovery-dispatch`. It still sets `RECOIL_DISCOVERY_MODE=1`
  for the CPU's separate unresolved-import bypass. These are two distinct
  mechanisms: Cargo feature selects the provider implementation; environment
  variable enables the diagnostic bypass for imports that remain unresolved.

The production `dispatch.rs` already contains the individually ported
`GetTickCount` and `MessageBoxExA` providers. The feature-selected shadow
dispatcher contains the broader experimental provider set, including the
message-loop improvements.

Commits:
- `c4df4c6da098599a356b722ae469313b2fb7c782` — add feature.
- `4a67d6dbe0abfc74bd3d09548581a9bb1d5f00cf` — select dispatcher module.
- `83bd430eeb949d0b746a9bf971e1ce3a58fbb48a` — experiment script uses shadow feature.

Validation has not yet been run after these wiring changes. The script performs
format check, test suite, release build with the feature, and retail probe.
Do not claim the shadow release build or retail execution succeeded until the
user supplies the resulting logs. The experiment script is now explicitly
branch-gated to `work/discovery-shadow`; it no longer insists on
`runtime/v0-bootstrap`.


## Positive-vibes discovery instrumentation — 2026-12-25

The experiment script now also enables `RECOIL_API_TRACE=1` and writes two
additional sections to `05-level1-analysis.txt`:
- every invoked API call with return address and argument values;
- unique API identities with invocation counts.

This is intentionally broader than the unresolved-import bypass inventory.
It lets us distinguish APIs actually reached from imports merely present in
the PE tables, and gives evidence for ABI/return-value decisions.

We are not adding guessed providers with guessed argument counts or calling
conventions. The current bypass only accepts the explicitly registered
zero-argument cdecl trap. Relaxing that guard without reliable ABI evidence can
corrupt ESP and make later traces meaningless. Unknown imports will be recorded;
then we can add provisional providers in isolated, clearly marked batches when
the call ABI is established from import metadata, exports, disassembly, or
observed stack behaviour.

Latest instrumentation commit: `7698fe577363af9814d952c5eb18d91fc7e9800b`.


## Continue-until-fatal discovery mode — 2026-12-25

The CPU now supports an additional opt-in diagnostic policy:
`RECOIL_DISCOVERY_CONTINUE_ON_PROVIDER_ERROR=1`. It is effective only alongside
`RECOIL_DISCOVERY_MODE=1`.

Behavior:
- Unresolved imports still use the existing synthetic zero-argument cdecl trap
  and return zero. The bypass log now also records up to eight readable raw
  stack dwords at the argument base. This is observational only; it does not
  claim those words are correctly decoded arguments.
- If a *registered provider* returns a `DispatchError`, discovery mode logs a
  `DISCOVERY_PROVIDER_ERROR_BYPASS` record and synthesizes EAX=0, then continues
  using the provider's already-declared calling convention and cleanup count.
- With the continuation variable absent, provider errors remain fatal as before.
- CPU instruction faults, invalid memory accesses outside a provider, invalid
  control flow, and other emulator fatal errors are not swallowed. The probe
  still has the configured instruction and wall-clock safety limits.

This is intentionally a permissive experiment, not a correctness claim. A
neutral zero can be semantically wrong and may lead to later guest corruption;
the trace preserves the original error so we can identify the first divergence.
It is safer than fabricating a calling convention or stack cleanup for an
unknown import.

The retail experiment script now enables this policy, prints it in preflight,
and includes both unresolved-import bypasses and provider-error bypasses in the
analysis inventory.

Commits:
- `cab145be1dd94c4fe67bf44111a8c0a07b084574` — provider-error continuation.
- `57fbb6754b674cf5b125ee8d59c86470f12725c1` — experiment script enables it.

Validation has not yet been run after these changes. Run the script's full
validation/build/probe sequence before interpreting any retail trace.


## Latest crash and next repair loop — 2026-12-25

User's latest retail experiment evidence directory:
`/home/jaspreets/recoil-level1-experiment-20261225-180233`.

The probe advanced beyond the earlier `GetTickCount` stop and reached 674,575
instructions, then exited with status 1:
`guest address 0x000d90de is below image base`.
Final registers in the supplied output: EIP `0x000d90de`, EAX
`0x7fffeca8`, ESP `0x7fffec54`, EBP `0x7fffecb4`.

The last API activity included `UnregisterClassA`, `InterlockedDecrement`,
critical-section and TLS operations. This suggests a possible cleanup path but
does not prove normal MFC teardown. The run does not prove gameplay or a
rendered Level 1 scene.

### Required next repair

The supplied log does not identify the control-transfer instruction that
generated `0x000d90de`. Add bounded control-transfer provenance to the CPU
interpreter before changing guest mappings or synthesizing a target:
previous EIP, instruction bytes, transfer kind, target, pre/post ESP, bounded
stack snapshot and key registers. Capture only on rejected/out-of-range control
flow. If available, correlate with the most recent synthetic provider return.

Then repair the actual source of the invalid target and add a regression test.
Do not map low addresses executable or blindly skip the fault. Keep unresolved
import ABI/stack cleanup fail-closed.

### Handoff

The canonical next-chat instructions were updated in commit
`086e33887461dd6a3104873c7bc6f0ed3f6860fa`. That update records the observed
failure, what remains unknown, the diagnostic implementation task, validation
requirements, and the repeat-until-fatal-changes workflow.

This handoff append itself does not claim any source repair or post-change
validation. No new CPU source change has yet been committed for this crash.


## Fatal guest-fetch provenance instrumentation — 2026-12-25

Implemented on `work/discovery-shadow` in commit
`83bfa8f82f2789847f2062df0d20af18a83ffd32`.

The CPU now remembers the start EIP of the most recently completed guest
instruction. If an instruction step fails without a pending architectural guest
fault and `RECOIL_DISCOVERY_MODE` is enabled, it emits a bounded
`DISCOVERY_FATAL_CONTROL_FLOW` diagnostic containing:
- rejected/current EIP;
- previous completed instruction EIP;
- up to 15 bytes from the previous executable instruction location (or
  `unavailable` if the range cannot be read);
- EAX, ECX, EDX, EBP and ESP;
- the original fatal error.

A regression test executes a relative JMP to an address below the image base,
checks that the branch commits, then checks that the next fetch fails closed
while preserving the predecessor EIP. No low memory is mapped and no invalid
target is skipped.

This is a first diagnostic slice, not a root-cause repair yet. It identifies
the immediately preceding instruction but does not yet classify RET versus
indirect CALL/JMP, capture stack words, or establish whether a prior synthetic
provider return caused the corruption. Those are follow-up enhancements if the
new retail trace needs them.

Validation has not yet been run after this source change. Run formatting,
the focused regression test, full runtime tests, and a release build with
`--features discovery-dispatch`. Then rerun the retail experiment and inspect
`DISCOVERY_FATAL_CONTROL_FLOW` before deciding on the underlying fix.


## Architectural fault and exception-delivery provenance — 2026-12-25

The next diagnostic gap is now covered in the CPU on this branch.

Commit `a61b9f86b7225023a57c7f2ca3937f0761e1abb7` extends discovery diagnostics across both `step_inner()` failure paths:

- Ordinary fatal interpreter/fetch errors retain `DISCOVERY_FATAL_CONTROL_FLOW` and now include a bounded stack snapshot.
- Architectural faults emit `DISCOVERY_GUEST_FAULT` before delivery, recording the original fault class/vector/error code, faulting EIP, previous completed instruction EIP and bytes, key registers, and stack words.
- Each failed delivery attempt emits a separate `DISCOVERY_EXCEPTION_DELIVERY_FAILURE`, retaining the original fault and EIP while identifying the attempted vector, any second fault, and delivery error.
- Stack capture is read-only and best-effort. It samples four dwords below ESP and four from ESP onward through checked `GuestMemory::read_u32`; unmapped words and address overflow are recorded rather than mapped or faulted in.

Regression coverage was added in commits:
- `470a0ee9883a1c9d5091a59abb4876906ea8a13a` — bounded stack snapshot and failed exception-delivery path.
- `78d029d965edbf5d12464c3e7ff0d25d4d48cac5` — correct the stack-overflow fixture.

The failed-delivery test uses UD2 with the default empty IDT and expects the existing #UD → delivery #GP → #DF → triple-fault failure sequence. It does not relax exception delivery or fabricate a target. The stack snapshot test checks a known stack word and overflow handling.

**Validation is pending.** These commits were authored through the GitHub repository interface; no local Cargo output is available here. Do not claim formatting, focused tests, full tests, release build, or retail probe passed until fresh local logs are supplied.

### Required next evidence

The archive `20261225-180233` is still required to correlate the new records with the actual retail failure. Preserve the complete `04-level1-probe.log`, `recoil-frame.ppm`, and all companion trace files. The address `0x000d90de` remains unexplained; do not map it, skip it, or synthesize a return target. First determine whether the new trace shows a RET, indirect transfer, exception delivery failure, or a corrupted stack value.


## DeepSeek retail Level 1 investigation — 2026-12-25

### Evidence and result

DeepSeek ran `runtime/tools/recoil_level1_experiment.fish`; evidence directory:
`/home/jaspreets/recoil-level1-experiment-20261225-190011`.

The probe reached 25,915,349 guest instructions and stopped with exit status 1:
`EIP=0x000d90de`, `ESP=0x7fffec38`, `EBP=0x7fffec98`,
`guest address 0x000d90de is below image base`.

This is not a Level 1 boot. The framebuffer was not inspected in the supplied session, so no rendered scene is claimed.

### Invalid EIP is an unresolved IAT import during cleanup

The final transfer is `0x004b2d58: ff d6` (`call esi`). ESI is loaded from IAT slot `0x004cc008`, confirmed by parsing the primary executable's IAT as `ADVAPI32.dll!RegCreateKeyExA`. Because that import is not bound, the slot contains raw hint/name RVA `0x000d90de`. The CPU correctly rejects the below-image-base target. Do not map this RVA or synthesize a return.

The call is in `0x004b2bf0`, a registry save routine reached through `0x00407e00` from cleanup `0x0042e930`. The cleanup path follows the video-init error; the registry failure is secondary.

Exact IAT:
- `0x4cc000` GetUserNameA
- `0x4cc004` RegCloseKey
- `0x4cc008` RegCreateKeyExA
- `0x4cc00c` RegOpenKeyExA
- `0x4cc010` RegQueryValueExA
- `0x4cc014` RegSetValueExA

Registry routine ABI observed from disassembly:
- RegOpenKeyExA: opens HKCU/HKLM with access mask `0x20019`.
- RegCreateKeyExA: nine arguments, stdcall; called with desired access `0x20006`, output handle pointer and disposition pointer.
- RegQueryValueExA: six arguments, stdcall; called twice per value (size/data pattern).
- RegSetValueExA: six arguments, stdcall.
- RegCloseKey closes both keys.
- Registry linked-list head at `0x56bcd0`; node fields observed at offsets 0, +8, +0xc, +0x10, +0x14, +0x18.

Existing RegOpenKeyExA reports key-not-found, which drives the create path. Implement real, internally consistent guest registry semantics and output pointers only if these calls remain on the corrected successful path. Do not hide the error with a generic discovery bypass.

### Primary boot blocker: two video initialisations

The runner currently injects `0x68,0x9c55@0x004f3e70`. The trace shows two calls into video initialization:

- `0x68 -> 0x430740 -> 0x42e490 -> 0x442c10 -> 0x42e220 -> 0x42e330 -> 0x4a75f0`.
- `0x9c55 -> 0x431270 -> 0x42e4d0 -> 0x42e490 -> 0x442c10 -> 0x42e220 -> 0x42e330 -> 0x4a75f0`.

The first call sets `ds:0x632154=1`. The second `0x4a75f0` returns `0x5a560001` because that state is already set; retail then displays `Failed to initalize video device.`

The legitimate teardown routine `0x42e430` includes `0x4a7740`, which resets `ds:0x632154`. Do not write that state or call teardown artificially. Establish whether the injected sequence is wrong or whether a legitimate teardown should occur between these screen transitions.

Other callsites to inspect:
- `0x42e4d0`: `0x43087c`, `0x430ee3`, `0x431a6c`, and six campaign handlers `0x431270..0x431310`.
- `0x4a7740`: `0x419a3d`, `0x42e478` (teardown), `0x430d14`, `0x431f38`, `0x443ab8`, `0x4a7690` (error path).

`0x42e4d0` calls `0x42e490), stores arg3 at manager+0x14c, then dispatches `0x4177d0(arg2)` when arg2 != 0, otherwise `0x417770(0x4f0cc0,arg1,arg4)`. Command table at `0x4d0c10` maps `0x68 -> 0x430740`, `0x9c55 -> 0x431270`; other campaign handlers pass arg1 values 1..6.

### DeepSeek source work and validation

The uploaded session snapshot shows work in `runtime/src/dispatch_discovery.rs`:
- DirectDraw surface interface ownership/version tracking.
- IDirectDrawClipper provider, including vtable/refcount and surface SetClipper/GetClipper behavior.
- KERNEL32 GetCurrentDirectoryA provider, resolving the prior current-directory loop.
- The session snapshot showed the file modified with approximately 1,152 additions and 108 deletions; the user reports these changes have since been pushed. Confirm exact commit(s) and clean/dirty state on the branch before changing anything further.

The session reports `cargo fmt --check` and `cargo test --all-targets` at 740 passed / 0 failed as the latest baseline. No tests/build were rerun after the subsequent disassembly/route analysis. Revalidate current HEAD before another retail probe.

The runner reports `AVI_STREAM_OPEN_UNAVAILABLE` for `zipperlogo.avi` and `intro_01.avi`; keep this separate from the double-video-init issue. The session also lists untracked `recoil-boot-logs/20261225-130112.zip` and `recoil-boot-logs/20261225-130112/`; preserve these.

### Immediate work order

1. Verify pushed branch HEAD, upstream, worktree, commits and preserved evidence.
2. Reconstruct initial screen/event state and legitimate command flow. Inspect `0x430770`, `0x430d14`, `0x430ee3`, `0x431f38`, `0x431a6c`; compare call/teardown ordering.
3. Validate a route that invokes video initialization once. Do not reset zVideo state manually, force screen state, or synthesize guest transitions.
4. Add regression tests for the route/lifecycle fix and rerun the exact probe.
5. Implement registry APIs with correct ABI/state only if still reached after the video route is fixed.
6. Inspect framebuffer and prove actual Level 1 rendering/interaction before claiming boot success.

Use `NEXT_CHAT_PROMPT.md` as the concise continuation entry point. Keep all work on `work/discovery-shadow`; never touch `main`, no reset/rebase/force push, no CI before 2027-01-01, and every commit message must end `[skip ci]`.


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


## Retail command/video lifecycle disassembly audit — 2026-12-25

### Source inspected

Inspected the uploaded retail executable directly (SHA-256
`22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`)
with PE32/i386 disassembly. No executable bytes were modified.

The common screen-manager route is confirmed:

- `0x42e4d0` calls `0x42e490` unconditionally before dispatching through
  `0x4177d0` (when arg2 is nonzero) or `0x417770` (when arg2 is zero).
- `0x42e490` calls `0x442c10`, then `0x417640`.
- `0x442c10` invokes a virtual method at vtable offset `+0xac`. On success
  it marks manager fields at `+0xd0/+0xd4` and calls `0x443160`; on failure
  it takes the alternate virtual-method path. This is a real manager lifecycle
  transition, not a direct call to the video API by the command wrapper.
- `0x4a75f0` checks global `0x632154`. If already nonzero it returns
  `0x5a560001`. Otherwise it performs the video-device setup and sets
  `0x632154=1`. `0x4a7740` is the corresponding teardown: if the flag is
  set, it clears it and calls the video shutdown import.

### The two observed retail entry routes

- The first observed route reaches `0x42e4d0` from `0x430ee3`. The caller
  at `0x430d80` has already performed substantial screen/menu setup and
  passes four stack arguments to the common manager function.
- The second route is the campaign command handler at `0x431270`, reached
  from command `0x9c55`. It loads the campaign object's field at `+0x1d8`,
  sets `ECX=0x004f3ca8`, pushes `1,0,1,field` (right-to-left ABI order),
  and calls `0x42e4d0`. The adjacent handlers `0x431290..0x431310`
  dispatch campaign choices 2 through 6 through the same common function.
- The campaign handler's call is therefore not a random duplicate API call:
  it is a second legitimate retail screen-manager route. The unresolved
  question is why the manager's video ownership/lifecycle is still active when
  this second route reaches `0x4a75f0`.

### Important correction / do not overfit

The disassembly confirms the two callsites and the one-bit video lifecycle
guard, but it does **not** establish that the injection timing alone is wrong,
nor that `0x42e430` should be called between these screens. The teardown
routine is only valid when the owning screen/manager is actually leaving the
video-backed lifecycle. Do not insert a synthetic teardown, clear
`0x632154`, or suppress the second `0x4a75f0` call.

### Next implementation-grade evidence

Add narrowly scoped trace points (or extract existing trace records) for both
calls to `0x42e4d0` and their nested manager transitions, recording:

- caller return EIP and all four stack arguments at `0x42e4d0`;
- manager object and the active/pending screen state before and after
  `0x42e490` / `0x442c10`;
- the virtual method target at vtable offset `+0xac` and its return value;
- entry/exit of the real teardown route `0x42e430` and whether it is reached
  between the two command routes;
- `0x632154` immediately before and after each `0x4a75f0` call.

Use this to determine whether the first manager transition should complete
through a retail teardown, whether the injected second command is being sent
before a required callback, or whether the guest's manager/vtable state is
wrong. Keep the message-queue audit separate: the current probe's command
gating checks active screen object and an empty pending-event queue, but that
alone does not prove all screen initialization callbacks have completed.

No source behaviour was changed in this audit. The previous framebuffer
capture-order fix remains unvalidated locally. Preserve all probe evidence and
the existing branch/CI guardrails.


## Bounded lifecycle instrumentation added — 2026-12-25

Added observational-only trace records in `runtime/src/cpu.rs` at the retail
manager/video lifecycle boundaries identified by the binary audit:

- `RETAIL_SCREEN_MANAGER_CALL`: caller return EIP, manager pointer, all four
  stack arguments, active screen index, pending-event state, and video-active
  flag at `0x42e4d0`.
- `RETAIL_SCREEN_MANAGER_AFTER_COMMON`: state after the common
  `0x42e490` call.
- `RETAIL_SCREEN_MANAGER_VCALL` / `_RETURN`: manager vtable, target at
  slot `+0xac`, argument, and return value around `0x442c10`.
- `RETAIL_VIDEO_INIT_ENTER` / `_STATE`: arguments, owner, and lifecycle
  flag around `0x4a75f0`.
- `RETAIL_VIDEO_TEARDOWN_ENTER` / `_STATE`: caller, owner, and lifecycle
  flag around `0x4a7740`.

The records use checked guest reads through the existing diagnostic read
helper. They do not write guest state, alter dispatch, skip calls, or change
video lifecycle behaviour.

Commit: `091193211026338699aac5b286d7091bead25f07`
(`debug: trace retail screen and video lifecycle [skip ci]`).

**Validation is pending.** Run formatting policy check, focused tests, the
full test suite and release build before another retail probe. The probe should
then preserve the full output and framebuffer. Inspect the new trace records
to identify whether the first screen route reaches a legitimate teardown or
whether the second command is dispatched while the first screen still owns
the video device. Do not treat the added logs as evidence of a lifecycle fix.

## Fast experimental launch script — 2026-12-25

Added `runtime/tools/recoil_launch.fish` for the user's requested
"build and launch, don't run tests first" workflow. It refuses to run outside
`work/discovery-shadow`, checks the retail executable and MFC/CRT DLL paths,
builds the isolated `discovery-dispatch` release target, then runs the existing
retail command-sequence probe with the lifecycle traces and framebuffer output
enabled. It writes preflight, build, probe, and framebuffer evidence under
`~/recoil-launch-<timestamp>/`.

This script deliberately skips `cargo test` and formatting checks, as requested.
It does **not** skip compilation. It does not modify the retail executable,
does not launch via Wine, and does not claim playable gameplay. Use:

```fish
cd ~/Desktop/HW/reco-recomp
fish runtime/tools/recoil_launch.fish
```

Commit: `2abef5b4acdccc3d6770a959ce2e368cd22ce5d6`.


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

## Strict Game → Start reaches the retail main menu

The previous two-command probe delivered `0x9c55` after retail had removed the
Campaigns menu and initialized video through Game → Start. The ensuing video
failure triggered normal teardown before the unbound `RegCreateKeyExA` call.
The launcher now sends only `0x68` by default and disables discovery bypasses.

MFC calls `USER32!wsprintfA` at `0x5f409d12` with `Afx:%x:%x`.
The discovery provider uses two fixed cdecl arguments and reads the remaining
arguments from the guest stack. Retail registered `afx:400000:83` after this
change. The lifecycle traces now read arguments from the correct stack offsets
at entry and before the relevant call instructions.

Strict evidence is in `/tmp/recoil-start-strict-3` and
`/tmp/recoil-start-render-1`. The 36M and 100M runs both captured the
640×480 retail main menu with 95,946 non-black pixels. Retail pushed screen
`0x004edc58`, its callback `0x00415220` returned 1, and the captured menu
offers New Game. Both runs stopped at their instruction budgets. The AVI
stream provider still reports unavailable and the retail intro advances.

An experimental client click at (355, 105) sent ordinary mouse move, down,
and up messages to the retail window after the main menu became active. All
three reached its MFC WndProc. The 45M run retained the same menu and pixel
count. Evidence is in `/tmp/recoil-start-click-1`. Check the retail menu's
DirectInput polling and coordinate handling before implementing input replay.

## New Game and first Mission 1 asset open

The retail mouse poll at `0x00470419` requests the 16-byte DirectInput mouse
state. Relative movement and left-button transitions through that provider
select New Game on screen `0x004edc58`. The next screen is `0x004f32c8`.
Its initial render hit `DDBLT_KEYSRC` at `0x004a6b0a`. The software blit now
preserves destination pixels when the source pixel matches its configured
color key. The follow-up capture shows the New Game name and difficulty
controls in `/tmp/recoil-di-keyblt-1/recoil-frame.ppm`.

Reproduce the Start selection with the local retail installation.

```fish
env RECOIL_REPLAY_KEYS='0x13@0x004f32c8;0x12@0x004f32c8;0x2e@0x004f32c8' \
    RECOIL_REPLAY_MOUSE='27,-124,0@0x004edc58;0,0,1@0x004edc58;0,0,0@0x004edc58;75,248,0@0x004f32c8;0,0,0@0x004f32c8;0,0,1@0x004f32c8;0,0,0@0x004f32c8' \
    RECOIL_FILE_TRACE=1 RECOIL_LAUNCH_STEPS=240000000 \
    fish runtime/tools/recoil_launch.fish
```

Keyboard replay feeds bounded key transitions through the acquired keyboard's
buffered reads. Mouse replay feeds input through its acquired device state.
Both use the current screen and drained queue as readiness checks. Launches
separate writable guest files into each evidence directory by default.

`/tmp/recoil-new-game-start-1` records six keyboard transitions followed by the
Start click and a successful open of retail `zbd\m1\zrdr.zbd`. This 48M
instruction run ended at `0x0048e4ea` with a black primary framebuffer.
The release build and six focused test instances passed. Mission rendering
and gameplay still need verification.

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

## Tank descent and ground contact after 0661a4c

Reused DeepSeek's opt-in trace at `/tmp/opencode/cam-probe5/03-probe.log`.
The player remains at X=2222.1, Z=1294.2 for 11 updates. At
`0x0042c079` its Y decreases by 0.625 each update, from 3.275 to
−2.975, with vertical velocity −5 and dt=0.125. Ten camera samples
at `0x00479ce0` match tank Y + 4. Mission 1 archive node `g15`
(model 517, material 208) has bounds covering that X/Z at Y≈0,
consistent with descent below the rendered water plane. This does
not establish the expected solid collision height.

The routine called at `0x0042c084` returns 1, but the post-call
trace records zero candidate counts in all 77 sampled contact slots.
The selected normals seen by the response at `0x0042c420` are zero.
The saved trace asserts the descent and the missing contacts but
does not identify a wrongly rejected collision triangle or an
emulation discrepancy. No runtime change, new regression test or
gameplay replay was made. The saved frame retains the pale band at
(319,175), RGB (173,195,165). Existing DeepSeek code and evidence
were preserved.

## Collision grid lookup after a84fde9

The existing trace and one baseline replay identify where the sampled
lookup goes wrong. Retail `0x0042cf90` calls `0x004444b0` to gather
geometry, then `0x004290f0` selects a contact from each result list.
The grid routine calls MSVCRT floor before converting each result to
an integer. The native CRT helper executes FRNDINT at `0x78034b26`.
The runtime rounded to nearest regardless of guest RC. At the recorded
position this sent all seven queries in each of two traced updates to
cell (9,12), which supplied `g326` and `g832`. Their archive bounds
exclude the queries. Floor yields (8,11). FRNDINT now uses the same
guest rounding calculation as FIST/FISTP.

Offline face intersection checks on nearby archive meshes found water
at Y=0 and a surface at Y=−1.8 at positive control points. Six
reconstructed sample pairs, including the tank center, miss both
meshes. The old probe logs X one sample ahead of Z. Pairing each
logged X with the following Z corrects those six pairs. The available
evidence does not establish a solid support height at the spawn or
that corrected lookup restores contacts.

All 42 targeted x87 tests passed. Native x86 agreed on the 16 rounding
cases, including both grid coordinates. The only replay reached the
configured gameplay boundary before the fix. It logged 105 empty
contact slots, last sampled tank Y=−5.475 and camera Y=−1.475. The
saved frame still shows the pale band at (319,175), RGB (173,195,165).
Temporary probes were removed. Logs and local checks are under
`/tmp/recoil-ground-audit`. Post-fix contact and frame validation
was outside the one-replay limit.

## Mission 1 post-fix validation at 9b491fa

Ran the same six-update Mission 1 replay with `RECOIL_CAM_PROBE=1`
and the same temporary collision lookup trace. The run exited 0 at
`0x0042f82e`. All 14 traced queries switched from cell (9,12) to
(8,11). The corrected cell supplied 20 and 22 nodes in the first
two samples, including `g15` and `g830`. All 105 sampled player
slots were populated (301 contact records), versus zero before.

After the initial drop, the player tank stabilized near Y=3.210 and
the chase camera near Y=7.835. The prior replay ended with player
Y=−5.475 and camera Y=−1.475. The inspected 640×480 frame shows
roadway and terrain in the former band region. Pixel (319,175)
changed from RGB (173,195,165) to (57,52,33).

The local frame and comparison are `ground-postfix-frame.png` and
`ground-postfix-comparison.log` under
`recoil-boot-logs/mission1-compositor-20261227/`. Raw replay evidence
is under `/tmp/recoil-ground-postfix/replay`. The temporary trace
was removed. Validation made no runtime changes.

## Interactive launcher after 44bf146

`runtime/tools/play_recoil.fish` saves local installation paths,
checks source and build input timestamps, and builds the optional
interactive feature as needed. It starts the existing guest loader
with a persistent writable guest directory and per-run logs.
SDL2 presents the primary DirectDraw surface. Host input drives
DirectInput, and the desktop menu uses guest menu resources and
normal WM_COMMAND delivery on clicks. The live path supplies
monotonic performance counters and elapsed-time Win32 timers.
The headless entry point and replay environment remain available.

On the local desktop the launcher opened a real window and displayed
Mission 1 with roadway in the former band region. The process had
no command injection or replay variables. Desktop close exited 0.
The exact one-command launch also opened a window using the saved
default configuration and reused the build. The first screenshot
is local at `recoil-boot-logs/mission1-compositor-20261227/interactive-launch-frame.png`.
The interactive input, DirectDraw and replay filter passed 23 tests.
Full manual controls and timing parity remain for player testing.

## Interactive Mission 1 performance after e8b9169

Measured 12 completed retail game frames at `0x0042f82e` per release
build after two warm-up frames, using the same real SDL X11 window
and menu replay. Replay input was used for benchmark setup only.
The benchmark counted game frames independently of SDL presents.

| Metric | Before | After |
| --- | --- | --- |
| FPS | 0.275 | 0.751 |
| Mean frame time | 3,635.5 ms | 1,331.8 ms |
| Frame time range | 3,516–3,788 ms | 1,239–1,445 ms |
| Guest instructions/sec | 2.989 million | 8.159 million |
| Guest instructions/frame | 10.866 million | 10.867 million |
| Timed guest execution | 37,847 ms | 13,302 ms |
| Framebuffer conversion | 3,488 ms | 1,614 ms |
| SDL presentation | 2,095 ms | 984 ms |
| Idle message waits | 0 ms | 0 ms |

Normal diagnostics were disabled. Disabled EIP tracing now avoids its
initial guest reads. Instruction fetches use stack arrays and reuse
the already-fetched opcode. Scalar reads and ordinary single-page
writes avoid allocations while retaining segment checks, paging,
debug traps and the full multi-page write validation path.

The baseline gprofng collector produced no PC samples. Release
ITIMER_PROF sampling during the optimized gameplay window placed
CPU instruction dispatch first, followed by executable reads and
framebuffer channel expansion. Fetch, mapped range checks and
ModR/M decode were also high in the sample counts. Remaining
dispatch samples include the loop and scheduler checks, so they
are not a direct measurement of trace overhead. SDL presentation
and idle waits were secondary. No timing, framebuffer or SDL code
was changed. 30 FPS would require roughly 326 million guest
instructions/sec at the observed instruction count per frame.

All 189 targeted interactive tests passed. The optimized capture retained the
tank, HUD and roadway with the pale band absent. Temporary probes
were removed. Local evidence is under `/tmp/recoil-perf` and
`interactive-perf-summary.log` and `interactive-perf-frame.png` in
the compositor evidence directory.

## Executable fetch after a39cd02

The single-byte executable fetch checks the current section and reads the
current backing byte directly. All error cases use the existing slow path.
This retains dynamic writes and section permission checks. No decode cache
was added because invalidation and permission semantics require further work.

The same 12-frame interactive Mission 1 replay measured 0.881 FPS,
1,135.5 ms/frame and 9.567 million guest instructions/sec, compared with
0.751 FPS, 1,331.8 ms/frame and 8.159 million instructions/sec at a39cd02.
Conversion took 1,283 ms, SDL presentation 650 ms, and guest execution
11,654 ms over the instrumented measurement window. Idle waits were zero.
All 189 targeted CPU, paging, x87, DirectDraw and input tests passed.
The replay reached the gameplay frame boundary. It did not separately
instrument collision contacts, so the collision fix is not reverified by
this measurement. Raw local evidence is in `/tmp/recoil-perf/next.log`.

## Hardware renderer feasibility after 435acf2

Retail software mode installs `0x00476cf0`; nonzero hardware mode installs
`0x00477b30`. The selector falls back when HWAPI or the enumerated driver
count is zero. The present provider returns E_NOINTERFACE for Direct3D2.
Retail queries that interface at `0x004a962d`, invokes its device enumeration
at `0x004a9664` and creates a device via vtable +0x20 at `0x004a9da1`.
Before that it creates a 16-bit DirectDraw surface at `0x004a9ccb` and
queries its interface at `0x004a9cfe`. Correct GUIDs, callback signatures,
capabilities, lifetime and driver choice must be verified in a hardware trace.

Earlier pcrecomp research at Git commits `0b6ecad` and `5388578` identifies
DirectDraw2 surfaces, Lock/Unlock, Blt/BltFast, GetDC, palettes, Flip and
backbuffer access, Direct3D2/Direct3DDevice2, texture GetHandle/Load, and
DrawPrimitive/DrawIndexedPrimitive. Its adapter accepts pretransformed
XYZRHW vertices, colors and up to two UV sets/stages, translates table fog,
and composes RGB565 2D overlays with 3D. These are adapter capabilities,
not a complete observed retail call list. Exact retail texture pixel formats,
vertex types, render states, texture stage usage and depth behavior remain
unverified. The software trace opens `texture6.zbd`; retail hardware mode
selects `rtextureN.zbd` according to available memory and fallback rules.

The 12-frame software benchmark averaged 10.87 million guest instructions
per frame at 0.881 FPS. Existing host PC samples identify interpreter
execution and executable fetch as major costs, plus framebuffer conversion.
They do not distinguish guest rasterization from guest simulation. The
fraction attributable to software rendering cannot be reliably estimated
from those host samples alone. A bounded guest EIP histogram over the same
frames would quantify this before a backend investment.

Pinned D7VK research at `907b318` found an IDirectDraw2-to-IDirect3D2
frontend backed by its bundled modified DXVK D3D9/Vulkan implementation.
It proxies DirectDraw to Wine or native Windows, rejects paletted textures
in the inspected D3D5 texture binding path, and requires checking stage and
GDI interaction. The checked-in Rust runtime runs guest x86 instructions
and HLE COM methods; a Windows x86 `ddraw.dll` cannot directly invoke its
native Linux GPU without a compatible host/process bridge. A prebuilt local
D7VK DLL is evidence only and is not a usable integration by itself.

The shortest viable validation is a separate 32-bit Windows/Wine harness
using the pinned D7VK and legitimately supplied game files. Capture retail
hardware enumeration, COM calls, vertex layouts, pixel formats, render
states, depth and overlay pixels. Then implement the smallest explicit
DirectDraw2/Direct3D2 guest-to-host bridge backed by a compatible translator,
including synchronized 2D surfaces and presentation. Keep capability
reporting gated until enumeration, texture upload, scene, HUD and fallback
fixtures pass. Verify the selected source versions and their license terms
before reuse or distribution. No backend or capability changes were made.

## Native D7VK build attempt after 98d0d4e

Fetched `WinterSnowfall/d7vk` commit
`73b8daf0afc884113c176c578d36f0c4c427a53a` and its pinned submodules
into `/tmp/recoil-d7vk-src`. This revision contains its modified DXVK
D3D9 and Vulkan implementation in the same tree. The root license is
zlib/libpng. Its `dxbc-spirv` subproject is MIT licensed. Preserve the
applicable notices and inspect the remaining subproject licenses before
redistribution. No third-party code or game assets were added to this repo.

The native Meson branch supplies Unix compatibility headers and SDL/XCB/
Wayland WSI, with a Vulkan core reusable in principle. D7VK's Direct3D2
frontend supports the legacy vertex variants and translates rendering to
its D3D9 bridge. However `ddraw_main.cpp` dynamically loads a Windows-style
DirectDraw proxy, and DirectDraw2 forwards surface creation, palettes,
clippers and capability queries to that object. Native compatibility shims
also leave several Win32 synchronization and GDI functions unimplemented.
A Rust integration needs x86 guest COM thunks and validated guest-memory
copies, native DirectDraw proxy objects backed by existing surfaces, host
Direct3D2/device/texture objects and callbacks, plus synchronized 2D/3D
presentation. Exact retail method, format and state coverage remains a
hardware-trace dependency. Hardware capabilities must stay disabled until
that contract works end to end.

Native proof attempt used Meson with DXGI, D3D8, D3D10 and D3D11 disabled.
The unmodified native configuration first failed because `d3d9_static`
receives shared-library `version` kwargs. In the temporary checkout only,
removed that kwargs and disabled a reference to the absent `d3d9_dll`,
then removed the undefined `d3d9_dep` assignment in the DirectDraw build.
After fetching the nested SPIR-V headers, Ninja successfully built Vulkan,
DXVK core, WSI, utility and shader-compiler static libraries. It stopped
compiling `ddraw_main.cpp` because `include/native/directx/d3dtypes.h`
requires `ddraw.h`, absent from the pinned native header bundle. The Linux
DirectDraw proxy and Win32 calls would still need implementation after the
header issue. No synthetic triangle was built or run. Full local logs are
`/tmp/recoil-d7vk-native-setup*.log` and
`/tmp/recoil-d7vk-native-build2.log`; temporary Meson edits are visible in
`git -C /tmp/recoil-d7vk-src diff`.

The shortest next proof is a small synthetic DirectDraw2/D3D2 harness
against the pinned Windows D7VK build under Wine, with original media checks
preserved for any later retail run. Establish the required calls and image
semantics there, then assess a native proxy and ABI bridge against that
contract. No runtime code or capability reporting changed in this audit.

## Direct3D2 prototype after b1db001

Direct3D hardware mode is the intended future renderer. The existing
GameZ software path remains the fallback. For the current Linux Rust
runtime the shorter route is an optional native Vulkan backend behind
its existing guest DirectDraw surfaces and a small Direct3D2 COM bridge.
The pinned D7VK/DXVK code remains useful source for API/state mappings,
but its DirectDraw frontend depends on a Windows-style proxy, native
headers are incomplete, and its D3D5 path rejects paletted textures.
Linking D7VK requires a separate proxy and ABI adapter as well as the
recorded native build repairs. Reassess its DXVK Vulkan core for reuse
before implementing a renderer, including zlib/MIT and other subproject
license obligations. No third-party code was incorporated here.

Added opt-in `d3d2-prototype` feature and `runtime/src/d3d2.rs`. It reads
D3DTLVERTEX position/RHW, ARGB diffuse/specular and UV fields and checks
triangle list/strip/fan and optional 16-bit index buffers through GuestIo.
It rejects unsupported layouts, invalid indices and wrapping guest ranges.
A surface snapshot uses the existing DirectDraw pixel-mask, pitch and
palette conversion, rejecting lost or locked surfaces. Both interfaces
return owned data for a later backend and are not connected to guest COM
or device enumeration. The existing provider continues to return
E_NOINTERFACE for Direct3D2 and reports no hardware device.

The prototype synthetic triangle test validates ABI decoding and index
rejection. The synthetic RGB565 test validates surface conversion and
pitch. These are memory and surface tests; no GPU rendering was performed.
All 61 targeted x87, DirectDraw, live-input and prototype tests passed.
The combined `interactive d3d2-prototype` release build succeeded. No
Mission 1 hardware replay was attempted because no GPU submission, COM
device or capability-gated enumeration exists yet.

Next implement a headless Vulkan synthetic draw with readback, then bridge
render targets and explicit synchronization to DirectDraw surfaces. Add
only verified Direct3D2/Device2 COM methods and enumeration once the draw,
texture formats, render state, depth and HUD composition pass fixtures.
Compare actual retail calls and frame output before exposing hardware mode.

## Offscreen GPU proof after 1d10bfe

Added the opt-in `d3d2-gpu-test` feature. It converts the prototype's
owned transformed vertices and optional 16-bit indices into an offscreen
EGL/GLES2 draw, then reads the RGBA pbuffer. The shader transforms screen
coordinates and RHW to clip coordinates and sends the diffuse color.
A targeted indexed synthetic triangle test checks a red interior pixel
and a black exterior pixel. Invalid dimensions, vertices and indices
are rejected before the native call. This is deliberately isolated from
COM, DirectDraw surfaces, the launcher and device enumeration.

The unprivileged sandbox used `llvmpipe`. A host desktop run with access
to `/dev/dri` used `AMD Radeon Graphics (radeonsi, renoir)` and passed
pixel readback on the GPU. All 62 targeted prototype, DirectDraw, x87
and live-input tests passed. The combined interactive/prototype/GPU-test
release build succeeded. No gameplay replay was run.

This short proof uses system EGL/GLES2 instead of the intended native
Vulkan or D7VK/DXVK backend. It does not implement textures, depth,
render states, blending, surface synchronization or guest COM calls.
Those and a production backend remain required before advertising
hardware support. D7VK reuse remains subject to the previous native
DirectDraw proxy and build blockers. Local test logs are
`/tmp/recoil-d3d2-gpu-host.log` and `/tmp/recoil-d3d2-gpu-all.log`.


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

Confirmed HEAD `1e21ce1`. The normal hardware launcher opened its SDL
window on the local desktop. Captured X11 startup showed the Game menu,
and 46 focused Direct3D, DirectDraw and live-input tests passed. The
existing `/tmp/recoil-capture-new` evidence includes changing final
window-input captures, though its last image is the New Game screen and
does not establish a visible Mission 1 frame.

A temporary local test build routed the established replay through the
interactive DirectInput provider. After using the hardware launcher to
build, the identical binary was run with the standard test-only replay.
It advanced through menu input, then stopped at `0x004a9b48` because
`recoil_d3d2_target_create` reported `EGL context creation failed (0x3002)`.
The local run log is `/tmp/recoil-presentation-direct/run.log`. It did
not reach GPU draws or the mission checkpoint, so this attempt cannot
compare mission pixels with the actual window. No frame or rendering
correction is claimed. Temporary source and launcher changes were
restored. The hardware executable built during this test contains those
temporary changes and must be rebuilt before normal use.

Next isolate which EGL creation or `eglMakeCurrent` call reports
`EGL_BAD_ACCESS`, including existing displays and thread/context ownership.
Then compare actual visible window pixels with both GPU and primary
captures during the same mission frame. Confirm keyboard, mouse and
movement after presentation works. No retail captures were committed.

## Hardware Mission 1 actual desktop validation

An X11 synthetic probe reproduced `EGL_BAD_ACCESS` at
`eglMakeCurrent` after presenting with the default SDL surface, then
created the same offscreen target successfully with SDL framebuffer
acceleration disabled. The hardware X11 launcher now requests an
unaccelerated window surface for both presentation modes. Wayland
retains its SDL framebuffer configuration. The EGL target preserves
the calling thread's previous EGL client API and binding across
creation and drawing, and target teardown leaves display lifetime
alone. The synthetic probe passed on X11 and Wayland with both SDL
presentation modes after the fix.

The deterministic X11 replay entered Island Storm using an isolated
local test binary. The normal release launcher then reproduced the
result with no replay or guest command injection. Reproduction with
local captures:

```fish
env SDL_VIDEODRIVER=x11 RECOIL_CAPTURE_DIR=/tmp/recoil-egl-normal \
    fish runtime/tools/play_recoil.fish --hardware
```

Select Game > Start, New Game, enter a player name, select Start and
wait through the loading screen. Space advances the intro camera. The
normal run rendered and read back 48 GPU scenes and closed with exit 0. Actual desktop captures showed the scripted dock
view, the player camera and the HUD. The nearby final framebuffer
capture shows the same composed gameplay, and GPU readback shows the
underlying 3D scene. These were asynchronous samples. Local evidence
is under `/tmp/recoil-egl-normal/` (`compare.png`, `mission-*.ppm`,
`window-*.ppm`, `gpu-*.ppm`) and `/tmp/recoil-egl-normal-state/` (log).
The earlier deterministic comparison is `/tmp/recoil-egl-cpu/compare.png`.
Keep the retail-derived captures local.

Release build and focused tests passed (37 D3D2, 9 DirectDraw, 1 live
input). The software launch configuration retains its existing SDL
renderer choice. Full Wayland gameplay and isolated tank displacement
were not verified. Menu blue background and briefing artwork fidelity
remain outside this fix.

## Hardware Mission 1 release performance on X11

The same player-camera replay was run on AMD Radeon Renoir with Mesa
radeonsi, confirmed by an offscreen EGL readback test on the desktop.
Each run measured 12 successful hardware scene-to-primary flips after
12 warm-up scenes. The profiling clock covers the interactive loop,
including conversion and SDL. GPU draw time is host submission time.
Synchronous readback includes the GPU work it waits for. “Guest” is
dispatch time after subtracting measured D3D2 and DirectDraw phases,
so it includes remaining provider work.

| Build | FPS | Frame ms | Guest ms | D3D2 submit ms | EGL target ms | Upload ms | Draw ms | Readback ms | RGB565 transfer ms | Flip ms | Window conversion ms | SDL ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 837b5a3 baseline | 2.268 | 440.93 | 352.36 | 13.22 | 2.91 | 22.47 | 0.72 | 0.59 | 0.65 | 0.11 | 36.21 | 10.77 |
| RGB565 and SDL | 2.490 | 401.64 | 340.65 | 12.92 | 2.99 | 22.88 | 0.71 | 0.62 | 0.73 | 0.12 | 10.24 | 8.93 |
| EGL and texture reuse | 2.583 | 387.22 | 358.58 | 2.68 | <0.01 | 2.48 | 0.39 | 0.50 | 0.64 | 0.12 | 11.36 | 9.03 |
| Guarded byte fetch | 2.803 | 356.77 | 334.68 | 2.33 | <0.01 | 2.19 | 0.37 | 0.38 | 0.57 | 0.11 | 9.23 | 6.16 |

A final repeat with separate timings for all DirectDraw rectangle
copies measured 2.610 FPS (383.07 ms/frame), with 357.31 ms in guest
dispatch, 0.12 ms in Flip and under 0.01 ms in other host blits. The
final range is 15–24% above baseline. The isolated speedup from the
byte-fetch change varies with guest workload and run-to-run timing.
Common packed texture snapshots are reused only after checking the
current guest bytes and layout. A changed surface gets a new immutable
snapshot, preserving previously queued draws. The target is retained
on its creating thread and resized on demand. It clears color and
depth each scene and preserves the previous EGL binding. The byte-fetch
fast path applies to flat, unpaged code and checks current backing and
execute permission. Paged and nonflat accesses retain the existing
path. Per-scene logging is opt-in through `RECOIL_PRESENT_TRACE=1`.

To profile a local installation without replay injection:

```fish
env SDL_VIDEODRIVER=x11 RECOIL_HW_PROFILE=1 fish runtime/tools/play_recoil.fish --hardware
```

Start Island Storm, advance the intro, and read the `HW_PROFILE` line
in the launcher log. The local deterministic comparison used
`/tmp/recoil-hw-perf/run.sh`, isolated replay-enabled binaries and
the same existing Mission 1 input sequence for each run. The committed
launcher uses live input. Actual desktop frames before and after a
live Up hold show the tank moving toward the road in the final build.
See `/tmp/recoil-hw-perf/cpu/movement.png` and the run logs under
`/tmp/recoil-hw-perf/`. Keep all retail-derived frames local.

The hardware release build, software-feature compile check and 70
focused fetch, decoder, paging, D3D2, DirectDraw and live-input tests
passed, including the changed-texture snapshot and GPU cache tests and
exhaustive RGB565 conversion. All 38 D3D2 tests also passed on the desktop
Radeon EGL driver. Guest interpreter and remaining provider
work dominate. More GPU or SDL tuning has limited upside at these
timings. The next CPU investigation should use a current hardware-run
host profile to separate instruction dispatch from emulation helpers
and HLE work before pursuing broader optimizations.

## Execution architecture and native block experiment

Reviewed the earlier pcrecomp static C lift, its Windows native32
bridge and the Linux HLE plan at `c39e2a4`. Selected a tiered dynamic
backend as the most promising path to reuse the Rust interpreter's
memory, x87, thread, fault and provider contracts while removing
dispatch overhead in hot blocks.

The Linux x86-64 `native-block-poc` feature runs in the test harness.
It validates and encodes up to 32 register/immediate instructions
through iced-x86, with a private RW-to-RX mapping. Differential tests
passed on registers, flags, EIP, instruction count, memory and
conditional branch boundaries. Writes, execute permissions, segment
limits, paging, debug state and instruction budget are covered by
guard tests. Core native timings were 3.0–4.1 ns per synthetic block.
Checked native timings were 187.8–392.4 ns against 565.5–844.3 ns for
the existing interpreter (2.15–3.01×). Cached decoded blocks were
198.4–479.7 ns with the same checks. Results and commands are in
[the execution backend decision](../docs/EXECUTION_BACKEND_POC.md).
The measured Mission 1 baseline remains 2.61–2.80 FPS.

Next sample the actual guest mix and quantify block coverage. Before
integrating with retail execution, audit executable mapping generations
and write invalidation, preserve exact scheduler budgets and add
memory/branch side exits with precise exceptions. Keep x87 and host
API calls on the interpreter until their respective boundaries are
differentially verified.

## Interactive executable-page and native-tier checkpoint after f3664a7

The same bounded X11 Mission 1 workload now counts completed guest
updates at `0x0042f82e`. Earlier `HW_PROFILE` lines in this batch
counted hardware scene flips and included some intro frames. Use
`HW_UPDATES` for the gameplay comparison. The final build aligns the
CPU/GPU phase window to gameplay updates and reports scene count
separately.

| Interactive build | Updates | FPS | p50 ms | p95 ms | p99 ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Current interpreter baseline | 12 | 2.809 | 346.62 | 387.97 | 387.97 |
| Page-cached fetch | 12 | 3.127 | 318.97 | 329.12 | 329.12 |
| First guarded native tier | 12 | 2.694 | 360.37 | 417.30 | 417.30 |
| Filtered entry and keyed copy | 12 | 3.039 | 327.88 | 342.99 | 342.99 |
| Final tier with page-transition lookup | 24 | 2.912 | 335.37 | 405.01 | 409.61 |

The baseline sample contained 1,685 guest EIPs. About 29.5% were x87,
28.3% explicit-memory instructions and 12.5% control transfers. These
are instruction samples. The hottest group was the counted RGB565
keyed-copy loop at `0x0048f8f4`; another hot group was the stack probe at
`0x004c610c`. The final tier retired 13,384,208 translated instructions
out of 62,971,360, including 2,985,158 in the keyed-copy translation.
The final phase sample measured 315.49 ms per update in guest and
remaining provider work, 2.93 ms D3D2 submit, 2.08 ms upload, 0.43 ms
host draw submission, 0.53 ms synchronous readback, 10.20 ms window
conversion and 9.70 ms SDL presentation. Readback can include GPU
completion time. Broad native entry still loses to the fastest observed
fetch-only sample. The samples are short and the final one is longer;
they establish an incremental gain and remaining cost, not 30 FPS.

Primary PE backing bytes and section permissions are encapsulated in
the production mapper. Successful guest and loader writes invalidate
affected tracked pages, while live instruction fetch can read the
current bytes without retaining decoded data. Relocation discards the
tracking identity. Translation requires eligible flat unpaged code and
falls back on guest RAM overlays, debug or interrupt conditions, short
scheduler budgets and unsupported operations. The keyed loop checks
segment and heap spans and preserves forward overlap ordering,
integer flags and retired counts.

Use the normal launcher, select and start Island Storm, then advance
the intro camera. Local deterministic A/B scripts and raw logs are
under `/tmp/recoil-hw-perf/`.

```fish
env SDL_VIDEODRIVER=x11 RECOIL_HW_PROFILE=1 RECOIL_HW_FRAMES=24 \
    RECOIL_NATIVE_BLOCKS=fetch fish runtime/tools/play_recoil.fish --hardware
```

Use `RECOIL_NATIVE_BLOCKS=1` for translated execution, and optionally
`RECOIL_HW_MIX=1` for sampled guest EIPs. The default remains the
interpreter. Local X11 frames at
`/tmp/recoil-hw-perf/tier-checkpoint.png` show live Up-key movement on
the first tier and player views on the filtered and final tiers. Retail
captures stay local.

Targeted native differential, page-generation, instruction-fetch,
decoder, paging, x87 and D3D2 tests passed. The software feature
configuration compiled. Prioritize a narrower entry strategy and
checked memory/x87 decode reuse based on actual instruction cost.
Presentation and GPU submission remain secondary to guest execution.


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
Audit only on `work/native-x86`, starting HEAD `472282a`; no multimedia changes, build or tests.

Implemented: DirectSound legacy PCM provider (COM device/buffer thunks, u8/s16 mono/stereo, wrapped partial Lock/Unlock, duplicate/refcounts, play/stop/loop/cursor, volume/pan/frequency, mixing, focus mute, host gain, SDL queue). WINMM `timeGetTime`; `auxGetDevCapsA`/`auxGetNumDevs`/`auxGetVolume`/`auxSetVolume` unavailable/0; `mciSendCommandA` always `MCIERR_INVALID_DEVICE_ID` with optional trace; `mciGetErrorStringA` bounded. AVIFIL32 init/exit no-op; `AVIStreamOpenFromFileA` case-insensitive root/`Video/` resolution, clears output, returns `AVIERR_UNSUPPORTED` if clip exists or `AVIERR_FILEOPEN` if missing; release no-op; info/read-format/read unsupported; length `u32::MAX`. MSVFW32 `ICLocate` 0, `ICSendMessage`/`ICDecompress` `ICERR_UNSUPPORTED`, `ICClose` 0. Native DPI video hooks only resize already-decoded packed frames and preserve the retail null-controller fallback; they are not codecs.

Missing: RIFF/AVI parsing, stream objects/sample tables/frame extraction, decoded video output, Cinepak/Indeo5 or other codec support, movie playback/skip, avi audio demux, real MCI/CD audio (`mciSendString` and host CD transport), waveOut/mmio/DrawDib/PlaySound providers where absent, dialogue/music decoders, focus-aware movie audio, and retail channel-sharing/ducking/volume semantics. Do not bundle codecs/assets or alter ownership/media checks.

Next task (batch 102): implement a standalone bounded read-only RIFF/AVI container parser with synthetic fixture regressions for headers, stream format, sample tables, frame offsets/sizes and malformed/truncated rejection. Keep the verified compressed-AVI `AVIERR_UNSUPPORTED` open fallback unchanged until a lawful decode path exists; no proprietary codec or retail media bundled.

### P2 batch 102 — Bounded RIFF/AVI parsing foundation
Added `runtime/src/avi.rs` and registered `mod avi`. Standalone, dependency-free RIFF/AVI envelope validation (`RIFF` size, `AVI ` form), bounded chunk iteration with 8-byte headers, payload/pad bounds and overflow checks, plus `LIST` type/children access. Rejects short inputs, invalid signatures/sizes, truncated chunks/padding, invalid LIST payloads and size overflow. Synthetic tests cover odd padding, LIST children, malformed signatures, truncation and overflow. No stream metadata, sample tables, codecs, provider changes, compilation or tests run; AVIFIL32 remains fail-closed unchanged. Next batch: bounded `avih`/`strh`/`strf` metadata parsing.

### P2 batch 103 — AVI main header parsing
Extended `runtime/src/avi.rs` with `parse_main_header`: walks top-level chunks, finds `LIST hdrl`, and decodes its single 56-byte `avih`. Exposes `AviMainHeader` (frame duration, total frames, stream count, width, height, flags and flag helpers/duration). Rejects missing/duplicate headers, wrong lengths, zero duration/frames/streams/dimensions and `width * height` overflow. Added synthetic fixtures for valid fields/flags, missing/duplicate headers, malformed lengths, zero fields and overflow. No stream headers, indices, codecs or AVIFIL32 provider changes; no compilation or test execution. Next: bounded stream header parsing.

### P2 batch 104 — AVI stream metadata parsing
Extended `runtime/src/avi.rs` with `parse_streams` over existing chunk iteration: validates `LIST hdrl`/`LIST strl`, unique `strh`/`strf` and main stream count; parses stream type, codec FourCC, scale/rate/start/length/sample size with timing/overflow checks; decodes `BITMAPINFOHEADER` and WAVEFORMAT/WAVEFORMATEX metadata while preserving full `strf` plus codec-specific extra bytes. Added synthetic multi-stream video/audio and malformed fixtures. No sample indexing, frame decode, codecs or AVIFIL32 provider changes; no compilation or tests executed.

### P2 batch 105 — AVI sample indexing
Extended `runtime/src/avi.rs` with chunk payload offsets and `parse_samples`: locates root `LIST movi`, recurses bounded `LIST rec ` containers (`MAX_MOVI_NESTING_DEPTH = 8`), validates stream identifiers and chunk types (`00dc`/`00db` video, `01wb` audio), and records sample offset/size/stream/kind/chunk ID in file order with `MAX_SAMPLE_INDEX_ENTRIES = 1_000_000`. Rejects missing/duplicate `movi`, invalid IDs/types, out-of-range streams, truncated boundaries and overflow. Added synthetic interleaved, nested-record, depth-limit and malformed fixtures. No `idx1`, codecs, playback or AVIFIL32 provider changes; no compilation or test execution.

### P2 batch 106 — AVI legacy idx1 index support
Extended `runtime/src/avi.rs` to parse optional root-level `idx1` chunks and bind flags onto indexed samples. `AviSample` gains optional `index_flags` with video-only `is_keyframe()` (`AVIIF_KEYFRAME`). 16-byte entries validate ID, offset and size, resolving offsets relative to `movi` payload, first child or absolute file position; ambiguous matches are rejected. Rejects malformed lengths, duplicate/partial/mismatched entries, invalid/ambiguous/overflowing offsets and over-limit index counts. Without `idx1`, sequential `parse_samples` output is unchanged. Added synthetic fixtures for valid indexes/keyframes, offset conventions, absent indexes and malformed/ambiguous entries. No OpenDML indexes, codecs, playback or AVIFIL32 provider changes; no compilation or test execution.

### P2 batch 107 — AVI stream handles and lifecycle
`runtime/src/avi.rs` now owns validated AVI bytes, stream metadata/format bytes and sample index through `OwnedAviFile`, with type/index selection. `AviState` in shared `CrtState` allocates bounded synthetic handles (`0x7500_0000`, max 1024), tracks reference counts, safely ignores invalid releases and removes resources at zero. AVIFIL32 `AVIStreamOpenFromFileA` preserves case-insensitive `resolve_avi_asset` root/`Video/` resolution, reads and validates with the completed parser, clears output before all errors, returns `AVIERR_BADPARAM`/`AVIERR_FILEOPEN`/`AVIERR_BADFORMAT`/`AVIERR_MEMORY`, and releases on output write failure. `AVIStreamRelease` returns remaining references (0 for invalid/exhausted handles). Added synthetic lifecycle tests covering mixed-case paths, video/audio/first-stream selection, missing/malformed files, null output, bad indices, repeat/invalid release and refcount cleanup. Metadata/read APIs remain unsupported; no codec, decoding or playback implementation; no compilation or test execution.

### P2 batch 108 — AVIStreamInfoA provider
Added 32-bit `AVISTREAMINFOA` serialization (`AVISTREAMINFOA_LEN = 140`; fields through `dwSampleSize` at 48, `RECT rcFrame` at 52..68, zeroed edit/change/name tail) to owned AVI streams using existing parsed `strh`/video format metadata. `OwnedAviStream` now retains video dimensions for `rcFrame`. Shared AVIFIL32 provider `AVIStreamInfoA` validates stream handle (`AVIERR_BADHANDLE`), null output (`AVIERR_BADPARAM`) and signed structure size `lSize` (`AVIERR_BADSIZE`), then writes the complete record in one checked guest write; oversized buffers leave trailing bytes unchanged and failure paths write nothing. Populates type, handler, flags, scale, rate, start, length, sample size and video rectangle; other fields zero. Added synthetic video/audio metadata, invalid-handle, null-output, insufficient-size and post-release tests. `AVIStreamLength`, `AVIStreamReadFormat`, sample reading, codecs and playback remain unchanged; no compilation or test execution.

### P2 batch 109 — AVIStreamLength and AVIStreamReadFormat providers
Added `AviStreamHandle` helpers for signed sample length, raw preserved `strf` bytes (including codec extras) and declared sample-range checks. Shared AVIFIL32 `AVIStreamLength` returns `dwLength` cast as signed 32-bit `LONG` and 0 for invalid/released handles. `AVIStreamReadFormat` validates handle (`AVIERR_BADHANDLE`), signed position in `[dwStart, dwStart+dwLength)` (`AVIERR_BADPARAM`) and non-null `lpcbFormat` (`AVIERR_BADPARAM`). Null format or non-positive requested size performs a size query (`S_OK`); buffers smaller than format copy only the fitting prefix, set the required size and return `AVIERR_BUFFERTOOSMALL`; otherwise required bytes are copied, oversized destinations retain trailing sentinel bytes and size is updated. Added synthetic video/audio extra-format, signed-length, size-query, insufficient-buffer, invalid-input and post-release tests with no unintended writes. `AVIStreamRead`, codecs and playback remain unsupported; no compilation or test execution.

### P2 batch 110 — AVIStreamRead provider
`AviStreamHandle` now maps indexed sample chunks for reads: variable-stream lookup returns one raw payload, while fixed-size streams expose concatenated indexed bytes and checked bounded range copies. Shared AVIFIL32 `AVIStreamRead` implements the 7-argument ABI with null-buffer queries, `AVISTREAMREAD_CONVENIENT`, count clearing, end-of-stream clamping, signed position/count/size validation and checked arithmetic. Variable samples read one compressed chunk per call and reject short buffers without writing; fixed samples read across chunk boundaries, report byte and floor sample counts, and return `AVIERR_BUFFERTOOSMALL` with only fitting bytes copied. Handles `S_OK`, `AVIERR_BADHANDLE`, `AVIERR_NODATA`, `AVIERR_BADPARAM`, `AVIERR_BADSIZE`. Added synthetic multi-chunk video/audio and error-path tests covering queries, convenient reads, traversal, boundaries, short buffers, invalid guest pointers and released handles. No decoding, codecs, presentation or playback; no compilation or test execution.

### P2 batch 111 — Retail movie codec audit
Audit only at `662e4f7`; no code, dependency, codec or provider edits; no build, tests or execution.

Retail AVI inventory (local user-supplied installed files):
- `intro_01`, `m01_01`..`m06_01`, `outro_01`: video `IV50` (Indeo 5), 320x240, 30 fps, 24-bit, `strf` 40 bytes, variable samples (`dwSampleSize=0`); audio PCM mono 16-bit 22050 Hz (format tag 1, block align/sample size 2), sparse interleaved audio chunks.
- `zipperlogo`: video `cvid` (Cinepak), 320x240, 30 fps, 24-bit, variable samples, 101 frames (72 keyframes); audio PCM stereo 16-bit 44100 Hz (sample size 4), 4 chunks.
- `pumpa`/`pumpb`: video-only `cvid`, 90x43, 6 fps, 24-bit, variable samples, 6 frames each.

MSVFW32 provider bodies (`dispatch_discovery.rs`): `ICLocate` returns 0; `ICSendMessage`/`ICDecompress` return `ICERR_UNSUPPORTED`; `ICClose` returns 0; no HIC/codec state. `Recoil.exe` imports only those four MSVFW32 APIs. Recovered consumer flow at `0x463ef0`/`0x464040`/`0x464432` via IAT thunks `0x4c639c/a2/ae/d2`: (1) `ICLocate('vidc', stream fccHandler 'IV50', lpbiIn=AVI video strf, lpbiOut=constructed output BITMAPINFOHEADER, wFlags=ICMODE_DECOMPRESS=2)` where 24bpp output selects BI_RGB and other depths BI_BITFIELDS with computed `biSizeImage`; (2) `ICSendMessage(hic, 0x400c ICM_DECOMPRESS_BEGIN, lpbiIn, lpbiOut)`; (3) per frame `ICDecompress(hic, 0, lpbiIn, compressedData, lpbiOut, outputBits)`; (4) teardown sends `ICSendMessage(hic, 0x400e ICM_DECOMPRESS_END, 0, 0)` then `ICClose(hic)`.

Local supplied files: `/home/jaspreets/Development/recoil-recomp/game/Ir50_32.dll` (PE32, 739328 B, sha256 `56760e0e...`, base `0x10000000`, exports direct `DriverProc`/`DllMain`) and `MSVFW32.DLL` (PE32, 129536 B, sha256 `4cbdbf18...`, old Microsoft VFW runtime exporting the four APIs). Existing native infrastructure can map explicitly supplied PE32 images and bind approved direct exports, but `KernelLoadLibraryA` does not auto-load arbitrary side DLLs, unresolved imports become traps, and codec discovery/driver wiring is absent. Statically many imports lack runtime providers: `Ir50_32.dll` 42/161 names and `MSVFW32.DLL` 121/232 names (16-bit thunks, INI/private-profile, UI/GDI/DCIMAN/COMCTL/SHELL/MPR/WINMM driver calls). Thus they are not drop-in; no proprietary codec/media may be bundled, and users must supply licensed files.

Next batch 112 (smallest action): implement a runtime-side VFW driver bridge with no decoder: explicit opt-in registration of a user-supplied codec PE exposing direct `DriverProc`, bounded HIC state, `ICLocate` validation for `vidc`/`IV50` + `ICMODE_DECOMPRESS`, and `ICSendMessage`/`ICDecompress` marshalling (`ICM_DECOMPRESS_BEGIN`/`END`/`ICM_DECOMPRESS` with `ICDECOMPRESS`) through the existing guest-call boundary; add synthetic-fixture tests and fail closed without a supplied codec. Defer retail `Ir50_32.dll` dependency gaps, movie presentation/audio, and any bundled assets.

### P2 batch 112 — MSVFW32 codec registration and HIC lifecycle foundation
At `68e4479` on `work/native-x86`; implementation only, no compilation, execution, tests, proprietary `DriverProc` invocation, DLL imports, automatic side-DLL loading, or frame decoding.

- Added `runtime/src/vfw.rs` (`mod vfw`): bounded registry of at most 64 codecs keyed by `(streamType, handler FourCC)`; explicit `register_codec(stream_type, handler, driver_proc, module_base, is_executable)` rejects zero/duplicate/full entries and non-executable `DriverProc` via the supplied mapping predicate; bounded HIC table (`0x7600_0000`, max 1024, 4-byte steps) with lookup/release and lifecycle states `Located`, `DecompressInitialized`, `Decompressing` plus begin/end decompress, begin/end frame and ready checks. No driver entrypoint is called.
- Shared `CrtState` now includes `msvfw: VfwState`; initialization paths remain `Default`.
- MSVFW32 providers now fail closed through this state: `ICLocate` requires `vidc`, `ICMODE_DECOMPRESS`, a registered handler and valid 40-byte input/output `BITMAPINFOHEADER`s (size >=40, positive width, nonzero height, one plane, supported bit count), allocating a synthetic HIC only on success; `ICSendMessage` handles `ICM_DECOMPRESS_BEGIN`/`END` (`0x400c`/`0x400e`) with stored format-pointer match and `ICERR_*` errors, other messages unsupported; `ICDecompress` validates HIC/initialized state/formats/flags/data pointers then deliberately returns `ICERR_UNSUPPORTED` without invoking `DriverProc` or decoding; `ICClose` releases any known HIC and returns 0.
- `NativeDispatch::register_msvfw_codec_export` performs explicit opt-in registration from an already-mapped module's direct `DriverProc` export using `LiveMemory::is_executable`; `native_bind_live` recognizes optional `RECOIL_MSVFW_CODEC=module.dll:vidc:IV50`, requires that module already in the explicitly supplied native paths, and registers only its direct `DriverProc`. No automatic side-DLL loading or path discovery.
- Synthetic regression coverage written but not run: `vfw::tests` covers registration, executable validation, duplicate/full rejection, locate guards, HIC capacity/release and lifecycle transitions; dispatch tests cover no-codec fail-closed behavior, malformed header/wrong stream/mode/handler inputs, synthetic registration, HIC BEGIN/END/DECOMPRESS/CLOSE lifecycle and invalid-input errors.

Deferred: real `DriverProc` call marshalling, retail codec import dependency gaps (`Ir50_32.dll`/`MSVFW32.DLL`), codec discovery, movie/audio playback, and runtime validation.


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


### Instant backlog checkpoint

Batches 183 (7f9dc00) and 184 (2db7d9a) add empty/malformed unwind regression source and stale snapshot preflight plus handler identity safeguards. Not compiled or tested locally. Authoritative next-task checklist and reusable prompt now in NEXT_CHAT_PROMPT.md at 60cc4d3ba94899fba0d0c8122064be3fb573b758: 66 proposed P2 and 127 proposed P1 atomic items, resume 185A or first actionable unchecked item. P2 remains 83.3%, P1 0%, P0 recorded implementation 100%. Evidence gates unchanged; no architecture changes without approval. Instant only; tick verified work and record commits, skip blocked tasks and continue independent tasks. No CI or protected branch changes.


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
