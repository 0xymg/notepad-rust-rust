#!/usr/bin/env python3
"""Open, edit, undo and promote documents in diagnostic bundles.

Each run uses a new process, a disposable profile and its own copy of the
document. An extended attribute keeps changing while the document is open, as
LaunchServices does, so a build that confuses metadata with contents reports a
warning. With --control the contents change instead, keeping the size and
modification time, and every build has to report it.
Files above 128 MiB are edited in ranges. There the run ends with a key in the first
and one in the last range, and both have to be in the saved file.
With --extension rs, js, ts, json, xml or md the document is made of valid text in
that language. With --extension scss it is colored by Syntect. The run then also
types with pauses, waits for all background parsing, and requires the colors
and folds to match a parse of the whole text.
With --text the document repeats one row that is hard on a part of the editor,
such as a single long line or half a million short ones per MiB.
With --operations the run searches, replaces, pastes, deletes, types at many
cursors, undoes each edit and saves the last one. The saved file has to equal
the same replacement made here.
With --reopen the run opens, edits, undoes and closes the document twelve times.
Each time closing has to free at least half as many bytes as the text has, and
later rounds must not add to what stays allocated.
With --restore the application is killed while the document has an unsaved key. A
new process has to bring back the key and the text of the file.
With --accessibility the application describes its window from the start, as it
does while an assistive tool is running. The run ends with 300 random keys, and
what such a tool gets has to equal the document after each of them.
With --quick the run does not wait for the file watcher and the graphics driver, so
many runs fit into a few minutes. The memory of the settled stages means less then.
Times are callbacks in the application, not display latency. The window stays
above others without taking the keyboard. GPUI slows the frames of an inactive
window, so use --active to compare callbacks. Memory is shown in MiB and
instructions in millions. Unlike times, instructions hardly depend on what else
the computer does. The results folder gets every sample as JSON and a summary in
Markdown with the median, the 95th percentile and the range.
"""
import argparse
import codecs
import hashlib
import itertools
import json
import os
from pathlib import Path
import runpy
import statistics
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
startup = runpy.run_path(str(ROOT / 'scripts/benchmark-startup.py'))
report = runpy.run_path(str(ROOT / 'scripts/benchmark-report.py'))
MIB = 1024 * 1024
TIMEOUT = 60
# Runs that wait for background work between their stages.
LONG_TIMEOUT = 300
# Larger files (in MiB) are edited in ranges, which the run also saves.
FULL_EDIT_LIMIT = 128
# The last edit of --operations, also made by gpui/src/editor/probe/open/operate.rs.
REPLACED = b'00 0123456789abcdef', b'00 replaced'
PROSE = 'The quick brown fox jumps over the lazy dog'
TEXTS = {
    'empty': '\n',
    'short': '7\n',
    'long': '{"id":17,"name":"value","list":[1,2,3],"open":true},',
    'unicode': 'Şu köşe yaz köşesi 数据处理 😀 é נער\n',
    'utf-16': PROSE + '\n',
    'crlf': PROSE + '\r\n',
    'cr': PROSE + '\r',
}
HIDDEN = 'Timed out. Frames stop while the window is hidden, so keep it visible'
# The application checks open files every two seconds.
POLL = 2.2
# What a document starts with, a piece that is repeated with other numbers, and its end.
SOURCES = {
    'scss': ('', '''// Section {0}
$size-{0}: {1}px;
.button-{0} {{
  color: #{2:06x};
  padding: $size-{0} {3}px;
  &:hover, &.is-active {{ background: rgba({1}, {3}, 12, .2); }}
  .card > .label {{ @include rounded($size: {3}); font-weight: bold; }}
}}
''', ''),
    'rs': ('use std::collections::HashMap;\n', '''
/// Item {0}.
#[derive(Clone, Debug)]
pub struct Item{0}<'a> {{
    name: &'a str,
    size: Option<usize>,
}}

impl Item{0}<'_> {{
    pub fn total(&self, all: &HashMap<String, u64>) -> Result<u64, String> {{
        // Small items do not count.
        match (self.size, all.get(self.name)) {{
            (Some(n), Some(value)) if n > {1} => Ok(value + n as u64),
            _ => Err(format!("no item {{}}", self.name)),
        }}
    }}
}}
''', ''),
    'js': ('', '''
// Item {0}
export async function load{0}(items, limit = {1}) {{
  const found = items.find((item) => item.id === {0} && /^a{{{3}}}$/.test(item.name ?? ''));
  return found ? {{ ...found, tags: [`n-${{limit}}`, 'last'] }} : null;
}}
''', ''),
    'ts': ('', '''
/** Item {0} */
export interface Item{0} {{ id: number; name?: string; tags: ReadonlyArray<string> }}
export async function load{0}<T extends Item{0}>(items: T[], limit = {1}): Promise<T | null> {{
  const found = items.find((item) => item.id === {0} && /^a{{{3}}}$/.test(item.name ?? ''));
  return found ? {{ ...found, tags: [`n-${{limit}}`, 'last'] }} : null;
}}
''', ''),
    'json': ('[\n', '  {{"id": {0}, "name": "item {0}", "price": {1}.{3}, "open": true, '
             '"tags": ["#{2:06x}", null]}},\n', '  {{}}\n]\n'),
    'xml': ('<?xml version="1.0" encoding="UTF-8"?>\n<items>\n',
            '  <item id="{0}" color="#{2:06x}"><name>Item {0} &amp; more</name>'
            '<!-- {1} --><price>{3}</price></item>\n', '</items>\n'),
    'md': ('# Report\n', '''
## Section {0}

Some *emphasis*, **strong** text, `code` and a [link](https://example.com/{0}).

- first {1}
- second {3}

```rust
let color = 0x{2:06x};
```
''', ''),
}


def write_fixture(path, mib, text=None):
    total = int(mib * MIB)
    if text:
        mark, encoding = (codecs.BOM_UTF16_LE, 'utf-16-le') if text == 'utf-16' else (b'', 'utf-8')
        row = TEXTS[text].encode(encoding)
        path.write_bytes(mark + row * ((total - len(mark)) // len(row)))
        return
    if path.suffix[1:] in SOURCES:
        text, piece, end = SOURCES[path.suffix[1:]]
        for i in itertools.count():
            if len(text) >= total:
                break
            text += piece.format(i, i % 90 + 10, i * 7919 % (1 << 24), i % 9 + 1)
        path.write_text(text + end.format())
        return
    line = b'%09d 0123456789abcdef 0123456789abcdef 0123456789abcdef 0123456789abcdef '
    size, row = 0, 0
    with path.open('xb') as f:
        while size < total:
            block = b''.join((line % (row + i)).ljust(127, b'.') + b'\n' for i in range(8192))
            block = block[:total - size]
            f.write(block)
            size += len(block)
            row += 8192


def digest(path):
    with path.open('rb') as f:
        return hashlib.file_digest(f, 'sha256').hexdigest()


def replaced_digest(path):
    return hashlib.sha256(path.read_bytes().replace(*REPLACED)).hexdigest()


def ranges_digest(path, text=None):
    """Two keys saved in the first and in the last range of a large file."""
    encoding, mark = ('utf-16-le', 2) if text == 'utf-16' else ('utf-8', 0)
    with path.open('rb') as f:
        whole = hashlib.sha256(f.read(mark) + 'z'.encode(encoding))
        while block := f.read(MIB):
            whole.update(block)
    whole.update('w'.encode(encoding))
    return whole.hexdigest()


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


def drafted(output):
    return output.is_file() and json.loads(output.read_text())[-1]['stage'] == 'draft'


def restart(command, folder):
    """Start again in the profile of a killed process, which has an unsaved document."""
    output = Path(folder) / 'open.json'
    output.unlink()
    (Path(folder) / 'killed').touch()
    try:
        result = subprocess.run(command, env=dict(os.environ, HOME=folder), timeout=TIMEOUT,
                                stderr=subprocess.PIPE, text=True)
    except subprocess.TimeoutExpired:
        raise RuntimeError(HIDDEN) from None
    if result.returncode or not output.is_file():
        raise RuntimeError(result.stderr[-600:] or 'The restarted probe wrote no measurements')
    return json.loads(output.read_text())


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
        writes, killed = [], False
        with (folder / 'stderr.txt').open('w+') as log:
            child = subprocess.Popen(command, env=dict(os.environ, HOME=d), stderr=log)
            try:
                long = {'syntax', 'operations', 'reopen', 'accessibility'}.intersection(markers)
                deadline = time.monotonic() + (LONG_TIMEOUT if long else TIMEOUT)
                while child.poll() is None and time.monotonic() < deadline:
                    time.sleep(1)
                    if 'restore' in markers and drafted(output):
                        # Nothing may depend on a regular end of the process.
                        child.kill()
                        child.wait()
                        killed = True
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
                raise RuntimeError(HIDDEN)
            log.seek(0)
            errors = log.read()[-600:]
        if (child.returncode and not control and not killed) or not output.is_file():
            raise RuntimeError(errors or 'The probe wrote no measurements')
        stages = json.loads(output.read_text())
        if not still and not covered(stages, writes, output.stat().st_mtime):
            raise RuntimeError('No disk event fell between opening and the watcher verdict')
        if killed:
            stages += restart(command, d)
        if not control and digest(document) != checksum:
            raise RuntimeError('The document on disk is not the expected one')
        return stages


def released(rounds):
    """Whether closed documents gave back their memory. The first rounds also
    fill caches, so growth counts from the third."""
    size, opened, closed = zip(*rounds)
    growth = (closed[-1] - closed[2]) / (len(closed) - 3)
    return all(o - c >= s / 2 for s, o, c in rounds) and growth < max(size[0] / 50, 64 * 1024)


def problem(stages, control, current):
    """What a run that reached its end got wrong, if anything. A baseline may have
    faults that the current build no longer has, but its document has to be right."""
    extras = [stage['extra'] for stage in stages]
    last = extras[-1]
    if control and last['warning'] is None:
        return 'Missed a change to the open document'
    if any(e.get('described') is False for e in extras):
        return 'An assistive tool gets another text'
    if last.get('restored') is False:
        return 'The unsaved document did not come back'
    if control or not current:
        return None
    if any(e.get('warning') for e in extras):
        return 'Reported a change although the contents are the same'
    if any(e.get('clean') is False for e in extras):
        return 'Undoing every change left the document unsaved'
    if 'heaps' in last and not released(last['heaps']):
        return 'Closed documents stay in memory'
    if stages[-1]['stage'] == 'verified' and not all(last.values()):
        return f'Wrong syntax result: {last}'
    return None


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
                values = [k[i] / (1000 if unit == 'ms' else 1)
                          for k in extra['keys_us'] if len(k) > i]
                if values:
                    row[f'{key}.{field}_p50_{unit}'] = statistics.median(values)
                    row[f'{key}.{field}_p95_{unit}'] = report['percentile'](values, .95)
        if 'warning' in extra:
            row[f'{key}.warning'] = extra['warning'] is not None
        if 'heaps' in extra:
            _, opened, closed = zip(*extra['heaps'])
            row |= {f'{key}.open_heap': max(opened), f'{key}.first_heap': closed[0],
                    f'{key}.last_heap': closed[-1], f'{key}.released': released(extra['heaps'])}
        for field in ('clean', 'dispatch_us', 'dispatch_instructions', 'renders', 'rows',
                      'typed', 'kept', 'colors', 'folds', 'dispatch_ms', 'stall_ms',
                      'extra_peak', 'described', 'restored'):
            if extra.get(field) is not None:
                row[f'{key}.{field}'] = extra[field]
    return row


def measured(rows):
    """Every measurement in these rows, its name in a table and its unit."""
    for field in dict.fromkeys(f for r in rows for f in r if '.' in f):
        if field.endswith(('footprint', 'rss', 'heap', 'extra_peak')):
            yield field, field + ' (MiB)', MIB
        elif 'instructions' in field:
            yield field, field + ' (million)', 1e6
        else:
            yield field, field, 1


def show(rows, names):
    for field, _, scale in measured(rows):
        cells = []
        for name in names:
            values = [r[field] for r in rows if r['variant'] == name and field in r]
            if not values:
                cells.append('-')
            elif isinstance(values[0], bool):
                cells.append(f'{sum(values)}/{len(values)}')
            else:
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
    parser.add_argument('--text', choices=TEXTS)
    parser.add_argument('--control', action='store_true',
                        help='Overwrite the open document and require a warning')
    parser.add_argument('--still', action='store_true',
                        help='Leave the file alone, to compare a build that refuses to '
                             'promote a document whose attributes changed')
    parser.add_argument('--operations', action='store_true',
                        help='Search, replace, paste, delete and save instead of typing')
    parser.add_argument('--reopen', action='store_true',
                        help='Open and close the document twelve times')
    parser.add_argument('--restore', action='store_true',
                        help='Kill the application with an unsaved document and start it again')
    parser.add_argument('--accessibility', action='store_true',
                        help='Describe the window as for an assistive tool and check the text')
    parser.add_argument('--wrap', action='store_true',
                        help='Wrap lines in a narrow window before editing')
    parser.add_argument('--quick', action='store_true',
                        help='Skip the waits for the file watcher, for many runs')
    parser.add_argument('--active', action='store_true',
                        help='Activate the window, which takes the keyboard')
    args = parser.parse_args()
    if len(args.bundles) > 2 or args.pairs < 1 or min(args.mib) <= 0:
        parser.error('Provide one or two builds, and positive sizes and counts')
    if args.operations and (args.control or args.extension != 'log' or args.text):
        parser.error('Use --operations with the default document')
    if args.reopen and (args.control or args.operations):
        parser.error('Use --reopen without --control and --operations')
    if args.restore and (args.control or args.operations or args.reopen or
                         args.extension == 'scss' or args.text == 'utf-16'):
        parser.error('Use --restore with UTF-8 documents and without another scenario')
    whole = args.operations or args.reopen or args.accessibility
    if whole and max(args.mib) > FULL_EDIT_LIMIT:
        parser.error(f'This scenario needs files up to {FULL_EDIT_LIMIT} MiB')
    if args.accessibility and args.extension != 'log':
        parser.error('Use --accessibility with the default document or --text')
    if args.quick and args.control:
        parser.error('Use --control without --quick')
    names = ['baseline', 'candidate'][-len(args.bundles):]
    apps = {name: path.resolve() for name, path in zip(names, args.bundles)}
    ids = {name: startup['check_bundle'](path) for name, path in apps.items()}
    markers = ['wrap', 'narrow-window'] * args.wrap + ['active-window'] * args.active
    markers += ['syntax'] * (args.extension == 'scss') + ['operations'] * args.operations
    markers += ['reopen'] * args.reopen + ['accessibility'] * args.accessibility
    markers += ['restore'] * args.restore + ['quick'] * args.quick
    still = args.still or args.operations or args.reopen or args.quick
    dest = Path(tempfile.mkdtemp(prefix='open-results-', dir=startup['target_dir']()))
    print('Saving measurements in', dest, flush=True)
    options = {k: v for k, v in vars(args).items() if v and k != 'bundles'}
    environment = report['machine']() | {'builds': {n: report['build'](p) for n, p in apps.items()},
                                         'options': options}
    rows, failures, sections = [], [], []
    with tempfile.TemporaryDirectory(prefix='test-gpui-', dir=startup['target_dir']()) as d:
        for mib in args.mib:
            fixture = Path(d) / f'{mib:g}.{args.extension}'
            write_fixture(fixture, mib, args.text)
            if args.operations:
                checksum = replaced_digest(fixture)
            elif mib > FULL_EDIT_LIMIT and not (args.control or args.restore):
                checksum = ranges_digest(fixture, args.text)
            else:
                checksum = digest(fixture)
            for i in range(args.pairs):
                for name in names if i % 2 == 0 else names[::-1]:
                    entry = dict(variant=name, bundle=ids[name], mib=mib, run=i + 1,
                                 load=os.getloadavg()[0])
                    try:
                        stages = run(apps[name], fixture, checksum, args.control, still,
                                     markers)
                        wrong = problem(stages, args.control, name == 'candidate')
                        if wrong:
                            raise RuntimeError(wrong)
                    except (RuntimeError, subprocess.SubprocessError) as error:
                        failures.append(dict(entry, error=str(error)))
                        print(f'{mib:g} MiB {name} {i + 1} failed: {error}', flush=True)
                    else:
                        rows.append(dict(entry, **flatten(stages), stages=stages))
                    (dest / 'samples.json').write_text(
                        json.dumps({'environment': environment, 'samples': rows,
                                    'failures': failures}, indent=1) + '\n')
            print(f'{mib:g} MiB, {" / ".join(names)}', flush=True)
            taken = [r for r in rows if r['mib'] == mib]
            (show_operations if args.operations and taken else show)(taken, names)
            sections.append((f'{mib:g} MiB', report['table'](taken, 'variant', names,
                                                             measured(taken))))
            (dest / 'summary.md').write_text(report['document'](
                'Document benchmark', environment, sections, failures))
            fixture.unlink()
    if failures:
        raise SystemExit(f'{len(failures)} runs failed')


if __name__ == '__main__':
    main()
