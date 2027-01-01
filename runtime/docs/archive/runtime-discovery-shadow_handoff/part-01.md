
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


