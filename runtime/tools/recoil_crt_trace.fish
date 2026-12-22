#!/usr/bin/env fish
# Recoil CRT/MFC execution diagnosis.
# Run from any directory; writes a timestamped, complete probe log and a compact
# trace summary. Does not modify the executable, assets, Wine prefix, or repo.
#
# Optional environment overrides:
#   RECOIL_EXE, RECOIL_MFC42, RECOIL_MSVCRT, RECOIL_MESSAGES,
#   RECOIL_MAX_STEPS, RECOIL_LOG
#
# The runtime already supports RECOIL_EIP_TRACE, RECOIL_CF_TRACE and
# RECOIL_MFC_TRACE. This script enables all three for one bounded probe.

set -l repo_root (git -C (dirname (status filename)) rev-parse --show-toplevel 2>/dev/null)
if test -z "$repo_root"
    set repo_root (realpath (dirname (status filename))/../..)
end
set -l runtime_dir "$repo_root/runtime"

set -q RECOIL_EXE; or set -gx RECOIL_EXE /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe
set -q RECOIL_MFC42; or set -gx RECOIL_MFC42 /home/jaspreets/Recoil_Extract/msvc_dlls/mfc42.dll
set -q RECOIL_MSVCRT; or set -gx RECOIL_MSVCRT /home/jaspreets/Recoil_Extract/crt_research/Msvc_DLLs/MSVCRT.DLL
set -q RECOIL_MESSAGES; or set -gx RECOIL_MESSAGES /home/jaspreets/Recoil_Extract/messages.dll
set -q RECOIL_MAX_STEPS; or set -gx RECOIL_MAX_STEPS 100000

if not set -q RECOIL_LOG
    set -l stamp (date '+%Y%m%d-%H%M%S')
    set -gx RECOIL_LOG "$HOME/Desktop/recoil-crt-trace-$stamp.txt"
end

for required in "$RECOIL_EXE" "$RECOIL_MFC42" "$RECOIL_MSVCRT"
    if not test -f "$required"
        echo "ERROR: required file not found: $required" >&2
        echo "Override its RECOIL_* variable and rerun." >&2
        exit 2
    end
end

if not test -d "$runtime_dir"
    echo "ERROR: runtime directory not found: $runtime_dir" >&2
    exit 2
end

echo "Recoil CRT/MFC diagnostic"
echo "Repository: $repo_root"
echo "Executable: $RECOIL_EXE"
echo "MFC42:      $RECOIL_MFC42"
echo "MSVCRT:     $RECOIL_MSVCRT"
echo "Messages:   $RECOIL_MESSAGES"
echo "Step limit: $RECOIL_MAX_STEPS"
echo "Full log:   $RECOIL_LOG"
echo
echo "Tracing enabled: EIP, control-flow transfers, MFC callbacks."
echo "No CI will be triggered."

cd "$runtime_dir"; or exit 2

set -lx RECOIL_EIP_TRACE 1
set -lx RECOIL_CF_TRACE 1
set -lx RECOIL_MFC_TRACE 1

set -l command cargo run --release -- boot-probe "$RECOIL_EXE" --max-steps "$RECOIL_MAX_STEPS" --module "mfc42.dll=$RECOIL_MFC42" --module "msvcrt.dll=$RECOIL_MSVCRT"

if test -f "$RECOIL_MESSAGES"
    set -a command --module "messages.dll=$RECOIL_MESSAGES"
end

echo "Running: $command"
echo

# Capture stdout and stderr together while preserving cargo's exit status.
begin
    eval $command
    set -l probe_status $status
    echo
    echo "DIAGNOSTIC_PROBE_EXIT_STATUS=$probe_status"
end 2>&1 | tee "$RECOIL_LOG"

set -l pipe_status $pipestatus
set -l capture_status $pipe_status[2]

echo
echo "================ TRACE SUMMARY ================"
echo "Log: $RECOIL_LOG"
echo
echo "--- Stop / module / callback / import markers ---"
grep -Ein 'Instructions executed:|EIP:|EAX:|EBX:|ECX:|EDX:|ESI:|EDI:|ESP:|EBP:|EFLAGS:|FS base:|Stop:|Native DLL process attach:|Native module:|MFC_APP_CALLBACK_|CALL|RET|IMPORT|PROVIDER|WAIT|MESSAGE|DIRECTDRAW|FRAMEBUFFER|DIAGNOSTIC_PROBE_EXIT_STATUS' "$RECOIL_LOG" | tail -n 260
echo
echo "--- Most repeated logged EIP/address fields (heuristic) ---"
grep -Eo '(eip|EIP|address|target|return_address)=0x[0-9a-fA-F]+' "$RECOIL_LOG" | sed -E 's/.*=//' | sort | uniq -c | sort -nr | head -n 40
echo
echo "--- Repeated exact trace lines (top 30; useful for detecting callback/API cycling) ---"
grep -E '^(EIP_TRACE|CF_TRACE|CONTROL_FLOW|MFC_APP_CALLBACK|IMPORT|PROVIDER|GUEST_CALL)' "$RECOIL_LOG" | sort | uniq -c | sort -nr | head -n 30
echo
echo "Interpretation guardrails:"
echo "- Repeated addresses are a lead, not proof of an infinite loop."
echo "- A stable CALL/RET cycle plus stable registers/stack suggests a loop or callback cycle."
echo "- A stop inside MSVCRT alone does not prove CRT startup is stuck."
echo "- Use the full log and the final register dump to identify the first divergence."
echo
echo "Return the COMPLETE file: $RECOIL_LOG"
echo "Do not trim it; the trace order is important."
exit $capture_status
