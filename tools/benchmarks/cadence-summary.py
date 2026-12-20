"""Summarize window-average cadence, not individual frame durations."""
import json
import math
import statistics
from pathlib import Path

root = Path('target/evidence/t5-nightly-cadence')
rows = []
for backend in ('vulkan', 'dx12'):
    for load, triangles in (('shared32', 512), ('shared-max', 32768)):
        path = root / f'{backend}-{load}.json'
        data = json.loads(path.read_text(encoding='utf-8-sig'))
        if data['backend'].lower() != backend or data['triangles'] != triangles or len(data['samples']) != 21:
            raise ValueError(f'unexpected cadence data: {path}')
        samples = data['samples']
        windows = []
        for a, b in zip(samples, samples[1:]):
            elapsed = (b['begin'] + b['end'] - a['begin'] - a['end']) / 2
            frames = b['frame'] - a['frame']
            if elapsed <= 0 or frames <= 0:
                raise ValueError(f'non-progressing window: {path}')
            windows.append(elapsed / frames)
        ordered = sorted(windows)
        rows.append({'backend': backend, 'triangles': triangles, 'windows': windows,
                     'median_ms_per_frame': statistics.median(windows),
                     'p95_window_average_ms_per_frame': ordered[math.ceil(.95 * len(ordered)) - 1],
                     'stdev_window_average_ms_per_frame': statistics.stdev(windows),
                     'query_latency_ms': [s['end'] - s['begin'] for s in samples]})
(root / 'summary.json').write_text(json.dumps(rows, indent=2), encoding='utf-8')
for row in rows:
    print(row['backend'], row['triangles'], 'mediana', round(row['median_ms_per_frame'], 2),
          'p95 janela', round(row['p95_window_average_ms_per_frame'], 2))
