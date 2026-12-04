# Handoff: 2D render performance (roadmap stage H)

**Date:** 2026-10-13, work order revised 2026-10-14 · **Branch:** `document-spine` · **Read first:**
this file, then [`rendering/architecture.md`](rendering/architecture.md) (how rendering
works now, the decisions, and the correctness rules for caching), then
[`rendering/render-benchmark.md`](rendering/render-benchmark.md) §6–7 (the measurements).
Background on the rest of the system: [`guide2/index.html`](guide2/index.html). Product
work has its own handoff, [`handoff-product.md`](handoff-product.md).

This is for an agent starting fresh. It says what was measured, what is wrong, what to do
in what order (§4, the only place the order of rendering work is kept), and the traps
the measuring agent fell into. §7–9 are verification records of finished increments.

## 1. Rules of the repo (from AGENTS.md and the user)

- Every document mutation is an op in a transaction (`iron_document`); nothing else writes.
- Run the smoke script before committing; update `.claude/skills/run-iron/SKILL.md`'s
  expected output and the owning plan's status when behaviour changes.
- Don't push. Commits end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Ask the user whether substantial work should use a worktree; small-scale work
  may use the main checkout without asking. If chosen, worktrees go in
  `.agents/worktrees/<name>` (see `AGENTS.md`).
- Native store tests: `cargo test -p iron_document --target aarch64-apple-darwin`.
- `plans/specs/infinite-canvas-architecture-patterns.md` was written by another agent and is
  **untracked**; the user has not asked for it to be committed or implemented wholesale.

## 2. What exists now

- `?stress=N` / `await __iron.stress(N)`: a `stress` composition of N shapes in cells
  of 100 inside one `field` group, with a `spin` slider bound to the field's rotation and
  a 20×20 `sample` rect at panel (50,90)–(70,110) (`src/document_bridge/stress.rs`,
  FFI `document_stress` in `src/web_ffi.rs`, tab added in `src-ui/views/workspace.ts`
  when the URL has `stress`).
- Phase timers, `src/perf.rs`, read with `await __iron.timings(reset)` (FFI
  `document_timings`): `sync`, `gesture_reconcile`, `display_list`, `extract`, `encode`,
  `render`, `pick`, `overlay_geometry`, `bounds`, `advance` (`Store::advance`, in
  `document_bridge/motion.rs`), `frame`, `changed_frame`. Spans are placed in
  `document_bridge/mod.rs` (sync_document: `sync`, or `gesture_reconcile` for its post-tool pass when only previews drain), `render.rs`
  (render_document_layer), `vector/hybrid.rs` (extract_layers, prepare_scene,
  render_scene), `bevy_app/picking.rs` (pick_document_2d_system), `src/lib.rs`
  (`WorkerApp::frame`). A phase records only frames on which it did work (`discard()`).
- `.claude/skills/run-iron/bench-render.sh [counts…]` + `bench-render-table.py`, and
  driver commands `pmove`, `psweep`, `pwheel`, `measure-reset`, `measure` in `drive.ts`.
- Cargo profile `wasm-bench` (opt-level 3); `PROFILE=wasm-bench build.sh`.

Run it:

```sh
PROFILE=wasm-bench .claude/skills/run-iron/build.sh
.claude/skills/run-iron/serve.sh start
.claude/skills/run-iron/bench-render.sh 1000 10000 | python3 .claude/skills/run-iron/bench-render-table.py
.claude/skills/run-iron/build.sh          # back to dev-opt before the smoke script
```

One count takes ~2.5 min; four counts ~10–12 min, so run it in the background.

## 3. Findings (numbers in `plans/rendering/render-benchmark.md`)

| # | Problem | Evidence | Where |
|---|---|---|---|
| 1 | A selected group costs ~12 µs per descendant **every frame**, idle (119 ms at 10k shapes, 11 ms at 1k). A hovered group ~1.3 µs per descendant (13 ms at 10k). | `select-group`, `hover-group` rows | `draw_select_overlay` in `src/bevy_app/select.rs`: `Geo::frame` (box over descendants), `Geo::selection_frame`, `Geo::parts` (recurses every leaf for resize), `Geo::resizable` → `free` → `Store::handle` per leaf just to colour the grips |
| 2 | Hovering or cross-highlighting a group adds one outline command per descendant **to the content layer**, so the whole view re-encodes (+N commands). | `commands` rose 13,004 → 23,004 when a group was hovered or selected | `document_bridge/highlight.rs` (`lit`) feeding `render.rs`'s walk, which strokes highlighted nodes in the document layer |
| 3 | Picking walks every node every frame while the pointer is over a 2D view, even idle (1.6 ms at 10k, 3.3 ms at 20k). | `pick` in `idle` rows | `pick_document_2d_system`, `bevy_app/picking.rs` |
| 4 | Encode is 50–65% of a changed frame and is paid for every path, visible or not (10k: 13 ms at zoom 1 with ~1/6 visible, 26 ms zoomed out). Nothing culls before Vello. | `encode` column | `render_document_layer` walks all nodes; `prepare_scene`/`emit_layer` in `vector/hybrid.rs` (culls whole *layers* only) |
| 5 | Any change re-encodes the whole view: one moved rect costs as much as panning. | `drag-one` ≈ `pan` | `DisplayList::rebuild` per panel in `render.rs`; the comment at its top says so |
| 6 | ~10 ms of a 10k `spin` frame is outside every timed phase, probably Bevy transform propagation over one entity per shape (not timed directly). | `changed_frame` minus phases | one entity per 2D node (`materialize.rs`) |
| 7 | At device scale 2, document px appear to map to device px, not CSS px: panel coordinates in the script miss, shapes look half size. Unverified; check before trusting any 5K number. | 5K rows in `render-benchmark.md` §5 | `PanelView::affine`, panel rect plumbing (`set_panel_viewport`) |
| 8 | **A paused, unchanged frame costs ~1.2 ms on the worker, nearly all of it Bevy's default plugins** (2026-11-17, wasm-bench webgl2, demo, `9f4ac59`). Tick p50: the app 1.29 ms, `?bevy=nolog` 1.28, `?bevy=empty` (default plugins, no Iron systems) 1.17. Per schedule in the app: PostUpdate 0.61 ms (136 systems), PreUpdate 0.26 (69), First 0.08, the rest under 0.06 each; about 265 systems run a frame, ~4.5 µs each. Iron's own per-frame work, the store's polling included, is ~0.1 ms. This is the reactive-engine handoff's "fixed ~2 ms" (fix 2), which it routes here. | Iron's 2D views use little of what the defaults schedule: 3D lighting clusters (`bevy_light`'s `assign_objects_to_clusters` shows in the worker every frame), PBR, gizmos, visibility and camera systems. Trimming plugins, or running those schedules only when a 3D view is shown, is the candidate. Measure with `drive.ts`'s `trace` (the worker's task durations); a V8 CPU profile misses most wasm time | `bevy_app/mod.rs` (`default_plugins`); `?bevy=empty` is the floor to compare against |
| 9 | **One animated square holds 144 fps; a document with standing binding errors does not** (2026-12-03, §11). On a real 144 Hz display the minimal scene's worker frame is 1.7 ms p50, 3.4 ms p99, with no late frames; ~73% of it is Bevy's ~600 systems, ~0.5 ms is Iron's. In the demo document the same square plays at 120–140 fps (rAF p99 14–21 ms): `sync_document` re-logs every standing binding error on every pass, twice a frame; 66 of them (the Pulses meter's 2, and 64 from a hidden Lorenz plot stuck in error since startup) at ~45 µs each, 2.7–2.9 ms a pass. | `perf-square.txt`, `perf-square-demo.txt`; `timings().schedules`; `frame-trace.py` | `sync_document`'s `for (leaf, err) in &store.0.reactive().errors { warn!(…) }` (`document_bridge/mod.rs`); `gallery/pulses.xml`'s `std:energy` |

## 4. What to do, in order

**2026-11-19: render-cache phase 3 done, built differently** ([`specs/render-cache.md`](specs/render-cache.md)
§10, "Phase 3"). The upload was measured first: `vello_gpu` 0.3 uploads every render's
strips, alphas and paints, so a retained scene per live layer would save only the
encode. Instead, nodes that change every frame are cut into chunks of their own (clipped
groups included), and a view that redraws every frame bakes its still chunks into raster
tiles, which stay resident in the atlas. Fourier playing: encode 1.35 → 0.28 ms, upload
409 → 342 KB a render (the rest is `vello_gpu`'s 64 KB row padding). A home is now cut
again only for what changed shape (`DocumentChanges.shaped`). That also fixes a master
regression, a 70 ms encode on every idle frame of the Prussia import. The pixel
check turned out to be comparing tiles with tiles: `__iron.raster(false)` waited for a
frame that idle views no longer render. Fixed, and it passes. Open: a view whose
tiles do not fit the atlas thrashes and keeps requesting frames (seen at 32 MB in the
deep zoom, so the script now uses 64).

**The Prussia pan measured at 5 ms, not phase 2's 1.2 (checked 2026-11-19).** Drawing
it is cheap: encode 0.19 ms and render 0.18 ms p50 (`bench-large-svg.txt`,
`wasm-bench`). Two other costs made up the rest:

- **Fixed the same day: an 80 ms hitch about four times a second while idle.** Any
  structural change rebuilt the whole spatial index. Here the change was the hidden
  Lorenz page's "x vs time" plot, whose axis scrolls with the simulation, so its tick
  labels come and go. With the Prussia import that meant about 11,200 bounds each
  time. Now `GeometryChanges::shaped` names what changed shape, painter order is
  numbered per composition (a panel sorts its loose roots after it), and `Scene::update`
  rebuilds only the compositions touched. A deleted root or any template still
  rebuilds everything. Idle fitted: `bounds` 79.5 → 0.93 ms, 256 entries rewritten
  instead of 11,218, frames over 60 ms 13 → 0 in 3 s, raf p99 88 → 6.8 ms. The deep
  drag's worst frame went 96.6 → 18.7 ms. A hidden page's plot still expands its ticks
  because it is stateful (its trace) and §8.3 keeps what a repeat's count reads
  necessary; reactive engine phase 4 skips only pure pictures. Making it Dormant or
  parked is the deferred parking design (archive/handoff-reactive-structure.md, RE-4.4, now PT-11),
  which no phase schedules yet.
- **Open: a frame floor of about 3 ms with nothing to draw** (idle frame p50 2.9 ms).
  Of that, `pick` is 0.65 ms every frame and about 2 ms is unattributed. Item 8 above
  (Bevy's default plugins) is part of it.

`picking.txt` fails 5 assertions on master as well as with this change: it edits the
save's old `components` table, and its hover checks miss. It needs updating.

**Next on this
track:** §11's fix 1 (warn on a binding error once, not every sync; and the Pulses
page's unit errors), then item 8 (Bevy's default plugins, now measured per schedule
in §11), or the 90–100 ms single-frame bakes in the large-SVG table.

**2026-11-18: the user wants render-cache phase 3 built** (vector retention for live
layers, [`specs/render-cache.md`](specs/render-cache.md) §6), no longer only "if the
inspector asks". It is unblocked: the reactive engine's 2b swap gives it `Changes`.
Place it after reactive-engine phase 2c, or beside it if this track has a free hand.
Measure bytes uploaded to the GPU per render as part of it (strips, coverage masks,
encoded paints; `vello_gpu` uploads all three every render, unchanged layers
included), during a Prussia pan and Fourier playback. Retention saves the encode, not
the upload, and the user's concern is CPU-to-GPU transfer: the number says whether
per-layer textures (unchanged live layers kept resident) are worth their memory.

**2026-10-24: [`specs/instance-cache.md`](specs/instance-cache.md) built** (phases 0, A–D):
split groups move rigidly with their tiles (the Prussia near-whole drag 235.5 → 0.6 ms),
equal component instances share drawings and tiles, and SVG repeats import as
references. Next on this track: incremental instance expansion (§7, "Open"), then
render-cache phase 3 if the inspector asks.

**2026-10-23: items 3's open half and 4 are now specified** in
[`specs/render-cache.md`](specs/render-cache.md) (phases 0–3, with the large-SVG
baseline) and [`specs/render-inspector.md`](specs/render-inspector.md). That spec's
phase list is the work order for both; the list below is history for them. Phases 0–2
are done (raster tiles: a fitted Prussia pan 177 → 1.2 ms a changed frame, §10); phase 3,
vector retention for live layers, waits for the inspector to show the need.

**Revised 2026-10-14.** Items 1–4 of the previous list (overlay geometry cache,
change-driven picking, independent bounds/index, per-view culling) are done and
committed (`87a9a8e`); the DPR question (old item 7) is verified. The list below
replaces the remaining items. It follows from the measurements in
`render-benchmark.md` §7 and `renderer-sanity-checks.md` §7, and from the review
of the retained-renderer proposal (decisions now in `rendering/architecture.md` §5).

Where the remaining time goes at 10k (worker CPU p50, optimized SIMD):

| Scenario | Changed frame | Encode | Bounds | Rest (mostly untimed) |
|---|---|---|---|---|
| pan, zoom 1 | 5.3 | 2.5 | 0 | ~3 |
| drag one | 6.0 | 2.9 | 0 | ~3 |
| rotate field, zoom 1 | 17.9 | 2.1 | 4.4 | ~11 |
| rotate field, zoomed out | 32.7 | 13.7 | 4.3 | ~14 |
| pan, zoomed out | 19.9 | 13.1 | 0 | ~7 |

Plus the standalone control: all-leaf selection outlines take Vello alone from
14.1 to 36.5 ms. Three separate problems: editor feedback, group motion touching
every descendant, and zoomed-out encoding of many visible paths.

**Constraint while on `vello_hybrid` 0.2.** Its `Renderer::render` always clears
its target (no `TargetInit`). Several retained scenes therefore cannot be drawn
into one view texture, so chunk-level *vector* retention (one `Scene` per chunk,
re-recording only dirty chunks) is not available. On 0.2 a chunk saves encoding
only when it is **baked** into a texture. `vello_gpu` 0.3 adds `TargetInit::SrcOver`
and `ClearSettings::Rects`, but needs wgpu 30, i.e. a Bevy release on wgpu 30.

1. ~~**Retained overlay target and a dense-outline policy.**~~ **Done
   2026-10-14** (`render-benchmark.md` §9). Feedback draws into one `Overlay`
   view per 2D panel; the owner chose Figma's policy (a lit group shows its
   frame, a lit leaf its outline); `paint_pad` lost its outline allowance.
   `hover-sweep` at 10k: content `encode.n` = 0, changed frame 2.1 ms; 1k
   selected-group drag at 5K 11.8 → 8.7 ms, its remaining 2.5 ms
   `overlay_geometry` belongs to item 3.
2. ~~**Time the untimed remainder.**~~ **Done 2026-10-17** with vision 10 phase 2
   (`render-benchmark.md` §11): Bevy's propagation is timed as `propagate`, and
   removing document nodes from it took the 10k rotation's changed frame from 67
   to 27 ms on the container. Finding 6 is thereby decided: 2D nodes carry no
   transform; phase 3 drops their entities outside the working set.
3. **Per-subtree revisions and the local/placement split.** Replace the global
   `GeometryRevision` dependency of the selection cache and spatial prep with
   per-subtree revisions. Let a group's contents be indexed in group-local space
   with one placement transform, generalizing how embeds already work (one
   canonical index per composition, an affine per occurrence). Rotating the field
   should then update one placement, not 10,002 bounds. Do not add
   `understory_box_tree` or another transform hierarchy for this (roadmap §5).
   *2026-10-17:* **the spatial half is done** (`render-benchmark.md` §10): the
   store classifies placement, local and structure changes (`geom::Revisions`)
   and `iron_spatial::Scene` indexes each group in its own space, so rotating
   the 10k field rewrites one entry (was 10,002) and the bounds phase drops below
   the timer's 0.1 ms. This is phase 1 of `vision/10_engine-boundary.md` §7.1.
   **Still open:** the selection cache's `overlay_geometry` keys on the global
   `GeometryRevision`; key it on the selection's subtree revisions instead.
   *Vision 10 phases 2 and 3 followed the same day* (`render-benchmark.md` §11–12):
   Bevy propagates nothing for document nodes, and 2D nodes have entities only
   while in the Live working set.
4. **Chunks with selective subtree baking** (old item 6, unchanged in substance).
   Start with authored groups as the chunk unit. Bake a static, complex or
   small-on-screen group into an `Offscreen` view at a √2 scale bucket, draw it
   with `DrawCmd::Texture` in painter order, return to live drawing when its
   subtree revision changes. Gate on the A → B → C painter-order scene
   and the acceptance tests in `rendering/architecture.md` §8. Targets: zoomed-out rotate and pan encode.
   Baking does not remove propagation/bounds cost; item 3 does.
5. **Small experiment, any time:** panel and embed clips use `push_clip_layer`,
   which routes a whole panel through an intermediate layer texture. 0.2 also has
   `push_clip_path`. Measure before switching.

**The upgrade is done (2026-10-17):** Bevy 0.20 (wgpu 30), `vello_gpu` 0.3
(renamed from `vello_hybrid`; `draw_texture_rects` became external-texture image
paints, `RenderSize` is `u16`, `render` takes a `TargetInit`), `app-surface` 1.13,
and `bevy_vello` dropped with the `classic` feature (Classic is rebuilt later on the
shared view-texture path, probe crate first; `iron_renderer_probe` still pins
`vello_hybrid` 0.2 for the standalone control). Bevy 0.20 replaced naga_oil with
WESL, so the three shaders Iron writes (`composite_material.rs`,
`view_composite.rs`, `planes.rs`) are WESL now (`import bevy_render::view::View;`,
`bevy_pbr::render::forward_io::VertexOutput`, `constants::MATERIAL_BIND_GROUP`);
with the old `#import`s every view composited as nothing. Failed ECS commands
log a warning instead of panicking (`App::set_error_handler`). The smoke, spatial
and picking scripts pass; `render-benchmark.md` §13 has the 10k numbers on 0.3.
The constraint paragraph above no longer applies: chunk-level vector retention
with `TargetInit::SrcOver` is now possible, and item 3's revisions are what it
needs. Vision 10 phase 4 (the runtime signal layer, `produce` phase) landed the
same day; nothing in it touches rendering. Renderer alternatives (Vello Classic on WebGPU, a tessellated
mesh baseline, Rive as a reference) are experiments for the
`iron_renderer_probe` harness, not priorities; see `renderer-sanity-checks.md` §10.

Each step: change, re-run the benchmark at 1k and 10k, run the smoke script, update
`plans/rendering/render-benchmark.md` (add an "after" table), `plans/roadmap.md`'s H row, commit.

Phases 1–2 of the other plan (gesture ownership, typed UI protocol) are correctness work
independent of this list; don't mix them into the performance commits.

## 5. Traps (each one cost the measuring agent a run)

- **The numbers in `render-benchmark.md` were taken without wasm SIMD.** The shipped
  build (`build-wasm.sh`) compiles with `-Ctarget-feature=+simd128`; without it
  `vello_common`'s `fearless_simd` silently uses a scalar fallback. `build.sh` now adds
  the flag for `PROFILE=wasm-bench` (a full rebuild). **Done for 1k/10k (render-benchmark §6).** The 5k/20k scalar rows remain historical; the `encode` column is expected to shrink, the overlay, pick
  and display-list numbers (no Vello involved) should not.

- **Measure `changed_frame`, not fps.** Unthrottled, the app renders ~1000 fps while the
  driver moves the pointer ~25 times a second, so fps mostly counts idle frames.
- **The probe's `tick` excludes rendering**; use `frame` / `changed_frame` from `perf`.
- **`dev-opt` triples encode** (opt-level 1); benchmark only `wasm-bench`. Rebuild
  dev-opt (`build.sh`) before the smoke script.
- **Hover and selection contaminate later scenarios** (finding 1 makes them expensive
  every frame). Hover updates only on pointer *move*: content scrolling under a still
  pointer, or a pointer left over content after a drag, keeps a stale group hover. The
  script parks the pointer at panel (600, 50) and moves it before each scenario.
- **Escape walks up one level** (shape → cell → field → nothing), and with slow frames a
  burst of Escapes can lose one: pace them (`sleep 300`). A click on "empty" canvas can
  land on a selected group's box grip (at 1k the field box reaches panel y≈52) and not
  deselect. The script prints `STILL SELECTED` if deselection failed; treat any such run
  as contaminated.
- **Pan must keep content on screen**: Vello's cost follows coverage, so scrolling the
  content away makes encode look cheap. The script pans 5 px a step, 200 px total.
- **Timer resolution is 0.1 ms** in the worker (not cross-origin isolated).
- **Smoke variance:** the pendulum's under-converged solve sometimes logs
  `"link" … moved 1 node(s): #W` and one more undo op, and the save size moves by a byte
  or two. Documented in SKILL.md; not a regression.

## 6. Open questions for the user

- Settled 2026-10-14: a hovered, selected or cross-probed group outlines only its
  frame, following Figma; a leaf outlines its own shape (§4 item 1).
- Whether 2D shapes should stop being one Bevy entity each (finding 6). Large change;
  decide from §4 item 2's propagation timing, after item 3.
- Settled 2026-10-13/14: `understory_index` is adopted (git-pinned, inside
  `iron_spatial`); `box_tree` and `presentation` are not. The infinite-canvas plan
  is committed. Vello is not forked (`rendering/architecture.md` §5).


## 7. Verification for the selection/hover cache

- `PROFILE=wasm-bench build.sh` with SIMD, final 1k/10k matrix: nine scenarios
  per count, target/deselection assertions, no scenario failures.
- `selection-cache.txt`: idle reuse, descendant edit, undo, same-version reload,
  pan/zoom reuse, and slider/sample identity at DPR 1/2. Driver assertions now fail
  the process; Rust panics are failures even when caught by the frame wrapper.
- Native `iron_document` suite: 90 tests passed.
- **Passed:** final dev-opt build, complete standard smoke on stable artifacts,
  no page errors or panics; inspected bound mid-drag, rotated selection, and cache
  view-mapping screenshots. Both final DPR runs passed all 11 cache assertions.
  Never rebuild/rebind wasm during a running driver: reloading can
  mix cached glue with replacement wasm and invalidate the run.
- `bun run check` remains blocked by existing CSS diagnostics in
  `src-ui/lib/Github.svelte`, an implicit parameter type in `src-ui/lib/utils.ts`,
  and generated wasm glue diagnostics (5,005 errors across five files in this
  checkout). No Svelte application source was changed for this fix.

Next action is the change-driven picker, followed by independent bounds and
spatial queries. The cache is not a substitute for those systems.


## 8. Spatial implementation handoff

- `src/document_bridge/spatial.rs`: prepare after propagated transforms, before
  document rendering and selection-overlay drawing. `GeometryRevision` and
  `PropagatedGeometryRevision` survive render drains; the pick key includes both
  plus the spatial generation, so a newly reconciled pose is picked again after
  it settles. Base 2D hits are restored before the per-frame 3D pass.
- `src/iron_spatial`: three bounds kinds, private Understory handles, conservative
  old/new painted damage even for same-bounds style changes; canonical painter
  order. Call `commit()` before querying a batch. A dense packed rebuild remaps
  private handles by payload; tests cover subsequent sparse edits/deletion.
- `render.rs`: inverse-map device-expanded view/occurrence clips; query painted
  candidates; preserve exact clip commands and recursive painter ordering. A
  dirty view still rebuilds all its visible commands. Damage unions are diagnostic
  across canonical spaces, not yet partial raster invalidation.
- `__iron.spatial(false/true)`: reference/indexed walks, with current exact hit
  chains in its diagnostic reply. Allow frames to settle after toggling. Bounds
  update in both modes; this switch therefore does not remove maintenance cost.
- Initial repeated lookup/sorting plus per-leaf incremental tree updates regressed
  10k low-zoom rotation to 42.1 ms. Cached sort keys, one sort per canonical scope,
  and packed dense updates reduce it to 32.7 ms. Both raw runs are retained in
  `plans/rendering/benchmarks/`; tune the ≥256 / >50% batch policy from further workloads.
- Do not conflate faster picking with a constant-time large-group transform.
  Bevy globals and ~4.3 ms of bounds/index maintenance still scale with descendants.
  Raster baking saves encoding but does not automatically eliminate these costs.

Verification commands and the reusable comparison fixtures are in
`.claude/skills/run-iron/SKILL.md` under “Spatial and picking regression checks”.
`spatial.txt` covers repeated/nested hidden sources and 2D-on-3D plane hits;
`check-spatial-images.py` compares complete canvas/editor pixels, masking the
Stats panel. `picking.txt` checks stationary invalidation; `selection-cache.txt`
checks retained selection geometry and physical offsets at DPR 1/2.


Final validation: 95 native tests, both build profiles, full smoke, 10 picking
assertions, 37 spatial assertions + four pixel comparisons at both DPRs, and
11 selection-cache assertions at both DPRs all pass. Final served wasm is
`dev-opt`. Svelte checking retains errors in the same five pre-existing files
(5,009 now, with four extra generated-glue errors from the new FFI export);
no errors point at the changed document client. See benchmark §7 for caveats,
including root-enumeration cost not represented by the candidate counter.


## 9. Subsequent renderer sanity investigation

Read `renderer-sanity-checks.md` before explaining poor interactive performance
as a renderer/Bevy ceiling. The owner was viewing dev-opt; whole-selected-group
1k dragging measured ~19 FPS / 51 ms, versus ~60 FPS / 11–12 ms with optimized
SIMD. The owner confirmed the optimized reload felt smoother. `wasm-bench` is
now left served deliberately, overriding the previous final dev-opt state.

New display-paced tests assert the exact group/leaf target and wait out the
second-press double-click window. A continuous rAF pointer replay verifies that
near-60 callback cadence is not solely idle ticks between WebDriver events.
Canvas2D and ThorVG controls replay canonical frozen geometry but exclude the
editor/store/Bevy; they are not a full-editor renderer ranking. 36 app intervals,
24 renderer intervals and compressed hashed fixtures are retained in `plans/benchmarks`.

The standalone same-version Vello control is now complete; see
`renderer-sanity-checks.md` §7 and the 40 dynamic intervals. At 10k, all geometry
and independent transforms changing each frame reaches 60-Hz callback cadence
in Canvas2D, ThorVG GL and Vello Hybrid GL/WG, with no authored bitmap cache.
Vello GL spends ~13.8 ms p50 there, but ~36.5 ms with all-leaf selection outlines.
The latter slowdown exists without Bevy. Canvas2D is ~6.4 / 5.6 ms respectively.
These are synchronous submissions and callback cadence, not GPU-completion or
full-editor guarantees.

Priority: split selection local-bounds/eligibility invalidation from placement;
retained overlay targets and measured dense-outline policy. Then decide
chunks/bakes or a newer/Classic renderer experiment from remaining costs. The
probe is a separate diagnostic workspace crate; no Vello/Bevy version upgrade
or new application runtime dependency was made.

## 10. RE-4.3: Dormant by view rectangle

Moved here from the reactive-engine plan when it closed (2026-11-21;
[`archive/handoff-reactive-structure.md`](archive/handoff-reactive-structure.md) §4.9).
It is about view rectangles, so it belongs with the rendering track. Not started. As
the engine plan recorded it:

**Deferred 2026-11-19 (the builder's decision).** The § numbers are
[`specs/reactive-engine.md`](specs/reactive-engine.md)'s. Bounds must stay right (§8.5), so a picture outside the view still
needs every leaf its extent reads (`geom::effect_of` other than `None`: placement,
size, geometry, handles, stroke, text, trim). Counted over five lasers, fibers,
meters and readouts and a plot: of the pictures' bound leaves, 176 feed the extent
and 56 do not (fill 31, appearance 23, group clip 2; anchors, lets, repeats and
writes are kept for other reasons). What moves in a frame (a needle's rotation, a
fiber's light, a plot's paths) is extent, so step 3 would save little for the host
work it needs (each view's rectangle in composition space, margins, and noticing a
bound that moves into view). §8.5's way out is what makes it pay: an owner that
clips to a declared size has that size as its extent and nothing inside needed.
Step 3 is built when standard components clip; until then a shown composition is
observed whole, which satisfies §17's "something moving into the view appears".

## 11. What one animated square costs a frame (2026-12-03)

The question: even a very simple scene cannot reliably hold 144 fps on a low-resolution
display. Measured on one square (80 × 80, its x a linear 2 s clip, looped) in an empty
scope, against the same scope empty and at rest, then in the full demo document.
`bun run wasm:fast` (wasm-bench, SIMD), WebGPU, Chrome driven by Playwright.

**Tooling added.** `__iron.timings()` now has `schedules`: every main-world schedule
(`First`, `PreUpdate`, …, timed around `try_run_schedule` in `WorkerApp::frame`), the
render sub-app's `render: extract` and `render: update`, and the render schedule's
system sets (`render/Prepare`, `render/Render`, …, marker systems between Bevy's
chained `RenderSystems`), each with mean and p50/p95/p99/max; and `systems`, each
schedule's system count. Phases gained p99. `perf-square.txt` and
`perf-square-demo.txt` print one `m <label>` line per stretch; `frame-trace.py` reads
a driver trace per thread: busy ms/s, task and rAF distributions, rAF intervals over
1.5 × the median (lost frames), and when each worker tick ends after its rAF.
`HEADED=1 CHROME_POS=x,y CHROME_WINDOW=w,h` runs the driver in a real window on a real
display's vsync (headless is always 60 Hz).

### The minimal scene holds 144 fps

ARZOPA 1920 × 1080 monitor, 144 Hz, 1×, headed Chrome, default layout (Layers,
Inspector, Timeline open). Worker frame (`frame`, CPU), ms:

| scenario (1280 × 900 window) | p50 | p95 | p99 | max | late rAF intervals |
|---|---|---|---|---|---|
| empty scope, at rest | 0.63 | 0.99 | 1.25 | 1.6 | 0 |
| square, at rest | 0.54 | 0.91 | 1.15 | 1.5 | 0 |
| empty scope, clock playing (only the playhead moves) | 1.50 | 2.46 | 3.38 | 5.3 | 0 |
| **square playing** | **1.74** | **2.61** | **3.36** | 3.6 | **0 of 435** |
| square playing, selected (inspector live) | 1.83 | 2.87 | 3.59 | 5.1 | 0 |
| square playing, Main tab only | 1.50 | 2.71 | 3.13 | 3.6 | 0 |
| square playing, 1920 × 1080 window | 2.09 | 3.26 | 3.75 | 3.9 | 0 of 435 |

The worker's tick ends 1.9 ms after its rAF at p50 and 3.7 ms at p99, inside the 6.94 ms
frame; every frame was pushed and presented (436 `OffscreenCanvas::PushFrame` and
`CommitPresentedFrameToCA` in 3 s). Other threads per frame at 144 Hz: page main thread
~0.37 ms, GPU process ~0.63 ms, Viz ~0.17 ms.

Where the square's 1.74 ms goes (means at 144 Hz):

| | ms | systems |
|---|---|---|
| main world: `PostUpdate` | 0.41 | 137 |
| main world: `PreUpdate` (Iron's `sync_document` ×1 and `advance` inside) | 0.37 | 65 |
| main world: `First`, `Update`, `Last`, `SpawnScene`, `RunFixedMainLoop` | 0.14 | ~60 |
| render: extract (`ExtractSchedule`) | 0.21 | 111 |
| render: `Prepare` (Iron's encode 0.05 inside) | 0.25 | |
| render: `Render` (graph, Vello render 0.07, composite, present) | 0.23 | |
| render: the other sets | 0.21 | |
| | | render schedule 221 (+32 `Core3d`) |

Iron's own phases come to ~0.47 ms (p50: `advance` 0.16, `display_list` 0.10, `render`
0.07, `encode` 0.05, `bounds` 0.03, `gesture_reconcile` 2 × 0.02, `propagate` 0.02),
about 27%. The rest, ~1.3 ms, is Bevy running ~600 systems a rendered frame (266 in the
main world, 332 in the render world), at roughly 2 µs each here. The worker's tasks are
~0.35 ms a frame longer than `frame`: JS around the tick and Dawn's command messages.

**A frame's cost depends on the CPU's power state.** The same scene costs 2.64 ms p50
at 60 Hz headless and 0.55 ms unthrottled (`UNTHROTTLED=1`: 1,100 fps, with the GPU
process the limit at ~0.9 ms a frame). At 60 Hz the worker sleeps most of each frame
and runs slow; at 144 Hz it runs faster per frame. So compare scenarios at the same
rate, and judge 144 Hz on a 144 Hz display. `?bevy=empty` (default plugins, no Iron,
rendering every frame) costs 2.13 ms p50 at 60 Hz headless against Iron's 2.64 for the
playing square: Bevy's floor is most of the frame.

### A demo-sized document drops frames, because of logging

The same square in a new composition in the full demo (`new=demo`, gallery included),
with the other tabs closed and the clock looping 0–2 s:

| demo document, square playing | frame p50 / p95 / p99 | fps | rAF p95 / p99 | tick end after rAF p50 |
|---|---|---|---|---|
| as shipped, 1280 × 900 | 6.84 / 7.17 / 7.85 | 139.7 | 7.35 / 13.9 | 10.1 |
| as shipped, 1920 × 1080 | 7.03 / 7.36 / 8.04 | 135.0 | 13.6 / 20.8 | 10.3 |
| `&bevy=nolog`, 1280 × 900 | 1.66 / 2.67 / 3.34 | 144 | 7.84 / 8.33 | 1.85 (0 of 437 late) |

As shipped, `gesture_reconcile` (`sync_document`'s pass when only live values moved)
takes 2.7–2.9 ms, and it runs twice a frame (`PreUpdate` 2.9 ms, `PostUpdate` 3.0 ms).
A timer around `for (leaf, err) in &store.0.reactive().errors { warn!(…) }` alone
reads 2.88 ms a pass: the sync logs every standing binding error on every pass whenever
anything is live. There were **66** of them in this run:

- 2 on the Pulses page's energy meter (added 2026-12-02): `#GM.text.content: fmt: a
  plain number is not in mJ`, `#GG.accumulate.next: cannot combine a plain number + J`;
- 64 from the Lorenz page's "x vs time" plot (`#DH`, a `std:plot` whose `xs` is bound
  to `#Cz.accumulate.value`): `xs: expects series, got number 0` on its args, and
  "depends on #DH.args.xs, which failed" on every expanded part that reads them. The
  accumulator read as the number 0 before it held a series; the page is hidden, so
  the gate pauses it and the error never clears. A headless run (slower to start) did
  not hit it and had only the Pulses pair, so it is a race at startup.

Each `warn!` costs ~43–55 µs in the engine (formatting, tracing's filter, tracing-wasm,
wasm-bindgen's string crossings). The browser side is a small part: in a bare worker,
tracing-wasm's calls (`console.log` with four `%c` arguments, then `performance.mark`
and `performance.measure`) cost ~7 µs a warning with no debugger and ~17 µs under
Playwright, with no change past Chrome's 1,000-message console cap. So the cost is the
count: 66 errors × 2 passes a frame × ~45 µs. tracing-wasm's default
`report_logs_in_timings` also adds two performance-timeline entries per log line that
nothing ever clears (~38,000 a second at 144 Hz here); a headed run closed the page
when a trace started, twice. Logging off, the pass is 0.04 ms and the demo plays at 144
like the empty scope. Any document with a standing binding error pays this while
anything animates, in proportion to how many leaves the failure reaches.

### Work done every frame that need not be

- **Standing binding errors are re-logged on every sync** (above). The store keeps
  them as data (`reactive().errors`); the log should say when the set changes, as the
  catch-up overrun warning below it already does.
- **The playhead alone runs the whole render path.** With nothing animated, a playing
  clock still redraws the Timeline composition every frame: 1.5 ms against 0.63 at rest,
  all of Bevy's render world for one moving line. Small for the square, which renders
  anyway; it matters for a document that is playing and otherwise still.
- **The page renders a main frame every vsync.** `TimelinePanel.svelte` keeps a rAF
  loop running all the time (it reads only while the pointer is over the panel), and
  `frame_hold.ts` has its own, so Blink runs `BeginMainFrame`, lifecycle and commit
  every frame, ~0.2 ms of the page's 0.37 ms at 144 Hz, at rest too.
- **Bevy's schedules run whole every frame.** ~266 main-world systems run at rest
  (0.54–0.63 ms at 144 Hz); a rendered frame adds ~332 render-world systems. Lights,
  PBR, gizmos, picking and 3D views schedule work in a 2D-only document (finding 8).
- No whole-document read showed in this scene's frame: `advance` with the demo's
  hidden pages was 0.08–0.17 ms, and the whole-document UI reads wait for the
  values to settle (`query_subscriptions.ts`, worker-frame-hold.md §6f).

### Candidate fixes, by size

1. **Done 2026-12-03 (below).** **Treat binding errors as state, not events.** Report a change of the set
   (appeared, cleared) instead of the set on every sync, with a cascade folded into
   its root ("#DH.args.xs failed: … (64 readers)"); fix the two root causes (the
   energy meter's units, and the accumulator's value before its first step, or a
   paused page's errored leaves re-evaluated when shown); add a gallery test that
   every demo page, shown and hidden, settles with no binding errors; and turn off
   tracing-wasm's timeline marks. Saves ~5.4 ms a frame here; restores 144 fps in the
   demo. Small.
2. **Stop the always-on rAF loop in `TimelinePanel.svelte`** (start it on pointer
   enter, stop on leave). ~0.2 ms of the page's main thread a frame, at rest too. Small.
3. **Bevy's fixed cost (finding 8)**: run the 3D, lighting, gizmo and picking systems
   (and their extraction) only while a 3D view is shown, or build the 2D-only app from
   fewer plugins. Upper bound ~1.3 ms of the square's 1.74 ms at 144 Hz; a realistic
   cut is perhaps 0.5–1 ms. Medium to large; measure per plugin first with
   `timings().schedules` and `systems`.
4. **Draw the playhead without the render path**, e.g. as a DOM line over the
   timeline's canvas, so a clock playing over a still document renders nothing.
   ~0.9 ms a frame in that case only. Medium.
5. **The ~0.35 ms of JS around each worker tick**: not broken down yet; a V8 profile
   of the worker would say what of it is glue and what is Dawn's messages.

Not measured here: dragging (not playback), Safari and Firefox (frame modes are off
there), the built-in display at 120 Hz (it reported a 60 Hz maximum during these runs).

### Fix 1 done (2026-12-03): problems as state, an engine log, the root causes

- **Problems are state** (`reactivity.md` §4.3). `sync_document` no longer logs the
  error set. `Store::problems_revision()` (O(1): the binding errors' revision, bumped
  only when the set changes, `graph::Errors`, plus the other kinds' lengths) is
  compared each frame by `document_bridge::problems::report_problems`; when it moves,
  `Store::problem_causes()` groups the problems by cause, the engine logs each new
  cause once, and the shell gets a `problems` event (count, compositions). The shell
  shows them where they are: a mark on the composition's tab (opens Settings →
  Problems), a dot on the Settings gear, the inspector's causes for the selected node,
  the layers row (already there), and Settings → Problems (`problems` call, read on
  request; Show selects the node in its composition).
- **The engine log** (`src/engine_log.rs`). Warnings, errors and panics in a 500-line
  ring, back-to-back repeats folded into a count; Settings → Log. On the web Iron's own
  subscriber replaces Bevy's `LogPlugin`: Bevy's filter, the ring, and a plain console
  line only in development (`VARIANT_CONSOLE_LOG`, set by Vite's dev server,
  `?bevy=console` or `?bevy=debuglog`), with no tracing-wasm timeline entries.
  Natively `LogPlugin` stays, with the capture layer added.
- **The root causes.** An accumulator read the facet's default, a plain 0, until its
  first step, and a paused page's never comes: `Store::seed_accumulators` publishes
  each accumulator's `initial` once when the store learns of it, then pulls the
  failed leaves once so errors computed from the 0 clear. A library definition is a
  blueprint never run (`clocks::root_runtime`), so its own bindings' failures (the
  energy meter's `0 + J`) are not reported; its instances' are.
- **Guard:** `gallery::every_page_settles_with_no_binding_errors_shown_or_hidden`
  builds every page on a fresh desk, unshown then shown, and fails on any binding
  error (it caught both of these); `a_propagated_failure_is_one_cause_with_its_readers`
  checks the grouping and the revision.
- **Measured:** the demo with its 66 errors re-logged had `gesture_reconcile` 2.7 ms
  ×2 a frame; now it has no problems, 0 log lines while playing, and
  `gesture_reconcile` p50 0.04 ms. `single-tab.txt` (`wasm-bench`): playing `advance`
  p50 0.13 ms, frame p50 1.6 ms. A broken plot placed by the edit API shows one cause
  ("xs: expects series, got number 3", 16 readers) in Problems and the inspector, the
  tab mark, and one Log line.
- Also fixed: the differential facade lacked `reset_state`, so `--features
  differential` had not compiled since `EN-21`.
