# Reactive rendering in Iron

18 December 2026 · Implementation and decision record

## 20 December · Live two-panel proof

[Driver, observations and limits](../../benchmarks/render/coax3d/two-views.md) ·
[Demo plan](implementation/reference-demos.md) ·
[Optional component experiment](implementation/simulation-components.md)

The bridge now retains occurrence-specific camera reads. Extraction wakes
the pixels and preparation validates sampled tile allocations before reuse.
Both Chrome WebGPU windows passed with a single 10k-instance JS stream on
the existing device. The covered camera skipped 120 active draws and encoded
the current revision on return. 54 layer visits per step remain. The probe
runs in the engine worker and uses the graph's publication clock. It does
not expose a general JS component API or establish an end-to-end speedup.
Native library tests passed 94 with eight ignored. Stock WebGL2 and WebGPU
each passed six browser smoke assertions with no page errors. Next check a simultaneous
unrelated edit and camera change against full preparation, then bind a typed
stream to a named code-model output with reset and stale-result checks.

## 19 December · Interactive architecture walkthrough

[Three interactive diagrams](architecture/explorer.html) model the proposed frame,
independent views and producer outputs. Chrome checks at 320, 375, 728 and 1100 px
covered six frame paths, equal-value rebinding, waking a stale view and pausing
a producer. These are documentation checks. Next verify in the live editor that
a material-only edit wakes a sleeping camera without a pose write or mesh rebuild.

## Contract and acceptance

The document owns identity, demand and settled values. Rendering consumes those values.
A changed document version alone does not invalidate every pass. The renderer knows
about allocation replacement, target configuration, ordering, asset readiness and
device lifetime. Keep that knowledge out of document storage. Maintain one production
Bevy host while testing a removable camera path on the same device.

1. Study Aardvark and audit the current boundaries. Record the source findings below
   before changing them. Identify which work must survive a camera or paint edit.
2. Use one dimension-independent buffer implementation for 2D placements and the
   experimental 3D camera. Distinguish a changed byte range from a replaced binding.
   Verify identical, sparse, resized and full updates. Keep a bulk rebuild path.
3. Improve retained 2D. Share gradient ramps by contents independently of placement,
   use two texels for ordinary endpoint pairs, and constrain isolated opacity surfaces
   to conservative painted bounds. Preserve group overlap semantics. Qualify repeated
   and genuinely distinct moving rectangles and curves, reference pixels and live smoke.
4. Extend the opt-in forward probe on Bevy's device. Retain a single-sample opaque
   color and reverse depth result across transparent changes. Restore color before
   blending, preserve depth and current order. Redraw on view, opaque resource,
   material, clear or viewport changes. Keep the existing full path for unsupported
   cases. Exercise invalidation, depth, transparent motion, disappearance and fallback
   against freshly rendered pixels on Metal.
5. Run the same GPU implementation hosted and direct in Chrome on live coax and
   controlled assembly and scalar field workloads. Exercise rigid parent movement,
   sparse and dense updates. Include stock coax, cache off/on, fixed-pose parity,
   presentation-only and offscreen controls. Record CPU across Chrome processes,
   worker tail where available, uploads, hits, memory and limitations. Decide whether
   the evidence warrants migration and list missing capabilities. Keep the original
   50% CPU goal visible independently of the experimental outcome.
6. Run the affected native, browser and smoke checks, record results here and in
   the roadmap, commit and push. No production backend switch without equivalent
   imaging, acceptable p95, feature coverage and a repeatable end-to-end advantage
   attributable to removing Bevy. A negative result completes the experiment.

## Aardvark and the four lifetimes

[Lazy incremental computation, 2013](https://github.com/haraldsteinlechner/research/raw/master/papers/LazyIncrementalComputation.pdf)
§4 polls version predicates after visibility culling. An inverted dependency index
lets a cache test a common ancestor once. Bounds needed for culling must themselves
be current. Iron should use its existing dirty view set and resolved output identity
before comparing GPU data. Hidden consumers must catch up when shown.

[Incremental rendering VM, 2015](https://aardvark-community.github.io/renderingvm/)
maintains ordered instruction fragments and repairs state transitions at edits.
Section 3.4 explicitly abandons expensive compilation for unstable transparent order.
The Vulkan [command task](https://github.com/aardvark-platform/aardvark.rendering/blob/6b3a2eba8a8bc01d7c8599acdbee810a0cd5c776/src/Aardvark.Rendering.Vulkan/Runtime/CommandTask.fs#L1176-L1195)
adds before removing to preserve resources, updates dirty commands, and rebuilds
a small top-level stream. Its sorted bucket still computes depths and sorts. At
line 2247 commands, output and resource changes can force re-recording. Do not
translate desktop native code generation into a browser requirement.

* **Resources.** Track geometry/topology, per-occurrence transforms, fields and
  paint separately. Content writes can keep a handle. Capacity growth cannot.
  [Managed writers](https://github.com/aardvark-platform/aardvark.rendering/blob/6b3a2eba8a8bc01d7c8599acdbee810a0cd5c776/src/Aardvark.Rendering/Resources/Adaptive/ManagedBuffer.fs#L247-L262)
  consume changed inputs. Acceleration structures can try refit before rebuilding.
* **Commands.** Membership, order, shader specialization and binding generations
  determine replay validity. Existing Bevy bins already retain much of this.
  Never infer stable ordering from stable handles or a moved camera.
* **Results.** [Adaptive framebuffer computation](https://github.com/aardvark-platform/aardvark.rendering/blob/6b3a2eba8a8bc01d7c8599acdbee810a0cd5c776/src/Aardvark.Rendering/RenderTasks/RenderToExtensions.fs#L13-L49)
  wraps execution as a cached value. A reusable draw may still have to run.
  [Open CASCADE](https://github.com/Open-Cascade-SAS/OCCT/blob/V7_8_0/src/OpenGl/OpenGl_View.cxx#L2140-L2190)
  restores the main scene before immediate geometry. Keep color and depth together.
* **Presentation.** Composite only demanded views. A retained texture still incurs
  browser work when presented. Never add GPU timestamps to aggregate CPU or claim
  that a cached presentation measurement establishes a universal lower bound.

## Source decisions to carry forward

[Rive revision](https://github.com/rive-app/rive-runtime/tree/8f65f9129ea55002c5021a4c631a1642368de7c2)
and [ThorVG 1.1.4](https://github.com/thorvg/thorvg/tree/47658a80842f3b3182aded036190edf459beabe7)
are design references. These observations are backend-specific. Neither GPU engine
was timed against Iron here. The following are design constraints and alternatives
to the six deliverables above.

### Rive

* Component dirt propagates in dependency order. [Deferred resources](https://github.com/rive-app/rive-runtime/blob/8f65f9129ea55002c5021a4c631a1642368de7c2/renderer/include/rive/renderer/cmd/deferred_render_resource.hpp#L84-L112) pin versions
  after use, absorb redundant setters and allow in-place mutation before use.
  Optional [stream splicing](https://github.com/rive-app/rive-runtime/blob/8f65f9129ea55002c5021a4c631a1642368de7c2/renderer/include/rive/renderer/cmd/stream_splice.hpp#L17-L31) consumes every resource delta once in order and replays
  the latest child draws until replaced. Keep stable identities and never drop
  frees or overwrite data referenced by pending work. The normal renderer rewinds
  frame draw lists. A retained artboard alone does not imply resident GPU commands.
* [Path mutation IDs](https://github.com/rive-app/rive-runtime/blob/8f65f9129ea55002c5021a4c631a1642368de7c2/renderer/src/rive_render_path.cpp#L178-L245) invalidate cached local bounds and optional inner-fan CPU
  triangulation. A first sighting uses a frame arena, a second can earn durable
  storage. [The controller](https://github.com/rive-app/rive-runtime/blob/8f65f9129ea55002c5021a4c631a1642368de7c2/renderer/src/triangulation_controller.cpp#L11-L120) scores projected area against roughly N log N work and
  adapts a time budget using smoothed measurements and hysteresis. Use measured
  admission for optional optimizations only. Correctness follows exact dependencies.
  Stream rapidly changing geometry and retain reusable local meshes through pans.
* [Bitmap caches](https://github.com/rive-app/rive-runtime/blob/8f65f9129ea55002c5021a4c631a1642368de7c2/src/artboard.cpp#L4664-L4817) distinguish content, drawing pass, size and resolution from an
  outer transform. Eviction wakes the owner. Iron already has tile damage and
  view demand. Preserve both, including the first frame after reopening.
* [Compatible rectangle clips](https://github.com/rive-app/rive-runtime/blob/8f65f9129ea55002c5021a4c631a1642368de7c2/renderer/src/rive_renderer.cpp#L621-L675) intersect in common space. Reject empty intersections,
  preserve fractional edges and use general clipping for incompatible transforms.
  Lazy clip IDs need flush epochs. The [intersection board](https://github.com/rive-app/rive-runtime/blob/8f65f9129ea55002c5021a4c631a1642368de7c2/renderer/src/intersection_board.cpp#L116-L205) uses tiled SIMD bounds
  to find safe groups with order barriers. Start with adjacent compatible work.
* [Simple endpoint gradients](https://github.com/rive-app/rive-runtime/blob/8f65f9129ea55002c5021a4c631a1642368de7c2/renderer/src/render_context.cpp#L732-L810) use two texels. Complex ramps share texture rows by
  content. Preserve premultiplication, stop order, spread and texel centers.
  [GPU buffers](https://github.com/rive-app/rive-runtime/blob/8f65f9129ea55002c5021a4c631a1642368de7c2/renderer/src/render_context.cpp#L1025-L1143) grow with slack and trim to recent high water. Bound memory across
  dormant views. Curve patches, hairline coverage and atomic pixel-local storage
  require backend checks. Rive's [WebGPU atomic path](https://github.com/rive-app/rive-runtime/blob/8f65f9129ea55002c5021a4c631a1642368de7c2/renderer/src/webgpu/render_context_webgpu_impl.cpp#L2001-L2012) needs three fragment storage
  buffers. No assumption of that facility on WebGL2.

### ThorVG

* [Paint flags](https://github.com/thorvg/thorvg/blob/47658a80842f3b3182aded036190edf459beabe7/src/renderer/gpu_engine/wg/tvgWgRenderer.cpp#L258-L292) separate color, path, stroke, gradient, transform and clip. Its WebGPU
  shape update still [resets geometry](https://github.com/thorvg/thorvg/blob/47658a80842f3b3182aded036190edf459beabe7/src/renderer/gpu_engine/wg/tvgWgRenderData.cpp#L133-L188) on transforms and its [damage hooks](https://github.com/thorvg/thorvg/blob/47658a80842f3b3182aded036190edf459beabe7/src/renderer/gpu_engine/wg/tvgWgRenderer.cpp#L726-L748) report the
  full surface. Iron keeps local meshes and tile damage. Do not regress either.
* [Adjacent compatible solids](https://github.com/thorvg/thorvg/blob/47658a80842f3b3182aded036190edf459beabe7/src/renderer/gpu_engine/wg/tvgWgSolidBatch.cpp#L24-L58) and images share staged buffers. Preserve viewport,
  clip, blend, effect and painter-order boundaries. One reactive identity need
  not imply one draw or allocation. Its [stencil batches](https://github.com/thorvg/thorvg/blob/47658a80842f3b3182aded036190edf459beabe7/src/renderer/gpu_engine/wg/tvgWgStencilBatch.cpp#L27-L81) additionally require
  compatible fill rules and disjoint rounded device-space bounds.
* A [convexity probe](https://github.com/thorvg/thorvg/blob/47658a80842f3b3182aded036190edf459beabe7/src/renderer/gpu_engine/wg/tvgWgTessellator.cpp#L440-L524) enables direct triangle fans. For general fills, signed
  increment/decrement or [parity inversion](https://github.com/thorvg/thorvg/blob/47658a80842f3b3182aded036190edf459beabe7/src/renderer/gpu_engine/wg/tvgWgPipelines.cpp#L317-L318) followed by cover avoids resolving all
  topology on CPU. Costs include overdraw, finite stencil precision and conflicts
  with nested clips. Keep Lyon as a correctness path until proven on crossings.
  Opaque or proven overlap-free strokes can bypass isolation. [Thin-fill](https://github.com/thorvg/thorvg/blob/47658a80842f3b3182aded036190edf459beabe7/src/renderer/gpu_engine/tvgGpuCommon.cpp#L385-L393) stroke
  substitution and sub-quantum suppression require fidelity tests for science.
* [A scene decides](https://github.com/thorvg/thorvg/blob/47658a80842f3b3182aded036190edf459beabe7/src/renderer/tvgScene.h#L58-L164) whether masking, blending, effects or overlapping children
  require isolation. Reuse a parent target only when equivalent. Preserve group
  opacity across overlaps. Allocate bounded, [pooled targets](https://github.com/thorvg/thorvg/blob/47658a80842f3b3182aded036190edf459beabe7/src/renderer/gpu_engine/wg/tvgWgRenderTarget.cpp#L71-L104) and account for blur
  and shadow outsets before extending bounds optimizations to filters.

Vello's sparse strips and Classic's parallel scans show the importance of efficient
whole-scene regeneration. Keep sparse and dense controls. See the [qualification
suite](../../benchmarks/render/qualification/README.md) and [previous phase
replay](../../benchmarks/render/coax3d/retained.md).

## Evidence

Design review complete. The first verification gate covered shared buffers and 2D pixels.

### Shared state and 2D

[Words](../../src/retained_buffer.rs) owns a GPU buffer and its last packed
contents. Allocation replacement discards the comparison baseline. A sparse
write covers the minimal changed span. Growth and changed layouts get a full
upload. Separate slots per pass prevent queue writes from aliasing other draws.
The 2D placement stream, 3D camera and scalar stream use it. The 3D object
array keeps its separate disjoint-write policy for sparse movers.

Each live gradient run owns its ramp. The weak index uses the full sequence
of stop offsets and premultiplied sRGB values. Transform, gradient type and
spread remain per draw. Two endpoint colors occupy 8 bytes of texel payload
instead of 4096. Actual driver allocation granularity varies. Opacity groups
measure the union of prepared draws, clip to the viewport and round outward.
This avoids trusting a stale author-supplied bound. Shadow and blur still use
full targets. No change to the document format or graph scheduling.

[Expanded qualification](../../benchmarks/render/results/qualification/reactive-m5.json)
passed all 66 Iron frames across 14 cases. Two launches of 16 samples on
Metal are a correctness run. Distinct curves took 2.55 ms completed versus
0.41 ms for Vello GPU. Independent rectangles took 1.08 versus 0.48 ms.
The bottlenecks survive removal of repeated geometry. Six ThorVG CPU
fractional-rectangle disagreements remain. No broad 2D performance or engine
parity claim follows. Next check was the 3D restoration test.

### Retained camera

The [forward probe](../../benchmarks/render/coax3d/forward.rs) shares adjacent
immutable meshes and instances consecutive matching runs in input order.
The live adapter still resolves all visible objects and assumes immutable
mesh asset handles. An in-place asset edit needs a revision at that boundary.
The camera owns one fixed target configuration. Recreate it on device, physical
extent, format or sampling changes. The saved result tracks viewport, clear,
camera and lights, ordered opaque identities, culling and parameters. Changes
to scalar data conservatively invalidate it. Only a single-sample target with
copy destination usage and an opaque prefix followed by transparent draws
qualifies. Transparent objects read reverse depth and never write it. Copy
pristine opaque color into the target on every reuse and draw in supplied
order. The probe preserves its existing opacity partition and ordering, with
no general-purpose depth sort. The compositor, shader and asset restrictions
in the [probe contract](../../benchmarks/render/coax3d/README.md) apply.

Four Metal tests passed. They cover fixed versus replaced bindings, repeated
and partial writes, removal, interleaved classes, transparent motion and
order changes, culling, mesh replacement, viewport, camera, clear and 4×
fallback. Matched fresh and cached RGBA bytes include the first invalidated
frame. The assembly uploads 1,284 bytes per step (one parent translation and
eight whole changed instance records). The field uploads 3,072 bytes (768
scalars), preserving the topology and all transforms. Next check was the
browser comparison.

### Browser result and migration decision

[Driver and reproduction](../../benchmarks/render/coax3d/README.md#reactive-pass-experiment)
· [Raw launches](../../benchmarks/render/results/reactive.jsonl)
· [Checks](../../benchmarks/render/coax3d/check_reactive.py)

Apple M5, Chrome 158 WebGPU, 1600 × 1000 CSS pixels at 1×. Five fresh
launches, 19 windows per launch, 1.1 seconds per window. Alternated cache
order within each host. For each replay scene two distinct pinned frames
matched exactly across both hosts and both cache settings. This checks
the experimental renderer against itself. Its shader approximates Bevy
and the direct window omits unrelated panels. These are separate limitations.

Median Chrome process CPU in ms per tick, range across launches and median
of the worker p95s follow. The camera always uses the same forward code
outside the stock row. Hosted uses Bevy extraction and presentation.
Direct bypasses those schedules after using Bevy's device. Live includes
the graph and main world. Replay skips both.

| Live coax | CPU | Range | Worker p95 |
|---|---:|---:|---:|
| Stock | 6.88 | 6.53–7.09 | 4.15 |
| Hosted forward | 6.80 | 6.02–6.84 | 4.03 |
| Hosted with opaque reuse | 6.51 | 6.20–7.14 | 4.03 |
| Direct forward | 6.53 | 4.68–8.23 | 3.53 |
| Direct with opaque reuse | 6.23 | 5.13–8.66 | 3.63 |

| Replay | Hosted full | Hosted cache | Direct full | Direct cache |
|---|---:|---:|---:|---:|
| Coax | 6.87 | 7.02 | 4.86 | 4.72 |
| Assembly | 7.60 | 6.79 | 4.21 | 4.59 |
| Scalar field | 7.06 | 7.54 | 4.58 | 4.45 |

All 1,336 measured coax cache decisions hit. All 1,337 measured assembly
and field decisions rebuilt, as required. Each cache adds 1.5 MiB of RGBA8
payload at 1024 × 384 plus depth store/load traffic on an existing attachment.
These are logical bytes, excluding driver overhead. Even the perfect hits did
not produce a consistent aggregate benefit. Offscreen-only replay measured
2.19 ms, presentation-only 5.79 ms (3.69–7.47). Independent medians cannot
be added or treated as a lower bound.

Without caching, direct replay beat hosted on five of five coax and assembly
pairs and four of five field pairs. Paired median savings were 1.57, 3.40
and 2.59 ms respectively. Host order was fixed by canvas ownership, so this
includes compositor and ordering effects. In live coax, direct won only two
of five pairs without caching and three with it. Paired median savings were
−0.30 and +0.06 ms. The live result is the migration gate. No claim of a
50% reduction, 120 Hz, M2 performance or lower GPU execution time follows.

**Keep production Bevy.** Keep the alternate camera opt-in. Before replacing
the host, match the complete window and multi-view compositor, asset revision
handling, picking, transparent sorting, color management and material lighting.
Preserve the PBR and shader route for shadows, environment lighting and future
native GI. Recheck device recovery, WebGL2, memory and resize with the same
workloads and require repeatable live savings without worse tail latency.
The [existing feature inventory](../../benchmarks/render/coax3d/bevy.md)
covers additional engine responsibilities. Those are conditions for reopening
migration, outside this experimental implementation.

### Verification and disposition

All six implementation gates resolved on the tested machine. Production
WebGPU and WebGL2 builds restored. [1×](../../benchmarks/render/results/qualification/reactive-browser-1.json)
and [2×](../../benchmarks/render/results/qualification/reactive-browser-2.json)
emoji gesture comparisons passed on both backends. Smoke runs at 1× gave
six assertions each. Sparse edits, undo/redo and dense pan passed. A lost
buffer label initially hid placement writes from the test. Restoring that
diagnostic label exposed 60 writes, 7,200 bytes and zero new placement
buffers on warm WebGPU pan. Browser timing data predates that label-only
change. A raw GitHub connection reset interrupted the WebGL2 2× download.
Resumed the emoji and atlas checks with six local SVGs verified byte for
byte against the v2.042 release via jsDelivr.

Ten vector unit tests, four forward Metal tests, the independent Metal
gradient/group test and six Python controls passed. The opt-in WebGPU
probe and mesh scale example both build. The native gradient test verifies
shared ramp widths, group overlap, transparent margins, translated replay
and removal. No engine switch. The next unmet product check remains lower
total browser CPU in the complete editor at matched quality and cadence.

## 19 December · Live lifecycle investigation

[Results and reproduction](../../benchmarks/render/coax3d/lifecycle.md).
Four Chrome launches, 112 timing windows, separate executor profiles and
two sets of three identical pinned image pairs. Of the mean 1.970 ms gap
in worker savings, 1.344 ms comes from cheaper live extraction and render,
0.572 ms from slower main schedules on direct. A fixed arithmetic control
varied by host. Physical core placement remains unknown. Four graph-driven
pulse updates bypassed all eleven mesh representations after bootstrap.
The bypass failed to save CPU consistently. Keep Bevy. Next check a real
texture-only change with all panels and PBR, preserving display lists and
invalidating only the dependent composite. The 50% CPU goal remains open.

## 19 December · Remove the engine worker

[Implementation, raw measurements and boundaries](../../benchmarks/render/coax3d/standalone/README.md).
The previous direct path still dispatched about 204 systems per tick.
A dedicated Wasm crate with no Bevy dependency now resolves actual coax
geometry, material and pulse changes from the document. Three pinned
forward viewer images match exactly. The camera, layout and static
surround still come from a setup capture. A fresh browser run and a
replacement worker on the original editor page both remove the engine.
Four pairs of launches and a shifted control expose a time-dependent
spike that had inflated the apparent cost of mesh bypass.

The stock-to-replacement paired medians were 66% fewer instructions and
33% less aggregate CPU. The clean viewer reached 50% lower CPU at the
median, with two of four pairs below the goal. The evidence supports
developing a Bevy-free viewer further. The same result has yet to be
demonstrated in a working editor. Next replace the fixed camera and
surround inputs with live view state and 2D composition, then restore
picking and measure each addition with the same counters. Keep stock
PBR as the higher-feature comparison until shader parity is measured.

## 19 December · Interactive composition and editor handoff

[Implementation, reproduction and capability limits](../../benchmarks/render/coax3d/standalone/README.md)
and [measurements](../../benchmarks/render/results/interactive.jsonl).
The WebGPU worker now derives vector records, camera and 11 meshes from
the document. Panning and zooming reuse geometry. The animated cutaway
needs no 2D repaints. Placement changes on unclipped root leaves skip
projection. Title drag fell from 39.31 M instructions in the pilot to
12.68 M across two reruns. All 1960 final interactive ticks had one
model answer, four patched objects and zero full projections.

The opt-in development view pauses the original editor loop. The draft
uses Store gestures and transactions and returns a guarded op batch.
Verified picking, drag, undo, redo, orbit, zoom, pan, resize, XML edits,
host undo, discard and stale-version rejection. Stock WebGPU smoke passed
six assertions. All three direct-forward crops stayed within one 8-bit
step. Bevy PBR remains separate. The pinned camera interior differs by
more than 12 steps on 5.6% of pixels.

Three editor launches had zero host frames during the draft windows.
Median paired savings were 63.1% of retired instructions and 36.8% of CPU.
The 50% CPU target remains open. Next run one real embedded panel with
the document remaining authoritative throughout and inspector subscriptions
active. Compare at identical view extents. Prioritize avoiding all-layer
resubmission during pan and separating presentation, resize and transaction
costs before broadening the shader implementation.

## 19 December · Cross-engine investigation

[Eight specialist studies and the producer probe](research/README.md)
led to [shared decisions](architecture/rendering-architecture.md) and an
[ordered implementation plan](implementation/production-roadmap.md).
The application built for both browser backends and passed native host
type checking. The standalone 3D shader currently needs storage buffers.
The source inventory checks 140 named paths with seven reference trees
pinned. It leaves unread files explicit.

The packed JS probe measured a 0.213 ms round trip for 100k active rows
against 7.15 ms through JSON. It excludes the Store, GPU and app transport.
Next attribute fixed costs in a matched editor and test a camera-only
wake after the awake tail expires. In parallel test one typed producer
batch to an instance stream with an aggregate graph output.
