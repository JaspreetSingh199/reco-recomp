"""Summarize bounded host telemetry. A missing trace is not a passing test."""
import math
import re
from collections import Counter, defaultdict
from statistics import median

KINDS = ("qpc", "qpf", "tick_count", "time_get_time", "primary_copy", "frame_pace")
SAMPLE_LIMIT = 4096
FIELD = re.compile(r"\b([A-Za-z_][A-Za-z_0-9]*)=([^\s]+)")

def stats(values):
    return (dict(count=len(values), minimum=min(values), median=median(values),
                 maximum=max(values)) if values else None)

def summarize(log):
    counts = Counter()
    profiles = []
    errors = []
    samples = defaultdict(list)
    for line in log.splitlines():
        if line.startswith("P1_TIMING "):
            fields = dict(FIELD.findall(line))
            kind = fields.get("kind")
            try:
                seq = int(fields["seq"])
                required = ("requested_us", "waited_us") if kind == "frame_pace" else ("elapsed_us",)
                if kind == "primary_copy":
                    required += ("copies",)
                elif kind in KINDS and kind != "frame_pace":
                    required += ("return_u32",)
                numbers = {key: int(fields[key]) for key in required}
                if kind not in KINDS or seq <= 0 or any(v < 0 for v in numbers.values()):
                    raise ValueError("invalid timing sample")
            except (KeyError, ValueError):
                counts["invalid_timing"] += 1
                continue
            counts[kind] += 1
            if len(samples[kind]) < SAMPLE_LIMIT:
                samples[kind].append(dict(seq=seq, **numbers))
        if "HW_PROFILE " in line:
            counts["hardware_profile"] += 1
            if len(profiles) < 100:
                profiles.append(dict(FIELD.findall(line)))
        for tag in ("DINPUT", "PRESENT", "COMPOSITION"):
            if tag in line:
                counts[tag] += 1
        if re.search(r"panic|SIGSEGV|segmentation fault|error:", line, re.I):
            counts["error_candidates"] += 1
            if len(errors) < 30:
                errors.append(line[:1000])
    timing = {}
    for kind in KINDS:
        rows = samples[kind]
        if not rows:
            continue
        item = dict(samples=counts[kind], first=rows[0], last=rows[-1],
                    retained=len(rows), sample_limit_reached=counts[kind] >= SAMPLE_LIMIT)
        if kind == "frame_pace":
            item.update(requested_us=stats([r["requested_us"] for r in rows]),
                        waited_us=stats([r["waited_us"] for r in rows]),
                        wait_minus_requested_us=stats([r["waited_us"]-r["requested_us"] for r in rows]))
        elif kind == "primary_copy":
            # Use only monotonic pairs; estimates describe copies, not logical frames.
            rates = []
            for a, b in zip(rows, rows[1:]):
                dt = b["elapsed_us"] - a["elapsed_us"]
                dc = b["copies"] - a["copies"]
                if dt > 0 and dc > 0 and b["seq"] > a["seq"]:
                    rates.append(dc * 1_000_000 / dt)
            item["interval_copies_per_second"] = stats(rates)
        timing[kind] = item
    fps = []
    for p in profiles:
        try:
            value = float(p["fps"])
            if math.isfinite(value) and value >= 0:
                fps.append(value)
        except (KeyError, ValueError):
            pass
    return dict(trace_counts=dict(counts), hardware_profiles=profiles,
                profile_fps=stats(fps), error_candidates=errors, timing=timing,
                missing_timing=[kind for kind in KINDS if not samples[kind]],
                missing_profile=not bool(fps))
