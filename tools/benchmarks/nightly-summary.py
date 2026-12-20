import json
import math
import statistics
from pathlib import Path

root = Path("target/evidence/t5-nightly")
rows = []
expected = [(backend, rep, load) for backend in ("vulkan", "dx12")
            for rep in (1, 2) for load in ("shared32", "shared-max")]
for backend, rep, load in expected:
    path = root / f"{backend}-{rep}-{load}.json"
    data = json.loads(path.read_text(encoding="utf-8-sig"))
    series = data["series"]
    triangles = 512 if load == "shared32" else 32768
    if (data["mode"] != "capture" or data["transport"] != "direct"
            or data["volume"]["backend"].lower() != backend
            or data["volume"]["mesh"]["triangles"] != triangles
            or len(series) != 10):
        raise ValueError(f"unexpected benchmark data: {path}")
    def stats(values):
        values = sorted(values)
        return {"n": len(values), "median": statistics.median(values),
                "p95": values[math.ceil(.95 * len(values)) - 1],
                "min": values[0], "max": values[-1],
                "stdev": statistics.stdev(values) if len(values) > 1 else 0}
    rows.append({"file": path.name, "volume": data["volume"],
                 "cycle_ms": stats([s["ms"] for s in series]),
                 "start_ms": stats([s["run.start"]["ms"] for s in series]),
                 "capture_ms": stats([s["run.capture"]["ms"] for s in series]),
                 "stop_ms": stats([s["run.stop"]["ms"] for s in series])})
(root / "summary.json").write_text(json.dumps(rows, indent=2), encoding="utf-8")
for row in rows:
    print(row["file"], "cycle", round(row["cycle_ms"]["median"], 1), "capture", round(row["capture_ms"]["median"], 1), "p95", round(row["capture_ms"]["p95"], 1))
