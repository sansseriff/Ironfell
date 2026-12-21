# iron_engine WebGPU · high refresh and retained pan

20 December 2026 · M5 Mac, Chrome with Metal, ordinary editor, wasm-bench.
[Ten verified windows](retained-pan.jsonl) · [Driver](../../../.claude/skills/run-iron/retained-pan.mjs).
The baseline is baaf4b76. Both builds use Iron's retained WebGPU renderer.
No Bevy, Vello, captured background, forced CPU load or artificial worker
clock in these results.

## Display verification

The ARZOPA reports 1920 × 1080 at 144 Hz. The other two displays report
60 Hz and 2×. Every accepted run used a 1680 × 893 viewport at 1×, with
the entire Chrome window on the ARZOPA. Its desktop position changed
between runs. The reference window origin was (1420,1150) and the new
window origin (1420,1491). Both use the same monitor-relative offset.
The one-element audit.screens in each row records every distinct position,
screen size, viewport size and DPR observed on page animation frames during
timing and tracing. No accepted row had a page interval over 10 ms.
A position mismatch, missing compositor trace and failed reverse-pan checks
during setup were discarded and rerun. The driver waits for visible, settled
geometry and positions the input over the viewer before checking the crop.

The foreground worker uses native requestAnimationFrame. We inject one
alternating ±12.5 CSS pixel wheel delta per callback through the worker's
normal input handler. This exercises camera invalidation and drawing,
excluding the physical input device and main-thread event routing.
Measure three seconds of viewer redraws, worker ticks and macOS V6
counters. Then capture a separate 1.6 s Chrome viz trace. All ten traces
reported 143.9–144.3 Display::DrawAndSwap events/s with incoming compositor
frames. This is evidence above the 120 Hz requirement at this viewport.
It cannot prove physical scanout, 5K performance or input-to-photon latency.

## Results

| iron_engine workload | Worker p95 ms before → after | Chrome M instructions/draw before → after | New redraws/s | New p99 worker finish ms from rAF |
|---|---:|---:|---:|---:|
| 32 rectangles | 0.60 → 0.45 | 6.77 → 5.87 | 144.3 | 1.39 |
| 512 rectangles | 1.10 → 0.43 | 15.22 → 5.92 | 144.2 | 1.24 |
| 2,048 rectangles | 2.05 → 0.45 | 42.88 → 6.10 | 143.9 | 1.70 |
| Animated Coax | 1.37 → 1.42 | 13.46 → 10.04 | 144.0 | 2.03 |
| Animated Coax plus pan | 1.42 → 1.48 | 14.22 → 10.33 | 144.2 | 2.58 |

One window per combination, baseline first then reverse order. The baseline
already sustained 144 Hz. The gain is spare work capacity. Coax time did
not improve in this run. Chrome CPU for the 2,048 grid fell from 4.57 to
3.58 ms per redraw, and for Coax plus pan rose from 3.53 to 4.19 ms.
See the [scheduling control](retained-rates.md) before interpreting time.
All pan windows on the new renderer report one pan_replays per redraw,
no placement walk, no batch uploads and no new projection. Both Coax cases
still update four objects and 640 forward bytes. The three fractional grid
crops match the old editor byte for byte and reverse pans restore the start.

## What changed and what still scales

* A settled page and matching view stamp except translation permit an eight
  byte per-view camera write. The viewport background stays fixed. WebGPU
  bundles retain bindings and draw order. New contents in a stable embedded
  camera target remain visible. Placement, zoom, DPR, selection, resize and
  document invalidation still trigger preparation when required.
* Bundling on its own left substantial CPU in Chrome's GPU process. Pack
  adjacent solid triangle runs without crossing paint or clip boundaries.
  64 KiB bounds upload blocks for sparse placement edits. It does not decide
  visibility or fidelity. Keep local tessellation and compare block members
  and transforms on rebuild. A topology edit may repartition later blocks.
  CPU tessellation data and the per-view packed GPU copy consume memory.
* A stencil reference is render-pass state. Split bundles at depth changes
  and cancel adjacent identical rectangular leave/enter pairs. The editor
  checks coverage of a rectangle enclosing an ellipse at 1× and 2×.
  A separate two-view test pans one 10,000-point stream without XY writes.
* The worker still submits per stencil span and checks embedded cameras.
  Isolated effects and a page with omitted offscreen embeds conservatively
  use ordinary preparation. GPU raster work, texture switches and command
  execution still depend on content. The next scaling tests should vary
  clipping depth, texture count, coordinate range and high-DPR fill cost
  independently. Measure memory and edit cost before widening the cache.

## Reproduction

Serve each build with its matching generated WebGPU module. Export BASE
and the path to the private Coax JSON in COAX_FIXTURE. Set DISPLAY_XY to
the current Chrome origin on the desired screen. For each server use:

```sh
cc -O2 benchmarks/render/coax3d/standalone/counters.c -o /tmp/iron-rate
export COUNTERS=/tmp/iron-rate TRACE=1 SCREEN_SIZE=1920,1080,1 MIN_HZ=120
export SCENES=32,512,2048,coax,coax-pan
# Baseline
CROPS=/tmp/refpan bun .claude/skills/run-iron/retained-pan.mjs
# Updated build
REFERENCE=/tmp/refpan bun .claude/skills/run-iron/retained-pan.mjs
```

Without DISPLAY_XY, the optional headless worker test schedules synthetic
120 Hz callbacks. It cannot qualify a display. Without COUNTERS the driver
works without macOS process measurements. A Linux 5600X with a hardware
GPU can provide an independent CPU scaling control. Confirm the browser's
adapter and avoid software rasterization. Compare within each platform,
including CPU affinity, frequency policy, background load, Chrome version
and resolution. Check energy separately on the actual target hardware.

[Separate 120 Hz synthetic timing](retained-pan-worker.jsonl) on the final
iron_engine build delivered 120.2, 119.8 and 119.9 redraws/s on 2,048
rectangles, Coax and Coax with pan. The p99 worker completion offsets
were 3.33, 4.41 and 4.39 ms respectively. Unmodified headless rAF on
Coax ran at 59.9 Hz. None of these samples enters the physical-display table.
