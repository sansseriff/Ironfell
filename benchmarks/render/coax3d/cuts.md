# Bevy on demand · 18 December 2026

**Keep Bevy.** Use the full renderer when the scene requires it. For
a rigid unlit batch with only the view matrix changing, test a retained
draw on the same device in one Iron embed. Avoid periodic polling.
Keep input and document updates responsive independently.

## Results

Apple M5, Chrome 158, 5120 × 2880 WebGPU. Each cell gives **synchronous
loop / total Chrome CPU / queue completion** in ms per frame. See
[raw runs and API counts](../results/cuts.jsonl). Loop time measures
elapsed time inside the callback, including synchronous waits. CPU sums
process times including the GPU process. Completion includes submission
and notification. These metrics overlap and cannot be added.

| Mode | 1× merged | 1× 71 meshes | 4× merged |
|---|---:|---:|---:|
| cut-default | 2.08 / 6.26 / 6.70 | 2.61 / 6.39 / 7.55 | 1.96 / 6.61 / 9.10 |
| cut-trim | 1.89 / 6.32 / 7.10 | 2.57 / 6.22 / 7.70 | 2.10 / 6.88 / 8.00 |
| cut-cpu | 1.94 / 6.71 / 7.10 | 2.31 / 5.97 / 8.40 | 1.67 / 6.65 / 7.80 |
| cut-direct | 2.07 / 6.43 / 5.70 | 2.50 / 6.36 / 6.80 | 1.88 / 6.40 / 6.70 |
| cut-main | 0.87 / 5.45 / 5.65 | 0.93 / 4.85 / 4.80 | 1.06 / 7.16 / 5.65 |
| cut-hot | 0.42 / 5.88 / 5.65 | 0.38 / 4.27 / 4.00 | 0.40 / 6.08 / 5.90 |
| cut-periodic | 0.84 / 6.74 / 3.80 | 0.81 / 5.30 / 5.20 | 0.81 / 6.01 / 5.40 |
| rust-gpu | 0.23 / 5.36 / 4.05 | 0.27 / 5.40 / 5.95 | 0.31 / 6.01 / 5.45 |

Three 1.2 s windows per cell, median of means, plus 60 serialized
completion samples per cell. Each engine and sample count ran in one
headed browser launch, merged first. Small differences are inconclusive.
For example, the baseline merged 1× CPU windows spanned 6.24–7.24 ms.
No physical 5K scanout measurement or M2 test.

* The first four rows are cumulative. With AA off, trimming saved 0.19
  and 0.04 ms of loop time. Moving mesh preparation to CPU removed one
  compute dispatch and reduced writes from 11 to 8. Loop time rose
  0.05 ms merged and fell 0.26 ms with 71 meshes. Direct output removed
  the fullscreen draw and shortened completion by 1.40 and 1.60 ms
  relative to CPU prep. It also discards depth and skips other phases,
  so the time cannot be attributed solely to the fullscreen draw.
* Compare trim with main to estimate the combined effect of bypassing
  extraction, preparation and standard drawing. It saved 1.02 and 1.64 ms
  of loop time at 1×. Skipping main as well saved another 0.45 and 0.55 ms.
  This is a different shader and resource layout. See the earlier
  [schedule breakdown](bevy.md) for separate extraction timings.
* The median of per-window p95 loop times was 0.5 ms on both hot 1×
  scenes and 4.4 ms on both periodic scenes. API counts confirm seven
  single-submit frames and one double-submit frame per eight. Scheduling
  by elapsed frames creates spikes even on a scene with no edits.
* The two conditional modes (main and hot) switched to a lit StandardMaterial
  and directional light twice per scene and returned to one unlit pass.
  The harness checks the warmed images, indexed draw counts and compute
  dispatches. It allows 650 ms to settle. It does not verify the first
  changed frame, pipeline compilation latency or correctness during editing.

Validation (`check_cuts.py`, retired) passed for 72 CPU windows, 1,440 completion
samples and 48 pinned images. The largest per-channel mean absolute
difference from Bevy for the unlit pose was 0.224 on a 0–255 scale.
At 4× MSAA direct output shortened completion from 7.80 to 6.70 ms
against CPU prep. The hot path took 0.40 ms in the loop and 6.08 ms
of process CPU versus 6.61 ms baseline. With MSAA off the observed
process savings were 6% merged and 33% for 71 meshes. The noise and
single launch limit confidence in these percentages.

## Conditions for a live trial

Iron [already skips idle rendering](../../../src/lib.rs#L131). During
animation, select a retained draw only when the graph can establish that
the same batch, material, visibility, target, sample count and lighting
are valid. Invalidate before drawing on edits, asset readiness, resize,
camera changes outside the supported transform, lighting or other view
demand. Keep the input pump alive and reconcile pending removals before
clearing change trackers. Compare against full rendering at the same pose
on the first changed frame. Require lower whole-browser CPU in live coax
and record memory cost. The 50% live target remains open.

## What each change buys and costs

Start with the [matched city](stack.md). The [benchmark](scale.rs) uses
Iron's single CPU light cluster, forward PBR plugin, unlit StandardMaterial
and no tonemapping. The baseline includes the optional benchmark AA plugin.
The scene contains 141,802 triangles. One merged mesh and 71 separate
meshes use the same baked vertex colors and rotate together. No skinning,
independent object edits, Iron document, Vello, worker or editor UI.

| Mode | Change | Cost to recover omitted behavior |
|---|---|---|
| cut-default | Bevy reference | Keep for dynamic lighting, changing materials and general scenes. |
| cut-trim | Remove Input, Sprite, SpriteRender and AntiAlias plugins and the fixed loop | Small for this test. Restore plugins at startup where consumers depend on input, 2D sprites or post AA. MSAA remains available. Restore fixed updates for simulation. |
| cut-cpu | Additionally build mesh instances on CPU | Medium. Lose GPU instance preprocessing and associated GPU culling. Re-evaluate at high instance counts. Bevy 0.20 checks support during plugin finish and initializes it again at render startup. This test overrides both. |
| cut-direct | Additionally run only Bevy's opaque phase into the window, resolving there at 4× | Medium for a single opaque SDR camera, high for the editor. Retains mesh and material pipelines. Skips transparency, post effects, upscaling and other camera passes. Assumes BGRA sRGB output. Bevy may still prepare intermediate textures. |
| cut-main | Branch from trim. Run main schedules, then use the reference wgpu draw on Bevy's device and surface | High for arbitrary scenes. Bypasses extraction, material and mesh preparation, visibility and the camera graph together. Sends the render timestamp. Clearing trackers without extraction can lose changes. |
| cut-hot | Same draw, also skip main schedules | Low for a fixed rigid batch, high for general editing. One matrix write, one pass, one submit. Requires an external wake source. |
| cut-periodic | Same as hot, but render normally every eighth callback | Simple to schedule. Adds regular slow frames and can leave changes stale. A diagnostic only. |
| rust-gpu | Same shader and draw code with standalone wgpu | No Bevy features or host. |

The [conditional draw](cuts.rs) retains the Bevy app and uses its window
acquisition and presentation. It uploads a second copy of geometry once
and keeps a separate depth target and optional multisample attachment.
It does not establish memory savings. The [reference shader](stack.wgsl)
handles this unlit color range only. The benchmark supplies synthetic +Z
normals for lighting. An earlier attempt removing both gizmo plugins hit
a missing resource during system validation. Retaining them worked. The
trimmed build warns about unavailable 2D gizmo rendering. The Wasm build
already excludes Bevy's pipelined rendering thread.

## Reproduction

Follow [stack setup](stack.md#reproduction) for the WebGPU mesh-aa build,
Three r187, verified model and environment variables. Use an empty output
directory. The harness reverses engine order at one sample.

```sh
export ENGINES=cut-default,cut-trim,cut-cpu,cut-direct,cut-main,cut-hot,cut-periodic,rust-gpu
export WIDTH=5120 RUNS=3 MS=1200
SAMPLES=1 STAGES=merged,posed bun .claude/skills/run-iron/stack.mjs > "$STACK_DIR/cuts.jsonl"
SAMPLES=4 STAGES=merged bun .claude/skills/run-iron/stack.mjs >> "$STACK_DIR/cuts.jsonl"
python3 benchmarks/render/coax3d/check_cuts.py "$STACK_DIR" "$STACK_DIR/cuts.jsonl"
```
