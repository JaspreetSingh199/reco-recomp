#!/bin/sh
# Launcher contract test: synthetic files and mock executables only.
set -eu
unset RECOIL_EUROSTILE_FAMILY RECOIL_SYSTEM_FONTS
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
for sub in play-native/i686-unknown-linux-gnu/release play-native-probe/i686-unknown-linux-gnu/release play-native-hardware/i686-unknown-linux-gnu/release; do
    mkdir -p "$runtime/target/$sub"
    cat > "$runtime/target/$sub/recoil-runtime" <<'MOCK'
#!/bin/sh
printf 'arg=%s\n' "$@"
printf 'window=%s fullscreen=%s gpu=%s file_trace=%s runtime_fs=%s\n' "${RECOIL_NATIVE_WINDOW-}" "${RECOIL_FULLSCREEN-}" "${RECOIL_D3D2-}" "${RECOIL_FILE_TRACE-}" "${RECOIL_RUNTIME_FS-}"
printf 'fps=%s audio=%s\n' "${RECOIL_FPS-}" "${RECOIL_AUDIO-}"
printf 'frontend=%s\n' "${RECOIL_FRONTEND-}"
printf 'internal=%s\n' "${RECOIL_INTERNAL_RESOLUTION-}"
printf 'system_fonts=%s\n' "${RECOIL_SYSTEM_FONTS-}"
printf 'threads=%s volume=%s size=%sx%s\n' "${RECOIL_NATIVE_COOPERATIVE_THREADS-}" "${RECOIL_AUDIO_VOLUME-}" "${RECOIL_WINDOW_WIDTH-}" "${RECOIL_WINDOW_HEIGHT-}"
printf 'font=%s family=%s capture=%s settings_path=%s\n' "${RECOIL_FONT_PREFERENCE-}" "${RECOIL_EUROSTILE_FAMILY-}" "${RECOIL_AUTO_CAPTURE-}" "${RECOIL_SETTINGS_PATH-}"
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
run default
log default | grep -Fx 'fps=60 audio=1'
log default | grep -Fx 'frontend='
log default | grep -Fx 'system_fonts=1'
RECOIL_SYSTEM_FONTS=0 run bitmap
log bitmap | grep -Fx 'system_fonts=0'
run frontend --frontend
log frontend | grep -Fx 'frontend=1'
log frontend | grep -Fx 'arg=native-bind-live'
log frontend | grep -Fx 'fps=60 audio=1'
if run invalidfrontend --frontend --native-probe; then exit 1; fi
log default | grep -Fx 'arg=native-bind-live'
log default | grep -Fx 'arg=--probe-game'
log default | grep -F 'window=1 fullscreen= gpu= file_trace=1'
log default | grep -Fx 'threads=1 volume=100 size=640x480'
run probe --native-probe
log probe | grep -Fx 'arg=native-bind-live'
log probe | grep -Fx 'arg=--probe-game'
log probe | grep -Fx 'system_fonts='
log probe | grep -Fx "arg=$game"
log probe | grep -F 'window= fullscreen= gpu= file_trace=1'
run native --native --fullscreen --fps 30 --audio
log native | grep -Fx 'fps=30 audio=1'
log native | grep -F 'window=1 fullscreen=1 gpu= file_trace=1'
run hardware --fps 0 --native --hardware --no-audio
log hardware | grep -Fx 'fps=0 audio='
log hardware | grep -F 'window=1 fullscreen= gpu=1 file_trace=1'
# Migrate a legacy six-line configuration without losing its values.
printf '%s\n' windowed software 30 1 80 800x600 > "$tmp/config/recoil-runtime/settings"
run legacy
log legacy | grep -Fx 'fps=30 audio=1'
log legacy | grep -Fx 'threads=1 volume=80 size=800x600'
run prefs --configure --resolution 1280x960 --volume 35 --fps 45 --fullscreen --font liberation-sans --no-auto-capture
run saved
log saved | grep -Fx 'fps=45 audio=1'
log saved | grep -Fx 'threads=1 volume=35 size=1280x960'
log saved | grep -F 'window=1 fullscreen=1'
log saved | grep -Fx "font=liberation-sans family=Liberation Sans capture=0 settings_path=$tmp/config/recoil-runtime/settings"
run font_override --font bitmap --windowed
log font_override | grep -Fx 'system_fonts=0'
log font_override | grep -Fx "font=bitmap family= capture=0 settings_path=$tmp/config/recoil-runtime/settings"
RECOIL_EUROSTILE_FAMILY=Arial run env_font
log env_font | grep -Fx "font=liberation-sans family=Arial capture=0 settings_path=$tmp/config/recoil-runtime/settings"
run settings --settings | grep -Fx 'Font: liberation-sans'
if run invalidfont --font bogus; then exit 1; fi
run override --fps 60 --windowed --no-audio
log override | grep -Fx 'fps=60 audio='
run settings --settings | grep -Fx 'FPS: 45'
# Existing 8-line settings migrate; explicit internal size is independent of window size.
printf '%s\n' windowed software 60 1 100 640x480 auto 1 > "$tmp/config/recoil-runtime/settings"
run migrate8
log migrate8 | grep -Fx 'internal=retail'
run wide --configure --hardware --resolution 1920x1080 --internal-resolution 1280x720
run widesaved
log widesaved | grep -Fx 'internal=1280x720'
log widesaved | grep -Fx 'threads=1 volume=100 size=1920x1080'
run softwarefallback --software
log softwarefallback | grep -Fx 'internal=retail'
run settings --settings | grep -Fx 'Internal resolution: 1280x720'
if run invalidwide --software --internal-resolution 1920x1080; then exit 1; fi
if run boguswide --hardware --internal-resolution 2000x1000; then exit 1; fi
if run invalidvolume --volume 101; then exit 1; fi
if run invalidresolution --resolution 0x0; then exit 1; fi
# Reset can recover even a malformed settings file.
printf 'broken\n' > "$tmp/config/recoil-runtime/settings"
run restore --reset-settings
run restored
log restored | grep -Fx 'fps=60 audio=1'
log restored | grep -Fx 'threads=1 volume=100 size=640x480'
log restored | grep -Fx "font=auto family= capture=1 settings_path=$tmp/config/recoil-runtime/settings"
if run invalid --native-probe --hardware; then exit 1; fi
if run invalidfps --native --fps -1; then exit 1; fi
if run missingfps --native --fps; then exit 1; fi
if run duplicatefps --fps 30 --native --fps 60; then exit 1; fi
if run highfps --native --fps 1001; then exit 1; fi
if MOCK_EXIT=7 run failed --native-probe; then exit 1; else test "$?" -eq 7; fi
echo 'launcher backend routing passed'
