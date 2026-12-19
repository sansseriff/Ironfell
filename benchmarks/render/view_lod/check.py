"""Export counters only after checking rendering, edits, zoom and picking."""

import json
import math
import sys
from pathlib import Path
from statistics import median

from PIL import Image, ImageChops

root = Path(sys.argv[1])
cpu_keys = ["main", "reverse", "sweep", "pulses"]
gpu_keys = ["forward", "backward", "steep"]
data = {
    k: json.loads((root / f"{k}.json").read_text())
    for k in cpu_keys + gpu_keys + ["poses", "paired"]
}
assert len({(d["browser"], d["fixture"], d["wasm"]) for d in data.values()}) == 1
assert all(
    d["count"] == 65536 and d["scale"] == 1 and d["pathFree"] for d in data.values()
)
assert data["sweep"]["zoomCommands"] == 90
layouts = ["fixed", "auto"]


def both(suffixes):
    return [layout + "-" + suffix for layout in layouts for suffix in suffixes]


motion = both(["smooth"])
updates = both(["smooth-1", "smooth-100"])
zoom = both(["smooth-0-2.5", "smooth-0-8", "smooth-0-16"])
pulse = both(["pulse"])
expected = {
    "main": (motion + updates) * 2,
    "reverse": zoom * 2,
    "sweep": motion * 2,
    "pulses": pulse * 2,
    "forward": motion + zoom,
    "backward": motion + zoom,
    "steep": pulse * 2,
}


def check(label, b, z):
    parts = label.split("-")
    layout = parts[0]
    auto = layout == "auto"
    dirty = int(parts[2]) if len(parts) > 2 else 0
    f = b[3]
    assert f > 0 and b[12] == 100 * f and b[8] > 0
    assert b[6] == b[1] == dirty * f and b[2] == 8 * b[1]
    assert b[10] == dirty * f * (5 if auto else 1)
    assert bool(b[9]) == bool(dirty) and b[13] == 0
    if z is not None:
        level = (
            next(i for i in (1, 2, 4, 8, 16) if i >= z)
            if auto
            else 16
            if layout == "fixed"
            else 0
        )
        assert b[14] == level * f, (label, b, z)
    elif auto:
        assert f < b[14] < 16 * f
    else:
        assert b[14] == 16 * f


for k, labels in expected.items():
    assert sorted(r["label"] for r in data[k]["runs"]) == sorted(labels)
cpu = {}
for k in cpu_keys:
    for r in data[k]["runs"]:
        label = r["label"]
        b = r["builds"]
        f = b[3]
        assert r["n"] >= 8 and abs(f - r["n"]) <= 5 and min(r["times"].values()) >= 0
        z = float(label.split("-")[3]) if label in zoom else None if k == "sweep" else 1
        check(label, b, z)
        s = r["setup"]
        assert s[13] > 0 and s[2] >= 100 * 65536 * 8
        if label not in updates:
            assert s[10] == 25600 * (5 if label.startswith("auto") else 1)
        key = label.replace("smooth", "sweep") if k == "sweep" else label
        cpu.setdefault(key, []).append(
            {
                "chromeMs": round(sum(r["times"].values()), 4),
                "workerMs": round(r["worker"], 4),
                "segments": round(b[8] / f, 2),
                "indexBytes": round(b[9] / f, 2),
                "prepareUs": round(b[11] / f, 2),
                "drawUs": round(b[7] / f, 2),
                "buildMs": s[13] / 1000,
                "setupIndexBytes": s[9] if label not in updates else None,
            }
        )
for label, rows in cpu.items():
    print(
        label,
        *(
            round(median(r[k] for r in rows), 3)
            for k in rows[0]
            if rows[0][k] is not None
        ),
    )
gpu = {}
for k in gpu_keys:
    for row in data[k]["runs"]:
        plot = []
        spans = []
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
            assert passes[-1][0] == "upscaling" and all(
                a is not None and b >= a for _, _, a, b in passes
            )
            traces = [p for p in passes if p[0] == "plot coverage"]
            assert len(traces) == 1 and traces[0][1] == 100
            plot.append(round(traces[0][3] - traces[0][2], 5))
            spans.append(
                round(max(p[3] for p in passes) - min(p[2] for p in passes), 5)
            )
        assert len(plot) >= 8
        row.update(plotMs=plot, spanMs=spans)
        gpu.setdefault(row["label"], []).append([median(plot), median(spans)])
for label, rows in gpu.items():
    print(label, rows)


paired = {}
assert [r["label"] for r in data["paired"]["runs"]] == motion + pulse
for row in data["paired"]["runs"]:
    label = row["label"]
    groups = {"learn": []} if label.startswith("fixed") else {"fine": [], "coarse": []}
    for sample in row.pop("passes"):
        passes = sample["data"]
        if not any(p[0] == "view texture convert" for p in passes):
            continue
        plot = [p for p in passes if p[0].startswith("levels ")]
        if not plot:
            assert any(p[0] == "plot coverage" for p in passes)
            continue
        assert len(plot) == 1 and plot[0][1] == 100
        name, _, a, b = plot[0]
        assert a is not None and b >= a
        groups[name.split()[1]].append(round(b - a, 5))
    for key, values in groups.items():
        assert len(values) >= 15, (label, key, len(values))
        print(label, key, len(values), median(values))
    paired[label] = groups


def image(label, i):
    with Image.open(root / f"poses-{label}-{i}.png") as im:
        assert im.size == (960, 714)
        return im.convert("RGB").crop((0, 0, 960, 192))


dx = 72 + 12 * math.sin(325 * math.sin(0.6) * 0.006)


def ink(im, z, index, y):
    x = round((816 * index / 65535 - 408) * z + 408 + dx)
    return any(
        g - r > 40 and b - r > 40
        for r, g, b in im.crop((x - 1, y - 1, x + 2, y + 2)).getdata()
    )


peak = {}
for source, scales in [
    ("smooth", [1, 2.5, 16]),
    ("quality", [1, 1.01, 2, 2.01, 4, 4.01, 8, 8.01, 16, 1]),
    ("pulse", [1, 2.5, 16]),
    ("smooth-100", [1, 2.5, 16, 1]),
]:
    for layout in ["raw", *layouts]:
        label = layout + "-" + source
        rows = [r for r in data["poses"]["checks"] if r["label"] == label]
        assert [r["z"] for r in rows] == scales
        for i, r in enumerate(rows):
            z = r["z"]
            assert r["picks"] == 10 and r["counts"][3] == 1
            check(label, r["counts"], z)
            im = image(label, i)
            if source == "quality":
                assert ink(im, z, 32768, 35) and ink(im, z, 32865, 75), (label, z)
                assert ink(im, z, 32921, 70) and ink(im, z, 32922, 42)
                # At 1× the gap is only 3.75 px wide. The adjacent pixels
                # can contain antialiased caps, so test the center pixel.
                center = int((816 * 33250 / 65535 - 408) * z + 408 + dx)
                r0, g0, b0 = im.getpixel((center, 55))
                assert g0 - r0 < 40 and b0 - r0 < 40
                if i == 9:
                    assert not ImageChops.difference(im, image(label, 0)).getbbox()
            if layout == "raw":
                continue
            diff = ImageChops.difference(im, image("raw-" + source, i))
            err = max(hi for _, hi in diff.getextrema())
            peak[f"{label}-{i}"] = err
            assert err <= 16, (label, z, err)
            if z > 8 and layout == "auto":
                assert not ImageChops.difference(
                    im, image("fixed-" + source, i)
                ).getbbox()
print(
    "Peak",
    max(peak.values()),
    "picks",
    sum(r["picks"] for r in data["poses"]["checks"]),
)
Path(sys.argv[2]).write_text(
    json.dumps(
        {"paired": paired, "cpu": cpu, "gpu": gpu, "peak": peak, "captures": data},
        separators=(",", ":"),
    ).replace('},{"scene"', '},\n{"scene"')
    + "\n"
)
