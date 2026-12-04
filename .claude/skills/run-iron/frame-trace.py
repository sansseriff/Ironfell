#!/usr/bin/env python3
"""Per-thread frame cost from a Chrome trace written by drive.ts (`trace stop`).

    python3 frame-trace.py screenshots/<name>.trace.json [--top 15]

For the page's main thread, the engine worker, the GPU process's main thread
and Viz's compositor thread it prints:

- busy ms per second (top-level tasks), and the task-duration distribution;
- animation-frame callbacks (`FireAnimationFrame`): count, p50/p95/p99/max;
- where the time went, by event name (inclusive, top-level children of tasks,
  so nested events are not double counted: Layout, UpdateLayoutTree, Paint,
  FunctionCall, MinorGC, …);
- for script, the heaviest functions by url:function (`FunctionCall` events'
  data, plus `v8.callFunction` / `EvaluateScript`).

A V8 CPU profile of the worker misses most wasm time; task durations do not.
"""
import json
import sys
from collections import defaultdict


def pct(xs, q):
    if not xs:
        return 0.0
    s = sorted(xs)
    return s[min(len(s) - 1, int(q * len(s)))]


def dist(xs):
    return f"n {len(xs)}, p50 {pct(xs, .5):.2f}, p95 {pct(xs, .95):.2f}, p99 {pct(xs, .99):.2f}, max {max(xs) if xs else 0:.2f} ms"


def main():
    path = sys.argv[1]
    top = int(sys.argv[sys.argv.index("--top") + 1]) if "--top" in sys.argv else 15
    data = json.load(open(path))
    events = data["traceEvents"] if isinstance(data, dict) else data
    names = {}
    for e in events:
        if e.get("ph") == "M" and e.get("name") == "thread_name":
            names[(e["pid"], e["tid"])] = e["args"]["name"]
    by_thread = defaultdict(list)
    for e in events:
        if e.get("ph") == "X" and "dur" in e:
            by_thread[(e["pid"], e["tid"])].append(e)
    ts_all = [e["ts"] for e in events if "ts" in e and e.get("ph") in ("X", "B", "I", "i")]
    span_s = (max(ts_all) - min(ts_all)) / 1e6 if ts_all else 1

    wanted = {"CrRendererMain": "page main thread", "DedicatedWorker thread": "engine worker", "CrGpuMain": "GPU process main", "VizCompositorThread": "viz compositor"}
    print(f"trace span {span_s:.2f} s")
    for key, evs in sorted(by_thread.items(), key=lambda kv: -sum(e["dur"] for e in kv[1])):
        tname = names.get(key, "?")
        label = next((v for k, v in wanted.items() if tname.startswith(k)), None)
        if not label:
            continue
        evs.sort(key=lambda e: (e["ts"], -e["dur"]))
        # Top-level: events not contained in an earlier, longer one.
        tops, end = [], -1
        for e in evs:
            if e["ts"] >= end:
                tops.append(e)
                end = e["ts"] + e["dur"]
        busy = sum(e["dur"] for e in tops) / 1000
        print(f"\n== {label} ({tname}, pid {key[0]}): busy {busy / span_s:.1f} ms/s")
        print("  tasks: " + dist([e["dur"] / 1000 for e in tops]))
        rafs = [e for e in evs if e["name"] == "FireAnimationFrame"]
        raf = [e["dur"] / 1000 for e in rafs]
        if raf:
            print("  rAF callbacks: " + dist(raf))
            # Several callbacks in one frame (two rAF users on the page) are
            # one frame: keep the first of each cluster.
            starts = []
            for t in sorted(e["ts"] / 1000 for e in rafs):
                if not starts or t - starts[-1] > 1.0:
                    starts.append(t)
            gaps = [b - a for a, b in zip(starts, starts[1:])]
            if gaps:
                med = pct(gaps, .5)
                late = [g for g in gaps if g > 1.5 * med]
                print(f"  rAF intervals: median {med:.2f} ms ({1000 / med:.0f} Hz), p99 {pct(gaps, .99):.2f}, max {max(gaps):.2f}; over 1.5x median: {len(late)} of {len(gaps)} ({100 * len(late) / len(gaps):.1f}%), frames lost ~{sum(round(g / med) - 1 for g in late)}")
            # The worker's tick (late mode: a task right after its rAF):
            # when it ends, measured from that rAF's start.
            ticks = [e for e in evs if e["name"] == "FunctionCall" and "lateTick" in e.get("args", {}).get("data", {}).get("functionName", "")]
            if ticks and gaps:
                ends, j = [], 0
                for i, r in enumerate(starts):
                    nxt = starts[i + 1] if i + 1 < len(starts) else float("inf")
                    tk = [t for t in ticks if r <= t["ts"] / 1000 < nxt]
                    if tk:
                        ends.append(max((t["ts"] + t["dur"]) / 1000 for t in tk) - r)
                over = sum(1 for x in ends if x > med)
                print(f"  tick end after its rAF: {dist(ends)}; past one interval: {over} ({100 * over / max(1, len(ends)):.1f}%)")
        # Children: events directly under a top-level task (one level down).
        incl = defaultdict(float)
        count = defaultdict(int)
        fn = defaultdict(float)
        stack = []
        for e in evs:
            while stack and e["ts"] >= stack[-1]["ts"] + stack[-1]["dur"]:
                stack.pop()
            depth = len(stack)
            if depth in (1, 2) and e["name"] not in ("ThreadControllerImpl::RunTask", "RunTask"):
                # Depth 1 is under RunTask; depth 2 catches events under a
                # RunTask wrapper's single child.
                parent = stack[-1]["name"] if stack else ""
                if depth == 1 or parent in ("ThreadControllerImpl::RunTask", "RunTask"):
                    incl[e["name"]] += e["dur"] / 1000
                    count[e["name"]] += 1
            if e["name"] in ("FunctionCall", "v8.callFunction", "EvaluateScript", "TimerFire", "FireAnimationFrame", "EventDispatch", "HandlePostMessage"):
                d = e.get("args", {}).get("data", {})
                k = f'{e["name"]} {d.get("url", "").split("/")[-1] or d.get("type", "")}:{d.get("functionName", "") or d.get("type", "")}'
                fn[k] += e["dur"] / 1000
            stack.append(e)
        print("  by event (ms/s, count/s):")
        for k, v in sorted(incl.items(), key=lambda kv: -kv[1])[:top]:
            print(f"    {v / span_s:8.2f}  {count[k] / span_s:7.1f}  {k}")
        if fn:
            print("  script entry points (ms/s, inclusive, may nest):")
            for k, v in sorted(fn.items(), key=lambda kv: -kv[1])[:top]:
                print(f"    {v / span_s:8.2f}  {k}")


if __name__ == "__main__":
    main()
