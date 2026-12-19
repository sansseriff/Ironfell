"""Run the five-engine path qualification and retain all failing images."""

import argparse
import hashlib
import json
import platform
import subprocess
from pathlib import Path

import numpy as np
import skia
from fixtures import PROBES, H, W, fixtures
from PIL import Image
from references import Thor, skia_frame

ENGINES = ("iron", "classic", "gpu")


def pixels(folder, name, case, i, prefix=""):
    data = np.fromfile(folder / f"{prefix}{name}-{case}-{i}.rgba", np.uint8).reshape(H, W, 4)
    if name == "classic":
        # Vello Classic stores straight alpha. All comparisons use premultiplied bytes.
        data[:, :, :3] = (data[:, :, :3].astype(np.uint16) * data[:, :, 3:] + 127) // 255
    return data


def metrics(actual, reference):
    delta = np.abs(actual.astype(np.int16) - reference)
    peak = delta.max(axis=2)
    # Edge band includes both sides of every transition in the independent
    # supersampled reference. Never classify a candidate-only mark as an edge.
    near = np.pad(reference, ((1, 1), (1, 1), (0, 0)), mode="edge")
    edge = np.zeros((H, W), bool)
    for y in range(3):
        for x in range(3):
            edge |= np.any(near[y : y + H, x : x + W] != reference, axis=2)
    return {
        "mae": float(delta.mean()),
        "max": int(peak.max()),
        "edge_mae": float(delta[edge].mean()) if edge.any() else 0,
        "bad_interior": int(((peak > 5) & ~edge).sum()),
        "large_error": int((peak >= 64).sum()),
    }


def checks(case, actual, m):
    issues = []
    if m["mae"] > 2 or m["edge_mae"] > 18 or m["bad_interior"]:
        issues.append("reference disagreement")
    if case == "basic":
        for x, y, color in PROBES:
            if max(abs(actual[y, x].astype(int) - color)) > 2:
                issues.append(f"analytic sample {x},{y}")
    return issues


def compare(folder, scenes, thor):
    report = {}
    failures = []
    for case, frames in scenes.items():
        report[case] = []
        for i, items in enumerate(frames):
            ref = skia_frame(items, 4)
            images = {name: pixels(folder, name, case, i) for name in ENGINES}
            images.update(skia=skia_frame(items, 1), thorvg=thor.render(items))
            measurements = {}
            for name, image in images.items():
                m = metrics(image, ref)
                issues = checks(case, image, m)
                if name == "iron":
                    fresh = pixels(folder, "fresh", case, i)
                    diff = metrics(image, fresh)
                    m["fresh_mae"] = diff["mae"]
                    m["fresh_max"] = diff["max"]
                    # A return from zoom keeps a finer tessellation. Permit
                    # small edge-only changes on that one frame.
                    if case == "zoom" and i == len(frames) - 1:
                        if diff["bad_interior"] or diff["mae"] > 1 or diff["max"] > 64:
                            issues.append("zoom return drift")
                    elif diff["max"]:
                        issues.append("stale retained frame")
                if issues:
                    failures.append([case, i, name, issues])
                    error = np.abs(image.astype(np.int16) - ref).max(axis=2)
                    Image.fromarray(np.minimum(error * 4, 255).astype(np.uint8)).save(
                        folder / f"{case}-{i}-{name}-error.png"
                    )
                    Image.fromarray(ref).save(folder / f"{case}-{i}-reference.png")
                measurements[name] = m
            report[case].append(measurements)
    return report, failures


def summarize(runs):
    summary = {}
    for name in ENGINES:
        engine = [r for r in runs if r["backend"] == name]
        summary[name] = {}
        for case in engine[0]["cases"]:
            rows = [r["cases"][case] for r in engine]
            stats = {}
            for key in ("submit_ms", "drained_ms"):
                stats[key] = {
                    f"p{p}": round(float(np.median([np.percentile(row[key], p) for row in rows])), 5)
                    for p in (50, 95, 99)
                }
            for key in ("setup_ms", "first_ms"):
                stats[key] = round(float(np.median([row[key] for row in rows])), 5)
            summary[name][case] = stats
    return summary


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--thorvg", required=True, type=Path)
    parser.add_argument("--launches", type=int, default=5)
    parser.add_argument("--samples", type=int, default=120)
    parser.add_argument("--strict", action="store_true", help="Fail on other engines’ pixel differences too")
    parser.add_argument("--seed", type=int, default=427)
    args = parser.parse_args()
    if args.launches < 1 or args.samples < 1:
        parser.error("samples and launches must be positive")
    folder = args.out
    folder.mkdir(parents=True, exist_ok=False)
    scenes = fixtures(args.seed)
    payload = json.dumps(scenes, sort_keys=True).encode()
    (folder / "scenes.json").write_bytes(payload)
    thor = Thor(args.thorvg.resolve())
    if thor.version != "1.1.4":
        raise RuntimeError(f"expected ThorVG 1.1.4, got {thor.version}")
    runs = []
    try:
        # Timings never include CPU references, readbacks or image comparisons.
        for n in range(args.launches):
            order = ENGINES[n % 3 :] + ENGINES[: n % 3]
            for name in order:
                run = json.loads(
                    subprocess.check_output([args.binary.resolve(), folder, name, str(args.samples)])
                )
                runs.append(run)
                (folder / f"{name}-{n}.json").write_text(json.dumps(run))
                for case, frames in scenes.items():
                    for i in range(len(frames)):
                        path = folder / f"{name}-{case}-{i}.rgba"
                        if n == 0:
                            path.rename(folder / f"first-{path.name}")
                        elif not np.array_equal(
                            pixels(folder, name, case, i), pixels(folder, name, case, i, "first-")
                        ):
                            raise RuntimeError(f"non-deterministic pixels {path} launch {n}")
                print(n + 1, name, flush=True)
        if args.launches == 1:
            for path in folder.glob("first-*.rgba"):
                path.rename(folder / path.name[6:])
        subprocess.run([args.binary.resolve(), folder, "fresh", "0"], check=True, stdout=subprocess.DEVNULL)
        quality, failures = compare(folder, scenes, thor)
    finally:
        thor.engine_term()
    (folder / "frames.json").write_text(json.dumps(quality, indent=2))
    worst = {
        case: {
            name: {k: round(max(frame[name][k] for frame in frames), 5) for k in frames[0][name]}
            for name in frames[0]
        }
        for case, frames in quality.items()
    }
    report = {
        "platform": platform.platform(),
        "adapter": runs[0]["adapter"],
        "skia": skia.__version__,
        "thorvg": thor.version,
        "seed": args.seed,
        "scene_sha256": hashlib.sha256(payload).hexdigest(),
        "launches": args.launches,
        "samples": args.samples,
        "failures": failures,
        "worst": worst,
        "timing": summarize(runs),
    }
    (folder / "summary.json").write_text(json.dumps(report, indent=2) + "\n")
    print(f"{len(failures)} failed frame checks. See {folder}/summary.json")
    if any(name == "iron" or args.strict for _, _, name, _ in failures):
        raise SystemExit(1)


if __name__ == "__main__":
    main()
