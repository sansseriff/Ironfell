# Browser rendering controls · 18 December 2026

Apple M5, Chrome 158.0.8127.37, Metal, standalone main-thread canvas.
The display paced these runs at about 60 Hz. 5K means a 5120 × 2880
output in Chrome. This does not test a physical 5K display, 120 Hz
presentation, M2 performance, energy or memory use.

## AA on a single moving surface

[Raw windows and samples](../results/aa.jsonl). Unlit 1,024-triangle
rippling sheet, black background, perspective, depth, no tonemapping.
Each cell gives median GPU milliseconds at **2560 × 1440 / 5120 × 2880**.

| Path | Off | 4× MSAA | 1.5× per axis |
|---|---:|---:|---:|
| Bevy WebGPU | 0.98 / 3.28 | 3.28 / 7.70 | 2.10 / 4.00 |
| Three.js WebGPU | 1.11 / 4.00 | 3.34 / 8.36 | 2.36 / 6.46 |
| Three.js WebGL2 | 0.77 / 2.69 | 1.55 / 3.74 | 1.64 / 5.73 |

| Path | 5K Chrome CPU off | 4× MSAA | 1.5× per axis |
|---|---:|---:|---:|
| Bevy WebGPU | 6.56 | 6.59 | 6.40 |
| Three.js WebGPU | 6.27 | 6.12 | 7.92 |
| Three.js WebGL2 | 3.69 | 3.74 | 4.08 |

At 5K both WebGPU paths added about 4.4 ms of timed GPU work with 4× MSAA.
This alone brings a simple scene close to a 120 Hz frame interval of
8.33 ms. Their application loops still differ significantly (2.41 vs
0.58 ms with MSAA), even when total CPU is close. WebGL2 has lower CPU
on this setup. Its elapsed query around render may exclude the browser's
default framebuffer resolve. Do not infer a matching end-to-end GPU ratio.

The harness checks the requested drawing size and observes WebGPU texture
sample counts or WebGL SAMPLES. Supersampling uses a 1.5× larger canvas on
each axis (2.25× pixels) with browser downsampling. The compositor's
filter and cost are outside pass timestamps. This is not an explicit
high-quality reconstruction filter. At 5K, the fraction of center rows
showing an intermediate blue value on the left silhouette was zero with
AA off, 73–75% for MSAA and 71% for supersampling. That detects smoothing,
without measuring temporal stability or fidelity against an ideal image.

## Method

Each configuration opens a fresh browser. Three consecutive 1.5 s windows
per launch measure process CPU from CDP divided by animation ticks and
elapsed time around draw. The separate GPU test requests timestamps at
device creation and then measures 60 frames, summing GPU pass intervals
on WebGPU or using non-disjoint elapsed queries on WebGL2. CPU and GPU
times overlap. Medians describe one launch per configuration. Power state,
browser scheduling and compilation can change across launches. No stage
profiling during these comparisons. See [timers](../../../.claude/skills/run-iron/mesh-gpu.mjs).

## Reproduce

Follow [scale](scale.md#reproduction) through wasm-bindgen, including
Three.js r187 and MESH_DIR. Run each study by itself.

```sh
export RUNS=3 MS=1500
runner=.claude/skills/run-iron/mesh-scale.mjs
for pair in 2560-msaa 2560-off 5120-msaa 5120-off 2560-ssaa 5120-ssaa; do
  ENGINES=bevy-iron,webgl,webgpu WIDTH=${pair%-*} AA=${pair#*-} bun "$runner"
done > "$MESH_DIR/aa.jsonl"
for a in off msaa ssaa; do
  ENGINES=webgpu,webgl,bevy-iron WIDTH=5120 AA=$a TRACES=1 bun "$runner"
done > "$MESH_DIR/traces.jsonl"
STUDY=rigid ENGINES=bevy-phase,bevy-iron,bevy-merged,bevy-single,bevy-packed,packed \
  bun "$runner" > "$MESH_DIR/rigid.jsonl"
for f in aa traces rigid; do
  python3 benchmarks/render/coax3d/check_controls.py "$MESH_DIR" "$MESH_DIR/$f.jsonl"
done
```

## Rigid motion and the custom pass

[Raw measurements](../results/rigid.jsonl). Same 1,024 tiles and 1,048,576
triangles as [inside](inside.md), 1600 × 1000, no AA. All rotate together.
The two fixed poses matched across all six paths within the image thresholds.

| Path | Chrome CPU | GPU process CPU included | Draw loop | GPU passes ms |
|---|---:|---:|---:|---:|
| Standard Bevy, 1,024 draws | 6.24 | 1.44 | 3.57 | 5.67 |
| Standard Bevy, merged mesh | 6.69 | 1.96 | 2.94 | 5.47 |
| Material, fixed slot zero | 7.95 | 2.41 | 3.32 | 4.72 |
| Material, indexed slots | 8.03 | 2.41 | 3.52 | 4.75 |
| Dedicated Bevy pass | 7.10 | 2.15 | 3.04 | 4.85 |
| Direct wgpu | 4.89 | 2.97 | 0.55 | 4.92 |

The merged standard mesh already increased GPU-process CPU by 0.52 ms.
The fixed slot and indexed shaders used the same storage uploads and
showed nearly identical GPU-process cost. Dynamic indexing alone cannot
explain the regression. Vertex layouts, pipeline state and command
granularity still differ. Attribution beyond this needs a GPU process
profile. The direct path's advantage lies in CPU work outside the GPU process.

The [custom pass](phase.rs) runs after opaque drawing in Core3d with the
extracted camera, existing color and depth attachments, persistent vertex,
index and transform buffers and one indexed draw. For this single batch
it skips Bevy's per-mesh queue and material systems without introducing
another sorted phase list. It retains the ordinary camera pass and adds a
render pass. It assumes one full-size view, one target format, no MSAA,
no picking, no transparency and all tiles visible. It saves CPU against
the packed material but loses to ordinary Bevy. Keep it experimental.

## Thin scientific traces at 5K

[Trace samples](../results/traces.jsonl). One draw with 64 opaque sine
ribbons, 64 segments per ribbon, 0.001 world units wide, often under a
pixel. At the same pinned pose count distinct runs of blue ≥16/255 on
each of 400 central scanlines. All 64 curves geometrically cross all
400 rows and remain separated. The percentages measure detectable
crossings at this threshold, without testing analytical brightness or
temporal flicker.

| Path | Off | 4× MSAA | 1.5× per axis |
|---|---:|---:|---:|
| Bevy coverage | 62.25% | 99.86% | 97.39% |
| Three.js WebGPU coverage | 62.25% | 99.86% | 97.39% |
| Three.js WebGL2 coverage | 62.25% | 100% | 97.39% |
| Bevy GPU ms | 3.15 | 7.47 | 3.90 |
| Three.js WebGPU ms | 3.67 | 7.70 | 5.64 |
| Three.js WebGL2 ms | 2.70 | 3.80 | 5.69 |

Keep the full 5K target single-sampled for now. Vello already supplies
analytic coverage for vector strokes. The gaps measured above apply to
the raw 3D ribbons. See the [backend follow-up](post.md).
For general geometry, compare 4× MSAA on the actual 3D embed extent with
a single-sample postprocess. Check the effective texture size first. The
editor renders the whole embed at its on-screen scale, even when cropped.
The standalone experiment excludes Iron's other views and compositor.

## Live timeline reuse

[Coax A/B windows](../results/timeline-ab.json). Follow the [probe build
and server](README.md), set COAX_FIXTURE and run

```sh
BASE=http://localhost:5379/Ironfell/ PROBE3D=1 GRAPH_TRACE=1 TIMELINE_AB=1 \
  MS=2500 RUNS=8 bun .claude/skills/run-iron/coax-cpu.mjs
```

Two ABBA blocks in one live 1× WebGPU session with 300 ms settling per
window. A ran the original code. B reused a visible plan on uninterrupted
playback with no authored version change, load, pin, transition, focus
change, stale plan or theme switch. This is an upper bound experiment,
enabled only through the benchmark command. It does not observe all
possible resolved lane changes, axis changes or time errors.

A returned unchanged on all 1,208 timeline checks, B skipped 1,208.
Each counter window saw 151 advance requests and publications, 3 early
and 11 late nodes per tick. Independently delimited render windows counted
150–151 ticks. Combined median early and late sync elapsed time fell from
0.254 to 0.111 ms. Median Chrome CPU per render moved from 6.982 to 6.955 ms,
with ranges of 6.74–7.53 and 6.49–7.61 ms. There is no clear total CPU
win here. Keep ordinary synchronization and prioritize larger costs.
