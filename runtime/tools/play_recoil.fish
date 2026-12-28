#!/usr/bin/env fish

set -l runtime (path resolve (dirname (status filename))/..)
set -l config ~/.config/recoil-runtime
set -q XDG_CONFIG_HOME[1]; and set config "$XDG_CONFIG_HOME/recoil-runtime"
set -l state ~/.local/state/recoil-runtime
set -q XDG_STATE_HOME[1]; and set state "$XDG_STATE_HOME/recoil-runtime"
set -l target "$runtime/target/play"
set -l binary "$target/release/recoil-runtime"

function usage
    echo 'Usage: fish runtime/tools/play_recoil.fish [--windowed|--fullscreen] [--hardware] [--native|--native-probe] [--fps N] [--audio]'
    echo '  --native: experimental i686 execution using the existing window/input providers'
    echo '  --native-probe: experimental i686 startup without a window; no SDL2 required'
    echo '  --fps N: cap native frame completion and window refresh (default 60; 0 uncapped)'
    echo '  --audio: experimental DirectSound PCM output; omit for previous silent mode'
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

set -l fullscreen
set -l hardware
set -l native
set -l native_probe
set -l native_target
set -l audio
if contains -- --audio $argv
    set audio 1
    set argv (string match -v -- --audio $argv)
end
set -l fps 60
set -l fps_seen
while contains -- --fps $argv
    test -z "$fps_seen"; or fail 'Specify --fps at most once.'
    set fps_seen 1
    set -l index (contains -i -- --fps $argv)
    set -e argv[$index]
    set fps "$argv[$index]"
    string match -rq '^(0|[1-9][0-9]{0,2}|1000)$' -- "$fps"; or fail '--fps requires an integer from 0 to 1000.'
    set -e argv[$index]
end
if contains -- --native $argv
    set native 1
    set argv (string match -v -- --native $argv)
end
if contains -- --native-probe $argv
    test -z "$native"; or fail 'Choose either --native or --native-probe.'
    set native 1
    set native_probe 1
    set argv (string match -v -- --native-probe $argv)
end
if contains -- --hardware $argv
    set hardware 1
    set argv (string match -v -- --hardware $argv)
    set target "$runtime/target/play-hardware"
    set binary "$target/release/recoil-runtime"
end
if test -n "$native"
    set native_target i686-unknown-linux-gnu
    set target "$runtime/target/play-native"
    if test -n "$native_probe"
        test -z "$hardware"; or fail '--native-probe does not support --hardware.'
        set target "$runtime/target/play-native-probe"
    else if test -n "$hardware"
        set target "$runtime/target/play-native-hardware"
    end
    set binary "$target/$native_target/release/recoil-runtime"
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
    case --fullscreen
        set fullscreen --fullscreen
    case --windowed ''
    case '*'
        usage >&2
        exit 1
end
test (count $argv) -le 1; or fail 'Use at most one display mode option.'
if test -n "$native_probe"; and test -n "$fullscreen"
    fail '--native-probe has no window.'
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
    set -l features interactive
    set -l target_args
    if test -n "$native"
        set target_args --target "$native_target"
        if test -n "$native_probe"
            set features d3d2-prototype
        else if test -n "$hardware"
            set features interactive,d3d2-gpu-test
        else
            set features interactive,d3d2-prototype
        end
        # Never resolve 64-bit SDL/EGL/GLES libraries for an i686 build.
        if test -z "$native_probe"; and test (uname -m) = x86_64; and not set -q PKG_CONFIG_LIBDIR
            if test -d /usr/lib32/pkgconfig
                set -gx PKG_CONFIG_LIBDIR /usr/lib32/pkgconfig:/usr/share/pkgconfig
            else if test -d /usr/lib/i386-linux-gnu/pkgconfig
                set -gx PKG_CONFIG_LIBDIR /usr/lib/i386-linux-gnu/pkgconfig:/usr/share/pkgconfig
            else
                fail 'Install 32-bit SDL2 development files and set PKG_CONFIG_LIBDIR to the i686 pkg-config directories, or use --native-probe.'
            end
        end
    else if test -n "$hardware"
        set features interactive,d3d2-gpu-test,native-block-poc
    end
    if test -z "$native_probe"
        if not type -q pkg-config; or not pkg-config --exists sdl2
            fail 'Install pkg-config and SDL2 development files for the selected architecture.'
        end
        if test -n "$hardware"; and not pkg-config --exists egl glesv2
            fail 'Install EGL and GLES2 development files for the selected architecture.'
        end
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
if test -n "$audio"; and test -z "$native_probe"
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
    if test -z "$native"; and set -q RECOIL_NATIVE_BLOCKS
        set -a renderer_env RECOIL_NATIVE_BLOCKS=$RECOIL_NATIVE_BLOCKS
    end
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
if test -n "$native"
    echo 'Experimental native execution; interpreter remains available by omitting --native.'
    set -l native_env
    if set -q RECOIL_NATIVE_COOPERATIVE_THREADS
        set -a native_env RECOIL_NATIVE_COOPERATIVE_THREADS=1
    end
    if test -z "$native_probe"
        set -a native_env RECOIL_NATIVE_WINDOW=1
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
else
    env $clean_env $renderer_env RECOIL_RUNTIME_FS="$state/guest-fs" RUST_BACKTRACE=1 "$binary" play "$files[1]" $fullscreen \
        --module "mfc42.dll=$files[2]" --module "msvcrt.dll=$files[3]" >>"$logfile" 2>&1
end
set -l result $status
echo "Exit status: $result" >>"$logfile"
if test $result -ne 0
    tail -n 8 "$logfile" >&2
    echo "Recoil exited with status $result. Full log: $logfile" >&2
end
exit $result
