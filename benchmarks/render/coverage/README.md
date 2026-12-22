# Geometry, overlap and sparse updates · 18 December 2026

[Results](../results/coverage.json) · [Prior scaling test](../many/README.md)

## Decision

Prioritize fewer emitted segments at a verified error bound. Keep the
CPU packer as the reference and retain dirty GPU gathers for upload
pressure. Test the existing coarser retained levels at actual view scale
against the current fixed 16× level. Compare at equal input, retaining
spikes, gaps, reversals, shared endpoints and full-resolution picking.
The density sweep adds subdivisions. It cannot predict savings from
removing any of the original segments.

### Plot pass GPU medians in milliseconds

| Control | Forward | Reverse | Alternating | Quad area in Mpx |
|---|---:|---:|---:|---:|
| 254,855 segments | 4.39 | 4.98 | 4.98 | 3.95 |
| 509,710 | 8.52 | 8.78 | 9.50 | 6.21 |
| 1,019,420 | 10.42 | 12.45 | 20.25 | 10.77 |
| Clipped 1× | 2.82 | 2.56 | 2.49 | 0 |
| Clipped 2× | 4.92 | 4.23 | 4.85 | 0 |
| Clipped 4× | 9.63 | 11.24 | 8.72 | 0 |
| Tight padding | 6.19 | 4.98 | 4.85 | 2.99 |
| Wide padding | 7.08 | 6.49 | 6.68 | 20.60 |
| Coincident | 6.95 | 6.26 | 6.29 | — |
| Spread | 8.39 | 4.98 | 5.31 | — |

Even clipped, costs rose with segment count. The visible 4× result
varied substantially by run, so avoid extrapolating a fixed per-segment
cost. Wide padding increased work consistently. Tightening the existing
padding saved no reliable time. The overlap ranking reversed between
sweeps, so these runs do not support adding an overlap-specific path.

### Editing medians per frame

| Changed | Packing | Worker preparation µs | Upload B | Chrome CPU ms |
|---:|---|---:|---:|---:|
|0|CPU|0.3|0|7.16|
|0|GPU|0.5|0|7.04|
|1|CPU|9.1|1,618|6.83|
|1|GPU|11.7|72|7.96|
|1|GPU full gather|12.7|68|6.78|
|10|CPU|46.4|13,318|7.75|
|10|GPU|42.6|709|6.89|
|100|CPU|353.7|147,197|7.14|
|100|GPU|303.7|6,796|7.82|

One dirty workgroup took 0.032–0.056 ms by window mean, compared with
0.120–0.126 ms for 100 workgroups on the same one-edit workload. The
full gather had lower total CPU in those four windows. Narrowing updates
reduced preparation and transfers without a consistent overall CPU win.

Across 36 settled captures, all ten GPU versus CPU image pairs matched
exactly. One sparse edit was completely hidden at one phase and visible
at the other. Padding preserved RGB exactly. Collinear subdivision changed
at most one RGB level. Clipped controls agreed and the two spatial
arrangements produced different images with equal segment counts.

## Controls

Use the same M5, headless Chrome 158, WebGPU Metal, optimized Wasm SIMD,
live coax camera and 960 × 192 plot at DPR 1 as the scaling test. Every
pass draws 100 moving traces in 100 calls. Each trace retains 65,536
samples. A common cursor drives distinct motion in the vertex shader,
except for the matched overlap pair. Three shared color channels use
maximum coverage. This tests the renderer with a shared clock. It does
not time 100 document components or independent compositing layers.

* **Density.** Split each retained segment into two or four collinear
  segments in the vertex shader. Each still draws a two-triangle quad.
  The path and width are unchanged. A 1 × 1 scissor in an empty corner
  removes plot pixel coverage while keeping the draw commands. This
  leaves vertex processing, clipping and other GPU work. Scissoring
  can change tile processing, so subtraction cannot isolate shader time.
* **Overdraw.** Vary quad padding at constant segment count. The analytic
  stroke has a 0.75 px radius and 0.5 px filter radius. Padding beyond
  1.25 px adds area that contributes zero coverage. The [offline replay](area.rs)
  sums rectangle areas before integer rasterization. Those estimates
  exclude hardware helper lanes and are independent of translation.
  Separately, draw 100 copies of one moving waveform either coincident
  or shifted vertically by integer offsets from −24 to +24 px. This
  changes overlap while preserving total quad area and segment count
  within the pair. The two copies of this workload share motion and
  use a different source distribution from the density test.
* **Sparse edits.** Change one sample in each of 0, 1, 10 or 100 traces
  per pass. Rotate the first affected series by 37 each frame. Compare
  CPU packing with a GPU gather using a list of changed series IDs.
  The full gather reuses an identity list. The one-edit control named
  `gpu-100-all` updates a single block and reruns all 100 workgroups.
  All other GPU cases dispatch one workgroup per changed series. Clean
  traces keep their gathered indices and indirect draw arguments.
  All 100 traces still move and are rasterized on every pass.

The [archive patch](patch.py) extends the previous packer. The CPU
measurements use four warmed 1.2 s windows per edit case over two launches
with reversed order. Chrome CPU sums process CPU deltas per worker frame.
Preparation measures elapsed time on the worker including queue writes.
Bytes cover XY, index, block metadata and dirty ID uploads, excluding
uniforms and internal GPU reads and writes. Setup is excluded.

GPU timestamps come from two separate launches in opposite order, with
one 1.2 s window per case per launch. The hook checks actual WebGPU draws
and gather workgroup counts. A [third launch](cycle.js) alternates the
geometry controls in forward and reverse order, changing the vertex bank,
instance count and scissor at draw time with the buffers held fixed. Each
family runs for 6.5 s. Compare only within this diagnostic. GPU timestamps
are quantized at about 66 µs, and a zero median can hide small costs.
Timings exclude browser presentation and do not predict M2 frame rates.

## Reproduction

Follow the [prior prerequisites](../multiscale/README.md#reproduction)
with Vite on port 5379 and the private fixture. From the repository root run

```sh
bash benchmarks/render/coverage/run.sh
PROFILE=wasm-bench BACKENDS=webgpu .claude/skills/run-iron/build.sh
```

The first command restores served Wasm on exit. The second restores
the shared build. Keep screenshots and raw logs private. The [validator](check.py)
exports measurements and plot differences without the fixture.
