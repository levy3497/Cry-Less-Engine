import os
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch
import docs_only


def record(path, old="100644", new="100644", status="M"):
    return f":{old} {new} abc def {status}\0{path}\0".encode()


class ScopeTests(unittest.TestCase):
    def test_only_inert_markdown_can_skip(self):
        self.assertIsNotNone(docs_only.markdown_paths(record("README.md") + record("docs/projeto/roadmap.md")))
        for path in ("crates/engine/src/lib.rs", "Cargo.toml", "Cargo.lock", ".github/workflows/ci.yml",
                     "AGENTS.md", "docs/AGENTS.md", "docs/projeto/capture.png", "crates/tool/README.md",
                     "crates/tool/template/walk.toml", "ci/docs_only.py"):
            with self.subTest(path=path):
                self.assertIsNone(docs_only.markdown_paths(record("README.md") + record(path)))

    def test_modes_and_ambiguity_fail_closed(self):
        for raw in (b"", b"broken", record("README.md", new="120000"),
                    record("README.md", new="100755"), record("README.md", status="T"),
                    b":100644 100644 abc def R100\0README.md\0src/file.rs\0"):
            self.assertIsNone(docs_only.markdown_paths(raw))
        self.assertIsNotNone(docs_only.markdown_paths(record("README.md", old="000000", status="A")))
        self.assertIsNotNone(docs_only.markdown_paths(record("README.md", new="000000", status="D")))

    def test_manual_and_missing_or_mismatched_base_fail_closed(self):
        self.assertIsNone(docs_only.choose_base("workflow_dispatch", "", ""))
        self.assertIsNone(docs_only.choose_base("push", "0" * 40, ""))
        with patch.object(docs_only, "git", return_value=b"head other parent\n"):
            self.assertIsNone(docs_only.choose_base("pull_request", "", "expected"))
        with patch.object(docs_only, "git", side_effect=subprocess.CalledProcessError(1, "git")):
            self.assertIsNone(docs_only.detect())

    def outputs(self, paths, event="pull_request", **env):
        """Run the classifier on a change to these paths and return its outputs."""
        def git(*args):
            if args[0] == "rev-list":
                return b"merge base head\n"
            return b"".join(map(record, paths)) if "--raw" in args else b""
        with tempfile.TemporaryDirectory() as d:
            out = Path(d, "out")
            env = {"GITHUB_EVENT_NAME": event, "PR_BASE": "base", "BEFORE": "a" * 40,
                   "GITHUB_OUTPUT": str(out), **env}
            with patch.object(docs_only, "git", git), patch.dict(os.environ, env, clear=True):
                docs_only.main()
            return dict(line.split("=") for line in out.read_text().splitlines())

    def test_only_inert_markdown_is_told_to_the_workflow(self):
        self.assertEqual(self.outputs(["README.md", "docs/projeto/roadmap.md"]), {"docs_only": "true"})
        for env in ({}, {"event": "workflow_dispatch"}, {"PR_BASE": "other"}):
            paths = ["README.md"] if env else ["README.md", "Cargo.lock"]
            with self.subTest(env=env):
                self.assertEqual(self.outputs(paths, **env), {"docs_only": "false"})

    def test_real_git_diff(self):
        with tempfile.TemporaryDirectory() as d:
            def g(*args):
                return subprocess.run(["git", "-C", d, *args], check=True, capture_output=True).stdout
            g("init", "-q"); g("config", "user.name", "Test"); g("config", "user.email", "test@example.invalid")
            Path(d, "README.md").write_text("before\n")
            g("add", "."); g("commit", "-qm", "base")
            Path(d, "README.md").write_text("after\n")
            g("add", "."); g("commit", "-qm", "docs")
            raw = g("diff", "--raw", "--no-renames", "-z", "HEAD^", "HEAD")
            self.assertEqual(docs_only.markdown_paths(raw), [("README.md", b"M")])
            Path(d, "Cargo.toml").write_text("[workspace]\n")
            g("add", "."); g("commit", "-qm", "config")
            self.assertIsNone(docs_only.markdown_paths(g("diff", "--raw", "--no-renames", "-z", "HEAD~2", "HEAD")))
