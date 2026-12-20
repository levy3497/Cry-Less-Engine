"""Collect local Cry Less frame and capture measurements as JSON."""

import argparse
import hashlib
import json
import math
import os
from pathlib import Path
from statistics import median
import subprocess
import sys
import tempfile
import time


SCHEMA = 1
SCENARIOS = ("orbit", "pair", "pyramids", "game")
REPOSITORY = Path(__file__).resolve().parents[2]
FRAME_STAGES = ("acquire", "prepare", "submit", "present")
CAPTURE_STAGES = ("readback_wait", "convert", "publish")
GRAPHICS = {"windows", "wayland", "x11"}
DEVICES = {"Cpu", "IntegratedGpu", "DiscreteGpu", "VirtualGpu", "Other"}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def duration(value):
    require(type(value) in (int, float) and math.isfinite(value) and value >= 0,
            "invalid timing value")
    return value


def frame_records(stderr, kind):
    rows = {}
    for line in stderr.splitlines():
        try:
            row = json.loads(line)
        except (UnicodeError, ValueError):
            continue
        if isinstance(row, dict) and row.get("kind") == kind:
            frame = row.get("frame")
            require(type(frame) is int and frame > 0 and frame not in rows,
                    "invalid or repeated frame in timing stream")
            rows[frame] = row
    return rows


def parse_run(stdout, stderr, elapsed_ms, config, image):
    reply = json.loads(stdout)
    require(reply.get("ok") is True and reply.get("schema") == SCHEMA,
            "engine did not return a successful report")
    data = reply["data"]
    require(data["frame"] == config["frames"] and data["backend"].lower() == config["backend"],
            "engine frames or backend differed from the request")
    width, height = data["width"], data["height"]
    require(type(width) is int and type(height) is int and 1 <= width <= 4096
            and 1 <= height <= 4096 and width * height <= 2_073_600,
            "invalid effective image size")
    display = data.get("display")
    device = data.get("device_type")
    effective = {"width": width, "height": height,
                 "display": display if display in GRAPHICS else "other",
                 "device_type": device if device in DEVICES else "Other"}
    cpu = frame_records(stderr, "cpu_stages")
    gpu = frame_records(stderr, "gpu_timestamps")
    frames = range(1, config["frames"] + 1)
    require(set(cpu) == set(frames), "CPU timing stream did not cover every frame")
    enabled = {row.get("timestamp_enabled") for row in cpu.values()}
    require(len(enabled) == 1 and enabled <= {True, False}, "GPU timing state changed during the run")
    gpu_enabled = True in enabled
    require(not gpu_enabled or config["gpu_timestamps"], "unexpected GPU timing samples")
    require(not gpu or (gpu_enabled and set(gpu) <= set(frames)), "unexpected frames in GPU timing stream")
    gpu_status = "off"
    if config["gpu_timestamps"]:
        gpu_status = "unavailable"
        if gpu_enabled:
            gpu_status = "complete" if set(gpu) == set(frames) else "partial"

    if config["capture"]:
        header = f"P6\n{width} {height}\n255\n".encode()
        require(image.is_file(), "capture file missing")
        with image.open("rb") as stream:
            require(stream.read(len(header)) == header and image.stat().st_size == len(header) + width * height * 3,
                    "capture dimensions or byte count did not match the report")

    samples = []
    for frame in frames:
        captured = config["capture"] and frame == config["frames"]
        row = cpu[frame]
        stages = dict(row["stages_ns"])
        expected_mode = "second" if captured else None
        require(row.get("capture_mode") == expected_mode and row.get("dropped_before") == 0,
                "unexpected capture mode or missing CPU timing samples")
        stage_names = FRAME_STAGES + CAPTURE_STAGES if captured else FRAME_STAGES
        sample = {"cpu_ns": {key: duration(stages[key]) for key in stage_names}}
        if frame in gpu:
            observed = gpu[frame]
            passes = observed["pass_ns"]
            require(len(passes) == (2 if captured else 1), "unexpected GPU pass count")
            sample["gpu_pass_ns"] = [duration(value) for value in passes]
            if captured and observed.get("copy_ns") is not None:
                sample["gpu_copy_ns"] = duration(observed["copy_ns"])
        samples.append(sample)
    return effective, {"elapsed_ms": elapsed_ms, "gpu_status": gpu_status, "frames": samples}


def summarize(samples):
    series = {}

    def add(metric, value):
        series.setdefault(metric, []).append(duration(value))

    for run in samples:
        add("process_ms", run["elapsed_ms"])
        for index, frame in enumerate(run["frames"]):
            cpu = frame["cpu_ns"]
            phase = "first" if index == 0 else "capture" if "publish" in cpu else "steady"
            for key in FRAME_STAGES + CAPTURE_STAGES:
                if key in cpu:
                    add(f"{phase}.cpu.{key}_ms", cpu[key] / 1_000_000)
            passes = frame.get("gpu_pass_ns", [])
            if passes:
                add(f"{phase}.gpu.draw_ms", passes[0] / 1_000_000)
            if len(passes) == 2:
                add("capture.gpu.draw_capture_ms", passes[1] / 1_000_000)
            if "gpu_copy_ns" in frame:
                add("capture.gpu.copy_ms", frame["gpu_copy_ns"] / 1_000_000)

    return {metric: {"n": len(values), "p50_ms": round(median(values), 6),
                     "p95_ms": round(sorted(values)[math.ceil(0.95 * len(values)) - 1], 6)}
            for metric, values in series.items()}


def collect(args):
    require(not args.output.exists(), "output file already exists")
    require(args.width * args.height <= 2_073_600, "requested area exceeds the engine limit")
    config = {"scenario": args.scenario, "backend": args.backend, "frames": args.frames,
              "width": args.width, "height": args.height, "capture": args.capture,
              "gpu_timestamps": args.gpu_timestamps, "warmup": args.warmup}
    binary = args.binary.resolve()
    with binary.open("rb") as stream:
        fingerprint = hashlib.file_digest(stream, "sha256").hexdigest()
    scene_input = None
    action = ["game", "play"] if args.scenario == "game" else ["scene"]
    if args.scenario in ("pair", "pyramids"):
        scene_input = (REPOSITORY / "examples" / "scenes" / f"{args.scenario}.json").read_bytes()
        config["input_sha256"] = hashlib.sha256(scene_input).hexdigest()
        action.append("--stdin")
    command = [str(binary), *action, "--backend", args.backend,
               "--frames", str(args.frames), "--width", str(args.width), "--height", str(args.height)]
    environment = os.environ.copy()
    for key in ("CRYLESS_GPU_TIMESTAMPS", "CRYLESS_CAPTURE_MODE", "CRYLESS_DIAGNOSTIC_PAUSE"):
        environment.pop(key, None)
    environment["CRYLESS_STAGE_PROFILE"] = "1"
    if args.gpu_timestamps:
        environment["CRYLESS_GPU_TIMESTAMPS"] = "1"

    runs = []
    effective = None
    with tempfile.TemporaryDirectory(prefix="cryless-analytics-") as folder:
        for index in range(args.warmup + args.runs):
            image = Path(folder) / f"frame-{index}.ppm"
            invocation = [*command, "--capture", str(image)] if args.capture else command
            start = time.perf_counter_ns()
            result = subprocess.run(invocation, input=scene_input, capture_output=True,
                                    env=environment, timeout=args.timeout)
            elapsed_ms = (time.perf_counter_ns() - start) / 1_000_000
            if result.returncode:
                raise ValueError(f"engine run {index + 1} exited with status {result.returncode}")
            observed, run = parse_run(result.stdout, result.stderr, elapsed_ms, config, image)
            if image.is_file():
                image.unlink()
            if index >= args.warmup:
                effective = observed if effective is None else effective
                require(observed == effective, "effective graphics settings changed between runs")
                runs.append(run)

    report = {"schema": SCHEMA, "binary_sha256": fingerprint, "configuration": config,
              "effective": effective, "runs": runs, "summary_ms": summarize(runs)}
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with args.output.open("x", encoding="utf-8") as stream:
        json.dump(report, stream, indent=2, allow_nan=False)
        stream.write("\n")
    print(f"Collected {len(runs)} measured runs")


def compare(args):
    base = json.loads(args.base.read_text(encoding="utf-8"))
    candidate = json.loads(args.candidate.read_text(encoding="utf-8"))
    require(base["schema"] == candidate["schema"] == SCHEMA, "unsupported report schema")
    for field in ("configuration", "effective"):
        require(base[field] == candidate[field], "incompatible collection settings")
    require(len(base["runs"]) == len(candidate["runs"]) > 0, "different measured run counts")
    before = summarize(base["runs"])
    after = summarize(candidate["runs"])
    changes = {}
    for metric in sorted(before.keys() | after.keys()):
        old, new = before.get(metric), after.get(metric)
        comparable = old is not None and new is not None and old["n"] == new["n"]
        if ".gpu." in metric:
            comparable = comparable and all(
                run["gpu_status"] == "complete" for report in (base, candidate) for run in report["runs"]
            )
        delta = None
        if comparable and old["p50_ms"] > 0:
            delta = round((new["p50_ms"] / old["p50_ms"] - 1) * 100, 2)
        changes[metric] = {"base": old, "candidate": new, "p50_change_percent": delta}
    print(json.dumps(changes, indent=2, allow_nan=False))


def integer_between(minimum, maximum):
    def validate(value):
        number = int(value)
        if not minimum <= number <= maximum:
            raise argparse.ArgumentTypeError(f"expected {minimum} to {maximum}")
        return number
    return validate


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="action", required=True)
    run = commands.add_parser("collect", help="run a graphical benchmark")
    run.add_argument("--binary", type=Path, required=True)
    run.add_argument("--backend", choices=("dx12", "vulkan"), required=True)
    run.add_argument("--scenario", choices=SCENARIOS, default="orbit")
    run.add_argument("--width", type=integer_between(1, 4096), default=768)
    run.add_argument("--height", type=integer_between(1, 4096), default=512)
    run.add_argument("--frames", type=integer_between(3, 600), default=60)
    run.add_argument("--runs", type=integer_between(1, 100), default=7)
    run.add_argument("--warmup", type=integer_between(0, 20), default=1)
    run.add_argument("--timeout", type=integer_between(1, 600), default=90)
    run.add_argument("--capture", action="store_true")
    run.add_argument("--gpu-timestamps", action="store_true")
    run.add_argument("--output", type=Path, required=True)
    diff = commands.add_parser("compare", help="compare compatible reports")
    diff.add_argument("base", type=Path)
    diff.add_argument("candidate", type=Path)
    args = parser.parse_args()
    try:
        (collect if args.action == "collect" else compare)(args)
    except (OSError, subprocess.TimeoutExpired):
        sys.exit("Analytics could not read, run, or write the requested files within the configured limits.")
    except (KeyError, AttributeError, TypeError, UnicodeError, json.JSONDecodeError):
        sys.exit("Analytics received an invalid engine or report document.")
    except ValueError as error:
        sys.exit(f"Analytics: {error}")


if __name__ == "__main__":
    main()
