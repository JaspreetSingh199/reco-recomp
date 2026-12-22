#!/usr/bin/env python3
"""Safe outbound-only GitHub relay worker with fixed read-only task operations."""
from __future__ import annotations
import json, os, platform, re, subprocess, sys, time
import urllib.error, urllib.parse, urllib.request
from pathlib import Path
from typing import Any

try:
    from .sandbox import run_readonly
except ImportError:  # Direct execution as ``python agent_bridge/worker.py``.
    from sandbox import run_readonly

API_ROOT = "https://api.github.com"
TASK_OPEN = "<!-- reco-agent-task:v1 -->"
TASK_CLOSE = "<!-- /reco-agent-task -->"
CLAIM_PREFIX = "<!-- reco-agent-claim:"
RESULT_PREFIX = "<!-- reco-agent-result:"
MAX_OUTPUT = 12000

class BridgeError(RuntimeError):
    pass

def required(name: str) -> str:
    value = os.environ.get(name, "").strip()
    if not value:
        raise BridgeError(f"Required environment variable {name} is not set")
    return value

def api(token: str, method: str, path: str, payload: dict[str, Any] | None = None) -> Any:
    data = None if payload is None else json.dumps(payload).encode()
    req = urllib.request.Request(
        API_ROOT + path, data=data, method=method,
        headers={"Accept":"application/vnd.github+json",
                 "Authorization":f"Bearer {token}",
                 "X-GitHub-Api-Version":"2022-11-28",
                 "User-Agent":"reco-agent-bridge/0.1",
                 **({"Content-Type":"application/json"} if data else {})})
    try:
        with urllib.request.urlopen(req, timeout=20) as response:
            raw = response.read(1_000_001)
            if len(raw) > 1_000_000:
                raise BridgeError("GitHub response exceeded size limit")
            return json.loads(raw) if raw else None
    except urllib.error.HTTPError as exc:
        detail = exc.read(4096).decode(errors="replace")
        raise BridgeError(f"GitHub HTTP {exc.code}: {detail}") from exc
    except urllib.error.URLError as exc:
        raise BridgeError(f"GitHub connection failed: {exc.reason}") from exc

def command(argv: list[str], cwd: Path | None = None, timeout: int = 8) -> dict[str, Any]:
    try:
        p = subprocess.run(argv, cwd=str(cwd) if cwd else None, stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace",
            timeout=timeout, check=False,
            env={"PATH":os.environ.get("PATH","/usr/bin:/bin"),"LANG":"C.UTF-8",
                 "LC_ALL":"C.UTF-8","HOME":str(Path.home())})
        return {"argv":argv,"exit_code":p.returncode,"output":p.stdout[-MAX_OUTPUT:]}
    except FileNotFoundError:
        return {"argv":argv,"exit_code":None,"output":"not installed"}
    except subprocess.TimeoutExpired:
        return {"argv":argv,"exit_code":None,"output":f"timed out after {timeout}s"}

def memory() -> dict[str,int] | None:
    try:
        values = {}
        for line in Path("/proc/meminfo").read_text().splitlines():
            key, _, rest = line.partition(":")
            if key in {"MemTotal","MemAvailable"}:
                values[key] = int(rest.strip().split()[0]) // 1024
        return {"total_mib":values["MemTotal"],"available_mib":values["MemAvailable"]} if len(values)==2 else None
    except (OSError,ValueError,IndexError):
        return None

def cpu_model() -> str | None:
    try:
        for line in Path("/proc/cpuinfo").read_text().splitlines():
            if line.lower().startswith("model name"):
                return line.split(":",1)[1].strip()
    except OSError:
        pass
    return platform.processor() or None

def repository_snapshot(workspace: Path) -> dict[str,Any]:
    if not workspace.is_dir():
        raise BridgeError("Configured workspace does not exist or is not a directory")
    root = command(["git","rev-parse","--show-toplevel"],workspace)
    if root["exit_code"] != 0:
        raise BridgeError("Configured workspace is not a Git checkout")
    canonical = Path(root["output"].strip()).resolve()
    if canonical != workspace.resolve():
        raise BridgeError("RECO_WORKSPACE must be the repository root")
    branch = command(["git","branch","--show-current"],workspace)
    head = command(["git","rev-parse","HEAD"],workspace)
    status = command(["git","status","--short","--branch"],workspace)
    lines = status["output"].splitlines()
    return {"path":str(canonical),
            "branch":branch["output"].strip() if branch["exit_code"]==0 else None,
            "head":head["output"].strip() if head["exit_code"]==0 else None,
            "status":status["output"].strip(),
            "dirty":len(lines)>1 if status["exit_code"]==0 else None}

def probe(workspace: Path) -> dict[str,Any]:
    specs = {
        "python":["python3","--version"], "git":["git","--version"],
        "ollama":["ollama","--version"], "opencode":["opencode","--version"],
        "bubblewrap":["bwrap","--version"],
        "gpu":["nvidia-smi","--query-gpu=name,memory.total,driver_version","--format=csv,noheader"],
        "cpu_topology":["lscpu"]}
    return {"schema_version":1,"probe":"connectivity_probe",
        "host":{"system":platform.system(),"release":platform.release(),
                "machine":platform.machine(),"python":platform.python_version(),
                "cpu_model":cpu_model(),"memory":memory()},
        "tools":{k:command(v,timeout=5) for k,v in specs.items()},
        "repository":repository_snapshot(workspace),
        "safety":{"shell_used":False,"repository_modified":False,
                  "network_used_by_probe":False,"wine_prefix_accessed":False}}


def readonly_repo_snapshot(workspace: Path) -> dict[str,Any]:
    """Inspect fixed Git metadata commands inside the read-only sandbox."""
    specs = {
        "branch": ["/usr/bin/git", "branch", "--show-current"],
        "head": ["/usr/bin/git", "rev-parse", "HEAD"],
        "status": ["/usr/bin/git", "status", "--short", "--branch"],
    }
    results: dict[str,Any] = {}
    for name, argv in specs.items():
        try:
            completed = run_readonly(workspace, argv, timeout=15)
            results[name] = {
                "exit_code": completed.returncode,
                "output": completed.stdout[-MAX_OUTPUT:],
            }
        except Exception as exc:
            raise BridgeError(f"Sandbox operation {name} failed: {type(exc).__name__}: {str(exc)[:1000]}") from exc
        if results[name]["exit_code"] != 0:
            raise BridgeError(f"Sandbox operation {name} returned {results[name]['exit_code']}: {results[name]['output'][:1000]}")
    status_lines = results["status"]["output"].splitlines()
    return {
        "schema_version": 1,
        "probe": "readonly_repo_snapshot",
        "repository": {
            "branch": results["branch"]["output"].strip(),
            "head": results["head"]["output"].strip(),
            "status": results["status"]["output"].strip(),
            "dirty": len(status_lines) > 1,
        },
        "sandbox": {
            "runner": "bubblewrap",
            "workspace_read_only": True,
            "network_isolated": True,
            "host_home_mounted": False,
        },
        "commands": results,
    }


def runtime_bootstrap_audit(workspace: Path) -> dict[str,Any]:
    """Collect bounded source evidence for a Recoil bootstrap audit."""
    specs = {
        "source_inventory": ["/usr/bin/git", "ls-files", "--", "runtime/src", "runtime/docs"],
        "runtime_source_matches": [
            "/usr/bin/git", "grep", "-n", "--max-count=20", "-E",
            "fn main|fn [A-Za-z0-9_]*(init|initialize|initialise)|DllMain|CRT|MFC|LoadLibrary|GetProcAddress|entrypoint|entry_point",
            "--", "runtime/src",
        ],
        "runtime_documentation_matches": [
            "/usr/bin/git", "grep", "-n", "--max-count=20", "-i", "-E",
            "CRT|MFC|DllMain|entry.?point|initiali[sz]ation|bootstrap|application callback",
            "--", "runtime/docs",
        ],
    }
    results: dict[str,Any] = {}
    for name, argv in specs.items():
        try:
            completed = run_readonly(workspace, argv, timeout=30)
            results[name] = {
                "exit_code": completed.returncode,
                "output": completed.stdout[-MAX_OUTPUT:],
            }
        except Exception as exc:
            raise BridgeError(
                f"Sandbox audit operation {name} failed: {type(exc).__name__}: {str(exc)[:1000]}"
            ) from exc
        allowed = {0, 1} if name.endswith("_matches") else {0}
        if results[name]["exit_code"] not in allowed:
            raise BridgeError(
                f"Sandbox audit operation {name} returned "
                f"{results[name]['exit_code']}: {results[name]['output'][:1000]}"
            )
    return {
        "schema_version": 1,
        "probe": "runtime_bootstrap_audit",
        "repository_scope": ["runtime/src", "runtime/docs"],
        "method": "fixed git inventory and bounded keyword searches",
        "interpretation": "Raw source/documentation evidence only; matches do not prove runtime reachability or successful initialization.",
        "evidence": results,
        "suggested_review": [
            "Trace the executable entrypoint into the runtime startup path.",
            "Separate implemented loader stages from documented or searched-but-unverified stages.",
            "Trace CRT initialization, MFC initialization, and the first Recoil application callback using call-site evidence.",
            "Choose one smallest missing transition for the next implementation task.",
        ],
    }


def execute_task(task: dict[str,Any], workspace: Path) -> dict[str,Any]:
    """Dispatch validated tasks to fixed implementations; never accept issue argv."""
    if task["task"] == "connectivity_probe":
        return probe(workspace)
    if task["task"] == "readonly_repo_snapshot":
        return readonly_repo_snapshot(workspace)
    if task["task"] == "runtime_bootstrap_audit":
        return runtime_bootstrap_audit(workspace)
    raise BridgeError("Unsupported task type")

def parse_task(body: str) -> dict[str,Any]:
    start, end = body.find(TASK_OPEN), body.find(TASK_CLOSE)
    if start < 0 or end <= start:
        raise BridgeError("Task envelope markers are missing or malformed")
    try:
        task = json.loads(body[start+len(TASK_OPEN):end].strip())
    except json.JSONDecodeError as exc:
        raise BridgeError(f"Task JSON invalid: {exc}") from exc
    if not isinstance(task,dict) or set(task)!={"schema_version","task","task_id"}:
        raise BridgeError("Task envelope has unknown or missing fields")
    if task["schema_version"] != 1 or task["task"] not in {"connectivity_probe", "readonly_repo_snapshot", "runtime_bootstrap_audit"}:
        raise BridgeError("Only schema v1 connectivity_probe, readonly_repo_snapshot, and runtime_bootstrap_audit are supported")
    if not isinstance(task["task_id"],str) or not re.fullmatch(r"[A-Za-z0-9_-]{8,64}",task["task_id"]):
        raise BridgeError("task_id must be 8-64 safe identifier characters")
    return task

def comments(token: str, repo: str, number: int) -> list[dict[str,Any]]:
    path = f"/repos/{urllib.parse.quote(repo,safe='/')}/issues/{number}/comments?per_page=100"
    result = api(token,"GET",path)
    return result if isinstance(result,list) else []

def post(token: str, repo: str, number: int, body: str) -> None:
    path = f"/repos/{urllib.parse.quote(repo,safe='/')}/issues/{number}/comments"
    api(token,"POST",path,{"body":body})

def process(token: str, repo: str, issue: dict[str,Any], author: str, workspace: Path) -> bool:
    if "pull_request" in issue or issue.get("user",{}).get("login","").casefold()!=author.casefold():
        return False
    issue_body = issue.get("body") or ""
    if TASK_OPEN not in issue_body:
        return False
    # Task envelope + exact author allowlist are the dispatch gate; no custom label needed.
    task = parse_task(issue_body)
    number, task_id = int(issue["number"]), task["task_id"]
    prior = comments(token,repo,number)
    if any(CLAIM_PREFIX+task_id+" -->" in x.get("body","") for x in prior):
        return False
    if any(RESULT_PREFIX+task_id+" -->" in x.get("body","") for x in prior):
        return False
    post(token,repo,number,f"{CLAIM_PREFIX}{task_id} -->\nWorker: Bessy\nState: claimed")
    started = time.monotonic()
    try:
        result = execute_task(task, workspace)
        result.update({"task_id":task_id,"issue_number":number,
                       "duration_seconds":round(time.monotonic()-started,3)})
        body = f"{RESULT_PREFIX}{task_id} -->\nState: completed\n\n~~~json\n{json.dumps(result,indent=2,ensure_ascii=False)[:55000]}\n~~~"
    except Exception as exc:
        body = f"{RESULT_PREFIX}{task_id} -->\nState: failed\n\n~~~text\n{type(exc).__name__}: {str(exc)[:4000]}\n~~~"
    post(token,repo,number,body)
    return True

def main() -> int:
    token, repo = required("RECO_GITHUB_TOKEN"), required("RECO_GITHUB_REPOSITORY")
    author = required("RECO_GITHUB_ALLOWED_AUTHOR")
    workspace = Path(required("RECO_WORKSPACE")).expanduser().resolve()
    interval = max(30,min(900,int(os.environ.get("RECO_POLL_SECONDS","60"))))
    path = f"/repos/{urllib.parse.quote(repo,safe='/')}/issues?state=open&per_page=30"
    once = os.environ.get("RECO_ONCE", "0") == "1"
    print(f"Reco Agent Bridge 0.1 polling {repo}; workspace={workspace}",flush=True)
    while True:
        try:
            issues = api(token,"GET",path)
            if isinstance(issues,list):
                for issue in issues:
                    try:
                        if process(token,repo,issue,author,workspace):
                            print(f"Completed task for issue #{issue['number']}",flush=True)
                    except BridgeError as exc:
                        print(f"Rejected issue #{issue.get('number')}: {exc}",file=sys.stderr,flush=True)
        except BridgeError as exc:
            print(f"Relay error: {exc}",file=sys.stderr,flush=True)
        if once:
            return 0
        time.sleep(interval)

if __name__ == "__main__":
    raise SystemExit(main())
