# Geometry: curves, strokes, tessellation and reuse

19 December 2026 · research note for the [retained renderer](../retained-mesh.md)

This note compares how Rive's GPU renderer and ThorVG's GPU engines (WebGPU and
GL) turn paths into triangles with how Iron's retained renderer does it. It
covers the content Iron draws: science (plots, axes, ticks, dense series), SVG
style illustration, and text. Reference sources are in
`iron-renderer-references/`. The study covered tessellation and caching only,
not shaders or the compositors. It took about five minutes, so the findings say
where to look and do not replace a measurement.

## What each engine does

### Iron (`src/vector/mesh.rs`)

- **Key and lifetime.** `Geometry::run` keys a run by the `Arc<Recorded>`
  address plus the first command index. `Entry.owner` is a `Weak`, and
  `Geometry::collect` drops entries whose recording has died. Each new recording
  gets new geometry, even when only one command changed. There is no
  per-command or per-path cache.
- **Tolerance.** `fill()` uses `tol = 0.12 / (scale · stretch(m))`. Here `m` is
  the command's own transform and `scale` is
  `stretch(base).max(1).log2().ceil().exp2()`, the occurrence's projected scale
  rounded up to a power of two. When an occurrence needs a larger scale than the
  entry has, `entry.runs.clear()` rebuilds every run of that recording. A lower
  scale reuses the finer mesh. The scale only ratchets up, so after one deep
  zoom the entry keeps its fine meshes until the recording dies.
- **Space.** Vertices are `m * p`, so each command's transform is baked into the
  mesh. The per-occurrence `base` (view, placement, atlas slot) goes to the
  shader as `Draw.m`. Different views and atlas slots share one set of buffers.
- **Curves and fills.** `triangulate()` gives Lyon's `FillTessellator` the path
  with its original quads and cubics and the original fill rule. Lyon flattens
  them at `tol` and runs a sweep-line triangulation, so the output has no
  overlapping triangles and needs no stencil pass. Rectangles skip Lyon and
  become four vertices. Circles and rounded rectangles are flattened by Kurbo
  first.
- **Strokes.** `kurbo::stroke(path, style, …, tol)` expands the outline on the
  CPU in command-local space, and Lyon then fills the outline with NonZero.
  Joins, caps, dashes and miters all come from Kurbo. Thin or hairline strokes
  get no special case, so coverage depends on MSAA (`only_aligned_coverage_…`
  test).
- **Batching.** Adjacent solid fills and strokes append into one
  `Triangles`/`Mesh`. A clip, gradient, `BlurredRect`, image, or a `Series`
  after the first command ends the run. `Shape::Series` strokes go to the
  separate [retained-series](../retained-series.md) path (`retained.rs:845`).
- **Text.** Glyphs arrive as filled paths and take the same Lyon path.
  `glyph_contours_keep_their_fill_rule` checks this. There is no glyph atlas
  and no per-glyph mesh cache: a glyph's geometry is shared only when the same
  recording redraws it.

### Rive (`rive-runtime/renderer/src`)

- **Two paths per fill.** `PathDraw::Make` (`draw.cpp` ~1064–1120) decides per
  draw:
  - **Interior triangulation.** `GrInnerFanTriangulator` builds a
    transform-independent mesh of the path's inner polygon. Curved edges stay
    "outer cubic" patches that the GPU tessellates. Only fills qualify: no
    strokes, feathers or inkbleed.
  - **Midpoint fan.** Used for everything else. The GPU tessellates the path
    fresh every frame from segment counts the CPU computes.
- **Triangulation cache.** `RiveRenderPath::cachedTriangulator()`
  (`rive_render_path.cpp:178`) keeps the triangulator while
  `getRawPathMutationID()` stays the same (a global atomic counter that changes
  on every edit). The cached mesh does not depend on the transform or the fill
  rule. `initForInteriorTriangulation` handles a negative determinant by
  reversing triangles and negating winding for each draw. This is the same
  property Iron gets by sending `base` to the shader. Rive also keeps the
  command's own transform out of the mesh, and Iron does not.
- **Admission control.** `TriangulationController::admits`
  (`triangulation_controller.cpp`) scores a path as `area / (n·log2 n)` over its
  verb count. On a cache miss it triangulates only paths whose score beats a
  threshold. `endFrame` moves that threshold with an EWMA of the measured
  triangulation time against a per-frame budget, using a hysteresis band and a
  bracket on the scores seen that frame. Small or verb-heavy paths stay on the
  per-frame GPU path.
- **Segment counts.** The code around `draw.cpp:715–790` computes parametric
  segments with Wang's formula in the view space (`VectorXform(viewMatrix)`) at
  `kParametricPrecision`, four cubics at a time with SIMD. It then runs a chord
  test (`cubicsFitChords4`, tolerance 1/4 of Wang's) that drops nearly flat
  pieces to one segment. Strokes add polar segments from the stroke radius
  times `findMaxScale()` (`initForMidpointFan`, ~1586–1630). Stroke tessellation
  therefore always matches the current zoom and never goes stale.
- **Coverage.** Stroke and fill antialiasing is analytic (atomic, clockwise or
  MSAA modes, plus a feather atlas). Thin geometry needs no minimum-width
  trick.

### ThorVG GPU (`thorvg/src/renderer/gpu_engine`)

- **Rebuild on every change.** `WgShape::run` (`wg/tvgWgRenderData.cpp:139`)
  starts with `reset()`. The source comment there says *"bad idea to reset
  meshes always"*. It retessellates when `RenderUpdateFlag::Transform | Path`
  is set, so a pan or zoom rebuilds the geometry.
- **Transformed space.** `gpuOptimize` (`tvgGpuCommon.cpp:235`) maps points
  through the matrix first, then simplifies them and tracks thin paths
  (`ThinPathTracker`). The mesh is in device space, so a view can't share it.
- **Fills.** `gpuTessellateFill` (`tvgGpuTessellator.cpp:37`) builds a plain
  triangle fan per contour, with `Bezier::segments()` uniform steps for each
  cubic. `GpuConvexProbe` and `gpuEdgesCross` mark convex paths. A convex path
  draws directly (`*Conv` pipelines in `tvgWgCompositor.cpp`). A concave one
  goes through stencil-then-cover (`mStencilBatch`, Depth24PlusStencil8, 4×
  MSAA).
- **Thin fills.** A path whose transformed width is too thin is either skipped
  (`SkipFill`) or redrawn as a `MIN_WG_STROKE_WIDTH` bevel stroke with
  `MIN_WG_STROKE_ALPHA` opacity (`Thin`).
- **Strokes.** `WgStroker` (`wg/tvgWgTessellator.cpp`) emits triangles
  directly, with `qualityScale` taken from the transform. It also tracks
  `overlapFree`: a convex, monotone outline with no self-overlap can skip the
  stencil pass that prevents double blending.
- **Text.** `tvgText.h` loads glyph outlines into the text's single
  `Shape`'s `rs.path`. Text is an ordinary shape and gets no reuse beyond
  that.

## Recommendations

| Idea | Verdict | Why |
|---|---|---|
| Mesh independent of the transform, transform in the shader (Rive) | **Keep, and extend** | Iron already does this for `base`. Leave the command's transform `m` out of the mesh as well when `m` is a similarity, and send `base·m` per draw. This lets repeated glyphs, markers and ticks with different translations share one mesh. Keep baking non-uniform or skewed `m`, where the stroke shape depends on it. |
| Per-path content key (Rive's `mutationID`) | **Adapt** | The `Arc` address plus start is per recording, so editing one tick re-meshes the whole run. Key solid-path meshes by a content hash of `(path elements, stroke style, fill rule)` with a `Weak`-held value, the way `Ramps` already does. Then a new recording with mostly unchanged paths, the usual case for an edit or an animated port, reuses most of its meshes, and the run only has to concatenate them. It deletes the address-reuse guard, so it is a swap, not a parallel layer. |
| Admission budget | Defer | Stable Coax playback had zero full projections. Profile cold and changing shapes first. Never display an obsolete mesh after a topology edit. |
| Wang's formula | Adapt | Use a conservative subdivision estimate to predict cost. Verify actual transformed error independently. |
| Lower a shared scale | Adapt | Trim only under pressure after checking all current view demands. Avoid an always-running countdown and re-tessellation oscillation. |
| Per-frame GPU tessellation of strokes and curves (Rive midpoint fan) | **Reject for now** | It needs a tessellation texture, compute or vertex pulling, and per-backend shaders (WebGL2 has no storage buffers in vertex shaders). That is a second geometry mechanism next to Lyon, and the 1,500-line breaker applies. Retained CPU meshes already reuse well on pan. Look again only if zoom-driven re-meshing of dense strokes shows up in coax or plot traces. |
| Rebuild on transform, device-space mesh (ThorVG) | **Reject** | It is the opposite of the retained goal and breaks multi-view sharing. ThorVG's own source comments call it a bad idea. |
| Stencil-then-cover for concave fills (ThorVG) | **Reject** | Lyon's sweep produces overlap-free triangles, so a simple fill needs no stencil. Test GL cost directly. The cost is CPU time, which the controller above can bound. |
| Thin-fill and hairline floor (ThorVG `Thin`/`SkipFill`) | **Adapt for science** | Sub-pixel axis lines, grid lines and ticks under MSAA alone flicker as they pan and can vanish below about ¼ px. Widen strokes thinner than a minimum device width to that minimum and scale alpha by the ratio, in the shader from `base`, so the mesh stays transform-independent. Cull fills thinner than about 1/16 px. |
| `overlapFree` stroke flag (ThorVG) | **Not needed** | Kurbo outline plus a NonZero Lyon fill gives single coverage already. |
| Glyph-level mesh cache | **Adopt with the content key** | Text is the densest repeated geometry in science views. With the content key and similarity-free meshes above, the same glyph at the same size class becomes one mesh drawn many times. An atlas, as an alternative, belongs in a text plan. |

## Risks

- **Quality versus scale at shared meshes.** Factoring `m` out of the mesh means
  the tolerance must come from the largest `stretch(base·m)` among the
  occurrences that share it, which the current `entry.scale` logic already
  does per recording. Strokes under a non-uniform `m` must stay baked.
- **Content hashing cost.** Hashing every path element each frame could cost
  more than it saves on tiny scenes. Hash once at recording time (the recording
  is immutable) and store the hash with the command.
- **Budgeted tessellation causes pops.** A coarse-then-fine swap is visible. It
  is limited to frames that are already over budget, and the canvas suite
  should show no difference after the settle frame.
- **Lyon failures.** `tessellate_path` errors are only logged, and the run
  draws nothing. Count them in qualification, and fall back to a coarser
  tolerance or EvenOdd retry before dropping the geometry.
- **WebGL2.** Anything that needs storage buffers in the vertex stage (Rive-style
  GPU tessellation) is out. Every recommendation above stays vertex-buffer
  only.

## Measurable checks

Run each on native (wgpu/Metal), WebGPU and WebGL2, at 1× and 2×. Use one tab
open, and the demo document versus an empty one
([perf note](../renderer-qualification.md)).

1. **Empty.** An empty composition makes zero buffer creations after the first
   frame, and Geometry holds 0 entries after `collect`.
2. **Tiny** (one rectangle, one glyph run). Panning makes 0 buffer creations
   and 0 Lyon calls. A zoom ×4 makes exactly one rebuild per affected run, and
   after zooming back check that memory pressure can trim unused detail.
3. **Sparse** (a plot with axes, ticks, labels and a few series). Editing one
   tick label retessellates only that label's paths when content keys are in
   (count Lyon calls per edit: currently the whole run, target ≤ edited paths).
   Hairline grid lines at 0.3 px device width stay at stable coverage while
   panning (pixel variance across 1 px subpixel pans < threshold), and are not
   absent.
4. **Dense** (coax playback, a text-heavy panel, an SVG illustration with
   ≥10k path verbs). Worker ms per update spent in `fill`/`triangulate` is recorded
   at p50 and p95, separately for cold and warm frames. Use the shared
   qualification gates for end-to-end time and image comparison.
5. **Multi-view.** Show the same recording in two views at 1× and 8× zoom.
   There is one set of vertex/index buffers, sized for 8×. Closing the 8× view
   lets the scale decay. Atlas slot plus live view share buffers (allocation
   count unchanged on opening the second view).
6. **Glyph reuse** (after the content key). Count meshes against glyph
   instances in the text panel. The target is meshes ≈ distinct
   (glyph, size class).

```
deep|iron/src/vector/mesh.rs|fill, triangulate, stretch, upload, Geometry::run, Geometry::collect, Entry scale ratchet, glyph_contours_keep_their_fill_rule
reviewed|iron/plans/rendering/retained-mesh.md|decision, geometry key and refinement summary
reviewed|iron/src/vector/retained.rs|Series stroke dispatch at 845
deep|rive-runtime/renderer/src/draw.cpp|PathDraw::Make triangulation choice, initForInteriorTriangulation, Wang's/chord segment counts, initForMidpointFan polar segments
deep|rive-runtime/renderer/src/rive_render_path.cpp|getRawPathMutationID, cachedTriangulator, createTriangulator
deep|rive-runtime/renderer/src/triangulation_controller.cpp|admits score area/(n log n), endFrame EWMA budget tuning
deep|thorvg/src/renderer/gpu_engine/wg/tvgWgRenderData.cpp|WgShape::run reset-on-transform, thin fill and stroke update
deep|thorvg/src/renderer/gpu_engine/tvgGpuTessellator.cpp|gpuTessellateFill fan, convex probe, cubic segments
reviewed|thorvg/src/renderer/gpu_engine/tvgGpuCommon.cpp|gpuOptimize transformed-space simplification, ThinPathTracker, GpuConvexProbe
reviewed|thorvg/src/renderer/gpu_engine/wg/tvgWgTessellator.cpp|WgStroker qualityScale, overlapFree, joins
reviewed|thorvg/src/renderer/gpu_engine/wg/tvgWgCompositor.cpp|convex pipelines, depth-stencil attachment
reviewed|thorvg/src/renderer/gpu_engine/wg/tvgWgRenderer.cpp|mStencilBatch dispatch
reviewed|thorvg/src/renderer/tvgText.h|glyph outlines loaded into one Shape path
```
