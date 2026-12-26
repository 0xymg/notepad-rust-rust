#!/usr/bin/env python3
"""Tell the linker which functions run at launch and while a document opens.

The executable holds its code in the order of its object files. The functions of a
launch are spread over more than half of the pages of that code, and every page that
one of them touches stays in memory. Linked in the order from this script they share
a few hundred pages.

record runs a diagnostic bundle that counts the calls of its functions, a build with
-Cprofile-generate: three launches, then a 100 MiB and a 1 MiB document that are
opened, edited and undone. It writes the functions that ran and that are symbols of
BINARY, those of the launch first. BINARY is the executable as cargo names it. The
names contain a hash of the build. The bundle and BINARY therefore have to come from
the same folder, target and toolchain, and from the same features, which is why the
packager turns the diagnostics code on through NRR_DIAGNOSTICS. The windows stay
above others without taking the keyboard.

check fails unless the listed functions lie together in BINARY. tools names the
program that reads the counts, or fails before a long build if there is none.
"""
import argparse
import os
from pathlib import Path
import plistlib
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
REGISTER = ('/System/Library/Frameworks/CoreServices.framework/Frameworks/'
            'LaunchServices.framework/Support/lsregister')


def ran(text):
    """The functions with a count in the output of llvm-profdata show --counts."""
    counts, name = {}, None
    for line in text.splitlines():
        if line.startswith('  ') and not line.startswith('    ') and line.endswith(':'):
            name = line.strip()[:-1]
        elif name and line.startswith('    Block counts:'):
            most = max(map(int, re.findall(r'\d+', line)), default=0)
            if most:
                # A function that only its own file can call is listed as "file;name".
                # The linker knows every name with an underscore in front.
                symbol = '_' + name.rsplit(';', 1)[-1]
                counts[symbol] = max(most, counts.get(symbol, 0))
            name = None
    return counts


def arrange(groups, symbols):
    """One line for every counted symbol, the earlier groups and the busier functions first."""
    lines, seen = [], set()
    for counts in groups:
        fresh = [name for name in counts if name in symbols and name not in seen]
        lines += sorted(fresh, key=lambda name: (-counts[name], name))
        seen.update(fresh)
    return lines


def spread(table, start, end, names, page):
    """The pages the named functions lie on and the pages they would fill.

    table holds the address and name of every symbol in the code, which runs from
    start to end. A function ends where the next symbol begins.
    """
    table = sorted(table)
    touched, size = set(), 0
    for (address, name), (following, _) in zip(table, table[1:] + [(end, '')]):
        if name in names and following > address:
            size += following - address
            touched.update(range(address // page, (following - 1) // page + 1))
    return len(touched), -(-size // page)


def tool(*command, **options):
    """Run a program and return what it prints. Its own message explains a failure best."""
    try:
        return subprocess.run(command, check=True, capture_output=True, text=True,
                              **options).stdout
    except subprocess.CalledProcessError as error:
        raise SystemExit(f'{" ".join(map(str, command))} failed with status '
                         f'{error.returncode}:\n{error.stdout}{error.stderr}') from None
    except subprocess.TimeoutExpired:
        raise SystemExit(f'{" ".join(map(str, command))} did not end in time') from None


def profdata():
    """The reader of the counts. Only the one of the Rust toolchain is sure to know its format."""
    own = Path(tool('rustc', '--print', 'sysroot').strip()).glob('lib/rustlib/*/bin/llvm-profdata')
    return str(next(own, None) or tool('xcrun', '--find', 'llvm-profdata').strip())


def symbols(binary):
    return set(tool('nm', '-j', '-U', binary).split())


def layout(binary, names):
    match = re.search(r'sectname __text\n\s+segname __TEXT\n\s+addr (0x[0-9a-f]+)\n'
                      r'\s+size (0x[0-9a-f]+)', tool('otool', '-l', binary))
    start = int(match.group(1), 16)
    end = start + int(match.group(2), 16)
    table = [(int(address, 16), name) for address, name in
             re.findall(r'^([0-9a-f]{16}) \S (.+)$', tool('nm', '-n', binary), re.M)
             if start <= int(address, 16) < end]
    # Macs with Apple silicon use pages of 16 KiB, those with Intel 4 KiB.
    page = 4096 if 'x86_64' in tool('lipo', '-archs', binary) else 16384
    return spread(table, start, end, names, page)


def counts(folder, prefix):
    raw = sorted(folder.glob(f'{prefix}_*.profraw'))
    if not raw:
        raise SystemExit(f'The bundle counted nothing for {prefix}. '
                         'Build it with -Cprofile-generate.')
    merged = folder / f'{prefix}.profdata'
    tool(profdata(), 'merge', '-o', merged, *raw)
    return ran(tool(profdata(), 'show', '--all-functions', '--counts', merged))


def matching(launch, binary, known):
    """How many of the application's own functions of the launch the executable has.

    Their names change with the features, the target and the folder of a build, while
    those of the libraries mostly stay. Without them the list would look complete and
    leave out the application itself.
    """
    crate = binary.name.replace('-', '_')
    own = [name for name in launch if f'{len(crate)}{crate}' in name]
    return sum(name in known for name in own), len(own)


def record(bundle, binary, order):
    exe = bundle / 'Contents/MacOS' / bundle.stem
    (ROOT / 'target').mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='order-', dir=ROOT / 'target') as folder:
        folder = Path(folder)

        def environment(prefix):
            return dict(os.environ, LLVM_PROFILE_FILE=str(folder / f'{prefix}_%m_%p.profraw'))

        try:
            for _ in range(3):
                tool(exe, '--probe-quit', env=environment('launch'), timeout=120)
            for mib in ('100', '1'):
                run = subprocess.run([sys.executable, ROOT / 'scripts/benchmark-open.py',
                                      bundle, '--mib', mib, '--pairs', '1', '--quick'],
                                     env=environment('use'), capture_output=True, text=True)
                results = re.search(r'^Saving measurements in (.+)$', run.stdout, re.M)
                if results and Path(results.group(1)).name.startswith('open-results-'):
                    shutil.rmtree(results.group(1), ignore_errors=True)
                if run.returncode:
                    raise SystemExit(f'The {mib} MiB document failed:\n'
                                     f'{run.stdout}{run.stderr}')
        finally:
            # macOS remembers every application it has started, and its settings. The
            # copies that the benchmark makes write theirs under the same identifier.
            subprocess.run([REGISTER, '-u', bundle], capture_output=True)
            info = plistlib.loads((bundle / 'Contents/Info.plist').read_bytes())
            identifier = info['CFBundleIdentifier']
            # Never the settings of an installed application.
            if identifier.startswith('me.ymg.notepadrr.check.'):
                subprocess.run(['defaults', 'delete', identifier], capture_output=True)
                settings = Path.home() / 'Library/Preferences' / f'{identifier}.plist'
                settings.unlink(missing_ok=True)
        launch, use = counts(folder, 'launch'), counts(folder, 'use')
    known = symbols(binary)
    lines = arrange([launch, use], known)
    first = sum(name in launch for name in lines)
    print(f'{len(launch)} functions ran at launch and {len(use)} with a document. '
          f'{first} and {len(lines) - first} more are symbols of {binary.name}.')
    found, own = matching(launch, binary, known)
    if first < 1000 or 2 * found < own:
        raise SystemExit(f'{binary.name} has {found} of the {own} functions of the application '
                         'that ran at launch. Do the bundle and the executable come from '
                         'the same folder, target, features and toolchain?')
    order.write_text('\n'.join(lines) + '\n')


def check(binary, order):
    names = set(order.read_text().split())
    present = names & symbols(binary)
    on, least = layout(binary, present)
    print(f'{len(present)} of {len(names)} listed functions are in {binary.name}, '
          f'on {on} pages. Side by side they fill {least}.')
    if len(present) < 0.9 * len(names) or on > 1.2 * least + 8:
        raise SystemExit('The linker did not use the order file')


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest='command', required=True)
    commands.add_parser('tools', help='Fail early if the reader of the counts is missing')
    recorder = commands.add_parser('record', help='Run the bundle and write the order file')
    recorder.add_argument('bundle', type=Path)
    for command in (recorder, commands.add_parser('check', help='Check the linked executable')):
        command.add_argument('binary', type=Path)
        command.add_argument('order', type=Path)
    args = parser.parse_args()
    if args.command == 'tools':
        print(profdata())
    elif args.command == 'record':
        record(args.bundle.resolve(), args.binary, args.order)
    else:
        check(args.binary, args.order)


if __name__ == '__main__':
    main()
