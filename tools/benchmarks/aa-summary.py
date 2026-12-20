"""Summarize paired repeated-reference capture runs; inputs remain available for inspection."""
import json
import math
import statistics
import sys
from pathlib import Path

if len(sys.argv) > 2:
    raise SystemExit('usage: python tools/benchmarks/aa-summary.py [input-directory]')
root = Path(sys.argv[1] if len(sys.argv) == 2 else 'target/evidence/t5-nightly-aa')
summary = []
for backend in ('vulkan', 'dx12'):
    for load, triangles in (('shared32', 512), ('shared-max', 32768)):
        pairs = []
        for number in range(1, 6):
            medians = {}
            for label in ('a', 'b'):
                path = root / f'{backend}-{load}-{number}-{label}.json'
                data = json.loads(path.read_text(encoding='utf-8-sig'))
                if (data['mode'] != 'capture' or data['transport'] != 'direct'
                        or data['kind'] != 'shared' or data['objects'] != 32
                        or data['faces'] != triangles // 32
                        or data['volume']['backend'].lower() != backend
                        or data['volume']['display'] != 'windows'
                        or data['volume']['deviceType'] != 'IntegratedGpu'
                        or data['volume']['mesh']['triangles'] != triangles or len(data['series']) != 5
                        or [x['cycle'] for x in data['series']] != list(range(1, 6))
                        or any(not math.isfinite(x['run.capture']['ms']) or x['run.capture']['ms'] <= 0
                               for x in data['series'])):
                    raise ValueError(f'unexpected benchmark data: {path}')
                medians[label] = statistics.median(x['run.capture']['ms'] for x in data['series'])
            pairs.append({**medians, 'difference_percent': 100 * (medians['b'] / medians['a'] - 1)})
        summary.append({'backend': backend, 'triangles': triangles, 'pairs': pairs,
                        'median_absolute_difference_percent': statistics.median(abs(x['difference_percent']) for x in pairs),
                        'max_absolute_difference_percent': max(abs(x['difference_percent']) for x in pairs)})
(root / 'summary.json').write_text(json.dumps(summary, indent=2), encoding='utf-8')
for row in summary:
    print(row['backend'], row['triangles'], 'diferenças %:',
          ', '.join(f"{x['difference_percent']:+.1f}" for x in row['pairs']))
