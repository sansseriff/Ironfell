# Resolution-aware drawing of retained series · 18 December 2026

[Measurements](../results/resolution.json) · [Retained series control](../series/README.md)

## Method

The same three translated traces run over the live coax 3D animation.
All modes use the previous retained primitive with full source arrays,
tiny document placeholders and the same Bevy command encoder, coverage
shader, camera composition and GPU allocation. The control draws every
source segment. Only the two reduced modes trim the draw range to the
viewport. A zoom of one fits the entire trace, isolating reduction there.
At 16× both culling and reduction can contribute.

[Level selection](lod.rs) partitions nondecreasing projected X into
intervals one or half a physical pixel wide. The grid moves with the
data so a fractional pan needs no rebucketing. A bin retains its first
and last samples and the low and high interior samples in source order.
Keeping four distinct slots when possible makes the layout independent
of Y. Short bins retain every sample. Each gap boundary starts a new bin.
The output stays within four samples per occupied interval per continuous
run. Frequent gaps can defeat this bound across runs.

Source indices stay on the CPU. Picking inverts the current placement
and zoom and searches all original samples. A gap returns no hit. A
binary search limits the GPU draw to visible segments with a stroke
margin and neighboring endpoints. Y edits recompute and upload only
affected bins. X or gap topology edits invalidate the layout. Zoom
changes rebuild the entire level, including offscreen bins. This tests
one retained scale at a time. It does not implement a multiscale cache.

The [patcher](patch.py) changes a disposable archive. The [driver](../../../.claude/skills/run-iron/plot.mjs)
uses the previous benchmark transport. All timings exclude initial
publication. The new ninth counter totals submitted segment instances,
including degenerate gap segments. CPU time sums all Chrome process
deltas per worker frame. Worker elapsed overlaps CPU. Separate GPU
timestamp windows measure the span from mesh preprocessing through
final upscaling, excluding presentation. Passes overlap on Metal.

## Results

Apple M5, headless Chrome 158, Metal WebGPU, optimized SIMD Wasm,
960 × 714 CSS viewer. Each trace has 65,536 samples unless indicated.
Four 1.25 s windows per main condition in two reversed launches and
two per secondary condition. The 1× pose capture also collected three
short diagnostic windows excluded from the comparisons. Each GPU
condition has one separate window. All numbers are medians.

| Workload | GPU ms full / 1 px / ½ px | Chrome CPU ms full / 1 px / ½ px |
|---|---|---|
| Fractional motion | 7.01 / 1.05 / 1.38 | 7.05 / 6.87 / 7.34 |
| Motion plus 128 changing samples | 6.62 / 1.05 / 1.38 | 6.88 / 7.34 / 7.03 |
| Motion at 2× DPR | 6.29 / 2.56 / 2.88 | 7.70 / 8.03 / 7.68 |
| Motion at fixed 16× zoom | 2.62 / 1.11 / 1.18 | 7.77 / 7.97 / 7.44 |
| Motion with 16,384 points | Unmeasured | 5.90 / 7.46 / 7.57 |

At 1× the full renderer submitted 196,605 segments per frame versus
9,792 and 19,584. A 128-point update wrote 1,024, 64 and 128 bytes
respectively. Motion alone wrote no sample bytes. Main worker elapsed
was 3.23, 3.19 and 3.22 ms. Chrome CPU windows overlap in the large
motion case. Both reduced modes used more CPU in the smaller two-window
control. GPU and CPU times overlap and should never be summed.

## Continuous zoom and quality

The sweep issued 90 paced scale changes from 1× to 16× and back in
1.5 seconds. Full / pixel / half-pixel worker elapsed was 3.41 / 4.12 /
4.22 ms. Chrome CPU including command transport was 8.78 / 8.52 /
9.50 ms. Average sample bytes per coverage pass rose from zero to
480 kB and 809 kB. The reduced cases repeatedly rebuilt and uploaded
all three levels. This cost is absent during fixed-scale motion.

[Settled tests](poses.mjs) compare against the full retained GPU path,
which itself differs from Vello. Across 20 reduced images the smooth
1× chart had peak channel differences of 23 and 7 out of 255 for
pixel and half-pixel bins. At 2× they were 12 and 3. The adversarial
trace has two single-sample spikes, a gap and 300 fast reversals.
Both spikes and the edited peak remained visible. The sampled gap
was empty and 108 nearest-X checks, including misses inside the gap,
agreed with the original indices or expected miss. The first pilot
tested a reset mode before graph placement was refreshed. The final
driver changes placement after each switch and returns to the fixed pose.

At normal zoom the adversarial trace reached peak differences of 147
and 86 at 1× DPR, 173 and 74 at 2×. At 16× zoom the half-pixel
images matched the reference exactly on both displays. Keeping the
extrema does not guarantee accurate connecting edges. These tests do
not cover arbitrary input, actual pointer routing, M2 or 5K displays.

## Decision

Use half-pixel intervals as the next experimental control. They cut
the large 1× GPU span about 80% and gave smaller errors than pixel
intervals. Keep the full source for inspection. Next retain reusable
levels across zoom, select the coarsest level meeting a projected
error limit and refine intervals where the simplified segments miss
rapid reversals. Recheck continuous zoom, edits and visual error before
changing the production plot component.

## Reproduction

Use the [previous prerequisites](../series/README.md#reproduction)
and run from the project root with the private fixture and Vite on 5379.

```sh
rustc --edition 2024 --test benchmarks/render/resolution/lod.rs -o /tmp/iron-lod && /tmp/iron-lod
bash benchmarks/render/resolution/run.sh
PROFILE=wasm-bench BACKENDS=webgpu .claude/skills/run-iron/build.sh
```

The two Rust tests include duplicate and log-transformed X, extrema,
invalidation, partial repair and viewport boundaries. Browser plots
use linear X. Keep raw screenshots local. The [validator](check.py)
exports only counters, hashes, timings and comparison summaries.
