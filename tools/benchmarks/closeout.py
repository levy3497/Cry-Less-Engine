"""Compare indexed mesh candidates and synchronous capture on the T5 runtime."""

import argparse
import copy
import ctypes
import json
import math
import os
from pathlib import Path
import statistics
import struct
import subprocess
import tempfile
import time


def encode(value):
    return json.dumps(value, separators=(",", ":")).encode()


def expand(vertices, faces):
    triangles = []
    for face in faces:
        if len(face) != 3 or any(type(i) is not int or not 0 <= i < len(vertices) for i in face):
            raise ValueError("invalid triangle index")
        triangles.append([vertices[i] for i in face])
    return triangles


def normal(face):
    a, b, c = face
    u, v = (tuple(y - x for x, y in zip(a, p)) for p in (b, c))
    cross = tuple(u[(i + 1) % 3] * v[(i + 2) % 3] - u[(i + 2) % 3] * v[(i + 1) % 3] for i in range(3))
    length = math.hypot(*cross)
    return tuple(component / length for component in cross)


def median_load(document, reader):
    batches = []
    for _ in range(7):
        start = time.perf_counter_ns()
        for _ in range(1000):
            reader(json.loads(document))
        batches.append((time.perf_counter_ns() - start) / 1_000_000)
    return round(statistics.median(batches), 3)


def mesh_comparison(triangles):
    vertices = list(dict.fromkeys(tuple(p) for face in triangles for p in face))
    positions = {p: i for i, p in enumerate(vertices)}
    faces = [[positions[tuple(p)] for p in face] for face in triangles]
    # The shader has one fixed UV triangle per face. Preserve those assignments.
    uvs = [(0, 0), (1, 0), (0.5, 1)]
    corners = [[(position, uv) for uv, position in enumerate(face)] for face in faces]
    attributes = list(dict.fromkeys(corner for face in corners for corner in face))
    attribute_ids = {corner: i for i, corner in enumerate(attributes)}
    uv_faces = [[attribute_ids[corner] for corner in face] for face in corners]
    uv_vertices = [(*vertices[position], *uvs[uv]) for position, uv in attributes]
    decoded = expand(uv_vertices, uv_faces)
    assert all([vertex[3:] for vertex in face] == uvs for face in decoded)
    assert len(uv_vertices) > len(vertices), "a single UV per position loses a seam"
    rebuilt = [[list(p[:3]) for p in face] for face in decoded]
    assert rebuilt == triangles
    assert list(map(normal, rebuilt)) == list(map(normal, triangles))
    for invalid in (-1, len(vertices), 1.0, True):
        try:
            expand(vertices, [[0, 1, invalid]])
        except ValueError:
            continue
        raise AssertionError("accepted an invalid index")

    representations = {
        "flat": (triangles, lambda doc: doc, len(triangles) * struct.calcsize("<9f")),
        "indexed_xyz": ({"vertices": vertices, "faces": faces},
                        lambda doc: expand(doc["vertices"], doc["faces"]),
                        len(vertices) * struct.calcsize("<3f") + len(faces) * struct.calcsize("<3H")),
        "indexed_xyz_uv": ({"vertices": uv_vertices, "faces": uv_faces},
                           lambda doc: expand(doc["vertices"], doc["faces"]),
                           len(uv_vertices) * struct.calcsize("<5f") + len(uv_faces) * struct.calcsize("<3H")),
    }
    result = {}
    for name, (value, read, packed) in representations.items():
        document = encode(value)
        result[name] = {"json_bytes": len(document), "packed_bytes": packed,
                        "decode_1000_ms": median_load(document, read)}
    return result, rebuilt


def cpu_timer(process):
    if os.name == "nt":
        def cpu_ms():
            created, exited, kernel, user = (ctypes.c_ulonglong() for _ in range(4))
            if not ctypes.windll.kernel32.GetProcessTimes(
                ctypes.c_void_p(int(process._handle)), ctypes.byref(created), ctypes.byref(exited),
                ctypes.byref(kernel), ctypes.byref(user),
            ):
                raise ctypes.WinError()
            return (kernel.value + user.value) / 10_000
        return cpu_ms
    import resource
    before = resource.getrusage(resource.RUSAGE_CHILDREN)

    def cpu_ms():
        after = resource.getrusage(resource.RUSAGE_CHILDREN)
        return ((after.ru_utime - before.ru_utime) + (after.ru_stime - before.ru_stime)) * 1000
    return cpu_ms


def render(engine, scene, backend, frames, output=None):
    args = [engine, "scene", "--stdin", "--backend", backend, "--frames", str(frames)]
    if output:
        args.extend(["--capture", str(output)])
    payload = encode(scene)
    start = time.perf_counter()
    with subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as process:
        cpu_ms = cpu_timer(process)
        try:
            stdout, stderr = process.communicate(input=payload, timeout=30)
        except subprocess.TimeoutExpired:
            process.kill()
            process.communicate()
            raise
        sample = {"wall_ms": (time.perf_counter() - start) * 1000, "cpu_ms": cpu_ms()}
        if process.returncode:
            raise RuntimeError(stdout.decode(errors="replace"), stderr.decode(errors="replace"))
    report = json.loads(stdout)["data"]
    assert report["frame"] == frames and report["backend"].lower() == backend
    if output:
        ppm = output.read_bytes()
        assert ppm.startswith(b"P6\n768 512\n255\n") and len(ppm) == 15 + 768 * 512 * 3
    return sample, report["mesh"]["draws_per_pass"]


def summarize(samples):
    return {key: round(statistics.median(sample[key] for sample in samples), 3) for key in samples[0]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("engine", type=Path)
    parser.add_argument("--backend", nargs="+", choices=("vulkan", "dx12"), default=["vulkan"])
    parser.add_argument("--pairs", type=int, default=9)
    if (args := parser.parse_args()).pairs < 3:
        parser.error("use at least three pairs")
    scene = json.loads(Path("examples/scenes/pyramids.json").read_bytes())
    comparison, rebuilt = mesh_comparison(scene["state"]["meshes"][0]["triangles"])
    print(json.dumps({"mesh": comparison}), flush=True)
    converted = copy.deepcopy(scene)
    converted["state"]["meshes"][0]["triangles"] = rebuilt
    game = json.loads(Path("examples/games/it-was-right-there/cena-de-referencia.json").read_bytes())
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory)
        for backend in args.backend:
            original = path / f"original-{backend}.ppm"
            expanded = path / f"expanded-{backend}.ppm"
            render(args.engine.resolve(), scene, backend, 1, original)
            render(args.engine.resolve(), converted, backend, 1, expanded)
            assert original.read_bytes() == expanded.read_bytes(), backend
            expected_ppm = None
            measurements = {False: [], True: []}
            for run in range(args.pairs):
                for capture in ([False, True] if run % 2 == 0 else [True, False]):
                    output = path / f"capture-{backend}-{run}.ppm" if capture else None
                    sample, draws = render(args.engine.resolve(), game, backend, 30, output)
                    if output:
                        pixels = output.read_bytes()
                        if expected_ppm is None:
                            expected_ppm = pixels
                        assert pixels == expected_ppm, (backend, run)
                    measurements[capture].append(sample)
            paired = [{key: capture[key] - plain[key] for key in plain}
                      for plain, capture in zip(measurements[False], measurements[True])]
            print(json.dumps({"backend": backend, "pairs": args.pairs, "draws_per_pass": draws,
                              "plain": summarize(measurements[False]), "capture": summarize(measurements[True]),
                              "paired_extra": summarize(paired), "mesh_and_capture_images": "equal"}), flush=True)


if __name__ == "__main__":
    main()
