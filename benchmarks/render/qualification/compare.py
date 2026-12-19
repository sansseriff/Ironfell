"""Compare two matched native qualification summaries without averaging away regressions."""

import argparse
import json
from pathlib import Path


def compare(before, after, limit):
    for key in ("adapter", "platform", "scene_sha256", "samples", "launches", "skia", "thorvg"):
        if before[key] != after[key]:
            raise ValueError(f"unmatched {key}")
    if any(row[2] == "iron" for report in (before, after) for row in report["failures"]):
        raise ValueError("resolve the Iron pixel failures before comparing speed")
    old, new = (report["timing"]["iron"] for report in (before, after))
    if old.keys() != new.keys():
        raise ValueError("unmatched cases")
    rows = []
    for case in sorted(old):
        for metric in ("submit_ms", "drained_ms"):
            for percentile in ("p50", "p95"):
                a, b = (results[case][metric][percentile] for results in (old, new))
                delta = 100 * (b / a - 1)
                rows.append((case, metric, percentile, a, b, delta, delta > limit))
    return rows


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("--max-increase-percent", type=float, required=True)
    args = parser.parse_args()
    comparisons = compare(
        json.loads(args.before.read_text()), json.loads(args.after.read_text()), args.max_increase_percent
    )
    print("case,metric,percentile,before,after,percent_increase,over_limit")
    for case, metric, p, a, b, delta, over in comparisons:
        print(f"{case},{metric},{p},{a},{b},{delta:.2f},{over}")
    raise SystemExit(int(any(row[-1] for row in comparisons)))
