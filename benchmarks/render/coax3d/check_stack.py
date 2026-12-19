"""Validate stack.mjs results against the pinned pose. Requires Pillow."""
from pathlib import Path
from statistics import median
import json
import sys
from PIL import Image, ImageChops, ImageStat

root = Path(sys.argv[1])
rows = [json.loads(line) for line in Path(sys.argv[2]).read_text().splitlines()]
engines = "three-gl bevy-gl rust-gl js-copy js-gl three-gpu bevy-gpu rust-gpu js-gpu".split()
stages = ["posed", "merged", "triangle"]
expected = {(aa, e, stage) for aa in (1,4) for e in engines for stage in stages}
expected.update((aa, "three-gl", "live") for aa in (1,4))
results = {(r["samples"], r["engine"], r["stage"]):r for r in rows}
assert len(results) == len(rows) and set(results) == expected
assert len({(r["device"],r["chrome"],r["width"],r["info"]["hash"]) for r in rows}) == 1
width = rows[0]["width"]


def image(aa, engine, stage):
    with Image.open(root/f"{width}-{aa}-{engine}-{stage}.png") as im:
        assert im.size == (width, width*9//16)
        return im.convert("RGB")


print("samples engine stage CPU renderer GPU-process loop completion MAE")
for (aa, engine, stage), r in sorted(results.items()):
    assert (r["info"]["vertices"],r["info"]["triangles"],r["info"]["draws"]) == (193125,141802,71)
    windows = r["windows"]
    assert len(windows) == 3 and all(w["ticks"] >= 20 for w in windows)
    assert len(r["completion"]) == 60
    assert all(s["elapsed"] >= s["wait"] >= 0 for s in r["completion"])
    c = r["audit"]["counts"]
    indexed = sum(c.get(k,0) for k in ("drawElements","drawElementsInstanced","drawIndexed"))
    if stage == "live":
        assert indexed >= 71
    else:
        assert indexed == (71 if stage == "posed" else 1), (aa,engine,stage,c)
    if engine in ("js-gpu","rust-gpu"):
        assert c == results[aa,"js-gpu",stage]["audit"]["counts"]
        assert c["beginRenderPass"] == c["submit"] == c["writeBuffer"] == 1
    if engine in ("rust-gl","js-copy"):
        assert c["blitFramebuffer"] == (2 if aa==4 else 1)
    img = image(aa,engine,stage)
    assert max(ImageStat.Stat(img).stddev)>15
    ref = image(aa,"three-gl","posed" if stage=="merged" else stage)
    error = max(ImageStat.Stat(ImageChops.difference(img,ref)).mean)
    assert error < 2,(aa,engine,stage,error)
    def m(fn):
        return round(median(map(fn,windows)),3)
    print(aa, engine, stage, m(lambda w:w["cpu"]), m(lambda w:w["costs"]["renderer"]),
          m(lambda w:w["costs"]["GPU"]), m(lambda w:w["loop"]),
          round(median(x["elapsed"] for x in r["completion"]),3), round(error,4))

if len(sys.argv) == 4:
    controls = [json.loads(line) for line in Path(sys.argv[3]).read_text().splitlines()]
    assert len(controls) == 6
    for name in ["js-resolve","js-flip","js-sync"]:
        pair = [r for r in controls if r["engine"] == name]
        assert len(pair) == 2
        diff = ImageChops.difference(image(4,name,"merged"), image(4,"three-gl","merged"))
        assert max(ImageStat.Stat(diff).mean) < 2
        for r in pair:
            assert r["info"] == rows[0]["info"]
            assert r["stage"] == "merged" and r["samples"] == 4
            assert len(r["windows"]) == 3 and len(r["completion"]) == 60
            c = r["audit"]["counts"]
            assert c["blitFramebuffer"] == (1 if name == "js-resolve" else 2)
            assert c.get("flush",0) == c.get("fenceSync",0) == (2 if name == "js-sync" else 0)
            print(name, round(median(x["cpu"] for x in r["windows"]),3),
                  round(median(x["elapsed"] for x in r["completion"]),3))
