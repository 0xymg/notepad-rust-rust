"""Measure startup overlap, repeated input and RSS in one disposable check build."""
import argparse
import json
import math
from pathlib import Path
import runpy
import statistics
import tempfile

startup = runpy.run_path(str(Path(__file__).with_name('benchmark-startup.py')))


def summarize(data):
    rss = data['rss_bytes']
    if (len(rss) != 5 or any(type(n) is not int or n <= 0 for n in rss)
            or data['tabs_before_file'] != 20 or data['file_ready_us'] <= 0):
        raise ValueError('Missing memory or document measurements')
    result = {'rss_mib': dict(zip(('empty', 'typed', 'tabs20', 'with_file', 'scrolled'),
                                  [round(n / 2**20, 2) for n in rss])),
              'file_ready_ms': data['file_ready_us'] / 1000}
    for series, (kind, columns) in enumerate([('typing', 2), ('scroll', 3)]):
        events = data[kind]
        if len(events) != 120 or any(
                len(row) != columns or not all(math.isfinite(v) for v in row)
                or not 0 <= row[0] <= row[1] or row[1] == 0 for row in events):
            raise ValueError(f'Incomplete or inconsistent {kind} timings')
        metrics = {}
        for i, label in enumerate(('dispatch', 'callback')):
            times = sorted(row[i] / 1000 for row in events)
            metrics[label + '_ms'] = dict(median=statistics.median(times),
                                          p95=times[math.ceil(.95 * len(times)) - 1])
        # A few microseconds of jitter around 8.33 ms can cross a strict
        # threshold. Report longer intervals and the worst sample separately.
        metrics['callbacks_over_120hz_budget'] = sum(t > 1000 / 120 for t in times)
        metrics['callbacks_over_12_5_ms'] = sum(t > 12.5 for t in times)
        metrics['max_callback_ms'] = times[-1]
        if 'work' in data:
            # Unlike the times these hardly depend on what else the computer does.
            before, after = data['work'][2 * series:2 * series + 2]
            metrics['million_instructions_per_event'] = (after[0] - before[0]) / 1e6 / len(events)
            metrics['redraws'] = after[1] - before[1]
        if kind == 'scroll':
            moved = [row[2] for row in events]
            if sum(moved) <= 0 or any(d < 0 for d in moved):
                raise ValueError('Scroll did not advance through the large file')
            metrics.update(distance_px=sum(moved), stationary_steps=moved.count(0))
        result[kind] = metrics
    return result


def save(path, data):
    tmp = path.with_suffix('.tmp')
    tmp.write_text(json.dumps(data, indent=2, allow_nan=False) + '\n')
    tmp.replace(path)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('bundle', type=Path)
    parser.add_argument('--pairs', type=int, default=4, help='Measured pairs per width')
    parser.add_argument('--workload-only', action='store_true')
    args = parser.parse_args()
    if args.pairs < 1:
        parser.error('At least one pair is required')
    bundle = args.bundle.resolve()
    identity = startup['check_bundle'](bundle)
    dest = Path(tempfile.mkdtemp(prefix='p1-results-', dir=startup['target_dir']()))
    print('Saving measurements in', dest, flush=True)
    run = startup['run']
    if not args.workload_only:
        # Keep the first process outside the warm launch comparison.
        warmup = run(bundle, 1000, dest / 'failed-warmup')
        if 'stages_ms' not in warmup:
            parser.error('Rebuild with P1 diagnostics')
        save(dest / 'warmup.json', warmup)
        rows = []
        for width, variant, n in startup['launch_order'](args.pairs):
            row = run(bundle, width, dest / f'failed-{width}-{variant}-{n}',
                      prefetch=variant == 'candidate')
            row.update(bundle=identity, width=width, variant=variant, run=n)
            rows.append(row)
            save(dest / 'startup.json', rows)
            print(width, n, variant, row['frame_callback_ms'], 'ms to callback',
                  'active' if row['os_active'] else 'inactive', flush=True)
        for variant in ('baseline', 'candidate'):
            group = [r for r in rows if r['variant'] == variant and r['os_active']]
            if group:
                print(variant, 'median stage times (ms)',
                      {k: round(statistics.median(r['stages_ms'][k] for r in group), 3)
                       for k in group[0]['stages_ms']})
        paired = startup['paired_results'](rows)
        for field in ('frame_callback_ms', 'start_to_edit_callback_ms'):
            if field in paired:
                delta, wins, count = paired[field]
                print(field, 'prefetch change', round(delta, 3), 'ms, faster in', wins, 'of', count)
        if not paired:
            raise RuntimeError('No matched foreground launches')
    for width in (1000, 440):
        print('Checking typing, tabs and scrolling at', width, 'pt', flush=True)
        data = run(bundle, width, dest / f'failed-workload-{width}', workload=True)
        save(dest / f'events-{width}.json', data)
        summary = summarize(data)
        save(dest / f'summary-{width}.json', summary)
        print(width, json.dumps(summary, indent=2), flush=True)
    print('PASS P1 measurements', dest)


if __name__ == '__main__':
    main()
