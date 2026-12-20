# Clipping, compositing, masks, opacity and effects: Rive, ThorVG, Skia vs Iron

Research note, 2026-12-19. Scope: how the three reference renderers decide
*when a layer (offscreen target) is needed* and *how clips reach the pixel
pipeline*, compared with Iron's retained 2D renderer (`src/vector/mesh.rs`,
`src/vector/recording.rs`) and the Bevy-free standalone worker
(`benchmarks/render/coax3d/standalone/projection.rs`). References live in
`~/Documents/PROGRAM_LOCAL/iron-renderer-references`.

## What Iron does today

**Recording.** `DisplayListBuilder` (`src/vector/recording.rs`) records scope
commands: `PushClip{transform, shape}`, `PushOpacity{opacity, bounds}`,
`PushBlur`, `PushShadow`, `PushBlend{mode}`, all closed by `PopLayer`.
`opacity()` already short-circuits `>= 1` (no scope) and `<= 0` (drops the
subtree). `blurred()` drops an empty scope and computes its 3σ bounds after the
fact. `Recorded::cmd_bounds` gives scope commands `None`.

**Clips.** `Geometry::run` (`mesh.rs`) turns an axis-unknown `PushClip` of a
`Shape::Rect` into a unit-quad `push_clip(None, m)` with no tessellation, and any
other clip shape into a tessellated mesh. `Scene::push_clip` emits a
`Mode::Enter` draw and pushes it on `stack`. `Scene::pop` re-emits it as
`Mode::Leave`. The pipelines in `Renderer::new` use stencil `Equal` with
`IncrementClamp`/`DecrementClamp` and `ColorWrites::empty()`, so nested clips
are a stencil depth counter (`pass.set_stencil_reference(depth)`). An empty path
becomes a degenerate `Affine::scale(0.)` quad so the reference still advances.
A clip adds enter and leave operations and makes its containing pass use stencil. Multiple clips can share that pass.
`common_pipeline` returns `None` as soon as any draw is not `Mode::Over`.

**Layers.** `Renderer::render` walks `Op::Begin/End`. For each effect it
allocates a fresh `surface(...)`:
- `Effect::Opacity` gets a target sized to `composite_rect` (union of child
  draw bounds, expanded to integers, intersected with the viewport) and an
  integer offset so the sample grid is kept.
- Blur/shadow/blend get a **full-viewport** target; blur takes a second
  full-size `temp`.
- `isolated_pair` fuses `Normal{Blend(SrcIn)}` and `Normal{Blend(SoftLight)}`
  into one `Paint::Composite(src, back, kind)` draw over a tight rect.
- `DestIn`/`DestOut` map to `Mode::Mask`/`Mode::Erase` blend states (Zero,
  SrcAlpha / OneMinusSrcAlpha), so luminance or inverse masks of arbitrary
  content are not expressible except through these two.

**Standalone.** `projection.rs::Scene::children` *multiplies* `appearance.opacity`
down the tree into each leaf's paint alpha (`paint.alpha *= …`), never emitting
`PushOpacity`. Clips are re-emitted per leaf: `push()` prefixes each item with
every ancestor `PushClip` (re-expressed in the leaf's space by
`world.inverse() * basis`) and trims `bounds` by each clip's bbox, returning early
when the intersection is empty. `live.rs` notes that moving under a clip means
recording the clip again.

## Rive (`rive-runtime/renderer/src/rive_renderer.cpp`, `render_context.cpp`)

- `RiveRenderer::clipPath` asks `IsAABB(rawPath)` and, when the frame supports
  it, goes to `clipRectImpl`. Otherwise it goes to `clipPathImpl`.
  `clipRectImpl` keeps **one** clip rect per render state, as a
  `clipRect` + `clipRectMatrix` + lazy `clipRectInverseMatrix`. A second rect is
  accepted only if `transform_rect_to_new_space` can re-express it in the
  existing rect's matrix (no skew/rotation between them). Otherwise it falls
  back to a path clip. The shader tests the rect analytically per fragment
  (`clipRectInverseMatrix` is passed per draw, `render_context.cpp` ~4034).
  No stencil, no extra draw.
- Path clips get a `clipID`. A clip is drawn once per frame into the clip
  buffer (`isClipUpdate`, `getWritableClipInfo`), and draws carry the ID, so
  N leaves under one clip cost one clip coverage draw, not N.
- `overallClipPixelBounds` is tracked on the state stack. Once it is empty,
  every later draw returns immediately (see the `clipPath`/stroke clip branches
  ~560). Empty-tessellation strokes set it empty instead of drawing.
- `modulateOpacity` multiplies a state-stack opacity into each paint colour
  (`modulated(color, opacity)`). Rive's runtime opacity is **non-isolated by
  design**: overlapping children double-blend, and the editor accepts that.
- Saved clip stacks are copied with `clipID = 0` (lines 185–204), re-uploaded
  lazily, keyed by an epoch (`clipRectEpoch`).

## ThorVG (`thorvg/src/renderer/tvgPaint.cpp`, `tvgScene.h`, `gpu_engine/wg/`)

- `_compFastTrack` (tvgPaint.cpp): a clipper that is a 4-point rectangle with
  `rightAngle(tm) && !skewed(tm)` becomes `renderer->viewport(after)`, which is a
  scissor, intersected with the current one. `_clipRect` additionally detects a
  rotated quad that *contains* the whole current viewport, in which case the
  clip is a no-op. Only otherwise does the clip go into `clips` as render data
  (a stencil clip in `WgStencilBatch`).
- `Paint::Impl::update` (~199–265) skips the mask entirely when the mask target
  is a solid shape with alpha 255 (Alpha) or alpha 0 (InvAlpha): the "mask that
  changes nothing" fast path.
- `Scene::needComposition` (tvgScene.h:58) is the rule to test against Iron semantics:
  opacity 0 or no paints means nothing to do. Effects/mask/non-normal blend mean
  a layer. Opacity 255 means no layer. **A translucent scene with a single
  Shape or Picture child needs no layer**: the opacity is pushed into the child.
  Only otherwise is it marked `CompositionFlag::Opacity`.
- `WgRenderer::beginComposite`/`endComposite` split mask vs blend onto two scene
  tasks: the new task is masked but unblended, the current one is blended but
  unmasked. Masks support Alpha, InvAlpha, Luma, InvLuma, plus Add, Subtract,
  Intersect, Difference, Lighten, Darken between masks.
- Effects: `Scene` with `effects` extends its render region by each effect's
  spread (tvgScene.h ~185), and a single effect is applied `direct` when it is
  the only post-processing (~158). It disables partial damage (`partialDmg`) for
  effect scenes.

## Skia (`skia/src/gpu/graphite/ClipStack.cpp`, `skia/src/core/SkRecordOpts.cpp`)

- `ClipStack::visitClipStackForDraw` classifies every draw against the clip
  with `SimplifyForDraw` into `kClipsOutDraw` (skip), `kNone` (scissor only),
  `kReplacesDraw`, or `kComplexInteraction`. Only the last pays for real clip
  coverage. The scissor is `snap_scissor(outerBounds)`. A draw fully inside the
  clip's *inner* bounds is free.
- Graphite renders clip elements as depth-only draws ordered by
  `CompressedPaintersOrder` (`updateClipStateForDraw`,
  `recordDeferredClipDraws`). A clip element is drawn once, lazily, only if some
  draw actually intersects it (`fUsageBounds`), and invalidated by index.
  Complex shapes go to `ClipAtlasManager` (a coverage atlas) instead of MSAA.
- `SkRecordOpts::fold_opacity_layer_color_to_paint` and
  `SkRecordNoopSaveLayerDrawRestores`: a `saveLayer(alpha)` wrapping a single
  draw folds the alpha into that draw's paint and deletes the layer, provided
  the layer paint has no filter/blend/colour filter. This is the same rule as
  ThorVG's single-child rule, applied at record time.

## Adopt / adapt / reject

| # | Item | Verdict | Where in Iron |
|---|------|---------|---------------|
| 1 | Single-draw opacity fold (ThorVG `needComposition`, Skia `fold_opacity_layer_color_to_paint`) | **Adopt** | `DisplayListBuilder::opacity`: after `f`, if the scope holds exactly one `Fill`/`Stroke` with a solid or gradient brush, multiply the brush alpha and drop the `PushOpacity`/`PopLayer`. Images also qualify via a tint alpha. |
| 2 | Analytic rect clip (Rive `clipRectImpl`, ThorVG `_compFastTrack`) | **Adopt** | `Geometry::run` already detects `Shape::Rect`. When `base * transform` is axis-aligned, emit a **scissor** (pixel-aligned) or a per-instance clip-rect uniform (fractional) instead of `Mode::Enter/Leave`. That keeps `common_pipeline` on `COLOR_ONLY`/`DIRECT` and removes the stencil attachment for the most common clip (frames, embeds). Nested axis-aligned rects intersect into one rect (Rive's `transform_rect_to_new_space`). |
| 3 | Clip influence classification (Skia `SimplifyForDraw`) | **Adopt (bbox only)** | Per draw: draw bbox inside clip's inner rect means no clip. Disjoint means cull (the standalone `push()` already culls). The inner rect is the rect itself, or the rounded rect minus its corners. No general shape-vs-shape simplification. |
| 4 | Clip drawn once per frame and shared by ID (Rive `clipID`, Graphite deferred clip draws) | **Adapt** | The standalone `push()` replays every ancestor clip per leaf, so a frame with 500 children costs 500× Enter + Leave. Keep per-leaf *recording* (needed for independent replay and retained reuse), but in `Scene` coalesce consecutive leaves whose clip prefix is the same `Arc` (pointer-equal shape + transform) into one Enter…Leave. Iron's stencil counter already supports this; only the dedup is missing. |
| 5 | Empty-clip early out (Rive `overallClipPixelBounds`) | **Adopt** | `Scene`: track device bounds of the clip stack and skip `Op::Draw` once it is empty, rather than drawing into a stencil that rejects everything. |
| 6 | Tight layer bounds for every effect (ThorVG region extension) | **Adopt** | `Renderer::render` sizes only `Effect::Opacity` tightly. Blur/shadow/blend allocate full-viewport targets (two for blur). Use `composite_rect` grown by 3σ plus the shadow offset (bounds are already in `PushBlur/PushShadow`) so a blurred chip on a 5K view stops costing two 5K targets. |
| 7 | Pool layer targets by size class | **Adopt** | `surface()` allocates on every `End`. Reuse `self.scratch`-style pooling, rounded up to 64 px buckets, for layer targets. |
| 8 | Rich mask methods (ThorVG Luma/InvLuma/mask boolean ops) | **Adapt, on demand** | Add `Mode::Luma` only when a document facet needs it. Keep masks as `PushBlend(DestIn/DestOut)` scopes. Reject the mask-on-mask boolean ops until a component asks for them. |
| 9 | Non-isolated opacity everywhere (Rive `modulateOpacity`) | **Reject for the editor path** | Iron's `opacity()` doc promises "overlapping children share one opacity". The standalone projection currently violates that (it multiplies alpha into each leaf), so a translucent group of overlapping shapes renders differently in the worker than in Iron. Fix: the standalone should emit `PushOpacity` for groups with more than one drawing descendant and fold only the single-leaf case (#1). Per-leaf opacity is fine as an explicit, documented approximation for the coax benchmark only. |
| 10 | Clip atlas (Graphite `ClipAtlasManager`) | **Reject for now** | Iron's clips are frames, rounded rects and ellipses, so analytic rect/rrect coverage (#2 extended to rrect via SDF) covers them. Revisit if path clips show up in profiles. |
| 11 | Mask fast tracks (ThorVG opaque-solid mask means skip) | **Adopt** | Cheap: a `DestIn` scope whose mask is one opaque fill covering the content bbox is a clip, so it becomes #2/#4. |

## Risks

- **Scissor and MSAA edges.** A scissor is binary per pixel. Only use it when
  the device-space rect is integer-aligned (as `resolved()` already requires
  for quads). A fractional rect needs analytic coverage in `mesh.wgsl`, or the
  edge differs from the stencil path at 4× MSAA. Golden-image diffs must
  tolerate 1/4-coverage at most on edges.
- **Opacity folding and gradients/overlaps.** Folding is exact only for a
  single draw. Folding a stroke+fill pair (two commands, one leaf) is *not*
  exact where they overlap. Skia and ThorVG both restrict the fold to one paint.
- **Clip dedup and retained reuse.** Coalescing by `Arc` pointer only works if
  projection shares the clip `Shape` instead of cloning it per leaf (`push()`
  does `shape.clone()` today). Compare by pointer, not by value, to stay O(1).
- **Stencil overflow.** `IncrementClamp` on 8 bits saturates at 255 nested
  clips. `projection.rs` caps recursion at depth 32 but not clip count per
  path. Moving rect clips off the stencil (#2) reduces the risk.
- **WebGL2.** No `IncrementClamp` issue, but MSAA resolve plus stencil on
  WebGL2 is the expensive path (renderbuffer blits). #2 helps WebGL2 most.
  Per-instance clip-rect uniforms must fit WebGL2's instance attribute limits
  (the 72-byte instance stride is already at 5 attributes).
- **Isolation semantics change.** #9 changes standalone pixels for translucent
  groups. Gate it with a sanity image (`renderer-sanity-checks.md`).

## Measurable checks

Per-frame GPU time (timestamp queries native/WebGPU, `EXT_disjoint_timer_query_webgl2`
on WebGL2), pass count, offscreen target bytes allocated per frame, and stencil
attachment presence. Run each with one tab open (single-tab worst case) at 1× and 2×.

| Scene | Content | Expect after #1, #2, #4–#7 |
|-------|---------|---------------------------|
| **empty** | page, no nodes | 0 layer targets, 0 stencil passes, frame cost equal to the clear |
| **tiny** | one rect in a frame clip, opacity 0.5 | 0 layers (fold), 0 stencil (scissor), 1 pass, `DIRECT` or `COLOR_ONLY` |
| **sparse** | 20 frames × 5 children, rounded clips, 3 translucent groups, 1 blurred chip | Enter/Leave draws = number of distinct clips (20), not number of leaves (100). Blur target bytes ≤ (chip bbox + 6σ)² × 4 × 2, not 2× viewport |
| **dense** | 2,000 leaves under 200 nested clips (depth 4), 50 translucent overlapping groups, masks | layers = 50 (isolated groups only). Stencil depth ≤ 4. Frame time native/WebGPU/WebGL2 each ≤ current baseline. Pixel diff against Vello CPU ≤ edge tolerance |

Correctness gates for each scene: Iron retained vs Vello/Skia reference
(`benchmarks/render/src/qualify.rs`), Iron vs standalone pixel diff (should be
0 after #9), and the overlapping-translucent-group image (expect 0 double-blend).

```
deep|iron/src/vector/mesh.rs|Scene::push_clip/pop/clip, Geometry::run rect clip, Renderer::new stencil+blend modes, render Op::Begin/End layers, isolated_pair, composite_rect, common_pipeline, resolved
deep|iron/src/vector/recording.rs|DrawCmd scope variants, DisplayListBuilder::opacity/blurred/shadowed, cmd_bounds
deep|iron/benchmarks/render/coax3d/standalone/projection.rs|Scene::children alpha multiply and ClipFrame, Scene::push per-leaf clip replay
reviewed|iron/benchmarks/render/coax3d/standalone/live.rs|clip re-record on move note, layer list
reviewed|iron/src/vector/display_list.rs|DisplayListRebuild change detection, unbalanced clip assert
reviewed|iron/src/vector/retained.rs|extract_layers dirtiness, layer cache
deep|rive-runtime/renderer/src/rive_renderer.cpp|clipPath IsAABB, clipRectImpl, transform_rect_to_new_space, modulateOpacity, overallClipPixelBounds, clip stack copy clipID reset
reviewed|rive-runtime/renderer/src/render_context.cpp|grep hits only: clipID/getWritableClipInfo, isClipUpdate, clipRectInverseMatrix per draw
deep|thorvg/src/renderer/tvgPaint.cpp|_clipRect, _compFastTrack, Paint::Impl::update mask fast track, render compose
deep|thorvg/src/renderer/tvgScene.h|needComposition, update opacity override, effects region extension
reviewed|thorvg/src/renderer/gpu_engine/wg/tvgWgRenderer.cpp|beginComposite/endComposite mask vs blend split, blend
reviewed|thorvg/src/renderer/gpu_engine/wg/tvgWgCompositor.cpp|function signatures only: setScissorRegion, renderStencilBatch, composeScene
deep|skia/src/gpu/graphite/ClipStack.cpp|SimplifyForDraw, visitClipStackForDraw, updateClipStateForDraw, recordDeferredClipDraws
reviewed|skia/src/core/SkRecordOpts.cpp|fold_opacity_layer_color_to_paint, SkRecordNoopSaveLayerDrawRestores
```
