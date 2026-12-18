"""Check local viewer images and capture only anonymous timing evidence."""
import json
import sys
from pathlib import Path
from statistics import median

from PIL import Image, ImageChops


def pixels(root, scene, label):
    with Image.open(root / f"{scene}-check-{label}.png") as img:
        assert img.size == (960, 714)
        return img.convert("RGB")


def compare(a, b):
    diff = ImageChops.difference(a, b)
    return sum(diff.convert("L").histogram()[1:]), diff.getbbox()


def capture(root):
    result = {}
    # Re-render two deterministic signal query inputs across fresh browsers.
    result["pinned"] = {}
    result["inactive"] = {}
    for mode in ["cpu", "stock"]:
        sample = json.loads((root / f"pin-{mode}.json").read_text())
        result["inactive"][mode] = sample["retained"]["inactive"]
        assert result.setdefault("pinBuild", sample["wasm"]) == sample["wasm"]
    for t in ["0.15", "0.73"]:
        def load(mode, path):
            with Image.open(root / f"pin-{mode}-{path}-{t}.png") as img:
                return img.convert("RGB")
        stock = load("stock", "full")
        full = load("cpu", "full")
        reuse = load("cpu", "reuse")
        result["pinned"][t] = {
            "stockFull": compare(stock, full), "fullReplay": compare(full, reuse)
        }
        if t == "0.15":
            first = stock
        else:
            result["pinnedMotion"] = compare(first, stock)[0]
    for scene in ["coax", "static", "dynamic"]:
        entry = result[scene] = {"runs": [], "gpu": {}, "checks": [], "images": {}}
        for mode in ["stock", "cpu", "check"]:
            data = json.loads((root / f"{scene}-{mode}.json").read_text())
            identity = {k: data[k] for k in ["fixture", "wasm", "browser", "gfx", "dpr"]}
            assert result.setdefault("identity", identity) == identity
            assert identity["gfx"] == "webgpu" and identity["dpr"] == 1
            entry["gpu"].update(data["retained"]["gpu"])
            entry["checks"].extend(data["retained"]["checks"])
            for r in data["runs"]:
                row = {k: r[k] for k in ["path", "frames", "elapsed", "cpuPerRender", "ms", "stats"]}
                row["worker"] = r["phases"]["frame"]
                row["answers"] = {k: r["answers"][k] for k in ["#J", "#B", "#Q"]}
                row["render"] = r["schedules"]["render: update"]
                row["extract"] = r["schedules"].get("render: extract")
                entry["runs"].append(row)
        base = pixels(root, scene, "live")
        for name in ["live", "motion", "camera", "return", "length", "cable"]:
            img = pixels(root, scene, name)
            _, box = compare(img, pixels(root, scene, name + "-ref"))
            entry["images"][name] = {"differenceBox": box, "changedFromLive": compare(base, img)[0]}
        if scene != "coax":
            entry["gridPixels"] = compare(base.crop((40, 390, 960, 460)),
                                          pixels(root, "coax", "live").crop((40, 390, 960, 460)))[0]
    return result


def check(result):
    print(result["identity"], result["pinned"], result["pinnedMotion"], file=sys.stderr)
    assert min(result["inactive"].values()) > 0
    assert result["pinnedMotion"] > 1000
    for pair in result["pinned"].values():
        assert pair["fullReplay"][1] is None and pair["stockFull"][1] is None
    for scene in ["coax", "static", "dynamic"]:
        data = result[scene]
        if scene != "coax":
            assert data["gridPixels"] > 10000
        assert len(data["images"]) == 6
        for name, img in data["images"].items():
            assert img["differenceBox"] is None, (scene, name, img)
            assert name == "live" or img["changedFromLive"] > 1000
        assert len(data["checks"]) == 4
        for c in data["checks"]:
            assert c["hits"] and c["full"]
            if c["label"] in ("camera", "return"):
                assert c["camera"] >= 1
        assert [r["path"] for r in data["runs"]] == ["stock"]*4 + ["full", "reuse", "reuse", "full"]*2
        for path in ["stock", "full", "reuse"]:
            runs = [r for r in data["runs"] if r["path"] == path]
            for r in runs:
                n, s = r["frames"], r["stats"]
                assert n >= 90 and abs(s["hits"] + s["full"] - n) <= 4
                assert s["cpuBuilder"] == (path != "stock")
                assert abs(n - r["answers"]["#Q"]) <= 4
                assert r["answers"]["#J"] == r["answers"]["#B"] == 0
                assert s["objects"] == (11 if scene == "coax" else 2059)
                assert not s["missing"] and bool(s["hits"]) == (path == "reuse")
                assert s["writes"] == 4*s["hits"]
                assert s["tileWrites"] == (32*s["hits"] if scene == "dynamic" else 0)
                assert abs(sum(r["ms"].values())/n-r["cpuPerRender"]) < 1e-6
            gpu = data["gpu"][path]
            passes = 7 if path != "stock" else (9 if scene == "coax" else 10)
            assert len(gpu) >= 40 and all(p == passes and t > 0 for p, t in gpu)
            print(scene, path, "Chrome, worker mean/p50/p95, GPU, hits/full, windows",
                  *[round(median(v), 3) for v in [
                      [r["cpuPerRender"] for r in runs],
                      [r["worker"]["total"]/r["worker"]["n"] for r in runs],
                      [r["worker"]["p50"] for r in runs],
                      [r["worker"]["p95"] for r in runs],
                      [t for p, t in gpu]]],
                  *(sum(r["stats"][k] for r in runs) for k in ["hits", "full"]),
                  [round(r["cpuPerRender"], 2) for r in runs], file=sys.stderr)


if __name__ == "__main__":
    path = Path(sys.argv[1])
    evidence = capture(path) if path.is_dir() else json.loads(path.read_text())
    check(evidence)
    if path.is_dir():
        print(json.dumps(evidence, separators=(",", ":")))
