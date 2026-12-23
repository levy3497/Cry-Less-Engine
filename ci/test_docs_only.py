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
        for path in ("src/game.rs", "Cargo.lock", ".github/workflows/ci.yml",
                     "docs/guias/agentes.md", "docs/guias/AGENTES.md", "docs/AGENTS.md", "docs/referencia/cena.schema.json",
                     "examples/projects/keys/scene-level1.json", "src/README.md", "ci/docs_only.py"):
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

    NEW = ("crates/engine/src/lib.rs", "crates/demo/assets/bear.glb", "Cargo.lock", "docs/decisoes/capture.png")

    def test_next_skips_the_old_engine_only_when_untouched(self):
        for env in ({"GITHUB_BASE_REF": "next"}, {"event": "push", "GITHUB_REF_NAME": "next"}):
            self.assertEqual(self.outputs(self.NEW, **env), {"docs_only": "false", "new_only": "true"})
            for path in ("src/game.rs", "importer/src/lib.rs", "tools/mcp/server.mjs", "tests/cli.rs", "build.rs",
                         "Cargo.toml", "ci/display.sh", ".github/workflows/ci.yml", "examples/scenes/pair.json",
                         "docs/guias/agentes.md", "docs/referencia/cena.schema.json", "cratesx/lib.rs"):
                with self.subTest(path=path, env=env):
                    self.assertEqual(self.outputs((*self.NEW, path), **env)["new_only"], "false")

    def test_the_root_manifest_may_only_gain_dev_profiles(self):
        old = '[dependencies]\na = "1"\n[profile.dev]\ndebug = 0\n[profile.dev.package.x]\nopt-level = 3\n'
        more = "[profile.dev.package.y]\nopt-level = 3\n"
        for new, expected in ((old + more, True), (old, True), (old.replace('"1"', '"2"') + more, False),
                              (old.replace("debug = 0", "debug = 1"), False), (old.replace("= 3", "= 1"), False),
                              (old.split("[profile.dev.package.x]")[0] + more, False), ("not toml", False)):
            files = {"base:Cargo.toml": old, "HEAD:Cargo.toml": new}
            with self.subTest(new=new), patch.object(docs_only, "git", lambda _, name: files[name].encode()):
                self.assertEqual(docs_only.only_adds_profiles("base"), expected)

    def test_main_and_uncertain_targets_run_everything(self):
        full = {"docs_only": "false", "new_only": "false"}
        for env in ({"GITHUB_BASE_REF": "main", "GITHUB_HEAD_REF": "next"},
                    {"event": "push", "GITHUB_REF_NAME": "main"},
                    {"event": "workflow_dispatch", "GITHUB_REF_NAME": "next"},
                    {"GITHUB_BASE_REF": "next", "PR_BASE": "other"}, {}):
            with self.subTest(env=env):
                self.assertEqual(self.outputs(self.NEW, **env), full)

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
