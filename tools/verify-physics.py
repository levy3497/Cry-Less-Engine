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
        def call(op, **fields):
            process.stdin.write(json.dumps(dict(schema=1, request_id="physics", op=op, **fields))+"\n")
            process.stdin.flush()
            reply = json.loads(process.stdout.readline())
            assert reply["ok"], reply
            return reply["data"]

        call("project.open")
        authored = call("scene.state", project_id="kinematic")["state"]
        run = call("run.start", project_id="kinematic", scene_id="room", control="commanded", headless=not backend)["run_id"]
        def capture():
            shot = call("run.capture", run_id=run)
            raw = (root/"shots"/shot["path"]).read_bytes()
            assert raw.startswith(b"P6") and len(raw) > shot["width"]*shot["height"]*3
            return raw
        before = capture() if backend else None
        for tick in range(0,60,batch):
            call("game.step", run_id=run, round_id=1, expected_step=tick, direction="D", steps=batch)
        state = call("game.state", run_id=run)
        assert abs(state["position_m"][0]-0.649) < 0.002, state
        assert call("scene.state", project_id="kinematic")["state"] == authored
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
        reset = call("game.reset", run_id=run, round_id=1, expected_step=60)
        assert reset == call("game.state", run_id=run)
        if backend:
            assert capture() == before, "reset did not restore pixels"
        call("run.stop", run_id=run)
        return state["position_m"], history


with tempfile.TemporaryDirectory() as folder:
    root = Path(folder)/"content"
    binary = Path(shutil.copy2(Path(sys.argv[1]), folder))
    shutil.copytree("examples/projects/kinematic",root)
    expected = check(binary,root,"author",60)
    for role in ("author","player","evaluator"):
        for batch in (1,2,60):
            assert check(binary,root,role,batch) == expected
    for backend in sys.argv[2:]:
        assert check(binary,root,"author",60,backend) == expected
    print("kinematic portable, roles, history and chunking ok")
