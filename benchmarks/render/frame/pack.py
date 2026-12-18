"""Validate captures, then build a self-contained, anonymized viewer."""
from collections import Counter
from pathlib import Path
from statistics import median
import json
import sys

from PIL import Image, ImageChops

here = Path(__file__).resolve().parent
root = Path(sys.argv[1])


def read(key):
    return json.loads((root / (key + ".json")).read_text())


def difference(a, b, box):
    def crop(name):
        with Image.open(root / (name + ".png")) as im:
            assert im.size == (960, 714)
            return im.convert("RGB").crop(box)
    d = ImageChops.difference(crop(a), crop(b))
    return sum(d.convert("L").histogram()[1:]), d.getbbox()


def motion(key, moving):
    def count(box):
        return difference(key+"-a", key+"-b", box)[0]
    marker = count((0, 0, 960, 60))
    camera = count((0, 215, 960, 365))
    assert (marker > 200 if moving else marker == 0) and camera > 1000
    return [marker, camera]


stock, inst, stacks = read("stock"), read("instrument"), read("stacks")
assert stock["fixture"] == inst["fixture"] and stock["browser"] == inst["browser"]
assert stock["wasm"] != inst["wasm"]
evidence = dict(mixed=motion("stock", True), fixed=motion("stock-still", False),
                instrument=motion("instrument", True))
for t in ["0.15", "0.73"]:
    assert difference("instrument-all"+t, "instrument-skip"+t, (0, 0, 960, 714))[1] is None
assert difference("instrument-all0.15", "instrument-all0.73", (0, 0, 960, 714))[0] > 1000

runs = stock["runs"] + inst["runs"]
windows = []
for r in runs:
    n = r["phases"]["frame"]["n"]
    assert n >= 70 and r["schedules"]["render: update"]["n"] == n
    assert r["phases"]["encode"]["n"] == (0 if r["label"] == "fixed" else n)
    if r["label"] == "omit":
        assert abs(r["skipped"] - 4*n) <= 8
    windows.append(dict(label=r["label"], frames=n, times=r["times"], elapsed=r["elapsed"],
                        phases=r["phases"], skipped=r["skipped"], commands=r["commands"]))
    print(r["label"], n, round(r["phases"]["frame"]["total"]/n, 3),
          round(sum(r["times"].values())/n, 3))

trees = [r["tree"] for r in runs if r["label"] == "profile"]
assert len(trees) == 2
assert [[v[:2] for v in t] for t in trees].count([v[:2] for v in trees[0]]) == len(trees)
frames = sum(t[0][2] for t in trees)
timed = []
for rows in zip(*trees):
    parent, name = rows[0][:2]
    timed.append([parent, name, sum(r[3] for r in rows)/frames/1e6, sum(r[2] for r in rows)])
assert timed[0][1] == 'Worker entry' and len(timed) > 400
audit = next(r["tree"] for r in runs if r["label"] == "audit")
counts = Counter()
for _, name, calls, _ in audit:
    counts[name] += calls
assert counts["Same encoding"] == 78*counts["Worker entry"]
assert counts["Changed rectangle"] == counts["Worker entry"] and not counts["Changed encoding"]
assert sum(n for _, k, _, n in timed if k == "Timeline returned unchanged") == 2*frames
assert sum(n for _, k, _, n in timed if k == "No request or publication") == frames
assert set(stacks) == {"Engine worker", "Page", "Code model", "Thread tasks"}


def owners(rows):
    """Charge each exclusive slice once to the enclosing system or executor scope."""
    groups = {}
    stack = [("Worker and host", "Outside schedules")]
    own = [v for _, _, v, _ in rows]
    for i, (parent, name, v, _) in enumerate(rows):
        if parent:
            own[parent-1] -= v
        key = stack[parent]
        if name.startswith("Schedule "):
            key = ("Unattributed schedules", name)
        elif name in ("Check conditions and dispatch", "Apply deferred commands"):
            key = ("Executor", name)
        elif "::" in name:
            crate = name.lstrip("<").split("::")[0]
            key = ("Iron systems", name) if crate == "ironfell" else ("Bevy systems", crate)
        stack.append(key)
    for key, value in zip(stack[1:], own):
        group, crate = key
        groups.setdefault(group, Counter())[crate] += value
    out = []
    for group, items in groups.items():
        parent = len(out)+1
        out.append([0, group, sum(items.values()), 0])
        if len(items)>1:
            out.extend([parent, name, v, 0] for name, v in items.items())
    assert abs(sum(r[2] for r in out if not r[0])-rows[0][2]) < 1e-6
    return out


def gpu(samples):
    assert len(samples) > 60
    common = Counter(tuple((name, calls) for name, calls, *_ in r["data"]) for r in samples)
    layout, n = common.most_common(1)[0]
    assert n == len(samples)
    rows = []
    for col in zip(*(r["data"] for r in samples)):
        start, end = [median(r[i] for r in col) if all(r[i] is not None for r in col) else None
                      for i in [2, 3]]
        rows.append([*col[0][:2], start, end])
    return dict(n=n, rows=rows, span=median(max(v[3] or 0 for v in r["data"]) for r in samples),
                writes=median(r["calls"] for r in samples), bytes=median(r["total"] for r in samples))


result = dict(trees={"Frame": timed, "Owners": owners(timed), **stacks}, frames=frames, windows=windows, evidence=evidence,
              hashes=[stock["wasm"], inst["wasm"], stock["fixture"]], browser=stock["browser"],
              audit=counts["Worker entry"], gpu=[gpu(stock[k]) for k in ["gpu", "fixedGpu"]])
data = json.dumps(result, ensure_ascii=False, separators=(",", ":")).replace("</", "<\\/")
assert "/Users/" not in data and "http://" not in data
print(frames, len(timed), evidence)
(root/"summary.json").write_text(data)
if (here/"viewer.html").exists():
    Path(sys.argv[2]).write_text((here/"viewer.html").read_text().replace("/*CAPTURE*/null", data))
