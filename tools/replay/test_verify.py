from contextlib import redirect_stdout
from io import StringIO
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import verify


ROOT = Path(__file__).resolve().parents[2]
REFERENCE = ROOT / "examples/games/it-was-right-there/roteiro-de-referencia.json"
TARGET = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target"))
ENGINE = TARGET / "debug" / ("cryless.exe" if os.name == "nt" else "cryless")


class ReplayTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.output = subprocess.check_output([ENGINE, "game", "replay"], timeout=30)

    def setUp(self):
        self.reply = json.loads(self.output)
        self.points = self.reply["data"]["checkpoints"]

    def check(self, expected_exit, reference=REFERENCE):
        stream = StringIO()
        with redirect_stdout(stream):
            code = verify.main([str(ENGINE), str(reference)])
        result = json.loads(stream.getvalue())
        self.assertEqual(code, expected_exit, result)
        self.assertIs(result["ok"], code == 0)
        return result

    def replay(self, code, second=None):
        first = json.dumps(self.reply).encode()
        with patch("verify.subprocess.check_output", side_effect=[first, second or first]):
            return self.check(code)

    def test_real_engine(self):
        self.assertEqual(self.check(0)["checkpoints"], 7)

    def test_first_divergence_when_engine_exits_successfully(self):
        self.points[5]["status"] = "em_jogo"
        self.points[6]["round_id"] = 1
        error = self.replay(1)
        self.assertEqual(error["index"], 5)
        self.assertEqual(error["expected"]["step"], 192)
        self.assertEqual(error["expected"]["status"], "vitoria")
        self.assertEqual(error["observed"]["status"], "em_jogo")

    def test_order_and_count(self):
        self.points[1], self.points[2] = self.points[2], self.points[1]
        self.assertEqual(self.replay(1)["index"], 1)
        self.points[1], self.points[2] = self.points[2], self.points[1]
        self.points.append(self.points[-1])
        self.assertEqual(self.replay(1)["index"], 7)
        del self.points[6:]
        self.assertEqual(self.replay(1)["index"], 6)

    def test_reset_round_step_and_position(self):
        for field, value in (("round_id", 1), ("step", 192), ("xz", [0, 2])):
            with self.subTest(field=field):
                self.points[-1][field] = value
                self.assertEqual(self.replay(1)["index"], 6)
                self.points[-1] = json.loads(self.output)["data"]["checkpoints"][-1]

    def test_repeated_runs_must_agree(self):
        self.points[5]["status"] = "em_jogo"
        self.assertEqual(self.replay(1, self.output)["reason"], "unstable_replay")

    def test_invalid_evidence(self):
        for obj, field, bad in (
            (self.reply, "schema", True),
            (self.reply, "ok", False),
            (self.reply["data"], "steps_per_second", 30),
            (self.points[0], "game_id", "other"),
            (self.points[0], "step", False),
            (self.points[0], "round_id", True),
            (self.points[0], "xz", [False, 3]),
            (self.points[0], "xz", [float("inf"), 3]),
            (self.points[0], "control", "keyboard"),
        ):
            with self.subTest(field=field), patch.dict(obj, {field: bad}):
                self.replay(2)

    def test_invalid_json_and_failed_process(self):
        with patch("verify.subprocess.check_output", return_value=b"not JSON"):
            self.check(2)
        for error in (FileNotFoundError(), subprocess.TimeoutExpired("game", 30),
                      subprocess.CalledProcessError(1, "game", output=self.output)):
            with patch("verify.subprocess.check_output", side_effect=error):
                self.check(2)

    def test_changed_input_even_with_unchanged_checkpoints(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "reference.json"
            path.write_bytes(REFERENCE.read_bytes().replace(b'"W"', b'"A"', 1))
            with patch("verify.subprocess.check_output") as run:
                self.assertEqual(self.check(2, path)["reason"], "reference_mismatch")
                run.assert_not_called()
