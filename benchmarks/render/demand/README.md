# On-demand retained series · 18 December 2026

[Integration decision](../../../plans/rendering/retained-series.md) · [Measurements](../results/demand.json) · [Eager levels](../view_lod/README.md)

## Decision

Proceed to a real `std:plot_line` integration. Keep the fine representation
current, refine an overview on demand and defer building intermediate levels
during continuous zoom. The lifecycle is useful independently of a specific
GPU packing strategy. Avoid making the 1 ms scheduling experiment a public
component setting.

## Experiment

The [series prototype](series.rs) accepts a full revision or a range
update against a known base. Each update reports the changed sample span.
The [renderer](patch.py) marks touching blocks in every built level. The
fine 16× level is always maintained. A view requests the lowest level
covering its zoom. A clean finer level draws immediately until the requested
level is ready. An absent level has no CPU pairs. Repeated dirty blocks
coalesce in a bit set. The probe assumes fixed length, sorted X, a single
view at a time, DPR 1 and horizontal zoom through 16×. The benchmark
producer owns 100 local stores. No component transport or document schema
changes ship here.

As in the previous test, M5, headless Chrome 158 WebGPU Metal, optimized
SIMD Wasm, 100 moving traces of 65,536 samples over live coax 3D. All modes
share the same normalized data, 100 draws, antialiasing, error tolerance
and worst-case 125 MiB index arena. Index payload and upload counts do
not measure resident GPU memory. Two warmed windows per condition in
opposite order within a launch. Chrome CPU sums process deltas per worker
frame. Worker elapsed overlaps it. Plot GPU timestamps use separate windows
and exclude presentation.

| Condition | Fixed 16× | Five eager | On demand |
|---|---:|---:|---:|
| Prepare one edit, µs | 11 | 28 | 15 |
| Prepare 100 edits, µs | 365 | 1,310 | 560 |
| Index uploads for 100 edits, KiB | 148 | 774 | 306 |
| Worker with 100 edits, ms | 3.65 | 4.42 | 3.76 |
| Chrome CPU with 100 edits, ms | 7.59 | 8.96 | 7.55 |
| Smooth overview index payload, MB | 1.02 | 4.78 | 1.85 |
| Pulse overview index payload, MB | 8.25 | 26.77 | 10.76 |
| Smooth plot GPU, ms | 4.49 | 3.44 | 3.65 |
| Pulse plot GPU, ms | 15.09 | 9.50 | 9.47 |
| Worker during zoom, ms | 3.60 | 3.42 | 4.21 |

Both coarse approaches submitted 208,714 smooth or 628,473 pulse segments
after settling. The smooth overview initially spent 29.6 ms preparing
fine indices and another 36.3 ms across subsequent passes versus 140 ms
up front for all five. The initial 29.6 ms still exceeds an interactive
frame budget and excludes source generation and XY upload. For 100 edits
the on-demand path repaired the fine and current levels. Both warmed
windows reached the requested precision without fallback. Total Chrome
CPU was variable. In smooth motion without edits the on-demand windows
were 8.49 and 11.80 ms versus 7.90 and 6.87 ms fixed. No general CPU win
or 50% end-to-end reduction is established.

The 90-command sweep started with a warm overview. Building intermediate
levels cost 0.82 ms and 19.4 kB of index uploads per pass, with 42.5%
of series draws using a finer fallback. The eager and fixed controls
needed no geometry writes. Refinement checks the clock before starting
each series, so a single series can overrun the target. It overran on
60 passes per sweep. A production scheduler must also handle fairness
under sustained edits, stopping refinement when demand disappears,
and explicitly requesting another pass when a paused view needs one.
The [paused test](poses.mjs) drives those passes manually.

## Return after edits

The paused test started at 16×. Both cold overviews took 34 requested
passes to finish. The first smooth pass used 99 fine draws and one coarse
draw. The maximum observed optional pass was 1.67 ms. A warm request
completed immediately with zero geometry writes.

After priming 1× and 4×, eight passes edited all 100 traces at 16×.
Neither inactive level was repaired during these edits. Returning to
each level repaired exactly 800 blocks across three passes. The first
overview pass used valid finer data for 57 traces, with the remainder
already repaired. A final visit to the overview required zero uploads.

All nine settled images matched eager rendering exactly. Across 17
first or settled comparisons against the unsimplified shader, maximum
RGB channel error was 11 on a 0–255 scale. All 135 original-index picks
passed. These checks cover the benchmark's placement and synthetic
producer, excluding production pointer routing and component transport.

## Reproduction

Use the [prior prerequisites](../multiscale/README.md#reproduction)
with the private fixture and Vite on port 5379. Run from the repository root.

```sh
rustc --edition 2024 --test benchmarks/render/demand/series.rs -o /tmp/iron-demand-test && /tmp/iron-demand-test
bash benchmarks/render/demand/run.sh
PROFILE=wasm-bench BACKENDS=webgpu .claude/skills/run-iron/build.sh
```

The runner restores the served files. The final build restores Cargo
output. Keep screenshots and raw logs private. The [validator](check.py)
exports measurements without the fixture. Extra counters 15–20 give new
series levels, repaired coarse blocks, finer draws, refinement µs, passes
with finer draws and passes exceeding the optional budget.
