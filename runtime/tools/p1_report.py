"""A compact cross-run report; does not certify gameplay equivalence."""
import json
import argparse
from pathlib import Path

def number(value):
    return "—" if value is None else f"{value:.2f}"

def metric(summary, name, field):
    return (summary.get("timing", {}).get(name, {}).get(field) or {}).get("median")

def report(meta):
    lines = ["# P1 collection report", "",
             f"Commit: `{meta['head']}` (dirty={meta['dirty']})",
             f"Mode: {meta['mode']}; all planned sessions collected: {meta['complete']}",
             "", "Host-provider evidence only; not a behavioral regression verdict.", "",
             "| Scenario | Exit | Median profile FPS | Copy rate/s | Median requested wait µs | Median actual wait µs | Log |",
             "|---|---:|---:|---:|---:|---:|---|"]
    for run in meta["runs"]:
        summary = run.get("summary", {})
        cells = [run["name"], str(run["exit_code"]),
                 number((summary.get("profile_fps") or {}).get("median")),
                 number(metric(summary, "primary_copy", "interval_copies_per_second")),
                 number(metric(summary, "frame_pace", "requested_us")),
                 number(metric(summary, "frame_pace", "waited_us")),
                 "missing" if run.get("log_missing") else "bounded" if run.get("truncated") else "complete"]
        lines.append("| " + " | ".join(cells) + " |")
    lines += ["", "## Missing or suspect evidence", ""]
    completed = {run["name"] for run in meta["runs"]}
    for name in meta["planned"]:
        if name not in completed:
            lines.append(f"- {name}: not attempted.")
    for run in meta["runs"]:
        summary = run.get("summary", {})
        missing = summary.get("missing_timing", [])
        warnings = []
        if run.get("log_missing"):
            warnings.append("log missing")
        if run["exit_code"]:
            warnings.append("nonzero exit")
        if run.get("truncated"):
            warnings.append("log truncated")
        if run["renderer"] == "hardware" and summary.get("missing_profile", True):
            warnings.append("hardware profile missing")
        if missing:
            warnings.append("not observed: " + ", ".join(missing))
        if summary.get("trace_counts", {}).get("error_candidates"):
            warnings.append("error candidates in raw log")
        if warnings:
            lines.append(f"- {run['name']}: " + "; ".join(warnings) + ".")
    lines += ["", "## Interpretation limits", ""]
    lines.extend("- " + text for text in meta["limitations"])
    return "\n".join(lines) + "\n"

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("summary", type=Path)
    args = parser.parse_args()
    print(report(json.loads(args.summary.read_text())), end="")

if __name__ == "__main__":
    main()
