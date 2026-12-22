# Where the browser CPU goes · 17 December 2026

Apple M5, Chrome 158, WebGPU, 1600×1000 CSS px at 1×. The
[original replay](README.md) used 5.13 ms of Chrome CPU per update.
Repeating the same path gives 4.86 ms headless and 4.25 ms windowed.
The earlier 0.31 ms was elapsed time inside the worker's replay function.
It excludes the rest of the worker tick, the page, interprocess communication,
compositing and Chrome's GPU service. Process CPU sums work across cores.
It cannot predict FPS or measure GPU execution time.

[Follow-up measurements](comparison.md) cover matched JavaScript, direct canvas composition and live application work.

## Removing work

Median of three 3 s samples per row, in total Chrome CPU ms per worker tick.
Each launch cycles through the six variants, reversing order on round two.
The worker continues ticking and advancing the replay index throughout.
Only the last row draws and presents an updated cutaway. No Bevy schedules
or model evaluation run during these measurements.

| Work | Headless | Windowed |
|---|---:|---:|
| Worker ticks, no GPU commands | 1.17 | 1.75 |
| Empty encoder and queue submit | 1.88 | 2.26 |
| Draw camera offscreen | 2.19 | 2.45 |
| Draw camera and composite offscreen | 2.40 | 2.81 |
| Present the previously composed texture only | 4.50 | 4.75 |
| Full replay to canvas | 4.86 | 4.25 |

Adding canvas presentation to offscreen drawing includes acquiring a canvas
texture, the window pass, WebGPU submission effects and Chrome's display work.
It added 2.45–3.37 ms in the headless pairs and 1.44–2.71 ms in the windowed
pairs. The cached presentation cost overlaps full replay and even exceeds its
windowed median. Do not infer negative drawing cost or add independent medians.
Fixed clock rates were unavailable. One browser launch per column, 181–182
ticks per sample. A separate three-second headless trace counted 180 worker
animation callbacks and 179 Mac surface presentations. Raw traces stay local.
A 108 ms main-thread callback contained 108 ms of profiler startup, so the
trace was excluded from CPU estimates.

## Threads

Headless full replay cost about 2.98 ms in the GPU process and 1.91 ms in
the renderer process. Independent medians below, in ms per tick. The
macOS counters include user and kernel time. Same-name threads are grouped.
The unnamed group cannot be assigned to a particular driver function.

| Thread group | Full | Offscreen composite | Ticks only |
|---|---:|---:|---:|
| GPU main | 1.34 | 0.50 | <0.01 |
| GPU unnamed | 0.92 | 0.29 | <0.01 |
| GPU Viz compositor | 0.51 | 0.19 | 0.17 |
| Renderer dedicated workers | 0.86 | 0.54 | 0.27 |
| Renderer main | 0.54 | 0.45 | 0.41 |
| Child I/O across processes | 0.48 | 0.21 | 0.07 |

CDP process deltas provide the headline total. The parallel thread snapshots
count only threads present at both ends, include slightly wider boundaries
and omit network and storage services. Their summed CPU differed from CDP by
less than 0.06 ms/tick in all 36 windows.

## Independent canvas control

A separate worker with just a WebGPU OffscreenCanvas and a changing clear
colour consumed **2.89 ms headless / 2.94 ms windowed** per tick with no
Iron, Wasm or document. Ticks alone took 0.42 / 0.52 ms and empty submissions
1.04 / 1.13 ms. Three 2.4 s samples per case. This simpler page uses worker
requestAnimationFrame directly. It lacks Iron's surrounding UI and its canvas
composition, so these values cannot be subtracted as a fixed browser tax.

**Decision:** keep the live CPU target. The 3D pass is a small part of
the replay total. Next compare the current presentation path against
compositing directly into the canvas in one pass. Hold resolution, overlay
pixels, cadence and latency fixed. Check how often offscreen changes cause
unnecessary presentation in the live editor separately. No improvement
from such a change has been measured yet.

## Reproduce

Use the [probe build and server](README.md#reproduction), set COAX_FIXTURE
and run from the checkout root. Omit THREAD_CPU for process-only timing.
The canvas-only script uses a local browser route and requires no fixture.

```sh
clang -O2 benchmarks/render/coax3d/threads.c -o /tmp/iron-threads
for mode in headless window; do
  BASE=http://localhost:5379/Ironfell/ WINDOW=$mode PROBE3D=1 CUTS=1 \
    MS=3000 RUNS=3 THREAD_CPU=/tmp/iron-threads \
    bun .claude/skills/run-iron/coax-cpu.mjs > /tmp/cuts-$mode.json
  WINDOW=$mode bun .claude/skills/run-iron/canvas-cpu.mjs > /tmp/canvas-$mode.json
done
```

Raw [headless replay](../results/cuts-headless.json),
[windowed replay](../results/cuts-window.json),
[headless canvas](../results/canvas-headless.json) and
[windowed canvas](../results/canvas-window.json). Divide each thread or
process delta in ms by that window's ticks before taking medians.
