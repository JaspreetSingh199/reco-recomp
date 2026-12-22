#!/usr/bin/env fish
# Recoil intro-to-menu attempt. Uses the retail AVI failure fallback; does not
# force a screen index, invoke menu callbacks, inject input, or fake APIs.
#
# Run:
#   cd ~/Desktop/HW/reco-recomp
#   git pull --ff-only origin runtime/v0-bootstrap
#   fish runtime/tools/recoil_intro_to_menu.fish
#
# Optional overrides:
#   set -x RECOIL_GAME_ROOT /path/to/installed/Recoil
#   set -x RECOIL_MFC_DLL /path/to/MFC42.DLL
#   set -x RECOIL_MSVC_DLL /path/to/MSVCP50.DLL
#   set -x RECOIL_CRT_DLL /path/to/MSVCRT.DLL
#
# The script builds locally and runs one bounded 2M-instruction probe. It
# preserves logs and the actual primary-surface PPM for inspection.

set -l REPO "$HOME/Desktop/HW/reco-recomp"
set -l RUNTIME "$REPO/runtime"
set -l STAMP (date "+%Y%m%d-%H%M%S")
set -g OUT "$HOME/recoil-intro-to-menu-$STAMP"
set -l GAME ""
set -l MFC ""
set -l MSVCP ""
set -l CRT ""
set -l STEPS 10000000
set -l WALL 15m

function fail
    echo "ERROR: $argv"
    echo "Output directory: $OUT"
    exit 1
end

function first_existing_file
    for candidate in $argv
        if test -f "$candidate"
            echo "$candidate"
            return 0
        end
    end
    return 1
end

function first_matching_file
    set -l directory $argv[1]
    set -l wanted $argv[2]
    if test -d "$directory"
        for candidate in (find "$directory" -maxdepth 1 -type f -iname "$wanted" -print 2>/dev/null)
            echo "$candidate"
            return 0
        end
    end
    return 1
end

function first_existing_root
    for candidate in $argv
        set -l video_dir (find "$candidate" -maxdepth 1 -type d -iname 'video' -print -quit 2>/dev/null)
        if test -f "$candidate/Recoil.exe"; and test -n "$video_dir"; and test -n (first_matching_file "$video_dir" 'zipperlogo.avi'); and test -n (first_matching_file "$video_dir" 'intro_01.avi'); and test -f "$candidate/zbd/image.zbd"; and test -d "$candidate/zbd/m1"; and test -f "$candidate/zbd/m1/zrdr.zbd"
            echo "$candidate"
            return 0
        end
    end
    # Search likely install locations; validate the actual retail layout.
    for search_root in "$HOME/Games" "$HOME/Desktop/HW" "$HOME/Development" "$HOME/Recoil_Extract"
        if test -d "$search_root"
            for exe in (find "$search_root" -type f -iname 'Recoil.exe' -print 2>/dev/null)
                set -l candidate (dirname "$exe")
                set -l video_dir (find "$candidate" -maxdepth 1 -type d -iname 'video' -print -quit 2>/dev/null)
                if test -n "$video_dir"; and test -n (first_matching_file "$video_dir" 'zipperlogo.avi'); and test -n (first_matching_file "$video_dir" 'intro_01.avi'); and test -f "$candidate/zbd/image.zbd"; and test -d "$candidate/zbd/m1"; and test -f "$candidate/zbd/m1/zrdr.zbd"
                    echo "$candidate"
                    return 0
                end
            end
        end
    end
    return 1
end
mkdir -p "$OUT"; or fail "cannot create $OUT"
test -d "$REPO/.git"; or fail "repository not found at $REPO"
test (git -C "$REPO" branch --show-current) = runtime/v0-bootstrap; or fail "checkout must be runtime/v0-bootstrap; refusing to run on another branch"

if set -q RECOIL_GAME_ROOT
    set GAME "$RECOIL_GAME_ROOT"
else
    set GAME (first_existing_root \
        "$HOME/Desktop/HW/Recoil_Game" \
        "$HOME/Desktop/HW/RecoilRetail" \
        "$HOME/RecoilRetail" \
        "$HOME/Games/Recoil" 2>/dev/null)
end
test -n "$GAME"; or fail "could not find a COMPLETE retail game root (Recoil.exe + video/*.avi + zbd/image.zbd + zbd/m1/zrdr.zbd); set RECOIL_GAME_ROOT to the reconstructed retail game directory"

if set -q RECOIL_MFC_DLL
    set MFC "$RECOIL_MFC_DLL"
else
    set MFC (first_existing_file \
        "$HOME/Recoil_Extract/msvc_dlls/mfc42.dll" \
        "$HOME/Development/recoil-recomp/game/mfc42.dll" \
        "$GAME/system32/mfc42.dll" \
        "$GAME/MFC42.DLL" 2>/dev/null)
end
if set -q RECOIL_MSVC_DLL
    set MSVCP "$RECOIL_MSVC_DLL"
else
    set MSVCP (first_existing_file \
        "$HOME/Recoil_Extract/msvc_dlls/MSVCP50.DLL" \
        "$HOME/Recoil_Extract/msvc_dlls/msvcp50.dll" \
        "$HOME/Development/recoil-recomp/game/MSVCP50.DLL" \
        "$HOME/Development/recoil-recomp/game/msvcp50.dll" \
        "$HOME/.local/share/wineprefixes/recoil/drive_c/windows/syswow64/MSVCP50.DLL" \
        "$HOME/.wine98/drive_c/windows/syswow64/MSVCP50.DLL" \
        "$GAME/system32/MSVCP50.DLL" \
        "$GAME/system32/msvcp50.dll" \
        "$GAME/MSVCP50.DLL" \
        "$GAME/msvcp50.dll" 2>/dev/null)
    if test -z "$MSVCP"
        for search_root in "$HOME/Recoil_Extract" "$HOME/Desktop/HW" "$HOME/Downloads" "$HOME/Games"
            if test -d "$search_root"
                set MSVCP (find "$search_root" -type f -iname 'msvcp50.dll' -print -quit 2>/dev/null)
                if test -n "$MSVCP"
                    break
                end
            end
        end
    end
end
if set -q RECOIL_CRT_DLL
    set CRT "$RECOIL_CRT_DLL"
else
    set CRT (first_existing_file \
        "$HOME/Recoil_Extract/crt_research/Msvc_DLLs/MSVCRT.DLL" \
        "$HOME/Development/recoil-recomp/game/MSVCRT.DLL" \
        "$GAME/system32/MSVCRT.DLL" \
        "$GAME/MSVCRT.DLL" 2>/dev/null)
end

test -f "$GAME/Recoil.exe"; or fail "missing $GAME/Recoil.exe"
test -f "$MFC"; or fail "MFC42.DLL not found; set RECOIL_MFC_DLL"
test -f "$MSVCP"; or fail "MSVCP50.DLL not found; set RECOIL_MSVC_DLL"
test -f "$CRT"; or fail "retail MSVCRT.DLL not found; set RECOIL_CRT_DLL"
set -l VIDEO_DIR (find "$GAME" -maxdepth 1 -type d -iname 'video' -print -quit 2>/dev/null)
test -n "$VIDEO_DIR"; or fail "missing video/ directory beside Recoil.exe"
set -l ZIPPERLOGO (first_matching_file "$VIDEO_DIR" 'zipperlogo.avi')
set -l INTRO_AVI (first_matching_file "$VIDEO_DIR" 'intro_01.avi')
test -n "$ZIPPERLOGO"; or fail "missing video/zipperlogo.avi"
test -n "$INTRO_AVI"; or fail "missing video/intro_01.avi"
test -f "$GAME/zbd/image.zbd"; or fail "missing zbd/image.zbd"
test -f "$GAME/zbd/m1/zrdr.zbd"; or fail "missing Mission 1 archive zbd/m1/zrdr.zbd"

set -l MESSAGES "$GAME/messages.dll"
if not test -f "$MESSAGES"
    set MESSAGES "$GAME/MESSAGES.DLL"
end
test -f "$MESSAGES"; or fail "messages.dll is expected beside Recoil.exe (runtime auto-side-loads it)"

begin
    echo "BRANCH="(git -C "$REPO" branch --show-current)
    git -C "$REPO" status --short --branch
    echo "GAME_ROOT=$GAME"
    echo "MFC42=$MFC"
    echo "MSVCP50=$MSVCP"
    echo "MSVCRT=$CRT"
    echo "INSTRUCTION_LIMIT=$STEPS"
    echo "CONTROL_FLOW_TRACE=enabled (RECOIL_CF_TRACE=1)"
    for f in "$GAME/Recoil.exe" "$MFC" "$MSVCP" "$CRT" "$ZIPPERLOGO" "$INTRO_AVI" "$GAME/zbd/image.zbd" "$GAME/zbd/m1/zrdr.zbd"
        file "$f"
        sha256sum "$f"
    end
end > "$OUT/00-preflight.txt" 2>&1

echo "Output: $OUT"
echo "Game:   $GAME"
echo "Starting local release build..."
begin
    cd "$RUNTIME"
    cargo build --release
    set -l result $status
    echo "BUILD_EXIT_STATUS=$result"
    echo $result > "$OUT/01-build-exit.txt"
    test $result -eq 0
end > "$OUT/01-build.log" 2>&1
or fail "release build failed; see $OUT/01-build.log"

echo "Running natural retail intro fallback path..."
begin
    cd "$RUNTIME"
    env RECOIL_EIP_TRACE=1 \
        RECOIL_MFC_TRACE=1 \
        RECOIL_WINDOW_TRACE=1 \
        RECOIL_AVI_TRACE=1 \
        RECOIL_MCI_TRACE=1 \
        RECOIL_FRAMEBUFFER_OUT="$OUT/recoil-frame.ppm" \
        timeout "$WALL" cargo run --release -- boot-probe "$GAME/Recoil.exe" \
            --max-steps "$STEPS" \
            --guest-path 'C:\\Recoil\\Recoil.exe' \
            --module "MFC42.DLL=$MFC" \
            --module "MSVCP50.DLL=$MSVCP" \
            --module "MSVCRT.DLL=$CRT"
    set -l result $status
    echo "PROBE_EXIT_STATUS=$result"
    echo $result > "$OUT/02-probe-exit.txt"
end 2>&1 | tee "$OUT/02-probe.log"

begin
    echo "=== AVI / intro fallback ==="
    rg -n -i 'AVIStreamOpenFromFileA|AVIERR_|INITIAL_SCREEN_ANIMATION_GATE|intro|zipperlogo|intro_01' "$OUT/02-probe.log"
    echo
    echo "=== Retail manager callback / polling path ==="
    rg -n "MANAGER_CALLBACK_TRACE" "$OUT/02-probe.log"
    echo
    echo "=== Control-flow around repeated 0x0048AE70 path ==="
    rg -n 'CF_TRANSFER.*(instruction=0x0048ae|new_eip=0x0048ae|return_address=0x0048ae)' "$OUT/02-probe.log" | tail -n 250
    echo
    echo "=== Screen/event progression ==="
    rg -n 'SCREEN_MANAGER_STATE|SCREEN_ACCEPT_CALLBACK_ENTER|EVENT_CALLBACK_ENTER|WAIT_MESSAGE_IDLE|MESSAGE_QUEUE_IDLE|00443160|00442c10|00442a50|004f3e70' "$OUT/02-probe.log"
    echo
    echo "=== Stop / framebuffer ==="
    rg -n 'Instructions executed:|Stop:|EIP:|EAX:|ECX:|EDX:|EBX:|ESI:|EDI:|EBP:|ESP:|FS base:|DirectDraw state:|Framebuffer:' "$OUT/02-probe.log"
end > "$OUT/03-analysis.txt" 2>&1

begin
    echo "Output: $OUT"
    echo "Finished: "(date --iso-8601=seconds)
    echo "Branch: "(git -C "$REPO" branch --show-current)
    git -C "$REPO" status --short --branch
    echo
    find "$OUT" -maxdepth 1 -type f -printf '%f %s bytes\n' | sort
    echo
    echo "No CI invoked; no main branch, retail files, saves, or Wine prefix modified."
end | tee "$OUT/04-bundle-index.txt"

echo
echo "DONE. Upload the complete directory: $OUT"
echo "The PPM, if written, is the runtime framebuffer—not a desktop screenshot."
