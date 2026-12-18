# One packed draw inside Bevy · 18 December 2026

Keep the [material](tiles.rs) in the benchmark. It reduces draw encoding
time, yet costs more total CPU on this machine in all three comparisons.
Do not migrate the editor or replace Bevy on this evidence.

## Mesh experiment

Chrome 158.0.8127.37, Apple M5, WebGPU, 1600 × 1000 at 1×, normal display pacing.
Each cell is median Chrome process CPU in ms per animation tick across three
consecutive two-second windows. Each renderer gets a fresh Chrome launch.
Each pair gives forward and reverse launch order. The two profiled sweeps
ran in increasing motion density. Zero still submits the whole scene.

| Tiles moving | Bevy with Iron settings | Packed Bevy | Packed direct wgpu |
|---:|---:|---:|---:|
| 0 | 5.91 / 6.44 | 6.87 / 7.89 | 4.33 / 4.54 |
| 10 | 6.16 / 6.56 | 7.75 / 7.99 | 4.57 / 4.56 |
| 102 | 5.86 / 6.41 | 6.82 / 7.63 | 4.59 / 4.44 |
| 1,024 | 5.64 / 6.10 | 7.53 / 7.38 | 4.40 / 4.78 |

At full motion the Bevy Render stage fell from 1.47 / 1.54 to 0.42 / 0.42 ms.
Main, extraction and Prepare got slower. Prepare alone grew from 0.54 / 0.55
to 1.00 / 0.97 ms. The entire loop was essentially tied at 3.64 / 3.74
versus 3.73 / 3.66 ms. Stages are elapsed times and some are nested.

**Full motion with stage profiling off**, one additional launch per engine.
Medians are independent. Loop elapsed time overlaps CPU and must never be
added to it. GPU process CPU includes Chrome and driver work, and gives no
measurement of GPU execution duration.

| Renderer | Loop ms | Renderer CPU | GPU process CPU | Total CPU |
|---|---:|---:|---:|---:|
| Bevy | 3.424 | 4.900 | 1.422 | 6.473 |
| Packed Bevy | 2.971 | 4.302 | 2.322 | 6.907 |
| Packed direct | 0.289 | 1.180 | 2.164 | 3.357 |

The magnitude varies with launch and instrumentation. The GPU process
increase also occurs in both profiled sweeps (about 1.44–1.46 to 2.52–2.54).
Test a single ordinary Bevy mesh against the packed material with a common
rigid transform, then vary the shader and storage reads separately. This
would isolate the extra cost before spending time on scattered uploads.

The [fixture](updates.md) has 1,048,576 triangles in 1,024 distinct tiles.
The packed material uses Bevy's camera and opaque depth pass, one mesh,
a UV slot per vertex and a persistent 64-byte matrix per tile. Moving
tiles share an angle and occupy a contiguous prefix in memory despite
being scattered in the image. Direct uses a vertex index and 160-byte
records. Command audits after timing verified 1,024 indexed draws became
one. Both Bevy paths retain preprocessing, opaque and upscaling work and
two submits. Direct uses one pass and one submit. The extra material plugin,
geometry layout and shaders all differ. The comparison cannot assign the
difference to any one of them. All tiles are visible. Aggregate culling is
disabled because the shader moves geometry. Individual culling, picking,
lit materials, changing topology and mixed editor composition remain untested.

## Independent live coax trace

[Three 3-second windows](../results/coax-graph.json) at 1× with live Bevy
and the visible timeline, 542 ticks. The packed fixture was absent here.

- Every tick issued one advance request, received one signal answer and
  published after collection. No further requests, cutaway or physics
  answers were observed. The post-tools scan before collection produced
  nothing and took 0.009–0.010 ms. Preserve its same-frame interaction
  behavior. The productive scan took 0.219–0.244 ms.
- Early and late sync averaged 3 and 11 affected nodes respectively, with
  one shared node and zero mesh rebuilds. Materialization took 0.046–0.052 ms
  combined. Removing either entire pass risks dropping real updates.
- All 1,084 visible timeline calls returned Ok(None) with no session version
  change. Combined time was 0.136–0.156 ms per tick, included in sync time.
  This is an upper bound on elapsed work worth investigating. Cache the
  timeline plan only if its inputs are unchanged, preserving cursor scrubbing,
  theme, focus, clip and machine edits, undo and view reopening. Measure
  before adopting. This alone cannot deliver the 50% live CPU target.

## Reproduce

Follow [scale](scale.md#reproduction) through wasm-bindgen. Run each
command separately and run the checker immediately after each, since the
next command overwrites the images and output.

```sh
export MS=2000 RUNS=3
STUDY=inside bun .claude/skills/run-iron/mesh-scale.mjs > "$MESH_DIR/out.jsonl"
STUDY=inside ENGINES=packed,bevy-packed,bevy-iron bun .claude/skills/run-iron/mesh-scale.mjs > "$MESH_DIR/out.jsonl"
STUDY=plain ENGINES=bevy-iron,bevy-packed,packed bun .claude/skills/run-iron/mesh-scale.mjs > "$MESH_DIR/out.jsonl"
# After each
python3 benchmarks/render/coax3d/check_bevy.py "$MESH_DIR"
```

[Forward](../results/bevy-inside.jsonl) · [Reverse](../results/bevy-reverse.jsonl)
· [Unprofiled](../results/bevy-plain.jsonl). 81 windows and 54 images checked,
including mean absolute error below 0.01 per RGB channel between Bevy paths.

For live tracing use the [probe build and server](README.md) with the
private COAX_FIXTURE environment variable set, then run

```sh
BASE=http://localhost:5379/Ironfell/ PROBE3D=1 GRAPH_TRACE=1 MS=3000 RUNS=3 bun .claude/skills/run-iron/coax-cpu.mjs
```
