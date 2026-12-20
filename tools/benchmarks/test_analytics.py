import argparse
from contextlib import redirect_stdout
from io import StringIO
import json
from pathlib import Path
import tempfile
import unittest

import analytics


class AnalyticsTests(unittest.TestCase):
    def setUp(self):
        self.folder = tempfile.TemporaryDirectory()
        self.addCleanup(self.folder.cleanup)
        self.image = Path(self.folder.name) / "capture.ppm"
        self.image.write_bytes(b"P6\n2 1\n255\n" + bytes(6))
        self.config = {"backend": "vulkan", "frames": 3, "capture": True, "gpu_timestamps": True}
        self.reply = json.dumps({"schema": 1, "ok": True, "data": {
            "frame": 3, "backend": "Vulkan", "width": 2, "height": 1,
            "display": "wayland", "device_type": "Cpu", "adapter": "private-marker",
        }})
        self.rows = []
        for frame in (1, 2, 3):
            captured = frame == 3
            stages = analytics.FRAME_STAGES + analytics.CAPTURE_STAGES if captured else analytics.FRAME_STAGES
            self.rows.append({"kind": "cpu_stages", "frame": frame, "timestamp_enabled": True,
                              "capture_mode": "second" if captured else None, "dropped_before": 0,
                              "stages_ns": [[stage, frame * 1_000_000] for stage in stages]})
            self.rows.append({"kind": "gpu_timestamps", "frame": frame,
                              "pass_ns": [2_000_000, 3_000_000] if captured else [2_000_000],
                              "copy_ns": 4_000_000 if captured else None})

    def parse(self):
        stderr = "\n".join(map(json.dumps, self.rows)) + "\nprivate-marker"
        return analytics.parse_run(self.reply, stderr, 20, self.config, self.image)

    def test_sanitized_samples_distinguish_first_steady_and_capture_frames(self):
        effective, run = self.parse()
        summary = analytics.summarize([run])
        self.assertNotIn("private-marker", json.dumps([effective, run]))
        self.assertEqual(run["gpu_status"], "complete")
        self.assertEqual(summary["first.cpu.present_ms"]["p50_ms"], 1)
        self.assertEqual(summary["steady.cpu.present_ms"]["p50_ms"], 2)
        self.assertEqual(summary["capture.cpu.publish_ms"]["p50_ms"], 3)
        self.assertEqual(summary["capture.gpu.copy_ms"]["p50_ms"], 4)

    def test_missing_gpu_frame_does_not_become_zero_or_a_comparison(self):
        self.rows.pop()
        effective, run = self.parse()
        self.assertEqual(run["gpu_status"], "partial")
        report = {"schema": 1, "configuration": self.config, "effective": effective, "runs": [run]}
        path = self.image.with_suffix(".json")
        path.write_text(json.dumps(report), encoding="utf-8")
        output = StringIO()
        with redirect_stdout(output):
            analytics.compare(argparse.Namespace(base=path, candidate=path))
        metrics = json.loads(output.getvalue())
        self.assertIsNone(metrics["steady.gpu.draw_ms"]["p50_change_percent"])
        self.assertEqual(metrics["steady.cpu.present_ms"]["p50_change_percent"], 0)

    def test_invalid_capture_length_fails(self):
        self.image.write_bytes(b"P6\n2 1\n255\n")
        with self.assertRaisesRegex(ValueError, "capture dimensions or byte count"):
            self.parse()

    def test_missing_cpu_frame_fails(self):
        self.rows.pop(0)
        with self.assertRaisesRegex(ValueError, "CPU timing stream"):
            self.parse()


if __name__ == "__main__":
    unittest.main()
