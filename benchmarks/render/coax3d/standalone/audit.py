"""Count executed system bodies from the earlier executor trace, separate from CPU runs."""
from collections import Counter
import json
from pathlib import Path

trace = Path(__file__).resolve().parents[2] / "results/lifecycle-flame.json"
for run in json.loads(trace.read_text())["runs"]:
    nodes = run["nodes"]
    frames = nodes[0][2]
    # Parents are one-based. Each schedule may invoke other schedules.
    schedules = {i: node[1] for i, node in enumerate(nodes, 1)
                 if node[1].startswith("Schedule ")}
    hits = Counter()
    for parent, name, calls, ns in nodes:
        if parent not in schedules or name in ("Apply deferred commands", "Check conditions and dispatch"):
            continue
        hits[name.split("::")[0]] += calls
    print(run["task"], len(schedules), "schedule locations,", round(sum(hits.values())/frames, 2), "bodies/tick")
    if run["task"] == "direct":
        for namespace, count in hits.most_common():
            print(f"  {namespace:25} {count/frames:6.2f}")
