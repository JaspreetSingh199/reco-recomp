#!/usr/bin/env fish
# Recoil boot investigation bundle
# Run from any directory with: fish recoil_boot_diagnostics.fish
#
# Safety:
# - Read-only with respect to the repository and retail game files.
# - Does NOT reset, clean, stash, checkout, commit, push, or trigger CI.
# - Does NOT modify the Wine prefix, saves, or original game assets.
# - Runs one bounded native-DLL boot probe and gathers evidence.
#
# Output:
#   ~/recoil-boot-diagnostics-YYYYMMDD-HHMMSS/
# The directory contains the complete probe log, disassembly, hashes,
# source/branch state, and relevant project handoff notes.

set -l REPO "$HOME/Desktop/HW/reco-recomp"
set -l RUNTIME "$REPO/runtime"
set -l GAME "$HOME/Desktop/HW/Recoil_Game/Recoil.exe"
set -l MFC "$HOME/Recoil_Extract/msvc_dlls/mfc42.dll"
set -l CRT "$HOME/Recoil_Extract/crt_research/Msvc_DLLs/MSVCRT.DLL"
set -l STAMP (date "+%Y%m%d-%H%M%S")
set -l OUT "$HOME/recoil-boot-diagnostics-$STAMP"

mkdir -p "$OUT"
if test $status -ne 0
    echo "Could not create output directory: $OUT"
    exit 1
end

function section
    echo
    echo "================================================================"
    echo $argv
    echo "================================================================"
end

function capture
    set -l name $argv[1]
    set -e argv[1]
    begin
        echo "COMMAND: $argv"
        eval $argv
        echo "EXIT_STATUS=$status"
    end > "$OUT/$name" 2>&1
end

section "RECOIL BOOT DIAGNOSTICS"
echo "Output directory: $OUT"
echo "Repository: $REPO"
echo "Generated: "(date --iso-8601=seconds)

section "1. INPUT FILE VALIDATION"
for f in "$GAME" "$MFC" "$CRT"
    if test -f "$f"
        echo "FOUND: $f"
        file "$f"
        sha256sum "$f"
        stat -c 'size=%s bytes modified=%y' "$f"
    else
        echo "MISSING: $f"
    end
end | tee "$OUT/01-input-files.txt"

if not test -d "$REPO/.git"
    echo "Repository not found: $REPO"
    echo "Diagnostics stopped; fix REPO path in this file."
    exit 2
end

section "2. REPOSITORY AND BRANCH STATE"
begin
    cd "$REPO"
    echo "PWD="(pwd)
    git status --short --branch
    echo
    git branch --show-current
    git log -12 --decorate --oneline
    echo
    git diff --stat
    git diff --cached --stat
    echo
    git status --porcelain=v2
end > "$OUT/02-git-state.txt" 2>&1

section "3. HANDOFF DOCUMENT"
if test -f "$REPO/NEXT_CHAT_PROMPT.md"
    cp "$REPO/NEXT_CHAT_PROMPT.md" "$OUT/NEXT_CHAT_PROMPT.md"
    wc -l "$REPO/NEXT_CHAT_PROMPT.md" > "$OUT/03-handoff-metadata.txt"
else
    echo "NEXT_CHAT_PROMPT.md missing" > "$OUT/03-handoff-metadata.txt"
end

section "4. RUNTIME SOURCE INVENTORY"
begin
    cd "$RUNTIME"
    echo "Rust source files:"
    find src -maxdepth 2 -type f -name '*.rs' -print | sort
    echo
    echo "Relevant runtime symbols / diagnostics:"
    rg -n -i \
        'boot-probe|native_module_load_order|load_native_module|process_attach|initapplication|initinstance|eh_prolog|trace_counts|cf_transfer|instruction budget|unsupported instruction|import dispatch|dispatch.*import|FS_BASE|fs_base' \
        src
    echo
    echo "CLI options and boot-probe argument handling:"
    rg -n -C 5 'max-steps|--module|boot-probe|trace' src
end > "$OUT/04-source-inventory.txt" 2>&1

section "5. NATIVE DLL DISASSEMBLY AROUND THE OBSERVED LOOP"
if command -q objdump; and test -f "$CRT"
    begin
        echo "MSVCRT disassembly around repeated loop addresses:"
        for range in \
            '0x780033c0:0x780034a0' \
            '0x78003500:0x78003620' \
            '0x78003620:0x78003780' \
            '0x78003b00:0x78003bd0'
            set -l start (string split ':' $range)[1]
            set -l stop (string split ':' $range)[2]
            echo
            echo "----- $range -----"
            objdump -D -Mintel --start-address=$start --stop-address=$stop "$CRT"
        end
    end > "$OUT/05-msvcrt-loop-disassembly.txt" 2>&1
else
    echo "objdump or CRT file unavailable" > "$OUT/05-msvcrt-loop-disassembly.txt"
end

if command -q objdump; and test -f "$MFC"
    objdump -p "$MFC" > "$OUT/06-mfc-imports-exports.txt" 2>&1
else
    echo "objdump or MFC file unavailable" > "$OUT/06-mfc-imports-exports.txt"
end

# Focused retail-game investigation for the event/device polling path.
# These are investigation addresses from the prior trace, not assumed API
# semantics. Preserve the surrounding control flow and indirect-call sites.
# In particular, do not infer that zero DirectPlay globals are a bug until
# the caller contract and object initialization path are understood.
if command -q objdump; and test -f "$GAME"
    begin
        for range in \
            '0x00442cf0:0x00442da0' \
            '0x00443100:0x00443190' \
            '0x0048ae30:0x0048aee0' \
            '0x004cc610:0x004cc690' \
            '0x004f3c70:0x004f3d10'
            set -l start (string split ':' $range)[1]
            set -l stop (string split ':' $range)[2]
            echo
            echo "----- Recoil.exe $range -----"
            objdump -D -Mintel --start-address=$start --stop-address=$stop "$GAME"
        end
    end > "$OUT/06-recoil-event-device-disassembly.txt" 2>&1
else
    echo "objdump or Recoil.exe unavailable" > "$OUT/06-recoil-event-device-disassembly.txt"
end

# Search source-side providers and instrumentation for the suspected callback
# slot, object address, DirectPlay globals, and event-loop trace labels.
begin
    cd "$RUNTIME"
    rg -n -i -C 4 \
        '004cc64c|004f3ca8|0056aa28|0056aaf0|00442d3d|00442d4b|00442d72|0048ae70|00443140|directplay|directinput|device.*poll|poll.*device|event.*device' \
        src
end > "$OUT/07-event-device-source-references.txt" 2>&1

section "6. RECOIL AND MODULE PE METADATA"
begin
    for f in "$GAME" "$MFC" "$CRT"
        if test -f "$f"
            echo
            echo "----- $f -----"
            objdump -p "$f"
        end
    end
end > "$OUT/08-pe-metadata.txt" 2>&1

section "7. BUILD/TOOLCHAIN STATE (NO BUILD OR TEST RUN)"
begin
    cd "$RUNTIME"
    rustc --version
    cargo --version
    rustup show active-toolchain
    echo
    if test -f Cargo.toml
        sed -n '1,240p' Cargo.toml
    end
    echo
    if test -x target/release/recoil-runtime
        echo "Existing release binary:"
        file target/release/recoil-runtime
        sha256sum target/release/recoil-runtime
        stat -c 'size=%s modified=%y' target/release/recoil-runtime
    else
        echo "Existing release binary not found."
    end
end > "$OUT/09-toolchain-and-binary.txt" 2>&1

section "8. BOUNDED NATIVE MFC42 + MSVCRT BOOT PROBE"
if not test -f "$GAME"
    echo "Retail executable missing; probe skipped." | tee "$OUT/10-boot-probe.log"
else if not test -f "$MFC"
    echo "MFC42 candidate missing; probe skipped." | tee "$OUT/10-boot-probe.log"
else if not test -f "$CRT"
    echo "MSVCRT candidate missing; probe skipped." | tee "$OUT/10-boot-probe.log"
else
    begin
        cd "$RUNTIME"
        echo "Starting bounded probe at "(date --iso-8601=seconds)
        echo "No CI is invoked. This is a local cargo run."
        echo "Targeted Recoil EIP and MFC callback tracing are enabled."
        echo "Command:"
        echo "cargo run --release -- boot-probe $GAME --max-steps 1000000 --module mfc42.dll=$MFC --module msvcrt.dll=$CRT"
        echo
        env RECOIL_EIP_TRACE=1 RECOIL_MFC_TRACE=1 timeout 20m cargo run --release -- boot-probe "$GAME" \
            --max-steps 1000000 \
            --module "mfc42.dll=$MFC" \
            --module "msvcrt.dll=$CRT"
        set -l result $status
        echo
        echo "PROBE_EXIT_STATUS=$result"
        echo "Finished at "(date --iso-8601=seconds)
    end 2>&1 | tee "$OUT/10-boot-probe.log"
end

section "9. EXTRACTED TRACE SUMMARY"
if test -f "$OUT/10-boot-probe.log"
    rg -n -i \
        'Native module:|Native DLL process attach|MFC_APP_CALLBACK|DEFAULT_SCREEN|FINDWINDOWA|REGCLASS|TRACE |TRACE_COUNTS|EVENT_CALLBACK|SCREEN_ACCEPT_CALLBACK|SCREEN_MANAGER_STATE|WAIT_MESSAGE_IDLE|MESSAGE_QUEUE_IDLE|Instructions executed:|EIP:|EAX:|EBX:|ECX:|EDX:|ESI:|EDI:|ESP:|EBP:|EFLAGS:|FS base:|Stop:|error:|unsupported|Framebuffer:|DirectDraw state:' \
        "$OUT/10-boot-probe.log" > "$OUT/11-probe-summary.txt"
end

section "10. FINAL FILE INVENTORY"
begin
    find "$OUT" -maxdepth 1 -type f -printf '%f %s bytes\\n' | sort
    echo
    echo "Bundle directory: $OUT"
    echo "Please send the entire directory as a ZIP, or upload all files in it."
    echo "Most important: 10-boot-probe.log, 06-recoil-event-device-disassembly.txt,"
    echo "07-event-device-source-references.txt, 11-probe-summary.txt,"
    echo "02-git-state.txt, and NEXT_CHAT_PROMPT.md."
end | tee "$OUT/12-bundle-index.txt"

echo
echo "DONE. Diagnostics saved to:"
echo "$OUT"
echo "No repository files or game files were modified by this script."
