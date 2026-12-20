"""Measure paired wall time for CPU and GPU profiling on a release binary."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import statistics
import subprocess
import time

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    binary = args.binary.resolve()
    results = []
    for repeat in range(5):
        for backend in (("vulkan","dx12") if repeat%2==0 else ("dx12","vulkan")):
            for mode in (("off","cpu","gpu") if repeat%2==0 else ("gpu","cpu","off")):
                env = os.environ.copy()
                for key in ("CRYLESS_STAGE_PROFILE","CRYLESS_GPU_TIMESTAMPS",
                            "CRYLESS_DIAGNOSTIC_PAUSE","CRYLESS_CAPTURE_MODE"):
                    env.pop(key,None)
                if mode != "off":
                    env["CRYLESS_STAGE_PROFILE"] = "1"
                if mode == "gpu":
                    env["CRYLESS_GPU_TIMESTAMPS"] = "1"
                start = time.perf_counter()
                subprocess.run([str(binary),"scene","--backend",backend,"--frames","90"],
                               env=env,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,
                               check=True,timeout=30)
                results.append(dict(backend=backend,mode=mode,repeat=repeat,
                                    seconds=time.perf_counter()-start))
    pairs = []
    for backend in ("vulkan","dx12"):
        for repeat in range(5):
            r = {x["mode"]:x["seconds"] for x in results if x["backend"]==backend and x["repeat"]==repeat}
            pairs.append(dict(backend=backend,repeat=repeat,cpu_vs_off_pct=(r["cpu"]/r["off"]-1)*100,
                              gpu_vs_cpu_pct=(r["gpu"]/r["cpu"]-1)*100,gpu_vs_off_pct=(r["gpu"]/r["off"]-1)*100))
    report = dict(schema=1,binary_sha256=hashlib.sha256(binary.read_bytes()).hexdigest(),
                  frames=90,results=results,paired=pairs)
    args.output.write_text(json.dumps(report,indent=2)+"\n",encoding="utf-8")
    for backend in ("vulkan","dx12"):
        print(backend,{key:round(statistics.median(x[key] for x in pairs if x["backend"]==backend),2)
                       for key in ("cpu_vs_off_pct","gpu_vs_cpu_pct","gpu_vs_off_pct")})

if __name__ == "__main__":
    main()
