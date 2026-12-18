# What Iron gets from Bevy 0.20

**Decision · keep Bevy in production.** Treat packed geometry as a candidate
for one Bevy draw path. A one-pass tile benchmark cannot justify replacing
the application host. The first question is whether the same draw inside
Bevy gets most of the benefit while preserving picking, compositing and
material support. No production settings changed in this investigation.

## Which work repeats

A model change, a camera change and an exposed window require different
work. Iron can retain a mesh across all three. A new camera can still change
visibility, depth order, lighting and the pixels of every visible object.
A fresh canvas image still needs its visible contents, even if only one
matrix moved. Cached geometry avoids uploading it again. It does not by
itself eliminate draw commands.

[Iron's frame loop](../../../src/lib.rs#L131) runs the main schedules on an
engine tick. [Liveness](../../../src/document_bridge/liveness.rs) propagates
demand through visible embeds. The [redraw check](../../../src/lib.rs#L190)
can skip extraction and rendering after settling. An inactive camera can
reuse its texture while a different view changes. A forced static redraw of
the benchmark measures the cost of resubmitting a view, **not idle Iron**.

| Stage | Why it exists | What could be avoided |
|---|---|---|
| Main world | Input, time, tools, transform propagation, bounds, frusta and per-camera visibility. In Iron this includes model execution and reconciliation. | Re-evaluating unaffected tools, models and views. Preserve invalidation from camera moves, removals and late asset arrivals. |
| Extraction | Synchronize render entities, views, mesh state and assets into a render world. This isolates rendering and enables pipelining on native. Web runs these steps sequentially. | Transfer only changed records for a specialized primitive. A new view still needs current data. |
| Prepare and queue | Apply extracted changes, select pipelines, bin visible meshes, order transparency, prepare instance buffers, view uniforms and resource bindings. | Reuse stable bindings and batches. Invalidate on material, layer, target or visibility changes. |
| Render | Encode passes, bind state, draw, submit and present. A pass named upscaling can copy a view to its target at 1×. | Merge compatible opaque draws. Preserve transparent order, target format, depth and postprocessing. |

See Bevy's [SubApps::update](https://docs.rs/bevy_app/0.20.0/src/bevy_app/sub_app.rs.html#575-591),
[render sets](https://docs.rs/bevy_render/0.20.0/bevy_render/enum.RenderSystems.html)
and [mesh plugin](https://docs.rs/bevy_pbr/0.20.0/src/bevy_pbr/render/mesh.rs.html#245-318).

## Live Iron is a different workload

From the [existing live coax samples](../results/m5-coax3-1.json) on M5
headless Chrome at 1×, the medians of three five-second mean elapsed times
were 0.62 ms PreUpdate, 1.03 ms PostUpdate, 0.37 ms extraction and 1.42 ms
render update. The last includes 0.58 ms in Prepare and 0.35 ms in Render.
Render includes Iron's own vector work. The separate aggregate Chrome CPU
figure was 7.92 ms per update. Replacing only the camera lowered it to 6.92
ms, and bypassing the full render host to 6.84 ms. At [2×](../results/m5-coax3-2.json)
the corresponding figures were 7.88, 7.52 and 6.97 ms. Those prototypes
omit features. None measures removing the ECS from Iron.

The [first document sync](../../../src/document_bridge/mod.rs#L416)
consumes edits and model changes arriving before tools run. The
[second](../../../src/bevy_app/mod.rs#L319) applies edits made by tools in
the same frame, before propagation. Deleting it can add a frame of input
lag. Measure whether any inputs changed between the two calls. Merely
moving the same work out of Bevy would retain its cost.

## Controlled WebGPU measurements

Apple M5, Chrome 158, 1600×1000 at 1×, 60 Hz. The [unlit grid](updates.md)
has 1,024 unique meshes and 1,048,576 triangles. No Iron document or vector
work. Test 0 or 1,024 moving transforms while always drawing. The original
Bevy control disables prepasses and deferred lighting but uses default light
clustering. The Iron variant also disables GPU light clustering and uses
one cluster per camera, as [production does](../../../src/bevy_app/scene3d.rs#L45).
It does not include the production lights, materials or Filmic tone mapping.

| Path | Chrome CPU still / moving | Loop still / moving | Passes | Indexed mesh draws | Buffer writes still / moving |
|---|---:|---:|---:|---:|---:|
| Bevy original control | 6.43 / 6.73 | 3.41 / 3.72 | 9 | 1,024 | 9 / 11 |
| Bevy with Iron clustering | 6.05 / 6.32 | 3.26 / 3.55 | 4 | 1,024 | 9 / 11 |
| Direct | 7.19 / 6.69 | 1.07 / 1.08 | 1 | 1,024 | 0 / 1,024 |
| Packed direct | 4.14 / 4.42 | 0.31 / 0.49 | 1 | 1 | 0 / 1 |

CPU sums Chrome processes in ms/tick. Loop is elapsed ms including
animation and synchronous render work. Three 2 s windows per cell, one
launch per path, median of window means. The windows are noisy. Direct
and Bevy with Iron clustering overlap in total CPU. Do not infer that
a shorter loop saves the same amount of total CPU. All 16 screenshots
passed the reference and motion checks.

| Bevy with Iron clustering, elapsed ms | Still redraw | Moving |
|---|---:|---:|
| Main schedules, including animation | 0.457 | 0.466 |
| Extraction | 0.303 | 0.429 |
| Render-world update | 2.484 | 2.679 |
| ↳ PrepareMeshes interval | 0.054 | 0.327 |
| ↳ Prepare interval | 0.500 | 0.537 |
| ↳ Render interval | 1.584 | 1.494 |

The three indented rows are included in render update. The remaining
intervals include command application, views, specialization, queueing,
sorting and cleanup. [Markers](../../../src/perf.rs#L296) can include
unassigned systems. Medians need not sum. The recorded system counts are
registered systems, including markers. They do not tell us how many ran or
how much time the scheduler itself consumed.

**What we observed at the WebGPU boundary.** Three additional frames
per cell were counted after timing. The original control ran five
clustering passes even with no lights. Removing those left bin unpacking,
early mesh preprocessing, the opaque pass and final upscaling. The latter
two issued 1,024 indexed draws and one fullscreen draw. We counted two
queue submissions, two buffer creations and eleven bind group creations
per frame with Iron clustering, including stationary redraws. These are
API calls, not evidence of physical allocations or a leak. The direct path
bound a pipeline 1,024 times. Bevy with Iron clustering bound one twice
across its render passes. The individual direct path is not an optimized
lower bound on engine cost.

**What remains uncertain.** The original classification of the full
app.update() as fixed Bevy overhead was too strong. Most time in this
control went to rendering. This test does not separate scheduler dispatch
from useful work inside systems. Two attempts with PbrPlugin's GPU instance
builder disabled and one also forcing CPU preprocessing support timed out
at the first screenshot. No CPU-only result or cause was established.
The failed variants are excluded. Timing and command counts cannot prove
that a pass is safe to remove from a mixed lit scene.

## What a full removal would entail

| Current boundary | What stays in Iron | What would have to change or be replaced | Acceptance check |
|---|---|---|---|
| [Document projection](../../../src/document_bridge/materialize.rs) | Typed document, transactions, history, reactive demand and node IDs. Iron already skips entities for much of 2D. | Entity mapping for 3D and live 2D, scheduling, deferred commands, hierarchy, change detection, removal and cleanup. | Link views, drag through a formula, cancel, undo, reload, delete a selected parent. No stale handles. |
| [Cameras](../../../src/bevy_app/scene3d.rs) and [picking](../../../src/bevy_app/picking.rs) | Iron's hit policy, triangle tests, camera controls and SDK operations. | Camera math, transforms, layers, bounds, visibility, render targets and gizmo integration. A packed object must map back to node and triangle. | Orbit while dragging, near-plane clipping, multiple viewports, zoom and pick at 1× and 2×. Compare SDK projection against rendered pixels. |
| [Materials](../../../src/document_bridge/materialize.rs#L615) and [images](../../../src/document_bridge/image_plane.rs) | Authored colors, matte, glass, unlit and image data. | Asset lifetime, GPU residency, pipeline specialization, normals, depth, alpha order, double-sided surfaces, lines, texture sampling, lights and Blender Filmic. | Overlapping glass and opaque meshes, mirrored normals, lines, cropped images, texture replacement and repeated unload. |
| [Mixed views](../../../src/vector/hybrid.rs#L120) | Vello encoding, retained layers, Iron view dependencies and versioning. | Render-world integration, view textures, render order, exact pixel placement and [two alpha/color encodings](../../../src/vector/view_composite.rs). Includes [2D on 3D planes](../../../src/document_bridge/planes.rs) as well as 3D in 2D. | Change a nested view while zooming through a texture resize. No missing frame, stale texture, halo or pointer offset. |
| [Capture](../../../src/document_bridge/capture.rs) | Agent-facing content-only capture and request management. | Temporary cameras, asynchronous GPU readback, completion and cleanup. | Capture while editing and while idle. Verify exact view and overlay exclusion. |
| [Surfaces](../../../src/surface.rs) and [native pacing](../../../src-native/src/pacing.rs) | Browser worker and Tauri host, input bridge and pacing policy. | Device and queue integration, resize and recovery, WebGL2 fallback, Metal presentation and render-thread synchronization. | WebGPU, WebGL2 and native smoke, resize, sleep and wake, frame pacing and resource use. |

Bevy is already configured with a subset of [features](../../../Cargo.toml).
Iron does not need to reimplement an entire game engine. It also cannot
delete its Bevy dependency by replacing the camera shader. Bevy's rendering
plugins themselves depend on ECS resources, schedules, asset handles,
extraction and the render world. A smaller Bevy host is feasible to test.
Treat extracting the whole renderer as a standalone library as a separate
engineering project.

### Future fidelity

Iron already uses StandardMaterial, two point lights, tone mapping and
custom materials. It disables shadows on those lights, PBR prepasses and
the default deferred lighting plugin. The packed benchmark uses unlit
opaque geometry. Bevy's [Solari example](https://github.com/bevyengine/bevy/blob/v0.20.0/examples/3d/solari.rs)
demonstrates a separate optional ray-traced lighting and reference path
tracer path. Iron does not enable it. Before making GI a deciding factor,
verify device features and a representative scene on each target native
adapter, especially Metal. Neither a shipping path tracer nor verified
support on this Mac should be counted as a current advantage.

## Shortest next comparison

1. Keep the worker, render world, PBR cameras, view targets, Vello and UI.
   Add one opt-in packed **opaque grid** draw via a Bevy material or render
   phase. Use the same slot-to-element table for picking. There is an
   existing custom material example in Iron's planes. Bevy also has a
   [custom draw example](https://github.com/bevyengine/bevy/blob/v0.20.0/examples/shader_advanced/custom_shader_instancing.rs).
   Instancing alone does not combine distinct tile geometry.
2. Compare ordinary entities, a packed draw hosted by Bevy and the direct
   pass on identical data. Include packing time, memory, scattered edits,
   camera-only motion, deletion and selection. Test an overlapping glass
   mesh and a textured plane to catch depth and ordering regressions.
3. Keep any win scoped to compatible primitives. Recheck **live** coax
   separately. Its 11 draws include transparency and give much less
   opportunity to combine geometry. It should not inherit a speedup
   measured on 1,024 opaque tiles. Keep the [decision gates](../../../plans/rendering/decision-sprint.md)
   for a wider change. Measure compressed bytes, startup, resident memory,
   idle power and interaction latency before making a web footprint claim.

## Reproduction

Use the [scale build](scale.md#reproduction) through wasm-bindgen, with
MESH_DIR exported. From the checkout root run

```sh
STUDY=bevy MS=2000 bun .claude/skills/run-iron/mesh-scale.mjs > "$MESH_DIR/out.jsonl"
python3 benchmarks/render/coax3d/check_bevy.py "$MESH_DIR"
```

[Raw timings and commands](../results/bevy-audit.jsonl) ·
[stage instrumentation](scale.rs) ·
[command counter](../../../.claude/skills/run-iron/mesh-audit.mjs)
