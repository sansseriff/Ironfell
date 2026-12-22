"""Check workload parity, then report medians of per-launch means (ms per tick)."""
from collections import defaultdict
import json
from pathlib import Path
from statistics import mean, median
import sys

expected = {
    "bevy": "bevy",
    "live": "live recorded paused frozen alternate calibrate live",
    "hosted": "hosted calibrate alternate hosted",
    "bare": "full idle empty camera composite present calibrate full",
    "direct": "direct recorded paused frozen no_gpu calibrate direct bridge",
}


def check(run):
    groups = defaultdict(list)
    for r in run["runs"]:
        mode, task, n = r["mode"], r["task"], r["ticks"]
        s, g = r["schedules"], r["graph"]
        assert n >= 20 and n == r["phases"]["frame"]["n"]
        assert abs(sum(r["ms"].values()) - r["cpu"]) < 1e-6
        assert all(v >= 0 for v in r["ms"].values())
        def stage(name):
            return s.get(name, {}).get("mean", 0)
        def calls(name):
            return s.get(name, {}).get("n", 0)
        if mode in ("bevy", "live", "direct") and task not in ("paused", "frozen"):
            assert abs(g["after published"] - n) <= 3
            assert g["late nodes"] == 11 * g["after published"]
            assert g["early nodes"] == 3 * g["after published"]
        else:
            assert not g["after published"]
        if task == "bridge":
            assert r["detached"] == 11 and g["patched"] == 4 * g["after published"]
            assert not calls("coax capture")
        if task == "alternate":
            assert abs(calls("main skip") - calls("main keep")) <= 1
            assert calls("main keep") == calls("render: update")
        if task == "calibrate":
            assert abs(calls("fixed work") - n) <= 1
        if task in ("paused", "frozen"):
            assert abs(g["embedded view"] - n) <= 3
        if task in ("no_gpu", "idle", "empty", "present", "bevy"):
            assert not r["bytes"]
        else:
            assert abs(r["bytes"] / 640 - n) <= 3
        worker = r["phases"]["frame"]["total"] / n
        render = stage("render: extract") + stage("render: update")
        fwd = stage("coax forward")
        groups[mode, task].append([
            r["cpu"], r["ms"]["renderer"], r["ms"]["GPU"], worker, render,
            fwd, stage("coax capture"), stage("PreUpdate") + stage("PostUpdate"),
            stage("graph advance") + stage("graph ask_queries"),
            stage("sync early") + stage("sync late"), stage("materialize late"),
            r["phases"]["display_list"]["total"] / n, stage("fixed work"),
            stage("main skip"), stage("main keep")])
    for mode, tasks in expected.items():
        assert sorted(tasks.split()) == sorted(r["task"] for r in run["runs"] if r["mode"] == mode)
    return {key: list(map(mean, zip(*values))) for key, values in groups.items()}


if __name__ == "__main__":
    launches = [json.loads(line) for line in Path(sys.argv[1]).read_text().splitlines()]
    assert len({tuple(run[k] for k in ("browser","gfx","dpr","fixture","wasm")) for run in launches}) == 1
    results = list(map(check, launches))
    print("mode task cpu renderer GPU worker render forward capture pre+post graph sync materializeLate display fixed skip keep")
    for key in results[0]:
        print(*key, *(round(median(v), 3) for v in zip(*(run[key] for run in results))))
    for a, b in [(("hosted","hosted"), ("bare","full")), (("live","live"), ("direct","direct")),
                 (("direct","direct"), ("direct","bridge")), (("bevy","bevy"), ("direct","bridge"))]:
        for col in (0,3):
            delta = [r[a][col] - r[b][col] for r in results]
            print(a,b,("cpu" if col == 0 else "worker"), round(median(delta),3), [round(v,3) for v in delta])
    # Means preserve the additive worker-time identity across all launches.
    parts = []
    for r in results:
        h, b, l, d = [r[k] for k in (("hosted","hosted"), ("bare","full"),
                                      ("live","live"), ("direct","direct"))]
        gap = h[3] - b[3] - l[3] + d[3]
        render = h[4] - l[4]
        main = d[7] - l[7]
        parts.append((gap, render, main, gap-render-main))
    print("mean gap, extraction + render, PreUpdate + PostUpdate, rest", *map(mean, zip(*parts)))
