# iron_engine · first demo qualification

21 December 2026, M5, Chrome 158 Metal WebGPU. This qualifies the retained
web editor for a specific set of demo workloads. The frozen engine provides
reference pictures only.

## 5K controls

[Driver](../../../.claude/skills/run-iron/retained-passes.mjs) · [16 windows](retained-passes.jsonl).
Run with COUNTERS as in [the 5K setup](retained-5k.md) and DISPLAY_XY=1850,-150
after checking the current LG origin. 5120 × 2880 premultiplied WebGPU worker
canvas, 2560 × 1440 CSS pixels at 2× on the 60 Hz scaled LG. The control
uses a fullscreen gradient triangle and a textureLoad composite to isolate
work without Iron, DOM overlays, textures from other cameras or scene traversal.
A 4× pass discards the multisampled attachment after resolving. Two runs in
reverse order, 600 ms warmup, 2.3 s CPU counter window, then 1.3 s with
WebGPU timestamp queries and queue callbacks. Values below average the two
runs. The GPU column is the mean of the median timestamp spans in milliseconds,
from the first pass to the last. Queries are quantized. CPU is summed Chrome
process time, excluding WindowServer, in ms per worker submission.

| WebGPU control for iron_engine | GPU ms | Chrome CPU ms | M instructions |
|---|---:|---:|---:|
| Empty submission | — | 1.62 | 2.30 |
| Clear offscreen | 0.10 | 1.82 | 1.91 |
| Clear canvas | 1.05 | 5.68 | 14.97 |
| Triangle offscreen | 1.18 | 1.74 | 1.75 |
| Triangle to canvas | 1.05 | 6.50 | 14.82 |
| 4× resolve to canvas | 1.11 | 6.54 | 14.67 |
| Triangle to panel, composite | 4.10 | 5.21 | 15.20 |
| 4× resolve to panel, composite | 3.31 | 4.77 | 15.03 |

* MSAA plus resolve added about one timestamp quantum to the simple direct
  pass. This does not separate sample shading from resolve or predict dense
  overlapping paths. Keep the current AA defaults.
* A full-size panel plus composite added ~2.2–3.0 ms of GPU span. The real
  panels can be smaller and allow unchanged siblings to skip redraws. Retain
  them until a single-view direct path proves the same clipping and colors.
* Even a canvas clear costs ~13 M more instructions than clearing offscreen.
  This measures the browser path including canvas acquisition, synchronization
  and presentation. It cannot identify a single responsible operation.
  The variability of CPU time precludes inferring CPU savings from the panel runs.

## Editor checks

[Reference comparison](retained-vq.jsonl) · [Replay](../../../.claude/skills/run-iron/retained-vq.ts)
· [Gallery](../../../.claude/skills/run-iron/retained-gallery.mjs).
Set VQ to the local vq-1 directory. Each arm-b turn document runs its own JS
models in a live Store, with the original viewer sizing and appearance changes.
The low-pass filter and battery use 2D paths, controls, labels and code-model
output. The beam and heatsink add embedded cameras, meshes and 3D lines.
No screenshot is supplied to the renderer. Check both turns × 1600/900 ×
light/dark against the original Bevy/Vello PNGs. Compare common pixels at
the same origin, allowing four pixels of dock rounding. Fail at mean RGB
absolute error ≥3/255 or ≥2% pixels with weighted channel error ≥32.
These are regression tolerances chosen for this suite. They allow localized
errors. The reference itself crops narrow pages. Adaptive layout, rebuilding
the documents through an agent and rerunning blind judging were outside scope.

32 comparisons passed. The first run exposed white 3D clear colors covering
up to 59% of a dark narrow page. The corrected worst per-image mean was
0.695/255 and largest fraction over threshold was 0.214%. [Gallery checks](retained-gallery.jsonl)
covered 27 distinct views in light 1× and dark 2× with three motion checks
per pass. They check identity, nonblank pixels, uniqueness and errors, not
pixel parity for every gallery page. Inspect contact.png alongside report.json.
The editor script checks nested clips, single opacity over overlapping siblings,
gradient direction, raster color and bytes, last cube visibility beyond 1024,
shared primitive upload bound, release and reopen. Five Metal forward tests
passed including forced paging, independent cameras and sparse scalar updates.
The emoji test covered twelve COLR samples, six imported SVGs and flag interiors.

[High-refresh spot check](retained-demo-pan.jsonl) after the paint changes,
before final primitive sharing. Animated Coax plus pan and the 2048 grid
both drew at 144/s with 5120 × 2880 textures downscaled to the ARZOPA.
This does not establish physical 5K 144 Hz or the whole-browser savings goal.
