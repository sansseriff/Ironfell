# Many independently animated scientific series · 18 December 2026

[Measurements](../results/many.json) · [Three-series control](../fragmentation/README.md)

## Decision

Bound draws per series. Use CPU packing as the reference implementation
for the next test. At 100 edited series it saved 29% of total Chrome CPU
against fragmented drawing, with all four windows below all four repair
windows. GPU gathering saved 18% by median and uploaded 22× fewer bytes
than CPU packing. Its CPU windows overlapped repair, including one
10.20 ms window. At ten series neither compact strategy saved total CPU.
These measurements do not establish a series-count switching threshold.

Median per frame with continued edits, in milliseconds except bytes and draws.

| Series | Layout | Draws | Chrome CPU | GPU process CPU | Worker | Plot GPU | View GPU | Upload B |
|---:|---|---:|---:|---:|---:|---:|---:|---:|
|10|Repair|2,560|7.03|2.13|3.28|1.31|1.90|601|
|10|CPU|10|7.51|1.93|3.42|0.52|1.05|16,723|
|10|GPU|10|7.20|2.00|3.42|0.52|1.05|680|
|50|Repair|12,800|8.43|3.23|3.29|4.33|4.78|2,995|
|50|CPU|50|8.09|1.90|3.27|2.49|3.28|79,820|
|50|GPU|50|7.24|1.96|3.20|2.36|2.82|3,395|
|100|Repair|25,600|9.56|4.41|3.58|8.78|9.31|5,995|
|100|CPU|100|6.82|1.85|3.28|4.98|5.87|150,810|
|100|GPU|100|7.85|1.99|3.34|4.65|5.57|6,793|

At 100 traces, recording fell from 588 µs to about 8 µs. CPU packing
increased preparation from 227 to 337 µs. The largest observed CPU
difference was in Chrome's GPU process. Motion alone with zero geometry
uploads also showed it, falling from 4.43 to 1.84 ms with CPU packing
and 2.02 ms with GPU gathering. Total CPU in that control was 9.25,
7.63 and 7.06 ms. Process deltas cannot identify individual driver calls.

The compact plot pass still took most of the GPU span. Next vary segment
density and overlap independently at fixed draw count and pixel density.
Also edit just one of 100 moving traces. The current gather dispatch
refreshes every series together, so sparse updates need a dirty list
before comparing production options.

Validation covered 48 CPU windows, 18 timestamp windows and 12 exact RGB
comparisons across two settled edits at each size. Six moving pairs
showed changes in both the chart and camera bands. Visual agreement
is between layouts on the same retained geometry. The trial does not
establish accuracy against unsimplified data or performance on M2.

## Experiment

Keep the live coax camera, axes, foreground cursor and existing Bevy
composition. Render 10, 50 or 100 traces in the same 960 × 192 coverage
texture. Each owns 65,536 XY samples, 256 source blocks and its own
retained segment ranges. Every other block starts with an edited point,
giving the fragmented layout 256 draws per series. This deliberately
repeats the previous adverse history on **every** series.

The [generator](many.rs) varies phase and frequency. The vertex shader
derives each horizontal translation from the series ID and the live
cursor, with a different phase and speed per series. The motion control
reuses geometry. Continued editing also changes one Y sample per series
per coverage pass. Starting blocks and odd strides distribute the edits
among the 128 previously modified blocks per series. All XY coordinates
stay on screen. Timing starts after initialization.

* Repair records each disjoint run directly.
* CPU packing splices changed blocks and uploads a suffix when lengths change.
* GPU gathering uses one compute dispatch with one workgroup per series,
  then one indirect draw per series. The compute pass runs only on changes.
  A bank of first-vertex values identifies the gathered ranges while keeping
  indirect first-instance zero. The [patch](patch.py) adapts the previous
  Rust packer and WGSL scan in a disposable archive.

All three use the same 16× level, 1/32 physical pixel tolerance, analytic
coverage and three shared color channels. Overlapping traces in the same
channel combine by maximum coverage. The buffer arena reserves 50 MiB
for XY and 75 MiB for indices in every layout, even with ten series.
This isolates steady-state scaling. It does not compare memory or startup.
The three document paths remain as composition anchors. Independent
series run inside the renderer on a shared clock. This does not exercise
100 reactive graph nodes, independent styling, picking or general occlusion.

## Measurement

M5, headless Chrome 158 WebGPU Metal, optimized Wasm SIMD, 960 × 714 CSS
viewer at DPR 1. Two browser launches sweep the matrix in opposite order.
A third repeats the 50 and 100 series edit cases twice with rotated layout
order. Each window follows 1.5 s warmup and samples 1.3 s. Chrome CPU sums
process CPU deltas per worker frame. GPU process CPU is included. Worker
elapsed overlaps these measurements. Preparation includes block repair and
queue writes. Recording includes the coverage render pass and its draws.
Both use elapsed microseconds per coverage pass.

A separate launch counts actual WebGPU calls and timestamps passes.
View span runs from mesh preprocessing through upscaling, excluding
presentation. Timestamps have roughly 66 µs granularity. Upload bytes
include XY, segment pairs and block metadata, excluding common uniforms
and internal GPU copies. A compute dispatch still reads and writes indices.

## Reproduction

Use the [same prerequisites](../multiscale/README.md#reproduction),
private fixture and Vite port 5379. Run from the repository root.

```sh
bash benchmarks/render/many/run.sh
PROFILE=wasm-bench BACKENDS=webgpu .claude/skills/run-iron/build.sh
```

The runner restores served Wasm on exit. The second command restores
the shared build. Keep raw captures private. [Validation](check.py)
exports timings and counters without the document or images.
