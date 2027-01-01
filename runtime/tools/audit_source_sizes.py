#!/usr/bin/env python3
"""Audit tracked source and documentation line counts; no CI or generated data scans."""
import argparse
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[2]
HANDOFFS = {
    "AGENTS.md",
    "docs/INDEX.md", "docs/state/STATUS.md", "docs/state/BLOCKERS.md",
    "docs/tasks/ACTIVE.md", "docs/tasks/LOCAL_TASK_TEMPLATE.md",
    "docs/workflows/LOCAL.md", "docs/workflows/REMOTE.md",
    "docs/workflows/DOCUMENTATION.md", "docs/validation/COMMANDS.md",
    "docs/validation/RESULTS.md",
}
SOURCE = {".rs", ".c", ".h", ".inc", ".S", ".py", ".fish", ".sh"}
DOCS = {".md", ".txt"}
# Reviewed indivisible blocks: a growth above the recorded cap requires review.
EXCEPTIONS = {
    "runtime/src/native_memory/live/asm_hud_menu_buttons/menu_button_start.rs": 875,
    "runtime/src/native_memory/dispatch/boundary/invoke_captured.rs": 565,
}


def tracked():
    raw = subprocess.check_output(["git", "ls-files", "-z"], cwd=ROOT)
    return [p.decode("utf-8", "surrogateescape") for p in raw.split(b"\0") if p]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true",
                        help="Exit nonzero for hard-limit violations")
    parser.add_argument("--all", action="store_true",
                        help="Include files within the target limits")
    args = parser.parse_args()
    rows = []
    for name in tracked():
        path = ROOT / name
        suffix = path.suffix
        if suffix not in SOURCE | DOCS or not path.is_file() or path.is_symlink():
            continue
        data = path.read_bytes()
        if b"\0" in data:
            continue
        count = len(data.splitlines())
        target = 200 if name in HANDOFFS else 500
        hard = EXCEPTIONS.get(name, target if suffix in DOCS else 800)
        if args.all or count > target:
            rows.append((count, len(data), name, target, hard))
    failed = False
    for count, size, name, target, hard in sorted(rows, reverse=True):
        status = ("REVIEW" if count > hard else
                  "EXCEPT" if count > target and name in EXCEPTIONS else
                  "TARGET" if count > target else "OK")
        failed |= count > hard
        print(f"{status:6} {count:6} lines {size:9} bytes  {name}")
    return int(args.check and failed)


if __name__ == "__main__":
    raise SystemExit(main())
