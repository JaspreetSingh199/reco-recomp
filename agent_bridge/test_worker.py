import unittest

from worker import BridgeError, parse_task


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


if __name__ == "__main__":
    unittest.main()
