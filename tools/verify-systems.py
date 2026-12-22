"""Proof of save, reload and data-only variations of the composed project."""
import json
import os
import shutil
import subprocess
import sys
import tempfile
from contextlib import contextmanager
from pathlib import Path


@contextmanager
def session(binary, project, role, backend=None, env=None):
    command = [binary, "session", "--project", project, "--captures", project / "proof-shots",
               "--role", role]
    if backend:
        command[-2:-2] = ["--backend", backend]
    with subprocess.Popen(command, cwd=project.parent, env=env, stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, text=True) as process:
        def call(op, code=None, **args):
            process.stdin.write(json.dumps(dict(schema=1, request_id="systems-proof", op=op, **args)) + "\n")
            process.stdin.flush()
            reply = json.loads(process.stdout.readline())
            if code:
                assert reply["error"]["code"] == code, reply
                return reply["error"]
            assert reply["ok"], reply
            return reply["data"]
        yield call


def run(binary, root, role, backend=None, variant=False, save=False):
    with session(binary, root, role, backend) as call:
        project_id = call("project.open")["project_id"]
        scene = dict(project_id=project_id, scene_id="room")
        caps = call("project.capabilities", project_id=project_id)
        assert set(caps["inputs"]) == {"game.step", "game.action"}
        assert set(caps["audio_cues"]) == {"click", "finish"}
        assert caps["events"]["non_destructive"] and caps["physics"]["active"]
        state = call("scene.state", project_id=project_id)
        authored = state["state"]
        assert authored["playback"]["actor"]["clip"] == ("reach" if variant else "turn")
        saved = None
        if save:
            saved = call("scene.save", **scene, expected_revision=state["revision"])["file"]
        elif role != "author":
            call("scene.save", "permission_denied", **scene, expected_revision=state["revision"])
        run_id = call("run.start", **scene, control="commanded", headless=not backend)["run_id"]
        context = dict(run_id=run_id, round_id=1)
        call("game.action", "action_blocked", **context, expected_step=0, action="interact", steps=1)
        assert call("game.state", run_id=run_id)["step"] == 0
        if backend:
            def capture():
                shot = call("run.capture", run_id=run_id)
                ppm = (root / "proof-shots" / shot["path"]).read_bytes()
                assert ppm.startswith(b"P6\n768 512\n255\n")
                return ppm
            start = capture()
            settled = call("game.step", **context, expected_step=0, direction="neutral", steps=1)
            early_pose = capture()
            later = call("game.action", **context, expected_step=1, action="wait", steps=20)
            assert all(abs(a-b) < 0.002 for a, b in zip(settled["position_m"], later["position_m"])), later
            assert capture() != early_pose, "stationary actor did not animate"
            initial = call("game.reset", **context, expected_step=21)
            context["round_id"] = initial["round_id"]
            assert capture() == start
        call("game.step", **context, expected_step=0, direction="D", steps=60)
        current = call("game.state", run_id=run_id)
        x, y, _ = current["position_m"]
        assert abs(x - (0.849 if variant else 0.649)) < 0.002 and abs(y) < 0.002, current
        assert current["signals"] == ["entered"]
        cursor = current["event_cursor"]
        # Recover as though the committed response were lost.
        action = dict(context, expected_step=60, action="interact", steps=1)
        call("game.action", **action)
        call("game.action", "game_conflict", **action)
        page = call("game.events", run_id=run_id, cursor=cursor, limit=128)
        assert page == call("game.events", run_id=run_id, cursor=cursor, limit=128)
        assert sum(e["kind"] == "input_action" for e in page["events"]) == 1
        assert [e["payload"]["id"] for e in page["events"] if e["kind"] == "presentation_cue"] == ["click"]
        expected = "rest" if variant else "active"
        assert call("game.state", run_id=run_id)["materials"]["visual-only"] == expected
        assert call("scene.state", project_id=project_id)["state"] == authored
        if backend:
            assert capture() != start
        finish = call("game.action", **context, expected_step=61, action="finish", steps=1)
        assert finish["outcome"] == "success", finish
        last = call("game.events", run_id=run_id, cursor=page["next"], limit=128)
        assert [e["payload"]["id"] for e in last["events"] if e["kind"] == "presentation_cue"] == ["finish"]
        reset = call("game.reset", **context, expected_step=62)
        assert reset["step"] == 0 and reset["signals"] == []
        call("game.events", "event_generation", run_id=run_id, cursor=cursor, limit=128)
        if backend:
            assert capture() == start
        call("run.stop", run_id=run_id)
        return saved


def main():
    with tempfile.TemporaryDirectory() as tmp:
        tmp = Path(tmp)
        binary = Path(shutil.copy2(Path(sys.argv[1]), tmp))
        root = tmp / "project"
        shutil.copytree(Path("examples/projects/systems"), root)
        saved = run(binary, root, "author", save=True)
        for role in ("player", "evaluator"):
            run(binary, root, role)
        relocated = tmp / "relocated"
        shutil.copytree(root, relocated)
        shutil.copy2(relocated / saved, relocated / "scene-room.json")
        run(binary, relocated, "player")
        scene_path = relocated / "scene-room.json"
        snapshot = json.loads(scene_path.read_bytes())
        data = snapshot["state"]
        next(o for o in data["objects"] if o["id"] == "wall")["transform"]["position"][0] += .2
        data["playback"]["actor"]["clip"] = "reach"
        data["program"]["actions"]["interact"]["material"][1] = "rest"
        scene_path.write_text(json.dumps(snapshot), encoding="utf-8")
        run(binary, relocated, "author", variant=True)
        with session(binary, relocated, "author", env=dict(os.environ, CRYLESS_SCENE_MIB="1")) as call:
            budget = call("project.open", "asset_limit")
            assert budget["estimated_bytes"] > budget["max_bytes"] == 1 << 20, budget
        for backend in sys.argv[2:]:
            run(binary, root, "evaluator", backend)
            run(binary, relocated, "evaluator", backend, variant=True)
        print("Systems portable save/reload, resource variations and history ok")


if __name__ == "__main__":
    main()
