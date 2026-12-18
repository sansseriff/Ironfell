"""Validate STUDY=bevy and print median timings. Requires Pillow."""
from pathlib import Path
import json
from statistics import median
import sys
from PIL import Image, ImageChops, ImageStat

root = Path(sys.argv[1])
rows = [json.loads(line) for line in (root / "out.jsonl").read_text().splitlines()]
assert len(rows) == 28
assert len({(r["device"], r["chrome"]) for r in rows if "device" in r}) == 1


def picture(engine, active, pose):
    image = Image.open(root / f"{engine}-tiles-{active}-{pose}.png").convert("RGB")
    assert image.size == (1600, 1000)
    return image


for engine in ["bevy", "bevy-iron", "direct", "packed"]:
    records = [r for r in rows if r["engine"] == engine]
    audit, = [r["frames"] for r in records if r["study"] == "commands"]
    for active in [0, 1024]:
        a, b = (picture(engine, active, p) for p in ["0", "0.48"])
        assert (ImageStat.Stat(ImageChops.difference(a, b)).mean[0] > 10) == bool(active)
        for img, pose in [(a, "0"), (b, "0.48")]:
            diff = ImageChops.difference(img, picture("direct", active, pose))
            assert max(ImageStat.Stat(diff).mean) < 2
        frames = [f for f in audit if f["active"] == active]
        assert len(frames) == 3
        for f in frames:
            assert f["counts"]["drawIndexed"] == (1 if engine == "packed" else 1024)
            assert f["counts"]["submit"] > 0
        samples = [r for r in records if r.get("active") == active]
        assert sorted(r["run"] for r in samples) == [0, 1, 2]
        for r in samples:
            assert r["ticks"] >= 100
            for stage in r.get("stages", {}).values():
                assert stage["n"] == r["ticks"]
        fields = ["main", "extract", "update", "render/PrepareMeshes", "render/Prepare", "render/Render"]
        numbers = [median(r[k] for r in samples) for k in ("total", "mean")]
        if engine.startswith("bevy"):
            numbers.extend(median(r["stages"][k]["mean"] for r in samples) for k in fields)
        print(engine, active, *(round(v, 3) for v in numbers))
