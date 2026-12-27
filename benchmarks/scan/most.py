"""The lines that run most in one step, whatever the page's size. most.py <dir> <page-size> [how many]"""
import json, sys
from collections import defaultdict
sys.argv, args = [sys.argv[0], sys.argv[1], 'x', '0', '0'], sys.argv
at = defaultdict(int)
for f in json.load(open(f'{args[1]}/{args[2]}.cov.json'))['data'][0]['functions']:
    for r in f['regions']:
        if not r[5]: at[f['filenames'][0], r[0], r[1], r[2], r[3]] += r[4]
best = {}
for (file, line, *_), n in at.items():
    if n > best.get((file, line), 0) and 'scan_test' not in file: best[file, line] = n
print(f'\n== {args[2]}')
for (file, line), n in sorted(best.items(), key=lambda x: -x[1])[:int(args[3]) if len(args) > 3 else 25]:
    print(f"{n/10:9.1f}  {file.split('pool-5/')[-1]}:{line}  {open(file).read().split(chr(10))[line-1].strip()[:110]}")
