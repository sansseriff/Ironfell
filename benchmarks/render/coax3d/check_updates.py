"""Check sparse and uncapped runs, then print medians. Requires Pillow."""
import json
from pathlib import Path
from statistics import median
import sys
from PIL import Image, ImageChops, ImageStat

engines = ["direct", "writes", "packed", "webgl", "webgpu", "bevy"]
folder = Path(sys.argv[1])
rows = [json.loads(line) for line in (folder / "out.jsonl").read_text().splitlines()]
study = rows[0]["study"]
levels = [10, 102, 1024] if study == "sparse" else [1024]
expected = {"sparse": 54, "fast": 24, "bounded": 6}
assert len(rows) == expected[study]
assert len({(r["chrome"], r["device"]) for r in rows if "device" in r}) == 1


def image(engine, n, pose):
    img = Image.open(folder / f"{engine}-tiles-{n}-{pose}.png").convert("RGB")
    assert img.size == (1600, 1000)
    return img


for engine in engines:
    for n in levels:
        runs = [r for r in rows if r["study"] == study and r["engine"] == engine and r["active"] == n]
        if study == "bounded":
            record, = runs
            hz = [w["hz"] for w in record["windows"]]
            assert len(hz) == 3 and min(hz) > 0
            assert all(w["ticks"]%4 == 0 for w in record["windows"])
            print(engine, "completed/s", round(median(hz), 2), [round(v, 2) for v in hz])
            runs = []
        else:
            assert sorted(r["run"] for r in runs) == [0, 1, 2]
        for r in runs:
            assert r["total"] > 0 and r["ticks"] > 10
            if engine in ("direct", "writes", "packed"):
                assert r["calls"] == r["ticks"] * (n if engine == "direct" else 1)
        still, moved = [image(engine, n, t) for t in ["0", "0.48"]]
        for pose, img in [("0", still), ("0.48", moved)]:
            ref = image("direct", n, pose)
            err = ImageStat.Stat(ImageChops.difference(img, ref)).mean
            assert max(err) < 2, (engine, n, pose, err)
            if engine in ("packed", "writes"):
                assert img.tobytes() == ref.tobytes(), (engine, n, pose)
            if pose == "0":
                assert img.tobytes() == image(engine, 1024, pose).tobytes()
        changed = ImageChops.difference(still, moved).convert("L")
        pixels = sum(changed.histogram()[11:])
        assert 100 * n < pixels < 2200 * n, (engine, n, pixels)
        if study == "bounded":
            continue
        def mid(fn):
            return median(fn(r) for r in runs)
        values = [mid(lambda r: r["total"]), mid(lambda r: r["mean"]),
                  mid(lambda r: r["p95"]), mid(lambda r: r["costs"]["GPU"]),
                  mid(lambda r: r["ticks"] * 1000 / r["elapsed"])]
        print("|", engine, "|", n, "|", " | ".join(f"{v:.2f}" for v in values), "|")
    if study == "fast":
        gpu, = [r for r in rows if r["study"] == "gpu" and r["engine"] == engine]
        if "unsupported" in gpu:
            print(engine, gpu["unsupported"], "unavailable")
        else:
            x = gpu["samples"]
            assert len(x) >= 50 and min(x) >= 0 and sum(x) > 0
            print(engine, len(x), "GPU mean", sum(x)/len(x), "median", median(x), "passes", set(gpu["passes"]))
