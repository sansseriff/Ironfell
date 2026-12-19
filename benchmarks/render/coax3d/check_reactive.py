"""Validate archived coax-cpu.mjs REACTIVE runs. Keep fixture and pins local."""
from collections import defaultdict
import json
from pathlib import Path
from statistics import median
import sys


def expected():
    yield ("bevy", "coax", False, "full")
    for mode in ("live", "direct", "hosted", "bare"):
        names = ("coax",) if mode in ("live", "direct") else ("coax", "assembly", "field")
        for name in names:
            for cache in (False, True):
                yield (mode, name, cache, "full")
    for cut in ("camera", "present"):
        yield ("bare", "coax", False, cut)


def summarize(launches):
    groups = defaultdict(list)
    identity = None
    assert len(launches) >= 2
    for report in launches:
        current = tuple(report[k] for k in ("browser", "gfx", "dpr", "fixture", "wasm"))
        assert identity is None or identity == current
        identity = current
        seen = defaultdict(set)
        for row in report["runs"]:
            key = mode, name, cache, cut = tuple(row[k] for k in ("mode", "name", "cache", "cut"))
            assert key not in seen[row["round"]]
            seen[row["round"]].add(key)
            n = row["ticks"]
            assert n >= 20 and n == row["worker"]["n"]
            assert 0 < row["worker"]["p95"] <= row["worker"]["max"]
            assert abs(sum(row["ms"].values()) - row["cpu"]) < 1e-6
            if cache:
                assert row["allocation"] > 0
                good, bad = ("hits", "builds") if name == "coax" else ("builds", "hits")
                assert abs(row[good] - n) <= 2 and row[bad] == 0, row
            else:
                assert row["hits"] == row["builds"] == 0
            if mode != "bevy":
                size = {"coax": 640, "assembly": 1284, "field": 3072}[name]
                if cut == "present":
                    assert row["bytes"] == 0
                else:
                    assert abs(row["bytes"] / size - n) <= 2, row
            groups[key].append(row)
        assert seen and all(keys == set(expected()) for keys in seen.values())
    for key in expected():
        rows = groups[key]
        values = [r["cpu"] for r in rows]
        print(*key, len(rows), *(round(x, 3) for x in
              (median(values), min(values), max(values), median(r["worker"]["p95"] for r in rows))))


if __name__ == "__main__":
    summarize([json.loads(line) for line in Path(sys.argv[1]).read_text().splitlines()])
