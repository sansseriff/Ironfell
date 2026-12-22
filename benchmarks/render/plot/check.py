"""Validate warmed runs and settled output. No fixture data or screenshots exported."""
import json
from pathlib import Path
from statistics import median
import sys
from PIL import Image, ImageChops

root = Path(sys.argv[1])
cases = ("base", "shared", "bands", "shift", "resident")
data = {name: json.loads((root / (name + ".json")).read_text())
        for name in ("A", "B", "dense", "reverse", "poses", "stock")}
assert len({(x["fixture"], x["browser"]) for x in data.values()}) == 1
assert len({data[x]["wasm"] for x in ("A", "B", "dense", "reverse", "poses")}) == 1
assert data["stock"]["wasm"] != data["poses"]["wasm"]


def image(name):
    with Image.open(root / (name + ".png")) as im:
        assert im.size == (960, 714)
        return im.convert("RGB")


def diff(a, b):
    return ImageChops.difference(image(a), image(b))


def count(delta, top, bottom):
    return sum(delta.crop((0, top, 960, bottom)).convert("L").histogram()[1:])


evidence = {}
for scene in ("all", "cursor", "pixel"):
    for mode in cases:
        key = "A-" + scene + mode
        d = diff(key+"a", key+"b")
        plot, camera = count(d, 0, 192), count(d, 215, 365)
        assert min(plot, camera) > 100, (key, plot, camera)
        evidence[key] = [plot, camera]

comparisons = {}
for run, mode in [("poses", m) for m in cases] + [("reverse","resident")]:
    checks = [r for r in data[run]["checks"] if r["mode"] == mode]
    assert len(checks) == 7 and checks[5]["selected"]
    if mode in ("bands", "shift", "resident"):
        assert checks[2]["builds"][:5] == [0,0,0,0,1]
        assert checks[6]["builds"][:5] == [0,0,1,0,0]
    if mode in ("shift", "resident"):
        assert checks[4]["builds"][:5] == [0]*5
        assert checks[4]["builds"][5] and checks[4]["inactive"]
    for suffix in ("0","1","2","3","4","selected","edit"):
        key = run+"-"+mode+suffix
        reference = "stock-base" if run=="poses" else "reverse-base"
        d = diff(reference+suffix, key)
        # The floating settings button's status dot disappears after the
        # first selection. It sits outside the data rectangle.
        dot = d.crop((942,12,948,18))
        d.paste((0,0,0), (942,12,948,18))
        peaks = [max(px) for px in d.getdata() if max(px)]
        comparisons[key] = [len(peaks), max(peaks, default=0), sum(max(p)>0 for p in dot.getdata())]
        print(key, comparisons[key])
        assert comparisons[key][1] <= 2, (key, d.getbbox())
assert any(x.get("selected") for x in data["stock"]["checks"])
assert count(diff("stock-base1", "stock-base2"), 0, 192)>500
assert count(diff("stock-base4", "stock-baseedit"), 0, 192)>2000

for names, expected in [(("A","B"),4), (("dense","reverse"),4), (("stock",),2)]:
    rows = [r for name in names for r in data[name]["runs"]]
    modes = cases if "A" in names else ("base","resident") if "dense" in names else ("base",)
    for scene in ("all","cursor","pixel"):
        for mode in modes:
            window = [r for r in rows if (r["scene"],r["label"]) == (scene,mode)]
            assert len(window) == expected
            for r in window:
                assert r["n"] > 35 and min(r["times"].values()) >= 0
                if "stock" in names:
                    continue
                assert r["area"] == 960 * 192
                builds = r["builds"]
                assert abs(builds[5]-r["n"]) <= 4
                if mode == "base":
                    assert not any(builds[:5])
                elif mode == "shared":
                    assert builds[0] and not any(builds[1:5])
                elif scene == "cursor":
                    assert not any(builds[:4]) and builds[4]
                elif scene == "pixel" and mode in ("shift","resident"):
                    assert not any(builds[:5])
                else:
                    assert builds[1] == 0 and all(builds[i] for i in (0,2,3,4))
            metrics = [[sum(r["times"].values()) for r in window],
                       [r["times"]["GPU"] for r in window]]
            metrics += [[r[k] for r in window] for k in ("worker","p95","encode","list")]
            print(names[0], scene, mode, *(round(median(xs),3) for xs in metrics))

result = dict(captures=data, changedPixels=evidence, differences=comparisons)
Path(sys.argv[2]).write_text(json.dumps(result, separators=(",",":")).replace('},{"scene"', '},\n{"scene"')+"\n")
