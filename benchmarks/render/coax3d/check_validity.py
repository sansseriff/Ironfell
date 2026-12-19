"""Validate the private live probe captures. Only aggregate data leaves the machine."""
import json
from pathlib import Path
from statistics import median
import sys

from PIL import Image, ImageChops


def check(root, dpr):
    row = json.loads((root / f"{dpr}.json").read_text())
    assert row["dpr"] == dpr and row["gfx"] == "webgpu"
    runs = row["runs"]
    assert [r["omit"] for r in runs] == [False, True, True, False, False, True]
    for r in runs:
        assert r["frames"] >= 160
        assert abs(r["frames"] - r["answers"]["#Q"]) <= 4
        assert r["answers"]["#J"] == r["answers"]["#B"] == 0
        assert not r["reuse"]
    for omit in (False, True):
        windows = [r for r in runs if r["omit"] == omit]
        print(dpr, "omit" if omit else "normal", "CPU, renderer, GPU, worker, extract, update, prepare, render",
              *(round(median(values), 3) for values in [
                  [r["cpuPerRender"] for r in windows],
                  *[[r["ms"][p]/r["frames"] for r in windows] for p in ("renderer", "GPU")],
                  [r["phases"]["frame"]["p50"] for r in windows],
                  *[[r["schedules"][s]["p50"] for r in windows]
                    for s in ("render: extract", "render: update", "render/Prepare", "render/Render")]]))
    for state in ("bevy", "omit", "normal"):
        frames = [Image.open(root/f"{dpr}-{state}-{j}.png").convert("RGB") for j in range(2)]
        assert frames[0].size == (960*dpr, 714*dpr)
        diff = ImageChops.difference(*frames)
        motion = sum(diff.convert("L").histogram()[1:])
        print(state, motion)
        assert motion == 0 if state == "omit" else motion > 1000
    v = row["validity"]
    c, g = v["counts"], v["gpu"]["counts"]
    n = c["frames"]
    assert n >= 150 and g["frames"] == n
    assert c["instances"] == 11*n and c["cutawayInstances"] == c["opaqueBins"] == 7*n
    assert c["signalInstances"] == c["transparentDraws"] == 4*n
    assert c["movingInstances"] == 4*c["motionFrames"] and c["motionFrames"] >= n-4
    assert not any(c[k] for k in ("opaqueInvalidation", "meshHandles", "otherBins", "entitySet"))
    assert not c.get("cutawayAnswers") and not c.get("physicsAnswers")
    assert g["submits"] == 2*n and g["renderPasses"] == 7*n
    assert [p["indexed"] for p in v["gpu"]["layout"][:2]] == [7,4]
    print(c, g, v["size"])
    edits = {(e["wiring"],e["test"]):e for e in v["edits"]}
    assert len(edits) == 12
    for wiring in ("original","nested","narrow"):
        assert edits[wiring,"idle"]["trace"]["frames"] == 0
        for name in ("frequency","length","cable"):
            e = edits[wiring,name]
            t = e["trace"]
            print(wiring, name, t.get("cutawayAnswers",0), t.get("cutawayJsonBytes",0),
                  e["graph"]["early rebuild"]+e["graph"]["late rebuild"], t.get("signalAnswers",0))
            assert t["physicsAnswers"] >= 1
            assert e["cutawayHash"] and e["cutawayHash"] == edits["original",name]["cutawayHash"]
            if name=="frequency":
                assert t["opaqueInputs"] == 0
                assert bool(t.get("cutawayAnswers")) == (wiring!="narrow")
            else:
                assert t["meshHandles"] > 0 and t["cutawayAnswers"] >= 1
    return row["fixture"], row["wasm"], row["browser"]


if __name__ == "__main__":
    root = Path(sys.argv[1])
    assert check(root, 1) == check(root, 2)
