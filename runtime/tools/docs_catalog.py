#!/usr/bin/env python3
"""Find tracked documentation without dumping it into an agent's context."""
import argparse
import json
import re
import subprocess
from collections import Counter
from pathlib import Path, PurePosixPath

ROOT = Path(__file__).resolve().parents[2]
DOC_SUFFIXES = {".md", ".txt", ".rst", ".adoc"}
MAX_READ = 65536
HEAD_READ = 4096
ARCHIVE_MARKERS = {"archive", "archives", "historical", "history"}
KINDS = ("state", "tasks", "knowledge", "architecture", "validation",
         "workflows", "decisions", "archive", "other")


def tracked(root):
    raw = subprocess.check_output(["git", "ls-files", "-z"], cwd=root)
    return sorted(set(p.decode("utf-8", "surrogateescape")
                      for p in raw.split(b"\0") if p))


def kind_of(name):
    path = PurePosixPath(name.lower())
    if any(part in ARCHIVE_MARKERS for part in path.parts):
        return "archive"
    if len(path.parts) > 2 and path.parts[0] == "docs" and path.parts[1] in KINDS:
        return path.parts[1]
    stem = path.stem
    if "handoff" in stem or "next_chat_prompt" in stem or "progress" in stem:
        return "state"
    if "checklist" in stem or "backlog" in stem or "task" in stem:
        return "tasks"
    if "agent" in stem or "workflow" in stem:
        return "workflows"
    if "architecture" in stem or "module_map" in stem or "backend" in stem:
        return "architecture"
    if any(term in stem for term in ("validation", "regression", "benchmark", "test_result")):
        return "validation"
    if (path.parts[:2] == ("runtime", "docs") or
            path.parts[:2] == ("runtime", "discovery") or "knowledge" in path.parts
            or "research" in stem):
        return "knowledge"
    return "other"


def catalog(root, names, query="", include_archive=False, kind=None,
            search_content=False, limit=20):
    terms = query.casefold().split()
    rows = []
    counts = Counter()
    for name in sorted(set(names)):
        rel = PurePosixPath(name)
        if (rel.is_absolute() or ".." in rel.parts
                or rel.suffix.lower() not in DOC_SUFFIXES):
            continue
        category = kind_of(name)
        counts[category] += 1
        if (category == "archive" and not include_archive) or (kind and kind != category):
            continue
        p = root / name
        if p.is_symlink() or not p.is_file() or not p.resolve().is_relative_to(root.resolve()):
            continue
        with p.open("rb") as f:
            raw = f.read(MAX_READ if search_content else HEAD_READ)
        if b"\0" in raw:
            continue
        text = raw.decode("utf-8", "replace")
        heading = next((line.lstrip("# ").strip() for line in text.splitlines()
                        if re.match(r"^#{1,6}\s", line)), "")[:160]
        haystack = (name + " " + heading + (" " + text if search_content else "")).casefold()
        if all(term in haystack for term in terms):
            rows.append({"path": name, "kind": category, "heading": heading})
    return {"tracked_text_counts": dict(sorted(counts.items())),
            "matches": len(rows), "returned": min(len(rows), limit),
            "results": rows[:limit]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--query", default="", help="case-insensitive words in paths/headings")
    parser.add_argument("--kind", choices=KINDS)
    parser.add_argument("--include-archive", action="store_true")
    parser.add_argument("--search-content", action="store_true",
                        help="also search at most 64 KiB of each eligible tracked document")
    parser.add_argument("--limit", type=int, default=20)
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args()
    if not 1 <= args.limit <= 100:
        parser.error("--limit must be 1–100")
    result = catalog(ROOT, tracked(ROOT), args.query, args.include_archive,
                     args.kind, args.search_content, args.limit)
    if args.json:
        print(json.dumps(result, ensure_ascii=True, indent=2))
    else:
        print("Tracked text inventory:", ", ".join(
            f"{k}={n}" for k, n in result["tracked_text_counts"].items()))
        print(f"Matches: {result['matches']}; showing {result['returned']}")
        for row in result["results"]:
            print(f"{row['kind']:12} {row['path']} | {row['heading']}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
