#!/usr/bin/env fish

set -l runtime (path resolve (dirname (status filename))/..)
set -l config ~/.config/recoil-runtime
set -q XDG_CONFIG_HOME[1]; and set config "$XDG_CONFIG_HOME/recoil-runtime"
set -l state ~/.local/state/recoil-runtime
set -q XDG_STATE_HOME[1]; and set state "$XDG_STATE_HOME/recoil-runtime"
set -l target
set -l binary

function usage
    echo 'Usage: fish runtime/tools/play_recoil.fish [--windowed|--fullscreen] [--software|--hardware] [--fps N] [--audio|--no-audio] [--volume N] [--resolution WIDTHxHEIGHT] [--render-resolution WIDTHxHEIGHT]'
    echo '  Native x86 launches the original game directly (no interpreter).'
    echo '  --frontend: experimental native Play/Load/Settings menu; original menu fallback remains'
    echo '  --native-probe: experimental i686 startup without a window; no SDL2 required'
    echo '  --fps N: cap native frame completion and window refresh (default 60; 0 uncapped)'
    echo '  --audio / --no-audio: DirectSound PCM output (default on)' 
    echo '  --settings: show preferences; --configure OPTIONS: save preferences without launching' 
    echo '  --volume 0..100: host master volume; --resolution: host window size, not guest resolution'
    echo '  --font auto|liberation-sans|bitmap; --auto-capture|--no-auto-capture; --reset-settings'
    echo 'Setup: fish runtime/tools/play_recoil.fish --setup GAME_FOLDER MFC42.DLL MSVCRT.DLL'
end

function fail
    echo "Recoil: $argv" >&2
    exit 1
end

function find_local
    for file in "$argv[1]"/*
        if test -f "$file"; and test (string lower (path basename "$file")) = "$argv[2]"
            path resolve "$file"
            return
    end
    end
    return 1
end

# Persist only validated scalar preferences; never source the settings file.
set -l fullscreen ''
set -l hardware ''
set -l native_probe ''
set -l frontend ''
set -l native_target i686-unknown-linux-gnu
set -l audio 1
set -l fps 60
set -l volume 100
set -l resolution 640x480
set -l render_resolution ""
set -l configure ''
set -l show_settings ''
set -l fps_seen ''
set -l font auto
set -l auto_capture 1
set -l reset_settings ''
if test (count $argv) -eq 1; and test "$argv[1]" = --reset-settings
    set reset_settings 1
    set configure 1
    set -e argv[1]
end

switch "$argv[1]"
    case --help -h
        usage
        exit 0
    case --setup
        if test (count $argv) -lt 2; or test (count $argv) -gt 4
            usage >&2
            exit 1
    end
        set -l game (find_local "$argv[2]" recoil.exe)
        test -n "$game"; or fail "Recoil.exe was not found in '$argv[2]'. Supply your installed game folder."
        set -l mfc "$argv[3]"
        set -l crt "$argv[4]"
        if test -z "$mfc"
            set mfc (find_local "$argv[2]" mfc42.dll)
    end
        if test -z "$crt"
            set crt (find_local "$argv[2]" msvcrt.dll)
    end
        test -n "$mfc"; and test -f "$mfc"; or fail 'Supply a local 32-bit MFC42.DLL as the second setup path.'
        test -n "$crt"; and test -f "$crt"; or fail 'Supply a local 32-bit MSVCRT.DLL as the third setup path.'
        umask 077
        mkdir -p "$config"; or fail "Cannot create '$config'."
        set -l temporary (mktemp "$config/install.XXXXXX"); or fail "Cannot write '$config'."
        printf '%s\n' "$game" (path resolve "$mfc") (path resolve "$crt") > "$temporary"
        and mv -f "$temporary" "$config/install"
        or fail "Cannot save '$config/install'."
        echo "Saved '$config/install'. Run fish runtime/tools/play_recoil.fish to play."
        exit 0
end

if test -z "$reset_settings"; and test -r "$config/settings"
    set -l saved (string split \n < "$config/settings")
    contains -- (count $saved) 6 8; or fail 'Invalid settings file; use --reset-settings.'
    if test (count $saved) -eq 8
        set font "$saved[7]"
        set auto_capture "$saved[8]"
    end
    contains -- "$saved[1]" windowed fullscreen; or fail 'Invalid saved display mode.'
    contains -- "$saved[2]" software hardware; or fail 'Invalid saved renderer.'
    contains -- "$saved[4]" 0 1; or fail 'Invalid saved audio switch.'
    if test "$saved[1]" = fullscreen
        set fullscreen --fullscreen
    end
    if test "$saved[2]" = hardware
        set hardware 1
    end
    set fps "$saved[3]"
    set audio "$saved[4]"
    set volume "$saved[5]"
    set resolution "$saved[6]"
end
while test (count $argv) -gt 0
    set -l arg "$argv[1]"
    set -e argv[1]
    switch "$arg"
        case --native
            # Legacy spelling; native is now the only execution backend.
            true
        case --native-probe
            set native_probe 1
        case --frontend
            set frontend 1
        case --fullscreen
            set fullscreen --fullscreen
        case --windowed
            set fullscreen ''
        case --hardware
            set hardware 1
        case --software
            set hardware ''
        case --audio
            set audio 1
        case --no-audio
            set audio 0
        case --settings
            set show_settings 1
        case --configure
            set configure 1
        case --auto-capture
            set auto_capture 1
        case --no-auto-capture
            set auto_capture 0
        case --fps --volume --resolution --render-resolution --font
            test (count $argv) -gt 0; or fail "$arg requires a value."
            switch "$arg"
                case --fps
                    test -z "$fps_seen"; or fail 'Specify --fps at most once.'
                    set fps_seen 1
                    set fps "$argv[1]"
                case --volume
                    set volume "$argv[1]"
                case --resolution
                    set resolution "$argv[1]"
                case --render-resolution
                    set render_resolution "$argv[1]"
                case --font
                    set font "$argv[1]"
            end
            set -e argv[1]
        case '*'
            fail "Unknown option: $arg"
    end
end
contains -- "$font" auto liberation-sans bitmap; or fail 'Invalid font preference.'
contains -- "$auto_capture" 0 1; or fail 'Invalid auto-capture preference.'
string match -rq '^(0|[1-9][0-9]{0,2}|1000)$' -- "$fps"; or fail '--fps requires an integer from 0 to 1000.'
string match -rq '^(0|[1-9][0-9]?|100)$' -- "$volume"; or fail '--volume requires an integer from 0 to 100.'
string match -rq '^[1-9][0-9]{2,3}x[1-9][0-9]{2,3}$' -- "$resolution"; or fail '--resolution requires WIDTHxHEIGHT.'
set -l dimensions (string split x -- "$resolution")
test "$dimensions[1]" -ge 320; and test "$dimensions[1]" -le 7680; and test "$dimensions[2]" -ge 240; and test "$dimensions[2]" -le 4320; or fail 'Window size must be 320x240 through 7680x4320.'
if test -n "$native_probe"
    test -z "$configure$show_settings$fullscreen$hardware$frontend"; or fail '--native-probe cannot be combined with settings, fullscreen, hardware or frontend.'
    set audio 0
end
set -l display windowed
test -z "$fullscreen"; or set display fullscreen
set -l renderer software
test -z "$hardware"; or set renderer hardware
if test -n "$configure"
    umask 077
    mkdir -p "$config"; or fail "Cannot create '$config'."
    set -l temporary (mktemp "$config/settings.XXXXXX"); or fail 'Cannot create settings file.'
    printf '%s\n' "$display" "$renderer" "$fps" "$audio" "$volume" "$resolution" "$font" "$auto_capture" > "$temporary"
    and mv -f "$temporary" "$config/settings"
    or fail 'Cannot save settings.'
    set show_settings 1
end
if test -n "$show_settings"
    printf 'Backend: native x86\nDisplay: %s\nRenderer: %s\nFPS: %s\nAudio: %s\nVolume: %s%%\nWindow size: %s\nFont: %s\nAuto capture: %s\n' "$display" "$renderer" "$fps" "$audio" "$volume" "$resolution" "$font" "$auto_capture"
    echo 'Use --configure with any setting to save it; omit --configure for a one-launch override.'
    exit 0
end
set target "$runtime/target/play-native"
if test -n "$native_probe"
    set target "$runtime/target/play-native-probe"
else if test -n "$hardware"
    set target "$runtime/target/play-native-hardware"
end
set binary "$target/$native_target/release/recoil-runtime"
# Honor explicit dependency settings, otherwise use the user's local i686 SDL prefix if present.
if test -d "$HOME/.local/recoil-deps32/lib"
    if not set -q PKG_CONFIG_PATH
        set -gx PKG_CONFIG_PATH "$HOME/.local/recoil-deps32/lib/pkgconfig"
    end
    if not set -q LD_LIBRARY_PATH
        set -gx LD_LIBRARY_PATH "$HOME/.local/recoil-deps32/lib"
    end
end
if not test -r "$config/install"
    usage >&2
    fail "Set up your local game installation first. Settings are saved in '$config/install'."
end
set -l files (string split \n < "$config/install")
test (count $files) -eq 3; or fail "Invalid '$config/install'. Run --setup again."
for file in $files
    test -f "$file"; or fail "Missing '$file'. Run --setup to update the saved installation."
end
umask 077
mkdir -p "$state/logs" "$state/guest-fs"; or fail "Cannot create '$state'."
set -l logfile (mktemp "$state/logs/play-"(date +%Y%m%d-%H%M%S)"-XXXXXX")
or fail "Cannot write logs in '$state/logs'."
echo "Recoil log: $logfile"
set -l outdated
if test -x "$binary"
    set outdated (find "$runtime/src" "$runtime/build.rs" "$runtime/Cargo.toml" "$runtime/Cargo.lock" -type f -newer "$binary" -print -quit)
    or fail 'Could not check runtime build inputs.'
end
if not test -x "$binary"; or test -n "$outdated"
    type -q cargo; or fail 'Install Rust and Cargo to build the runtime.'
    set -l features interactive,d3d2-prototype
    set -l target_args --target "$native_target"
    if test -n "$native_probe"
        set features d3d2-prototype
    else if test -n "$hardware"
        set features interactive,d3d2-gpu-test
    end
    # Never resolve 64-bit SDL/EGL/GLES/font libraries for an i686 build.
    if test -z "$native_probe"; and test (uname -m) = x86_64; and not set -q PKG_CONFIG_LIBDIR
        if test -d /usr/lib32/pkgconfig
            set -gx PKG_CONFIG_LIBDIR /usr/lib32/pkgconfig:/usr/share/pkgconfig
        else if test -d /usr/lib/i386-linux-gnu/pkgconfig
            set -gx PKG_CONFIG_LIBDIR /usr/lib/i386-linux-gnu/pkgconfig:/usr/share/pkgconfig
        else
            fail 'Install 32-bit SDL2 development files and set PKG_CONFIG_LIBDIR to the i686 pkg-config directories, or use --native-probe.'
        end
    end
    if test -z "$native_probe"
        if not type -q pkg-config; or not pkg-config --exists sdl2
            fail 'Install pkg-config and SDL2 development files for the selected architecture.'
        end
        if test -n "$hardware"; and not pkg-config --exists egl glesv2
            fail 'Install EGL and GLES2 development files for the selected architecture.'
        end
    end
    if test -z "$native_probe"; and pkg-config --exists fontconfig freetype2
        set features "$features,system-fonts"
    else if test -z "$native_probe"
        echo 'System font development files unavailable; using bitmap fallback.' >>"$logfile"
    end
    echo 'Building the selected runtime...'
    cargo build --locked --manifest-path "$runtime/Cargo.toml" --release --features $features --target-dir "$target" $target_args >>"$logfile" 2>&1
    or fail "Build failed. Details: $logfile"
end
set -l clean_env
for name in (set --names --export | string match 'RECOIL_*')
    set -a clean_env -u "$name"
end
set -l renderer_env RECOIL_FPS=$fps
# Runtime-only A/B switch; same executable can render with either backend.
if test -z "$native_probe"
    set -l system_fonts 1
    if test "$font" = bitmap
        set system_fonts 0
    end
    if set -q RECOIL_SYSTEM_FONTS; and test "$RECOIL_SYSTEM_FONTS" = 0
        set system_fonts 0
    end
    set -a renderer_env RECOIL_SYSTEM_FONTS=$system_fonts
end
if test "$audio" = 1; and test -z "$native_probe"
    set -a renderer_env RECOIL_AUDIO=1
    if set -q RECOIL_AUDIO_TRACE
        set -a renderer_env RECOIL_AUDIO_TRACE=1
    end
    if set -q RECOIL_MCI_TRACE
        set -a renderer_env RECOIL_MCI_TRACE=1
    end
end
echo "Frame cap: $fps (0 = uncapped)" >>"$logfile"
if test -n "$hardware"
    set -a renderer_env RECOIL_D3D2=1
    if set -q RECOIL_PRESENT_TRACE
        set -a renderer_env RECOIL_PRESENT_TRACE=1
    end
    if set -q RECOIL_HW_PROFILE
        set -a renderer_env RECOIL_HW_PROFILE=1
    end
    if set -q RECOIL_HW_FRAMES
        set -a renderer_env RECOIL_HW_FRAMES=$RECOIL_HW_FRAMES
    end
    if set -q RECOIL_HW_MIX
        set -a renderer_env RECOIL_HW_MIX=1
    end
end
if set -q RECOIL_HUD_WIDEN; and test "$RECOIL_HUD_WIDEN" = 1
    set -a renderer_env RECOIL_HUD_WIDEN=1
end
if set -q RECOIL_UI_TRACE; and test "$RECOIL_UI_TRACE" != 0
    set -a renderer_env RECOIL_UI_TRACE=1
end
if set -q RECOIL_HUD_TRACE
    set -a renderer_env RECOIL_HUD_TRACE=1
end
if set -q RECOIL_COMPOSITION_TRACE; and test "$RECOIL_COMPOSITION_TRACE" != 0
    set -a renderer_env RECOIL_COMPOSITION_TRACE=1
    echo "COMPOSITION trace enabled (sampled primary-copy generations)" >>"$logfile"
end
if set -q RECOIL_DINPUT_TRACE
    set -a renderer_env RECOIL_DINPUT_TRACE=1
end
if set -q RECOIL_EUROSTILE_FAMILY
    set -a renderer_env "RECOIL_EUROSTILE_FAMILY=$RECOIL_EUROSTILE_FAMILY"
else if test "$font" = liberation-sans
    set -a renderer_env "RECOIL_EUROSTILE_FAMILY=Liberation Sans"
end
if set -q RECOIL_TEXT_TRACE
    set -a renderer_env RECOIL_TEXT_TRACE=1
end
if set -q RECOIL_DDRAW_TRACE
    set -a renderer_env RECOIL_DDRAW_TRACE=1
end
if set -q RECOIL_DDRAW_METHOD_TRACE
    set -a renderer_env RECOIL_DDRAW_METHOD_TRACE=1
end
if set -q RECOIL_D3D2_DIAGNOSTIC
    set -a renderer_env RECOIL_D3D2_DIAGNOSTIC=$RECOIL_D3D2_DIAGNOSTIC
end
if set -q RECOIL_CAPTURE_DIR
    mkdir -p "$RECOIL_CAPTURE_DIR"; or fail 'Cannot create capture directory'
    set -a renderer_env RECOIL_CAPTURE_DIR=$RECOIL_CAPTURE_DIR RECOIL_COMPOSITION_TRACE=1
end
if set -q RECOIL_SDL_RENDERER
    set -a renderer_env RECOIL_SDL_RENDERER=$RECOIL_SDL_RENDERER
end
if set -q RECOIL_UI_SCALE
    string match -qr '^(100|[12][0-9][0-9]|300)
    contains -- "$render_resolution" 800x600 1024x768 1280x720 1280x800 1600x900 1920x1080 2560x1440 3840x2160; or fail 'Unsupported render resolution.'
    test -z "$native_probe"; or fail 'Render resolution requires gameplay launch.'
    set -a renderer_env RECOIL_RENDER_RESOLUTION=$render_resolution
end
echo 'Launching Recoil (native x86).'
set -l native_env RECOIL_NATIVE_COOPERATIVE_THREADS=1
if test -z "$native_probe"
    set -a native_env RECOIL_NATIVE_WINDOW=1 RECOIL_WINDOW_WIDTH=$dimensions[1] RECOIL_WINDOW_HEIGHT=$dimensions[2] RECOIL_AUDIO_VOLUME=$volume RECOIL_FONT_PREFERENCE=$font RECOIL_AUTO_CAPTURE=$auto_capture
    set -a native_env "RECOIL_SETTINGS_PATH=$config/settings"
    if test -n "$frontend"
        set -a native_env RECOIL_FRONTEND=1
    end
    if test -n "$fullscreen"
        set -a native_env RECOIL_FULLSCREEN=1
    end
end
if set -q RECOIL_NATIVE_TRACE
    set -a native_env RECOIL_NATIVE_TRACE=1
end
if set -q RECOIL_FILE_TRACE
    set -a native_env RECOIL_FILE_TRACE=1
end
env $clean_env $renderer_env $native_env RECOIL_RUNTIME_FS="$state/guest-fs" RUST_BACKTRACE=1 "$binary" native-bind-live --probe-game "$files[1]" "$files[2]" "$files[3]" >>"$logfile" 2>&1
set -l result $status
echo "Exit status: $result" >>"$logfile"
if test $result -ne 0
    tail -n 8 "$logfile" >&2
    echo "Recoil exited with status $result. Full log: $logfile" >&2
end
exit $result
 -- "$RECOIL_UI_SCALE"; or fail 'UI scale must be an integer percentage from 100 to 300.'
    test -n "$render_resolution"; or fail 'UI scale requires --render-resolution.'
    set -a renderer_env RECOIL_UI_SCALE=$RECOIL_UI_SCALE
end
if test -n "$render_resolution"
    contains -- "$render_resolution" 800x600 1024x768 1280x720 1280x800 1600x900 1920x1080 2560x1440 3840x2160; or fail 'Unsupported render resolution.'
    test -z "$native_probe"; or fail 'Render resolution requires gameplay launch.'
    set -a renderer_env RECOIL_RENDER_RESOLUTION=$render_resolution
end
echo 'Launching Recoil (native x86).'
set -l native_env RECOIL_NATIVE_COOPERATIVE_THREADS=1
if test -z "$native_probe"
    set -a native_env RECOIL_NATIVE_WINDOW=1 RECOIL_WINDOW_WIDTH=$dimensions[1] RECOIL_WINDOW_HEIGHT=$dimensions[2] RECOIL_AUDIO_VOLUME=$volume RECOIL_FONT_PREFERENCE=$font RECOIL_AUTO_CAPTURE=$auto_capture
    set -a native_env "RECOIL_SETTINGS_PATH=$config/settings"
    if test -n "$frontend"
        set -a native_env RECOIL_FRONTEND=1
    end
    if test -n "$fullscreen"
        set -a native_env RECOIL_FULLSCREEN=1
    end
end
if set -q RECOIL_NATIVE_TRACE
    set -a native_env RECOIL_NATIVE_TRACE=1
end
if set -q RECOIL_FILE_TRACE
    set -a native_env RECOIL_FILE_TRACE=1
end
env $clean_env $renderer_env $native_env RECOIL_RUNTIME_FS="$state/guest-fs" RUST_BACKTRACE=1 "$binary" native-bind-live --probe-game "$files[1]" "$files[2]" "$files[3]" >>"$logfile" 2>&1
set -l result $status
echo "Exit status: $result" >>"$logfile"
if test $result -ne 0
    tail -n 8 "$logfile" >&2
    echo "Recoil exited with status $result. Full log: $logfile" >&2
end
exit $result
