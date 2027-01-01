"""Synthetic documentation-catalog tests; no runtime or retail inputs."""
import tempfile
import unittest
from pathlib import Path
from docs_catalog import catalog, kind_of


class CatalogTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.names = []
        for name, content in {
            "AGENTS.md": "# Rules\n",
            "docs/knowledge/camera.md": "# Camera projection\nPrivate fixture word: aurora\n",
            "docs/archive/old_camera.md": "# Camera history\n",
            "runtime/docs/P2_CHECKLIST.md": "# Tasks\n",
            "docs/knowledge/another.md": "# Camera timing\n",
        }.items():
            p = self.root / name
            p.parent.mkdir(parents=True, exist_ok=True)
            p.write_text(content)
            self.names.append(name)

    def test_query_and_archive(self):
        r = catalog(self.root, self.names, "camera")
        self.assertEqual(r["matches"], 2)
        self.assertEqual(catalog(self.root, self.names, "camera", True)["matches"], 3)

    def test_content_opt_in(self):
        self.assertEqual(catalog(self.root, self.names, "aurora")["matches"], 0)
        r = catalog(self.root, self.names, "aurora", search_content=True)
        self.assertEqual(r["matches"], 1)
        self.assertNotIn("aurora", str(r))

    def test_kind_and_limit(self):
        r = catalog(self.root, self.names, "camera", kind="knowledge", limit=1)
        self.assertEqual((r["matches"], r["returned"]), (2, 1))
        self.assertEqual(kind_of("runtime/docs/P2_CHECKLIST.md"), "tasks")

    def test_symlink_and_path_escape(self):
        link = self.root / "link.md"
        link.symlink_to(self.root / self.names[1])
        r = catalog(self.root, self.names + ["link.md", "../elsewhere.md"], "camera")
        self.assertEqual(r["matches"], 2)

    def test_legacy_handoff(self):
        self.assertEqual(kind_of("NEXT_CHAT_PROMPT_OLD.md"), "state")
        self.assertEqual(kind_of("runtime/docs/archive/part-01.md"), "archive")


if __name__ == "__main__":
    unittest.main()
