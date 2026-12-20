# Publishing retained point batches

20 December 2026 · Chrome WebGPU, ordinary editor and SDK. The baseline
is c918f115. Use the driver from this change against either build.

## What changed

* A transaction needs the authored expression on a repeat group to associate
  it with its model. Requesting the resolved value as well used to send
  every sample in the model's scene back through the document inventory.
  The find query can now request selected fields as bindings only. This
  keeps one consistent inventory for layout, definitions and scene ownership.
* The settled subscription reads the data record's keys and the scene
  length directly. Scene inspection converts only the item metadata it
  returns. Neither operation needs a plain JSON copy of the coordinates.
* The code worker checks finite point coordinates while computing bounds.
  Ordinary paths continue to accept nonfinite gaps.

## Method

Run Vite on port 5379. Build the stock editor without coax-probe for
timing. On macOS run the following from the worktree root.

```sh
PROFILE=wasm-bench BACKENDS=webgpu .claude/skills/run-iron/build.sh
cc -O2 benchmarks/render/coax3d/standalone/counters.c -o /tmp/coax-counter
COUNTERS=/tmp/coax-counter bun .claude/skills/run-iron/point-cost.mjs
```

Each launch creates a new document with one model. The first window
changes a scalar with an empty batch. At each nonzero size, mode 2
alternates one interior X coordinate and mode 3 alternates half the X
coordinates. Both generate the full array every time. Each window includes
12 sequential SDK transactions after warmup. The driver checks worker
evaluation and delivery counts and separately measures 40 status reads.

CPU and retired instructions sum Chrome processes, including the browser,
renderer and GPU process. Each measurement includes SDK calls, layout
reports, scheduling, presentation and 120 ms of settling time divided
across the window. GPU execution time is outside these CPU counters.
Worker normalization and engine frame spans use elapsed time and can
overlap. They cannot be added to the CPU totals. Workloads always run
in the same order, so compare each workload against itself across builds.

## Camera and content differential

Run `bun .claude/skills/run-iron/points.mjs` with the same Vite base.
Select WebGL2 with `GFX=webgl2` or the WebGPU main thread with `MAIN=1`.
For the overlap counter, rebuild WebGPU with `EXTRA_FEATURES=coax-probe`
and set `PROBE=1` on the driver. Restore the stock build before cost runs.

A warmed editor pans while SDK transactions move the cloud and gauge,
then zooms while a single point and the gauge move. Each checkpoint
loads just the final saved document into a separate browser context and
replays only the camera gestures. Check exact camera coordinates before
comparing PNGs. The rightmost 40 CSS pixels contain the DOM edit badge
and are excluded. The first full panel comparison differed in 32 badge
pixels. No document pixels differed. The probe requires a layer recording
and its affine to change together during a view update. The image checks
cover settled checkpoints, so a transient intermediate error remains possible.

## Results on Apple M5, Chrome 158.0.8127.37

Medians across three launches per build. [Raw windows](point-cost.jsonl)
include aggregate Chrome costs, worker elapsed times and selected engine
spans. Each pair below follows baseline → final order.

| SDK edit | Chrome CPU ms | Retired instructions, millions | Worker normalization ms | Engine frame sum ms per edit |
|---|---:|---:|---:|---:|
| Empty | 13.10 → 13.33 | 95 → 101 | 0.019 → 0.020 | 1.96 → 2.11 |
| 10k, one | 16.88 → 15.38 | 134 → 105 | 0.170 → 0.052 | 2.84 → 2.89 |
| 10k, half | 14.47 → 11.14 | 103 → 63 | 0.148 → 0.040 | 2.63 → 2.76 |
| 100k, one | 24.33 → 15.36 | 413 → 126 | 1.027 → 0.191 | 4.89 → 5.27 |
| 100k, half | 22.33 → 12.80 | 392 → 112 | 0.999 → 0.167 | 5.22 → 5.26 |

At 100k, a separate status round trip fell from 0.649 to 0.066 ms.
The largest win was in SDK transaction setup. With just the status,
inspection and bounds changes the 100k single edit still took 372 million
instructions. Restricting the transaction inventory to bindings brought
that to 126 million. Empty edits saw no improvement. These short windows
do not demonstrate an engine frame speedup or the 50% CPU target.

Both edit patterns still publish about 800 kB at 100k. The worker
recreates all coordinates, the bridge builds two columns and the renderer
checks the full edge array. Next drive a persistent model from a clock
without creating a transaction each tick. Compare full snapshots with
changed chunks under two readers, including a sleeping reader and a
reset. Require CPU work to fall with changed sample count before adding
a public range API.

Both stock WebGPU hosts and the WebGL2 worker matched fresh renders.
The WebGPU probe counted three same-frame layer updates. Each browser
backend passed six smoke assertions. Native host tests passed 96 with
eight ignored, plus 22 document API and 44 frontend tests.
