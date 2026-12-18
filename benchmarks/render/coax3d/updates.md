# Sparse updates and browser throughput

M5 · Chrome 158 · 1600×1000 at 1× · 1,048,576 triangles · 1,024 tiles

This extends the [mesh comparison](scale.md). The same 1,024 indexed grids
are visible at every density. The moving subset has 10, 102 or 1,024
transforms. Logical slot i maps to spatial tile (397 × i) mod 1,024.
The changed slots form one contiguous range, deliberately favourable for
combined writes. The set stays fixed during each window. Static tiles retain
their initial pose. This models an already known change set and includes
neither Iron graph evaluation nor discovery of changed nodes in a live app.

| Path | Transform uploads when N tiles move | Indexed draws |
|---|---|---:|
| direct | N writes of 160 bytes | 1,024 |
| writes | one write of 160 × N bytes | 1,024 |
| packed | one write of 160 × N bytes | 1 |

The [direct pass](forward.rs) compares 1,024 records in each mode and
coalesces only adjacent dirty runs when enabled. The [packed fixture](scale.rs)
concatenates static geometry once. The [vertex shader](forward.wgsl) recovers
the object slot by dividing the absolute vertex index by 561, the number of
vertices per tile. Each object still has its own matrix. This relies on
fixed-size grids with compatible materials. General meshes need a different
index mapping. The pack step and shader compilation are outside timing.
The experiment doesn't implement picking or a production renderer switch.

## Normal cadence

Three consecutive 2.2 s windows per cell. Each engine gets a fresh Chrome
launch, increasing density in place after resetting all transforms. Total is
all Chrome CPU divided by animation ticks. Loop mean and p95 are elapsed
animation plus rendering including Bevy app.update(). The GPU process column
is CPU time. Columns are separate medians in ms. Tick rate is callbacks/s.

| Mode | Moving | Total | Loop mean | Loop p95 | GPU process | Ticks/s |
|---|---:|---:|---:|---:|---:|---:|
| direct | 10 | 6.36 | 0.95 | 1.40 | 4.31 | 59.92 |
| direct | 102 | 6.45 | 0.88 | 1.30 | 4.50 | 59.92 |
| direct | 1024 | 6.99 | 1.15 | 1.60 | 4.62 | 59.95 |
| writes | 10 | 6.99 | 1.15 | 1.50 | 4.75 | 59.93 |
| writes | 102 | 7.32 | 0.89 | 1.20 | 4.83 | 59.95 |
| writes | 1024 | 7.01 | 0.97 | 1.50 | 5.02 | 59.95 |
| packed | 10 | 4.42 | 0.35 | 0.50 | 2.81 | 59.94 |
| packed | 102 | 4.53 | 0.37 | 0.60 | 2.74 | 59.95 |
| packed | 1024 | 4.53 | 0.48 | 0.70 | 2.78 | 59.93 |
| webgl | 10 | 7.51 | 2.45 | 3.70 | 3.73 | 59.93 |
| webgl | 102 | 7.43 | 2.59 | 4.10 | 3.70 | 59.93 |
| webgl | 1024 | 7.49 | 2.59 | 4.00 | 3.78 | 59.95 |
| webgpu | 10 | 6.29 | 2.46 | 3.10 | 3.29 | 59.95 |
| webgpu | 102 | 6.48 | 2.69 | 3.40 | 3.25 | 59.95 |
| webgpu | 1024 | 8.93 | 4.23 | 5.50 | 3.67 | 59.95 |
| bevy | 10 | 6.39 | 3.36 | 4.10 | 1.91 | 59.94 |
| bevy | 102 | 6.83 | 3.46 | 4.30 | 1.89 | 59.95 |
| bevy | 1024 | 6.10 | 3.70 | 4.50 | 1.72 | 59.95 |

Combining writes alone reduced the full-update loop mean from 1.15 to
0.97 ms. Total CPU was essentially unchanged (6.99 vs 7.01 ms). Packing
geometry cut total CPU to 4.53 ms, 35% below direct and 26% below Bevy on
this synthetic case. GPU process CPU fell from 4.62 to 2.78 ms vs direct.
Even the 10-tile case still draws the entire surface. Reducing uploaded
data from 163,840 to 1,600 bytes changed packed total CPU very little.
The three windows share one launch and have noticeable variation.
Small differences and cross-engine rankings need replication.

## Throughput with all 1,024 transforms changing

All modes ran with Chrome's frame limit and GPU vsync disabled. These rates
describe this workload at a different power and scheduling regime. They
do not measure actual display refresh, dropped presentations or input latency.

- Submitted/s uses three 2.2 s windows of requestAnimationFrame callbacks
  without waiting for GPU completion. For example, after the packed run the
  queue took another 159 ms to signal completion. These rates can overstate
  sustainable throughput.
- Completed/s uses a **separate launch**. After a warmup it issues four
  animation frames, waits for GPU completion and repeats. Three windows
  of at least 1.8 s include the final wait. WebGPU uses onSubmittedWorkDone.
  WebGL polls a fence from animation callbacks. This deliberately limits
  overlap and adds synchronization overhead, particularly on WebGL.
  It measures the rate under this queue policy, not a hardware ceiling.
- GPU ms is the median of 60 separate, sequential measurements after
  the submission test. WebGPU sums timestamp pairs on render and compute
  passes, excluding copies, CPU preparation and presentation. WebGL uses
  EXT_disjoint_timer_query_webgl2 around the draw, a different scope.
  The [timer harness](../../../.claude/skills/run-iron/mesh-gpu.mjs) waits
  for each result. GPU clocks, quantization and serialization can affect
  samples, so their reciprocal does not predict the submission rate.

| Mode | Submitted/s | Completed/s | GPU ms | Timed passes |
|---|---:|---:|---:|---:|
| direct | 740 | 419 | 1.18 | 1 |
| writes | 803 | 559 | 1.18 | 1 |
| packed | 817 | 722 | 1.18 | 1 |
| webgl | 453 | 97 | 3.71 | whole GL draw |
| webgpu | 452 | 137 | 4.82 | 2 |
| bevy | 532 | 314 | 2.03 | 9 |

The direct GPU medians tie at the available timer resolution. The main
change is in dispatch and Chrome CPU cost. Completion rates varied across
windows (391–513 direct, 471–602 writes, 722–728 packed). Treat the first
two as estimates. WebGL polling and WebGPU promises have different wakeup
costs. The results cannot establish a 97 FPS ceiling on WebGL.

All 90 timing windows, 360 GPU samples and 60 pose images passed the
checker. Direct, grouped writes and packed output matched byte for byte
after RGB decoding. The existing Metal depth/reuse test and new dirty-run
test passed, as did the normal WebGPU smoke.

## Decision

Keep the custom path opt-in. For a plot or repeated grid, pack compatible
geometry and address data by stable element indices. Group writes where
practical. Do not reorganize the whole document to achieve contiguous
updates. Next measure a mixed live view with irregular shapes, scattered
edits and picking, including the cost of maintaining batches. Check actual
presentation on a 120 Hz device. The 50% whole-app coax CPU goal remains open.

## Reproduction

Use the [scale build](scale.md#reproduction) through wasm-bindgen, with
MESH_DIR exported. Run sequentially from the checkout root. The checker
verifies motion, write counts, RGB differences and identical direct-path
pixels at the two poses. The Metal test checks nonadjacent dirty ranges.

```sh
for mode in sparse fast bounded; do
  t=2200
  engines=direct,webgl,writes,bevy,packed,webgpu
  if [ "$mode" != sparse ]; then engines=webgl,webgpu,packed,direct,writes,bevy; fi
  if [ "$mode" = bounded ]; then t=1800; fi
  STUDY="$mode" MS="$t" ENGINES="$engines" bun .claude/skills/run-iron/mesh-scale.mjs > "$MESH_DIR/out.jsonl"
  python3 benchmarks/render/coax3d/check_updates.py "$MESH_DIR"
  mv "$MESH_DIR/out.jsonl" "$MESH_DIR/$mode.jsonl"
done
cargo test -p iron-render-bench --release --target aarch64-apple-darwin forward_ -- --ignored
```

Raw [normal cadence](../results/updates-sparse.jsonl),
[uncapped and GPU timers](../results/updates-fast.jsonl) and
[bounded queue](../results/updates-bounded.jsonl).
