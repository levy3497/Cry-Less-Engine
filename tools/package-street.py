"""Build a local, source-free test folder from the locked Windows release."""
import json
import shutil
import subprocess
import sys
from pathlib import Path

root = Path(__file__).resolve().parents[1]
out = Path(sys.argv[1]).resolve()
out.mkdir()
shutil.copyfile(root / "target/release/cryless.exe", out / "cryless.exe")
shutil.copytree(root / "examples/projects/street", out / "project")
shutil.copyfile(root / "LICENSE", out / "LICENSE")
shutil.copyfile(root / "docs/referencia/rua.md", out / "README.md")


def cargo(*args):
    return subprocess.check_output(["cargo", *args, "--locked", "--offline"],
                                   cwd=root, encoding="utf8")


packages = json.loads(cargo("metadata", "--format-version", "1",
                            "--filter-platform", "x86_64-pc-windows-msvc"))["packages"]
used = set(cargo("tree", "--workspace", "--prefix", "none", "--format",
                 "{p}", "--edges", "normal,build", "--no-dedupe").splitlines())
with (out / "THIRD-PARTY.txt").open("w", encoding="utf8") as notices:
    for package in packages:
        name = f"{package['name']} v{package['version']}"
        if not package["source"] or name not in used:
            continue
        print(name, package["license"], package["repository"], file=notices)
        base = Path(package["manifest_path"]).parent
        texts = sorted(p for p in base.iterdir() if p.is_file() and
                       p.name.upper().startswith(("LICENSE", "COPYING", "NOTICE", "COPYRIGHT")))
        if not texts:
            if "Apache-2.0" not in package["license"]:
                raise RuntimeError(f"Missing license for {name}")
            texts = [next(Path(p["manifest_path"]).parent / "LICENSE-APACHE"
                          for p in packages if p["name"] == "serde")]
            print("Apache-2.0", file=notices)
        for path in texts:
            print(path.read_text(encoding="utf8"), file=notices)

