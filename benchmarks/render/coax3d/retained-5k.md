# iron_engine WebGPU at 5120 × 2880

20 December 2026 · b233f9a6 · M5 Mac · Chrome 158.0.8127.37 with Metal.
[Measurements](retained-5k.jsonl) · [Driver](../../../.claude/skills/run-iron/retained-pan.mjs).
Ordinary editor and worker requestAnimationFrame. No forced CPU load.
The resolution is the whole transparent Iron canvas. The document panel
occupies part of it and the 3D camera occupies part of the document.
This is a mixed editor workload, not a fullscreen 5K mesh benchmark.

## Method

Hold the editor at 2560 × 1440 CSS pixels. Set Iron's existing render scale
to 1, 1.5 and 2 in fresh browser contexts. Check the engine canvas size at
both endpoints and intercept GPUCanvasContext.getCurrentTexture in a separate
diagnostic interval to verify the actual WebGPU texture dimensions.
Check window position, screen, viewport and DPR on page animation frames.
The 60 Hz LG HDR 4K uses a scaled 3008 × 1692 desktop at 2×. The Chrome
content area fills 5120 × 2880 backing pixels there. macOS scales the
desktop to the physical panel. No physical 5K panel was available.

Each row measures three separate intervals.

1. Three seconds of viewer redraws, worker tick timings and Chrome process
   CPU counters. CPU is summed across processes per viewer draw. This can
   overlap across cores and excludes WindowServer. GPU process CPU is CPU
   time spent by that process.
2. A 1.6 s compositor trace counts Display::DrawAndSwap and received frames.
   These events cannot establish unique visible frames or optical scanout.
3. For 1.6 s, time queue.submit through onSubmittedWorkDone resolution
   without awaiting it before drawing again. Includes backlog, driver work,
   IPC and callback scheduling. Excludes subsequent browser composition.
   This is a completion latency probe, not isolated GPU time. Do not add it
   to worker time or infer maximum FPS from its reciprocal.

Pan injects alternating ±12.5 CSS px wheel events directly in the worker.
Grid runs check colored pixels and exact reversal. Coax uses the local
fixture. No anti-aliasing settings, scene content or rendering code changed.

## Reproduction

Use the [high-refresh setup](retained-pan.md) with BASE, COAX_FIXTURE and
COUNTERS set. Recheck monitor positions first. Example for the LG:

```sh
DISPLAY_XY=1850,-150 WINDOW_SIZE=2560,1527 SCREEN_SIZE=3008,1692,2 \
  SCALE=2 CANVAS=5120,2880 TRACE=1 QUEUE_PROBE=1 SCENES=coax-pan,2048,coax \
  bun .claude/skills/run-iron/retained-pan.mjs
```

Repeat in order 2, 1, 1.5, 1.5, 1, 2 with CANVAS matching the scale
(2560,1440 at 1 and 3840,2160 at 1.5). Do not set MIN_HZ when measuring
missed deadlines. The audit's over10ms counts page intervals above 10 ms,
which is normal at 60 Hz.

## Results

Means of two windows per row, including means of per-window p95s.
CPU and millions of instructions are Chrome totals per redraw.
The grid is 2,048 panning rectangles. Coax animates with or without pan.

### LG at 60 Hz

| Canvas width | Scene | Draws/s | Swaps/s | Worker p95 ms | CPU ms | M instructions | Queue p95 ms |
|---:|---|---:|---:|---:|---:|---:|---:|
| 2560 | 2048 | 60.00 | 60.00 | 0.43 | 4.55 | 7.24 | 2.61 |
| 2560 | coax | 60.00 | 60.00 | 2.38 | 6.82 | 14.05 | 2.83 |
| 2560 | coax-pan | 60.05 | 60.00 | 2.28 | 6.40 | 12.44 | 2.77 |
| 3840 | 2048 | 60.00 | 60.00 | 0.44 | 5.22 | 8.80 | 3.94 |
| 3840 | coax | 60.05 | 60.00 | 2.37 | 7.74 | 17.56 | 3.97 |
| 3840 | coax-pan | 60.05 | 60.00 | 2.31 | 7.49 | 16.07 | 4.17 |
| 5120 | 2048 | 59.90 | 60.00 | 0.42 | 5.11 | 11.43 | 5.62 |
| 5120 | coax | 60.00 | 60.00 | 2.20 | 7.43 | 22.80 | 5.68 |
| 5120 | coax-pan | 60.00 | 60.00 | 2.29 | 7.57 | 20.80 | 5.54 |

Coax with pan at 1440p vs 5K puts nearly the entire increase in retired
instructions in Chrome's GPU process (6.54 to 14.89 M). Renderer process
instructions stayed at 5.87 to 5.88 M. Each pan replayed the retained page
once with no placement visits or batch uploads. The grid also shows a
large increase in completion time without a 3D camera. Investigate the 2D
multisample resolve, panel composition and browser presentation individually
before attributing this to the graph or 3D. CPU time varies between runs,
including 6.81 and 8.33 ms for Coax with pan at 5K.

### ARZOPA at 144 Hz, downscaled output

Repeat the 5K command with DISPLAY_XY=-180,1150 WINDOW_SIZE=1680,980
SCREEN_SIZE=1920,1080,1 FIT_5K=1. Reverse scene order on the second run.
Chrome CDP sets a 2560 × 1440 CSS layout with a 0.62014 fit scale. Iron
still renders at 2×. Check the real monitor before applying the override
and audit throughout. The compositor handles a smaller output than on the
LG, so these numbers establish throughput under downscaling only.

| Canvas width | Scene | Draws/s | Swaps/s | Worker p95 ms | CPU ms | M instructions | Queue p95 ms |
|---:|---|---:|---:|---:|---:|---:|---:|
| 5120 | 2048 | 144.05 | 144.00 | 0.35 | 3.63 | 11.86 | 5.24 |
| 5120 | coax | 144.00 | 144.10 | 0.98 | 3.37 | 20.45 | 5.46 |
| 5120 | coax-pan | 144.05 | 144.25 | 0.98 | 3.58 | 20.79 | 5.31 |
