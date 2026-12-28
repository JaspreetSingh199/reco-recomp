#!/bin/sh
# Launcher contract test: synthetic files and mock executables only.
set -eu
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT HUP INT TERM
runtime="$tmp/runtime"
mkdir -p "$runtime/tools" "$runtime/src" "$tmp/game dir" "$tmp/config/recoil-runtime"
cp "$(dirname "$0")/play_recoil.fish" "$runtime/tools/"
touch "$runtime/build.rs" "$runtime/Cargo.toml" "$runtime/Cargo.lock"
game="$tmp/game dir/fixture.exe"
mfc="$tmp/game dir/mfc42.dll"
crt="$tmp/game dir/msvcrt.dll"
touch "$game" "$mfc" "$crt"
printf '%s\n' "$game" "$mfc" "$crt" > "$tmp/config/recoil-runtime/install"
for sub in play/release play-native/i686-unknown-linux-gnu/release play-native-probe/i686-unknown-linux-gnu/release play-native-hardware/i686-unknown-linux-gnu/release; do
    mkdir -p "$runtime/target/$sub"
    cat > "$runtime/target/$sub/recoil-runtime" <<'MOCK'
#!/bin/sh
printf 'arg=%s\n' "$@"
printf 'window=%s fullscreen=%s gpu=%s file_trace=%s runtime_fs=%s\n' "${RECOIL_NATIVE_WINDOW-}" "${RECOIL_FULLSCREEN-}" "${RECOIL_D3D2-}" "${RECOIL_FILE_TRACE-}" "${RECOIL_RUNTIME_FS-}"
printf 'fps=%s audio=%s\n' "${RECOIL_FPS-}" "${RECOIL_AUDIO-}"
exit "${MOCK_EXIT:-0}"
MOCK
    chmod +x "$runtime/target/$sub/recoil-runtime"
done
run() {
    name=$1
    shift
    XDG_CONFIG_HOME="$tmp/config" XDG_STATE_HOME="$tmp/$name" RECOIL_NATIVE_WINDOW=1 RECOIL_FILE_TRACE=1 \
        fish "$runtime/tools/play_recoil.fish" "$@"
}
log() { cat "$tmp/$1/recoil-runtime/logs/"*; }
run interpreter
log interpreter | grep -Fx 'fps=60 audio='
log interpreter | grep -Fx 'arg=play'
log interpreter | grep -Fx "arg=--module"
log interpreter | grep -F 'window= fullscreen= gpu= file_trace='
run probe --native-probe
log probe | grep -Fx 'arg=native-bind-live'
log probe | grep -Fx 'arg=--probe-game'
log probe | grep -Fx "arg=$game"
log probe | grep -F 'window= fullscreen= gpu= file_trace=1'
run native --native --fullscreen --fps 30 --audio
log native | grep -Fx 'fps=30 audio=1'
log native | grep -F 'window=1 fullscreen=1 gpu= file_trace=1'
run hardware --fps 0 --native --hardware
log hardware | grep -Fx 'fps=0 audio='
log hardware | grep -F 'window=1 fullscreen= gpu=1 file_trace=1'
if run invalid --native-probe --hardware; then exit 1; fi
if run invalidfps --native --fps -1; then exit 1; fi
if run missingfps --native --fps; then exit 1; fi
if run duplicatefps --fps 30 --native --fps 60; then exit 1; fi
if run highfps --native --fps 1001; then exit 1; fi
if MOCK_EXIT=7 run failed --native-probe; then exit 1; else test "$?" -eq 7; fi
echo 'launcher backend routing passed'
