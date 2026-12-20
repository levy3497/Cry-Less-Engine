"""Collect and verify opt-in GPU profiles. Python 3, run from repository root."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import queue
import subprocess
import threading
import time

def require(condition, message):
    if not condition:
        raise ValueError(message)

def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def write_json(path, value):
    path.write_text(json.dumps(value, indent=2) + "\n", encoding="utf-8")

def verify(path, expected_runs, pause, capture_mode):
    rows = [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines()]
    kinds = {"cpu_stages", "gpu_timestamps", "gpu_timestamps_discard", "gpu_timestamps_end"}
    require(all(r.get("kind") in kinds for r in rows), "unexpected log record")
    require({r["run"] for r in rows} == set(range(1, len(expected_runs)+1)), "run IDs")
    report = []
    for run, expected in enumerate(expected_runs, 1):
        group = [r for r in rows if r["run"] == run]
        cpu = [r for r in group if r["kind"] == "cpu_stages"]
        gpu = [r for r in group if r["kind"] == "gpu_timestamps"]
        end = [r for r in group if r["kind"] == "gpu_timestamps_end"]
        require(len(end) == 1, f"run {run}: missing or duplicate end")
        require(not any(r["kind"] == "gpu_timestamps_discard" for r in group), f"run {run}: discarded samples")
        require(end[0]["dropped_before"] == end[0]["pending_cancelled"] == 0, f"run {run}: end losses")
        frames = list(range(1, expected["last_frame"]+1))
        require(sorted(r["frame"] for r in cpu) == frames, f"run {run}: CPU frame gaps")
        require(sorted(r["frame"] for r in gpu) == frames, f"run {run}: GPU frame gaps")
        cpu = {r["frame"]:r for r in cpu}
        gpu = {r["frame"]:r for r in gpu}
        previous = None
        for frame in frames:
            c, g = cpu[frame], gpu[frame]
            require(c["timestamp_supported"] and c["timestamp_enabled"], f"run {run}: GPU unavailable")
            require(c["dropped_before"] == g["dropped_before"] == 0, f"run {run}: dropped frame {frame}")
            passes = c["passes"]
            require(passes in (1, 2) and len(g["pass_ns"]) == passes, f"run {run}: pass count {frame}")
            effective = "direct" if capture_mode == "direct" and c["surface_copy_src"] else "second"
            require((c["capture_mode"] is None and passes == 1) or
                    (c["capture_mode"] == effective and passes == (1 if effective == "direct" else 2)),
                    f"run {run}: capture mode/pass mismatch {frame}")
            copy_timed = c["capture_mode"] is not None and g["copy_timing_enabled"]
            require((isinstance(g["copy_ns"], int) and g["copy_ns"] > 0) if copy_timed
                    else g["copy_ns"] is None, f"run {run}: copy duration {frame}")
            require(all(isinstance(n, int) and n > 0 for n in g["pass_ns"]), f"run {run}: invalid duration")
            ticks, period = g["ticks"], g["period_ns"]
            require(len(ticks) == passes*2 + (2 if copy_timed else 0) and period > 0, f"run {run}: tick count")
            require(all(a < b for a,b in zip(ticks,ticks[1:])), f"run {run}: tick order")
            if previous is not None:
                require(previous < ticks[0], f"run {run}: cross-frame tick order")
            previous = ticks[-1]
            for i, ns in enumerate(g["pass_ns"]):
                require(abs((ticks[2*i+1]-ticks[2*i])*period-ns) <= 1, f"run {run}: conversion")
            if copy_timed:
                require(abs((ticks[-1]-ticks[-2])*period-g["copy_ns"]) <= 1, f"run {run}: copy conversion")
        if "capture_frame" in expected:
            require(cpu[expected["capture_frame"]]["capture_mode"] is not None, f"run {run}: missing capture")
        if pause:
            require(len(frames) >= 13, "pause requires 13 frames")
            submit = dict(cpu[10]["stages_ns"])["submit"]
            require(submit >= 100_000_000, f"run {run}: CPU pause missing")
            delta = lambda a,b: (gpu[b]["ticks"][0]-gpu[a]["ticks"][0])*gpu[b]["period_ns"]
            require(delta(9,10) > 80_000_000, f"run {run}: delayed GPU pause at frame 10")
            require(delta(12,13) < 70_000_000, f"run {run}: late pause at frame 13")
        report.append({"run":run, "frames":len(frames), **expected})
    return report

def collect_session(binary, backend, folder, env):
    project = folder / "project"
    project.mkdir()
    (project/"cryless.json").write_text('{"schema":1,"id":"demo"}', encoding="utf-8")
    state = json.loads(Path("examples/scenes/pair.json").read_text(encoding="utf-8"))["state"]
    expected = []
    with (folder/"session.err").open("w", encoding="utf-8") as err, (folder/"session.out").open("w", encoding="utf-8") as out:
        p = subprocess.Popen([str(binary),"session","--project",str(project),"--captures",str(folder/"shots"),"--backend",backend],
            stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=err,text=True,encoding="utf-8",env=env)
        messages = queue.Queue()
        def reader():
            for line in p.stdout:
                messages.put(line)
            messages.put(None)
        threading.Thread(target=reader, daemon=True).start()
        serial = 0
        def call(op, **fields):
            nonlocal serial
            serial += 1
            rid = f"q{serial}"
            p.stdin.write(json.dumps(dict(schema=1,request_id=rid,op=op,**fields))+"\n")
            p.stdin.flush()
            while True:
                line = messages.get(timeout=20)
                require(line is not None, "session EOF")
                out.write(line); out.flush()
                reply = json.loads(line)
                if reply.get("request_id") == rid:
                    require(reply.get("ok"), f"{op}: {reply}")
                    return reply["data"]
        try:
            call("project.open")
            call("scene.create",project_id="demo",state=state)
            ids = set()
            for _ in range(2):
                start = call("run.start",project_id="demo",scene_id=state["id"])
                require(start["backend"].lower() == backend, "session backend mismatch")
                rid = start["run_id"]
                require(rid not in ids, "duplicate session run ID")
                ids.add(rid)
                time.sleep(.35)
                capture = call("run.capture",run_id=rid)
                stop = call("run.stop",run_id=rid)
                require(capture["run_id"] == stop["run_id"] == rid, "session run ID mismatch")
                require(stop["status"] == "stopped", "stop failed")
                shot = folder/"shots"/capture["path"]
                verify_ppm(shot)
                expected.append({"run_id":rid,"last_frame":stop["frame"],"capture_frame":capture["frame"]})
            p.stdin.close()
            require(p.wait(timeout=15) == 0, "session exit")
        finally:
            if p.poll() is None:
                p.kill(); p.wait()
    return expected

def verify_ppm(path):
    data = path.read_bytes()
    header = b"P6\n768 512\n255\n"
    require(data.startswith(header) and len(data)==len(header)+768*512*3, f"invalid PPM {path}")

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--backend", choices=("vulkan","dx12"), required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--pause-check", action="store_true")
    parser.add_argument("--capture-mode", choices=("second","direct"), default="second")
    args = parser.parse_args()
    binary, folder = args.binary.resolve(), args.output.resolve()
    folder.mkdir(parents=True, exist_ok=False)
    env = os.environ.copy()
    env.update(CRYLESS_STAGE_PROFILE="1", CRYLESS_GPU_TIMESTAMPS="1")
    env.pop("CRYLESS_CAPTURE_MODE",None)
    if args.capture_mode == "direct":
        env["CRYLESS_CAPTURE_MODE"] = "direct"
    env.pop("CRYLESS_DIAGNOSTIC_PAUSE",None)
    if args.pause_check:
        env["CRYLESS_DIAGNOSTIC_PAUSE"]="1"
    paths = [Path("Cargo.lock"),Path("Cargo.toml"),Path("src/render/mod.rs"),
             Path("src/render/gpu_timing.rs"),Path("src/scene/mod.rs"),
             Path("src/session/live.rs"),Path("src/session/mod.rs"),Path(__file__)]
    provenance = {"schema":1,"backend":args.backend,"pause_check":args.pause_check,"capture_mode":args.capture_mode,
        "binary_sha256":digest(binary),"sources_sha256":{str(p):digest(p) for p in paths},
        "revision":subprocess.check_output(["git","rev-parse","HEAD"],text=True).strip(),
        "working_tree_status":subprocess.check_output(["git","status","--porcelain"],text=True).splitlines()}
    write_json(folder/"provenance.json",provenance)
    with (folder/"scene.out").open("w",encoding="utf-8") as out, (folder/"scene.err").open("w",encoding="utf-8") as err:
        subprocess.run([str(binary),"scene","--backend",args.backend,"--frames","30","--capture",str(folder/"scene.ppm")],
                       stdout=out,stderr=err,env=env,timeout=30,check=True)
    verify_ppm(folder/"scene.ppm")
    result = json.loads((folder/"scene.out").read_text(encoding="utf-8"))
    require(result["ok"] and result["data"]["backend"].lower() == args.backend, "scene backend mismatch")
    scene = verify(folder/"scene.err",[{"last_frame":30,"capture_frame":30}],args.pause_check,args.capture_mode)
    # Pause is a diagnostic for the finite scene, not the session lifecycle.
    env.pop("CRYLESS_DIAGNOSTIC_PAUSE",None)
    expected = collect_session(binary,args.backend,folder,env)
    session = verify(folder/"session.err",expected,False,args.capture_mode)
    write_json(folder/"report.json",{"schema":1,"scene":scene,"session":session})
    print(folder/"report.json")

if __name__ == "__main__":
    main()
