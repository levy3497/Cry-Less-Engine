"""Run at repo root. Build isolated source copies, sharing dependency artifacts."""
import json
import os
from pathlib import Path
import shutil
from statistics import median
import subprocess as sp
import tempfile
import sys

BASE = "81424ed"
TARGET = Path("target/t5-bench").resolve()
TARGET.mkdir(parents=True, exist_ok=True)
EXE = ".exe" if os.name == "nt" else ""
GAME_INPUTS = (
    "examples/games/it-was-right-there/cena-de-referencia.json",
    "examples/games/it-was-right-there/roteiro-de-referencia.json",
)


def build(root, version):
    dest = root / version
    dest.mkdir()
    sources = (sp.check_output(["git", "ls-tree", "-r", "--name-only", BASE, "src"],
                               text=True).splitlines() if version == "base" else
               [str(p) for p in Path("src").rglob("*") if p.is_file()])
    # The candidate embeds the game fixtures via include_str!; BASE predates them.
    assets = () if version == "base" else GAME_INPUTS
    for name in ["Cargo.toml", "Cargo.lock", *sources, *assets]:
        path = dest / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(sp.check_output(["git", "show", BASE + ":" + name])
                         if version == "base" else Path(name).read_bytes())
    for name in ("Cargo.toml", "Cargo.lock"):
        path = dest / name
        path.write_text(path.read_text().replace('name = "cryless"', f'name = "probe-{version}"'))
    if version == "base":
        render = dest / "src/render/mod.rs"
        code = render.read_text(encoding="utf8")
        marker = "self.queue.write_buffer(&self.uniform, 0, &encode(state));"
        assert code.count(marker) == 1
        render.write_text(code.replace(marker, """
        let encoded = encode(state);
        self.queue.write_buffer(&self.uniform, 0, &encoded);
        use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
        static WRITES: AtomicUsize = AtomicUsize::new(0);
        static BYTES: AtomicUsize = AtomicUsize::new(0);
        WRITES.fetch_add(1, Relaxed);
        BYTES.fetch_add(encoded.len(), Relaxed);
        if *frame == 134 {
            eprintln!("{} {}", WRITES.load(Relaxed), BYTES.load(Relaxed));
        }
"""), encoding="utf8")
    # Span 120 presentations after the first 15, without capture or GPU waits.
    scene = dest / "src/scene/mod.rs"
    code = scene.read_text(encoding="utf8")
    marker = "                if last {"
    assert code.count(marker) == 1
    scene.write_text(code.replace(marker, """
                static BEGIN: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
                if self.frame == 15 { BEGIN.get_or_init(std::time::Instant::now); }
                if self.frame == 135 { eprintln!("{}", BEGIN.get().unwrap().elapsed().as_nanos()); }
""" + marker), encoding="utf8")
    (dest / "src/bin").mkdir()
    shutil.copyfile("tools/benchmarks/load.rs", dest / "src/bin/load.rs")
    sp.run(["cargo", "build", "--locked", "--bins", "--target-dir", TARGET,
            "--manifest-path", dest / "Cargo.toml"], check=True)
    for binary in ["load", "cryless"]:
        source = binary if binary == "load" else "probe-" + version
        # Preserve the executable bit on Unix when staging the benchmark binaries.
        shutil.copy(TARGET / "debug" / (source + EXE), dest / (binary + EXE))
    return dest


def run(folder, name, backend):
    scene = Path("examples/scenes") / (name + ".json")
    if backend == "load":
        return list(map(int, sp.check_output([folder / ("load" + EXE), scene]).split()))
    args = [folder / ("cryless" + EXE), "scene", "--backend", backend, "--frames", "135"]
    data = None
    if name != "orbit":
        args.append("--stdin")
        data = scene.read_bytes()
    result = sp.run(args, capture_output=True, input=data, timeout=90)
    if result.returncode:
        raise RuntimeError(result.stdout, result.stderr)
    report = json.loads(result.stdout)["data"]
    assert report["frame"] == 135
    assert ("uploads" in report) == (folder.name == "current")
    *counts, ns = map(int, result.stderr.split())
    uploads = report.get("uploads")
    if folder.name == "base":
        writes, size = counts
        uploads = {"uniform_writes": writes, "uniform_bytes": size}
    return [round(ns / 120e6, 4), uploads]


with tempfile.TemporaryDirectory(dir=TARGET) as tmp:
    folders = [build(Path(tmp), v) for v in ("base", "current")]
    for backend in ["load", "vulkan"] + (["dx12"] if os.name == "nt" else []):
        for name in (["pair", "pyramids"] if backend == "load" else ["pair", "orbit", "pyramids"]):
            samples = {f: [] for f in (folders[1:] if name == "pyramids" else folders)}
            for i in range(3):
                for f in list(samples)[::1 if i % 2 == 0 else -1]:
                    samples[f].append(run(f, name, backend))
            for f, runs in samples.items():
                print(backend, name, f.name, median(r[0] for r in runs), runs, flush=True)
    sp.run([sys.executable, "tools/benchmarks/verify.py", *[f / ("cryless" + EXE) for f in folders]],
           check=True)
