"""Build a folder that plays one project: binary, declared files and licenses.

Usage: python -B tools/package-project.py PROJECT OUTPUT
"""
import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

root = Path(__file__).resolve().parents[1]
windows = os.name == "nt"
exe = "cryless.exe" if windows else "cryless"


def cargo(*args):
    return subprocess.check_output(["cargo", *args, "--locked"], cwd=root, encoding="utf8")


def build(host):
    """Release binary without build-machine paths or the Visual C++ runtime."""
    home = Path(os.environ.get("CARGO_HOME") or Path.home() / ".cargo")
    flags = [f"--remap-path-prefix={source}={name}" for source, name in
             ((Path.home(), "home"), (home.resolve(), "cargo"), (root, "cryless"))]
    if windows:
        flags += ["-Ctarget-feature=+crt-static", "-Clink-arg=/PDBALTPATH:%_PDB%"]
    target = root / "target/package"
    env = dict(os.environ, CARGO_ENCODED_RUSTFLAGS="\x1f".join(flags))
    # An explicit target keeps these flags away from build scripts.
    subprocess.run(["cargo", "build", "--release", "--locked", "--target", host,
                    "--target-dir", target], cwd=root, env=env, check=True)
    return target / host / "release" / exe


def check(binary, project):
    """Opens the project and starts, without a window, every scene it can reach."""
    with tempfile.TemporaryDirectory() as captures, subprocess.Popen(
            [binary, "session", "--project", project, "--captures", captures],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, encoding="utf8") as process:
        def call(op, scene=None, **args):
            request = dict(schema=1, request_id="package", op=op, **args)
            process.stdin.write(json.dumps(request) + "\n")
            process.stdin.flush()
            reply = json.loads(process.stdout.readline())
            if not reply["ok"]:
                where = f"scene-{scene}.json: " if scene else ""
                sys.exit(f"Invalid project: {where}{json.dumps(reply['error'])}")
            return reply["data"]

        opened = call("project.open")
        if not opened["scenes"]:
            sys.exit("Invalid project: cryless.json declares no startup scene")
        project_id = opened["project_id"]

        def play(scene_id, scene=None):
            run = call("run.start", scene, project_id=project_id,
                       scene_id=scene_id, control="commanded", headless=True)
            call("run.stop", scene, run_id=run["run_id"])

        play(opened["scenes"][0])
        # A transition loads the next scene only during play; load each one now.
        for name in reachable(project)[1:]:
            current = call("scene.state", name, project_id=project_id)
            call("scene.release", name, project_id=project_id,
                 scene_id=current["state"]["id"],
                 expected_revision=current["revision"])
            call("scene.load", name, project_id=project_id, snapshot=name)
            loaded = call("scene.state", name, project_id=project_id)
            play(loaded["state"]["id"], name)


def reachable(project):
    """The startup scene and every scene an action leads to, in that order."""
    manifest = json.loads((Path(project) / "cryless.json").read_bytes())
    scenes = [manifest["startup"]["snapshot"]]
    for name in scenes:
        try:
            text = (Path(project) / f"scene-{name}.json").read_bytes()
            program = json.loads(text)["state"].get("program") or {}
            targets = [a.get("scene") for a in program.get("actions", {}).values()]
        except (ValueError, KeyError, AttributeError, TypeError):
            continue  # The engine names what is wrong when check() loads it.
        for target in targets:
            # A link without a file is refused when its scene is loaded.
            if (target and target not in scenes
                    and (Path(project) / f"scene-{target}.json").is_file()):
                scenes.append(target)
    return scenes


def declared(project):
    """Only what the manifest names, plus the project's own license files."""
    manifest = json.loads((project / "cryless.json").read_bytes())
    files = ["cryless.json", *(f"scene-{name}.json" for name in reachable(project))]
    files += [asset["path"] for asset in manifest.get("assets") or []]
    files += sorted(p.name for p in project.iterdir() if p.is_file() and
                    p.name.upper().startswith(("LICENSE", "COPYING", "NOTICE")))
    return files


def notices(path, host):
    packages = json.loads(cargo("metadata", "--format-version", "1",
                                "--filter-platform", host))["packages"]
    used = set(cargo("tree", "--workspace", "--prefix", "none", "--format",
                     "{p}", "--edges", "normal,build", "--no-dedupe").splitlines())
    with path.open("w", encoding="utf8") as out:
        for package in packages:
            name = f"{package['name']} v{package['version']}"
            if not package["source"] or name not in used:
                continue
            print(name, package["license"], package["repository"], file=out)
            base = Path(package["manifest_path"]).parent
            texts = sorted(p for p in base.iterdir() if p.is_file() and
                           p.name.upper().startswith(("LICENSE", "COPYING", "NOTICE", "COPYRIGHT")))
            if not texts:
                if "Apache-2.0" not in package["license"]:
                    raise RuntimeError(f"Missing license for {name}")
                texts = [next(Path(p["manifest_path"]).parent / "LICENSE-APACHE"
                              for p in packages if p["name"] == "serde")]
                print("Apache-2.0", file=out)
            for text in texts:
                print(text.read_text(encoding="utf8"), file=out)


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    project, out = (Path(a).resolve() for a in sys.argv[1:])
    if out.exists() and (not out.is_dir() or any(out.iterdir())):
        sys.exit("Output already exists and is not empty")
    host = next(line.split()[1] for line in subprocess.check_output(
        ["rustc", "-vV"], cwd=root, encoding="utf8").splitlines() if line.startswith("host:"))
    binary = build(host)
    check(binary, project)

    created = not out.exists()
    staging = Path(tempfile.mkdtemp(prefix=".package-", dir=out.parent))
    try:
        for name in declared(project):
            target = staging / "project" / name
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(project / name, target)
        shutil.copy2(binary, staging / exe)
        shutil.copyfile(root / "LICENSE", staging / "LICENSE")
        notices(staging / "THIRD-PARTY.txt", host)
        # Proves the copied files are enough, not only the source directory.
        check(staging / exe, staging / "project")
        if not created:
            out.rmdir()
        staging.rename(out)
    finally:
        shutil.rmtree(staging, ignore_errors=True)
    print(f"Package ready: run {exe} in {out.name}")


if __name__ == "__main__":
    main()
