#!/usr/bin/env fish
# Recoil main-menu campaign: validate, build, then run one continuous guest probe.
#
# Run:
#   cd ~/Desktop/HW/reco-recomp
#   git pull --ff-only origin runtime/v0-bootstrap
#   fish runtime/tools/recoil_main_menu_campaign.fish
#
# This is a LOCAL campaign. It never triggers CI and never changes main.
# It does not modify the retail executable, game assets, saves, or Wine prefix.
# Cargo may update only its normal target/ build cache.
#
# Important evidence boundary:
# - The probe is one continuous execution from process startup, not a sequence
#   of restarted probes with larger budgets.
# - 100,000,000 guest instructions is the hard instruction cap; 45 minutes is
#   the wall-clock cap. A timeout or budget stop is reported honestly.
# - The current runtime does not expose a verified "main menu reached" stop
#   condition. The script records screen-manager transitions and the known
#   main-menu candidate object 0x004F3E70, then saves the framebuffer for review.
# - It never forces screen state, fakes DirectPlay/DirectInput success, or
#   injects menu commands. A candidate marker is not proof of a visible menu.

set -l REPO "$HOME/Desktop/HW/reco-recomp"
set -l RUNTIME "$REPO/runtime"
set -l GAME "$HOME/Desktop/HW/Recoil_Game/Recoil.exe"
set -l MFC "$HOME/Recoil_Extract/msvc_dlls/mfc42.dll"
set -l CRT "$HOME/Recoil_Extract/crt_research/Msvc_DLLs/MSVCRT.DLL"
set -l STAMP (date "+%Y%m%d-%H%M%S")
set -l OUT "$HOME/recoil-main-menu-campaign-$STAMP"
set -l PROBE_LIMIT 100000000
set -l WALL_LIMIT 45m

function section
    echo
    echo "================================================================"
    echo $argv
    echo "================================================================"
end

function require_file
    if not test -f "$argv[1]"
        echo "MISSING: $argv[1]"
        return 1
    end
    return 0
end

mkdir -p "$OUT"
if test $status -ne 0
    echo "Could not create output directory: $OUT"
    exit 1
end

section "RECOIL MAIN-MENU CAMPAIGN"
echo "Output: $OUT"
echo "Started: "(date --iso-8601=seconds)
echo "Repository: $REPO"
echo "Instruction cap: $PROBE_LIMIT"
echo "Wall-clock cap: $WALL_LIMIT"

if not test -d "$REPO/.git"
    echo "Repository not found: $REPO"
    exit 2
end

for f in "$GAME" "$MFC" "$CRT"
    if not require_file "$f"
        echo "Fix the path in this script before retrying."
        exit 2
    end
end

section "1. INPUT HASHES AND GIT STATE"
begin
    cd "$REPO"
    echo "BRANCH="(git branch --show-current)
    git status --short --branch
    git log -8 --decorate --oneline
    echo
    for f in "$GAME" "$MFC" "$CRT"
        file "$f"
        sha256sum "$f"
        stat -c 'size=%s bytes modified=%y' "$f"
    end
end > "$OUT/01-preflight.txt" 2>&1

if test (git -C "$REPO" branch --show-current) != "runtime/v0-bootstrap"
    echo "Refusing to run: expected branch runtime/v0-bootstrap."
    echo "See $OUT/01-preflight.txt"
    exit 3
end

section "2. LOCAL TEST SUITE"
begin
    cd "$RUNTIME"
    echo "Starting cargo test at "(date --iso-8601=seconds)
    cargo test
    set -l result $status
    echo "CARGO_TEST_EXIT_STATUS=$result"
    echo "Finished at "(date --iso-8601=seconds)
    echo $result > "$OUT/02-test-exit-status.txt"
end > "$OUT/02-cargo-test.log" 2>&1

section "3. RELEASE BUILD"
begin
    cd "$RUNTIME"
    echo "Starting cargo build --release at "(date --iso-8601=seconds)
    cargo build --release
    set -l result $status
    echo "CARGO_BUILD_EXIT_STATUS=$result"
    echo "Finished at "(date --iso-8601=seconds)
    echo $result > "$OUT/03-build-exit-status.txt"
end > "$OUT/03-cargo-build.log" 2>&1

if not test -x "$RUNTIME/target/release/recoil-runtime"
    echo "Release binary missing after build; campaign cannot continue."
    exit 4
end

section "4. CONTINUOUS GUEST EXECUTION TOWARD THE MAIN MENU"
echo "No synthetic input or API success is injected."
echo "Tracing: Recoil EIP, MFC callbacks, screen/event transitions."
echo "Framebuffer output: $OUT/recoil-frame.ppm"
begin
    cd "$RUNTIME"
    echo "Probe started at "(date --iso-8601=seconds)
    env RECOIL_EIP_TRACE=1 RECOIL_MFC_TRACE=1 RECOIL_FRAMEBUFFER_OUT="$OUT/recoil-frame.ppm" \
        timeout "$WALL_LIMIT" cargo run --release -- boot-probe "$GAME" \
            --max-steps "$PROBE_LIMIT" \
            --module "mfc42.dll=$MFC" \
            --module "msvcrt.dll=$CRT"
    set -l result $status
    echo
    echo "PROBE_EXIT_STATUS=$result"
    echo "Probe finished at "(date --iso-8601=seconds)
    echo $result > "$OUT/04-probe-exit-status.txt"
end 2>&1 | tee "$OUT/04-main-menu-probe.log"

section "5. MAIN-MENU CANDIDATE AND STOP ANALYSIS"
begin
    echo "Screen-manager transitions:"
    rg -n 'SCREEN_MANAGER_STATE|SCREEN_ACCEPT_CALLBACK_ENTER|EVENT_CALLBACK_ENTER|WAIT_MESSAGE_IDLE|MESSAGE_QUEUE_IDLE' "$OUT/04-main-menu-probe.log"
    echo
    echo "Known main-menu candidate object 0x004F3E70:"
    rg -n -i '004f3e70|screen=.*004f3e70' "$OUT/04-main-menu-probe.log"
    echo
    echo "Stop and render summary:"
    rg -n 'Instructions executed:|EIP:|EAX:|ESP:|EBP:|FS base:|Stop:|DirectDraw state:|Framebuffer:' "$OUT/04-main-menu-probe.log"
end > "$OUT/05-menu-analysis.txt" 2>&1

if rg -q -i 'SCREEN_MANAGER_STATE.*004f3e70|SCREEN_ACCEPT_CALLBACK_ENTER.*object=0x004f3e70|EVENT_CALLBACK_ENTER.*object=0x004f3e70' "$OUT/04-main-menu-probe.log"
    echo "MAIN_MENU_CANDIDATE_REACHED=1" | tee -a "$OUT/05-menu-analysis.txt"
else
    echo "MAIN_MENU_CANDIDATE_REACHED=0 (not observed in captured trace)" | tee -a "$OUT/05-menu-analysis.txt"
end

section "6. FINAL STATE"
begin
    echo "Generated: "(date --iso-8601=seconds)
    echo "Branch: "(git -C "$REPO" branch --show-current)
    git -C "$REPO" status --short --branch
    echo
    find "$OUT" -maxdepth 1 -type f -printf '%f %s bytes\n' | sort
    echo
    echo "Output directory: $OUT"
    echo "No CI was invoked."
    echo "No retail game files, saves, Wine prefix, or main branch were modified."
end | tee "$OUT/06-bundle-index.txt"

echo
echo "CAMPAIGN FINISHED. Upload the complete directory as an archive."
echo "If the framebuffer exists, include recoil-frame.ppm."
