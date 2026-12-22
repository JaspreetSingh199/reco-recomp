import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from sandbox import SandboxError, build_readonly_argv, validate_workspace


class WorkspaceValidationTests(unittest.TestCase):
    def test_rejects_filesystem_root(self):
        with self.assertRaises(SandboxError):
            validate_workspace(Path("/"))

    def test_rejects_non_directory(self):
        with tempfile.TemporaryDirectory() as temp:
            file_path = Path(temp) / "file"
            file_path.write_text("x")
            with self.assertRaises(SandboxError):
                validate_workspace(file_path)

    def test_accepts_existing_git_checkout_under_home(self):
        with tempfile.TemporaryDirectory(dir=Path.home()) as temp:
            root = Path(temp)
            (root / ".git").mkdir()
            self.assertEqual(validate_workspace(root), root.resolve())


class BubblewrapCommandTests(unittest.TestCase):
    @patch("sandbox.shutil.which", return_value="/usr/bin/bwrap")
    @patch("sandbox._existing_system_paths", return_value=[Path("/usr"), Path("/etc")])
    def test_builds_readonly_network_isolated_command(self, _paths, _which):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            argv = build_readonly_argv(root, ["/usr/bin/git", "status", "--short"])
        self.assertIn("--unshare-all", argv)
        self.assertIn("--ro-bind", argv)
        self.assertIn("/workspace", argv)
        self.assertIn("--chdir", argv)
        self.assertNotIn("--share-net", argv)
        self.assertNotIn(str(Path.home()), argv)
        self.assertEqual(argv[-4:], ["/usr/bin/git", "status", "--short"][-4:])

    @patch("sandbox.shutil.which", return_value="/usr/bin/bwrap")
    @patch("sandbox._existing_system_paths", return_value=[Path("/usr"), Path("/etc")])
    def test_rejects_relative_executable(self, _paths, _which):
        with tempfile.TemporaryDirectory() as temp:
            with self.assertRaises(SandboxError):
                build_readonly_argv(Path(temp), ["git", "status"])

    @patch("sandbox.shutil.which", return_value=None)
    def test_fails_closed_when_bubblewrap_missing(self, _which):
        with tempfile.TemporaryDirectory() as temp:
            with self.assertRaises(SandboxError):
                build_readonly_argv(Path(temp), ["/usr/bin/true"])


if __name__ == "__main__":
    unittest.main()
