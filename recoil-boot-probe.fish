#!/usr/bin/env fish
# Recoil controlled retail boot-probe runner.
#
# Run from the repository root:
#   fish ./recoil-boot-probe.fish /path/to/Recoil.exe /path/to/MFC42.DLL
#   fish ./recoil-boot-probe.fish /path/to/Recoil.exe /path/to/MFC42.DLL --max-steps 2000000
#
# This is an instrumented guest-runtime probe, NOT native execution and NOT
# proof of interactive gameplay. It never edits source, changes branches,
# commits, pushes, or triggers CI. It preserves logs and framebuffer output.

function usage
    echo "Usage: fish ./recoil-boot-probe.fish <Recoil.exe> <MFC42.DLL> [--max-steps N] [--no-build]"
end

if test (count $argv) -lt 2
    usage
    exit 2
end

set -l exe_path (realpath "$argv[1]" 2>/dev/null)
set -l mfc_path (realpath "$argv[2]" 2>/dev/null)
if test -z "$exe_path" -o ! -f "$exe_path"
    echo "ERROR: Recoil.exe path does not exist or is not a file: $argv[1]"
    exit 2
end
if test -z "$mfc_path" -o ! -f "$mfc_path"
    echo "ERROR: MFC42.DLL path does not exist or is not a file: $argv[2]"
    exit 2
end
set -e argv[1..2]

set -l max_steps 2000000
set -l do_build true
while test (count $argv) -gt 0
    switch $argv[1]
        case --max-steps
            if test (count $argv) -lt 2
                echo "ERROR: --max-steps requires a positive integer."
                exit 2
            end
            set max_steps $argv[2]
            if not string match -rq '^[1-9][0-9]*$' -- "$max_steps"
                echo "ERROR: --max-steps must be a positive integer."
                exit 2
            end
            set -e argv[1..2]
        case --no-build
            set do_build false
            set -e argv[1]
        case -h --help
            usage
            exit 0
        case '*'
            echo "ERROR: Unknown argument: $argv[1]"
            usage
            exit 2
    end
end

set -l repo_root (git rev-parse --show-toplevel 2>/dev/null)
if test -z "$repo_root"
    echo "ERROR: Run this script from inside the reco-recomp Git repository."
    exit 2
end
cd "$repo_root"

set -l stamp (date '+%Y%m%d-%H%M%S')
set -l log_dir "$repo_root/recoil-boot-logs/$stamp"
mkdir -p "$log_dir"
set -l master_log "$log_dir/run.log"
set -l frame_path "$log_dir/recoil-frame.ppm"

function log_line
    echo $argv
    echo $argv >> "$master_log"
end

log_line "RECOIL CONTROLLED BOOT PROBE"
log_line "DATE: "(date --iso-8601=seconds)
log_line "ROOT: $repo_root"
log_line "EXECUTABLE: $exe_path"
log_line "MFC42: $mfc_path"
log_line "MAX_STEPS: $max_steps"
log_line "FRAMEBUFFER: $frame_path"

begin
    echo "===== REPOSITORY STATE ====="
    echo "BRANCH: "(git branch --show-current)
    echo "HEAD: "(git rev-parse HEAD)
    git log -1 --format='HEAD_SUBJECT: %h %ad %s' --date=iso-strict
    echo "STATUS:"
    git status --short --branch
    echo "===== INPUT FILES ====="
    sha256sum "$exe_path" "$mfc_path"
    file "$exe_path" "$mfc_path"
    echo "===== TOOLCHAIN ====="
    rustc --version
    cargo --version
    fish --version
end > "$log_dir/environment.log" 2>&1
cat "$log_dir/environment.log" | tee -a "$master_log"

set -l build_status 0
set -l runtime_bin "$repo_root/runtime/target/release/recoil-runtime"
if test "$do_build" = true
    log_line ""
    log_line "===== RELEASE BUILD ====="
    cargo build --manifest-path runtime/Cargo.toml --release 2>&1 | tee "$log_dir/build.log" | tee -a "$master_log"
    set build_status $pipestatus[1]
    log_line "BUILD_EXIT_CODE=$build_status"
    if test $build_status -ne 0
        log_line "Boot probe not started because the release build failed."
        echo "Logs saved to: $log_dir"
        exit $build_status
    end
else if not test -x "$runtime_bin"
    echo "ERROR: --no-build requested, but $runtime_bin is missing or not executable."
    exit 2
end

log_line ""
log_line "===== BOOT PROBE ====="
log_line "Command: $runtime_bin boot-probe $exe_path --max-steps $max_steps --module MFC42.DLL=$mfc_path"
set -lx RECOIL_API_TRACE 1
set -lx RECOIL_EIP_TRACE 1
set -lx RECOIL_CF_TRACE 1
set -lx RECOIL_DDRAW_METHOD_TRACE 1
set -lx RECOIL_WINDOW_TRACE 1
set -lx RECOIL_MENU_TRACE 1
set -lx RECOIL_FRAMEBUFFER_OUT "$frame_path"
"$runtime_bin" boot-probe "$exe_path" --max-steps "$max_steps" --module "MFC42.DLL=$mfc_path" 2>&1 | tee "$log_dir/boot-probe.log" | tee -a "$master_log"
set -l probe_status $pipestatus[1]
log_line "BOOT_PROBE_EXIT_CODE=$probe_status"

begin
    echo "BOOT_PROBE_EXIT_CODE=$probe_status"
    echo "BUILD_EXIT_CODE=$build_status"
    echo "FINAL_HEAD="(git rev-parse HEAD)
    echo "FINAL_STATUS:"
    git status --short --branch
    echo "OUTPUT_FILES:"
    find "$log_dir" -maxdepth 1 -type f -printf '%f %s bytes\n' | sort
    if test -f "$frame_path"
        echo "FRAMEBUFFER_SHA256:"
        sha256sum "$frame_path"
    else
        echo "FRAMEBUFFER_NOT_CREATED"
    end
end > "$log_dir/summary.txt" 2>&1
cat "$log_dir/summary.txt" | tee -a "$master_log"

echo ""
echo "Boot-probe evidence saved to: $log_dir"
echo "Upload a ZIP of this entire directory. Include recoil-frame.ppm if it was created."
if test $probe_status -ne 0
    echo "The probe exited with an error; its full trace is preserved."
    exit $probe_status
end
echo "Probe command exited successfully. This alone does not mean gameplay is working."
exit 0
