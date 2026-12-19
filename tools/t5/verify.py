"""Compare two CLI builds on the same display. Pass baseline and candidate paths."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def capture(engine, output, backend, scene):
    args = [engine, "scene", "--backend", backend, "--frames", "3", "--capture", output]
    data = None
    if scene != "orbit":
        args.append("--stdin")
        data = Path(f"examples/scenes/{scene}.json").read_bytes()
    result = subprocess.run(args, input=data, capture_output=True, timeout=60)
    if result.returncode:
        raise RuntimeError(result.stdout, result.stderr)
    report = json.loads(result.stdout)["data"]
    assert report["frame"] == 3
    ppm = output.read_bytes()
    assert len(ppm) == 1179663 and ppm.startswith(b"P6\n768 512\n255\n")
    return ppm, report


def check_floor(engine, tmp, backend):
    doc = json.loads(Path("examples/scenes/pair.json").read_bytes())
    state = doc["state"]
    state["camera"] = dict(position=[0, 3, 7], target=[0, -3, 0], fov_y_degrees=40)
    cube = dict(id="test", transform=dict(position=[0, -3, 0],
                rotation_degrees=[0, 0, 0], scale=[1, 1, 1]))
    def image(label, objects):
        dest = Path(tmp) / f"{backend}-{label}.ppm"
        args = [engine, "scene", "--stdin", "--backend", backend, "--frames", "1", "--capture", dest]
        result = subprocess.run(args, input=json.dumps({"schema":1, "state":dict(state, objects=objects)}).encode(),
                                capture_output=True, timeout=60)
        assert result.returncode == 0, result.stdout
        return dest.read_bytes()
    empty = image("empty", [])
    assert image("buried", [cube]) == empty, backend
    cube["transform"]["position"][1] = -1
    crossing = image("crossing", [cube])
    assert crossing != empty
    cube["transform"]["position"][1] = 0
    assert image("above", [cube]) not in (empty, crossing)
    # The pixel just above the center sees a descending ray shallower than 0.0001.
    eye_y = -0.99999
    state["camera"] = dict(position=[0, eye_y, 0], target=[0, eye_y - 0.00076, -1],
                           fov_y_degrees=40)
    grazing = image("grazing", [])
    offset = 15 + 3 * (255 * 768 + 384)
    sky = 15 + 3 * (200 * 768 + 384)
    assert grazing[offset] > grazing[sky] + 20, (backend, grazing[offset], grazing[sky])
    print(backend, "floor OK", flush=True)


base, current = sys.argv[1:]
with tempfile.TemporaryDirectory() as tmp:
    for backend in (["vulkan", "dx12"] if os.name == "nt" else ["vulkan"]):
        check_floor(current, tmp, backend)
        for scene in ["orbit", "pair", "pyramids"]:
            path = Path(tmp) / f"{backend}-{scene}.ppm"
            image, data = capture(current, path, backend, scene)
            if scene == "pyramids":
                assert data["uploads"]["mesh_bytes"] == 288
                left, gap, right = [image[15 + 3 * (270 * 768 + x)] for x in (240, 384, 500)]
                assert left > 160 and gap < 100 and right > 160
            else:
                old, _ = capture(base, path.with_suffix(".old.ppm"), backend, scene)
                assert image == old, (backend, scene)
            print(backend, scene, hashlib.sha256(image).hexdigest(), data["uploads"], flush=True)
