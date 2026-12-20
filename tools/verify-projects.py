"""Exercise both external projects with one isolated Windows or Linux binary."""
import hashlib
import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path


def check(binary, root, scene, role, batch, backend=None, invalid=False):
    cmd = [binary, "session", "--project", root, "--captures", root/"shots", "--role", role]
    if backend:
        cmd[-2:-2] = ["--backend", backend]
    with subprocess.Popen(cmd, cwd=root.parent, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          text=True) as proc:
        def call(op, fail=False, **args):
            proc.stdin.write(json.dumps(dict(schema=1, request_id="probe", op=op, **args))+"\n")
            proc.stdin.flush()
            result = json.loads(proc.stdout.readline())
            assert result["ok"] != fail, result
            return result.get("data") if not fail else result["error"]

        opened = call("project.open", invalid)
        if invalid:
            print("invalid asset", opened)
            return
        project = opened["project_id"]
        assert scene in opened["scenes"]
        assert "wait" in call("project.capabilities", project_id=project)["actions"]
        run = call("run.start", project_id=project, scene_id=scene,
                   control="commanded", headless=not backend)["run_id"]

        def capture():
            shot = call("run.capture", run_id=run)
            raw = (root/"shots"/shot["path"]).read_bytes()
            assert raw.startswith(b"P6") and len(raw) > shot["width"]*shot["height"]*3
            assert len(set(raw[100:])) > 8
            return raw

        if backend:
            before = capture()
        for i in range(0, 60, batch):
            state = call("game.action", run_id=run, round_id=1, expected_step=i,
                         action="wait", steps=batch)
        assert state["step"] == 60
        args = dict(run_id=run, round_id=1, expected_step=60,
                    action="side" if scene == "gallery" else "select", steps=1)
        result = call("game.action", **args)
        assert call("game.action", True, **args)["code"] == "game_conflict"
        if backend:
            assert capture() != before
        assert call("game.reset", run_id=run, round_id=1, expected_step=61)["round_id"] == 2
        call("run.stop", run_id=run)
        return {k: v for k, v in result.items() if k not in ("run_id", "events")}


with tempfile.TemporaryDirectory() as tmp:
    exe = shutil.copy2(Path(sys.argv[1]), tmp)
    print(hashlib.sha256(Path(exe).read_bytes()).hexdigest())
    for name, scene in [("switches", "room"), ("inspection", "gallery")]:
        root = Path(tmp)/name
        shutil.copytree(Path("examples/projects")/name, root)
        expected = check(exe, root, scene, "author", 1)
        for role in ("author", "player", "evaluator"):
            for batch in (1, 2, 60):
                actual = check(exe, root, scene, role, batch)
                assert actual == expected, (expected, actual)
        for backend in sys.argv[2:]:
            assert check(exe, root, scene, "author", 60, backend) == expected
        print(name, "ok")
    with (root/"assets/jade.glb").open("ab") as asset:
        asset.write(b"edit")
    check(exe, root, scene, "author", 1, invalid=True)
