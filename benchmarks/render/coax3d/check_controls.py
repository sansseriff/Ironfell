"""Validate the isolated AA and rigid-motion studies. Requires Pillow."""
import json
import sys
import re
from pathlib import Path
from statistics import median, mean
from PIL import Image, ImageChops, ImageStat

root = Path(sys.argv[1])
rows = [json.loads(line) for line in Path(sys.argv[2]).read_text().splitlines()]
assert len({(r["device"], r["chrome"]) for r in rows if "device" in r}) == 1


def timings(group):
    gpu, = [r for r in group if r.get("study") == "gpu"]
    windows = [r for r in group if "total" in r]
    assert sorted(r["run"] for r in windows) == [0, 1, 2]
    assert len(gpu["samples"]) >= 50 and min(r["ticks"] for r in windows) >= 30
    print(*(round(median(r[k] for r in windows), 3) for k in ("total", "mean")),
          round(median(gpu["samples"]), 3),
          round(median(1000*r["ticks"]/r["elapsed"] for r in windows), 1))


def edge(image):
    # Count fractional edge transitions in the middle fifth of the left border.
    # Normalize blue against the local interior to avoid counting dark surfaces.
    w, h = image.size
    left = image.getbbox()[0]
    partial = []
    for y in range(h*2//5, h*3//5):
        row = image.crop((left, y, w//2, y+1)).getchannel("B")
        x = row.getbbox()[0]
        full = row.getpixel((x+4, 0))
        assert full > 100
        partial.append(any(.05 < row.getpixel((x+i, 0))/full < .95 for i in range(3)))
    return round(100*mean(partial), 1)


if rows[0]["workload"] == "traces":
    for aa in ["off", "msaa", "ssaa"]:
        for engine in ["bevy-iron", "webgl", "webgpu"]:
            group = [r for r in rows if (r["aa"], r["engine"]) == (aa, engine)]
            image = Image.open(root/f"5120-{aa}-{engine}-traces-0.48.png").convert("RGB")
            assert image.size == (5120, 2880)
            # Count separated bright runs in the center, where every ribbon crosses.
            blue = image.getchannel("B")
            crossings = [len(re.findall(rb"[\x10-\xff]+", blue.crop((0,y,5120,y+1)).tobytes()))
                         for y in range(1240,1640)]
            assert 0 < mean(crossings) <= 64
            print(aa, engine, round(100*mean(crossings)/64, 2), end=" ")
            timings(group)
elif "aa" in rows[0]:
    for width in [2560, 5120]:
        for aa in ["off", "msaa", "ssaa"]:
            for engine in ["bevy-iron", "webgl", "webgpu"]:
                group = [r for r in rows if (r["width"], r["aa"], r["engine"]) == (width, aa, engine)]
                image = Image.open(root/f"{width}-{aa}-{engine}-small-0.48.png").convert("RGB")
                assert image.size == (width, width*9//16)
                ref = Image.open(root/f"{width}-off-bevy-iron-small-0.48.png").convert("RGB")
                assert max(ImageStat.Stat(ImageChops.difference(image, ref)).mean) < 2
                print(width, aa, engine, edge(image), end=" ")
                timings(group)
else:
    for engine in ["bevy-iron", "bevy-merged", "bevy-single", "bevy-packed", "bevy-phase", "packed"]:
        for pose in ["0", "0.48"]:
            img = Image.open(root/f"{engine}-tiles-1024-{pose}.png").convert("RGB")
            ref = Image.open(root/f"bevy-iron-tiles-1024-{pose}.png").convert("RGB")
            assert max(ImageStat.Stat(ImageChops.difference(img, ref)).mean) < (2 if engine=="packed" else .02)
        print(engine, end=" ")
        timings([r for r in rows if r["engine"] == engine])
