#!/usr/bin/env fish

set -l runtime (path resolve (dirname (status filename))/..)
set -l config ~/.config/recoil-runtime
set -q XDG_CONFIG_HOME[1]; and set config "$XDG_CONFIG_HOME/recoil-runtime"
set -l state ~/.local/state/recoil-runtime
set -q XDG_STATE_HOME[1]; and set state "$XDG_STATE_HOME/recoil-runtime"
set -l target "$runtime/target/play"
set -l binary "$target/release/recoil-runtime"

function usage
    echo 'Usage: fish runtime/tools/play_recoil.fish [--windowed|--fullscreen] [--hardware]'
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
if contains -- --hardware $argv
    set hardware 1
    set argv (string match -v -- --hardware $argv)
    set target "$runtime/target/play-hardware"
    set binary "$target/release/recoil-runtime"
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
    if not type -q pkg-config; or not pkg-config --exists sdl2
        fail 'Install pkg-config and the SDL2 development package to build the runtime.'
    end
    echo 'Building the interactive runtime...'
    set -l features interactive
    if test -n "$hardware"
        set features interactive,d3d2-gpu-test,native-block-poc
    end
    cargo build --locked --manifest-path "$runtime/Cargo.toml" --release --features $features --target-dir "$target" >>"$logfile" 2>&1
    or fail "Build failed. Details: $logfile"
end
set -l clean_env
for name in (set --names --export | string match 'RECOIL_*')
    set -a clean_env -u "$name"
end
set -l renderer_env
if test -n "$hardware"
    set renderer_env RECOIL_D3D2=1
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
    if set -q RECOIL_NATIVE_BLOCKS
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
env $clean_env $renderer_env RECOIL_RUNTIME_FS="$state/guest-fs" RUST_BACKTRACE=1 "$binary" play "$files[1]" $fullscreen \
    --module "mfc42.dll=$files[2]" --module "msvcrt.dll=$files[3]" >>"$logfile" 2>&1
set -l result $status
echo "Exit status: $result" >>"$logfile"
if test $result -ne 0
    tail -n 8 "$logfile" >&2
    echo "Recoil exited with status $result. Full log: $logfile" >&2
end
exit $result
