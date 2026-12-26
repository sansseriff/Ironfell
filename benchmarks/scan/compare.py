"""Lines that ran more often on the larger page, by function. compare.py <dir> <page> <small> <large> [least extra runs a step]"""
import json, re, sys
from collections import defaultdict
dir, page, small, large = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4]); least = float(sys.argv[5]) if len(sys.argv) > 5 else 20
STEPS = 10
def read(n):
    at, fn = defaultdict(int), {}
    for f in json.load(open(f'{dir}/{page}-{n}.cov.json'))['data'][0]['functions']:
        file = f['filenames'][0]
        for l1, c1, l2, c2, count, fid, *_ in f['regions']:
            if fid: continue
            at[file, l1, c1, l2, c2] += count
        start = min(r[0] for r in f['regions']); fn.setdefault(file, set()).add((start, max(r[2] for r in f['regions'])))
    return at, fn
a, _ = read(small); b, fns = read(large)
text, out = {}, defaultdict(list)
def lines(file): return text.setdefault(file, open(file).read().split('\n'))
def owner(file, line):
    src = lines(file)
    for i in range(line - 1, -1, -1):
        m = re.match(r'^(\s*)(?:pub(?:\([^)]*\))? )?(?:const |unsafe |async )*fn (\w+)', src[i])
        if m and len(m[1]) <= 4: return m[2], i + 1
    return '?', 0
for k, n in b.items():
    d = (n - a.get(k, 0)) / STEPS
    if d >= least and 'scan_test' not in k[0]: out[(k[0],) + owner(k[0], k[1])].append((d, a.get(k, 0) / STEPS, n / STEPS, k[1]))
print(f'\n== {page} {small} -> {large}: functions with lines run at least {least:g} times more a step')
for (file, name, at), rs in sorted(out.items(), key=lambda x: -max(r[0] for r in x[1])):
    d, x, y, line = max(rs); print(f"{x:9.1f} {y:9.1f}  {file.split('pool-5/')[-1]}:{line} {name}  | {lines(file)[line-1].strip()[:90]}")
