import contextlib
import hashlib
import io
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch
from zipfile import ZipFile
from p1_analyse import summarize
import p1_collect as collector

class DiagnosticsTests(unittest.TestCase):
    def test_profile(self):
        result = summarize("HW_PROFILE frames=120 fps=114.965\nDINPUT sample\nerror: example")
        self.assertEqual(result["hardware_profiles"][0]["fps"], "114.965")
        self.assertEqual(result["profile_fps"]["median"], 114.965)
        self.assertEqual(result["trace_counts"]["DINPUT"], 1)
        self.assertEqual(result["trace_counts"]["error_candidates"], 1)

    def test_timing_probe(self):
        result = summarize(
            "P1_TIMING kind=primary_copy seq=1 elapsed_us=100 copies=2\n"
            "P1_TIMING kind=primary_copy seq=2 elapsed_us=20100 copies=3\n"
            "P1_TIMING kind=frame_pace seq=1 requested_us=1000 waited_us=1100\n"
            "P1_TIMING kind=qpc seq=1 elapsed_us=22000 return_u32=1\n")
        self.assertEqual(result["timing"]["primary_copy"]["interval_copies_per_second"]["median"], 50)
        self.assertEqual(result["timing"]["frame_pace"]["wait_minus_requested_us"]["median"], 100)
        self.assertEqual(result["timing"]["qpc"]["first"]["return_u32"], 1)
        self.assertIn("qpf", result["missing_timing"])

    def test_bad_samples_and_missing(self):
        result = summarize("P1_TIMING kind=qpc seq=0 elapsed_us=1 return_u32=1\n"
                           "P1_TIMING kind=frame_pace seq=3 waited_us=10\n"
                           "HW_PROFILE fps=nan")
        self.assertEqual(result["trace_counts"]["invalid_timing"], 2)
        self.assertTrue(result["missing_profile"])
        self.assertEqual(len(result["missing_timing"]), 6)

    def test_sampling_cap_and_counter_reset(self):
        lines = [f"P1_TIMING kind=primary_copy seq={n} elapsed_us={n*100} copies={n}"
                 for n in range(1, 4100)]
        item = summarize("\n".join(lines))["timing"]["primary_copy"]
        self.assertEqual(item["retained"], 4096)
        self.assertEqual(item["samples"], 4099)
        self.assertTrue(item["sample_limit_reached"])
        reset = summarize("P1_TIMING kind=primary_copy seq=1 elapsed_us=20 copies=5\n"
                          "P1_TIMING kind=primary_copy seq=2 elapsed_us=30 copies=1")
        self.assertIsNone(reset["timing"]["primary_copy"]["interval_copies_per_second"])

    def test_scenarios_and_trace_isolation(self):
        self.assertEqual([case[2] for case in collector.scenarios("timing")], [25, 60, 120, 200])
        self.assertEqual(len(collector.scenarios("all")), 9)
        self.assertEqual(len(set(case[0] for case in collector.scenarios("all"))), 9)
        with patch.dict(os.environ, {"RECOIL_NATIVE_TRACE": "1"}):
            env = collector.trace_env(collector.scenarios("quick")[0])
            self.assertNotIn("RECOIL_NATIVE_TRACE", env)
            self.assertNotIn("RECOIL_DINPUT_TRACE", env)
            self.assertEqual(env["RECOIL_P1_TIMING"], "1")
        self.assertIn("RECOIL_DINPUT_TRACE", collector.trace_env(collector.scenarios("input")[0]))
        self.assertIn("--render-resolution", collector.command(collector.scenarios("projection")[1]))

    def test_bounded_log_and_path_restriction(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            logs = root / "logs"
            logs.mkdir()
            path = logs / "play"
            path.write_bytes(b"A"*10 + b"B"*100 + b"C"*10)
            raw, size = collector.read_log(path, 20)
            self.assertEqual(size, 120)
            self.assertTrue(raw.startswith("A"*10) and raw.endswith("C"*10))
            self.assertIn("omitted middle", raw)
            outside = root / "outside"
            outside.write_text("private")
            link = logs / "link"
            link.symlink_to(outside)
            self.assertIsNone(collector.authorized_log(str(link), logs))
            self.assertIsNone(collector.authorized_log(str(outside), logs))
            self.assertEqual(collector.authorized_log(str(path), logs), path)

    def test_fingerprint_only(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "game"
            path.write_bytes(b"fixture")
            self.assertEqual(collector.fingerprint(path), {
                "bytes": 7, "sha256": hashlib.sha256(b"fixture").hexdigest()})

    def test_real_subprocess_mock_game_archive(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            logs = root / "recoil-runtime/logs"
            logs.mkdir(parents=True)
            log = logs / "play-test"
            log.write_text("HW_PROFILE frames=120 fps=60\n")
            output = root / "out"
            for fail in (False, True):
                script = f"print('Recoil log: ' + {str(log)!r}); raise SystemExit({int(fail)})"
                with patch.dict(os.environ, {"XDG_STATE_HOME": tmp}), \
                     patch.object(collector, "command", return_value=[sys.executable, "-c", script]), \
                     patch.object(collector, "git", side_effect=lambda *args: {
                         ("branch", "--show-current"): "work/native-x86",
                         ("rev-parse", "HEAD"): "fixture-head",
                         ("status", "--porcelain"): "",
                     }[args]), \
                     patch.object(sys, "argv", ["p1_collect", "--output", str(output)]), \
                     contextlib.redirect_stdout(io.StringIO()):
                    self.assertEqual(collector.main(), int(fail))
                archive = sorted(output.glob("*.zip"))[-1]
                with ZipFile(archive) as z:
                    self.assertEqual(set(z.namelist()), {"summary.json", "report.md", "timing-60.log", "timing-60.launcher.txt"})
                    meta = json.loads(z.read("summary.json"))
                    self.assertEqual(meta["complete"], not fail)
                    report = z.read("report.md").decode()
                    self.assertIn("| timing-60 |", report)
                    self.assertIn("behavioral regression verdict", report)
                    self.assertEqual(meta["runs"][0]["summary"]["profile_fps"]["median"], 60)

    def test_stop_on_missing_log(self):
        meta = {"runs": []}
        with tempfile.TemporaryDirectory() as tmp, \
             patch.object(collector, "collect", return_value={"exit_code": 0, "log_missing": True}) as run:
            collector.run_cases(collector.scenarios("all"), Path(tmp), meta)
            self.assertEqual(run.call_count, 1)
            self.assertEqual(len(meta["runs"]), 1)

if __name__ == "__main__":
    unittest.main()
