"""Proof that projects package the same way and fail early when broken."""
import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

root = Path(__file__).resolve().parents[1]
script = root / "tools/package-project.py"
personal = {str(p).encode() for p in (Path.home(), root)}
personal |= {p.replace(b"\\", b"/") for p in personal}


def package(project, out):
    return subprocess.run([sys.executable, "-B", script, project, out],
                          capture_output=True, text=True)


def open_package(folder, cwd):
    binary = next(folder.glob("cryless*"))
    done = subprocess.run([binary], cwd=cwd, stdin=subprocess.DEVNULL,
                          capture_output=True, text=True, timeout=60)
    return done.returncode, json.loads(done.stdout)


with tempfile.TemporaryDirectory() as temp:
    temp = Path(temp)
    base = temp / "with space"
    base.mkdir()
    for name, expected in {
        "systems": {"cryless.json", "scene-room.json", "assets/actor.glb",
                    "assets/click.wav", "assets/finish.wav"},
        "werewolf-walk": {"cryless.json", "scene-stage.json", "assets/triangles.glb"},
        "keys": {"cryless.json", "scene-level1.json", "scene-level2.json"},
    }.items():
        out = base / name
        done = package(root / "examples/projects" / name, out)
        assert done.returncode == 0, done.stdout + done.stderr
        files = {p.relative_to(out).as_posix() for p in out.rglob("*") if p.is_file()}
        binary = next(out.glob("cryless*"))
        assert files == {f"project/{f}" for f in expected} | {
            binary.name, "LICENSE", "THIRD-PARTY.txt"}, files
        content = binary.read_bytes()
        leaked = [p for p in personal if p in content]
        assert not leaked, "build machine paths in the binary"
        if sys.platform == "win32":
            lower = content.lower()
            assert b"vcruntime140" not in lower and b"msvcp140" not in lower

        refused = package(root / "examples/projects" / name, out)
        assert refused.returncode and "not empty" in refused.stderr

    broken = temp / "broken"
    shutil.copytree(root / "examples/projects/systems", broken)
    (broken / "assets/actor.glb").write_bytes(b"not a model")
    done = package(broken, base / "broken")
    assert done.returncode and "Invalid project" in done.stderr, done.stderr
    assert not (base / "broken").exists()
    assert not list(base.glob(".package-*"))

    # A scene that only a transition reaches is checked too.
    chain = temp / "chain"
    shutil.copytree(root / "examples/projects/keys", chain)
    level = chain / "scene-level2.json"
    scene = json.loads(level.read_bytes())
    scene["state"]["objects"][0].pop("model", None)
    scene["state"]["objects"][0]["mesh"] = "missing"
    level.write_text(json.dumps(scene), encoding="utf8")
    done = package(chain, base / "chain")
    assert done.returncode and "scene-level2.json" in done.stderr, done.stderr
    assert not (base / "chain").exists()

    (base / "systems/project/assets/click.wav").unlink()
    code, reply = open_package(base / "systems", temp)
    assert code == 1 and reply["error"]["file"] == "assets/click.wav", reply

print("Package proof passed")
