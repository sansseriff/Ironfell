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

## Port: the behaviour is wanted, iron_engine or the script is behind

actions, canvas-grid, contexts, document-calls, fiber, keys, layers, math, menu,
narrative, plot-view, protocol-lifecycle, pulses, query, schematic, sequence, spatial,
tables, text, text-styles, timeline, workspace. All failed. Some failures are
missing operations below, some are stale expectations. Triage as each feature returns.

entities, gestures, picking and regression hit the 45 s limit. No verdict.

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
| 3D SDK queries | spatial_query with scene3d (iron.scene3d, raycast, pick and visibility) |
| Images | import_image_plane |
| Producers and diagnostics | producer, signals, meters, stress, engine_log, engine_log_clear, latency, render_inspector, render_inspector_options, spatial, timings |

Text is edited on the canvas (21 December), and a style applies to the selected characters.
`retained-text.mjs` checks it.
