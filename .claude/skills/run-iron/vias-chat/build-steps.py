"""Build steps.json and final-v200.xml for vias-chat.ts from the agent log of
the 2026-12-01 vias/polyimide-cable chat: the agent's applied edits, in order,
and the user's own changes between turns, reconstructed from the document
snapshots each model call was sent (a via drag leaves an override).

  python3 -I build-steps.py <main checkout>/.agents/agent-logs/2026-12-01.jsonl

Writes beside this file. The chat starts at 23:26 UTC (turn 64232d21).
"""
import json, re, sys, os
import xml.etree.ElementTree as ET

here = os.path.dirname(os.path.abspath(__file__))
records = [json.loads(l) for l in open(sys.argv[1])]
calls = [r for r in records if r['kind'] == 'call' and r['at'] > '2026-12-01T23']
blocks, raw = [], {}
for c in calls:
    for m in re.finditer(r'<(edit|revise)\b[^>]*>.*?</\1>', c.get('reply') or '', re.S):
        blocks.append(m.group(0))
    for msg in c['messages']:
        # The longest print of each version: a <look> prints only part.
        for d in re.finditer(r'<document version="(\d+)".*?</document>', msg['content'], re.S):
            v = int(d.group(1))
            if len(d.group(0)) > len(raw.get(v, '')): raw[v] = d.group(0)
snaps = {v: ET.fromstring(t) for v, t in raw.items()}
open(os.path.join(here, 'final-v200.xml'), 'w').write(raw[200])

A = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz"
def dec(i):
    n = 0
    for ch in i.lstrip('#'): n = n * 62 + A.index(ch)
    return n

def strip(xml):  # versions differ in the replay (padding, merged user steps)
    return re.sub(r'\s*expect-version="\d+"', '', xml)

def ops(xml):
    body = re.match(r'<edit[^>]*>(.*)</edit>', xml, re.S).group(1)
    root = ET.fromstring('<r>' + body.replace('&lt;', '&amp;lt;').replace('&gt;', '&amp;gt;') + '</r>')
    return root

def ids(v):
    return {e.get('id') for e in snaps[v].iter() if e.get('id')}
def first_new(a, b, ignore=()):
    new = [dec(i) for i in ids(b) - ids(a) - set(ignore)]
    return min(new) if new else None

steps = []
def agent(label, xml, pad=None):
    steps.append(dict(kind='agent', label=label, pad=pad, xml=strip(xml)))
def user(label, xml, pad=None):
    steps.append(dict(kind='user', label=label, pad=pad, xml=xml))

# Merged retries: the replay applies what the page applied after a <revise>.
m6 = blocks[6].replace('<set id="#~161/1A"', '<set id="#E/~161/1A"')
lines14 = re.findall(r'^\s*(<.*?/>)\s*$', blocks[14], re.M)
assert len(lines14) == 28, len(lines14)
on = re.search(r'<replace op="5">\s*(.*?)\s*</replace>', blocks[15], re.S).group(1)
m14 = '<edit>\n' + '\n'.join(lines14[:4] + ['<delete id="#1s"/>', on] + lines14[24:]) + '\n</edit>'

def overrides(v, drop=()):
    """{(repeat id, target, leaf): (override id, value)} in snapshot v."""
    out = {}
    def walk(e, rep):
        for c in e:
            if c.tag == 'override' and c.get('id') not in drop:
                out[(rep, c.get('target'), c.get('leaf'))] = (c.get('id'), c.get('value', '0'))
            walk(c, c.get('id') if c.tag == 'group' else rep)
    walk(snaps[v], None)
    return out

LEAF = {'let.value': 'value', 'transform2d.x': 'x', 'transform2d.y': 'y', 'transform2d.rot': 'rot',
        'transform2d.sx': 'sx', 'transform2d.sy': 'sy'}
def drags(label, a, b, drop=()):
    """The user's drags between snapshots a and b, as the overrides they left."""
    before, after = overrides(a, drop), overrides(b)
    new = sorted((k for k in after if k not in before), key=lambda k: dec(after[k][0]))
    changed = [k for k in after if k in before and after[k][1] != before[k][1]]
    gone = [k for k in before if k not in after]
    def setop(k):
        rep, target, leaf = k
        return f'<set id="{rep}/{target.lstrip("#")}" {LEAF[leaf]}="{after[k][1]}"/>'
    if changed or gone:
        user(f'{label}: drags', '<edit>\n' + '\n'.join([setop(k) for k in changed] + [f'<delete id="{before[k][0]}"/>' for k in gone]) + '\n</edit>')
    # Group new overrides by consecutive ids (one drag writes one or two leaves).
    run = []
    for k in new:
        n = dec(after[k][0])
        if run and n != dec(after[run[-1]][0]) + 1:
            user(f'{label}: drag', '<edit>\n' + '\n'.join(map(setop, run)) + '\n</edit>', after[run[0]][0]); run = []
        run.append(k)
    if run: user(f'{label}: drag', '<edit>\n' + '\n'.join(map(setop, run)) + '\n</edit>', after[run[0]][0])

def f(x): return x if x is not None else '0'
def path_xml(p, parent):
    c = p.find('contour'); pts = c.findall('point')
    P = [(float(f(q.get('x'))), float(f(q.get('y')))) for q in pts]
    I = [(float(f(q.get('ix'))), float(f(q.get('iy')))) for q in pts]
    O = [(float(f(q.get('ox'))), float(f(q.get('oy')))) for q in pts]
    d = f'M {P[0][0]:g} {P[0][1]:g}'
    for k in range(1, len(P)):
        if any(O[k-1]) or any(I[k]):
            d += f' C {P[k-1][0]+O[k-1][0]:g} {P[k-1][1]+O[k-1][1]:g} {P[k][0]+I[k][0]:g} {P[k][1]+I[k][1]:g} {P[k][0]:g} {P[k][1]:g}'
        else:
            d += f' L {P[k][0]:g} {P[k][1]:g}'
    attrs = ' '.join(f'{a}="{p.get(a)}"' for a in ('x', 'y', 'rot') if p.get(a))
    return f'<path in="{parent}" name="{p.get("name")}" {attrs} d="{d}" stroke.color="{p.get("stroke.color")}" stroke.width="{p.get("width")}"/>'

agent('turn 1: draw the pad array', blocks[0], first_new(1, 2))
agent('turn 1: fix the lattice', blocks[1])
agent('turn 1: enlarge the background', blocks[2])
agent('turn 2: two more rows', blocks[3], first_new(4, 5))
agent('turn 3: draggable ground vias', blocks[4], first_new(9, 10))
drags('user', 10, 28)
red = next(e for e in snaps[28][0] if e.get('id') == '#y')
user('user: red line', '<edit>\n' + path_xml(red, '#1') + '\n</edit>', '#y')
agent('turn 4: straight traces, rotatable vias', blocks[5], first_new(28, 29))
drags('user', 29, 39)
agent('turn 5: drop the stray move, test rotation', m6, first_new(39, 40))
agent('turn 5: drop the test rotation', blocks[8])
drags('user', 40, 54, drop=('#1T',))
user('user: widen the background', '<edit>\n<set id="#4" x="-76.4289" w="1567.29"/>\n</edit>')
agent('turn 6: wire the new pads', blocks[9], first_new(54, 55))
drags('user', 55, 89)
user('user: delete the red line', '<edit>\n<delete id="#y"/>\n</edit>')
agent('turn 7: adjustable neck length', blocks[10], first_new(89, 90))
drags('user', 90, 103)
agent('turn 8: distance callouts', blocks[12], first_new(103, 104))
agent('turn 9: via adjustments as stored state', blocks[13])
agent('turn 10: per-pad drags again', m14, '#2O')
agent('turn 10: restore angles and lengths', blocks[16], first_new(111, 113, ignore=('#2O', '#2P', '#2Q')))
drags('user', 113, 127)
agent('turn 11: regular pattern across the design', blocks[17], first_new(127, 128))
drags('user', 128, 135)
agent('turn 13: the 7-row variant', blocks[18], first_new(135, 136))
# The user's X marks: one X (two strokes) grouped, then copies.
groups = sorted((e for e in snaps[178][0] if e.get('name') == 'Group'), key=lambda e: dec(e.get('id')))
for g in groups:
    kids = list(g)
    gattrs = f'x="{g.get("x")}" y="{g.get("y")}"'
    if dec(g.get('id')) < dec(kids[0].get('id')):
        user('user: X mark', f'<edit>\n<group in="#1" id="$x" name="Group" {gattrs}>\n' + '\n'.join(path_xml(k, '$x') for k in kids).replace(' in="$x"', '') + '\n</group>\n</edit>', g.get('id'))
    else:  # drawn first, then grouped (Cmd+G)
        for k in kids:
            user('user: X stroke', '<edit>\n' + path_xml(k, '#1') + '\n</edit>', k.get('id'))
        user('user: group the X', f'<edit>\n<group in="#1" id="$x" name="Group" {gattrs}/>\n' + '\n'.join(f'<reparent id="{k.get("id")}" in="$x"/>' for k in kids) + '\n</edit>', g.get('id'))
agent('turn 14: delete the marked items, 67 µm traces', blocks[19], first_new(178, 179))
agent('turn 15: half-opacity striplines', blocks[20])
agent('turn 18: optimised via placement', blocks[21], '#6c')
agent('turn 18: sort_by instead of min', blocks[23])
agent('turn 19: flat top row', blocks[24], first_new(194, 195))
agent('turn 20: fix top row y', blocks[25])
agent('turn 21: mirror the bottom row', blocks[26])
agent('turn 22: ground vias at triangle centres', blocks[27])
agent('turn 24: no pad numbers or dashed rings', blocks[28])
agent('turn 25: same ground vias in the 5-row figure', blocks[29])

for s in steps:
    if isinstance(s['pad'], int): s['pad'] = '#' + ''.join(reversed([A[(s['pad'] // 62**k) % 62] for k in range(3) if s['pad'] >= 62**k])) if s['pad'] else None
json.dump(steps, open(os.path.join(here, 'steps.json'), 'w'), indent=1, ensure_ascii=False)
for s in steps: print(s['kind'], s['pad'], s['label'], len(s['xml']))
