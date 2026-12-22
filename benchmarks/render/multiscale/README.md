# Retained levels for scientific traces · 18 December 2026

[Window data](../results/multiscale.json) · [Single-scale binning experiment](../resolution/README.md)

## What changed

The previous half-pixel method rebuilt all three sample buffers whenever
zoom changed. This [probe](patch.py) compares it with two ways to keep
an error-limited set of segments on the GPU alongside the original XY
arrays. It also runs the full-series control. The same browser, Bevy
encoder, distance shader, camera and live coax scene serve all modes.

* **Fixed** builds one representation for 16×, the highest tested zoom.
* **Tree** builds five independent representations for 1, 2, 4, 8 and
  16×. It selects the smallest upper bound covering the current zoom.
  Zoom changes select draw ranges without uploading new geometry.

The [Rust code](tree.rs) splits the original polyline at gaps, direction
changes and boundaries between blocks of 256 source segments. Within
each run, it recursively splits a chord in half until every intermediate
source point lies within 1/32 physical pixel of its projected segment.
That tolerance is an experimental quality choice. Reducing horizontal
scale cannot increase these distances. Both modes use the same rule
and keep the original indices for inspection. A 32-bit word stores two
16-bit endpoints, limiting this probe to 65,536 points per trace.

An edit replaces the affected blocks at every retained scale, including
both sides of a shared endpoint. Stable repair slots let the answer grow
without moving neighboring blocks. Binary searches on original X bound
drawing to visible blocks with a small margin. Adjacent GPU ranges
coalesce into one draw. Both modes are benchmark-only and assume sorted
X, a fixed DPR and horizontal zoom in the tested range.

## Measurements

M5, Chrome 158 headless, WebGPU on Metal, optimized SIMD Wasm, three
65,536-point traces over live 3D in a 960 × 714 CSS viewer. The zoom
sweep sends 90 requests from 1× through 16× and back over 1.5 seconds.
Median of four warmed windows from two reversed launches per zoom mode.
Fixed-scale motion and streaming use two 1.25 s windows per mode.
Chrome CPU sums process deltas per worker frame. Worker elapsed overlaps
it. Separate timestamp windows measure the span from preprocessing to
final upscaling, excluding presentation. These are not FPS measurements.

| Zoom sweep | Chrome CPU ms | Worker ms | Worker p95 ms | Mean submitted segments per pass¹ | Geometry bytes per pass¹ |
|---|---:|---:|---:|---:|---:|
| Full | 8.23 | 3.40 | 3.97 | 196,605 | 0 |
| Half-pixel bins | 9.20 | 4.16 | 5.07 | 21,160 | 808,519 |
| Fixed | 8.23 | 3.27 | 3.82 | 3,358 | 0 |
| Five levels | 8.31 | 3.26 | 3.93 | 3,128 | 0 |

¹ Median of window means. Uniform writes continue in all modes.

Both retained modes removed the zoom rebuild and cut worker time by
about 0.9 ms. The 0.01 ms difference between them is too small to
distinguish. Neither demonstrated a total CPU advantage over full
geometry during zoom.

| Smooth geometry, all traces | Fixed | Five levels |
|---|---:|---:|
| Initial index data | 30,256 B | 142,864 B |
| Index preparation and queue writes | 1.28 ms | 5.97 ms |
| Segments at 1× | 7,564 | 6,286 |
| Blocks repaired per centered 128-sample update | 2 | 10 |
| Additional index bytes per update | 131 | 489 |
| Index repair and writes | 8 µs | 27 µs |

Initial preparation uses six mode entries, excluding input transport,
raw XY writes and pipeline creation. Timings are from the Wasm worker.
Each steady update also writes 1,024 raw bytes. The same input through
half-pixel bins wrote 128 bytes. The fixed and five-level streaming
medians were 6.70 and 7.60 ms total CPU and 3.13 and 3.11 ms worker.

All modes in this build reserve the same 7.5 MiB GPU index arena,
including worst-case repair slots. One scale needs 1.5 MiB at that
capacity. Raw XY storage is another 1.5 MiB. CPU block ranges occupy
6 KiB per scale across three traces, excluding allocation overhead.
These are calculated buffer sizes and measured upload counts, not
resident process memory.

| GPU view span, ms | Full | Half-pixel | Fixed | Five levels |
|---|---:|---:|---:|---:|
| Smooth, 1× DPR | 6.49 | 1.38 | 1.05 | 0.92 |
| Smooth, 2× DPR | 6.23 | 2.88 | 2.36 | 2.29 |
| Fixed 16× zoom | 3.28 | 1.18 | 0.92 | 0.85 |
| Steep Gaussian pulses | — | — | 2.59 | 1.67 |

The first three rows use one timestamp window each. At 16× the
two retained versions select identical geometry. Their difference
is about one 66 µs timestamp step. The pulse control repeats a steep
Gaussian every 128 samples and uses two reversed windows per mode.
Five levels drew 24,501 segments versus 74,163, reducing the GPU span
35%. This is the clearest reason to keep multiscale selection available.

## Checks and decision

Across 60 settled image comparisons, the two error-limited modes
differed by at most eight RGB levels from the full retained shader,
including rapid reversals, fractional zoom around level boundaries
and an edit followed by zooming back out. The old half-pixel method
reached 86. Both source spikes and the edited spike remained visible.
The gap stayed open. All 336 nearest-X checks passed including gap
misses. These checks use synthetic data and the shared shader as
reference. They do not establish Vello parity, pointer routing,
absence of temporal artifacts, M2 performance or native 5K behavior.

The Rust stress test uncovered a draw-count problem. Editing alternating
blocks of one visible trace turned one draw into 16 after eight edits,
64 after 32 and 256 after 128. A full repack restored one. This is a
count from the range generator, without browser timings for that case.

Keep one fine representation as the baseline within a bounded zoom
range. Test adding coarser levels on demand when projected simplification
saves enough GPU time to repay construction and maintenance. First
compare a packed index buffer with localized compaction against the
repair slots under scattered edits. Require bounded draw counts,
preserved gaps and extrema, and measured setup and frame costs before
integrating with the standard component.

## Reproduction

Use the [previous prerequisites](../resolution/README.md#reproduction)
with the same private fixture and Vite on 5379. Run from the root.

```sh
rustc --edition 2024 --test benchmarks/render/multiscale/tree.rs -o /tmp/iron-tree && /tmp/iron-tree --nocapture
bash benchmarks/render/multiscale/run.sh
PROFILE=wasm-bench BACKENDS=webgpu .claude/skills/run-iron/build.sh
```

[Validation](check.py) exports metrics only. Keep screenshots and
fixture private. The final four counters are index bytes, blocks
encoded, index preparation microseconds and draws. Setup covers the
800 ms before sampling and includes animation. Initial index costs
use static-data modes only. The browser suite covers 36 CPU windows
and 18 GPU windows. The three Rust tests exercise duplicate and
log-projected X, culling, error, incremental repairs and fragmentation.
