"""Where a step's time went, from macOS `sample`: by our own function, with what it called in Rust's library. sampled.py <file> [least percent]"""
import re, subprocess, sys
from collections import Counter
least = float(sys.argv[2]) if len(sys.argv) > 2 else 2
stack, own, incl, total = [], Counter(), Counter(), 0
ours = re.compile(r'(?:<)?(?:iron_\w+|_R\w*iron)')
name = lambda s: re.sub(r'::h[0-9a-f]{16}$', '', s)
rows = []
text = subprocess.run(['/Library/Developer/CommandLineTools/usr/bin/c++filt'], stdin=open(sys.argv[1]), capture_output=True, text=True).stdout
for l in text.split('\n'):
    if l.startswith('Total number'): break
    m = re.match(r'^    ([ +!:|]*)(\d+) (.+?)  \(in ([^)]+)\)(.*)$', l)
    if m: rows.append((len(m[1]), int(m[2]), name(m[3]), m[5].strip()))
for i, (d, n, f, at) in enumerate(rows):
    while stack and stack[-1][0] >= d: stack.pop()
    stack.append((d, f, at))
    if not any('one_change' in s[1] for s in stack): continue
    if 'one_change' in f: total = max(total, n)
    kids = 0
    for d2, n2, *_ in rows[i + 1:]:
        if d2 <= d: break
        if d2 == d + 2: kids += n2
    for g in {s[1] for s in stack}: incl[g] += 0
    leaf = n - kids
    if leaf <= 0: continue
    for g in {s[1] for s in stack}: incl[g] += leaf
    mine = [s for s in stack if 'iron' in s[1] and 'core::' not in s[1][:8] and 'alloc::' not in s[1][:9]]
    if mine:
        s = mine[-1]; src = re.search(r'(\S+\.rs:\d+)', s[2]); own[s[1][:90], src[1] if src else '', stack[-1][1][:70] if stack[-1] is not s else '(itself)'] += leaf
print(f'\n== {sys.argv[1]}: {total} samples')
for (f, src, lib), n in own.most_common(45):
    if 100 * n / total >= least: print(f'{100*n/total:5.1f}%  {f}  {src}  -> {lib}')
print('-- all it called included')
for f, n in incl.most_common(60):
    if 'iron' in f and 100 * n / total >= 4: print(f'{100*n/total:5.1f}%  {f[:110]}')
