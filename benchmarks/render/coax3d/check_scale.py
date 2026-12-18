"""Verify the 12 workloads and print per-window medians. Requires Pillow."""
from pathlib import Path
from statistics import median
import json
import sys
from PIL import Image, ImageChops, ImageStat

folder = Path(sys.argv[1])
rows = [json.loads(line) for line in (folder / "out.jsonl").read_text().splitlines()]
assert len(rows) == 36
assert len({(r["device"], r["chrome"]) for r in rows}) == 1

def picture(engine, case, pose):
    img = Image.open(folder / f"{engine}-{case}-{pose}.png").convert("RGB")
    assert img.size == (1600, 1000)
    return img

for case in ["small", "dense", "tiles"]:
    for engine in ["webgl", "webgpu", "direct", "bevy"]:
        samples = [r for r in rows if (r["engine"], r["workload"]) == (engine, case)]
        assert sorted(r["run"] for r in samples) == [0, 1, 2]
        assert all(r["total"] > 0 and r["ticks"] > 0 for r in samples)
        images = []
        for pose in ["0", "0.48"]:
            img = picture(engine, case, pose)
            images.append(img)
            ref = picture("webgl", "dense" if case == "tiles" else case, pose)
            diff = ImageStat.Stat(ImageChops.difference(ref, img))
            # Allow rasterization differences and interpolation in sRGB.
            assert max(diff.mean) < 2, (engine, case, pose, diff.mean)
            mask = img.convert("L").point(lambda p: 255 if p > 30 else 0)
            assert 450000 < mask.histogram()[255] < 900000, (engine, case, mask.histogram()[255])
        assert ImageStat.Stat(ImageChops.difference(*images)).mean[0] > 10
        def mid(f):
            return median(f(r) for r in samples)
        values = [mid(lambda r: r["total"]), mid(lambda r: r["costs"]["renderer"]),
                  mid(lambda r: r["costs"]["GPU"]), mid(lambda r: r["mean"]),
                  mid(lambda r: r["p95"]), mid(lambda r: 1000*r["ticks"]/r["elapsed"])]
        print("|", engine, "|", case, "|", " | ".join(f"{v:.2f}" for v in values), "|")
