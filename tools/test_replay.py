"""usage: python -B tools/test_replay.py BINARY"""
import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
binary = Path(sys.argv[1]).resolve()
with tempfile.TemporaryDirectory() as temporary:
    work = Path(temporary)
    project = work / "project"
    shutil.copytree(ROOT / "examples/projects/systems", project)
    commands = [{"op": "game.step", "direction": "D", "steps": 60},
                {"op": "game.action", "action": "interact", "steps": 1},
                {"op": "game.reset"},
                {"op": "game.step", "direction": "D", "steps": 30}]
    (work / "commands.json").write_text(json.dumps(commands))

    def replay(*args):
        return subprocess.run([sys.executable, "-B", ROOT / "tools/replay.py", *args],
                              capture_output=True, text=True, cwd=work)

    done = replay("record", binary, project, "commands.json", "replay.json")
    assert done.returncode == 0, done.stderr
    done = replay("check", binary, project, "replay.json")
    assert done.returncode == 0 and "same result over 4" in done.stdout, done.stdout + done.stderr
    recorded = json.loads((work / "replay.json").read_text())
    recorded["commands"][1]["action"] = "wait"
    (work / "replay.json").write_text(json.dumps(recorded))
    done = replay("check", binary, project, "replay.json")
    assert done.returncode != 0 and "after command 1" in done.stderr, done.stdout + done.stderr
print("replay: ok")
