"""Run the synthetic collider project with one copied binary, optionally rendered."""
import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path


def check(binary, root, role, batch, backend=None):
    args = [str(binary), "session", "--project", str(root), "--captures", str(root/"shots"), "--role", role]
    if backend:
        args[-2:-2] = ["--backend", backend]
    with subprocess.Popen(args, cwd=root.parent, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as process:
        def call(op, fail=False, **fields):
            process.stdin.write(json.dumps(dict(schema=1, request_id="physics", op=op, **fields))+"\n")
            process.stdin.flush()
            reply = json.loads(process.stdout.readline())
            assert reply["ok"] != fail, reply
            return reply["error"] if fail else reply["data"]

        project=call("project.open")["project_id"]
        authored = call("scene.state", project_id=project)["state"]
        run = call("run.start", project_id=project, scene_id="room", control="commanded", headless=not backend)["run_id"]
        idle = call("game.step", run_id=run, round_id=1, expected_step=0, direction="neutral", steps=120 if project == "kinematic" else 1)
        assert all(abs(v) < 0.002 for v in idle["position_m"]), idle
        if project == "systems":
            assert idle["signals"] == [], idle
            assert call("game.action", fail=True,run_id=run,round_id=1,expected_step=1,action="interact",steps=1)["code"]=="action_blocked"
        call("run.stop", run_id=run)
        run = call("run.start", project_id=project, scene_id="room", control="commanded", headless=not backend)["run_id"]
        def capture():
            shot = call("run.capture", run_id=run)
            raw = (root/"shots"/shot["path"]).read_bytes()
            assert raw.startswith(b"P6") and len(raw) > shot["width"]*shot["height"]*3
            return raw
        before = capture() if backend else None
        for tick in range(0,60,batch):
            call("game.step", run_id=run, round_id=1, expected_step=tick, direction="D", steps=batch)
        state = call("game.state", run_id=run)
        assert abs(state["position_m"][0]-0.649) < 0.002 and abs(state["position_m"][1]) < 0.002, state
        final_tick=60
        if project=="systems":
            assert state["signals"]==["entered"]
            action=call("game.action",run_id=run,round_id=1,expected_step=60,action="interact",steps=1)
            assert action["materials"]["visual-only"]=="active"
            terminal=call("game.step",run_id=run,round_id=1,expected_step=61,direction="neutral",steps=59)
            assert terminal["outcome"]=="duration" and terminal["step"]==120
            final_tick=120
        assert call("scene.state", project_id=project)["state"] == authored
        cursor = dict(generation=1,seq=0)
        history = []
        while True:
            page = call("game.events", run_id=run, cursor=cursor, limit=128)
            assert page["dropped"] == 0
            history.extend(page["events"])
            cursor = page["next"]
            if len(page["events"]) < 128:
                break
        assert any(e["kind"] == "physics" and e["payload"]["kind"] == "contact" and e["payload"]["other"] == "wall" for e in history)
        if backend:
            assert capture() != before, "controlled actor did not change pixels"
        if project=="systems":
            assert sum(e["kind"]=="input_action" for e in history)==1
            assert sum(e["kind"]=="presentation_cue" for e in history)==1
        reset = call("game.reset", run_id=run, round_id=1, expected_step=final_tick)
        assert reset == call("game.state", run_id=run)
        if backend:
            assert capture() == before, "reset did not restore pixels"
        call("run.stop", run_id=run)
        return state["position_m"], history


def push(binary, root, batch, reverse=False):
    """Push the crates in a new process and return the body poses."""
    scene = root/"scene-room.json"
    original = scene.read_text(encoding="utf-8")
    if reverse:
        document = json.loads(original)
        document["state"]["physics"]["colliders"].reverse()
        # Bodies that come from models follow the object order.
        document["state"]["objects"].reverse()
        scene.write_text(json.dumps(document), encoding="utf-8")
    args = [str(binary), "session", "--project", str(root), "--captures", str(root/"shots"), "--role", "author"]
    with subprocess.Popen(args, cwd=root.parent, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as process:
        def call(op, **fields):
            process.stdin.write(json.dumps(dict(schema=1, request_id="crates", op=op, **fields))+"\n")
            process.stdin.flush()
            reply = json.loads(process.stdout.readline())
            assert reply["ok"], reply
            return reply["data"]

        project = call("project.open")["project_id"]
        run = call("run.start", project_id=project, scene_id="room", control="commanded", headless=True)["run_id"]
        def play():
            round_id = call("game.state", run_id=run)["round_id"]
            for tick in range(0, 120, batch):
                call("game.step", run_id=run, round_id=round_id, expected_step=tick, direction="D", steps=batch)
            return call("game.state", run_id=run)["bodies"]
        first = play()
        call("game.reset", run_id=run, round_id=1, expected_step=120)
        assert play() == first, "a reset round did not repeat"
        call("run.stop", run_id=run)
    scene.write_text(original, encoding="utf-8")
    return first


with tempfile.TemporaryDirectory() as folder:
    binary = Path(shutil.copy2(Path(sys.argv[1]), folder))
    for name in ("kinematic","systems"):
        root = Path(folder)/name
        shutil.copytree(Path("examples/projects")/name,root)
        expected = check(binary,root,"author",60)
        for role in ("author","player","evaluator"):
            for batch in (1,2,60):
                assert check(binary,root,role,batch) == expected
        for backend in sys.argv[2:]:
            assert check(binary,root,"author",60,backend) == expected
        print(name,"portable, roles, history and chunking ok")
    root = Path(folder)/"crates"
    shutil.copytree(Path("examples/projects/crates"), root)
    expected = push(binary, root, 60)
    assert expected[0]["entity"] == "crate-a" and expected[0]["position_m"][0] > 0, expected
    for batch, reverse in ((1, False), (60, True)):
        assert push(binary, root, batch, reverse) == expected
    print("crates push repeats across processes, batches and collider order")
