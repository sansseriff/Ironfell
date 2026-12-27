# Bitter-lesson plan 2: show the agent what it draws, then test a known syntax

> **Superseded experiments and work order · 2026-12-15.** The [Iron product plan](mission.md) supersedes this queue. Keep the evidence below for reference. Earlier status labels and instructions are historical.

## Agent authoring checkpoint

### Original §12 audit (2026-12-12)

Working capability counts, not benchmark exits. The five phases have 37 items: 14 working, 19 partial, 4 not started. None of the five comparative exits is established.

| Phase | Working | Partial | Not started |
|---|---|---|---|
| Authoring | tx decision, bounded view, guarded edits, typed discovery, diagnostics | unfamiliar-environment benchmark | — |
| Inspection | evaluated scene, stable keys, spatial queries, measurements, previews | pixel identification, camera controls, capture framing, render diagnostics | — |
| Appearance | indexed geometry | transform hierarchy, materials/lights, imported textures, typography, mixed presentation | 3D instancing, programmable effects |
| Interaction | procedural animation, 2D gestures, reversible previews | custom tools, shared time, simulation scale | custom inspectors |
| Long projects | — | sustained editing, fresh handoffs, libraries, history, large documents, engineering workflows | alternative exploration |

**BL-22 E3 decision:** keep `tx.*` as the authoring surface; do not productize the Svelte VFS. The December 11 Opus report averaged 24.5 calls for tx versus 30.5 for both TSX and Svelte, missing the 25% reduction gate. Task 5 repetition 2 had zero calls across all arms, so this is a provisional default, not a claim of statistical superiority. Next evidence: complete the missing trial, run fresh-agent continuity and scale checks, and BL-23 blind HTML comparison. Ask before paid runs.

**3D images:** import PNG, JPEG or WebP into an authored 3D composition, then adjust the selected plane's crop in the inspector. Apply and Reset are undoable. The oriented, full-resolution first frame is stored as an inline PNG in `mesh.geometry`; crop changes UVs and dimensions, not pixels. Limits: 16 MiB input, 4096 per side, 8 million pixels, 4 MiB PNG. No new schema or external file is required. This repeats the PNG in crop transactions; moving source bytes into scoped assets with lazy loading remains open, as do arbitrary mesh textures and model import.

### Runtime checks

2026-12-12: `onThemeChange` calls back during registration, before the worker attaches its engine. PanelManager now lets `enginePrepared` send the initial theme and forwards subsequent changes only to prepared sessions. `model-reset-smoke.ts` caught the original console error and passed after the fix. The engine answered saves even with the old error; a separate freeze has not been reproduced.

2026-12-12: replacing a store advances the query sequence floor and resets the host's URL requests and code worker before the next batch. `model-reset-smoke.ts` verified state survives an edit, not a reload. Previews wait for live kernels, including placed instances, not library templates. `preview-smoke.ts` checked a rectangle driven by an instance output. A separate attempt to draw the kernel's own scene returned a blank picture despite a ready answer; that rendering case is still open. Native UI builds exclude browser engine imports and fail if they return.

`iron.examples('rotary')` demonstrates keyed 2D strokes. The original item key and start stay fixed; `current` and `delta` are in composition pixels. Moves carry new points only. Release sends the whole path and can commit `set` as one undo step. Escape or view closure sends `cancel` with the path and ignores writes; the handler must clear transient JS state. Replacing the document drops the stroke without calling into the replacement. `examples/rotary.ts` verified both dials, Escape, linked mesh orientation and undo on WebGL2. These are 2D controls, not direct manipulation of 3D surfaces. View closure and document replacement were not exercised live.

Native baseline (2026-12-12): the hidden Lorenz and scaling fixtures now run JavaScript plot kernels through Bun and deliver their answers through the host path. Both checks pass with unchanged assertions and no production scheduling change. The native library suite passed (31 tests, 7 ignored), as did the WebGL2 smoke (six assertions, no page errors).

2026-12-11, alongside (not a substitute for) BL-22 E3. `iron.search`, `describe`, `examples` and `capabilities` read the SDK contract. `await iron.view(id)` outlines a bounded scope with stable ids, component overrides, model status and external reads. `tx.editModel` replaces one unique source span; `tx.plan()` lowers intents without running models or showing pixels. Pass its version to `tx.commit(label, version)` to reject intervening writes.

`tx.camera` and `tx.embed` select an authored camera. `iron.scene3d`, `project`, `unproject`, `pick` and `raycast` inspect evaluated geometry, not visibility after rasterization. `ui.mesh3d` accepts `shape: 'indexed'` with flat XYZ positions, triangle indices, optional XYZ normals and RGBA vertex colors (0–1); `unlit` and `glass` are mutually exclusive. Schema 25 adds the geometry facet. Algorithms remain in model code.

WebGL2 live: `inspect-smoke.ts` picks a box, follows `iron.explain` to its model and editable parameter, resizes it and reads the new bounds immediately after commit, then checks an off-center indexed triangle. `indexed-smoke.ts` verifies vertex colors change in the rendered pixels. Lit meshes accept `roughness` and `metallic` in [0,1]. Moving or recoloring an indexed mesh retains its handle; inspection reads shared buffers without constructing a render mesh.

`tx.preview({ composition })` runs the proposed transaction in a disposable browser worker. `preview-smoke.ts` verifies pixels, unchanged save and undo state, pending refs, stale commit rejection and failure isolation. MCP returns pictures as attachments. `preview-3d-smoke.ts` verified direct 800×600 3D pictures and 2D pages with 3D embeds after enabling `COPY_SRC` on camera targets. Both graphics backends built; live pixel tests used WebGL2. Clock-driven previews use the same progress test as commits; actual clock advancement in the isolated worker is unverified.

The optical workbench passed pointer drag, release, undo and focus-button checks. Constant override records survive SDK edits and remain draggable. The 20-turn scripted continuity run used real pointer drags without fallback writes and finished with 19/19 active preservation checks. The Svelte projection exposes omissions and resolves placed output names. Creative, continuity and scale harnesses are opt-in; scripted runs are not evidence of agent performance. Default smoke: six assertions, no page errors. Still open: programmable tools, asset workflows, large-scene performance and paid comparisons.

**Status:** Drafted 2026-12-09, after round 2 and two rounds of syntax council. Phase A
(`BL-12`–`BL-21`) done 2026-12-10; `BL-22` E1 & E2 passed 2026-12-10 (see
[`bl-22-e1-e2.md`](bl-22-e1-e2.md)); E3 decision above. Crusade rules are in [`README.md`](README.md). Keys `BL-12`–`BL-23`.

**Branch and reading.** Work on `code-model-experiment`. Before starting, read:
- [`round-2/README.md`](round-2/README.md): the numbers;
- [`round-2/3-why.md`](round-2/3-why.md): why Iron lost, and the React decision
  re-examined;
- the blind critiques, [`round-2/judging/critique-opus.md`](round-2/judging/critique-opus.md)
  and [`critique-sol.md`](round-2/judging/critique-sol.md);
- [`plan-1.md`](plan-1.md) §1.5 and §5.

The council's answers are in `.agents/council/syntax/`, which is gitignored. §4 below
summarises them.

## 1. Why this plan

Round 2 (`BL-8`):
- **Iron met parity or better on cost and checks.**
- **It lost blind visual judging 21 of 22** to a standalone HTML page from the same model.
- **The transcripts show where the losses came from.** Iron's agent rarely made syntax
  errors. It spent its calls on two things:
  - **guessing how things would look,** which a browser tells an HTML author for free:
    text size, layout, what fits;
  - **probing what Iron's parts can do,** for example 14 calls in a scratch page to learn
    that `std:plot` can't fill between two curves.
- **Code mode can't define components,** so Task 5 copied code models by hand: 5.3× the
  tokens.

**Two lessons shape this plan:**
- **Iron must give the agent the feedback the browser gives:** measured text, layout that
  sizes to content, a report of what collides, and parts it can read and extend.
- **The syntax question is now open.** A council (Opus, Sol and Gemini Neon, two rounds)
  judged a Svelte-syntax dialect for Iron "viable with changes". It would be parsed with
  `svelte/compiler`'s `parse()` only, and lowered to Iron's transactional intents. But:
  - none of them could say it beats an improved `tx.*`;
  - all three said the syntax gives nothing unless the engine work in phase A lands
    first.

**So this plan:**
1. **Phase A:** fixes the measured losses, which is useful whatever the syntax, and
   gives a fair baseline.
2. **Phase B:** tests the Svelte idea cheaply.
3. **Phase C:** runs round 3 and decides.

## 2. Phase A: what to fix first, whatever the syntax

Built in order, one at a time. Each item deletes what it replaces, and carries its own
budget (the crusade's rule, `AGENTS.md`).

### BL-12: A fair benchmark

- **Equal canvas.** Both arms see the same visible area. Today HTML gets 1600×1000 and
  Iron is told to stay inside about 1500×780.
- **No toolbar in shots.** Iron's drawing toolbar is hidden in screenshots and captures.
- **Clean red-X marks.** The harness's focus click no longer becomes a point of the pen
  stroke.

**Done when:** a smoke run shows equal areas and clean marks. **Budget:** +80 lines.

**Done 2026-12-10, +27 net lines.**
- `PageHost.ironStudy()` (`code-bench/page-host.ts`) grows Iron's window until the viewer
  panel is 1600×1000 (within the panels' 1 px rounding), and hides the tools toolbar and
  the composition settings button; tools stay on their keys. Every Arm B shot is then the
  viewer alone, so `record()` and the MCP server's 3D view drop their own clipping. The
  benchmark and `replay.ts` both call it. The prompts say 1600×1000.
- The red-X tail: `ironX`'s focus click and the pen key landed in one frame, and the pen
  tool (`pen.rs`) read that frame's press and release as its first point. A 200 ms wait
  fixes the harness. A person can't click and type within one frame, so the app is
  unchanged.
- Checked with `replay.ts` on round 2's Task 1, turn 2, step `t1h2`: a 1600×999 shot, two
  clean X's, and `humanDelta` targets the two marked vias (round 2 got `tf_n2`).

### BL-13: Placed parts behave predictably

These are the code-mode SDK gaps that cost calls in four of round 2's five tasks:
- A placed part's input can be set after placing it: `tx.set(part, { level: 47 })`.
  Today `setParam` and `set('inputs.level')` both fail, and the agent hunts for the
  hidden entity.
- `std:readout` takes a size.
- Re-placing a part in the same parent updates it instead of duplicating it.
- A transaction may refer to a node created later in the same transaction.
- **Rerunning an old script can't undo a person's edits.** Today create-or-update by
  name lets a rerun silently revert a person's restyles. A write-once creation must
  refuse an existing name and say "read it and patch it". Surgical `set`, `delete` and
  `reparent` stay for edits.

**Done when:** each case has a test, and Task 5's turn 1 script runs without the workarounds
it needed in round 2. **Budget:** +250 lines.

**Done 2026-12-10, −30 net lines** (`library.rs`: three new tests, one rewritten).
- **Write-once creation.** `edit::existing_names` refuses a `create` or `place` that names
  a sibling of the same type (or part), with its id and "read it and patch it". It
  replaces `BL-5`'s `upsert`, which turned a rerun into updates, and deletes its alias
  binding through the planner.
- **That also fixes two of the other round-2 failures.** The duplicate plot and the
  "made later in this edit" stacks both came from `upsert`: a stack it bound to an
  existing node hid that stack's children from it. Neither needed forward references.
  The SDK's builder makes refs in call order, so a script can't name a later node anyway.
- **A placed part's inputs set by name.** `set(part, { level: 47, y: 30, w: 300 })` sends
  inputs to the entity and the box to the picture (`w`/`h` → `size.w`/`size.h`).
  `set(part, { 'inputs.level': … })` says how to spell it, and `setParam` on a placed
  slider sets its `level`.
- **`std:readout` takes a size.** 160 × 68 unless placed with `w` or `h`. A box sized to
  what it shows waits for `BL-17`.
- Checked in the live app with Task 5's turn-1 patterns: a sized headline readout, a
  placed slider set to 47 and then 12 by `set` and `setParam`, a placed plot's input and
  height set, and a rerun refused with the stack's id.

### BL-14: Anything drawn can be selected and deleted; keys are stable

- **Every drawn item can be selected.** Drawn items without a drag become selectable
  (they are click-through today).
- **Delete works on drawn items.** It writes `overrides[key] = { deleted: true }`. Iron
  skips that key when drawing, as one undo step that survives reruns, and `humanDelta`
  reports it. Today Delete silently does nothing.
- **Plot keys follow meaning.** Ticks are keyed by value, not visible index
  (`plot.js:160`), so an override can't move to another tick after a zoom. Series and
  marks keep durable ids.
- **Item ids can't collide.** `itemId` (`scene.ts`) must not give two keys the same id.
  Sol reproduced a collision. Use a reversible encoding, or refuse the collision.

**Budget:** +200 lines.

**Done 2026-12-10, +137 net lines.**
- **Where a deletion lives.** Not in an `overrides` record: a repeat now has `omit`, a
  list of item keys it doesn't make (`facet.rs`, settled with the repeat's other inputs
  in `settle_repeats`). `expand::translate` turns a Delete aimed at a copy, or any part of
  one, into a write of its key there: one undo step, for every repeat, whatever the
  caller (the select tool, an agent's `delete`). The copy stays gone when the code model
  answers again. This replaces "a copy's structure is the template's: refused", which
  made Delete do nothing.
- **What the agent sees.** `sceneItems` leaves deleted items out, and `humanDelta` reports
  them as `deletedItems: { model, key, restored }`. The prompt says how to bring them back
  (`repeat.omit` to `[]`).
- **Every drawn item is selectable.** `inert` defaults to false, and text items are no
  longer always inert.
- **A fixed drawn item shadows nothing** (`picking.rs`, `prefer_draggable`). When the
  topmost hit is a repeat copy no drag moves, anything else under it takes the press
  first: a draggable item, a slider, a button. Without this, round 2's Task 4 slider lost
  its press to a code-drawn Onsager tick lying over it, found by `replay.ts`. The cost:
  a label over a panel's background selects the panel, not the label.
- **Plot ticks are keyed by value** (`x5`, `y0p5`, `yn1`), so an override or a deletion
  stays with its tick after a zoom. `plot.preview.json` was regenerated.
- **Item ids can't collide.** `normaliseScene` refuses two keys that `itemId` maps to one
  id, naming both.
- **Checked:**
  - `code_model.rs` deletes a drawn item and a copy in one press, keeps them gone
    through a new answer, and undoes it.
  - `repeat.rs` now expects Delete to omit a copy.
  - In the live app, a non-draggable rect and a text item were clicked and deleted, and
    `humanDelta` named both. A draggable dot was dragged by pressing on the label drawn
    over it, and undo brought everything back.
  - Round 2's human steps, replayed on the saved turns, all pass: `t1h1`, `t1h2`,
    `t2h1`, `t3h1`, `t4h1`, `t5h1`.
  - `gestures.txt` was not run (⏱ 2.5 min).

### BL-15: Text that knows its size

(Was plan 1 §5 item 14.)
- **Measured text.** A text item gets a box measured by Parley, the engine that lays it
  out.
- **Kernels can measure before placing:** `ui.measure(text, font)`. It must give the same
  answer as the drawing.
- **A label-placement helper** keeps labels off each other and off the scene's shapes.

**Budget:** +350 lines.

**Done 2026-12-10, about +240 lines** (plus a generated 77 KB table).
- **The table.** `iron_text::metrics` measures Inter's advances (Latin, Greek and the
  symbols labels use) and the kerning of printable ASCII pairs, at four weights, with
  the same Parley layout the canvas draws with. The `text_metrics` bin writes them to
  `src-ui/model/text-metrics.json`.
- **Its tests** (`iron_text/tests/metrics.rs`): the kept file is current, and summed
  advances plus kerning stay within 2% of Parley for round 2's labels. Without
  kerning, "0.075" was 3.7% off.
- **`ui.measure(content, { size, weight })`** gives `{ w, h, ascent, lines }`
  (`text-measure.ts`). A code model runs in a worker with no font stack, so a table
  replaces a round trip to the engine.
- **A text item's anchor and bounds use it.** `align: 'center' | 'right'`, the
  baselines and `bb` used to guess 0.56 em a character. Checked in the live app: a
  centred "0.075", a right-aligned label and a bold title sit where measured.
- **`ui.labels(items, { avoid, within })`** places each label right, left, above or below
  its anchor, then in two rings further out. Each label keeps off earlier labels and
  the `avoid` boxes; one with no free place takes the place it overlaps least.
- Tests: `tests/scene-text.test.ts`. The prompt declares both helpers.
- **Not done:** fonts other than Inter are measured as Inter.

### BL-16: Iron reports layout problems

- After each commit, Iron reports problems in the transaction's result, from the laid-out
  bounds and spatial index it already has:
  - overlapping text;
  - text clipped by its container;
  - content past a panel's or the page's edge;
  - large empty regions.
- The agent learns about collisions without having to spot them in a screenshot.

HTML's agent has nothing like this, so it is a place Iron can lead.

**Budget:** +250 lines.

**Done 2026-12-10, +221 net lines** (budget +250).
- **`engine_api::layout_report`**, reached as `spatial_query` with `{ in: page, report: [w, h] }`
  (no new RPC). From the spatial index, `iron_text::measure` and `ClipFrame`, it lists:
  - `overlappingTexts` / `overlapCount`: texts whose laid-out glyph ink rects (measured by
    `iron_document::text::measure` + `outline.bounding_box()` with `offset`, mapped by
    `world_affine` and intersected with ancestor `group_clip`) overlap by a fifth of the
    smaller or more; fixed-box rotated titles (`|H| (dB)`) and right-aligned ticks no longer
    give false overlaps;
  - `clippedTexts` / `clippedCount`: texts whose ink extends more than 2 px past an
    enclosing `group_clip`, a placed part's (`use`) `size.w`/`size.h` box (when the text
    intersects that box, so `std:slider`'s external label/readout do not false-positive), or
    a fixed-size layout group's fixed axis;
  - `pastEdge`: visible (post-`group_clip`) items running past each side of the view;
  - `largestEmpty`: the largest empty rectangle on a 32 × 20 grid when ≥ 15% of the view.
- **Session pages hidden from agent reads** (`agent_api.rs`): `agent_tree`, `agent_find` and
  `node_dto` skip `is_session()` nodes, so `library` and `timeline` disappear from both
  `iron.index().compositions` and `layoutReport()` (unit test in `tests/agent_api.rs`).
- **`code-tools.ts` `layoutReport()`** runs it for each non-empty 2D page after every
  successful `tx.commit()` at `VIEW` = 1600 × 1000, returning `layout` only for pages with a
  finding. `code-prompt.ts` documents `clippedTexts`/`clippedCount`.
- **Checked:**
  - Live probe: two overlapping labels reported with exact box; a `std:button` and
    `std:readout` with overflowing text reported in `clippedTexts`; a `std:slider` with
    label and readout produced no false clips; an out-of-bounds rect reported in `pastEdge`.
  - Round 2's saved Task 5 turn 2 and Task 1 turn 5: only `main` reported, zero false
    overlaps from plot axis titles, zero false `pastEdge` from clipped plot grids, and real
    clipping caught (`"optimum 0.623 mm"` clipped 31 px by the plot area in Task 1,
    `"top copper..."` overflowing the left column by 11.7 px, and Task 5's slider readouts
    overflowing their fixed column by 64.1 px).
  - `iron_document` differential suite (645/645), JS tests (120/120), `smoke.txt` (6/6).
  - Paid bench smoke not run yet.

### BL-17: Kernels that size their content

- A kernel may return the size it needs, for example a tick gutter as wide as its widest
  label.
- Taffy lays out with that size, and runs again if it changed: at most eight times for one edit (`OG-13`; first two),
  with hysteresis.
- This replaces hand-picked margins such as `plot.xml`'s 54/16/30/40. Opus named this
  cycle as the hardest problem.

**Budget:** +300 lines, with `plot.xml`'s margin formulas deleted.

**Done 2026-12-10, +229 net lines** (budget +300; +145 production lines, plus tests and regenerated `plot.preview.json`).
- **Kernels return `size`:** `code_model_worker.ts` and `tests/run-kernels.ts` accept `size: [w, h]` or `{ w, h }` from `run(inputs, ui)` and pass it through as `query.value.size`; `code-prompt.ts` documents it.
- **Two-pass Taffy layout with hysteresis:** `layout.rs` reads `kernel_size` for a code model's `scene` repeat group or a `use` holding a kernel, and sizes `use` nodes with `size.w`/`size.h == 0` to `kernel_size` or Parley-measured `content_bounds` (skipping empty `auto_width` texts and undrawn repeat templates). `queries_step` immediately emits Pass-2 requests woken by a Pass-1 answer's layout change, and `motion.rs` collects Pass 2 in the same frame. `query.rs` applies 2 px hysteresis and caps kernel-driven layout size changes at 2 passes per authored/gesture epoch so feedback loops cannot oscillate. Auxiliary `rasters`/`lines` repeat groups in `code-tools.ts` are marked `layout_item.absolute` so they do not consume a stack/grid slot.
- **`std:plot` dynamic gutters (`plot.xml`, `plot.js`):** deleted `plot.xml`'s hardcoded 54/16/30/40/70/-50/44 margin formulas; `plot.xml` passes the outer box `w`/`h` and title flags to `plot.js`, which measures the widest y-tick, rightmost x-tick overhang and legend entries with `ui.measure` (`BL-15`), snaps gutters to 4 px with 2 px hysteresis (at most 2 passes), and returns `ml`, `mt`, `aw`, `ah`, `yw`, `xw`. `plot.preview.json` regenerated.
- **`std:readout` sizes to content:** `readout.xml` defaults `size.w="0" size.h="0"`, hugging its Parley-measured content in a layout while still accepting explicit `w`/`h`.
- **Checked:**
  - `code_model::a_kernel_sizes_itself_in_a_layout_and_ends_if_it_never_rests`, `plot::gutters_size_to_their_tick_labels`, updated `library::a_readout_takes_a_size`.
  - Live browser probe: a `260 × 180` kernel-sized card beside a `fill: 'w'` `std:plot` in a `960 px` row gave the plot `684 px` (`960 - 260 - 16`), wide y-tick gutters (`-100000`..`100000`) and right margin (`100000`) fit cleanly, and a headline `std:readout` hugged `186.2 × 66.5` with zero overlaps or clips.
  - `iron_document` differential suite (647/647), JS tests (120/120), `smoke.txt` (6/6), `plot-view.txt` (5/5).

### BL-18: Defaults that look right

(Was plan 1 §5 items 13 and 15.)
- **3D frames to fit.** A 3D view fits its model on first draw, on a plain background,
  without `BL-9`'s ruled floor, which the judges called "viewport defaults" in nearly
  every 3D pair.
- **Plots stay readable.** Every axis gets at least three ticks, log axes get formatted
  labels (1k, 10k), and there are no raw tick labels like `1e+6`.
- **No stray chrome.** The global clock widget and focus outlines no longer show in a
  study.

**Budget:** +150 lines, with the ruled floor deleted.

**Done 2026-12-10, +85 net lines** (budget +150).
- **3D frames to fit on a plain background (`scene3d.rs`, `materialize.rs`):** deleted the
  grey `Plane3d` ground and `BL-9`'s ruled grid from `setup_3d_scene`; added exact
  AABB-projection `fit_camera` (12% margin) used by both 3D embeds (`sync_embed_cameras`)
  and 3D panel cameras on first draw (`sync_panel_cameras`); `build_line_meshes` now
  publishes `CurrentVolume` so `line3` ray bundles are framed alongside meshes.
- **Readable plots (`plot.js`, `plot.preview.json`):** every linear and log axis produces at
  least 3 visible ticks (stepping linear tick size down or adding `[2, 5]` decades when
  needed), and formatted SI labels (`1k`, `10k`, `100k`, `1M`, `10µ`) replace raw
  scientific notation like `1e+6`.
- **No stray chrome (`clock.xml`, `button.xml`, `standard.rs`, `layout.rs`,
  `benchmark-code-model.ts`):** `std:clock` defaults to headless (`show: false`, `0 × 0`,
  `context.name="std:input"`, with `preview_store` setting `show: true` for the library
  card); `layout::content_bounds` skips unexpanded `when.is="false"` templates; `std:button`
  declares `context.name="std:input"` so clicking operates without selecting; benchmark
  capture clears selection (`Escape`) and parks the pointer before taking `turn-*.png`.
- **Checked:**
  - `plot::plots_get_at_least_three_ticks_and_formatted_log_labels` and updated
    `plot::log_scale_plots_positive_points_and_places_decade_ticks`.
  - Live browser probe: clean 3D embed without ground/grid framing meshes and `line3` rays,
    log Bode plot with `10..1M` SI labels and 3+ ticks, invisible headless clock, and
    button click incrementing counter with empty selection.
  - `iron_document` differential suite (648/648), JS tests (120/120), `smoke.txt` (6/6).

### BL-19: SVG and CSS property names

- `tx.*`, `ui.*` and library ports use the names models already know: `gap`, `padding`,
  `align-items`, `flex-grow`, `border-radius`, `font-size`, `fill`, `stroke`.
- Taffy and Parley already implement their behaviour, so these are per-element properties
  with no cascade.
- Iron's own names are deleted, not aliased (`AGENTS.md`: no compatibility shims).

Opus judged this the biggest bitter-lesson gain available now, whatever the syntax.

**Budget:** +200 lines.

**Done 2026-12-10, +172 net lines** (budget +200).
- **`tx.*` (`code-tools.ts`, `code-prompt.ts`):** `tx.stack`, `tx.grid`, `tx.place`,
  `tx.embed`, `tx.createNode` and `tx.set` use CSS/SVG property names (`width`, `height`,
  `flexDirection`, `gap`, `rowGap`, `padding` with 1/2/4-value shorthand, `alignItems`,
  `justifyContent`, `gridTemplateColumns`, `gridTemplateRows`, `flexGrow` axis-aware from
  parent layout, `alignSelf`, `position: 'absolute'`, `gridColumn`, `gridRow`, `fill`,
  `stroke`, `strokeWidth`, `strokeDasharray`, `borderRadius`, `fontSize`, `fontWeight`,
  `fontFamily`, `textAlign`, `opacity`), accepting kebab-case CSS spellings too (`'font-size'`,
  `'align-items'`, `'border-radius'`, `'flex-grow'`). Deleted Iron's old option names (`w`,
  `h`, `pad`, `dir`, `align`, `columns`, `fill: true`) and threw explicit errors naming the
  CSS replacement. Also fixed `createCodeModel`'s `scene` group missing `Transform2d` (`x: 0,
  y: 0`) so stacks/grids position it as a second/later sibling.
- **`ui.*` and `SceneItem` (`scene.ts`, `text-measure.ts`, `code_model_worker.ts`,
  `run-kernels.ts`, `plot.js`):** `rect`/`raster` use `width`/`height` and `borderRadius`/`rx`,
  `Paint` uses `strokeDasharray` (deleting `dash`), `text` uses `fontSize`, `fontWeight`,
  `fontFamily`, `textAnchor`/`textAlign` and `dominantBaseline` (deleting `size`, `weight`,
  `family`, `align`, `baseline`), `ui.measure` takes `{ fontSize, fontWeight }` and returns
  `{ width, height, ascent, lines }`, `ui.stack`/`ui.grid` use `flexDirection`/`width`/`height`,
  and kernel `size` objects use `{ width, height }`.
- **Library ports (`readout.xml`, `dimension.xml`, `standard.rs`):** `std:readout` replaces
  `size: 'body' | 'headline'` with CSS `fontSize: number` (default `14`, bold `>= 20`),
  `std:dimension` replaces `dir` with `orientation`, and all `standard.rs` examples use
  CSS/SVG names.
- **Checked:**
  - `tests/scene-text.test.ts` (CSS/SVG mapping, kebab-case normalization, and rejection of
    deleted Iron names), `iron_document` differential suite (648/648), JS tests (121/121),
    `smoke.txt` (6/6), and a live browser probe checking `tx.stack` (`padding: [12, 16]`,
    `flexDirection`, `alignItems`), `tx.createNode` (`borderRadius`, `strokeWidth`,
    `strokeDasharray`, `fontSize`), `std:readout` (`fontSize: 28`), kernel `size: { width,
    height }`, and `std:plot` (`flexGrow: 1`).

### BL-20: Components in code mode

(Was plan 1 §5 item 12.)
- **`tx.defineComponent`.** Typed ports, a kernel, and child parts declared once. Placed
  many times, with per-instance overrides of a child's port.
- **Component slots,** which Iron lacks today.

Task 5 is the test: a stage and a cascade defined once, a second cascade with one stage
overridden.

**Budget:** +500 lines.

**Done 2026-12-10, +492 net production lines** (+87 test lines, budget +500).
- **Component slots (`facet.rs`, `registry.rs`, `template.rs`, `views.rs`, `tree.rs`, `agent_api.rs`, `compose.rs`, `edit.rs`):** added `Slot` (`slot.name`, default `"default"`) facet; `Template` indexes slot groups in picture templates; `VirtualViews`/`Tree` project authored non-override children of a `use` into the matching derived slot group (inheriting its world transform, clipping and Taffy layout reactively), while `agent_tree` (`includeDerived: false`) and write-once/sibling-ordering checks still see them under the `use`. Same-transaction child creation and placement under a newly placed `use` are supported (`edit.rs`, `compose.rs`).
- **`tx.defineComponent` and per-instance overrides (`code-tools.ts`, `code-prompt.ts`, `edit.rs`, `markup.rs`, `expand.rs`, `expand_oracle.rs`, `layout.rs`, `engine_api.rs`):** `code_model` allowed in definition bodies (with body `code_model` sizing in `layout::kernel_size` and derived kernel settling in `engine_api::settled`); `tx.defineComponent(name, { width, height, inputs, outputs, kernel, slots, build })` creates reusable document definitions with typed ports, optional JS kernel, child parts, and slots; `tx.place` accepts definitions by `Ref` or name and takes `overrides: { childPart: { port: value } }` (and `tx.override(part, childPart, props)` patches or creates per-instance `<override>` nodes via `op: "override"`).
- **Checked:**
  - `library::component_slots_project_authored_children_into_template_layout` and `library::cascade_of_stages_defined_once_and_overridden_per_instance` (Task 5 pattern: `Stage` + `Cascade` defined once, placed twice, `s2.R` overridden on `Cascade B` only, plus undo).
  - Live browser probe: `Stage`, `Cascade`, `Cascade A` (`318.31 Hz`), `Cascade B` (`238.73 Hz` with `s2.R = 2000`), and slotted `Card` stacking two `std:readout`s — all 6 derived kernels settled in one `tx.commit()` with 0 overlaps and 0 clips.
  - `iron_document` differential suite (650/650), JS tests (121/121), `smoke.txt` (6/6).

### BL-21: Parts the agent can read and extend

- **`describe` returns source.** `iron.library.describe` returns a part's source, not
  just its interface.
- **`fork`.** `tx.fork(part, name)` copies a part into the document, where the agent
  edits it. The copy keeps ports, overrides, pan and zoom, and undo.
- **The plot gets open children, Recharts-style:** `Line`, `Area` (a range band), `Axis`,
  `Legend` and `Grid` as child components.
  - In version 1, the plot owns the data, and children name its columns. This avoids
    children feeding the plot's auto-range.
  - Needs `BL-20`'s slots.

The test: Task 5's fill-between band takes a few calls, not 14.

**Budget:** +400 lines, with the closed plot's band and heatmap-style workarounds
deleted.

**Done 2026-12-10, +360 net production lines** (budget +400; +43 test lines; deleted `std/band.xml` and `std:plot`'s closed `heatmap` workaround).
- **`describe` returns source (`library.rs`, `standard.rs`):** `iron.library.describe(name)` now appends the component's XML definition and any JS kernel source (both for `std:*` parts and document definitions) after its TypeScript interface and example.
- **`tx.fork(part, name)` (`edit.rs`, `code-tools.ts`, `code-prompt.ts`):** added `op: "fork"` (`fork-component` verb) that deep-copies a `std:*` definition, a document definition, or a placed `use`/`entity` into `<library>` under `name`, strips `Import`, rebinds the placed instance's `instance.def`, and remaps `<override>` targets while keeping ports, overrides, pan/zoom and single-step undo.
- **Recharts-style open plot children (`plot.xml`, `plot.js`, `plot_layer.js`, `plot_line.xml`, `plot_area.xml`, `plot_grid.xml`, `plot_axis.xml`, `plot_legend.xml`, `standard.rs`, `code-tools.ts`):** `std:plot` accepts `data` (a record of named columns), `xKey`, and `columns` (auto-populated by `tx.place` from open children's `dataKey`/`low`/`high`), publishes a live `frame` output port (`data`, `xs`, scales, live pan/zoom view bounds), and projects open children into a 1×1 CSS grid `layers` slot (`slot.name="default"`) filling the exact live plot area (`aw × ah`). Five child parts share `kernel:plot_layer`: `std:plot_area` (fill-between range band or baseline 0), `std:plot_line`, `std:plot_axis`, `std:plot_grid`, and `std:plot_legend`; `tx.place` auto-wires `frame: plot.out('frame')` and 1×1 grid placement. Deleted `std/band.xml` and `std:plot`'s closed `heatmap` workaround; `plot.preview.json` regenerated.
- **Checked:**
  - `library::describe_writes_typescript_from_the_port_specs`, `library::fork_copies_a_part_and_keeps_ports_overrides_and_undo`, `plot::open_plot_children_draw_area_band_lines_axis_grid_and_legend`.
  - Live browser probe: `describe('std:plot')` returns both `plot.xml` and `plot.js`; a 6-line Bode plot (`std:plot` + `std:plot_area` fill-between band + two `std:plot_line`s + `std:plot_axis` `-3 dB` + `std:plot_legend`) settled all 7 kernels with 0 errors, 0 overlaps and 0 clips (visually verified via screenshot); `tx.fork(plot, 'CustomPlot')` forked and rebound the live plot preserving its ports.
  - `iron_document` differential suite (651/651 + 103 unit), JS tests (121/121), full wasm build (`webgpu` + `webgl2`), `smoke.txt` (6/6).

## 3. Phase B: test the Svelte idea cheaply

### BL-22: Three syntax experiments

Run after phase A, so the baseline is the improved `tx.*`. All three are paid, so
**check in with the user before each**.

1. **Formula meaning** (E1). Evaluate every existing formula in the corpus both ways:
   Iron's Rust evaluator, and as a JavaScript expression. List where they differ:
   - series broadcasting (`*` on series);
   - units;
   - `&&`/`||` on non-booleans;
   - `==` on structures;
   - `[a, b]` / `[x, y, z]` as vectors (and `when.is`, `tween.shape`, simple `onclick` writes).

   Decide each difference: change Iron's meaning, respell, or refuse.

   This is Opus's biggest risk. If `pitch * 2` means different things in the two tiers,
   the "two-world trap" moves into expressions.

   **Cost:** about a day; no model calls.
   **Done 2026-12-10 — PASS (resolvable):** see [`bl-22-e1-e2.md`](bl-22-e1-e2.md). Across
   11,491 live bindings (1,061 unique shapes: 19 `std:*`, 11 `gallery:*`, 5 `round2:*`),
   82.8% already parse as JS and 80.5% match Rust bit-for-bit. 100% of syntax failures are
   just 3 constructs (`record(k: v)` 107 → `{ k: v }`, quantity suffixes 48 → `q(v, u)`,
   `with(...)` 27 → delete). Series broadcasting (15) lives 100% in legacy `gallery:*`
   XML (0 in `std:*` / `round2:*`); 0 non-bool `&&`/`||` and 0 structural `==` in corpus.
   Use `===`, `` `${x}` ``, `q(v, u)`, and add dynamic `[a, b, c]` in Rust (~25 LOC).
2. **Read, edit, write** (E2). Print real documents in the Svelte dialect, parse them
   back, and apply patches by id. Check the document is unchanged, including after a
   person's reparent, a restyle inside a component, a deleted drawn item, a formula, and
   a state machine (`std/plot.xml`'s `vis` machine + a `water-phases` component after a
   human's pinned edit and patch widen).
   - Patches only; a missing child never deletes; staleness is checked per leaf.
   - Records what can't be spelled (timeline clips, constraints, schematics, tables,
     narratives and contexts; state machines now have a static `machine(...)` spelling).

   **Cost:** about a day; no model calls.
   **Done 2026-12-10 — PASS:** see [`bl-22-e1-e2.md`](bl-22-e1-e2.md). Real Round 2 Task 1
   (216.7 KB JSON → 15.7 KB Svelte, 8.56 ms parse), Task 5 (556.3 KB → 15.7 KB, 3.19 ms),
   `std:plot`'s `vis` machine (7.98 KB, 1.58 ms), and `water-phases` (1.99 KB, 0.52 ms,
   passes both `parse()` and `compile()`) all round-tripped with 0 identity ops, 0 silent
   deletes on omitted siblings, working per-leaf staleness rejection, and full fidelity
   across reparent, component `<override>`, `repeat.omit`, formulas, drag overrides, and
   pinned-state machine drag/widen. Unspellable nodes (`clip`, `constraint`, `wire`,
   `table`, `narrative`, `context`) emit explicit `<Opaque />` markers. Caught 4 real
   printer rules (notably Svelte 5 parses `{}` inside `"..."`, so string attrs with braces
   like `to="{}"` must print as `to={"{}"}`).
3. **Authoring** (E3). Tasks 1 and 5, abbreviated, n = 2–3 per arm. Identical
   capabilities in every arm; only the syntax differs:
   - improved `tx.*`;
   - TSX;
   - the Svelte dialect, with `style:` directives and tiered expressions.

   Between turns, the harness moves a panel, restyles a series and deletes a drawn item.
   Measure calls, tokens, first-pass correctness, calls spent nudging layout, and edits
   preserved.

   **Cost:** about $25–60.

**What decides it:**
- **The Svelte dialect goes ahead only if all of these hold:**
  - E3 shows it clearly cheaper than improved `tx.*` (25% or more fewer calls) with no rise
    in errors;
  - E1's differences are resolvable;
  - E2's round trip holds for everything the agent needs to read.
- **A tie keeps `tx.*`.**

**Questions the experiments settle:**
- **Automatic versus named JavaScript.** Should Iron decide where each expression runs
  (Opus and Neon), or should JavaScript work be named explicitly (Sol)?
- **CSS and tokens.** Is `style:` with CSS names enough, or do models keep reaching for
  `<style>` blocks or Tailwind classes? No cascade and no `<style>` blocks in any case.
  Theme tokens are spelled as `var(--ink)`.

## 4. Phase C: round 3 and the decision

### BL-23: Round 3

- Re-run the five tasks on both arms, with the fair harness (`BL-12`) and blind judging.
- **Iron exits Plan 2 if:**
  - it reaches blind visual parity or better;
  - its cost stays at or below HTML's;
  - its checks stay at parity or better.
- **If `BL-22` chose the Svelte dialect,** round 3 runs on it, and Plan 3 stages the
  migration. The council's order: reads, then authoring, then respelling formulas (with a
  schema bump), then component definitions. Each stage deletes the XML it replaces.

Check in before running; it is paid and long.

### The council's design, if the dialect goes ahead

**What all three agreed:**
- **JSON stays the stored form.** The dialect is for authoring, component definitions and
  reading. It is not a lossless spelling of the whole document; today's XML isn't either
  (no test round-trips `view.rs` and `markup.rs`).
- **Svelte's parser only.** It works standalone: 300–520 KB minified, about 4 ms for a
  300-element document. Svelte's compiler output and runtime are never used. Library parts
  compile at build time.
- **The rune mapping:**
  - `$props` → ports;
  - `$state` → persistent, undoable leaves;
  - `$derived` → bound values;
  - `bind:` → Iron's reversible two-way binding;
  - keyed `{#each}` → repeats, with keys required;
  - `{#if}` → conditional parts;
  - event handlers → actions;
  - no `$effect`, stores or lifecycle.
- **Expressions run in one of two places.** The subset Iron's Rust formulas handle runs
  there, same-frame and reversible for drags. Everything else runs as JavaScript, grouped
  into one kernel per component instance. Reads show which is which.
- **Styling is per element:** `style:` directives with CSS names, laid out by Taffy. No
  cascade.
- **Writes are patches by id.** Deletes are explicit, and staleness is checked per leaf.
  Never reconcile.

**Cost estimate:** about +1,000 to +2,600 net lines beyond the legacy XML deletion. It
would need its own budget in Plan 3.

### Round 3 council (2026-12-10): state machines, patches, 3D and Rust/JS latency

Opus (7/10), Sol (8/10) and Neon (8/10) unanimously agreed (reports in `.agents/council/syntax/round-3-answer-*.md`):
- **Keep patch-based machines (`variation.rs` + `machine.rs`) unified under one ordinary reactive enum prop (`M2`).** Plain reactive expressions and `{#if}` remain the default for simple toggles and logic; machines stay opt-in for poses that humans pin/drag, share (`Only in`/`Also in`/`Split`), scrub on a timeline, or promote (`EN-22`).
- **Ship ONE authored/printed source form (Shape A), not both A and B.** Per-element `patch:phase={{ ... }}` (Shape B) is rejected as a second syntax: the GUI (`StateEditor.svelte` + `machine::record`) already provides per-part pose editing, while channel-based storage is required for shared choreography, formula offsets, and history-independent round-trip printing.
- **Spell Shape A as an imported static helper under `<script lang="ts">`, not a rune or directive:** `import { machine } from "iron"; const pose = machine(() => phase, { states, base, patches, transitions });`. Verified on Svelte 5.57.2: `$machine(...)` fails `compile()` (`global_reference_invalid`), `patch:phase` parses as a plain XML-namespaced attribute (`attribute_illegal_colon` on lowercase elements), and `style:`/`use:`/`transition:`/`class:` fail `compile()` on PascalCase components (`component_invalid_directive`); plain `BL-19` CSS/SVG props and `import { machine } from "iron"` pass both `parse()` and `compile()` with zero warnings.
- **No state mechanics run in JavaScript:** `machine(...)` is a static data literal lowered into Rust nodes and never executed as JS (anything outside the Rust subset is refused). `{#if}` compiles to `when.is` (`FacetKind::When`, 100% Rust when the predicate is Rust-subset); simple `onclick` assignments lower to Rust `Write` actions.
- **Engine gaps identified for a follow-up slice after `BL-22` (~300–450 net LOC):** unify `machine::mix` with `time::lerp` so `Vec3` blends instead of snapping at `k >= 0.5`; widen `machine::recordable` and `promote` for `Vec3`; widen `machine::readers` beyond bare `Expr::Ref`; override the enum port on a pinned main so `{#if}` previews; add `Transform3d` on `group`/`empty`/`use` + 3D component placement + dynamic `vec3` in formulas; add `tx.machine(...)` to code mode.
- **Human UI direction:** demote the node-and-arrow state graph in favour of per-variable pin chips, an "Influences" table, and on-demand timeline transition strips.
- **Impact on `BL-22`:** keep E3 narrow (no untested machine authoring in E3 yet); add zero-cost checks to E1 (`when.is`, `tween.shape`, `[x, y, z]`, `onclick`) and E2 (`plot.xml`'s `vis` machine + `water-phases` round-trip).

## 5. Carried over from plan 1 §5

| Plan 1 §5 item | Disposition |
|---|---|
| 1. Legacy XML deletion | The legacy agent mode (`manifest.ts`, `reply.rs`) can go any time. `view.rs`'s XML views and `edit.rs`'s XML parsing wait for `BL-23`'s decision, because the dialect may replace them. |
| 2. Protocol codegen, sandboxed `iron_run` | Deferred. |
| 3. First-class MCP server | Deferred. |
| 4. Native transport and kernel round trip | Deferred. Native kernels run one to two frames late (`motion.rs` has no bounded wait), so simple library parts stay in Rust either way. |
| 5. More std parts as shell plus kernel | Deferred to after `BL-21`, which sets the pattern. |
| 6. The rest of the kernel runtime | Deferred. |
| 7. TSX A/B | Superseded by `BL-22`. |
| 8. Event out ports | Deferred. |
| 9. Instanced meshes | Deferred. |
| 10. Colour rasters | Deferred. |
| 11. Deleting floor functions | Deferred to `BL-22` E1. If formulas are respelled as JavaScript, deleting and respelling are one change. |
| 12–15 | Folded into `BL-20`, `BL-18`, `BL-15` and `BL-18`. |

## 6. Order and budget

`BL-12` → `BL-13` → `BL-14` → `BL-15` → `BL-16` → `BL-17` → `BL-18` → `BL-19` → `BL-20` →
`BL-21`, then `BL-22` (check in first), then `BL-23` (check in first).

Phase A totals about +2,700 lines before deletions. Check in if an item exceeds its budget
or adds a parallel mechanism without deleting the old one.
