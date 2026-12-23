"""Exercise both external projects with one isolated Windows or Linux binary."""
import hashlib
import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path


def check(binary, root, scene, role, batch, backend=None, invalid=False, pixels=None):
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
            assert opened["code"] == "asset_changed", opened
            return
        project = opened["project_id"]
        assert scene in opened["scenes"]
        caps = call("project.capabilities", project_id=project)
        assert "wait" in caps["actions"]
        if root.name == "variant":
            assert caps["bindings"]["KeyQ"] == "select"
        if role == "author" and batch == 1 and scene == "gallery" and root.name == "inspection":
            info = call("scene.state", project_id=project)
            revision = info["revision"]
            args = dict(project_id=project, scene_id=scene, expected_revision=revision)
            saved = call("scene.save", **args)
            data = json.loads((root/saved["file"]).read_text())["state"]
            assert len(data["resources"]) == 2 and len(data["meshes"]) == 1
            call("scene.release", **args)
            call("scene.load", project_id=project, snapshot=revision)
            assert call("scene.state", project_id=project)["state"] == info["state"]
        run = call("run.start", project_id=project, scene_id=scene,
                   control="commanded", headless=not backend)["run_id"]

        def capture():
            shot = call("run.capture", run_id=run)
            raw = (root/"shots"/shot["path"]).read_bytes()
            assert raw.startswith(b"P6") and len(raw) > shot["width"]*shot["height"]*3
            assert len(set(raw[100:])) > 8
            return raw

        if root.name == "variant":
            result = call("game.action", run_id=run, round_id=1, expected_step=0,
                          action="open", steps=60)
            assert result["outcome"] == "failure" and result["step"] == 1
            call("run.stop", run_id=run)
            return
        if role == "author" and scene == "room" and not backend:
            assert call("game.action", True, run_id=run, round_id=1, expected_step=0,
                        action="open", steps=1)["code"] == "action_blocked"
        if backend:
            before = capture()
            if pixels is not None:
                pixels.append(hashlib.sha256(before).digest())
        for i in range(0, 60, batch):
            state = call("game.action", run_id=run, round_id=1, expected_step=i,
                         action="wait", steps=batch)
        assert state["step"] == 60
        args = dict(run_id=run, round_id=1, expected_step=60,
                    action="side" if scene == "gallery" else "select", steps=1)
        result = call("game.action", **args)
        assert call("game.action", True, **args)["code"] == "game_conflict"
        if backend:
            after = capture()
            assert after != before
            if pixels is not None:
                pixels.append(hashlib.sha256(after).digest())
        assert call("game.reset", run_id=run, round_id=1, expected_step=61)["round_id"] == 2
        if backend:
            assert capture() == before
        if scene == "gallery":
            expired = call("game.action", run_id=run, round_id=2, expected_step=0, action="wait", steps=120)
            assert expired["outcome"] == "duration"
        call("run.stop", run_id=run)
        # Chunking game.action issues a different number of action edges. Compare
        # logical state here; history/cursor equivalence needs identical inputs
        # and is covered separately by the simulation history tests.
        return {k: v for k, v in result.items() if k not in ("run_id", "event_cursor")}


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
        if name == "switches":
            variant = Path(tmp)/"variant"
            shutil.copytree(root, variant)
            path = variant/"scene-room.json"
            data = json.loads(path.read_text())
            program = data["state"]["program"]
            program["bindings"] = {"KeyQ":"select"}
            program["actions"]["open"] = {"outcome":"failure"}
            path.write_text(json.dumps(data))
            check(exe, variant, scene, "player", 60)
        if name == "inspection":
            saved = next(p for p in root.glob("scene-*.json") if p.name != "scene-gallery.json")
            moved = Path(tmp)/"relocated"
            shutil.copytree(root, moved)
            shutil.copy2(saved, moved/"scene-gallery.json")
            assert check(exe, moved, scene, "player", 60) == expected
            bear = Path(shutil.copy2("examples/projects/street/assets/bear.glb", moved/"assets"))
            manifest = json.loads((moved/"cryless.json").read_text())
            manifest["assets"].append(dict(id="bear", version=1, path="assets/bear.glb"))
            (moved/"cryless.json").write_text(json.dumps(manifest))
            snapshot = moved/"scene-gallery.json"
            document = json.loads(snapshot.read_text())
            state = document["state"]
            state["resources"].append(dict(mesh="coat", asset="bear", version=1, primitive=0,
                                           sha256=hashlib.sha256(bear.read_bytes()).hexdigest()))
            state["objects"].append(dict(id="actor", mesh="coat", material="fur_shell",
                                         transform=dict(position=[0,0,1], scale=[1,1,1],
                                                        rotation_degrees=[0,0,0])))
            state["playback"] = {"actor": dict(clip=0, phase_ticks=5, rate=1)}
            # Force the two independent rigs across the old layer boundary.
            objects = state["objects"]
            objects.insert(0, dict(id="second", mesh="coat", material="fur_cards",
                                   transform=dict(position=[-1,0,2], scale=[0.6]*3,
                                                  rotation_degrees=[0,0,0])))
            state["playback"]["second"] = dict(clip=0, phase_ticks=22, rate=0)
            objects[1:1] = [dict(id=f"tiny{i}", mesh="pyramid",
                                 transform=dict(position=[0,0,0], scale=[0.001]*3,
                                                rotation_degrees=[0,0,0])) for i in range(2048)]
            snapshot.write_text(json.dumps(document))
            assert check(exe, moved, scene, "author", 60) == expected
            for backend in sys.argv[2:]:
                images = []
                for _ in range(2):
                    snapshot.write_text(json.dumps(document))
                    assert check(exe, moved, scene, "author", 60, backend, pixels=images) == expected
                    objects[0], objects[-1] = objects[-1], objects[0]
                assert images[:2] == images[2:], "reordering changed rig or shadow pixels"
        print(name, "ok")
    with (root/"assets/jade.glb").open("ab") as asset:
        asset.write(b"edit")
    check(exe, root, scene, "author", 1, invalid=True)
