"""Report the original discrepancy and the paired macOS scheduling controls."""
import json
from pathlib import Path
from statistics import mean, median

def windows(file):
    with Path(__file__).with_name(file).open() as f:
        return [json.loads(line) for line in f if line.strip()]

def value(row, key, process):
    return row[key][process] if process else sum(row[key].values())

def ratios(rows, process, clock):
    return [mean(value(r, k, process) for r in rows)
            for k in (clock, "instructions", "cycles")]

if __name__ == "__main__":
    old = windows("retained-editor-c.jsonl")
    print("iron_engine WebGPU original window means: ms, M instructions, M cycles, IPC, GHz equivalent")
    for build in ("39fb63b7", "C"):
        for proc in (None, "renderer", "GPU"):
            t, i, c = ratios([r for r in old if r["build"] == build and r["n"]], proc, "ms")
            print(build, proc or "all", *(round(x, 3) for x in (t, i, c, i/c, c/t)))

    runs = windows("retained-rates.jsonl")
    print("iron_engine WebGPU medians: n, OS ms, M instructions, M cycles, P %, GHz equivalent, IPC, kernel ms")
    for load in (0, 1):
        for build in ("AB", "C"):
            samples = [r for r in runs if r["build"] == build and r["load"] == load]
            for proc in (None, "renderer", "GPU"):
                data = []
                for r in samples:
                    if abs(sum(r["os"].values()) / r["cpu"] - 1) > .02:
                        continue
                    t, i, c = ratios([r], proc, "os")
                    data.append((t, i, c, 100*value(r,"perf",proc)/t, c/t, i/c, value(r,"kernel",proc)))
                if not data:
                    raise ValueError("Missing control")
                print(build, load, proc or "all", len(data), *(round(median(v), 3) for v in zip(*data)))
