# Test cleanup and the parity gap it exposed

21 December 2026 · Proposed. Nothing here is deleted yet. Each behaviour
script in run-iron was run once against iron_engine (WebGPU, Chrome, 1×,
45 s limit), four at a time. 28 of the 46 `.txt` scripts contain no `assert`,
so they fail only when a command throws. A clean exit from one proves little.

## Delete: measures the retired renderer

Their results are already recorded in the linked benchmark notes. They call
`timings` or `raster`, need the Bevy coax probe, or compare engines we no
longer develop.

* **Render and tile benchmarks (~1,870 lines).** bench-instances, bench-large-svg,
  bench-group-raf, bench-interaction, instance-pixels, raster-pixels, perf-square,
  perf-square-demo, single-tab, idle, selection-cache and plot-perf (`.txt`),
  bench-render.sh, bench-render-table.py, raster-pixels.py, heavy-scene.ts,
  vias-chat.ts, compare-renderers.ts, build-renderer-probe.sh, read-zulip.ts.
  First replace bench-large-svg with a short iron_engine large-SVG check.
* **Trial D experiments (~3,800 lines).** frame-profile, lifecycle, reactive-render,
  replay-cpu, split, retained-line, mesh-scale, mesh-gpu, mesh-audit, mesh-post,
  stack, stack-bare, stack-page, delta, canvas-cpu, science, plot, coax-cpu,
  point-cost, point-stream, packed-producer, two-views (`.mjs`). Deleting these
  makes the `run.sh` and `check_*.py` files in benchmarks/render unusable, so remove
  those callers in the same change and leave the written results and raw data.
  Keep coax-counters.mjs. retained-cost, retained-passes and coax-viewer import it.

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

Called by the shell or SDK, implemented by engine-bevy, and answered "unknown
document operation" in the live editor. A control call to `frame_stats` succeeded.

| Area | Operations |
|---|---|
| Narrative | narrative_create, narrative_edit, narrative_markdown, narrative_probe, narrative_read, narrative_targets, narrative_values |
| Agent vision | picture, picture_poll |
| Text and tables | fonts, font_previews, text_style, table, table_edit |
| Rooms | room_open, room_exchange, follow_peer, clear_peers |
| Inspector and layers | author, focus, detach, reset_state, override, port_candidates, reparent, token, link |
| Export and images | export_svg, import_image_plane |
| SDK reads | computed, netlist, netlists, producer, signals, spatial, view_context, meters |
| Diagnostics | engine_log, engine_log_clear, latency, render_inspector, render_inspector_options, stress, timings |

