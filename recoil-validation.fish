#!/usr/bin/env fish
# Recoil CPU audit + validation runner.
# Run from the repository root:
#   fish ./recoil-validation.fish
#   fish ./recoil-validation.fish --target movzx_and_movsx_extend_byte_and_word_operands
#   fish ./recoil-validation.fish --target paging --target lar
#
# The script never edits source, changes branches, commits, pushes, or triggers CI.
# It records repository state, committed diffs, targeted tests, and final validation.

set -l repo_root (git rev-parse --show-toplevel 2>/dev/null)
if test -z "$repo_root"
    echo "ERROR: Run this script from inside the reco-recomp Git repository."
    exit 2
end
cd "$repo_root"

set -l manifest "runtime/Cargo.toml"
set -l target_filters
set -l run_targets true

while test (count $argv) -gt 0
    switch $argv[1]
        case --target
            if test (count $argv) -lt 2
                echo "ERROR: --target requires a Rust test-name/filter."
                exit 2
            end
            set -a target_filters $argv[2]
            set -e argv[1..2]
        case --no-targets
            set run_targets false
            set -e argv[1]
        case -h --help
            echo "Usage: fish ./recoil-validation.fish [--target FILTER]... [--no-targets]"
            echo "Default targeted tests: tail-jump memset, indirect IAT CALL/JMP, stdcall cleanup"
            exit 0
        case '*'
            echo "ERROR: Unknown argument: $argv[1]"
            exit 2
    end
end

if test (count $target_filters) -eq 0; and test "$run_targets" = true
    set target_filters \
        indirect_iat_tail_jump_memset_reads_arguments_and_preserves_cdecl_stack \
        indirect_iat_jump_dispatches_controlfp_and_consumes_return_address \
        indirect_iat_call_dispatches_exact_crt_provider_and_returns_cdecl \
        stdcall_provider_cleans_its_stack_arguments \
        low_memory_is_bounded_writable_ram \
        stack_top_address_and_one_page_slack_are_mapped \
        stack_mapping_does_not_extend_below_original_guard \
        explicit_stack_region_inside_low_memory_reuses_bounded_ram \
        stack_regions_partially_overlapping_low_memory_are_rejected \
        large_low_stack_fixture_fits_bounded_low_memory
end

set -l stamp (date '+%Y%m%d-%H%M%S')
set -l log_dir "$repo_root/recoil-validation-logs/$stamp"
mkdir -p "$log_dir"
set -l master_log "$log_dir/run.log"

function log_line
    set -l destination $argv[1]
    set -l line $argv[2]
    echo $line
    echo $line >> "$destination"
end

function run_logged
    set -l destination $argv[1]
    set -l label $argv[2]
    set -l logfile $argv[3]
    set -e argv[1..3]
    log_line "$destination" ""
    log_line "$destination" "===== $label ====="
    log_line "$destination" "COMMAND: $argv"
    command $argv 2>&1 | tee "$logfile" | tee -a "$destination"
    set -l result $pipestatus[1]
    log_line "$destination" "EXIT_CODE[$label]=$result"
    return $result
end

log_line "$master_log" "RECOIL VALIDATION RUN"
log_line "$master_log" "DATE: "(date --iso-8601=seconds)
log_line "$master_log" "ROOT: $repo_root"
log_line "$master_log" "LOG_DIR: $log_dir"

# Establish branch, HEAD, upstream, and exact working-tree state.
begin
    echo "===== REPOSITORY STATE ====="
    echo "BRANCH:"
    git branch --show-current
    echo "HEAD:"
    git rev-parse HEAD
    echo "HEAD SUBJECT:"
    git log -1 --format='%h %ad %s' --date=iso-strict
    echo "UPSTREAM:"
    git rev-parse --abbrev-ref --symbolic-full-name '@{upstream}' 2>&1
    echo "STATUS:"
    git status --short --branch
    echo "DIFF STAT (tracked unstaged):"
    git diff --stat
    echo "DIFF STAT (staged):"
    git diff --cached --stat
    echo "UNTRACKED FILES:"
    git ls-files --others --exclude-standard
end > "$log_dir/repository-state.log" 2>&1
cat "$log_dir/repository-state.log" | tee -a "$master_log"

# Capture recent commit history and committed source changes for audit.
run_logged "$master_log" commit-history "$log_dir/commit-history.log" git log -12 --date=iso-strict --format='%H%n%ad%n%s%n'
or true
run_logged "$master_log" committed-head-show "$log_dir/committed-head-show.log" git show --format=fuller --stat --summary HEAD
or true
run_logged "$master_log" committed-diff-head "$log_dir/committed-diff-head.log" git show --format= --find-renames --find-copies HEAD
or true
run_logged "$master_log" recent-committed-diff "$log_dir/recent-committed-diff.log" git log -5 --oneline --decorate
or true
run_logged "$master_log" whitespace-check "$log_dir/whitespace-check.log" git diff --check
or true
run_logged "$master_log" staged-whitespace-check "$log_dir/staged-whitespace-check.log" git diff --cached --check
or true

# Targeted tests always precede broad validation.
set -l target_failures 0
if test "$run_targets" = true
    for filter in $target_filters
        set -l safe_filter (string replace -ra '[^A-Za-z0-9_.-]' '_' -- "$filter")
        run_logged "$master_log" "target-$safe_filter" "$log_dir/target-$safe_filter.log" cargo test --manifest-path "$manifest" "$filter" -- --nocapture
        if test $status -ne 0
            set target_failures (math $target_failures + 1)
        end
    end
end

# Run every broad stage even if an earlier stage fails, preserving full evidence.
set -l broad_failures 0
run_logged "$master_log" fmt-check "$log_dir/fmt-check.log" cargo fmt --manifest-path "$manifest" --check
if test $status -ne 0
    set broad_failures (math $broad_failures + 1)
end
run_logged "$master_log" full-test "$log_dir/full-test.log" cargo test --manifest-path "$manifest"
if test $status -ne 0
    set broad_failures (math $broad_failures + 1)
end
run_logged "$master_log" build "$log_dir/build.log" cargo build --manifest-path "$manifest"
if test $status -ne 0
    set broad_failures (math $broad_failures + 1)
end

begin
    echo "TARGET_FAILURES=$target_failures"
    echo "BROAD_FAILURES=$broad_failures"
    echo "FINAL_HEAD="(git rev-parse HEAD)
    echo "FINAL_STATUS:"
    git status --short --branch
end > "$log_dir/summary.txt" 2>&1
cat "$log_dir/summary.txt" | tee -a "$master_log"

echo ""
echo "Logs saved to: $log_dir"
echo "Upload the entire recoil-validation-logs/$stamp directory (or zip it) here."
if test $target_failures -gt 0 -o $broad_failures -gt 0
    echo "Validation completed with failures. The logs contain each command and exit code."
    exit 1
end
echo "All recorded validation commands passed."
exit 0
