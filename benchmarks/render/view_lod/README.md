# Selecting retained resolution per view · 18 December 2026

[Measurements](../results/view_lod.json) · [Density and overdraw controls](../coverage/README.md)

## Decision

Use view scale to select among available representations. Keep a single
fine representation as the baseline and avoid eagerly building and
repairing five levels for every trace. The clearest payoff comes from
steep signals at overview scale. Next test a coarse overview built on
demand, with dirty blocks repaired only when a view requests them.
During construction a valid finer level can cover a coarser view. Never
draw stale geometry or use a coarser level beyond its error bound.

## What the renderer retains

The [benchmark](levels.rs) keeps original XY buffers and packed pairs of
sample indices on the GPU. One instanced draw per trace expands each pair
to two triangles covering a padded rectangle. The fragment shader computes
distance to the segment for analytic stroke coverage. The plot texture
is still cleared and redrawn when the traces move. A translation changes
a uniform. Zoom also changes the chosen index range. Neither operation
rewrites sample or index data. Original CPU samples answer nearest-X picks.

The fixed control builds a 16× level. The adaptive version builds levels
for 1×, 2×, 4×, 8× and 16×, and chooses the lowest upper bound covering
the current horizontal zoom. Both cull by visible blocks of 256 source
segments. Both use the [same encoder](../multiscale/tree.rs), which
preserves gaps and extrema and bounds chord error to 1/32 physical px at
the level's scale. Every changed interior sample repairs one block per
level. A length change also shifts and uploads the following packed suffix.
The benchmark edits interior samples only. A production implementation
would need to repair both blocks at a shared endpoint.

## Measurements

M5, headless Chrome 158 WebGPU Metal, optimized Wasm SIMD. One 960 × 192
plot at DPR 1 over live coax 3D. Each of 100 traces has 65,536 source
samples. The same view is tested at successive scales. No simultaneous
multi-view or 5K test. As in the [many-series test](../many/README.md),
the traces share a clock and three maximum-coverage channels. The smooth
case includes the prior 128 scattered changes per trace. The pulse case
repeats a steep Gaussian every 128 samples. The two layouts see identical
inputs, shader and 100 draw calls. The pulse case uses static data in
motion. Timings exclude initial builds.

| View | Fixed segments | Adaptive segments | Fixed plot GPU ms | Adaptive plot GPU ms |
|---|---:|---:|---:|---:|
| Smooth 1× | 254,855 | 208,714 | 4.98 / 8.59 | 4.00 / 3.34 |
| Smooth 2.5× | 121,411 | 119,088 | 1.90 / 2.20 | 1.51 / 3.47 |
| Smooth 8× | 38,686 | 38,518 | 0.46 / 1.25 | 0.59 / 1.25 |
| Smooth 16× | 19,953 | 19,953 | 0.20 / 0.79 | 0.39 / 0.79 |
| Pulses 1× | 2,061,796 | 628,473 | 17.40 / 19.50 | 8.91 / 8.45 |

Each pair shows two timestamp window medians. At 16× the geometry
is identical, illustrating the timing variation. The GPU plot pass
excludes presentation. CPU counters come from separate windows of
1.2 s each, 1.8 s for pulses. Chrome CPU sums process deltas per
worker frame and overlaps worker elapsed. There are two windows per
condition. No consistent total CPU advantage appeared.

For the 90-command 1× to 16× and back sweep, both layouts uploaded
zero geometry bytes. Mean submitted segments per pass fell from
112,892 to 104,492. Worker elapsed was 3.79 versus 3.64 ms and Chrome
CPU was 8.53 versus 9.05 ms.

| Changed traces at 1× | Fixed preparation | Adaptive preparation | Fixed index bytes | Adaptive index bytes |
|---|---:|---:|---:|---:|
| One | 7.3 µs | 24.4 µs | 1,430 | 7,070 |
| All 100 | 368 µs | 1,403 µs | 148,648 | 769,173 |

For all 100 edits worker elapsed rose from 3.47 to 4.50 ms. Smooth
index construction and queue writes at 1× took 35 versus 141 ms
initially. Smooth index payload grew from 1.02 to 4.78 MB and pulse
payload from 8.25 to 26.77 MB. The diagnostic reserves the same 125 MiB
index arena and 50 MiB XY buffer in both modes. Actual memory savings
require a different allocator. The fixed layout alone needs only 25 MiB
of index capacity at the same per-trace maximum.

### Same-buffer control and image checks

At 1×, no blocks are culled. A [diagnostic hook](alternate.js) recorded
each fixed draw length, then alternated the 16× and 1× banks in the
same adaptive buffers in fine/coarse/coarse/fine order. This avoids
rebuilding or switching scenes between measurements. The plot pass
medians were 3.93 versus 3.24 ms for smooth traces and 16.74 versus
6.55 ms for pulses. The timestamp query is asynchronous and skips
frames while pending, so these are unpaired sample medians. There
were 101/104 timed smooth passes and 54/89 pulse passes respectively.
The four 3.6 s windows include two calibration windows. The 16× bank
here refers to stored precision, while the actual camera zoom stays 1×.

[Settled poses](poses.mjs) compare the chart against the same stroke
shader using all original adjacent samples. Across 40 comparisons
the largest absolute RGB channel difference was 11 on a 0–255 scale.
Spikes and rapid reversals remained visible, the gap center stayed
open, and returning to 1× restored the original image on the static
quality fixture. Selected and fixed images agreed exactly above 8×.
All 600 nearest-X probes on the first trace returned the original
sample or a gap miss. These are direct renderer queries, excluding
editor pointer routing. The checks include all-trace edits during
zoom. Settled frames cannot rule out temporal artifacts. [Validation](check.py)
also checks work counts and draw ranges through their segment totals.
The 32 CPU and 20 regular GPU windows are separate from the alternating
control, quality checks and three native tree tests.

## Reproduction

Use the [prior prerequisites](../multiscale/README.md#reproduction)
with the private fixture and Vite on port 5379. From the repository root run

```sh
rustc --edition 2024 --test benchmarks/render/multiscale/tree.rs -o /tmp/iron-tree && /tmp/iron-tree
bash benchmarks/render/view_lod/run.sh
PROFILE=wasm-bench BACKENDS=webgpu .claude/skills/run-iron/build.sh
```

The runner restores served Wasm on exit. The final build restores the
shared Cargo output. Keep raw screenshots and fixture private.
