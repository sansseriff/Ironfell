"""Validate every timing window and export measurements without fixture data."""

import json
import sys
from pathlib import Path
from statistics import median

from PIL import Image, ImageChops

root = Path(sys.argv[1])
data = {
    k: json.loads((root / (k + ".json")).read_text())
    for k in ("main", "reverse", "repeat", "timers", "poses")
}
assert len({(d["fixture"], d["browser"], d["wasm"]) for d in data.values()}) == 1
assert all(
    d["count"] == 65536 and d["scale"] == 1 and d["pathFree"] for d in data.values()
)
layouts = ("repair", "cpu", "gpu")
labels = [
    f"{layout}-{n}{suffix}"
    for n in (10, 50, 100)
    for suffix in ("", "-live")
    for layout in layouts
]
summary = {}
for name in ("main", "reverse", "repeat", "timers"):
    runs = data[name]["runs"]
    if name == "repeat":
        assert sorted(r["label"] for r in runs) == sorted(
            2 * (labels[9:12] + labels[15:])
        )
    else:
        assert [r["label"] for r in runs] == (
            labels[::-1] if name == "reverse" else labels
        )
    for row in runs:
        label = row["label"]
        layout, count, *suffix = label.split("-")
        n = int(count)
        draws = n * (256 if layout == "repair" else 1)
        gather = layout == "gpu" and bool(suffix)
        out = summary.setdefault(label, {"draws": draws, "windows": []})
        if name == "timers":
            spans, coverage, compute = [], [], []
            for sample in row.pop("passes"):
                passes = sample["data"]
                if not any(p[0] == "view texture convert" for p in passes):
                    continue
                passes = passes[
                    next(
                        i
                        for i, p in enumerate(passes)
                        if p[0] == "early_mesh_preprocessing"
                    ) :
                ]
                assert passes[-1][0] == "upscaling"
                assert all(a is not None and b >= a for _, _, a, b in passes)
                plot = [p for p in passes if p[0] == "plot coverage"]
                work = [p for p in passes if p[0] == "series gather"]
                assert [p[1] for p in plot] == [draws], label
                assert [p[1] for p in work] == ([1] if gather else [])
                spans.append(
                    round(max(p[3] for p in passes) - min(p[2] for p in passes), 5)
                )
                coverage.append(round(plot[0][3] - plot[0][2], 5))
                compute.append(round(sum(p[3] - p[2] for p in work), 5))
            assert len(spans) >= 15, (label, len(spans))
            row.update(span=spans, coverage=coverage, compute=compute)
            out.update(
                spanMs=median(spans),
                coverageMs=median(coverage),
                gatherMs=median(compute),
            )
            continue
        b = row["builds"]
        frames = b[3]
        assert (
            row["n"] >= 35
            and abs(row["n"] - frames) <= 5
            and min(row["times"].values()) >= 0
        )
        assert b[12] == frames * draws and b[4] == frames
        assert b[1] == b[6] == b[10] == (n * frames if suffix else 0)
        assert b[2] == 8 * b[1] and bool(b[9]) == bool(suffix)
        assert b[13] == (8 * frames * n if gather else 0) and b[14] == frames * gather
        out["windows"].append(
            {
                "cpuMs": round(sum(row["times"].values()), 3),
                "workerMs": round(row["worker"], 3),
                "gpuProcessMs": round(row["times"]["GPU"], 3),
                "recordUs": round(b[7] / frames, 2),
                "prepareUs": round(b[11] / frames, 2),
                "bytes": round((b[2] + b[9] + b[13]) / frames),
            }
        )
for label, out in summary.items():
    print(
        label,
        *(round(median(w[k] for w in out["windows"]), 3) for k in out["windows"][0]),
        out["spanMs"],
        out["coverageMs"],
    )


def image(key):
    with Image.open(root / f"{key}.png") as im:
        assert im.size == (960, 714)
        return im.convert("RGB")


motion = {}
for label in labels[9:12] + labels[15:]:
    key = "repeat-all" + label
    diff = ImageChops.difference(image(key + "a"), image(key + "b"))
    motion[label] = [
        sum(diff.crop((0, y, 960, z)).convert("L").histogram()[1:])
        for y, z in ((0, 192), (215, 365))
    ]
    assert min(motion[label]) > 100
assert len(data["poses"]["checks"]) == 18
for row in data["poses"]["checks"]:
    layout, count = row["key"].split("-")
    b = row["counts"]
    assert b[3] == 1 and b[1] == b[10] == int(count), row
    assert b[12] == summary[row["key"] + "-live"]["draws"]
    a = image(f"poses-{row['key']}-{row['t']}")
    ref = image(f"poses-cpu-{count}-{row['t']}")
    assert not ImageChops.difference(a, ref).getbbox(), row
for count in (10, 50, 100):
    diff = ImageChops.difference(
        image(f"poses-cpu-{count}-0.12"), image(f"poses-cpu-{count}-0.33")
    )
    assert diff.crop((60, 32, 900, 150)).getbbox()
Path(sys.argv[2]).write_text(
    json.dumps(
        {"summary": summary, "motion": motion, "captures": data}, separators=(",", ":")
    ).replace('},{"scene"', '},\n{"scene"')
    + "\n"
)
