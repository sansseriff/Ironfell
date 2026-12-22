# How much of a particle update is rendering?

20 December 2026 · Apple M5, Chrome WebGPU, optimized Wasm with SIMD.
One live document, two 2D views, 2200 × 960 browser window, 100,000
points. The [simulation](point-stream.md) integrates the moving rows
in persistent JS arrays. The [expanded driver](../../../.claude/skills/run-iron/point-stream.mjs)
records actual WebGPU calls, Bevy schedule times and OS counters.

## Which engine did we replace?

The live editor still runs Bevy 0.20 on both sides. The current vector backend
is the retained mesh renderer. The control reinstates the entire vector module
from 75a8063a, the last revision before the replacement, including its Vello
GPU 0.3 compositor, caches and series shader. It uses the same current
5d6481d4 model, SDK, Bevy host and document implementation. The old app
predates JS typed points, so an unmodified historical binary cannot run this
fixture. This isolates the old graphics stack. It does not measure removal of
Bevy or the historical cost of serializing model data.

The old engine already handled plots using a dedicated GPU capsule shader.
The current series WGSL is identical. Both versions receive the new dot edges
through the series interface. The old cache key lacks a dots bit, safe here
because no columns are shared between a polyline and dots. In the sparse
split case, swapping the compositor removes one submission per update
(five to four), but leaves the shared high-volume path intact.

## Live editor results

Medians of four fresh launches per engine, alternating engine and case
order. Each case settles for 700 ms then runs for 1.2 seconds. CPU is the
sum across Chrome processes per accepted model delivery. M is millions of
retired instructions per delivery. Engine timings are elapsed spans and
overlap other threads. They must not be added to CPU. GPU execution time
and actual display scanout are unmeasured. [Raw counters](engine-control.jsonl).

| Work per tick | Current CPU ms | Vello CPU ms | Current M | Vello M |
|---|---:|---:|---:|---:|
| Scalar data only, no marker or dots | 8.49 | 8.25 | 16.19 | 18.26 |
| Marker alone | 7.88 | 8.09 | 19.18 | 20.96 |
| Marker over stationary dots | 8.26 | 8.53 | 22.12 | 24.61 |
| Publish just 960 movers | 8.41 | 8.61 | 26.63 | 28.58 |
| Publish all, first 960 moving | 10.22 | 10.50 | 78.59 | 83.16 |
| Publish all, 960 scattered movers | 10.02 | 10.57 | 80.19 | 82.15 |
| Publish just 49,920 movers | 8.95 | 9.22 | 56.02 | 56.31 |
| Move and publish all | 10.67 | 11.38 | 91.35 | 96.56 |

All eight paused comparisons agreed by particle mask count and hash in
each view. Small timing gaps overlap run variation. A data-only tick is
already about as expensive as a visible sparse update. A 960-point scattered
edit still publishes roughly 800 kB. The [indexed packet experiment](scattered.md)
cuts the isolated publication cost from 761 to 71 µs, with exact bounds
shrinkage and skipped-revision recovery. At full density it costs 42% more.
Those isolated timings do not establish browser savings. Use authoritative
dirty slots when available, with full snapshots for dense changes or a missing
base. Avoid rediscovering changed indices with a second scan.

## What the CPU is doing

In the current split case about 2.03 ms elapsed in Bevy main schedules,
including Iron systems and model waits, and 1.39 ms in render extraction
and update. The GPU process alone used 2.21 ms CPU. These are separate
measurements. Sub-stages named render/ are nested inside render: update.
A paused one-second sample still ran about 61 main schedules, consumed
257 ms Chrome CPU, and made zero GPU submissions and canvas acquisitions.
The paused numbers are per second, never per simulation delivery.

A separate [isolation series](engine-isolation.jsonl) sampled macOS live
thread IDs and aggregated matching names across processes. Threads which
start or stop during a window are omitted from the breakdown. Process totals
remain the authority. In four launches with 960 movers the medians were
8.17 ms CPU total, 4.01 ms in dedicated workers, 1.37 ms in foreground pool
threads, 0.34 ms on the renderer main thread and 2.17 ms in the GPU process.
These medians are independent. Worker names group the engine with model
workers. They do not identify individual functions or explain the pool work.
The page recorded late mode with zero busy holds throughout these samples.

Redirecting the same passes to a texture instead of the canvas gave 6.98 ms.
Also dropping queue submissions gave 6.59 ms. The GPU process fell from 2.17
to 1.22 to 0.71 ms respectively. Encoding, queue writes and browser work can
still occur. The discard control intentionally loses updates. These small
samples indicate where to look, not a portable cost per API call.

### One unnecessary render trigger

The clock marks its composition live in `document_bridge/motion.rs`.
`compute_liveness` propagates this through open views. `decide_redraw` in
`src/lib.rs` treats any live panel as sufficient reason to render. A temporary
build removed only that condition. Two launches delivered the same scalar
updates with zero submits and canvas acquisitions, down from two submits
and one acquisition per tick. CPU dropped from 7.89 ms in the thread control
to 5.54 ms and instructions from 18.83 M to 8.90 M. Visible markers and
moving points still triggered three and four submissions respectively.
The current, Vello series and experimental gate builds passed the two-view
pause, wake, reset, preview, undo and reload checks. The gate showed no
clear benefit on frames where pixels actually changed.

Keep the production rule until every live source has an explicit visual
invalidation signal. Exercise delayed textures, embedded cameras, the gas
system, hidden readers and first-frame wake. A second opportunity is to
avoid waking the main schedules on a paused document while preserving
input, remote mutations and pending worker completions.

### What if Vello draws the actual points?

An additional artificial control bypassed the series shader and generated
a nonzero filled circle path per batch at the same positions and diameter.
Across three fresh launches with 1.8 s windows this took 44.28 ms CPU for
the split case, 46.15 ms for full publication with 960 movers, and 44.71 ms
for dense motion. Split encoding alone took 40.65 ms elapsed per delivery.
The median split window had 43 deliveries and 41 engine frames. Geometry
construction is included. This is specific to expanding the scene to paths
on each redraw, not a measured cost of the historical default.

The initial short-stroke fallback failed the color mask and was excluded.
Filled circles had noticeably different antialiasing. A sampled interior
pixel was RGB (255,163,255). The path check therefore used green below 180
instead of 115, preserving the red and blue thresholds and requiring over
350,000 highlighted pixels in each view. This confirms visible coverage,
not identical images. Only the two real series paths used the same strict
mask check.

## Reproduction

Use the [same stock editor and counters](point-cost.md#method) on port
5379. Run these source exports in separate terminals from this checkout.
They share the Cargo target but write generated Wasm only inside temporary
source directories. Run browser samples sequentially.

```sh
zsh benchmarks/render/coax3d/vello-control.sh
GATE=1 zsh benchmarks/render/coax3d/vello-control.sh
```

```sh
cc -O2 benchmarks/render/coax3d/standalone/threads.c -o /tmp/threads
export COUNTERS=/tmp/coax-counter
driver=.claude/skills/run-iron/point-stream.mjs
MATRIX=all bun "$driver"
BASE=http://localhost:5380/Ironfell/ MATRIX=all bun "$driver"
THREADS=/tmp/threads MATRIX=data,split,offscreen,discard bun "$driver"
BASE=http://localhost:5381/Ironfell/ THREADS=/tmp/threads MATRIX=data,marker,split bun "$driver"
BASE=http://localhost:5380/Ironfell/ PATH_ONLY=1 MS=1800 MATRIX=split,full,dense bun "$driver"
BASE=http://localhost:5381/Ironfell/ CHECK=1 bun "$driver"
```

Set REVERSE=1 on even launches. The first four main pairs ran in
current/old, old/current, current/old, old/current order. The WebGPU
wrappers count attempted calls. Offscreen and discard are diagnostic
controls with no visible presentation. Never use them for parity tests.
