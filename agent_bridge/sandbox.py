#!/usr/bin/env python3
"""Fail-closed builder for read-only, network-isolated Reco task sandboxes.

This module deliberately does not launch OpenCode. It provides a small, testable
Bubblewrap command builder for fixed read-only diagnostics and future repository
inspection tasks. The workspace is mounted read-only and the host home directory
is never mounted.
"""
from __future__ import annotations

import os
import shutil
import subprocess
from pathlib import Path
from typing import Sequence


class SandboxError(RuntimeError):
    """The requested sandbox cannot be constructed safely."""


def _existing_system_paths() -> list[Path]:
    required = (Path("/usr"), Path("/etc"))
    missing = [str(path) for path in required if not path.is_dir()]
    if missing:
        raise SandboxError("Required host system paths are missing: " + ", ".join(missing))
    optional = (Path("/bin"), Path("/lib"), Path("/lib64"))
    return [*required, *(path for path in optional if path.exists())]


def validate_workspace(workspace: Path) -> Path:
    """Return a canonical repository directory, rejecting unsafe mount roots."""
    try:
        canonical = workspace.expanduser().resolve(strict=True)
    except OSError as exc:
        raise SandboxError(f"Workspace cannot be resolved: {exc}") from exc
    if not canonical.is_dir():
        raise SandboxError("Workspace must be a directory")
    if canonical == Path("/") or canonical == Path.home().resolve():
        raise SandboxError("Refusing to expose the filesystem root or home directory")
    if Path.home().resolve() in canonical.parents:
        # A normal project checkout is under ~/...; this check would reject it.
        # The workspace itself is intentionally mounted, but never its parent.
        # Permit a child checkout while requiring a real .git marker.
        if not (canonical / ".git").exists():
            raise SandboxError("A workspace under home must be a Git checkout root")
    return canonical


def build_readonly_argv(
    workspace: Path,
    command: Sequence[str],
    *,
    bwrap: str = "bwrap",
) -> list[str]:
    """Build a Bubblewrap argv; no shell or host home mount is involved."""
    if not command or any(not isinstance(part, str) or not part for part in command):
        raise SandboxError("Command must be a non-empty sequence of non-empty strings")
    if not command[0].startswith("/"):
        raise SandboxError("Sandbox command executable must be an absolute path")
    executable = shutil.which(bwrap)
    if executable is None:
        raise SandboxError("bubblewrap executable was not found")

    root = validate_workspace(workspace)
    argv = [
        executable,
        "--die-with-parent",
        "--new-session",
        "--unshare-all",
        "--ro-bind", "/usr", "/usr",
        "--ro-bind", "/etc", "/etc",
    ]
    for path in _existing_system_paths():
        if str(path) in {"/usr", "/etc"}:
            continue
        argv.extend(["--ro-bind", str(path), str(path)])
    argv.extend([
        "--proc", "/proc",
        "--dev", "/dev",
        "--tmpfs", "/tmp",
        "--dir", "/workspace",
        "--ro-bind", str(root), "/workspace",
        "--setenv", "HOME", "/tmp",
        "--setenv", "PATH", "/usr/bin:/bin",
        "--setenv", "LANG", "C.UTF-8",
        "--setenv", "LC_ALL", "C.UTF-8",
        "--chdir", "/workspace",
        "--",
        *command,
    ])
    return argv


def run_readonly(
    workspace: Path,
    command: Sequence[str],
    *,
    timeout: int = 30,
) -> subprocess.CompletedProcess[str]:
    """Run a fixed command in the read-only, network-isolated sandbox."""
    if timeout < 1 or timeout > 300:
        raise SandboxError("Timeout must be between 1 and 300 seconds")
    argv = build_readonly_argv(workspace, command)
    try:
        return subprocess.run(
            argv,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            errors="replace",
            timeout=timeout,
            check=False,
            env={"PATH": os.environ.get("PATH", "/usr/bin:/bin")},
        )
    except subprocess.TimeoutExpired as exc:
        raise SandboxError(f"Sandbox command timed out after {timeout}s") from exc
    except OSError as exc:
        raise SandboxError(f"Could not start Bubblewrap: {exc}") from exc
