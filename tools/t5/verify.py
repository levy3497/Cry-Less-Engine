"""Compare two CLI builds on the same display. Pass baseline and candidate paths."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def capture(engine, output, backend, scene, suspended=False):
    args = [engine, "scene", "--backend", backend, "--frames", "3", "--capture", output]
    data = None
    if scene != "orbit":
        args.append("--stdin")
        data = Path(f"examples/scenes/{scene}.json").read_bytes()
        if suspended:
            doc = json.loads(data)
            doc["ops"][0]["object"]["transform"]["position"][1] = -0.30
            data = json.dumps(doc).encode()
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
            elif scene == "pair":
                old, _ = capture(base, path.with_suffix(".old.ppm"), backend, scene)
                # CI checks both cubes and the gap; apply that contract to both revisions.
                for candidate in (old, image):
                    left, gap, right = [candidate[15 + 3 * (y * 768 + x)] for x, y in ((220, 270), (410, 270), (480, 330))]
                    assert left > 160 and gap < 100 and right > 160
                # The original right cube touches the floor, where clipping changes edge
                # coverage. Lift it in memory to compare the remaining rendering exactly.
                lifted, _ = capture(current, path.with_suffix(".lifted.ppm"), backend, scene, suspended=True)
                old_lifted, _ = capture(base, path.with_suffix(".old-lifted.ppm"), backend, scene, suspended=True)
                assert lifted == old_lifted, (backend, scene, "suspended")
            else:
                old, _ = capture(base, path.with_suffix(".old.ppm"), backend, scene)
                assert image == old, (backend, scene)
            print(backend, scene, hashlib.sha256(image).hexdigest(), data["uploads"], flush=True)
