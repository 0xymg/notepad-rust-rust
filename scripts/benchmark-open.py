#!/usr/bin/env python3
"""Open, edit, undo and promote documents in diagnostic bundles.

Each run uses a new process, a disposable profile and its own copy of the
document. An extended attribute keeps changing while the document is open, as
LaunchServices does, so a build that confuses metadata with contents reports a
warning. With --control the contents change instead, keeping the size and
modification time, and every build has to report it.
With --extension scss the document is colored by Syntect. The run then also
types with pauses, waits for all background parsing, and requires the colors
and folds to match a parse of the whole text.
With --operations the run searches, replaces, pastes, deletes, types at many
cursors, undoes each edit and saves the last one. The saved file has to equal
the same replacement made here.
Times are callbacks in the application, not display latency. The window stays
above others without taking the keyboard. GPUI slows the frames of an inactive
window, so use --active to compare callbacks. Memory is shown in MiB and
instructions in millions. Unlike times, instructions hardly depend on what else
the computer does.
"""
import argparse
import hashlib
import itertools
import json
import math
import os
from pathlib import Path
import runpy
import statistics
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
startup = runpy.run_path(str(ROOT / 'scripts/benchmark-startup.py'))
MIB = 1024 * 1024
TIMEOUT = 60
# Runs that wait for background work between their stages.
LONG_TIMEOUT = 300
# The last edit of --operations, also made by gpui/src/editor/probe/open/operate.rs.
REPLACED = b'00 0123456789abcdef', b'00 replaced'
# The application checks open files every two seconds.
POLL = 2.2
RULE = '''// Section {0}
$size-{0}: {1}px;
.button-{0} {{
  color: #{2:06x};
  padding: $size-{0} {3}px;
  &:hover, &.is-active {{ background: rgba({1}, {3}, 12, .2); }}
  .card > .label {{ @include rounded($size: {3}); font-weight: bold; }}
}}
'''


def write_fixture(path, mib):
    if path.suffix == '.scss':
        rules = (RULE.format(i, i % 90 + 10, i * 7919 % (1 << 24), i % 9 + 1)
                 for i in itertools.count())
        text = ''
        while len(text) < mib * MIB:
            text += next(rules)
        path.write_text(text)
        return
    line = b'%09d 0123456789abcdef 0123456789abcdef 0123456789abcdef 0123456789abcdef '
    size, row = 0, 0
    with path.open('xb') as f:
        while size < mib * MIB:
            block = b''.join((line % (row + i)).ljust(127, b'.') + b'\n' for i in range(8192))
            block = block[:int(mib * MIB) - size]
            f.write(block)
            size += len(block)
            row += 8192


def digest(path):
    with path.open('rb') as f:
        return hashlib.file_digest(f, 'sha256').hexdigest()


def replaced_digest(path):
    return hashlib.sha256(path.read_bytes().replace(*REPLACED)).hexdigest()


def touch(path, count):
    subprocess.run(['xattr', '-w', 'me.ymg.notepadrr.probe', str(count), path], check=True)


def overwrite(path):
    """Replace bytes in place, keeping the size and modification time."""
    times = path.stat()
    with path.open('r+b') as f:
        f.write(b'changed!')
    os.utime(path, ns=(times.st_atime_ns, times.st_mtime_ns))


def covered(stages, writes, finished):
    """Require a disk event the watcher had time to see before each verdict."""
    start = finished - stages[-1]['process_ms'] / 1000
    opened = None
    for stage in stages:
        at = start + stage['process_ms'] / 1000
        if stage['stage'] in ('opened', 'promoted'):
            opened = at
        elif stage['stage'] == 'settled' and not any(opened < t < at - POLL for t in writes):
            return False
    return True


def run(bundle, fixture, checksum, control=False, still=False, markers=()):
    with tempfile.TemporaryDirectory(prefix='test-gpui-', dir=startup['target_dir']()) as d:
        folder = Path(d).resolve()
        app, document = folder / bundle.name, folder / fixture.name
        output = folder / 'open.json'
        subprocess.run(['ditto', bundle, app], check=True)
        # Cloning keeps large documents cheap to prepare.
        subprocess.run(['cp', '-c', fixture, document], check=True)
        (folder / 'open-path').write_text(str(document))
        for name in markers:
            (folder / name).touch()
        command = [app / 'Contents/MacOS/NotepadRRCheck', '--probe-quit', '--probe-input',
                   '--probe-open']
        writes = []
        with (folder / 'stderr.txt').open('w+') as log:
            child = subprocess.Popen(command, env=dict(os.environ, HOME=d), stderr=log)
            try:
                long = {'syntax', 'operations'}.intersection(markers)
                deadline = time.monotonic() + (LONG_TIMEOUT if long else TIMEOUT)
                while child.poll() is None and time.monotonic() < deadline:
                    time.sleep(1)
                    if still:
                        continue
                    if not control:
                        touch(document, len(writes))
                        writes.append(time.time())
                    elif output.is_file():
                        break
                    elif not writes and (folder / 'opened').is_file():
                        overwrite(document)
                        writes.append(time.time())
            finally:
                stuck = child.poll() is None and not (control and output.is_file())
                if child.poll() is None:
                    child.kill()
                    child.wait()
            if stuck:
                raise RuntimeError('Timed out. Frames stop while the window is hidden, '
                                   'so keep it visible')
            log.seek(0)
            errors = log.read()[-600:]
        if (child.returncode and not control) or not output.is_file():
            raise RuntimeError(errors or 'The probe wrote no measurements')
        stages = json.loads(output.read_text())
        if not still and not covered(stages, writes, output.stat().st_mtime):
            raise RuntimeError('No disk event fell between opening and the watcher verdict')
        if not control and digest(document) != checksum:
            raise RuntimeError('The document on disk is not the expected one')
        return stages


def flatten(stages):
    """Name every measurement after its stage; a paged file has two passes."""
    row, prefix = {}, ''
    for stage in stages:
        name, extra = stage['stage'], stage['extra']
        if name == 'opened':
            row['paged'] = extra['paged']
        if name == 'promoted':
            prefix = 'full_'
        key = prefix + name
        for field in ('ms', 'process_ms', 'cpu_ms', 'instructions', 'footprint',
                      'peak_footprint', 'peak_rss'):
            if field in stage:
                row[f'{key}.{field}'] = stage[field]
        if 'keys_us' in extra:
            for i, (field, unit) in enumerate((('dispatch', 'ms'), ('callback', 'ms'),
                                               ('dispatch', 'instructions'))):
                values = sorted(k[i] / (1000 if unit == 'ms' else 1)
                                for k in extra['keys_us'] if len(k) > i)
                if values:
                    row[f'{key}.{field}_p50_{unit}'] = statistics.median(values)
                    row[f'{key}.{field}_p95_{unit}'] = values[math.ceil(.95 * len(values)) - 1]
        if 'warning' in extra:
            row[f'{key}.warning'] = extra['warning'] is not None
        for field in ('clean', 'dispatch_us', 'dispatch_instructions', 'renders', 'rows',
                      'typed', 'kept', 'colors', 'folds', 'dispatch_ms', 'stall_ms',
                      'extra_peak'):
            if field in extra:
                row[f'{key}.{field}'] = extra[field]
    return row


def show(rows, names):
    fields = list(dict.fromkeys(f for r in rows for f in r if '.' in f))
    for field in fields:
        cells = []
        for name in names:
            values = [r[field] for r in rows if r['variant'] == name and field in r]
            if not values:
                cells.append('-')
            elif isinstance(values[0], bool):
                cells.append(f'{sum(values)}/{len(values)}')
            else:
                scale = MIB if field.endswith(('footprint', 'rss')) else \
                    1e6 if field.endswith('instructions') else 1
                cells.append(f'{statistics.median(values)/scale:.2f} (max {max(values)/scale:.2f})')
        print(f'  {field:32}', '  '.join(f'{c:>26}' for c in cells))


def show_operations(rows, names):
    """The time to the result, the longest pause of the interface, CPU time and
    the memory needed on top of what was in use before."""
    fields = ('ms', 'stall_ms', 'cpu_ms', 'extra_peak')
    stages = [f[:-len('.stall_ms')] for f in dict.fromkeys(f for r in rows for f in r)
              if f.endswith('.stall_ms')]
    print('  ' + ' ' * 16, '  '.join(f'{name + " ms / pause / cpu / MiB":>38}' for name in names))
    for stage in stages:
        cells = []
        for name in names:
            taken = [r for r in rows if r['variant'] == name]
            values = [statistics.median(r[f'{stage}.{f}'] for r in taken) for f in fields]
            values[-1] /= MIB
            cells.append(' / '.join(f'{v:8.1f}' for v in values))
        print(f'  {stage.removeprefix("full_"):16}', '  '.join(f'{c:>41}' for c in cells))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('bundles', nargs='+', type=Path,
                        help='One build, or a baseline followed by a candidate')
    parser.add_argument('--mib', type=float, nargs='+', default=[1, 10, 50, 100])
    parser.add_argument('--pairs', type=int, default=3)
    parser.add_argument('--extension', default='log')
    parser.add_argument('--control', action='store_true',
                        help='Overwrite the open document and require a warning')
    parser.add_argument('--still', action='store_true',
                        help='Leave the file alone, to compare a build that refuses to '
                             'promote a document whose attributes changed')
    parser.add_argument('--operations', action='store_true',
                        help='Search, replace, paste, delete and save instead of typing')
    parser.add_argument('--wrap', action='store_true',
                        help='Wrap lines in a narrow window before editing')
    parser.add_argument('--active', action='store_true',
                        help='Activate the window, which takes the keyboard')
    args = parser.parse_args()
    if len(args.bundles) > 2 or args.pairs < 1 or min(args.mib) <= 0:
        parser.error('Provide one or two builds, and positive sizes and counts')
    if args.operations and (args.control or args.extension != 'log'):
        parser.error('Use --operations with the default document')
    names = ['baseline', 'candidate'][-len(args.bundles):]
    apps = {name: path.resolve() for name, path in zip(names, args.bundles)}
    ids = {name: startup['check_bundle'](path) for name, path in apps.items()}
    markers = ['wrap', 'narrow-window'] * args.wrap + ['active-window'] * args.active
    markers += ['syntax'] * (args.extension == 'scss') + ['operations'] * args.operations
    still = args.still or args.operations
    dest = Path(tempfile.mkdtemp(prefix='open-results-', dir=startup['target_dir']()))
    print('Saving measurements in', dest, flush=True)
    rows, failures = [], []
    with tempfile.TemporaryDirectory(prefix='test-gpui-', dir=startup['target_dir']()) as d:
        for mib in args.mib:
            fixture = Path(d) / f'{mib:g}.{args.extension}'
            write_fixture(fixture, mib)
            checksum = (replaced_digest if args.operations else digest)(fixture)
            for i in range(args.pairs):
                for name in names if i % 2 == 0 else names[::-1]:
                    entry = dict(variant=name, bundle=ids[name], mib=mib, run=i + 1,
                                 load=os.getloadavg()[0])
                    try:
                        stages = run(apps[name], fixture, checksum, args.control, still,
                                     markers)
                        if args.control and stages[-1]['extra']['warning'] is None:
                            raise RuntimeError('Missed a change to the open document')
                        if stages[-1]['stage'] == 'verified' and name == 'candidate' and \
                                not all(stages[-1]['extra'].values()):
                            raise RuntimeError(f"Wrong syntax result: {stages[-1]['extra']}")
                    except (RuntimeError, subprocess.SubprocessError) as error:
                        failures.append(dict(entry, error=str(error)))
                        print(f'{mib:g} MiB {name} {i + 1} failed: {error}', flush=True)
                    else:
                        rows.append(dict(entry, **flatten(stages), stages=stages))
                    (dest / 'samples.json').write_text(
                        json.dumps({'samples': rows, 'failures': failures}, indent=1) + '\n')
            print(f'{mib:g} MiB, {" / ".join(names)}', flush=True)
            measured = [r for r in rows if r['mib'] == mib]
            (show_operations if args.operations and measured else show)(measured, names)
            fixture.unlink()
    if failures:
        raise SystemExit(f'{len(failures)} runs failed')


if __name__ == '__main__':
    main()
