"""Shared by the benchmark scripts: where a measurement was made, and tables in Markdown."""
import math
import platform
import plistlib
import statistics
import subprocess

MIB = 1 << 20


def machine():
    """What it takes to repeat a measurement. Nothing here names the user."""
    def read(name):
        return subprocess.run(['sysctl', '-n', name], capture_output=True, text=True,
                              check=True).stdout.strip()
    return {'chip': read('machdep.cpu.brand_string'), 'model': read('hw.model'),
            'memory_gib': int(read('hw.memsize')) >> 30, 'macos': platform.mac_ver()[0]}


def build(bundle):
    """The version of an application and, for a diagnostics build, its commit."""
    info = plistlib.loads((bundle / 'Contents/Info.plist').read_bytes())
    version = info.get('NRRReleaseVersion') or info.get('CFBundleShortVersionString')
    return {'version': version or info.get('CFBundleVersion', 'unknown'),
            **({'commit': info['NRRCommit']} if 'NRRCommit' in info else {})}


def percentile(values, share):
    """By nearest rank, so the result is one of the measured values."""
    return sorted(values)[math.ceil(share * len(values)) - 1]


def table(rows, column, names, fields):
    """One line for each (field, label, divisor), with the median, the 95th percentile
    and the range of every build or application named in a column."""
    lines = ['| Measurement |' + ''.join(f' {n} p50 | p95 | min | max |' for n in names),
             '| --- |' + ' ---: |' * 4 * len(names)]
    for field, label, divisor in fields:
        cells = []
        for name in names:
            values = [r[field] for r in rows if r[column] == name and r.get(field) is not None]
            if not values:
                cells += ['', '', '', '']
            elif isinstance(values[0], bool):
                cells += [f'{sum(values)}/{len(values)}', '', '', '']
            else:
                points = (statistics.median(values), percentile(values, .95),
                          min(values), max(values))
                cells += [f'{p / divisor:.2f}' for p in points]
        lines.append(f'| {label} | ' + ' | '.join(cells) + ' |')
    return '\n'.join(lines)


def document(title, environment, sections, failures):
    """The sections are pairs of a heading and a table."""
    def plain(value):
        if isinstance(value, dict):
            return ', '.join(k if v is True else f'{k} {plain(v)}' for k, v in value.items())
        return ' '.join(map(str, value)) if isinstance(value, list) else str(value)
    lines = [f'# {title}', '']
    lines += [f'- {key}: {plain(value)}' for key, value in environment.items()]
    for heading, text in sections:
        lines += ['', f'## {heading}', '', text]
    lines += ['', f'Failures: {len(failures)}']
    return '\n'.join(lines) + '\n'
