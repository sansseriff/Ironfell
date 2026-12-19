"""Check the paired experiments and publish only counters and image differences."""
import json
from pathlib import Path
from statistics import median
import sys
from PIL import Image, ImageChops

root = Path(sys.argv[1])
names = ["normal", "split", "one", "learn", "material", "queue", "control", "fused", "stillBase", "stillSplit", "awake", "wake"]
data = {k: json.loads((root / (k + ".json")).read_text()) for k in names}
assert len({(d["browser"], d["fixture"]) for d in data.values()}) == 1
assert len({data[n]["wasm"] for n in names[:4]}) == 1


def pixels(a, b):
    def image(key):
        with Image.open(root / (key + ".png")) as im:
            assert im.size == (960, 714)
            return im.convert("RGB")
    diff = ImageChops.difference(image(a), image(b))
    values = [max(p) for p in diff.getdata() if max(p)]
    return [len(values), max(values, default=0)]


for name, capture in data.items():
    for row in capture["runs"]:
        assert row["n"] >= (60 if name in ("stillBase", "stillSplit", "wake") else 95) and all(v >= 0 for v in row["times"].values())
        label = row["label"]
        if name == "queue":
            assert abs(row["submitted"] - row["n"]) <= 3
            size = 1760 if label in ("single", "separate") else 0
            assert row["bytes"] == size * row["submitted"]
            assert pixels("queue-none", "queue-" + label) == [0, 0]
        elif name == "material":
            assert abs(row["full"] + row["hits"] - row["n"]) <= 3
            if label != "full":
                assert row["reasons"] == [0, 0, row["full"], 0, row["hits"]]
                assert (row["full"] == 0) == (label == "freezeColor")
        elif label == "split":
            assert row["overlay"] > 0 and row["encode"] == row["tiles"] == 0
        elif label in ("normal", "partition"):
            assert row["commands"] == 78 and row["tiles"] == 0 and row["encode"] > 0
        else:
            assert row["tiles"] > 0
    if "poses" in capture:
        for p in capture["poses"]:
            suffix = "-pose" + str(p["t"])
            paused = name in ("stillBase", "stillSplit", "wake")
            p["rgbDifference"] = pixels(("stillBase" if paused else "normal") + suffix, name + suffix)
            if paused:
                assert p["inactive"] > 0
            if name in ("fused", "awake", "wake"):
                assert p["encode"] == 0 and p["overlay"] > 0
            print(name, p)
            if name == "split":
                assert p["overlay"] > 0 and p["rgbDifference"][0] == 28
            elif name == "stillSplit":
                assert p["rgbDifference"][0] == (0 if p["t"] == 0.15 else 812)
            elif name in ("learn","one"):
                assert p["rgbDifference"][1] <= 2
            else:
                assert p["rgbDifference"] == [0, 0]
        if name != "stillSplit":
            assert pixels(name+"-pose0.15", name+"-pose0.73")[0] > (500 if paused else 1000)

for group in [["normal", "split"], ["learn"], ["one"], ["material"], ["queue"], ["control", "fused"], ["awake"]]:
    rows = [r for k in group for r in data[k]["runs"]]
    for label in dict.fromkeys(r["label"] for r in rows):
        subset = [r for r in rows if r["label"] == label]
        cpu = [sum(r["times"].values()) for r in subset]
        metrics = [cpu, [r["times"]["GPU"] for r in subset]]
        metrics += [[r.get(k, 0) for r in subset] for k in ("worker", "p95", "encode", "overlay", "render")]
        print(label, len(subset), *(round(median(xs), 3) for xs in metrics),
              "CPU range", round(min(cpu), 2), round(max(cpu), 2))

Path(sys.argv[2]).write_text(json.dumps(data, separators=(",", ":")).replace('},{"label"', '},\n{"label"') + "\n")
