from pathlib import Path
import math,json,statistics,collections
b=Path(__file__).resolve().parents[1]/"benchmarks"
def load(file):
    return json.loads((b/file).read_text())
def stats(key,values):
    nums=sorted(v/1e6 for v in values)
    print(f"| {key} | {len(nums)} | {statistics.median(nums):.2f} | {nums[math.ceil(0.95*len(nums))-1]:.2f} |")
def trace(row,key):
    return [int(s.split()[1]) for s in row['trace'] if s.startswith(key+' ')]
def request(row,key):
    delta=trace(row,'entry_ns')[0]-row['request_ns']
    assert 0<=delta<row['process_ns']
    return delta+trace(row,key)[0]
print('| Interval | Runs | Median ms | p95 ms |\n|---|---:|---:|---:|')
for k in ('window','focus','insert','drawProxy'):
    rows=load('launch.json')
    assert all("retained" in r['trace'] for r in rows)
    stats('Process request to '+k,[request(r,k) for r in rows])
for k in ('newtab','switch'):
    stats(k+' to focus',trace(load('smoke.json'),k))
for file,rows in load('files.json').items():
    stats('Request to buffer ready, '+file,[request(r,'loaded') for r in rows])
proxy=collections.defaultdict(list)
for row in (b/'probe.txt').read_text().splitlines():
    k,v=row.split()
    if k in ('shell','plain','syntax'): mode=k
    elif k in ('window','input'): proxy[mode+' probe to '+k].append(int(v))
for k,vs in proxy.items():
    stats(k,vs)
if (b/'idle.json').exists():
    row=load('idle.json')['trace'][-1].split()
    if row[5]=='0':
        print(f"\nAfter 30 s settling and {float(row[1]):.1f} s sampling, CPU averaged {float(row[3]):.3f}% of one core. Final physical footprint was {int(row[7])/2**20:.2f} MiB.")
