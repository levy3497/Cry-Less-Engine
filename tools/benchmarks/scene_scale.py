"""Run against a trusted release executable. No external Python dependencies."""
import argparse
import json
import math
import os
from pathlib import Path
import subprocess
import tempfile
import time


def resident_mib(pid):
    if os.name == "nt":
        raw = subprocess.check_output(
            ["powershell.exe", "-NoProfile", "-Command", f"(Get-Process -Id {pid}).WorkingSet64"]
        )
        return round(int(raw) / 2**20, 1)
    status = Path(f"/proc/{pid}/status")
    if status.exists():
        for line in status.read_text().splitlines():
            if line.startswith("VmRSS:"):
                return round(int(line.split()[1]) / 1024, 1)
    return None


def check(binary, backend, size, root, shared):
    with subprocess.Popen(
        [binary, "session", "--project", str(root), "--captures", str(root / "shots"),
         "--backend", backend], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True
    ) as proc:
        def request(op, **args):
            line = json.dumps(dict(schema=1, request_id="scale", op=op, **args),
                              separators=(",", ":"))
            assert len(line.encode()) <= 65536
            proc.stdin.write(line + "\n")
            proc.stdin.flush()
            result = json.loads(proc.stdout.readline())
            if not result["ok"]:
                raise RuntimeError(result["error"])
            return result["data"]

        project = request("project.open")["project_id"]
        camera = dict(position=[0, 0, 12], target=[0, 0, 0], fov_y_degrees=55)
        state = dict(id="grid", objects=[], camera=camera)
        if shared:
            state["meshes"] = [dict(id="tile", triangles=[
                [[-1,-1,0],[1,-1,0],[1,1,0]], [[-1,-1,0],[1,1,0],[-1,1,0]]
            ])]
        scene = dict(project_id=project, scene_id="grid")
        rev = request("scene.create", project_id=project, state=state)["revision"]
        width = math.ceil(math.sqrt(size))
        pitch = 10 / width
        start = time.perf_counter()
        for base in range(0, size, 300):
            objects = []
            for i in range(base, min(base + 300, size)):
                x = round((i % width + .5)*pitch - 5, 5)
                y = round((i // width + .5)*pitch - 5, 5)
                transform = dict(position=[x, y, 0], rotation_degrees=[0]*3,
                                 scale=[round(.35*pitch, 6)]*3)
                objects.append(dict(id=f"o{i}", transform=transform))
                if shared:
                    objects[-1]["mesh"] = "tile"
            batch = request("scene.batch", **scene, expected_revision=rev, objects=objects)
            rev = batch["revision"]
        loaded = time.perf_counter()
        assert batch["objects"] == size
        request("scene.save", **scene, expected_revision=rev)
        request("scene.release", **scene, expected_revision=rev)
        rev = request("scene.load", project_id=project, snapshot=rev)["revision"]
        page = request("scene.page", project_id=project, offset=size-1, limit=1, expected_revision=rev)
        assert page["total"] == size and page["objects"][0]["id"] == f"o{size-1}"
        resident = resident_mib(proc.pid)
        result = dict(objects=size, load_ms=round((loaded-start)*1000), resident_mib=resident)
        for name, expected in [("visible", size), ("outside", 0)]:
            if not expected:
                camera["target"] = [0, 0, 20]
                request("scene.edit", **scene, expected_revision=rev, ops=[dict(op="camera", camera=camera)])
            run = request("run.start", **scene)
            rid = run["run_id"]
            assert run["visibility"]["submitted"] == expected, run["visibility"]
            assert run["backend"].lower() == backend
            shot = request("run.capture", run_id=rid)
            image = (root / "shots" / shot["path"]).read_bytes()
            assert image.startswith(b"P6\n768 512\n255\n")
            if expected:
                reference = image
            else:
                assert reference != image
            query = dict(run_id=rid, summary=True)
            frame = request("run.state", **query)["frame"]
            before = time.perf_counter()
            latencies = []
            for _ in range(40):
                time.sleep(0.025)
                begin = time.perf_counter()
                request("run.state", **query)
                latencies.append((time.perf_counter()-begin)*1000)
            delta = request("run.state", **query)["frame"] - frame
            result[name] = dict(state_p95_ms=round(sorted(latencies)[37], 3),
                                frames_per_second=round(delta/(time.perf_counter()-before), 1),
                                working_set_mib=resident_mib(proc.pid))
            request("run.stop", run_id=rid)
            result[name]["after_stop_mib"] = resident_mib(proc.pid)
        print(json.dumps(result), flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("binary")
    parser.add_argument("backend", choices=["dx12", "vulkan"])
    parser.add_argument("counts", nargs="*", type=int, default=[100, 1000, 10000, 100000])
    parser.add_argument("--shared", action="store_true")
    args = parser.parse_args()
    for count in args.counts:
        with tempfile.TemporaryDirectory() as directory:
            folder = Path(directory)
            (folder / "cryless.json").write_text('{"schema":1,"id":"scale"}')
            check(args.binary, args.backend, count, folder, args.shared)
