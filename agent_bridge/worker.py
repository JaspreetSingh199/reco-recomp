#!/usr/bin/env python3
"""Safe outbound-only GitHub relay worker. Version 0.1 supports only connectivity_probe."""
from __future__ import annotations
import json, os, platform, re, subprocess, sys, time
import urllib.error, urllib.parse, urllib.request
from pathlib import Path
from typing import Any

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
    if task["schema_version"] != 1 or task["task"] != "connectivity_probe":
        raise BridgeError("Only schema v1 connectivity_probe is supported")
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
        result = probe(workspace)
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
                            print(f"Completed connectivity probe for issue #{issue['number']}",flush=True)
                    except BridgeError as exc:
                        print(f"Rejected issue #{issue.get('number')}: {exc}",file=sys.stderr,flush=True)
        except BridgeError as exc:
            print(f"Relay error: {exc}",file=sys.stderr,flush=True)
        if once:
            return 0
        time.sleep(interval)

if __name__ == "__main__":
    raise SystemExit(main())
