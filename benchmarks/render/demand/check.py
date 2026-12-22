"""Check retained reuse, bounded drawing and first-frame fallback."""

import json
import sys
from pathlib import Path
from statistics import median

from PIL import Image, ImageChops

root = Path(sys.argv[1])
data = {
    k: json.loads((root / f"{k}.json").read_text())
    for k in ("main", "sweep", "pulses", "gpu", "poses")
}
assert len({(d["browser"], d["fixture"], d["wasm"]) for d in data.values()}) == 1
assert all(
    d["pathFree"] and d["scale"] == 1 and d["count"] == 65536 for d in data.values()
)
assert data["sweep"]["zoomCommands"] == 90
layouts = ["fixed", "auto", "lazy"]


def both(suffix):
    return [x + "-" + suffix for x in layouts]


plain = both("smooth")
pulse = both("pulse")
expected = {
    "main": plain + both("smooth-1") + both("smooth-100"),
    "sweep": plain,
    "pulses": pulse,
    "gpu": plain + pulse,
}
metrics = {}
for name, labels in expected.items():
    rows = data[name]["runs"]
    assert sorted(r["label"] for r in rows) == sorted(labels * 2)
    for r in rows:
        label = r["label"]
        key = label.replace("smooth", "sweep") if name == "sweep" else label
        out = metrics.setdefault(key, {"cpu": [], "gpu": []})
        if name == "gpu":
            values = []
            for sample in r.pop("passes"):
                passes = sample["data"]
                if not any(p[0] == "view texture convert" for p in passes):
                    continue
                plots = [p for p in passes if p[0] == "plot coverage"]
                assert len(plots) == 1 and plots[0][1] == 100
                _, _, a, b = plots[0]
                assert a is not None and b >= a
                values.append(round(b - a, 5))
            assert len(values) >= 10
            r["plotMs"] = values
            out["gpu"].append(median(values))
            continue
        mode, _, *changes = label.split("-")
        edits = int(changes[0]) if changes else 0
        b = r["builds"]
        f = b[3]
        assert f > 15 and abs(r["n"] - f) <= 5 and min(r["times"].values()) >= 0
        assert b[12] == 100 * f and b[8] > 0
        assert b[1] == b[6] == edits * f and b[2] == 8 * b[1]
        assert b[10] == edits * f * (5 if mode == "auto" else 1) + 256 * b[15] + b[16]
        s = r["setup"]
        assert s[2] >= 100 * 65536 * 8 and s[13] > 0
        if not edits:
            assert s[10] == 25600 * {"fixed": 1, "auto": 5, "lazy": 2}[mode], s
        if mode != "lazy":
            assert not any(b[15:18])
        if name != "sweep":
            assert not b[15]
            assert b[14] == (1600 if mode == "fixed" else 100) * f or b[17] > 0
            if not edits:
                assert not b[9] and not b[17]
        elif mode == "lazy":
            assert b[15] and b[17]
        out["cpu"].append(
            {
                "chromeMs": round(sum(r["times"].values()), 4),
                "workerMs": round(r["worker"], 4),
                "prepareUs": round(b[11] / f, 2),
                "indexBytes": round(b[9] / f, 1),
                "segments": round(b[8] / f, 1),
                "setupIndexBytes": s[9],
                "setupIndexMs": s[13] / 1000,
                "setupRefineMs": s[18] / 1000,
                "setupFallbackPasses": s[19],
                "fallbackPct": round(b[17] / f, 3),
                "newLevels": b[15],
                "overBudget": b[20],
            }
        )
for k, v in metrics.items():
    print(
        k,
        *(round(median(r[key] for r in v["cpu"]), 3) for key in v["cpu"][0]),
        v["gpu"],
    )
for labels in [plain, pulse]:
    assert len({r["segments"] for k in labels[1:] for r in metrics[k]["cpu"]}) == 1


def image(label, name):
    with Image.open(root / f"poses-{label}-{name}.png") as im:
        assert im.size == (960, 714)
        return im.convert("RGB").crop((0, 0, 960, 192))


checks = data["poses"]["checks"]
assert len(checks) == 27
poses = {}
for row in checks:
    label, name, frames = row["label"], row["name"], row["frames"]
    mode, source = label.split("-")
    assert row["picks"] == 5 and len(frames) < 120 and frames[-1][17] == 0
    for b in frames:
        assert b[3] == 1 and b[12] == 100 and b[1] == b[6] == row["edits"]
        assert b[10] == b[1] * (5 if mode == "auto" else 1) + 256 * b[15] + b[16]
    if mode != "lazy":
        continue
    built = sum(b[15] for b in frames)
    repaired = sum(b[16] for b in frames)
    assert built == (100 if name in ("overview", "detail") else 0)
    assert repaired == (800 if name in ("return", "detailAgain") else 0)
    if name in ("warm", "final"):
        assert len(frames) == 1 and frames[0][9] == 0
    assert frames[-1][14] == 100 * {1: 1, 2.5: 4, 16: 16}[row["z"]]
    assert not ImageChops.difference(
        image(label, name), image("auto-" + source, name)
    ).getbbox(), name
    diffs = []
    for suffix in [""] if name == "edit" else ["-first", ""]:
        d = ImageChops.difference(
            image(label, name + suffix), image("raw-" + source, name + suffix)
        )
        diffs.append(max(v for _, v in d.getextrema()))
    assert max(diffs) <= 16, (label, name, diffs)
    entry = {
        "passes": len(frames),
        "built": built,
        "repaired": repaired,
        "fallbackFirst": frames[0][17],
        "maxRefineUs": max(b[18] for b in frames),
        "totalRefineUs": sum(b[18] for b in frames),
        "overBudget": sum(b[20] for b in frames),
        "peak": diffs,
    }
    poses[label + "-" + name] = entry
    print(label, name, entry)
assert ImageChops.difference(
    image("lazy-smooth", "overview"), image("lazy-smooth", "return")
).getbbox()
Path(sys.argv[2]).write_text(
    json.dumps(
        {"metrics": metrics, "poses": poses, "captures": data}, separators=(",", ":")
    ).replace('},{"scene"', '},\n{"scene"')
    + "\n"
)
