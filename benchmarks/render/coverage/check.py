"""Check dispatch, motion, equivalence, cost and counter invariants."""

import json
import sys
from pathlib import Path
from statistics import median

from PIL import Image, ImageChops

root = Path(sys.argv[1])


def load(name):
    return json.loads((root / (name + ".json")).read_text())


area = load("area")
data = {
    k: load(k) for k in ("main", "reverse", "forward", "backward", "poses", "cycle")
}
assert len({(d["fixture"], d["wasm"], d["browser"]) for d in data.values()}) == 1
assert all(
    d["count"] == 65536 and d["scale"] == 1 and d["pathFree"] for d in data.values()
)
sparse = ["cpu-100-" + s for s in ("base", "one", "ten", "live")] + [
    "gpu-100-" + s for s in ("base", "one", "all", "ten", "live")
]
geometry = [
    "base",
    "two",
    "four",
    "clip1",
    "clip2",
    "clip4",
    "tight",
    "wide",
    "stack",
    "spread",
]
labels = sparse + ["cpu-100-" + s for s in geometry[1:]]


def config(label):
    layout, count, mode = label.split("-")
    assert count == "100"
    dirty = {"one": 1, "all": 1, "ten": 10, "live": 100}.get(mode, 0)
    groups = (100 if mode == "all" else dirty) if layout == "gpu" else 0
    return layout, mode, dirty, groups


def validate(label, b):
    layout, mode, dirty, groups = config(label)
    frames = b[3]
    assert b[12] == 100 * frames and frames > 0
    assert b[0] == groups * frames and b[14] == bool(groups) * frames
    assert b[1] == b[6] == b[10] == dirty * frames and b[2] == 8 * b[1]
    assert bool(b[9]) == bool(dirty)
    assert b[13] == (
        8 * dirty + (4 * dirty if mode in ("one", "ten") else 0)
    ) * frames * bool(groups)
    if not dirty and layout == "cpu" and mode not in ("stack", "spread"):
        mul = {"two": 2, "four": 4, "clip2": 2, "clip4": 4}.get(mode, 1)
        assert b[8] == area["segments"] * frames * mul


cpu = {label: [] for label in sparse}
for key in ("main", "reverse"):
    rows = data[key]["runs"]
    assert sorted(r["label"] for r in rows) == sorted(sparse * 2)
    for row in rows:
        b = row["builds"]
        label = row["label"]
        validate(label, b)
        f = b[3]
        assert (
            row["n"] > 35 and abs(row["n"] - f) <= 5 and min(row["times"].values()) >= 0
        )
        cpu[label].append(
            [
                round(sum(row["times"].values()), 4),
                round(row["worker"], 4),
                round(b[11] / f, 2),
                round((b[2] + b[9] + b[13]) / f, 1),
            ]
        )
for label, rows in cpu.items():
    print(label, *[round(median(v), 3) for v in zip(*rows)])
gpu = {}
for key in ("forward", "backward", "cycle"):
    rows = data[key]["runs"]
    assert sorted(r["label"] for r in rows) == sorted(
        labels if key != "cycle" else ["cpu-100-base", "cpu-100-stack"]
    )
    result = {}
    for row in rows:
        label = row["label"]
        groups = config(label)[3]
        for sample in row.pop("passes"):
            passes = sample["data"]
            if not any(p[0] == "view texture convert" for p in passes):
                continue
            plot = [
                p
                for p in passes
                if p[0] == "plot coverage" or p[0].startswith("coverage ")
            ]
            assert len(plot) == 1 and plot[0][1] == 100
            work = [p for p in passes if p[0] == "series gather"]
            assert [p[1] for p in work] == ([groups] if groups else [])
            name, _, a, b = plot[0]
            assert a is not None and b >= a
            variant = name.split()[1] if key == "cycle" else label
            result.setdefault(variant, []).append(
                [round(b - a, 5), round(sum(p[3] - p[2] for p in work), 5)]
            )
    assert sorted(result) == sorted(geometry if key == "cycle" else labels)
    assert min(map(len, result.values())) >= 15
    gpu[key] = result
for label in labels:
    mode = label.split("-")[-1]
    print(
        label,
        *[
            round(median(p[0] for p in gpu[k][label]), 3)
            for k in ("forward", "backward")
        ],
        round(median(p[0] for p in gpu["cycle"][mode]), 3)
        if mode in geometry and label.startswith("cpu")
        else "-",
    )
checks = data["poses"]["checks"]
assert sorted(r["label"] for r in checks) == sorted(labels * 2)


def image(label, t):
    with Image.open(root / f"poses-{label}-{t}.png") as im:
        assert im.size == (960, 714)
        return im.convert("RGB")


peak = {}
for r in checks:
    label, t, b = r["label"], r["t"], r["counts"]
    assert b[3] == 1
    validate(label, b)
    layout, mode, dirty, groups = config(label)
    if mode in ("spread", "stack"):
        continue
    ref = "cpu-100-" + (
        "one"
        if mode == "all"
        else mode
        if dirty
        else "clip1"
        if mode.startswith("clip")
        else "base"
    )
    if label == ref:
        continue
    diff = ImageChops.difference(image(label, t), image(ref, t))
    error = max(hi for _, hi in diff.getextrema())
    peak[f"{label}-{t}"] = error
    assert error <= (2 if mode in ("two", "four") else 0), (label, t, error)
visible = []
for t in (0.12, 0.33):

    def segments(label, t=t):
        return next(
            r["counts"][8]
            for r in checks
            if r["label"] == "cpu-100-" + label and r["t"] == t
        )

    assert segments("stack") == segments("spread") > 0

    def difference(a, b, t=t):
        d = ImageChops.difference(image("cpu-100-" + a, t), image("cpu-100-" + b, t))
        return sum(d.crop((60, 30, 900, 150)).convert("L").histogram()[1:])

    assert difference("stack", "spread") > 1000 and difference("base", "clip1") > 1000
    # Shared max coverage can completely hide one edit at a given phase.
    visible.append(difference("base", "one"))
    assert difference("base", "ten") > 0 and difference("base", "live") > 0
assert max(visible) > 0
print("peak", peak)
Path(sys.argv[2]).write_text(
    json.dumps(
        {
            "oneEditChangedPixels": visible,
            "area": area,
            "cpu": cpu,
            "gpu": gpu,
            "peak": peak,
            "captures": data,
        },
        separators=(",", ":"),
    ).replace('},{"scene"', '},\n{"scene"')
    + "\n"
)
