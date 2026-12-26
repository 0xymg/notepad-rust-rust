#!/usr/bin/env python3
"""Compare two diagnostic bundles on the same desktop with disposable profiles."""
import argparse
import contextlib
import json
import math
import os
from pathlib import Path
import plistlib
import runpy
import statistics
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
REGISTER = ('/System/Library/Frameworks/CoreServices.framework/Frameworks/'
            'LaunchServices.framework/Support/lsregister')
read_samples = runpy.run_path(str(ROOT / 'scripts/gpui-probe.py'))['read_samples']


def target_dir():
    directory = ROOT / 'target'
    directory.mkdir(exist_ok=True)
    return directory


@contextlib.contextmanager
def app_folder():
    """A folder for the copies of one run.

    macOS keeps deleted applications in its list, and two thousand of them
    doubled the launch time.
    """
    with tempfile.TemporaryDirectory(prefix='test-gpui-', dir=target_dir()) as folder:
        try:
            yield folder
        finally:
            subprocess.run([REGISTER, '-u', *Path(folder).glob('*.app')], capture_output=True)


def check_bundle(path):
    info = plistlib.loads((path / 'Contents/Info.plist').read_bytes())
    if (path.name != 'NotepadRRCheck.app' or
            not info['CFBundleIdentifier'].startswith('me.ymg.notepadrr.check.') or
            info['CFBundleExecutable'] != 'NotepadRRCheck'):
        raise ValueError(f'Expected a diagnostic bundle at {path}')
    subprocess.run(['codesign', '--verify', '--deep', '--strict', path], check=True)
    return info['CFBundleIdentifier']


def sample(folder):
    launch, = read_samples(folder)
    raw = (folder / 'first-input.tsv').read_text().split()
    if len(raw) != 4 or raw[3] not in ('true', 'false'):
        raise ValueError('Missing first-input or OS activation data')
    ready, dispatch, frame = map(int, raw[:3])
    if ready < launch['frame_callback_ms'] * 1000 - 0.5 or not 0 <= dispatch <= frame:
        raise ValueError('Invalid first-input timestamps')
    row = dict(launch, key_start_ms=ready/1000, dispatch_ms=dispatch/1000,
               key_frame_ms=frame/1000, os_active=raw[3] == 'true')
    counters = folder / 'ui-work.tsv'
    if counters.exists():
        fields = counters.read_text().split()
        natural = fields[6:7] == ['natural']
        if len(fields) != 6 and not (natural and len(fields) in (7, 8)):
            raise ValueError('Unexpected UI work data')
        before, sync, total, installs, menu, key_menu = map(int, fields[:6])
        if len(fields) == 8:
            row['focus_wait_frames'] = int(fields[-1])
            if not 0 <= row['focus_wait_frames'] <= 30:
                raise ValueError('Invalid focus wait')
        if (min(before, sync, installs, key_menu) < 0 or sync > total or
                key_menu > menu or key_menu > frame or menu > ready + frame):
            raise ValueError('Invalid UI work counters')
        row.update(forced_refresh=not natural, renders_before_key=before, renders_in_dispatch=sync,
                   renders_during_key_frame=total, native_menu_installs=installs,
                   native_menu_ms=menu/1000, native_menu_during_key_ms=key_menu/1000)
    return row


def stage_times(row, detail):
    app, launch, prepared, registered, options = map(int, detail.split())
    marks = [0, app, launch, round(row['run_ms']*1000), prepared, round(row['kit_ms']*1000),
             registered, options, round(row['window_ms']*1000), round(row['init_ms']*1000),
             round(row['frame_callback_ms']*1000)]
    if marks != sorted(marks):
        raise ValueError('Inconsistent startup detail')
    labels = ('application', 'setup', 'launch', 'prepare', 'kit', 'register',
              'options', 'open_window', 'editor', 'first_callback')
    return {'stages_ms': {k: (b-a)/1000 for k, a, b in zip(labels, marks, marks[1:])}}


def layout_ms(stderr, row):
    probes = [line for line in stderr.splitlines() if line.startswith('nrr layout_probe_us=')]
    if len(probes) != 1 or not probes[0].endswith(' valid=true'):
        raise ValueError('Missing or invalid keyboard layout probe')
    duration = int(probes[0].split()[1].split('=')[1])
    if not 0 <= duration <= round(1000 * (row['key_start_ms'] - row['frame_callback_ms'])):
        raise ValueError('Inconsistent layout timing')
    return duration / 1000


def run(bundle, width, report, *, prefetch=False, workload=False, layout=False):
    with app_folder() as d:
        folder = Path(d)
        copy = folder / bundle.name
        subprocess.run(['ditto', bundle, copy], check=True)
        if width == 440:
            (folder / 'narrow-window').touch()
        env = dict(os.environ, HOME=d, NRR_TRACE_STARTUP='1')
        exe = copy / 'Contents/MacOS/NotepadRRCheck'
        command = [exe, '--probe-quit', '--probe-input']
        if layout:
            if workload:
                raise ValueError('Layout timing requires the first-input probe')
            command.append('--probe-layout')
        if prefetch:
            command.append('--probe-prefetch')
        if workload:
            command.append('--probe-workload')
            block = (b'0123456789abcdef' * 3 + b'0123456789abcde\n') * 16384
            with (folder / 'scroll.txt').open('xb') as fixture:
                for _ in range(64):
                    fixture.write(block)
        expected = 'workload.json' if workload else 'first-input.tsv'
        try:
            result = subprocess.run(command, env=env,
                                    stderr=subprocess.PIPE, text=True, timeout=45 if workload else 20)
            if result.returncode or not (folder / expected).is_file():
                raise RuntimeError(f'Incomplete input probe for {bundle}. '
                                   f'Run in a graphical login with focus on the test window.\n'
                                   f'{result.stderr[-600:]}')
            if workload:
                return json.loads((folder / expected).read_text())
            row = sample(folder)
            if layout:
                row['layout_ms'] = layout_ms(result.stderr, row)
                for flag in ('true', 'false'):
                    if f'nrr lazy_layout={flag}' in result.stderr.splitlines():
                        row['lazy_layout'] = flag == 'true'
            detail = folder / 'startup-detail.tsv'
            if detail.exists():
                row.update(stage_times(row, detail.read_text()))
            elif prefetch:
                raise ValueError('This build has no startup instrumentation')
        except (ValueError, OSError, RuntimeError, subprocess.TimeoutExpired) as exc:
            report.mkdir(exist_ok=True)
            for name in ('init.tsv', 'frames.tsv', 'stages.tsv', 'first-input.tsv', 'ui-work.tsv',
                         'startup-detail.tsv', 'workload.json'):
                if (folder / name).is_file():
                    (report / name).write_bytes((folder / name).read_bytes())
            (report / 'error.txt').write_text(str(exc))
            raise
        for flag in ('true', 'false'):
            if f'nrr metal pipelines reused={flag}' in result.stderr:
                row['pipeline_reuse'] = flag == 'true'
                break
        return row


def launch_order(pairs):
    # Keep matched launches adjacent and spread both widths through the run.
    # Over four rounds each width starts twice, once with each build.
    for i in range(pairs):
        widths = (1000, 440) if i % 4 in (0, 3) else (440, 1000)
        for width in widths:
            order = ('baseline', 'candidate')
            if (i % 2 == 1) != (width == 440):
                order = order[::-1]
            for variant in order:
                yield width, variant, i + 1


def paired_results(rows, width=None):
    """Match only within a width and round, even when summarizing all widths."""
    rounds = {}
    for row in rows:
        if width is not None and row['width'] != width:
            continue
        pair = rounds.setdefault((row['width'], row['run']), {})
        if row['variant'] in pair:
            raise ValueError('Duplicate build for the same round and width')
        pair[row['variant']] = row
    for pair in rounds.values():
        if set(pair) != {'baseline', 'candidate'}:
            raise ValueError('Unmatched launch in paired comparison')
        if ('layout_ms' in pair['baseline']) != ('layout_ms' in pair['candidate']):
            raise ValueError('Cannot compare different keyboard layout probes')
        if pair['baseline'].get('forced_refresh') != pair['candidate'].get('forced_refresh'):
            raise ValueError('Cannot compare different frame scheduling modes')
    pairs = [(pair['baseline'], pair['candidate']) for pair in rounds.values()
             if all(r['os_active'] and r['focus'] for r in pair.values())]
    if not pairs:
        return {}
    metrics = {
        'frame_callback_ms': lambda r: r['frame_callback_ms'],
        'after_run_to_frame_ms': lambda r: r['frame_callback_ms'] - r['run_ms'],
        'dispatch_ms': lambda r: r['dispatch_ms'],
        'key_frame_ms': lambda r: r['key_frame_ms'],
        'start_to_edit_callback_ms': lambda r: r['key_start_ms'] + r['key_frame_ms'],
    }
    if all('layout_ms' in row for pair in pairs for row in pair):
        metrics['layout_ms'] = lambda r: r['layout_ms']
        # The synthetic input timer starts after the explicit layout probe.
        # Include the lookup once when comparing the cost of the first key.
        metrics['layout_and_dispatch_ms'] = lambda r: r['layout_ms'] + r['dispatch_ms']
        metrics['layout_and_key_frame_ms'] = lambda r: r['layout_ms'] + r['key_frame_ms']
        metrics['input_wait_ms'] = lambda r: r['key_start_ms'] - r['frame_callback_ms']
    # Menu installation runs on the UI thread inside the key interval. Only
    # compare instrumented pairs. Older probes didn't report this counter.
    if all('native_menu_during_key_ms' in row for pair in pairs for row in pair):
        metrics['native_menu_during_key_ms'] = lambda r: r['native_menu_during_key_ms']
    if all('native_menu_ms' in row for pair in pairs for row in pair):
        metrics['native_menu_ms'] = lambda r: r['native_menu_ms']
        metrics['key_start_ms'] = lambda r: r['key_start_ms']
    # Track draws before the key as well as synchronous draws, so shifting
    # a redraw earlier cannot masquerade as removing it.
    counts = ('renders_before_key', 'renders_in_dispatch', 'renders_during_key_frame')
    if all(all(k in row for k in counts) for pair in pairs for row in pair):
        for field in counts:
            metrics[field] = lambda r, k=field: r[k]
        metrics['renders_through_key_frame'] = (
            lambda r: r['renders_before_key'] + r['renders_during_key_frame'])
    results = {}
    for name, metric in metrics.items():
        delta = [metric(b) - metric(a) for a, b in pairs]
        results[name] = (statistics.median(delta), sum(d < 0 for d in delta), len(delta))
    return results


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('baseline', type=Path)
    parser.add_argument('candidate', type=Path)
    parser.add_argument('--pairs', type=int, default=6)
    parser.add_argument('--probe-layout', action='store_true',
                        help='Resolve the active keyboard layout before the synthetic key')
    args = parser.parse_args()
    if args.pairs < 1:
        parser.error('At least one pair is required')
    apps = {'baseline': args.baseline.resolve(), 'candidate': args.candidate.resolve()}
    ids = {key: check_bundle(app) for key, app in apps.items()}
    if len(set(ids.values())) != 2:
        parser.error('Provide two distinct builds')
    dest = Path(tempfile.mkdtemp(prefix='startup-results-', dir=target_dir()))
    print('Saving measurements in', dest, flush=True)
    rows = []
    for width, variant, run_id in launch_order(args.pairs):
        row = run(apps[variant], width, dest / f'failed-{width}-{variant}-{run_id}',
                  layout=args.probe_layout)
        row.update(variant=variant, width=width, run=run_id, bundle=ids[variant])
        rows.append(row)
        pending = dest / 'samples.json.tmp'
        pending.write_text(json.dumps(rows, indent=2)+'\n')
        pending.replace(dest / 'samples.json')
        print(f"{width} {variant} {run_id}  first frame {row['frame_callback_ms']:.2f} ms"
              f"  key dispatch {row['dispatch_ms']:.2f} ms"
              f"  next frame {row['key_frame_ms']:.2f} ms", flush=True)
    for width in (1000, 440):
        for variant in apps:
            group = [r for r in rows if r['variant'] == variant and r['width'] == width]
            print(width, variant, 'active at key dispatch',
                  sum(r['os_active'] for r in group), 'of', len(group))
            for field in ('run_ms', 'frame_callback_ms', 'key_start_ms', 'dispatch_ms',
                          'key_frame_ms', 'renders_in_dispatch', 'renders_during_key_frame',
                          'native_menu_installs', 'native_menu_ms', 'native_menu_during_key_ms',
                          'focus_wait_frames'):
                if not all(field in r for r in group):
                    continue
                values = sorted(r[field] for r in group)
                print(width, variant, field, 'median', round(statistics.median(values), 3),
                      'p95', values[math.ceil(.95 * len(values))-1])
    for width in (1000, 440, None):
        for field, (delta, wins, count) in paired_results(rows, width).items():
            units = 'renders, candidate used fewer in' if field.startswith('renders_') else 'ms, candidate faster in'
            print(width if width is not None else 'overall', field, 'paired median change',
                  round(delta, 3), units, wins, 'of', count, 'foreground pairs')


if __name__ == '__main__':
    main()
