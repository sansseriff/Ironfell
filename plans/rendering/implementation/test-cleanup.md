# Test cleanup and the parity gap it exposed

21 December 2026 · The delete list was approved and removed: 42 scripts and the 16
benchmarks/render runners that called them, 6,151 lines. Each behaviour
script in run-iron was run once against iron_engine (WebGPU, Chrome, 1×,
45 s limit), four at a time. 28 of the 46 `.txt` scripts contain no `assert`,
so they fail only when a command throws. A clean exit from one proves little.

## Deleted: measured the retired renderer

Render and tile benchmarks for Bevy and Vello, and the Trial D experiments. Their
written results and raw data stay under plans/rendering and benchmarks/render. To
rerun one, check out b79ae720. Left in place: `run-iron/vias-chat/` (a recorded chat
that only the deleted vias-chat.ts replayed), renderer-sanity.html and
core/iron_renderer_probe. The `patch.py` and `check.py` files in benchmarks/render
have no runner now.

## Ported · 22 December 2026

Run against iron_engine (WebGPU, Chrome, 1×). No command fails in actions, canvas-grid,
contexts, fiber, keys, layers, layout, math, menu, plot-view, pulses, query (with
model-server.ts), schematic, sequence, snapping, snapping-motion, tables, text,
text-styles, timeline and workspace. gestures.txt matches its expected output in the
select, pen, inspector, optics, shapes, clipboard, Components and Library parts, run
in pieces to fit the time limit.

They exposed functions the port had dropped, now restored and asserted in
[retained-select.mjs](../../../.claude/skills/run-iron/retained-select.mjs) and
[retained-hands.mjs](../../../.claude/skills/run-iron/retained-hands.mjs):

* Marquee and multiple selection, with every selection and view command.
* Snapping in artboards, and for resizing, pen points and path points.
* Resizing and turning several shapes, artboard frames, ellipse arcs. Paths keep their
  stroke width and text boxes rewrap.
* Path edges, bends, corners and pulled handles. The pen returns to the path it came from.
* The Library, component pins, links and tags, plugging ports, joints, controls and pivots.
* Table, control, port and schematic tools, clip trimming, reordering, strokes.
* `on` actions for hover, click and the wheel, and the auto-keyframe frame.
* A drag ends when someone else edits what it moves.

Not yet: anything edited in 3D. That is selecting in a 3D view, the gizmo, orbiting that is
saved, 2D content on a plane, and image planes. gestures (Assembly) and regression (the
torus and card) need them. Other people's cursors and selections come with rooms.

Not relevant any more: `picking.txt` and `spatial.txt` time the frozen engine's index
through operations that measured it. entities.txt needs the showcase URL and was not judged.
document-calls, narrative and protocol-lifecycle still fail, on expectations that predate this
engine (a `stress` operation, the old narrative chat API, one read per selected node).
protocol-lifecycle also crashed the engine on the main thread, because events were delivered
while it was still running. They now wait their turn, as a worker's do.

## Keep

* smoke and every `retained-*` check except retained-line.
* context, layout, promote, scope-menu, scopes, snapping, snapping-motion. No command
  failed. Add assertions where they have none.
* iron_document's 876 tests, and the other core crates. This code is in use.
* engine-bevy's 97 tests, until that engine is deleted. Don't run them routinely.
* core/render unit tests ran nowhere outside the Bevy feature build. They now run in
  `cargo test --target aarch64-apple-darwin -p iron_engine`.

## Operations iron_engine does not implement

Restored on 21 December: agent pictures, the narrative panel, Layers and inspector
authoring, tables, text styles, fonts, SVG export, focus and cross-panel links.
[retained-agent.mjs](../../../.claude/skills/run-iron/retained-agent.mjs) checks them at
1× and 2×: exact pixels at mapped composition points on a page no panel shows, crop
density, a 3D page, the other theme, an uncommitted preview, live narrative values, one
undo per edit, and lighting a node without redrawing the page. layers.txt passes.

Still answered "unknown document operation", or refused:

| Area | Operations |
|---|---|
| Rooms | room_open, room_exchange, follow_peer, clear_peers |
| Images | import_image_plane |
| Producers and diagnostics | producer, signals, meters, stress, engine_log, engine_log_clear, latency, render_inspector, render_inspector_options, spatial, timings |

3D questions (iron.scene3d, raycast, pick, project, unproject and visibility) are answered since
22 December. inspect-smoke, indexed-smoke and visibility-smoke pass.

Text is edited on the canvas (21 December), and a style applies to the selected characters.
`retained-text.mjs` checks it.
