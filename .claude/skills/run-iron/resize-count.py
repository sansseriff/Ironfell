"""Summarise a native resize self-test log (IRON_NATIVE_RESIZE_TEST):
view positions received and surface resizes between the sweep marks.
    python3 resize-count.py < log"""
import json, sys

inside, panels, surface, end = False, 0, 0, None
for line in sys.stdin:
    if line.startswith("IRON_NATIVE_TEST "):
        mark = json.loads(line.split(" ", 1)[1])
        if mark.get("mark") == "sweep start":
            inside = True
        elif mark.get("mark") == "sweep end":
            inside, end = False, mark
        elif mark.get("errors"):
            print("errors:", mark["errors"])
    elif inside and line.startswith("IRON_PANEL_VIEWPORT"):
        panels += 1
    elif inside and line.startswith("IRON_SURFACE_RESIZE"):
        surface += 1
if not end:
    sys.exit("no 'sweep end' mark")
steps, seconds = end["steps"], end["seconds"]
print(json.dumps({"steps": steps, "seconds": seconds, "viewPositions": panels, "perSecond": round(panels / seconds, 1), "surfaceResizes": surface}))
