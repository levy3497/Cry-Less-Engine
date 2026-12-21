"""Run against a trusted release executable. No external Python dependencies."""
import argparse
import json
import math
import os
from pathlib import Path
import shutil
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


def gpu_memory_mib(pid):
    if os.name != "nt":
        return None
    command = (
        "$p = Get-CimInstance -ClassName Win32_PerfFormattedData_GPUPerformanceCounters_GPUProcessMemory "
        f"| Where-Object Name -Like 'pid_{pid}_*'; "
        "$p | Select-Object DedicatedUsage,SharedUsage | ConvertTo-Json -Compress"
    )
    try:
        raw = subprocess.check_output(
            ["powershell.exe", "-NoProfile", "-Command", command],
            text=True, timeout=10, stderr=subprocess.DEVNULL,
        ).strip()
        if not raw:
            return None
        rows = json.loads(raw)
        if isinstance(rows, dict):
            rows = [rows]
        return {key: round(sum(int(row[field]) for row in rows) / 2**20, 2)
                for key, field in (("dedicated", "DedicatedUsage"), ("shared", "SharedUsage"))}
    except (subprocess.SubprocessError, ValueError, KeyError):
        return None


def p95(samples):
    if not samples:
        return None
    return sorted(samples)[math.ceil(.95 * len(samples)) - 1]


def stage_summary(path):
    runs = {}
    with path.open(encoding="utf-8") as stream:
        for line in stream:
            try:
                row = json.loads(line)
            except ValueError:
                continue
            if not isinstance(row, dict):
                continue
            kind = row.get("kind")
            if kind in ("cpu_stages", "gpu_timestamps", "gpu_timestamps_end"):
                runs.setdefault(row["run"], {}).setdefault(kind, []).append(row)
    result = {}
    for name, run in zip(("visible", "outside"), (runs[n] for n in sorted(runs)), strict=True):
        samples = {}
        capture_frames = set()
        cpu = run.get("cpu_stages", [])
        if not cpu or not any("cull" in dict(row["stages_ns"]) for row in cpu):
            raise RuntimeError(f"{name}: CPU stage profile is missing initial culling")
        for row in cpu:
            mode = "capture" if row.get("capture_mode") else "frame"
            if mode == "capture":
                capture_frames.add(row["frame"])
            for stage, duration in row["stages_ns"]:
                samples.setdefault(f"{mode}_cpu_{stage}", []).append(duration)
        cpu_frames = {row["frame"] for row in cpu}
        unmatched = 0
        for row in run.get("gpu_timestamps", []):
            if row["frame"] not in cpu_frames:
                unmatched += 1
                continue
            mode = "capture" if row["frame"] in capture_frames else "frame"
            for i, duration in enumerate(row.get("pass_ns", [])):
                if duration is not None:
                    samples.setdefault(f"{mode}_gpu_color_pass_{i}", []).append(duration)
            if row.get("copy_ns") is not None:
                samples.setdefault(f"{mode}_gpu_copy", []).append(row["copy_ns"])
        result[name] = {
            "timestamp_supported": cpu[-1]["timestamp_supported"],
            "timestamp_enabled": cpu[-1]["timestamp_enabled"],
            "unmatched_gpu_samples": unmatched,
            "reported_gpu_drops": sum(row.get("dropped_before", 0) for row in run.get("gpu_timestamps", []))
                                  + sum(row.get("dropped_before", 0) for row in run.get("gpu_timestamps_end", [])),
            "stages": {stage: {"samples": len(times), "p95_us": round(p95(times)/1000, 2)}
                       for stage, times in samples.items()},
        }
    return result



def check(binary, backend, size, root, shared, shadows=False, rig_state=None):
    log_path = root / "stages.jsonl"
    env = dict(os.environ, CRYLESS_STAGE_PROFILE="1", CRYLESS_GPU_TIMESTAMPS="1")
    rig_count = len(rig_state["objects"]) if rig_state else 0
    with log_path.open("w", encoding="utf-8") as log, subprocess.Popen(
        [binary, "session", "--project", str(root), "--captures", str(root / "shots"),
         "--backend", backend], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, stderr=log, env=env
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
        if rig_state:
            state.update({key: rig_state[key] for key in ("objects", "resources", "playback", "program")})
        if shadows:
            state["sun"] = dict(direction=[-.45,-1,-.85], color=[1,1,1], intensity=1, shadows=True)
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
        assert batch["objects"] == size + rig_count
        request("scene.save", **scene, expected_revision=rev)
        request("scene.release", **scene, expected_revision=rev)
        reload_started = time.perf_counter()
        rev = request("scene.load", project_id=project, snapshot=rev)["revision"]
        reload_ms = (time.perf_counter()-reload_started)*1000
        page = request("scene.page", project_id=project, offset=size+rig_count-1, limit=1, expected_revision=rev)
        assert page["total"] == size + rig_count and page["objects"][0]["id"] == f"o{size-1}"
        resident = resident_mib(proc.pid)
        result = dict(objects=size + rig_count, animated=rig_count,
                      geometry="shared" if shared else "cubes", shadows=shadows,
                      batch_admission_ms=round((loaded-start)*1000, 2),
                      validate_reload_ms=round(reload_ms, 2), resident_mib=resident)
        for name, expected in [("visible", size), ("outside", 0)]:
            if not expected:
                camera["target"] = [0, 0, 20]
                request("scene.edit", **scene, expected_revision=rev, ops=[dict(op="camera", camera=camera)])
            begin = time.perf_counter()
            run = request("run.start", **scene, **({"control": "commanded"} if rig_count else {}))
            startup_ms = (time.perf_counter()-begin)*1000
            rid = run["run_id"]
            assert run["visibility"]["submitted"] == expected + rig_count, run["visibility"]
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
            actions = []
            for tick in range(40):
                time.sleep(0.025)
                begin = time.perf_counter()
                request("run.state", **query)
                latencies.append((time.perf_counter()-begin)*1000)
                if rig_count:
                    begin = time.perf_counter()
                    action = request("game.action", run_id=rid, round_id=1, expected_step=tick, action="wait", steps=1)
                    assert action["step"] == tick + 1
                    actions.append((time.perf_counter()-begin)*1000)
            delta = request("run.state", **query)["frame"] - frame
            elapsed = time.perf_counter()-before
            result[name] = dict(state_p95_ms=round(p95(latencies), 3),
                                pose_step_roundtrip_p95_ms=round(p95(actions), 3) if actions else None,
                                window_upload_and_first_frame_ms=round(startup_ms, 2),
                                color_draws=run["visibility"]["color_draws"],
                                unculled_draw_ranges=run["mesh"]["draws_per_pass"],
                                mesh_upload_bytes=run["uploads"]["mesh_bytes"],
                                process_gpu_memory_mib=gpu_memory_mib(proc.pid),
                                frames_per_second=round(delta/elapsed, 1),
                                working_set_mib=resident_mib(proc.pid))
            request("run.stop", run_id=rid)
            result[name]["after_stop_mib"] = resident_mib(proc.pid)
    result["render_stages"] = stage_summary(log_path)
    print(json.dumps(result), flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("binary")
    parser.add_argument("backend", choices=["dx12", "vulkan"])
    parser.add_argument("counts", nargs="*", type=int, default=[100, 1000, 10000, 100000])
    parser.add_argument("--shared", action="store_true")
    parser.add_argument("--shadows", action="store_true")
    parser.add_argument("--rig-project", type=Path)
    args = parser.parse_args()
    for count in args.counts:
        with tempfile.TemporaryDirectory() as directory:
            folder = Path(directory)
            rig_state = None
            if args.rig_project:
                manifest = json.loads((args.rig_project / "cryless.json").read_text(encoding="utf-8"))
                startup = manifest.pop("startup")["snapshot"]
                rig_state = json.loads((args.rig_project / f"scene-{startup}.json").read_text(encoding="utf-8"))["state"]
                shutil.copytree(args.rig_project / "assets", folder / "assets")
            else:
                manifest = {"schema": 1, "id": "scale"}
            (folder / "cryless.json").write_text(json.dumps(manifest), encoding="utf-8")
            check(args.binary, args.backend, count, folder, args.shared, args.shadows, rig_state)
