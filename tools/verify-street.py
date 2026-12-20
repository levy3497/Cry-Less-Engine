"""Independent acceptance test. Only run against a trusted local build."""
import hashlib
import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path


def verify(root, backend, role, speed, missing=False):
    process = subprocess.Popen(
        [str(root / "cryless.exe"), "session", "--project", "project",
         "--captures", "shots", "--backend", backend, "--role", role],
        cwd=root, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True,
    )

    def request(op, failure=None, **args):
        line = dict(schema=1, request_id="test", op=op, **args)
        process.stdin.write(json.dumps(line) + "\n")
        process.stdin.flush()
        result = json.loads(process.stdout.readline())
        if failure:
            assert not result["ok"] and result["error"]["code"] == failure, result
            return
        assert result["ok"], result
        return result["data"]

    try:
        if missing:
            request("project.open", "invalid_project")
            return
        project = request("project.open")
        assert project == dict(project_id="street", scenes=["avenue"])
        request("scene.load", "permission_denied", project_id="street", snapshot="avenue")
        headless = role == "player"
        run = request("run.start", project_id="street", scene_id="avenue",
                      control="commanded", headless=headless)
        rid = run["run_id"]
        replay = []
        for step in [0, 30]:
            args = dict(run_id=rid, expected_step=step, round_id=1, direction="W", steps=30)
            state = request("game.step", **args)
            request("game.step", "game_conflict", **args)
            assert request("game.state", run_id=rid)["step"] == step + 30
            assert abs(state["xz"][1] - (3-speed*(step+30)/60000)) < 1e-5
            sounds = [dict(id="footstep", tick=step+30)]
            if step == 0:
                sounds.insert(0, dict(id="street_air", tick=1))
            assert state["audio"] == sounds
            replay.append((state["events"], sounds))
        image = None
        if headless:
            request("run.capture", "permission_denied", run_id=rid)
        else:
            shot = request("run.capture", run_id=rid)
            data = (root / "shots" / shot["path"]).read_bytes()
            assert data.startswith(b"P6\n768 512\n255\n")
            assert len(data.split(b"\n", 3)[3]) == 768*512*3
            image = hashlib.sha256(data).hexdigest()
        request("run.stop", run_id=rid)
        return replay, image
    finally:
        process.stdin.close()
        process.wait(timeout=20)


def main():
    if not __debug__:
        raise RuntimeError("Checks require Python assertions")
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp) / "street"
        shutil.copytree(sys.argv[1], root)
        assert not (root / ".git").exists()
        assert "MIT License" in (root / "LICENSE").read_text(encoding="utf8")
        notices = (root / "THIRD-PARTY.txt").read_text(encoding="utf8")
        for package in ["wgpu", "wasmi", "cpal", "glam", "serde", "sha2"]:
            assert package + " v" in notices
        project = root / "project"
        config = project / "cryless.json"
        snapshot = project / "scene-avenue.json"
        asset = project / "assets/bear.glb"
        original = asset.read_bytes()
        manifest = json.loads(config.read_text())
        saved = json.loads(snapshot.read_text())
        baseline = {}
        for speed in [2400, 1200]:
            replay, _ = verify(root, "dx12", "player", speed)
            for backend in ["dx12", "vulkan"]:
                events, image = verify(root, backend, "evaluator", speed)
                assert events == replay
                assert image != baseline.get(backend)
                baseline[backend] = image
                print(backend, speed, image, flush=True)
            if speed == 2400:
                alternate = original.replace(b"0.64, 0.25, 0.07", b"0.08, 0.45, 0.65")
                assert alternate != original
                asset.write_bytes(alternate)
                manifest["startup"]["walk"]["speed_mm_s"] = 1200
                manifest["assets"][0]["version"] = 2
                saved["model"].update(version=2, sha256=hashlib.sha256(alternate).hexdigest())
                saved["state"]["camera"]["position"][0] = -1
                saved["state"]["sun"]["direction"][0] = .7
                saved["state"]["objects"][-1]["transform"]["scale"][1] = 3
                config.write_text(json.dumps(manifest))
                snapshot.write_text(json.dumps(saved))
        asset.rename(asset.with_suffix(".absent"))
        verify(root, "dx12", "player", 1200, missing=True)
        print("Portable street OK")


if __name__ == "__main__":
    main()
