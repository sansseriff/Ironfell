"""Check 5K backend runs. Supply the screenshot directory and one JSONL file."""
import json
from pathlib import Path
from statistics import median
import sys
from PIL import Image, ImageChops, ImageStat

root = Path(sys.argv[1])
rows = [json.loads(line) for line in Path(sys.argv[2]).read_text().splitlines()]
if "samples" in rows[0] and "study" not in rows[0]:
    assert len(rows) == 10
    for name in ["bevy-gl", "bevy-iron", "webgl", "webgpu", "three-gl"]:
        for mode in ["off", "msaa"]:
            row, = [r for r in rows if r["engine"] == name and r["aa"] == mode]
            assert row["surface"] == dict(w=5120, h=2880, samples=4 if mode=="msaa" else 1)
            assert len(row["samples"]) == 60
            assert all(s["elapsed"] >= s["wait"] >= 0 for s in row["samples"])
            print(name, mode, *(round(median(s[k] for s in row["samples"]), 3)
                                for k in ["elapsed", "wait"]))
    sys.exit()
forced = any(r["engine"] == "three-gl" for r in rows)
engines = ["webgl", "webgpu", "three-gl"] if forced else ["webgl", "webgpu", "bevy-gl", "bevy-iron"]
modes = ["off", "msaa"] if forced else ["off", "msaa", "fxaa", "smaa"]
assert len(rows) == len(engines)*len(modes)*4
assert len({(r["device"], r["chrome"]) for r in rows if "device" in r}) == 1
reference = Image.open(root/"5120-off-webgl-small-0.48.png").convert("RGB")
assert reference.size == (5120, 2880)
assert reference.getpixel((2560, 1440))[2] > 150
print("engine mode CDP renderer GPU-process OS WindowServer loop GPU-ms edge-%")
for engine in engines:
    for aa in modes:
        group = [r for r in rows if (r["aa"], r["engine"]) == (aa, engine)]
        gpu, = [r for r in group if r.get("study") == "gpu"]
        runs = [r for r in group if "total" in r]
        assert sorted(r["run"] for r in runs) == [0, 1, 2]
        assert len(gpu["samples"]) >= 50
        for r in runs:
            assert r["ticks"] > 30
            assert r["surface"] == dict(w=5120, h=2880, samples=4 if aa=="msaa" else 1)
        if forced:
            assert "WindowServer" in gpu["idle"]
        if engine == "bevy-gl" and aa == "msaa":
            assert gpu["commands"]["blits"][0][:4] == [0, 0, 5120, 2880]
        img = Image.open(root/f"5120-{aa}-{engine}-small-0.48.png").convert("RGB")
        assert img.size == reference.size
        assert max(ImageStat.Stat(ImageChops.difference(img, reference)).mean) < 2
        blue = img.getchannel("B")
        partial = 0
        for y in range(1152, 1728):
            row = blue.crop((0,y,2560,y+1))
            x = row.getbbox()[0]
            full = row.getpixel((x+5,0))
            partial += any(.05 < row.getpixel((x+i,0))/full < .95 for i in range(5))
        assert (partial > 0) == (aa != "off"), (engine, aa, partial)
        def m(fn):
            return round(median(fn(r) for r in runs), 3)
        print(engine, aa, m(lambda r:r["total"]), m(lambda r:r["costs"]["renderer"]),
              m(lambda r:r["costs"]["GPU"]), m(lambda r:sum(r["os"].values())-r["os"]["WindowServer"]),
              m(lambda r:r["os"]["WindowServer"]), m(lambda r:r["mean"]),
              round(median(gpu["samples"]),3), round(100*partial/576,1))
