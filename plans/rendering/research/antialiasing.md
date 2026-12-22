# Coverage, antialiasing and precision: Iron vs Rive, Vello, Skia, ThorVG

19 December 2026 · research note for the [retained renderer](../retained-mesh.md).
Reference sources: `~/Documents/PROGRAM_LOCAL/iron-renderer-references`. A
source read rather than measured: every claim about speed below is a hypothesis
for the checks in §6.

> **Since 22 December 2026** the web engine draws what is at rest with 36 samples and smooths
> 3D ([edge quality](../implementation/qualification.md#edge-quality)). This note records what
> was true before.

## 1. What Iron does today

| Path | Coverage | Precision |
|---|---|---|
| Retained vector meshes (`src/vector/mesh.rs`, `mesh.wgsl`) | 4× MSAA colour plus `Stencil8` (`surface(d,size,COLOR,4)`, `mesh.rs:943`). Lyon `FillTessellator` with the original winding rule; strokes are expanded on the CPU by `kurbo::stroke` and then filled. The shader writes `v.rgba` with no edge term. | Recording-local `f32` vertices after the cmd transform (`vertex()`); placement in `vs` is `f32` axes + origin. Flattening tolerance `0.12 / (scale·stretch(m))` (`fill`), with the scale rounded **up** to a power of two (`stretch(base).max(1).log2().ceil().exp2()`), so the error is ≤0.12 device px at the bucket and finer below it. |
| Pixel-aligned textured quads (`resolved()`, `common_pipeline`) | Single-sample, no stencil (atlas tiles, isolated layers, series layers already carry coverage). | Integer test on the `f64` affine before narrowing. |
| Series (`src/vector/series.rs`, `series.wgsl`) | Analytic: one screen-space capsule per edge, distance to segment, `coverage = clamp(w+0.5-d, 0, min(1,2w))`, combined with `BlendOperation::Max` into an `Rgba8Unorm` layer. | Columns rebased to `origin()` in `f64` before `f32` (epoch timestamps safe). |
| 3D (`src/bevy_app/scene3d.rs:179`) | `Msaa::Off`, no FXAA/SMAA/TAA. **No AA at all.** | Bevy defaults. |

## 2. What the references do

**Rive** (`rive-runtime/renderer/src/shaders/draw_path_common.glsl`,
`draw_path.vert`, `common.glsl`). The vertex shader emits stroke/fill
geometry bloated by `aaRadius = manhattan_pixel_width(M, norm) * AA_RADIUS`
(`AA_RADIUS = .5`, or `0` in MSAA mode) and packs two signed coverage
distances in `v_coverages`; the fragment takes `min(coverages.x, coverages.y)`
(`find_stroke_coverage`). When `aaRadius > strokeRadius` the stroke is widened
to the AA ramp and multiplied by `globalCoverage = strokeRadius/aaRadius`:
thin strokes never produce sub-pixel triangles, they fade. Fills rely on
fan triangles with signed coverage accumulated in pixel-local storage
(`draw_raster_order_path.frag`, `atomic_draw.glsl`); where PLS is absent the
`msaa` mode uses stencil-then-cover (`stencil_draw.glsl`, `draw_msaa_resolve.frag`).
Hairlines are a separate flag (`VERTEX_FLAG_HAIRLINE_STROKE`, `draw.cpp`
`hairlineFilled*` verbs).

**Vello.** Classic GPU (`research/vello_shaders/shader/fine.wgsl`): `fill_path`
is exact analytic area coverage per pixel from flattened lines, plus
`fill_path_ms` / `fill_path_ms_evenodd` 8/16-sample bitmask modes (`countOneBits(...)*0.125`).
Sparse strips (`vello_common/src/strip.rs`, `strip_generator.rs`,
`flatten.rs`): flatten at `TOL = 0.25` px, emit 4-px-tall strips with per-pixel
alpha only along edges and `fill_gap` solid spans between them. The cost is
proportional to edge pixels, not to area or triangles.

**Skia Graphite** (`src/gpu/graphite/Device.cpp::chooseRenderer`,
`render/PerEdgeAAQuadRenderStep.cpp`, `render/AnalyticRRectRenderStep.cpp`).
A renderer is chosen per draw: pixel-aligned rects go to `nonAABounds()` (no
coverage), quads to per-edge analytic AA (`edgeDistances`, `kHR2 = 0.5·√2`
outset), rects/rrects/lines/hairlines to `analyticRRect`, circular arcs to
`circularArc`, small paths (`drawBounds <= minPathSizeForMSAA`) to a raster
or compute atlas, and only the rest to tessellation + MSAA. Analytic clipping
is `NonMSAAClip`; AA clips that need per-sample depth force MSAA (`Device.cpp:2176`).

**ThorVG WebGPU/GL** (`gpu_engine/wg/tvgWgRenderTarget.cpp:66`,
`tvgWgCompositor.cpp:235`, `gl/tvgGlRenderTarget.cpp:48`). 4× MSAA colour +
`Depth24PlusStencil8`, stencil-then-cover, CPU tessellation
(`tvgWgTessellator.cpp`). Only the gradient seam uses `fwidth`
(`tvgWgShaderSrc.cpp:222`). This is the closest match to Iron's design and
inherits the same thin-stroke limits.

## 3. Where Iron loses, and why

1. **Thin strokes under 4× MSAA.** A 0.25 device-pixel stroke can miss
   sample positions and shimmer in motion. Specific Rive and Skia paths
   widen thin geometry and modulate coverage. Iron's series capsules
   limit coverage by diameter. Validate the actual area and flicker across
   device scales before extending that approach to general strokes.
2. **Coverage ceiling.** Four binary samples give five fractional coverage
   levels on a single opaque edge before further compositing. Analytic
   coverage can preserve finer gradations on an 8-bit destination. Text
   drawn through filled glyph outlines is subject to the same sampling.
3. **Conflation.** MSAA is conflation-free per sample, which is a strength
   over Rive/Vello analytic area at abutting edges (no seams on shared
   edges). Keep it for fills where that matters (tiled maps, pie slices).
4. **Precision of meshes.** Mesh vertices are not rebased: a recording
   whose coordinates are large (epoch-time annotations, long timelines
   zoomed far in) loses `f32` precision (~1 ULP = 0.0625 at 1e6, 1 unit
   at 1e7, before zoom). Series already rebase via `origin()`; meshes should too,
   with the offset folded into the per-occurrence affine (computed in `f64`).
5. **Bucket refinement only goes up.** `entry.scale` grows but never
   shrinks; the error budget is fine but triangle count stays at the
   largest zoom ever seen (memory, not quality). Separate check.
6. **3D has no AA.** Thin wireframes, gizmo lines and coax edges alias
   at 1×. Check wireframe motion separately from shaded silhouettes.

## 4. Adopt / adapt / reject

| Idea | Source | Verdict |
|---|---|---|
| Per-draw renderer choice: aligned rect → no AA, simple shape → analytic, rest → MSAA | Skia `chooseRenderer` | **Adapt.** Iron already has `resolved()`; extend the classification at mesh-build time to rect/rrect/line with analytic edge distances in a vertex attribute. Lets common UI draws skip the MSAA pass and resolve. |
| Bloat thin strokes to the AA ramp and scale alpha (`globalCoverage`) | Rive `draw_path_common.glsl` | **Adopt** for strokes whose device width `< 1 px` (or `< 1/√2` sample spacing): emit the stroke as Iron's series-style capsule quads (one per flattened segment, `Max` blend in an isolated layer, or plain `Over` for single-segment ticks). Same formula as `series.wgsl`, so no new mechanism. Cache by device width bucket. |
| Analytic area coverage for fills | Vello `fill_path`, sparse strips | **Reject for now** as a general replacement: needs compute or a CPU strip pass per zoom, which breaks "pan reuses geometry". Revisit only if dense filled plots (heatmaps of polygons) show MSAA bandwidth as the bottleneck. |
| Pixel-local-storage coverage accumulation | Rive PLS/atomic | **Reject:** not in WebGPU or WebGL2. |
| 8×/16× MSAA | Vello ms16, Skia `kComputeMSAA16` | **Reject** as default (WebGPU guarantees 1 and 4 only); 4× is the portable ceiling. |
| Small-path atlas | Skia `kTessellationAndSmallAtlas` | **Adapt later**: Iron's atlas exists; route tiny dense glyph-like icons there if §6 dense shows triangle-setup limits. |
| Rebase mesh coordinates | Iron `series.rs` `origin()` | **Adopt**: subtract the run's bounds origin in `f64` before `vertex()`, add it in the placement affine. |
| MSAA or FXAA for 3D | Bevy `Msaa::Sample4` / `Fxaa` | **Test** `Msaa::Sample4` where the 3D camera renders into its own target; FXAA only if the WebGL2 cost check fails. Lines need the same capsule treatment as 2D for sub-pixel widths. |

## 5. Risks

- Capsule strokes miss miter/bevel joins; acceptable only below ~1 px where
  joins are invisible. Above that, keep kurbo expansion + MSAA.
- `Max` blending within one stroke is correct; across different strokes it
  must be `Over`, so each thin stroke needs its own layer or a per-stroke
  flush. Batch by colour only when strokes do not overlap.
- Analytic edge AA on rects seams with MSAA neighbours at shared edges
  (Skia's reason to fall back to `nonAABounds` when aligned). Test tiled
  rects explicitly.
- WebGL2: `Stencil8` may widen; 4× MSAA resolve is the main bandwidth cost
  at 2×. Measuring the MSAA-skip win there matters more than on Metal,
  where `TRANSIENT_ATTACHMENT` keeps samples in tile memory.
- 3D MSAA multiplies depth-target memory; check the embedded-camera atlas
  path does not double-allocate.

## 6. Measurable checks (native Metal, WebGPU, WebGL2; 1× and 2×)

Each scene runs pan + idle; record GPU time per frame, MSAA passes, resolves,
triangles, buffer bytes, and a pixel diff against a Vello CPU (analytic)
reference rendered at 16× supersampling.

| Scene | Content | Pass |
|---|---|---|
| empty | blank composition | 0 MSAA passes, 0 resolves; frame cost equals clear. |
| tiny | one 0.25/0.5/1 px line at 37 sub-pixel offsets, 0°–90° in 5° steps | mean coverage within 5 % of `width` at every offset; frame-to-frame alpha std-dev on 0.1 px pan < 2 % (today expected to fail for MSAA strokes). |
| sparse | axes + 20 ticks + 3 series + labels (typical plot) | after the rect/line classification, ≥ 80 % of draws take the no-MSAA path; diff vs reference < 1/255 mean, < 8/255 p99 on edges. |
| dense | 10k thin strokes (gridded) and 2k filled polygons; one plot with x ~ 1.7e9 (epoch s) zoomed to 1 s/px | no vertex jitter > 1/16 px after rebasing; GPU time ≤ today's; triangle count doesn't grow after zooming out (bucket note §3.5). |
| 3D | coax wireframe + gizmo at 1× | edge diff vs 4× SSAA reference falls by ≥ 50 % with MSAA; frame budget in the coax target (`retained-mesh.md` check 3) still met. |

Next unmet check: the **tiny** scene, because it decides whether the capsule
stroke path (§4 row 2) is needed before anything else.

```
deep|iron/src/vector/mesh.rs|fill, triangulate, stretch, scale bucket in Geometry, surface, resolved, common_pipeline: MSAA 4x + stencil, tolerance, f32 vertices
deep|iron/src/vector/mesh.wgsl|vs, fs: no edge coverage term, placement f32
deep|iron/src/vector/series.wgsl|vs, fs: capsule distance coverage min(1,2w)
reviewed|iron/src/vector/series.rs|mesh origin rebase, Max blend pipeline, Rgba8 layer
reviewed|iron/src/bevy_app/scene3d.rs|Camera3d Msaa::Off, no post AA
reviewed|iron/plans/rendering/retained-mesh.md|design contract and acceptance checks
deep|rive-runtime/renderer/src/shaders/draw_path_common.glsl|aaRadius, globalCoverage thin-stroke bloat, outCoverages
reviewed|rive-runtime/renderer/src/shaders/draw_path.vert|v_coverages, find_stroke_coverage, find_fill_coverage
reviewed|rive-runtime/renderer/src/shaders/common.glsl|AA_RADIUS 0.5 vs 0 in MSAA mode
reviewed|rive-runtime/renderer/src/shaders/constants.glsl|VERTEX_FLAG_HAIRLINE_STROKE, feather constants
reviewed|rive-runtime/renderer/src/draw.cpp|hairlineFilled verbs
deep|skia/src/gpu/graphite/Device.cpp|chooseRenderer, PathRendererStrategy, minPathSizeForMSAA, NonMSAAClip
reviewed|skia/src/gpu/graphite/render/PerEdgeAAQuadRenderStep.cpp|edgeDistances, kHR2 outset, per-edge flags
reviewed|skia/src/gpu/graphite/render/AnalyticRRectRenderStep.cpp|hairline rect/rrect/line instance encoding
deep|vello/research/vello_shaders/shader/fine.wgsl|fill_path analytic area, fill_path_ms, fill_path_ms_evenodd
reviewed|vello/vello_common/src/strip.rs|Strip alpha_idx, fill_gap, visit_strip_fill_segments
reviewed|vello/vello_common/src/strip_generator.rs|generate_filled_path, generate_stroked_path
reviewed|vello/vello_common/src/flatten.rs|TOL 0.25 flattening tolerance
reviewed|thorvg/src/renderer/gpu_engine/wg/tvgWgRenderTarget.cpp|4x MSAA colour target
reviewed|thorvg/src/renderer/gpu_engine/wg/tvgWgCompositor.cpp|getDepthStencilView Depth24PlusStencil8 4x
reviewed|thorvg/src/renderer/gpu_engine/wg/tvgWgShaderSrc.cpp|fwidth gradient seam coverage only
reviewed|thorvg/src/renderer/gpu_engine/gl/tvgGlRenderTarget.cpp|glRenderbufferStorageMultisample 4
reviewed|thorvg/src/renderer/gpu_engine/wg/tvgWgTessellator.cpp|CPU stroke tessellation epsilons
```
