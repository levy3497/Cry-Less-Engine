"""Summarize paired reference cadence runs; P95 applies to window averages."""
import json
import hashlib
import math
from pathlib import Path
import statistics

root = Path('target/evidence/t5-frame-reference-aa')
rows = []
binary_hash = hashlib.sha256(Path('target/release/cryless.exe').read_bytes()).hexdigest()
adapter = None
for backend in ('vulkan', 'dx12'):
    for load, triangles in (('shared32', 512), ('shared-max', 32768)):
        pairs = []
        for pair in range(1, 6):
            measurements = {}
            for label in ('a', 'b'):
                path = root / f'{backend}-{load}-{pair}-{label}.json'
                data = json.loads(path.read_text(encoding='utf-8-sig'))
                if (data['binary_sha256'] != binary_hash or data['backend'].lower() != backend
                        or data['load'] != load or data['triangles'] != triangles
                        or data['display'] != 'windows' or data['deviceType'] != 'IntegratedGpu'
                        or data['mode'] != 'cadence' or data['captures'] != []
                        or (data['width'], data['height']) != (768, 512)
                        or data['stage_profile'] is not None or data['capture_mode_requested'] is not None
                        or data['warmup_frame'] < 120 or data['warmup_ms'] < 3000 or len(data['samples']) != 11):
                    raise ValueError(f'unexpected benchmark data: {path}')
                if adapter is None:
                    adapter = data['adapter']
                if not adapter or data['adapter'] != adapter:
                    raise ValueError(f'adapter changed: {path}')
                windows = []
                for left, right in zip(data['samples'], data['samples'][1:]):
                    if (type(left['frame']) is not int or type(right['frame']) is not int
                            or any(not math.isfinite(sample[key]) for sample in (left, right) for key in ('begin', 'end'))
                            or left['end'] < left['begin'] or right['end'] < right['begin']
                            or left['end'] > right['begin']):
                        raise ValueError(f'invalid sample: {path}')
                    frames = right['frame'] - left['frame']
                    elapsed = (right['begin'] + right['end'] - left['begin'] - left['end']) / 2
                    if frames <= 0 or elapsed <= 0:
                        raise ValueError(f'non-progressing window: {path}')
                    windows.append(elapsed / frames)
                windows.sort()
                measurements[label] = {'median': statistics.median(windows),
                                       'p95': windows[math.ceil(.95 * len(windows)) - 1],
                                       'stdev': statistics.stdev(windows),
                                       'start_ms': data['start_ms'], 'stop_ms': data['stop_ms']}
            pairs.append({'measurements': measurements,
                          **{metric: 100 * (measurements['b'][metric] / measurements['a'][metric] - 1)
                             for metric in ('median', 'p95')}})
        rows.append({'backend': backend, 'load': load, 'triangles': triangles, 'pairs_percent': pairs,
                     'max_abs_percent': {metric: max(abs(p[metric]) for p in pairs)
                                         for metric in ('median', 'p95')}})
result = {'binary_sha256': binary_hash, 'windows_per_run': 10, 'pairs_per_condition': 5, 'conditions': rows}
(root / 'summary.json').write_text(json.dumps(result, indent=2) + '\n', encoding='utf-8')
for row in rows:
    print(row['backend'], row['load'], row['max_abs_percent'])
