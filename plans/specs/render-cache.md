# Render cache: chunks, raster tiles, and when to use which

**Status:** approved 2026-10-23. Phases 0, 1 and 2 done the same day (§10), with the inspector's phases A and B. Phase 3 only if the inspector shows the need (§6). §7's rigid move of a split group, and tiles keyed by sub-pixel phase, built 2026-10-24 in [`instance-cache.md`](instance-cache.md) phase B.
**Relates to:** [`rendering/architecture.md`](../rendering/architecture.md) §4–8 (the
three levels of retention, the contracts and acceptance tests this spec builds on),
[`handoff-render.md`](../handoff-render.md) §4 items 3–4, [`view-textures.md`](view-textures.md)
§3–4 (density buckets, the pooled `(texture, uv rect)` allocation),
[`render-inspector.md`](render-inspector.md) (the view that shows all of this).

**Decisions (user, 2026-10-23):**
- **Stretched zoom.** During a zoom gesture, cached pixels are drawn stretched and
  re-rendered sharp once the gesture settles, as Chrome does.
- **Automatic.** The renderer decides what to cache. There is no per-group switch; the
  render inspector shows what it decided.

## 1. What this is for

A large static drawing should pan and zoom at frame rate, and editing one shape inside
it should cost about what that shape costs, not what the drawing costs. A small
document should look and cost exactly what it does today.

## 2. Where the time goes now

The Prussia coat of arms (42,667 nodes, 28,083 paths, 603k anchors) in the Controls
tab, `wasm-bench`, GPU, 1600×1000 at DPR 1. Times are p50 worker CPU, ms per frame.
The scenario is `.claude/skills/run-iron/bench-large-svg.txt`.

| Scenario | Changed frame | `display_list` | `extract` | `encode` | Drawn nodes / commands | fps |
|---|---|---|---|---|---|---|
| Idle, fitted (Shift+1) | 67.6 (×4/s) | 33.1 | 0.0 | 0.1 | 29,200 / – | 86 |
| Pan, fitted | 254.3 | 26.1 | 21.2 | **170.7** | 29,200 / 42,839 | 5 |
| Cmd-drag one deep shape, fitted | 241.4 | 33.7 | 22.1 | **175.3** | 29,200 / 42,839 | 43* |
| Zoom gesture (Ctrl-wheel) | 195.2 | 12.6 | 8.7 | **96.9** | – / 42,832 | 10 |
| Idle, zoomed in (≈3×) | 141.6 | 9.7 | 0.0 | 0.1 | 7,514 / – | 52 |
| Pan, zoomed in | 86.3 | 9.3 | 6.9 | **42.0** | 7,514 / 11,720 | 9 |

\* fps counts frames in which nothing changed. Picking is 0.7 ms throughout, and the
spatial index keeps it there (no change needed). Four findings:

1. **Encoding is the cost of motion**: about 4 µs per command, every command, every frame
   the view moves. 171 ms is ten frames' budget. Vello's prepared work is in device
   pixels, so any pan or zoom re-encodes everything visible (architecture.md §3).
   Only reusing *pixels* removes this for pan and zoom.
2. **One changed shape re-encodes the whole view** (the drag row): the scene is one unit.
3. **Building and copying the display list costs 30–55 ms on its own**, because it is
   rebuilt and extracted whole, in view space, whenever anything changes.
4. **Idle is not idle.** The Stats view's text (a session node, `#JMAIjp5`) changes
   about four times a second, and every change rebuilds *every* panel's display list:
   33 ms for a panel the Stats text is not in. Zoomed in, the hover outline's
   `overlay_geometry` also recomputes (55 ms) on each of those ticks. It keys on the
   global `GeometryRevision`, which is the open half of handoff §4 item 3.

## 3. The model

```
composition ──partition──▶ chunks ──layerize (per view)──▶ layers ──▶ view texture
  (store)                (vector subgroups:   live layer:  encoded each render
                          own display list,   raster layer: tiles at a scale
                          own revision)                     bucket, drawn as quads
```

- **Chunk.** A painter-contiguous piece of a composition's content: an authored
  subtree, or a run of small siblings. It has its own display list in *composition
  space* and a revision, and it is the unit of change. Chunks are per composition and
  shared by every view of it. These are the "vector subgroups" the inspector tints.
- **Layer.** A painter-contiguous run of chunks drawn one way in one view:
  - a **live layer** is encoded into a Vello scene whenever the view re-renders (today's
    behaviour, for everything);
  - a **raster layer** is a sparse set of tiles holding its pixels at a scale bucket,
    drawn as textured quads.
- **Tile.** A 256×256 px square of a raster layer at one scale bucket, in composition
  space, stored in a shared atlas.

Painter order is the order of layers. A layer is a run of chunks, chunks are runs of
preorder, and tiles hold a whole layer's pixels for their square. So no arrangement of
caching can reorder anything (architecture.md §7, "A → moving B → C").

### 3.1 Why these units

- **Raster pays for pan and zoom; vector retention does not.** A retained Vello scene is
  valid only while device-space placement is unchanged (architecture.md §3). Panning
  and zooming change it for every chunk, so the vector half helps only edits, with the
  view still. The raster half is what the slow rows in §2 need.
- **Tiles, in composition space, per layer** (Chrome's design, researched 2026-10-23:
  `cc` keeps a sparse `PictureLayerTiling` per layer per raster scale, pans by
  compositing existing tiles, and stretches stale-scale tiles during a pinch). Tiles
  bound memory to what is on or near screen at any zoom. A whole-chunk surface at 8×
  zoom would be 8k×12k px.
- **Cold runs share one layer.** Baking each chunk separately would store mostly
  transparent pixels once per overlapping chunk. One layer per run of cold chunks is
  one set of tiles per screen area, as in Chrome's layers.

## 4. Chunks (phase 1)

### 4.1 Partition

Per composition, from the document tree, recomputed only when structure changes, with
hysteresis so ids stay stable:

1. Estimate each node's **cost** from its drawable: commands it emits, weighted by path
   segments (a packed path's anchor count is on its `Geometry`). Sum it up the tree.
2. Walk down from the composition. A subtree whose cost is at most `CHUNK_MAX` becomes
   one chunk. A larger group splits into its children.
3. Merge consecutive small siblings (each under `CHUNK_MIN`) into run chunks, up to
   `CHUNK_MAX`. Runs never cross a parent, so they stay painter-contiguous.
4. **Boundaries that are forced:**
   - an embed (2D or 3D) is a chunk of its own;
   - anything that changes every frame regardless of edits is its own chunk: a 3D embed's
     texture, a free-running source's output (free-running.md);
   - a chunk never contains part of an isolation scope (group opacity, a clip frame)
     unless it contains the whole group: a layer boundary must not cut a `push_layer`
     in two.

Starting values: `CHUNK_MAX` ≈ 2,000 commands (about 8 ms to encode), `CHUNK_MIN` ≈ 50.
The Prussia file becomes roughly 20–40 chunks. A demo-sized composition is one or two.

**Chunk id:** the first node's id, plus a run marker for run chunks. **Revision:** the
largest of its nodes' local and placement revisions (`geom::Revisions`), plus any
binding inputs read from outside it.

### 4.2 Per-chunk display lists in composition space

`render_document_layer` today walks each panel's visible nodes into one list, with the
view's transform baked into every command. That is why a pan rebuilds the list (26 ms)
and extracts it (21 ms) even though nothing in the document changed. Instead:

- Each chunk keeps its own `DisplayList` in composition space, rebuilt only when its
  revision changes. Embeds inside it draw under their occurrence transform, as today.
- A view's frame is its **layer plan**: the visible chunks, from the spatial index, as
  layers. Each layer carries the view transform, applied at emit time
  (`emit_layer`'s `base`).
- Extract copies only chunk lists that changed (shared `Arc`s), plus the layer plan.

### 4.3 Phase 0, before this

Two fixes that change no design, so that measurements mean what they say:

1. **A panel rebuilds only for changes it shows**: its composition, what it embeds, and
   loose nodes for the viewer. A Stats tick then rebuilds the Stats view alone. Expect
   idle-fitted `changed_frame` to go from 67.6 ms to under 1 ms.
2. **`overlay_geometry` keys on the lit and selected nodes' subtree revisions**, not the
   global `GeometryRevision` (handoff §4 item 3, the open half).

**Phase 1 exit:**
- Panning no longer rebuilds or extracts any chunk list: `display_list` and `extract`
  under 1 ms in the pan rows.
- A one-shape drag rebuilds one chunk's list.
- `encode` is unchanged; that is phase 2.
- Pixels identical to today: the smoke's screenshots, and a full-view pixel compare on
  the stress and Prussia scenes.

## 5. Raster layers (phase 2)

As built, §10 phase 2: a hot chunk stays in its group and only the squares it touches
are split (replacing §5.4's promotion), tiles bake in scenes of their own, and a
settled view bakes at its exact scale.

### 5.1 Layerization: which chunks are raster (the heuristic)

Decided per view, each frame, from measured costs, with hysteresis:

| Rule | Why |
|---|---|
| **Hot chunks are live.** A chunk is hot from the moment a gesture watches any of its nodes, or one is in PathEdit, until 500 ms after its last revision change. A chunk with a live source is always hot | Never bake what is being edited; entering editing takes it off the cache at once |
| **Only expensive views bake.** If the view's cold visible content would encode in under `LIVE_OK` (≈4 ms), everything stays live | Small documents keep exact vector pixels and use no texture memory: today's look and cost |
| **Cold runs bake once cold for `SETTLE` (≈300 ms)** | A chunk edited in bursts does not bake between strokes |
| **Over budget, the least recently visible tiles go first; a layer without tiles draws live** | Memory pressure never shows stale or missing content (architecture.md §7) |
| **A chunk whose content cannot be baked stays live**: backdrop-dependent blends (none exist yet), anything with a per-frame source | Correctness, not cost |

"Would encode in" uses the per-chunk encode times the backend already measures (§4),
falling back to the cost estimate for a chunk not yet encoded.

The result for the measured scenes:
- **Prussia, idle:** one or two raster layers.
- **Prussia, dragging one shape:** raster below, the dragged chunk live, raster above.
- **The Controls demo alone:** all live, as today.

### 5.2 Tiles, buckets, and the stretched zoom

- **Scale bucket:** √2 steps of the view's device scale (px per composition unit, DPR
  included), rounded *up*. A tile is then sampled at magnification ≤ 1, a bilinear
  downsample of at most √2, which stays sharp. Vello's image paint is bilinear with no
  mipmaps (`peniko::ImageQuality::Medium`), which is why buckets and rebakes are needed.
- **Tile:** 256×256 px of one layer at one bucket, with a 1 px gutter against bilinear
  seams. Keyed by `(composition, layer, layer revision, bucket, tx, ty)`, so two views at
  the same bucket share tiles.
- **During a zoom gesture** (scale changing in the last 150 ms), draw the existing tiles
  stretched, finding the nearest bucket for each tile area. Bake nothing new unless
  magnification passes 2 (zooming in) or ½ (zooming out). In that case, bake the next
  bucket for visible tiles, centre first, and swap each tile in as it lands. When
  zooming out, bake the lower bucket ahead of need, as `cc` does. Lower buckets are
  cheap: fewer pixels and the same commands culled harder.
- **After the gesture settles:** bake the ideal bucket for visible tiles, progressively.
  Keep the old bucket as a fallback until the view is covered, then evict tilings that
  aren't seen (`cc`: "Aggressively remove any tilings that are not seen").
- **Panning** composites existing tiles. Baking prefetches a one-tile margin, biased in
  the direction of motion.
- **Fallback for a tile that is missing**, in order:
  1. the same layer at another bucket, stretched;
  2. the layer drawn live, clipped to the missing area.
  The second is correct but costly, and it is counted (architecture.md §7: "Every
  full-view fallback is counted and timed").

### 5.3 Baking

- **A tile bake** is the layer's chunk lists, culled to the tile's square through the
  spatial index, encoded under `scale(bucket)` and a translate to the tile's origin,
  into the tile's atlas rect.
- **Budget:** at most `BAKE_MS` (≈6 ms) of encode per frame, measured. Visible tiles first,
  then the prefetch margin. A dense tile that alone exceeds the budget still bakes,
  and its time is reported.
- **Atlas:** 2048² RGBA8 pages (16 MB, 64 tiles each), from a pool, within
  `RASTER_BUDGET` (default 256 MB, lowered to fit `max_texture_dimension` and the
  device). One Vello scene per page per frame covers every tile baked onto that page,
  so baking costs one `render` and one submission per touched page. This works around
  the shared-upload hazard: the 0.3 source still submits between renders that share
  resources.
- **Format:** the atlas holds Vello's own output (premultiplied, sRGB-encoded UNORM).
  It is drawn with `ImageSource::external_texture(id, rect, premultiplied)` *without*
  the `Convert` pass, which exists for Bevy cameras' images.

### 5.4 Edits to a baked layer

- **Damage, as Chrome does:** a revision change in a cold chunk of a raster layer (a
  binding updates, an undo) invalidates the tiles under the change's old and new painted
  bounds. Those tiles draw live, clipped, until rebaked. Every other tile is kept.
- **Promotion:** a chunk that turns hot leaves its layer. The layer splits into
  *below* / *hot chunk live* / *above*. Until the new layers' tiles exist, the tiles
  under the hot chunk's starting and current bounds draw live, clipped. That is correct
  because they redraw everything in that square in order. All other tiles keep the old
  layer's pixels, which are still right outside that area. The new layers bake within
  the budget, then replace the old one.
- **Demotion:** a chunk that has been cold for `SETTLE` rejoins a neighbouring raster
  layer when the merged layer's bake would fit the budget within about a second.
  Otherwise it waits.

**Phase 2 exit**, on the §2 scenarios:
- Pan, fitted and zoomed in: `changed_frame` ≤ 16 ms once tiles are resident.
- Zoom gesture: ≤ 16 ms while stretched, with rebakes inside the budget.
- Idle: zero content encode.
- Drag one deep shape: ≤ 16 ms after promotion settles, measured with its settling time.
- No raster layer in the default demo document.
- Raster output within a declared tolerance of live output at the bucket scale
  (translucent edges included, architecture.md §7 "Colour and alpha").
- architecture.md §8's acceptance tests that apply: idle/hover, one leaf among 10k,
  overlap and opacity order, eviction, two views, every geometry changing per frame
  (the live floor, no claimed benefit).

## 6. Vector retention for live layers (phase 3)

**Built 2026-11-19, differently (§10, phase 3): hot nodes cut apart, still chunks baked to tiles.** The user wanted it built (2026-11-18), after reactive-engine phase 2c or beside it;
with it, bytes uploaded per render are measured (handoff-render.md §4).

After phase 2 the live layers are the hot chunks, which change anyway. A retained Vello
scene per live layer saves encode only when a *different* live layer changes while the
view stands still: two things animating at once, or a free-running readout beside a
drag. Build it when the inspector shows such frames costing more than budget:

- One `Scene` per live layer, re-encoded only on its own revision or a view change.
- The layers render in order into the view texture: `Clear` for the first, `SrcOver` after.
  Each render gets its own submission until upstream offers several jobs per submission
  (architecture.md §5 decision).
- Cap the layer count per view (≈8). Merge the least recently changed neighbours past it.

**Exit:** two independently changing live chunks cost the sum of their own encodes, not
the view's.

**Measurement asks (2026-11-17).** The gallery's Fourier page, playing: its phasors,
cursor and link move every frame, and the page is one chunk, so both static 801-point
curves and the bars are re-encoded with them, about 1.5 ms of encode a frame
(reactive-engine handoff, "Playback, the Fourier page"). So phase 3 is to be built,
after the reactive engine's 2b swap (it reads `Changes` for what moved), beside 2c.
It needs one more forced boundary in §4.1: nodes whose values change every frame
while the clock plays (what a clip animates and what reads it) apart from the rest
of their composition, so the static remainder is a chunk that keeps its encode.

## 7. Later, not in this spec

- **Built 2026-10-24** ([`instance-cache.md`](instance-cache.md) phase B), for a group split
  into chunks: they are recorded relative to its position and their tiles move with it.
  **A hot chunk moved rigidly as its own surface**, by placement alone (architecture.md §6,
  "Move a baked group"), so a large group's drag costs no encode.
- **Embedded 2D compositions' own tilings**: v1 treats an embed as one chunk drawn live
  inside its layer.
- **Planes** (2D on 3D) keep their own offscreen views, with no tiling.
- **The custom final pass** and the shared atlas for view textures themselves
  (view-textures.md §4).

## 8. Phases

| Phase | Builds | Exit |
|---|---|---|
| 0 | Per-panel rebuild filtering; `overlay_geometry` on subtree revisions; the §2 baseline in `render-benchmark.md` | Idle-fitted changed frame under 1 ms; hover at zoom ≈ 0 `overlay_geometry` |
| 1 | Chunk partition, per-chunk lists in composition space, layer plan, per-chunk extract | §4.3 |
| 2 | Raster layers: layerization heuristic, tiles, atlas, stretched zoom, damage, promotion | §5.4 |
| 3 | Vector retention for live layers, if the inspector shows the need | §6 |

The render inspector ([`render-inspector.md`](render-inspector.md)) lands with phase 1,
showing chunks, and grows tiles in phase 2. Each phase: the benchmark at 1k/10k and the
large SVG, the smoke, an "after" table in `render-benchmark.md`, roadmap stage H's row.

## 9. Open questions for the user

None blocking. The starting values (`CHUNK_MAX`, `LIVE_OK`, `SETTLE`, `BAKE_MS`,
`RASTER_BUDGET`) are set from the §2 measurements and will be retuned with the
inspector's numbers in front of us.

## 10. Done

**Phase 0 (2026-10-23).** The large-SVG scenario at `wasm-bench`:

| | Before | After |
|---|---|---|
| Idle, fitted: changed frame (each Stats tick) / frame / fps | 67.6 / 10.7 / 86 | 2.4 / 0.3 / 880 |
| Idle, zoomed in: changed frame / `overlay_geometry` | 141.6 / 55 | 2.2 / 0 |
| Pan, fitted: changed frame / `encode` | 254.3 / 170.7 | 214.7 / 166.3 (phases 1–2) |

Four fixes, two more than §4.3 named, because idle frames turned out to walk the content
every frame:

1. **Panels rebuild only for what they show** (`render.rs`): each changed node's
   home composition (`nest::home`, which counts tombstones) against the compositions a
   panel draws through its embeds (`nest::shown_compositions`). The redraw line's
   drawn count is now that of the panels that rebuilt, so the smoke reads `2 of 36`
   (was `2 of 44`).
2. **Group frames from the spatial scene** (`Scene::group_content`, O(1)) instead of a
   walk of the subtree. Leaves count by tight geometry, as snapping does, so a group of
   curves frames slightly tighter than its paths' control boxes did. The
   selection/hover cache's stamp is now per view (`GeometryRevision::of_view`: the
   revisions of the compositions the view shows), so a Stats tick no longer
   recomputes a selected group's resize eligibility (`resize_capabilities`, a
   descendant walk).
3. **Embeds from the type index, not a walk:** `collect_embed_views` ran `preorder`
   over every 2D panel's whole tree each frame (about 4 ms at 42k nodes);
   `composition::embeds_in` walked descendants for every view's liveness each frame.
   Both now filter `nodes_of_type(embed)` and sort by the new `Document::order_path`.
4. **The Live set counts only to its budget:** `decide_modes` collected a hovered
   group's whole subtree each frame to compare it with `LIVE_BUDGET`; the new
   `Document::descendants_within` stops at the budget.

**Phase 1 (2026-10-23).** Chunks, in `document_bridge/chunks.rs`. Same scenario:

| | Phase 0 | Phase 1 |
|---|---|---|
| Pan, fitted: changed frame / `display_list` / `extract` / `encode` | 214.7 / 24.7 / 19.7 / 166.3 | 176.9 / 0.2 / 0.0 / 172.8 |
| Drag one shape, fitted: `display_list` / `extract` | 30.1 / 21.9 | 0.6 / 0.0 |
| Pan, zoomed in: changed frame / `encode` | 58.8 / 41.0 | 39.2 / 37.2 |

- **The cut** packs consecutive siblings greedily up to `CHUNK_MAX` = 2,000 (a path's own
  cost is 2 plus its outline elements over 8), and splits a larger subtree into its
  children. It keeps whole a group with an `appearance` facet or a clip frame, a node
  that draws and has children, and anything holding an embed. An embed chunk is
  recorded per panel (`Chunks::per_panel`). A home is cut again on a structure change
  or a change to a split group. `CHUNK_MIN` was not needed: greedy packing already
  merges small siblings.
- **Recordings are shared:** `Recorded` (commands, per-command bounds, their union)
  lives in an `Arc` held by the chunk, by each panel's layer and by the backend's
  mirror. `Shape::Path` holds a `SharedPath` (`Arc<BezPath>`, equal by pointer first),
  and the encoder passes paths to Vello without copying them.
- **Layers:** a panel has one `VectorLayer` per chunk (`ChunkLayer`), ordered by
  `VectorLayer::sub` and placed by `VectorLayer::affine`, its pan and zoom. The panel's
  own list is empty and its clip to the panel rect is gone: the composite shows only
  the panel's part of its texture.
- **Culling** per chunk (layer bounds) and per command inside a partly visible chunk
  (`emit_layer`), which is why zoomed-in panning got cheaper.
- **Pixels:** the fitted view is identical. Zoomed in, 754 of 699,360 panel pixels
  differ, 741 by one level, at scattered antialiased edges, from no longer
  compositing through the panel's clip layer. Planes keep the old walk.

**Phase 2 (2026-10-23).** Raster tiles, in `vector/raster.rs` (render world). Same scenario
(`bench-large-svg.txt`, `wasm-bench`, webgl2, 1600×1000 @1); live is the same build with
`__iron.raster(false)`. Changed frames, ms:

| | Live | Raster |
|---|---|---|
| Pan, fitted: p50 / max | 177.3 / 183.2 | 1.2 / 2.8 |
| Drag one deep shape, fitted: p50 / p95 / max | 182.3 / 253.2 / 253.2 | 2.9 / 5.0 / 130.8 |
| Zoom-in gesture: p50 / p95 / max | 56.5 / 181.7 / 181.7 | 0.5 / 1.3 / 35.1 |
| Zoom-out gesture: p50 / p95 / max | 71.2 / 181.4 / 181.4 | 0.5 / 0.9 / 12.3 |
| Pan, zoomed in: p50 / p95 / max | 39.3 / 46.1 / 49.4 | 1.2 / 7.5 / 38.8 |
| Idle, fitted and zoomed in: content `encode` | 0.1 | 0.1 |

The Piston tab with the drawing moved into it (its gauges change every frame) went from
16 ms of encode a frame to 0.2 (`dev-opt`). The stress fixture at 10k: pan 3.2 → 0.8,
drag-one 3.1 → 1.1, zoomed pan 3.5 → 0.8; at 1k nothing rasters (1,295 commands is under
`LIVE_OK`) and every row matches live. The maxima are single bakes of a dense tile at
fitted zoom, where one tile holds a large share of the drawing; drawing that square
live would cost the same.

- **Main world:** a chunk layer carries `VectorLayer::cache`, a key from its home and
  first root (an inspector's tinted copy gets a different one); embed chunks have none.
  `PanelView::affine` places the document origin on a whole pixel, and `to_doc` is its
  exact inverse, so a tile drawn at the view's own scale maps texel for pixel.
- **Planner** (`Raster::draw_view`, called for every view's scene build): runs of
  cacheable layers under one uniform pan and zoom; within them, runs of bakeable chunks
  (no texture, filter or blend) are groups, shared by every view drawing the same chunks
  in the same order. A view rasters once its cold visible content passes `LIVE_OK` =
  2,000 commands, and stops under 1,000.
- **Tiles:** 254 px squares of bucket px plus a 1 px gutter, 64 to a 2048² page, within
  `RASTER_BUDGET` = 256 MB; the least recently drawn tile is evicted, never one drawn
  this frame. A tile bakes into a scene of its own slot's size, renders into a scratch
  texture and is copied into its slot, one submission each. Pages are bound as
  external textures without the `Convert` pass; quads are pixel-snapped rects with the
  image placed by a paint transform, so neighbours share edges exactly.
- **Scales:** at rest the view's own scale. While the scale changed in the last 150 ms,
  the nearest existing tiling within ½–2× is drawn stretched, else tiles bake at the √2
  step above.
- **Damage:** a changed chunk drops, in every group holding it, the tiles under the
  commands that differ (old and new bounds), or under both whole recordings when the
  lists do not line up.
- **Budget:** visible squares bake while the 6 ms `BAKE_MS` lasts, then draw stretched
  from another scale if one covers them, else bake anyway, since drawing them live
  would cost as much and leave nothing behind. Background bakes (the one-tile prefetch
  ring, a regrouping's new groups, a stretched square's sharp tile) run only when the
  tile's estimate fits what is left (its commands × the measured µs per command), or as the first bake of a frame where the view changed nothing else.
  `raster::pending` keeps frames coming until the work is done (`decide_redraw`).
- **Pixels** (`raster-pixels.txt` and `.py`, both backends): raster against live at fit,
  zoomed in, after a deep drag, after its undo and after a deep zoom within a 32 MB
  atlas (159 evictions). 0.06–0.08% of panel pixels differ, nearly all by one level;
  at most five by more than 8 (worst 40, an isolated pixel on a thin edge), from
  antialiasing computed at a different strip phase. The declared tolerance is 0.2% of
  pixels differing and 0.01% by more than 8.

Built differently from §5, with measurements behind each:

1. **Hot chunks stay in their group (§5.4's promotion, replaced).** Splitting a run
   into below / hot / above and baking both new layers over the whole view cost 45 ms a
   frame through a short drag: the bakes did not fit the budget, so the old layer drew
   its damaged squares live throughout. Instead, squares a hot chunk's bounds touch
   draw split: the cold runs on either side from tiles of their own, baked only for
   those squares, with the hot chunk live in between. Every other square keeps the
   group's tiles. The drag then costs its chunk's encode plus the bakes under it
   (2.9 ms p50). Hotness is a recording change in the last 500 ms; a gesture watching a
   chunk is not a separate signal, since its first move is such a change.
2. **No page-sized bake scenes.** One Vello render per page with a clip per slot cost
   about 35 ms a tile at `dev-opt`, as much as encoding the whole fitted view twice:
   every tile paid for strips across the full 2048² viewport. Per-tile scenes let
   Vello cull to the slot. That needs one submission per tile, which the shared-upload
   hazard required anyway.
3. **At rest, the exact scale, not the bucket.** A √2-rounded bucket at rest would leave
   every settled zoom drawn at a 0.71–1× bilinear downsample. Buckets are used only for
   what a gesture bakes, so it is reused within the gesture.
4. **`LIVE_OK` counts commands**, not milliseconds, and the inspector's tinted tiles
   share the observed view's budget instead of having their own 64 MB.
5. **Not built:** the prefetch bias toward the direction of motion, and keeping a
   tiling as a fallback until the new one covers the view (squares fall back per
   square instead). Embedded 2D compositions stay live inside their embed chunk (§7),
   so the Main tab draws an imported drawing live through its embed.

**After first use (2026-10-23), three fixes:**

- **A moved large group no longer cuts its composition again.** A group too large for
  one chunk is split into its children's chunks, and a change to it re-cut the whole
  home, in case it had gained an appearance or a clip. Dragging such a group (the
  Prussia shield, 4,344 nodes) therefore dropped every recording each frame and drew
  the whole view live: 228 ms a frame. Now a split group's change marks the chunks
  its subtree was cut into (a contiguous range, `Place::Split`), and cuts again only
  if the group must now be drawn whole (`Chunks::must_cut_again`): 9.9 ms p50.
  Dragging the 38,901-node group that holds nearly the whole drawing is still 236 ms,
  since every chunk changes: that is §7's rigid move of a baked group.
- **An old group stays only while a wanted one replaces it.** When a view stopped
  rastering (zoomed so far in that little is visible), the groups it drew last were
  kept and drawn from their tiles, stretched up to 36× and never rebaked, until an
  edit regrouped them. Now they are dropped and the view draws live (pixel-identical
  at 64×).
- **Another scale's tiles fill a square only within 2×** of the view's scale; past
  that the square bakes or draws live.

**Phase 3 (2026-11-19), built differently from §6.** §6's retained scene per live
layer saves encode but not upload. `vello_gpu` 0.3 keeps a `Scene` on the CPU only, and
every render uploads its strips, coverage alphas and paints again, unchanged layers
included. Upstream removed the Recording API that would have kept them (vello#1611:
unused, and in the way of other work; caching is left to users). So, the user's
choice: cut what changes every frame apart from what does not, and let a view that
redraws every frame bake its still chunks into raster tiles. Those stay resident in
Iron's atlas pages and draw as image quads.

- **Hot nodes** (`Chunks::heat`, `chunks.rs`). A node is hot once it has changed on
  4 frames in a row, each within 0.25 s of the last. It cools after 1 s still. A node
  that only places others counts when its placement moved. A hot node gets a chunk of
  its own, and consecutive hot siblings share one. A subtree that holds a hot node is
  split around it. That includes a clipped group that draws nothing itself, has no
  appearance and holds no embed: each of its pieces is drawn under the group's clip
  (`Draw::chunk`), and a change to the group marks its range instead of reframing
  it. A cut keeps the recordings of chunks whose roots did not change.
- **A home is cut again only for what changed shape.** `DocumentChanges.shaped` holds
  the created, removed and moved nodes and the parents whose children changed, and
  only their homes are cut (all of them on a reload). Before this, any structure
  change set the flag for every home, so a hidden page's repeat re-keying while time
  ran cut every composition each frame. On master that cost the Prussia import a
  70 ms encode every idle frame.
- **Planner** (`raster.rs`). A view also rasters when a hot chunk is coming
  and its cold content costs more than `ANIMATED_OK` = 256. Cost is commands, plus a
  path's elements over 8. It stops under `ANIMATED_OFF` = 128 while still hot, and
  under `LIVE_OFF` otherwise. A group is admitted when its cost times the views
  sharing it reaches `MIN_GROUP`.
- **Checks.** `a_node_changing_every_frame_is_cut_apart_from_still_ones`
  (`host_reference.rs`) heats a cursor inside a clipped group, then checks the split,
  the kept recordings and the cooling. The Fourier page was paused at t = 1.3 s and
  screenshotted while hot and rastering (15 split squares), then again once cold and
  live: 0.8% of panel pixels differ, none by more than 2 levels. `raster-pixels.txt`
  passes. About 27,000 pixels per Prussia pair differ, nearly all by 1–2 levels; the
  meters differ in 353 pixels, worst 1.
- **Two problems the pixel check had been hiding.**
  - `__iron.raster(false)` changed nothing until some frame happened to render. On
    master every idle frame recut and redrew, so it took effect. With quiet idle frames,
    every "live" screenshot was still drawn from tiles, and each pair matched to the
    byte. `raster::set_enabled` now asks for a render frame.
  - The deep zoom ran in a 32 MB atlas (128 slots). That view's tiles, plus the
    other-scale tiles it stretches from, no longer fit: baking one square evicted
    another's source, so a few squares stayed stretched (up to 0.09% of pixels off by
    more than 8 levels) and the view stayed pending. Groups are now admitted by
    cost, so runs of a few long paths become tiles where they used to draw live, and
    that plausibly grew the working set. The script now uses 64 MB (about 1,700
    evictions). Still open: a view whose working set is larger than the atlas keeps
    requesting frames and never settles. The default 256 MB budget has not hit it.

The Fourier page playing (`wasm-bench`, webgl2): encode 1.35 → 0.28 ms a frame,
frame 5.9 → 4.84 ms, 161 → 185 fps. Bytes handed to the GPU per render, measured with
a temporary counter in `vello_gpu`: p50 409 → 342 KB (alphas 192, paints 128,
strips 21). Most of what is left is padding: alphas and paints upload in whole 64 KB
rows (4,096 texels of 16 bytes), so even a small scene sends five rows. The tiles
themselves upload nothing after their bake.

The large-SVG bench (`bench-large-svg.txt`), master against this, changed frames in ms
(p50 / p95 / max):

| | Master | Phase 3 |
|---|---|---|
| Idle, fitted | 75.9 / 239 / 241 | no changed frames |
| Pan, fitted | 73.9 / 237 / 240 | 5.09 / 8.19 / 94.5 |
| Drag one deep shape, fitted | 18.0 / 239 / 245 | 12.1 / 95.7 / 103.9 |
| Zoom-in gesture | 11.1 / 89 / 287 | 4.8 / 14.9 / 94.6 |
| Pan, zoomed in | 36.0 / 198 / 200 | 4.76 / 10.7 / 90 |
| Zoom-out gesture | 15.0 / 84 / 355 | 4.9 / 21.8 / 103 |

Phase 2 measured 1.2 ms p50 for the fitted pan. These pans are 5 ms on a build with
everything since (the gallery, the reactive engine), and the reason was not
investigated.

**Council round 1 (2026-11-19):** Opus 5.5 6/10, Sol 6.2 5/10. Both found the same
four ways to show wrong pixels, all fixed:

- An instance's shared runs drew outside a split clip. Under one, an instance is now
  an ordinary chunk.
- Two cases left a split piece's recorded clip wrong:
  - a split group moved inside a clipped one, and the clip moved with it;
  - a split group's clip was turned off, and the old clip stayed.

  Each chunk now carries the clipped groups split above it (`Chunk::clips`). A change
  to a split group whose pieces sit under a clip records them again, and a recut
  carries a recording over only when that list is unchanged.
- A loose root moved into a composition stayed drawn in the viewer
  (`DocumentChanges.roots` now cuts the loose home again).
- A child moved out of a template stayed drawn in its references (`template_of`
  now counts the template itself).

Opus also found:

- A template that gained a nested reference left the compositions showing it with a
  stale `shows_template`. They are now cut again.
- One edit could start rastering a mid-sized view for half a second. The animated
  rule now needs a visible chunk that changed on 4 frames in a row.

Heat is cleared on a reload, and `loaded`/`unloaded` owners count as shaped. Left as
they are:

- Cooling happens only on a frame that renders. A hot node stays hot until the next
  change; the pixels stay correct.
- A top-level add or delete still records its whole home again, as before phase 3.
- `must_cut_again` walks the group's subtree for embeds.

**Council round 2:** Opus 8/10, Sol 6/10. Both found that turning a clip *on* for a
group already split around a hot node kept its old cut. Instances there stayed
runs, drawn unclipped, until the node cooled. A split group whose clip disagrees
with its pieces' `clips` is now cut again (`clip_as_cut`).

Sol also found that a re-cut dropped what the old cut alone could find: a deleted
template's references kept their recordings. The first pass's marks now carry over
the re-cut, matched by roots.

The animated streak counts rendered frames in a row, not changes within 0.25 s.

Still open, from before phase 3: retargeting a reference (`instance.def`) is a value
change, so `shows_template` keeps the old target until the home is cut again. A
later edit to the new target can then miss that home.

§6's exit is met: two live chunks that change on their own each re-record only
themselves. The view still encodes every live chunk each frame, with the still
content drawn from tiles.

**Phase 4 (2026-12-02): medium documents.** The vias chat (run-iron SKILL.md, "The vias
chat"): 1,469 commands, two figures of repeats driven by formulas, a via dragged at a
time. At `dev-opt`, WebGPU, 1680×1000@2, a drag ran at ~51 fps with p95 frames of
38–44 ms and a pan at ~40 fps. Five causes, each fixed:

1. **One chunk.** At `CHUNK_MAX` = 2,000 the whole drawing (1,970) was one chunk: the
   first changed frames drew everything live, and once the via was hot the cut that
   gave it a chunk of its own regrouped the view, a rebake of everything visible.
   `CHUNK_MAX` is now 256, and a hot node is cut apart only from a chunk over it (a
   big clipped group, drawn whole); within it the chunk stays and draws live where it
   changed (point 3). The host test for the cut now uses a group over 256, and a new
   one checks a small chunk is left whole.
2. **Thresholds counted commands.** A command cost 2–40 µs (a zero-width dashed
   circle the most; such strokes are now skipped in `materialize`), and ~6× that at
   `dev-opt`, so 1,469 commands were under `LIVE_OK` while encoding for 29 ms. Each
   view now measures its live encode, µs a command, and the thresholds are times:
   `LIVE_OK_MS` 2 (off below 1), `ANIMATED_OK_MS` 0.5 (off below 0.25). A slow build or
   machine rasters sooner.
3. **A hot chunk drew live over its whole bounds.** It now draws live, clipped, only
   in the squares its changes touched since it turned hot (`ChunkState::region`); the
   group's tiles hold it elsewhere, since a change drops the tiles under it.
4. **Animation was consecutive rendered frames.** A pointer moving every other frame
   reset the streak, so the view never counted as animated and encoded everything on
   every changed frame. Now 3 changes, each within 0.25 s of the last.
5. **Nothing was baked while idle.** A view under `LIVE_OK_MS` but over
   `ANIMATED_OK_MS` now bakes its groups' visible tiles in idle frames (`prebaked`,
   within `BAKE_MS`), and draws from them on a change's first frame.

| `dev-opt`, webgpu, 2× | drag a via: fps, frame p95 / max | pan |
|---|---|---|
| Before | 51, 38–44 / 55–69 ms | 40 fps, encode 33–37 ms |
| After | 60, 5–7 / 8–17 ms | 60 fps, frame p95 3.5–5.4 ms |

At `wasm-bench` the drag's frame p95 went from 12.2 to 3.7–4.0 ms. Tiles against
live drawing, mid-drag and after (`vias-chat.ts PIXELS=1`, `raster-pixels.py`):
worst 1 and 2 levels.

