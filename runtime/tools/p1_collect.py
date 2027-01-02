"""Collect repeatable P1 provider diagnostics with the existing local launcher."""
import argparse
import datetime
import hashlib
import json
import os
from pathlib import Path
import re
import signal
import subprocess
import tempfile
import zipfile
from p1_analyse import summarize
from p1_report import report

ROOT = Path(__file__).resolve().parents[2]
LAUNCH = ROOT / "runtime/tools/play_recoil.fish"
LOG_LIMIT = 16 * 1024 * 1024
LAUNCH_LIMIT = 128 * 1024

def git(*args):
    return subprocess.check_output(["git", *args], cwd=ROOT, text=True).strip()

def xdg(name, fallback):
    return Path(os.environ.get(name) or Path.home() / fallback)

def scenarios(mode):
    timing = [(f"timing-{fps}", "hardware", fps, None,
               "Use the same mission, route and duration; quit normally.")
              for fps in (25, 60, 120, 200)]
    projection = [("projection-" + renderer + "-" + (res or "default"),
                   renderer, 60, res, "Inspect HUD, target window and world; quit normally.")
                  for renderer in ("software", "hardware")
                  for res in (None, "1920x1080")]
    input_case = [("input", "hardware", 60, None,
                   "Exercise keyboard, mouse, focus loss/restoration and any connected controller; quit normally.")]
    return {"quick": [timing[1]], "timing": timing, "projection": projection,
            "input": input_case, "all": timing + projection + input_case}[mode]

def clean(text):
    return text.replace(str(ROOT), "<repo>").replace(str(Path.home()), "~")

def fingerprint(path):
    try:
        if not path.is_file():
            return {"missing": True}
        with path.open("rb") as stream:
            return {"bytes": path.stat().st_size, "sha256": hashlib.file_digest(stream, "sha256").hexdigest()}
    except OSError:
        return {"unreadable": True}

def installation_fingerprints():
    install = xdg("XDG_CONFIG_HOME", ".config") / "recoil-runtime/install"
    try:
        paths = install.read_text().splitlines()
    except (OSError, UnicodeError):
        return {"missing_install_config": True}
    if len(paths) != 3:
        return {"invalid_install_config": True}
    result = {name: fingerprint(Path(p)) for name, p in zip(("game", "mfc", "crt"), paths)}
    result["settings"] = fingerprint(install.with_name("settings"))
    return result

def command(case):
    _, renderer, fps, res, _ = case
    args = ["fish", str(LAUNCH), "--frontend", "--" + renderer, "--fps", str(fps)]
    if res:
        args += ["--render-resolution", res]
    return args

def trace_env(case):
    env = {k: v for k, v in os.environ.items() if not k.startswith("RECOIL_")}
    env.update(RECOIL_P1_TIMING="1", RECOIL_HW_PROFILE="1", RECOIL_HW_FRAMES="120")
    name = case[0]
    if name.startswith("projection"):
        env.update(RECOIL_PRESENT_TRACE="1", RECOIL_COMPOSITION_TRACE="1")
    if name == "input":
        env["RECOIL_DINPUT_TRACE"] = "1"
    return env

def read_log(path, limit=LOG_LIMIT):
    with path.open("rb") as stream:
        size = os.fstat(stream.fileno()).st_size
        if size > limit:
            first = stream.read(limit // 2)
            stream.seek(-limit // 2, 2)
            raw = first + b"\n[collector omitted middle]\n" + stream.read(limit // 2)
        else:
            raw = stream.read(limit)
    return clean(raw.decode("utf-8", errors="replace")), size

def authorized_log(raw, directory):
    if not raw:
        return None
    path = Path(raw)
    if not path.is_absolute() or path.is_symlink():
        return None
    path = path.resolve()
    if path.parent != directory.resolve() or not path.is_file():
        return None
    return path

def stop_launch(proc):
    # Only the process group created for this invocation, never other games.
    if proc.poll() is not None:
        return
    for sig in (signal.SIGINT, signal.SIGTERM, signal.SIGKILL):
        try:
            os.killpg(proc.pid, sig)
            proc.wait(timeout=5)
            return
        except ProcessLookupError:
            return
        except subprocess.TimeoutExpired:
            continue

def collect(case, folder):
    name, renderer, fps, res, prompt = case
    print("\n" + name + ": " + prompt, flush=True)
    start = datetime.datetime.now(datetime.timezone.utc)
    record = dict(name=name, renderer=renderer, fps=fps, render_resolution=res,
                  started=start.isoformat())
    log_path = None
    launcher_path = folder / (name + ".launcher.txt")
    written = 0
    with launcher_path.open("w") as output:
        try:
            proc = subprocess.Popen(command(case), cwd=ROOT, env=trace_env(case),
                                    stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                    text=True, errors="replace", start_new_session=True)
        except OSError as error:
            record.update(exit_code=127, launch_error=clean(str(error)))
        else:
            try:
                assert proc.stdout is not None
                for line in proc.stdout:
                    match = re.match(r"^Recoil log: (.+)$", line.rstrip("\n"))
                    if match:
                        log_path = match.group(1)
                    redacted = clean(line)
                    print(redacted, end="", flush=True)
                    if written < LAUNCH_LIMIT:
                        portion = redacted[:LAUNCH_LIMIT - written]
                        output.write(portion)
                        written += len(portion)
                record["exit_code"] = proc.wait()
            except KeyboardInterrupt:
                stop_launch(proc)
                record.update(exit_code=130, interrupted=True)
            finally:
                if proc.stdout:
                    proc.stdout.close()
    record.update(elapsed_seconds=(datetime.datetime.now(datetime.timezone.utc)-start).total_seconds(),
                  launcher_log_capped=written >= LAUNCH_LIMIT)
    directory = xdg("XDG_STATE_HOME", ".local/state") / "recoil-runtime/logs"
    path = authorized_log(log_path, directory)
    if path:
        try:
            log, size = read_log(path)
            (folder / (name + ".log")).write_text(log)
            record.update(log_bytes=size, truncated=size > LOG_LIMIT, summary=summarize(log))
        except OSError as error:
            record.update(log_missing=True, log_error=clean(str(error)))
    else:
        record["log_missing"] = True
    target = "play-native-hardware" if renderer == "hardware" else "play-native"
    record["runtime"] = fingerprint(ROOT / "runtime/target" / target /
                                    "i686-unknown-linux-gnu/release/recoil-runtime")
    return record

def run_cases(cases, folder, meta):
    for case in cases:
        result = collect(case, folder)
        meta["runs"].append(result)
        (folder / "summary.json").write_text(json.dumps(meta, indent=2))
        if result["exit_code"] or result.get("log_missing"):
            break

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--mode", choices=["quick", "timing", "projection", "input", "all"], default="quick")
    parser.add_argument("--output", type=Path,
                        default=xdg("XDG_STATE_HOME", ".local/state") / "recoil-runtime/diagnostics")
    parser.add_argument("--dry-run", action="store_true", help="Print scenarios without launching")
    args = parser.parse_args()
    if git("branch", "--show-current") != "work/native-x86":
        parser.error("Run on work/native-x86")
    cases = scenarios(args.mode)
    if args.dry_run:
        for case in cases:
            print(case[0], clean(" ".join(command(case))), case[-1])
        return 0
    os.umask(0o077)
    args.output.mkdir(parents=True, exist_ok=True)
    stamp = datetime.datetime.now(datetime.timezone.utc).strftime("%Y%m%dT%H%M%S%fZ")
    meta = dict(schema=2, head=git("rev-parse", "HEAD"), dirty=bool(git("status", "--porcelain")),
                mode=args.mode, planned=[case[0] for case in cases], runs=[],
                installation=installation_fingerprints(),
                limitations=["Provider telemetry only; no guest simulation-state or equivalence proof",
                             "Elapsed launch duration includes build and menus",
                             "Diagnostic tracing may alter performance; compare untraced FPS separately",
                             "Review logs before sharing; arbitrary guest strings may contain personal information"])
    # Private persistent staging permits recovery if the collector itself is killed.
    folder = Path(tempfile.mkdtemp(prefix="recoil-p1-" + stamp + "-", dir=args.output))
    try:
        run_cases(cases, folder, meta)
    except KeyboardInterrupt:
        meta["interrupted"] = True
    finally:
        meta["complete"] = len(meta["runs"]) == len(cases) and all(
            not r["exit_code"] and not r.get("log_missing") for r in meta["runs"])
        (folder / "summary.json").write_text(json.dumps(meta, indent=2))
        (folder / "report.md").write_text(report(meta))
        archive = args.output / ("recoil-p1-" + stamp + ".zip")
        with zipfile.ZipFile(archive, "x", zipfile.ZIP_DEFLATED) as out:
            for path in sorted(folder.iterdir()):
                out.write(path, path.name)
        print("Diagnostic archive (review before sharing):", archive)
        print("Private recovery directory:", folder)
    return 0 if meta["complete"] else 1

if __name__ == "__main__":
    raise SystemExit(main())
