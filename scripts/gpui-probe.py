"""Measure isolated diagnostic builds or collect existing desktop launch logs."""
import argparse
import json
import math
from pathlib import Path
import statistics
import subprocess
import time

ROOT = Path(__file__).resolve().parents[1]
FIELDS = ('run_ms', 'kit_ms', 'window_ms', 'init_ms', 'frame_callback_ms')


def read_samples(folder):
    logs = []
    for name in ('stages.tsv', 'init.tsv', 'frames.tsv'):
        path = folder / name
        logs.append(path.read_text().splitlines() if path.exists() else [])
    if len(set(map(len, logs))) != 1:
        raise ValueError('Incomplete launch data, log lengths differ')
    rows = []
    for n, (stages, init, frame) in enumerate(zip(*logs), 1):
        run_us, kit_us, window_us = stages.split()
        init_us, init_focus = init.split()
        frame_us, frame_focus = frame.split()
        if init_focus != 'true' or frame_focus != 'true':
            raise ValueError(f'Launch {n} missing window focus')
        times = list(map(int, (run_us, kit_us, window_us, init_us, frame_us)))
        if times[0] < 0 or times != sorted(times):
            raise ValueError(f'Launch {n} has inconsistent timestamps')
        rows.append(dict(run=n, **dict(zip(FIELDS, (v / 1000 for v in times))), focus=True))
    return rows


def launch(bundle, count):
    folder = bundle.parent
    exe = bundle / 'Contents' / 'MacOS' / bundle.stem
    previous = len(read_samples(folder))
    rows = []
    for i in range(1, count + 1):
        start = time.monotonic_ns()
        subprocess.run([exe, '--probe-quit'], check=True, timeout=15)
        duration = (time.monotonic_ns() - start) / 1e6
        samples = read_samples(folder)
        if len(samples) != previous + i:
            raise ValueError('Expected exactly one fresh sample per process')
        rows.append(dict(samples[-1], run=i, process_ms=duration))
        print(rows[-1], flush=True)
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('bundle', type=Path)
    parser.add_argument('count', nargs='?', type=int, default=30)
    parser.add_argument('--collect-only', action='store_true',
                        help='Require exactly count existing samples, without launching')
    args = parser.parse_args()
    bundle = args.bundle.resolve()
    folder = bundle.parent
    if (folder.parent != ROOT / 'target' or not folder.name.startswith('test-gpui-')
            or not bundle.name.endswith('Check.app') or not bundle.is_dir()):
        parser.error('Pass the isolated .app from scripts/package-gpui.sh --diagnostics')
    if args.count < 1:
        parser.error('Count must be positive')
    rows = read_samples(folder) if args.collect_only else launch(bundle, args.count)
    if len(rows) != args.count:
        parser.error(f'Expected {args.count} samples, found {len(rows)}')
    output = folder / ('desktop.json' if args.collect_only else 'launch.json')
    output.write_text(json.dumps(rows, indent=2) + '\n')
    print(output)
    for key in FIELDS + (() if args.collect_only else ('process_ms',)):
        times = sorted(row[key] for row in rows)
        print(f'{key} median {statistics.median(times):.2f} p95 {times[math.ceil(0.95 * len(times)) - 1]:.2f}')


if __name__ == '__main__':
    main()
