#!/usr/bin/env fish
# Fast, explicit launch path for the isolated Recoil discovery runtime.
# Deliberately skips tests; it still builds the current branch before launch.
# This is an experimental boot probe, not a claim of playable gameplay.

set -l REPO "$HOME/Desktop/HW/reco-recomp"
set -l RUNTIME "$REPO/runtime"
set -l GAME "$HOME/Desktop/HW/Recoil_Game/Recoil.exe"
set -l MFC "$HOME/Recoil_Extract/msvc_dlls/mfc42.dll"
set -l CRT "$HOME/Recoil_Extract/crt_research/Msvc_DLLs/MSVCRT.DLL"
set -l OUT "$HOME/recoil-launch-"(date "+%Y%m%d-%H%M%S")
set -l STEPS 100000000
set -l WALL 45m

if not test -d "$REPO/.git"
    echo "Repository not found: $REPO"
    exit 2
end
if test (git -C "$REPO" branch --show-current) != "work/discovery-shadow"
    echo "Refusing to launch outside work/discovery-shadow."
    exit 3
end
for f in "$GAME" "$MFC" "$CRT"
    if not test -f "$f"
        echo "Missing required file: $f"
        exit 4
    end
end

mkdir -p "$OUT"
or exit 5

begin
    cd "$REPO"
    echo "BRANCH="(git branch --show-current)
    echo "HEAD="(git rev-parse HEAD)
    git status --short --branch
    sha256sum "$GAME" "$MFC" "$CRT"
end > "$OUT/01-preflight.log" 2>&1

echo "Building discovery runtime (tests intentionally skipped)..."
begin
    cd "$RUNTIME"
    cargo build --release --features discovery-dispatch
    set -l result $status
    echo "BUILD_EXIT_STATUS=$result"
    echo $result > "$OUT/02-build-exit-status.txt"
    if test $result -ne 0
        echo "Build failed. See $OUT/02-build.log"
        exit $result
    end
end > "$OUT/02-build.log" 2>&1

echo "Launching retail Recoil through the experimental runtime..."
echo "Evidence: $OUT"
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
        timeout "$WALL" cargo run --release --features discovery-dispatch -- boot-probe "$GAME" \
            --max-steps "$STEPS" \
            --guest-path 'C:\\Recoil\\Recoil.exe' \
            --module "mfc42.dll=$MFC" \
            --module "msvcrt.dll=$CRT"
    set -l result $status
    echo "PROBE_EXIT_STATUS=$result"
    echo $result > "$OUT/03-probe-exit-status.txt"
end 2>&1 | tee "$OUT/03-probe.log"

echo
echo "Launch finished. Evidence directory: $OUT"
if test -f "$OUT/recoil-frame.ppm"
    file "$OUT/recoil-frame.ppm"
else
    echo "No framebuffer was captured."
end
echo "This is a diagnostic launch; inspect logs before treating it as gameplay."
