#!/usr/bin/env fish
# Use external Wine; do not modify the user's existing prefix or game files.
set -l runtime (path resolve (dirname (status filename))/..)
set -l config ~/.config/recoil-runtime
set -q XDG_CONFIG_HOME[1]; and set config "$XDG_CONFIG_HOME/recoil-runtime"
set -l state ~/.local/state/recoil-runtime
set -q XDG_STATE_HOME[1]; and set state "$XDG_STATE_HOME/recoil-runtime"
set -l prefix "$state/native-wine"
set -l build "$runtime/target/native32"
type -q wine; or begin; echo "Install Wine with PE32 support." >&2; exit 1; end
umask 077
mkdir -p "$build" "$state/logs"; or exit 1
switch "$argv[1]"
case --probe
    type -q i686-w64-mingw32-gcc; or begin; echo "Install i686 MinGW GCC." >&2; exit 1; end
    i686-w64-mingw32-gcc -Wall -Wextra -O2 -shared -Wl,--kill-at -o "$build/recoilbridge.dll" "$runtime/native32/bridge.c"; or exit 1
    i686-w64-mingw32-gcc -Wall -Wextra -O2 -o "$build/bridge_test.exe" "$runtime/native32/bridge_test.c"; or exit 1
    cd "$build"; or exit 1
    env WINEPREFIX="$prefix" wine ./bridge_test.exe
    exit $status
case --baseline
    test -r "$config/install"; or begin; echo "Run play_recoil.fish --setup first." >&2; exit 1; end
    set -l files (string split \n < "$config/install")
    test -f "$files[1]"; or exit 1
    set -l logfile (mktemp "$state/logs/native-XXXXXX"); or exit 1
    echo "Native Wine baseline log: $logfile"
    cd (dirname "$files[1]"); or exit 1
    env WINEPREFIX="$prefix" wine "$files[1]" >"$logfile" 2>&1
    exit $status
case '*'
    echo "Usage: native_recoil.fish --probe | --baseline"
    exit 1
end
