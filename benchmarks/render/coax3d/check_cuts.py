"""Verify stack.mjs Bevy cuts against the pinned city pose. Requires Pillow."""
from pathlib import Path
from statistics import median
import json
import sys
from PIL import Image, ImageChops, ImageStat

root = Path(sys.argv[1])
rows = [json.loads(line) for line in Path(sys.argv[2]).read_text().splitlines()]
engines = "cut-default cut-trim cut-cpu cut-direct cut-main cut-hot cut-periodic rust-gpu".split()
expected = {(1, e, s) for e in engines for s in ("merged", "posed")}
expected.update((4, e, "merged") for e in engines)
assert len(rows) == len(expected)
assert {(r["samples"], r["engine"], r["stage"]) for r in rows} == expected
assert len({(r["device"], r["chrome"], r["info"]["hash"]) for r in rows}) == 1


def image(engine, suffix=""):
    with Image.open(root / f"5120-{aa}-{engine}-{stage}{suffix}.png") as im:
        assert im.size == (5120, 2880)
        return im.convert("RGB")


def error(a, b):
    return max(ImageStat.Stat(ImageChops.difference(a, b)).mean)


print("samples stage engine loop p95 CPU completion max-channel-MAE")
for r in rows:
    aa, stage, engine = r["samples"], r["stage"], r["engine"]
    assert r["width"] == 5120 and r["info"]["triangles"] == 141802
    w = r["windows"]
    assert len(w) == 3 and all(v["ticks"] >= 20 for v in w)
    assert len(r["completion"]) == 60
    assert all(x["elapsed"] >= x["wait"] >= 0 for x in r["completion"])
    a = r["audit"]
    c = a["counts"]
    draws = 1 if stage == "merged" else 71
    assert c["drawIndexed"] == draws
    if engine == "cut-periodic":
        assert len(a["cycle"]) == 8
        assert all(x["drawIndexed"] == draws for x in a["cycle"])
        assert sorted(x["submit"] for x in a["cycle"]) == [1]*7 + [2]
    else:
        stock = engine in ("cut-default", "cut-trim")
        assert bool(c.get("dispatchWorkgroups")) == stock
        assert c["beginRenderPass"] == (2 if stock or engine == "cut-cpu" else 1)
        assert c.get("draw", 0) == c["beginRenderPass"] - 1
        if engine in ("cut-main", "cut-hot", "rust-gpu"):
            assert c["writeBuffer"] == c["submit"] == 1
    base = image("cut-default")
    assert max(ImageStat.Stat(base).mean) > 3
    mae = error(base, image(engine))
    assert mae < 2, (engine, stage, mae)
    if engine in ("cut-main", "cut-hot"):
        lit = image(engine, "-lit")
        assert max(ImageStat.Stat(lit).mean) > 1
        assert error(base, lit) > 3 and error(lit, image(engine, "-relit")) < 1
        for phase in ("lit", "relit"):
            assert a[phase]["drawIndexed"] == draws and a[phase]["dispatchWorkgroups"]
        for phase in ("restored", "back"):
            assert a[phase] == c and error(base, image(engine, "-"+phase)) < 2
    print(aa, stage, engine, *(round(median(v.get(k, float("nan")) for v in w), 3)
          for k in ("loop", "p95", "cpu")),
          round(median(x["elapsed"] for x in r["completion"]), 3), round(mae, 3))
