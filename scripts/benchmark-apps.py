#!/usr/bin/env python3
"""Compare applications from outside: launch, open a document, memory, idle CPU.

Every launch is a new process with an empty home folder and its own copy of the
document. The macOS settings service ignores the home folder and goes by the
identifier of the application. Each application is therefore copied, gets an
identifier of its own and is signed again without entitlements, so a copy
cannot reach the settings, iCloud data or keychain of an installed one.
NotepadRR has to be a diagnostics build, which keeps its profile beside it.

The times come from watch-app.c. A window counts once the window server lists it
on the screen, and the document once the middle of the window looks as it does
at the end. Taking a picture needs the screen recording permission and about 20
milliseconds, which limits the precision. The last picture of every window is
saved. Look at them: a dialog over the document makes the numbers meaningless.
The results folder gets every sample as JSON and a summary in Markdown.
NotepadRR opens large files as read-only pages. With --full-edit it switches files
from 10 MiB on to full editing by itself, so that every editor holds the whole text.
Applications started this way may take the keyboard. With --idle the script
waits until nobody has used the keyboard or pointer for that many seconds.
With --calm it also waits while the Mac is busy with other work. A launch during
which somebody used the keyboard or the pointer, or other windows hid the window, is
marked as disturbed and left out of the tables and of the count of failures.
An editor that builds caches when it first runs pays for them at every launch here,
which nobody who uses it does. --keep names a folder below the home folder that
stays between the launches, for example "Library/Caches/Sublime Text".
"""
import argparse
import json
import os
from pathlib import Path
import plistlib
import re
import runpy
import shutil
import statistics
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
MIB = 1 << 20
write_fixture = runpy.run_path(str(ROOT / 'scripts/benchmark-open.py'))['write_fixture']
app_folder = runpy.run_path(str(ROOT / 'scripts/benchmark-startup.py'))['app_folder']
report = runpy.run_path(str(ROOT / 'scripts/benchmark-report.py'))


def idle_seconds():
    text = subprocess.run(['ioreg', '-c', 'IOHIDSystem', '-d', '4'],
                          capture_output=True, text=True, check=True).stdout
    return min(int(n) for n in re.findall(r'"HIDIdleTime" = (\d+)', text)) / 1e9


def busy(limit):
    """Whether other work on the Mac would slow a launch down."""
    return bool(limit) and os.getloadavg()[0] > limit


def install(app, folder):
    copy = folder / app.name
    subprocess.run(['ditto', '--noqtn', app, copy], check=True)
    path = copy / 'Contents/Info.plist'
    info = plistlib.loads(path.read_bytes())
    info['CFBundleIdentifier'] = f'test.benchmark-apps.{folder.name}.{len(list(folder.iterdir()))}'
    path.write_bytes(plistlib.dumps(info))
    subprocess.run(['codesign', '--force', '--deep', '--sign', '-', copy],
                   check=True, capture_output=True)
    return copy / 'Contents/MacOS' / info['CFBundleExecutable'], info


def forget(identifier):
    """Remove the settings a copy has left, so that every launch is a first one."""
    assert identifier.startswith('test.benchmark-apps.')
    subprocess.run(['defaults', 'delete', identifier], capture_output=True)
    # The service writes an emptied file back.
    (Path.home() / 'Library/Preferences' / f'{identifier}.plist').unlink(missing_ok=True)


def empty(home, keep, aside):
    """Start with a new home folder that has only the folders to keep."""
    shutil.rmtree(aside, ignore_errors=True)
    aside.mkdir()
    for index, folder in enumerate(keep):
        if (home / folder).is_dir():
            (home / folder).rename(aside / str(index))
    shutil.rmtree(home, ignore_errors=True)
    home.mkdir()
    for index, folder in enumerate(keep):
        if (aside / str(index)).is_dir():
            (home / folder).parent.mkdir(parents=True, exist_ok=True)
            (aside / str(index)).rename(home / folder)
    aside.rmdir()


FIELDS = [('window_ms', 'window on screen (ms)', 1), ('content_ms', 'contents shown (ms)', 1),
          ('cpu_ms', 'CPU until quiet (ms)', 1), ('peak_footprint', 'peak footprint (MiB)', MIB),
          ('footprint_1_s', 'footprint after 1 s (MiB)', MIB),
          ('footprint_5_s', 'footprint after 5 s (MiB)', MIB),
          ('footprint_30_s', 'footprint after 30 s (MiB)', MIB),
          ('footprint', 'footprint at the end (MiB)', MIB),
          ('idle_cpu_ms_per_s', 'idle CPU (ms per s)', 1)]


def measured(rows):
    return [f for f in FIELDS if any(f[0] in r for r in rows)]


def size(mib):
    return f'{mib:g} MiB' if mib else 'No document'


def show(rows, names, sizes):
    for mib in sizes:
        print(f'\n{size(mib)}, median (maximum)')
        for field, label, scale in measured(rows):
            cells = []
            for name in names:
                values = [r[field] / scale for r in rows if r['app'] == name and r['mib'] == mib]
                cells.append(f'{statistics.median(values):.1f} ({max(values):.1f})'
                             if values else 'failed')
            print(f'  {label:26}', '  '.join(f'{c:>22}' for c in cells))


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('apps', type=Path, nargs='+')
    parser.add_argument('--mib', type=float, nargs='+', default=[0, 1, 10, 100],
                        help='document sizes; 0 starts without a document')
    parser.add_argument('--runs', type=int, default=5)
    parser.add_argument('--settle', type=float, default=5,
                        help='seconds from the contents to the memory reading')
    parser.add_argument('--idle', type=float, default=0)
    parser.add_argument('--calm', type=float, default=0, metavar='LOAD',
                        help='wait while the load average of the last minute is above this')
    parser.add_argument('--full-edit', action='store_true',
                        help='NotepadRR loads the whole file, as the others always do')
    parser.add_argument('--seed', type=Path, metavar='FOLDER',
                        help='a folder whose contents go into the home folder of the other '
                             'applications before every launch, for example their settings')
    parser.add_argument('--keep', action='append', default=[], metavar='FOLDER',
                        help='a folder below the home folder of the other applications '
                             'that stays between the launches; repeat for more')
    args = parser.parse_args()
    for folder in args.keep:
        if Path(folder).is_absolute() or '..' in Path(folder).parts:
            parser.error(f'--keep takes a path below the home folder, got {folder}')
    target = ROOT / 'target'
    target.mkdir(exist_ok=True)
    dest = Path(tempfile.mkdtemp(prefix='app-results-', dir=target))
    print('Saving measurements in', dest, flush=True)
    rows, failures = [], []
    # A diagnostics build accepts only a folder with this prefix.
    with app_folder() as directory:
        base = Path(directory)
        watch = base / 'watch-app'
        subprocess.run(['xcrun', 'clang', '-O2', '-o', watch, ROOT / 'scripts/watch-app.c',
                        '-framework', 'ApplicationServices'], check=True)
        apps = {}
        for app in args.apps:
            executable, info = install(app.resolve(), base)
            apps[info['CFBundleName']] = (executable, info['CFBundleIdentifier'],
                                          info.get('CFBundleShortVersionString')
                                          or info.get('CFBundleVersion', 'unknown'))
        print({name: app[2] for name, app in apps.items()}, flush=True)
        environment = report['machine']() | {
            'builds': {app.stem: report['build'](app.resolve()) for app in args.apps},
            'options': {k: str(v) if isinstance(v, Path) else v
                        for k, v in vars(args).items() if k != 'apps'}}
        originals = {}
        for mib in filter(None, args.mib):
            originals[mib] = base / f'original-{mib:g}.log'
            write_fixture(originals[mib], mib)
        names = list(apps)
        for run in range(args.runs + 1):
            for mib in args.mib:
                switch = base / 'full-edit'
                switch.unlink(missing_ok=True)
                if args.full_edit and mib >= 10:
                    switch.touch()
                shift = run % len(names)
                for name in names[shift:] + names[:shift]:
                    while idle_seconds() < args.idle or busy(args.calm):
                        time.sleep(5)
                    home = base if apps[name][0].parents[2].name == 'NotepadRRCheck.app' \
                        else base / 'home'
                    if home == base:
                        shutil.rmtree(home / 'Library', ignore_errors=True)
                    else:
                        empty(home, args.keep, base / 'kept')
                        if args.seed:
                            shutil.copytree(args.seed, home, dirs_exist_ok=True)
                    # The first run only fills the caches.
                    settle = args.settle if run else 0
                    command = [watch, str(settle), home, apps[name][0]]
                    if mib:
                        document = base / 'document.log'
                        document.unlink(missing_ok=True)
                        subprocess.run(['cp', '-c', originals[mib], document], check=True)
                        command.append(document)
                    picture = dest / f'{name}-{mib:g}.png'
                    began = time.monotonic()
                    result = subprocess.run(command, capture_output=True, text=True,
                                            env=os.environ | {'NRR_WATCH_PICTURE': str(picture)})
                    # A key or the pointer moved while the application ran. A key meant for
                    # another window can close this one, and a pointer over it makes it draw.
                    disturbed = idle_seconds() < time.monotonic() - began
                    forget(apps[name][1])
                    if run == 0:
                        continue
                    row = {'app': name, 'version': apps[name][2], 'mib': mib, 'run': run,
                           'load': os.getloadavg()[0]}
                    if result.returncode:
                        row['error'] = result.stderr[-300:]
                    else:
                        row |= json.loads(result.stdout)
                    # Other windows hid this one, so the application stopped drawing.
                    if disturbed or row.pop('covered', False):
                        row['disturbed'] = True
                    (failures if result.returncode else rows).append(row)
                    pending = dest / 'samples.json.tmp'
                    pending.write_text(json.dumps({'environment': environment, 'samples': rows,
                                                   'failures': failures}, indent=1) + '\n')
                    pending.replace(dest / 'samples.json')
        kept = [r for r in rows if not r.get('disturbed')]
        failed = [f for f in failures if not f.get('disturbed')]
        left_out = len(rows) - len(kept) + len(failures) - len(failed)
        if left_out:
            print(left_out, 'launches are left out: the keyboard or the pointer was used, '
                  'or other windows hid the window')
        print(' ' * 28, '  '.join(f'{n:>22}' for n in names))
        show(kept, names, args.mib)
        sections = [(size(mib), report['table']([r for r in kept if r['mib'] == mib], 'app',
                                                names, measured(kept))) for mib in args.mib]
        if left_out:
            sections.append(('Left out', f'{left_out} launches during which the keyboard or the '
                             'pointer was used or other windows hid the window. They are in '
                             'samples.json with `disturbed`.\n'))
        (dest / 'summary.md').write_text(report['document'](
            'Application comparison', environment, sections, failed))
    if failed:
        raise SystemExit(f'{len(failed)} runs failed')


if __name__ == '__main__':
    main()
