import unittest
from types import SimpleNamespace
from unittest.mock import call, patch

from worker import BridgeError, execute_task, parse_task


class TaskEnvelopeTests(unittest.TestCase):
    def test_accepts_exact_connectivity_probe_envelope(self):
        body = """Task request

<!-- reco-agent-task:v1 -->
{"schema_version":1,"task":"connectivity_probe","task_id":"bessy-probe-0001"}
<!-- /reco-agent-task -->
"""
        self.assertEqual(
            parse_task(body),
            {"schema_version": 1, "task": "connectivity_probe", "task_id": "bessy-probe-0001"},
        )

    def test_rejects_unknown_task_type(self):
        body = """<!-- reco-agent-task:v1 -->
{"schema_version":1,"task":"run_shell","task_id":"bessy-probe-0001"}
<!-- /reco-agent-task -->"""
        with self.assertRaises(BridgeError):
            parse_task(body)

    def test_rejects_extra_fields(self):
        body = """<!-- reco-agent-task:v1 -->
{"schema_version":1,"task":"connectivity_probe","task_id":"bessy-probe-0001","command":"id"}
<!-- /reco-agent-task -->"""
        with self.assertRaises(BridgeError):
            parse_task(body)

    def test_rejects_malformed_task_id(self):
        body = """<!-- reco-agent-task:v1 -->
{"schema_version":1,"task":"connectivity_probe","task_id":"../../home"}
<!-- /reco-agent-task -->"""
        with self.assertRaises(BridgeError):
            parse_task(body)

    def test_rejects_missing_markers(self):
        with self.assertRaises(BridgeError):
            parse_task('{"schema_version":1,"task":"connectivity_probe","task_id":"bessy-probe-0001"}')


    def test_accepts_exact_readonly_repo_snapshot_envelope(self):
        body = """<!-- reco-agent-task:v1 -->
{"schema_version":1,"task":"readonly_repo_snapshot","task_id":"bessy-snapshot-0001"}
<!-- /reco-agent-task -->"""
        self.assertEqual(
            parse_task(body),
            {"schema_version": 1, "task": "readonly_repo_snapshot", "task_id": "bessy-snapshot-0001"},
        )

    def test_rejects_issue_supplied_command_field(self):
        body = """<!-- reco-agent-task:v1 -->
{"schema_version":1,"task":"readonly_repo_snapshot","task_id":"bessy-snapshot-0001","command":["/bin/sh"]}
<!-- /reco-agent-task -->"""
        with self.assertRaises(BridgeError):
            parse_task(body)

    def test_accepts_exact_runtime_bootstrap_audit_envelope(self):
        body = """<!-- reco-agent-task:v1 -->
{"schema_version":1,"task":"runtime_bootstrap_audit","task_id":"bessy-audit-0001"}
<!-- /reco-agent-task -->"""
        self.assertEqual(
            parse_task(body),
            {"schema_version": 1, "task": "runtime_bootstrap_audit", "task_id": "bessy-audit-0001"},
        )

    @patch("worker.run_readonly")
    def test_audit_uses_only_fixed_bounded_git_searches(self, run):
        run.side_effect = [
            SimpleNamespace(returncode=0, stdout="runtime/src/main.rs\\n"),
            SimpleNamespace(returncode=0, stdout="runtime/src/main.rs:1:fn main()\\n"),
            SimpleNamespace(returncode=1, stdout=""),
        ]
        result = execute_task(
            {"task": "runtime_bootstrap_audit"},
            __import__("pathlib").Path("/tmp/repo"),
        )
        self.assertEqual(result["probe"], "runtime_bootstrap_audit")
        self.assertIn("runtime/src", result["repository_scope"])
        self.assertEqual(len(run.call_args_list), 3)
        self.assertTrue(all(item.kwargs == {"timeout": 30} for item in run.call_args_list))
        self.assertEqual(run.call_args_list[0].args[1],
            ["/usr/bin/git", "ls-files", "--", "runtime/src", "runtime/docs"])
        self.assertEqual(run.call_args_list[1].args[1][1:4], ["grep", "-n", "--max-count=20"])
        self.assertEqual(run.call_args_list[2].args[1][1:4], ["grep", "-n", "--max-count=20"])

    @patch("worker.run_readonly")
    def test_snapshot_uses_only_fixed_git_commands_in_sandbox(self, run):
        run.side_effect = [
            SimpleNamespace(returncode=0, stdout="runtime/v0-bootstrap\n"),
            SimpleNamespace(returncode=0, stdout="abc123\n"),
            SimpleNamespace(returncode=0, stdout="## runtime/v0-bootstrap...origin/runtime/v0-bootstrap\n"),
        ]
        result = execute_task(
            {"task": "readonly_repo_snapshot"},
            __import__("pathlib").Path("/tmp/repo"),
        )
        self.assertEqual(result["repository"]["branch"], "runtime/v0-bootstrap")
        self.assertEqual(result["repository"]["head"], "abc123")
        self.assertFalse(result["repository"]["dirty"])
        self.assertEqual(run.call_args_list, [
            call(__import__("pathlib").Path("/tmp/repo"), ["/usr/bin/git", "branch", "--show-current"], timeout=15),
            call(__import__("pathlib").Path("/tmp/repo"), ["/usr/bin/git", "rev-parse", "HEAD"], timeout=15),
            call(__import__("pathlib").Path("/tmp/repo"), ["/usr/bin/git", "status", "--short", "--branch"], timeout=15),
        ])


if __name__ == "__main__":
    unittest.main()
