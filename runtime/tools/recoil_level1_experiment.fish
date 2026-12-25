#!/usr/bin/env fish
# Experimental retail Level 1 route.
#
# This deliberately uses the existing opt-in WM_COMMAND harness to drive the
# retail MFC command handlers through the guest message queue and WndProc.
# It does not call guest handlers directly or write screen-manager state.
#
# Sequence:
#   Game -> Start (0x0068)
#   Campaigns -> C1: Island Storm (0x9c55), gated on active screen 0x004f3e70
#
# The campaign screen is expected to advance through the retail game-screen
# callback. This is an experiment, not a claim that Level 1 is already playable.

set -l REPO "$HOME/Desktop/HW/reco-recomp"
set -l RUNTIME "$REPO/runtime"
set -l GAME "$HOME/Desktop/HW/Recoil_Game/Recoil.exe"
set -l MFC "$HOME/Recoil_Extract/msvc_dlls/mfc42.dll"
set -l CRT "$HOME/Recoil_Extract/crt_research/Msvc_DLLs/MSVCRT.DLL"
set -l STAMP (date "+%Y%m%d-%H%M%S")
set -l OUT "$HOME/recoil-level1-experiment-$STAMP"
set -l PROBE_LIMIT 100000000
set -l WALL_LIMIT 45m

function require_file
    if not test -f "$argv[1]"
        echo "MISSING: $argv[1]"
        return 1
    end
end

mkdir -p "$OUT"
or exit 1

echo "RECOIL LEVEL 1 EXPERIMENT"
echo "Dispatcher: dispatch_discovery.rs (Cargo feature: discovery-dispatch)"
echo "CPU discovery bypass: RECOIL_DISCOVERY_MODE=1"
echo "Provider-error continuation: RECOIL_DISCOVERY_CONTINUE_ON_PROVIDER_ERROR=1"
echo "Continuation policy: synthesize zero only after provider errors; stop on CPU/guest fatal faults or probe safety limits."
echo "Output: $OUT"
echo "Started: "(date --iso-8601=seconds)
echo "Sequence: Game -> Start (0x0068), then C1: Island Storm (0x9c55)"
echo "Campaign command is gated until active screen object 0x004f3e70."
echo "Optional RECOIL_INJECT_COMMAND_HWND is inherited when exported."
echo "Instruction cap: $PROBE_LIMIT; wall cap: $WALL_LIMIT"

if not test -d "$REPO/.git"
    echo "Repository not found: $REPO"
    exit 2
end
if test (git -C "$REPO" branch --show-current) != "work/discovery-shadow"
    echo "Refusing to run outside work/discovery-shadow."
    exit 3
end
for f in "$GAME" "$MFC" "$CRT"
    require_file "$f"
    or exit 2
end

begin
    cd "$REPO"
    echo "BRANCH="(git branch --show-current)
    git status --short --branch
    git log -5 --oneline
    sha256sum "$GAME" "$MFC" "$CRT"
    echo
    echo "LEVEL 1 ASSET PREFLIGHT (informational; no files are modified)"
    for relative in "fmv.zrd" "Video/zipperlogo.avi" "Video/intro_01.avi" "zbd/image.zbd" "zbd/m1/gamez.zbd" "zbd/m1/zrdr.zbd"
        if test -f "$HOME/Desktop/HW/Recoil_Game/$relative"
            echo "FOUND $relative"
        else
            echo "MISSING $relative"
        end
    end
end > "$OUT/01-preflight.log" 2>&1

begin
    cd "$RUNTIME"
    cargo fmt --check
    set -l fmt_result $status
    echo "CARGO_FMT_EXIT_STATUS=$fmt_result"
    echo $fmt_result > "$OUT/02-fmt-exit-status.txt"
    if test $fmt_result -ne 0
        exit $fmt_result
    end
    cargo test --all-targets
    set -l result $status
    echo "CARGO_TEST_EXIT_STATUS=$result"
    echo $result > "$OUT/02-test-exit-status.txt"
    if test $result -ne 0
        exit $result
    end
end > "$OUT/02-cargo-test.log" 2>&1
or begin
    echo "Formatting/tests failed; refusing to launch the retail probe. See $OUT/02-cargo-test.log"
    exit 4
end

begin
    cd "$RUNTIME"
    cargo build --release --features discovery-dispatch
    set -l result $status
    echo "CARGO_BUILD_EXIT_STATUS=$result"
    echo $result > "$OUT/03-build-exit-status.txt"
    if test $result -ne 0
        exit $result
    end
end > "$OUT/03-cargo-build.log" 2>&1
or begin
    echo "Release build failed. See $OUT/03-cargo-build.log"
    exit 5
end

begin
    cd "$RUNTIME"
    env \
        RECOIL_DISCOVERY_MODE=1 \
        RECOIL_DISCOVERY_CONTINUE_ON_PROVIDER_ERROR=1 \
        RECOIL_API_TRACE=1 \
        RECOIL_EIP_TRACE=1 \
        RECOIL_MFC_TRACE=1 \
        RECOIL_MANAGER_TRACE=1 \
        RECOIL_AVI_TRACE=1 \
        RECOIL_DINPUT_TRACE=1 \
        RECOIL_MENU_TRACE=1 \
        RECOIL_WINDOW_TRACE=1 \
        RECOIL_INJECT_COMMAND_SEQUENCE="0x68,0x9c55@0x004f3e70" \
        RECOIL_FRAMEBUFFER_OUT="$OUT/recoil-frame.ppm" \
        timeout "$WALL_LIMIT" cargo run --release --features discovery-dispatch -- boot-probe "$GAME" \
            --max-steps "$PROBE_LIMIT" \
            --guest-path 'C:\Recoil\Recoil.exe' \
            --module "mfc42.dll=$MFC" \
            --module "msvcrt.dll=$CRT"
    set -l result $status
    echo "PROBE_EXIT_STATUS=$result"
    echo $result > "$OUT/04-probe-exit-status.txt"
end 2>&1 | tee "$OUT/04-level1-probe.log"

begin
    echo "Injected commands:"
    rg -n 'INJECT_WM_COMMAND|SINGLE_PLAYER_START_COMMAND|CAMPAIGN_MENU_COMMAND' "$OUT/04-level1-probe.log"
    echo
    echo "Retail screen transitions:"
    rg -n 'SCREEN_MANAGER_STATE|SCREEN_DISPATCH_EVENT|SCREEN_SELECTION_ACCEPTED|SCREEN_EVENT_CONSUMED|INITIAL_SCREEN_ANIMATION_GATE|CAMPAIGN_SCREEN_ACCEPT_ENTER|CAMPAIGN_SCREEN_TRANSITION_CHECK|GAME_SCREEN_EVENT_ENQUEUE|GAME_SCREEN_ACCEPT_CALLBACK_ENTER|CAMPAIGN_RESOURCE_INIT' "$OUT/04-level1-probe.log"
    echo
    echo "All invoked API calls (raw events):"
    rg -n '^API ' "$OUT/04-level1-probe.log"
    echo
    echo "All invoked API calls (unique identities):"
    rg '^API ' "$OUT/04-level1-probe.log" | sed -E 's/ ret=.*//' | sort | uniq -c
    echo
    echo "Unimplemented import discovery (raw events):"
    rg -n '^DISCOVERY_BYPASS |^DISCOVERY_PROVIDER_ERROR_BYPASS ' "$OUT/04-level1-probe.log"
    echo
    echo "Unimplemented import discovery (unique counts):"
    rg '^DISCOVERY_BYPASS ' "$OUT/04-level1-probe.log" | sed -E 's/ eip=.*//' | sort | uniq -c
    echo
    echo "Asset/video and stop evidence:"
    rg -n 'AVI_STREAM_OPEN_UNAVAILABLE|DINPUT_|CREATEWINDOW|MENU_|Instructions executed:|Stop:|Framebuffer:' "$OUT/04-level1-probe.log"
end > "$OUT/05-level1-analysis.txt" 2>&1

echo
echo "Experiment finished: "(date --iso-8601=seconds)
echo "Evidence directory: $OUT"
echo "Upload the complete directory, including recoil-frame.ppm."
echo "A game-screen callback is not yet proof of a rendered/controllable Level 1."
