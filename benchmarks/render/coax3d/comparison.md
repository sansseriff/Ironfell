# JavaScript, canvas composition and live coax CPU

17 December 2026 · M5 · Chrome 158 · WebGPU · 1600×1000 at 1× · about 60 ticks/s

**Keep the existing renderer.** JavaScript encoded the replay faster, but the
difference in total CPU was small compared with run variation. Combining the
last two passes gave no consistent saving. Neither change closes the 50% gap.

## Chrome CPU milliseconds per worker tick

| Workload | Headless | Windowed |
|---|---:|---:|
| Standalone JS worker, no draw | 0.35 | 0.42 |
| Standalone JS changing clear | 3.19 | 3.62 |
| Standalone JS lit rotating cube | 3.03 | 3.71 |
| Iron replay loop, no draw, page animation callbacks suspended | 0.72 | 0.71 |
| Iron replay loop, no draw | 1.26 | 1.28 |
| Coax replay, Rust wgpu | 4.61 | 4.78 |
| Coax replay, JS WebGPU | 4.46 | 4.70 |
| Coax replay, Rust composite directly to canvas | 4.51 | 5.08 |
| Live main schedules, no camera capture or drawing | 4.73 | 5.70 |
| Live direct camera | 7.41 | 8.45 |
| Live direct camera, composite directly to canvas | 7.59 | 8.48 |

Each row is an independent workload. Medians of three process CPU deltas
divided by ticks, summed across Chrome processes. CPU time across cores can
overlap. GPU process CPU includes browser graphics services and says nothing
directly about GPU execution time or input latency. The standalone worker ran
144–145 ticks per 2.4 s sample, Iron 180–182 per 3 s. Samples followed 600 ms
of warmup. Iron reversed order in round two. No M2 or 120 Hz test.

## What the controls establish

- The [standalone cube](cube.wgsl) uses depth, one uniform and one draw on
  a blank page without Iron or Wasm. Two screenshots confirmed motion in
  both modes. Chrome's GPU process alone used 2.13 / 2.77 ms per tick.
  The clear and cube results swap order across launches. This is evidence of
  shared canvas costs, not a universal minimum.
- The [JS replay](webgpu.js) keeps Iron's worker and UI. It takes the same
  device, canvas, geometry, WGSL and 60 captured frames as the Rust probe.
  Both draw 66,504 indices in 11 draws and update four 160-byte records each
  tick. The fused Rust variant composites the camera and surround directly
  into the canvas, skipping an intermediate texture write and final paste.
  Viewer PNGs matched byte for byte across all three at frames 0 and 24 in
  each launch. Those two frames differed. Picking and latency remain untested.
- Median worker elapsed time through submission went from 0.29 / 0.32 ms
  in Rust to 0.20 / 0.19 in JS. The Rust headless CPU samples spanned
  4.20–4.94 ms and JS spanned 4.31–4.66. In Rust, the GPU process accounted
  for 2.71 / 2.72 ms and the renderer process 1.89 / 1.92 ms. These
  independently computed medians need not sum to the median total.
- Suspending page requestAnimationFrame chains left worker ticks and timer
  polls running. The first suspended samples hit 1.98 / 2.23 ms. Treat the
  median difference as a lead only. The control changes browser scheduling
  and cannot price a particular callback.

## Live work

With drawing disabled, the dedicated worker threads used 2.98 / 3.67 ms CPU
versus 0.29 / 0.29 in the idle replay loop. The live rows include application
systems running in Bevy's main schedules. They bypass Bevy rendering.
The following are elapsed timings per tick for **live direct camera**,
computed per sample before taking medians. They overlap and must not be added.

| Instrumented work | Headless | Windowed |
|---|---:|---:|
| PreUpdate | 0.87 | 0.95 |
| Motion advance | 0.42 | 0.51 |
| PostUpdate | 1.68 | 1.86 |
| PostUpdate model queries including collection | 0.61 | 0.64 |
| Document reconciliation without authored edits | 0.46 | 0.44 |
| Display list | 0.13 | 0.15 |
| Direct camera submission | 0.24 | 0.29 |

Only the signal model returned answers during the live windows, roughly one
per tick. No physics or cutaway answers were observed during steady playback.
This does not test an edit that changes a physics output. The reconciliation
timer is named `gesture_reconcile` and also runs during unattended playback.

**Next test** count which inputs actually change between advance and
PostUpdate query collection. Instrument the second document sync for affected
nodes and views. Skip a pass only when its inputs are unchanged, then compare
live CPU, same-frame drags, model replies, picking and output pixels. Keep
the [original baseline](../coax.md) for the 50% target.

## Reproduction

Use the [probe build and server](README.md#reproduction) and export
COAX_FIXTURE for the private replay. The cube runs independently. CHECK
writes local screenshots, which must stay outside the repo.

```sh
clang -O2 benchmarks/render/coax3d/threads.c -o /tmp/iron-threads
for mode in headless window; do
  BASE=http://localhost:5379/Ironfell/ WINDOW=$mode PROBE3D=1 CUTS=compare \
    MS=3000 RUNS=3 THREAD_CPU=/tmp/iron-threads CHECK=/tmp/match-$mode- \
    bun .claude/skills/run-iron/coax-cpu.mjs > /tmp/match-$mode.json
  WINDOW=$mode CUBE=1 CHECK=/tmp/cube-$mode- \
    bun .claude/skills/run-iron/canvas-cpu.mjs > /tmp/cube-$mode.json
done
```

Raw [headless Iron](../results/match-headless.json),
[windowed Iron](../results/match-window.json),
[headless cube](../results/cube-headless.json) and
[windowed cube](../results/cube-window.json).
