#!/usr/bin/env fish
# Fast, explicit launch path for the isolated Recoil discovery runtime.
# Deliberately skips tests; it still builds the current branch before launch.
# This is an experimental boot probe, not a claim of playable gameplay.

set -l REPO (path resolve (dirname (status filename))/../..)
set -l RUNTIME "$REPO/runtime"
set -l GAME "$HOME/Desktop/HW/Recoil_Game/Recoil.exe"
set -l MFC "$HOME/Recoil_Extract/msvc_dlls/mfc42.dll"
set -l CRT "$HOME/Recoil_Extract/crt_research/Msvc_DLLs/MSVCRT.DLL"
set -l OUT "$HOME/recoil-launch-"(date "+%Y%m%d-%H%M%S")
set -l STEPS 100000000
set -l WALL 45m
set -q RECOIL_LAUNCH_OUT; and set OUT "$RECOIL_LAUNCH_OUT"
set -q RECOIL_LAUNCH_STEPS; and set STEPS "$RECOIL_LAUNCH_STEPS"
set -q RECOIL_LAUNCH_TIMEOUT; and set WALL "$RECOIL_LAUNCH_TIMEOUT"

set -l trace_env RECOIL_EIP_TRACE=1 RECOIL_MFC_TRACE=1 RECOIL_MANAGER_TRACE=1
if set -q RECOIL_LAUNCH_TRACE; and test "$RECOIL_LAUNCH_TRACE" = 0
    set trace_env
end

# Start through the retail Game menu unless a command experiment was supplied.
set -l command_env
if not set -q RECOIL_INJECT_COMMAND_SEQUENCE; and not set -q RECOIL_INJECT_COMMAND
    set command_env RECOIL_INJECT_COMMAND=0x68
end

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

mkdir "$OUT"
or exit 5
set -l guest_fs "$OUT/guest-fs"
set -q RECOIL_RUNTIME_FS; and set guest_fs "$RECOIL_RUNTIME_FS"

begin
    cd "$REPO"
    echo "BRANCH="(git branch --show-current)
    echo "HEAD="(git rev-parse HEAD)
    echo "COMMAND=$RECOIL_INJECT_COMMAND $command_env"
    echo "COMMAND_SEQUENCE=$RECOIL_INJECT_COMMAND_SEQUENCE"
    echo "MAX_STEPS=$STEPS"
    echo "WALL_TIMEOUT=$WALL"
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
    test $result -eq 0
end > "$OUT/02-build.log" 2>&1
if test $status -ne 0
    echo "Build failed. See $OUT/02-build.log"
    exit (cat "$OUT/02-build-exit-status.txt")
end

echo "Launching retail Recoil through the experimental runtime..."
echo "Evidence: $OUT"
begin
    cd "$RUNTIME"
    env -u RECOIL_DISCOVERY_MODE -u RECOIL_DISCOVERY_CONTINUE_ON_PROVIDER_ERROR \
        -u RECOIL_EIP_TRACE -u RECOIL_MFC_TRACE -u RECOIL_MANAGER_TRACE \
        RECOIL_RUNTIME_FS="$guest_fs" \
        RECOIL_FAULT_TRACE=1 \
        $trace_env \
        RECOIL_AVI_TRACE=1 \
        RECOIL_DINPUT_TRACE=1 \
        RECOIL_MENU_TRACE=1 \
        RECOIL_WINDOW_TRACE=1 \
        $command_env \
        RECOIL_FRAMEBUFFER_OUT="$OUT/recoil-frame.ppm" \
        timeout "$WALL" cargo run --release --features discovery-dispatch -- boot-probe "$GAME" \
            --max-steps "$STEPS" \
            --guest-path 'C:\\Recoil\\Recoil.exe' \
            --module "mfc42.dll=$MFC" \
            --module "msvcrt.dll=$CRT"
    set -l result $status
    echo "PROBE_EXIT_STATUS=$result"
    echo $result > "$OUT/03-probe-exit-status.txt"
end > "$OUT/03-probe.log" 2>&1

echo
echo "Launch finished. Evidence directory: $OUT"
if test -f "$OUT/recoil-frame.ppm"
    file "$OUT/recoil-frame.ppm"
else
    echo "No framebuffer was captured."
end
exit (cat "$OUT/03-probe-exit-status.txt")
