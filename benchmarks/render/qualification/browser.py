"""Exercise the real app. Run separately from the native timing process."""

import argparse
import json
import os
import subprocess
from pathlib import Path

import numpy as np
from PIL import Image

DRIVER = Path(__file__).resolve().parents[3] / ".claude/skills/run-iron"
STEPS = [
    "base",
    "pan-4",
    "pan-16",
    "pan-32",
    "pan-48",
    "pan-24",
    "pan-0",
    "return",
    "fractional",
    "undo",
    "resize",
    "restore",
]


def compare(folder, gfx):
    def read(mode, label):
        return np.array(Image.open(folder / f"{gfx}-{mode}-{label}.png").convert("RGB"), dtype=np.int16)

    stats = [json.loads((folder / f"{gfx}-{mode}-stats.json").read_text()) for mode in [0, 1]]
    failures = []
    if any(s["displayed"] for s in stats[0].values()):
        failures.append("live control displayed tiles")
    if not any(stats[1][step]["displayed"] for step in STEPS if step.startswith("pan-")):
        failures.append("no tiles displayed while panning")
    result = {}
    base = read(0, "base")
    for step in STEPS:
        live, atlas = read(0, step), read(1, step)
        delta = np.abs(live - atlas)
        bad = int((delta.max(axis=2) > 5).sum())
        result[step] = {
            "mae": float(delta.mean()),
            "max": int(delta.max()),
            "over_5": bad,
            "tiles": stats[1].get(step, {}).get("displayed"),
        }
        if bad > 16 or delta.mean() > 0.01:
            failures.append(step + " cache disagreement")
        if step in ("return", "pan-0", "restore", "undo") and not np.array_equal(live, base):
            failures.append(step + " did not return to the initial image")
        if step in ("pan-48", "fractional") and np.abs(live - base).mean() < 1:
            failures.append(step + " did not move")
    return {"frames": result, "failures": failures}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path)
    parser.add_argument("--dpr", type=int, choices=[1, 2], default=1)
    args = parser.parse_args()
    folder = args.out.resolve()
    folder.mkdir(parents=True, exist_ok=False)
    env = {
        k: v
        for k, v in os.environ.items()
        if k
        not in {
            "ATLAS",
            "GESTURE",
            "PAN_CPU",
            "COAX_FIXTURE",
            "EMBEDDED",
            "WASM_PAIR",
            "GRADIENTS",
            "DENSE",
            "LIVE_MESH",
        }
    }
    base = env.get("BASE", "http://localhost:5379/Ironfell/")
    report = {}
    for gfx in ("webgpu", "webgl2"):

        def run(label, cmd, gfx=gfx, **extra):
            log = folder / f"{gfx}-{label}.log"
            with log.open("w") as f:
                subprocess.run(
                    ["bun", *cmd],
                    cwd=DRIVER,
                    env=dict(env, GFX=gfx, **extra),
                    stdout=f,
                    stderr=subprocess.STDOUT,
                    check=True,
                    input=(DRIVER / "smoke.txt").read_bytes() if label == "smoke" else b"",
                )
            if label == "smoke" and log.read_text().count("assertion passed") != 6:
                raise RuntimeError(f"incomplete smoke {log}")

        run(
            "smoke",
            ["run", "drive.ts"],
            GPU="1",
            SIZE="1680x1000@1",
            URL=base + "?gfx=" + gfx + "&showcase=0&demo&bevy=debuglog",
        )
        run("edit", ["retained-line.mjs"])
        run("dense", ["retained-line.mjs"], DENSE="1", LIVE_MESH="1")
        run("emoji", ["emoji.mjs"], DPR=str(args.dpr), OUT=str(folder / f"{gfx}-emoji"))
        for mode in ("0", "1"):
            prefix = str(folder / f"{gfx}-{mode}-")
            run(mode, ["emoji.mjs"], ATLAS=mode, DPR=str(args.dpr), OUT=prefix + "base", GESTURE=prefix)
        report[gfx] = compare(folder, gfx)
        print(gfx, report[gfx]["failures"], flush=True)
        (folder / "browser.json").write_text(json.dumps(report, indent=2) + "\n")
    if any(r["failures"] for r in report.values()):
        raise SystemExit(1)


if __name__ == "__main__":
    main()
