"""Check the WebGPU sweep and compare the very first changed frames. Pillow required."""
from pathlib import Path
from statistics import median
import json
import math
import sys

from PIL import Image, ImageChops


def frame(directory, name):
    with Image.open(directory / f"{name}.png") as image:
        assert image.size == (1280, 720)
        return image.convert("RGB")


def check(root, rows):
    sizes = [100, 1000, 10000, 100000]
    paths = ["full", "extract", "render", "whole", "ranges"]
    assert len(rows) == 20
    assert len({(r["chrome"], r["device"]) for r in rows}) == 1
    assert {(r["n"], r["mode"]) for r in rows} == {(n, m) for n in sizes for m in range(5)}
    print("size mode | scan/patch 2D, scan/mask 3D (us) | loop/Chrome CPU (ms) in", *paths)
    for r in rows:
        n, mode = r["n"], r["mode"]
        slots = [[], [0], [i+i//100 % 100 for i in range(0, n, 100)], range(n), range(n//100)][mode]
        views = sum(1 << layer for layer in {i % 16 for i in slots})
        samples = r["discovery"]
        assert len(samples) == 16
        assert all(s["slots"] == len(slots) and s["views"] == views for s in samples)
        assert set(r["paths"]) == set(paths)
        label = f"{n}-{mode}"
        base = frame(root, label+"-zero")
        reference = frame(root, label+"-full")
        changed = ImageChops.difference(base, reference).getbbox()
        assert bool(changed) == bool(mode), (label, changed)
        if changed:
            assert changed[2] < 900, (label, changed)
        costs = []
        for name in paths:
            p = r["paths"][name]
            assert not ImageChops.difference(frame(root, label+"-"+name), reference).getbbox(), (label, name)
            for key in ("calls", "equal"):
                a = p[key]
                assert a["drawIndexed"] == 2 and a["beginRenderPass"] == 1
                assert a["submit"] == (1 if name in ("whole", "ranges") else 2)
                count = 0 if key == "equal" or not mode else n if name == "whole" else len(slots)
                assert a.get("bytes", 0) == a["expected"] == 16*count, (label, name, a)
                if name in ("whole", "ranges"):
                    writes = count if mode == 2 and name == "ranges" else int(count > 0)
                    assert a.get("writeBuffer", 0) == writes
            windows = p["windows"]
            assert len(windows) == 3
            assert all(w["ticks"] >= 5 and math.isfinite(w["cpu"]) and w["cpu"] > 0 for w in windows)
            costs.append("/".join(f"{median(w[k] for w in windows):.3f}" for k in ("loop", "cpu")))
        print(label, *(round(median(a), 4) for a in zip(*(s["us"] for s in samples))), *costs)
    for n in sizes:
        first = frame(root, f"{n}-first")
        moved = ImageChops.difference(first, frame(root, f"{n}-4-full")).getbbox()
        assert moved and moved[0] > 880, (n, moved)
        for suffix in ("settled", "resume"):
            assert not ImageChops.difference(first, frame(root, f"{n}-{suffix}")).getbbox()


def wakes(root, rows):
    events = ["material", "light", "camera", "hide", "show", "remove"]
    assert len(rows) == 24
    for n in (100, 1000, 10000, 100000):
        before = frame(root, f"{n}-before")
        records = [r for r in rows if r["n"] == n]
        assert [r["event"] for r in records] == events
        for r in records:
            event = r["event"]
            label = f"{n}-{event}"
            settled = frame(root, label+"-settled")
            assert ImageChops.difference(before, settled).getbbox(), label
            draws = 1 if event in ("hide", "remove") else 2
            assert r["settled"]["drawIndexed"] == draws
            for moment in ("first", "next"):
                difference = ImageChops.difference(settled, frame(root, label+"-"+moment))
                assert not difference.getbbox(), (label, moment, difference.getbbox())
            assert r["next"]["drawIndexed"] == draws
            before = settled
        assert not ImageChops.difference(frame(root, f"{n}-hide-settled"), before).getbbox()
    print("Verified 24 wake transitions, first frame and immediate replay.")


if __name__ == "__main__":
    check(Path(sys.argv[1]), [json.loads(line) for line in Path(sys.argv[2]).read_text().splitlines()])
    if len(sys.argv) == 4:
        wakes(Path(sys.argv[1]), [json.loads(line) for line in Path(sys.argv[3]).read_text().splitlines()])
