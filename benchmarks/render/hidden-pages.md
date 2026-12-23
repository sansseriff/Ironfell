# Hidden pages in iron_engine

23 December 2026, Apple M5, headed Chrome 159.0.8154.113, iron_engine WebGPU,
1680 × 1000 CSS pixels at 2×, fast wasm build. Run one timing script at a
time with a quiet machine. The original build was `ccc39148` (schema 30).

## What is measured

Run `bun .claude/skills/run-iron/scaling.mjs` against the Vite server
(`BASE` defaults to `http://localhost:5385/Ironfell/`). Set `OUT` to a JSON
file for CPU per window, per draw, stacks, worker calls and frame deltas.
The script visits all seven demo tabs, then operates on the same new square
as the empty control. Inspector and Timeline stay visible. Layers, Tour,
Entities, Model and Library take turns in the left dock. Synthetic documents
add 64, 1,024 and 4,096 lights and the same number of bound rectangles on
hidden pages. One mark reads a sleeping formula. One extra mark per 16
rectangles sits below the viewport.

Each panel gets a discarded drag and undo, idle, 36 drag moves, release,
undo, 36 middle-button pan moves and a round trip to another blank page.
The check reads the square's position after release and undo outside the
timing windows, checks the camera during pan and requires both pages to draw.
Commit and undo include 350 ms for deferred reads and a settling check.
Use the draw count and the shape of the stacks to interpret outliers.
Worker CPU is sampled busy time at a requested 200 µs interval, excluding
idle, program and root samples. Main CPU is the delta in CDP ThreadTime.
Noise limits compare both threads with the empty control and larger synthetic
sizes with the smallest. One run is a regression screen, not an estimate of a
small speedup. A missing subscription, an unrelated expression read, model
request, idle tick or missed gesture fails independently of timing.

## Scope

- Only a visible expression has a subscription. Equal expressions share a
  read. Reconciliation tracks the narrative's own blocks and mention labels.
  The expression records its actual leaf reads, including absent leaves.
  On change the store checks sleeping inputs through layout, repeat and
  constraint watchers. A stale input pulls its own graph path. The engine
  invalidates the expression only if a recorded value differs. This does
  not start a hidden clock. A shared variable or a shown page reading a
  hidden page still keeps that page awake.
- Layers seeks failures displayed on the open rows. Binding errors are
  indexed by their authored row. Other problem lists sort by row. Light
  limits use the page's scoped light index. Inspector reports the selected
  cause and its reason. Only the full Problems list counts other failing
  readers. No schema or stored document changes.
- `cargo test -p iron_engine --lib --features work` checks the same work at
  0, 8 and 128 unrelated pages and on a healthy repeat with 1 and 2,048
  copies. The old global read in the control visits every hidden light.
  `visible-marks.mjs` checks duplicate marks, changes and cancellation,
  undo, scroll, hiding the tab and reading a sleeping formula on return.

## Matched CPU runs for the panel changes

The supplied `hidden-pages.mjs` sampled both threads during two seconds of
dragging and eight short drags with release. CPU below is busy ms/s.
The worker profile originally attributed 648 ms/s of the Tour drag to
`narrative_values`, including 642 in `pull_owners`. The frame graph counter
missed this work because document calls happen outside the tick.

| Window | Worker before | Worker after | Main before | Main after | Draws/s before → after |
|---|---:|---:|---:|---:|---:|
| Empty drag | 53 | 48 | 80 | 67 | 60 → 60 |
| Demo Tour drag | 715 | 46 | 127 | 67 | 59 → 60 |
| Demo Tour short drags | 392 | 26 | 50 | 28 | 27 → 27 |
| Ising running before hiding, Layers open, drag | 43 | 47 | 50 | 70 | 50 → 60 |

All idle windows had zero ticks, draws and asks. Dragging made no model
requests. The Ising control had a different draw rate before the change.

The fixed-input check uses **ms per window**. In the demo Tour drag,
36 calls to read the original narrative cost 384 ms. The new run had
zero calls. For 1,024 hidden lamps the original Layers drag spent 31 ms in
`problem_notes` and 25 ms in Inspector's `problem_causes`.

| Demo Tour | Worker before | Worker after | Main before | Main after |
|---|---:|---:|---:|---:|
| Idle | 1.2 | 1.2 | 5.7 | 6.5 |
| Drag | 425.7 | 31.9 | 63.6 | 84.2 |
| Release | 24.0 | 1.8 | 4.2 | 4.5 |
| Undo | 29.1 | 2.2 | 5.6 | 4.5 |
| Pan | 18.4 | 16.3 | 13.8 | 13.4 |
| Switch | 8.3 | 6.7 | 14.6 | 11.6 |

Main CPU rose on that fixed-count Tour drag, within the empty-control
limit. The two-second run used less main CPU. These runs support the worker
improvement, with no consistent conclusion about main CPU.

| Hidden size | Layers worker drag before → after | Tour worker drag before → after |
|---|---:|---:|
| 0 | 33.3 → 33.9 | 37.4 → 29.8 |
| 64 | 38.0 → 35.1 | 46.1 → 31.9 |
| 1,024 | 92.2 → 35.5 | 607.0 → 28.6 |
| 4,096 | 236.0 → 37.8 | 695.1 → 28.5 |

The old Tour managed only 22 and 2 draws for 36 input moves at the last
two sizes. At 4,096 the subsequent release and undo took 974 and 976 ms
of worker time. The new Tour drew all 36 at each size and used 1.8 and
1.5 ms for release and undo at 4,096. The old build needed an explicit
wait for the probe camera at 4,096, so that row uses a separate run with
sizes reversed. A reversed-order rerun of the patched build measured
30.5 and 29.7 ms for the same two drags at 4,096. All 96 windows passed on
the patched build, including 36 moves in every drag and pan.

The original build failed the worker, duplicate read and input checks. It
did not reliably exceed the main-thread budget. To test that guard in
isolation, a temporary listener spent 4 ms on each demo pointer move.
The guard failed for drag (197.7 ms, limit 120.3) and pan (153.8 ms,
limit 32.2). The listener is absent from the shipping code and the probe.

## Follow-up audit of iron_engine

The relevant unit is a page or an outermost model entity. Shared data and
shown readers keep their dependencies awake. A one-shot request can read a
sleeping unit without starting its clock. The costs below describe what is
visited. The CPU windows measure the combined application, so they cannot
assign fractions of a millisecond to individual subscribers.

| Caller | When and how much it reads |
|---|---|
| Document client and detached agent | `stateChanged` carries the change set, reset and list flags. Invalidation visits active subscriptions, comparing touched IDs or expressions. The detached engine wakes outstanding waits. `documentChanged` checks the version for saving. No UI reader depends on `resolvedVersion` any more. |
| Attachment task | The only direct UI reader of `sessionVersion`. While editing, selection, version and session changes refresh the open owner and picked controls. |
| Tour and view blocks | One subscription per distinct visible expression. A change checks recorded reads and their sleeping inputs. Blocks and labels refresh on edits to the narrative or its mentions. The picker follows list changes. Follow mode seeks the top quarter of the visible panel by binary search on scroll and resize. Mounting the editor still builds the narrative. |
| Layers | Shown page, open rows, their sparse diagnostics and page lights. Hidden tabs release their subscriptions. |
| Inspector | Selected nodes, ports, related entity or definition, counterpart figures and key state for relevant clips. Context reads seek bindings in the figure subtree. Connections and candidate menus run when requested. Full reader counts remain in Problems. |
| Entities | A visible inventory reads model entities and their figures. Page counts group by page in one pass. Entity, definition, figure, page name and clock changes invalidate it, including tombstone deletion, moves and undo. An unrelated square drag or commit does not. |
| Model | Conversation state. No document-wide refresh on canvas changes. Explicit tool reads are described below. |
| Library | Tests visible panel specs, then looks up its named session root. Initial build and retheming cost the Library content. A hidden Library does no frame work. |
| Timeline | While visible, the plan follows focused pages, embeds, clips and pictured entities on version, layout and session changes. The row overlay checks its rows on animation frames while hovered and at 250 ms otherwise. Transport and selected machine reads follow their clocks and selection. Preview and undo sync only changed clocks. Advance visits active owners and seeks their session references. A work counter checks 128 unrelated playheads. |
| Dock and settings | Resolve a view by ID or indexed root name. Page metadata builds the picker and lookup maps on page or embed changes. Settings mount only on visible canvases. List replies do not turn every serialized ID into a node subscription. The workspace strip resolves its own workspace context on commit. |
| Document and Problems | Explicit global reports. Whole markup refreshes on commit and after 250 ms of quiet during live changes while open. A scoped view restricts problem notes to its subtree. The full Problems list includes all causes when requested. |
| Saving and assets | Version checks coalesce writes. The local log seeks directly to the first new transaction and serializes the suffix. A missing log prefix, closing a scope and compaction at 2,000 transactions or 2 MiB still snapshot the document. Image demand indexes meshes and rasters on shown pages and embeds. Full asset inventory is for transfer, reset and reconnect. |
| Presence | With a room open, the roster costs the peers present. Cursor and viewport search shown views. Selection is capped by the presence protocol. Only changed presence is sent, subject to the report interval. |
| Models | New or changed queries and running debounces are visited. An unanswered request sleeps between input changes and the answer. Newly demanded owners wake their own queries. Code batches follow actual query input links. Library blueprints never dispatch. |
| Agent reads and pictures | Index and source listing read existing status. Output reads wait for the requested model and its upstream inputs. Capture and SVG export wait for the target page, embeds, pictured entities and cross-page reads. Automatic commit reports use affected 2D pages and build spatial scenes with just their embeds and referenced templates. Scoped scene queries and human changes read the relevant groups or pages. Explicit global inventories, all-scene reads, tree reads with `includeBounds`, layout checks and verification can read the whole document. |

The hidden-first-request test failed before this change. It covers a page
hidden before the first request and a page hidden with work in flight.
Additional tests cover a changing input after a one-shot request, hidden
model chains, and demand through both shared variables and shown pages.
The browser test in `retained-agent.mjs` creates four fresh pages. Indexing
leaves all four idle. The SDK get, SVG export and capture each return the
expected 42. After a scoped scene query, only those three models are ready.
The Rust tests also cover an awake reader of a sleeping model, a shared
relay, and a missing model configuration that cannot dispatch.

The panel build at `710d42dd` sent ten `composition_info` reads plus the page and
narrative lists on an unrelated demo Tour release. The CPU probe now rejects
these calls and entity reads on unrelated inputs. Its synthetic fixtures
also add 8, 128 and 512 hidden page roots respectively.

This is a check of steady editor work with a fixed visible workload. Loading,
full snapshots, edit planning that copies a store, and deliberately global
tools can still cost the whole document. Automatic SDK layout reports cover edited pages, changed visible pages and
pages identified by affected models. They can omit an indirectly affected
sleeping page until it is requested. Use `iron.layoutIssues()` for the
global report. Name-only agent picture and export targets still search
roots case-insensitively. Pending-request bookkeeping depends on outstanding
jobs. The graph stays resident. The
[large document plan](../../plans/specs/large-documents.md) owns partial loading.

## Follow-up CPU and memory

On the same M5, browser, pixel density and fast build profile, the supplied
two-second drag and eight short drags ran again after the audit. Values
are busy ms/s on the original build and the follow-up respectively.

| Window | Worker before → after | Main before → after |
|---|---:|---:|
| Empty drag | 53 → 48 | 80 → 65 |
| Demo Tour drag | 715 → 45 | 127 → 68 |
| Demo Tour short drags | 392 → 22 | 50 → 26 |
| Hidden Ising with Layers, drag | 43 → 47 | 50 → 66 |

Idle still had zero ticks. None of these windows made a model request.
The fixed-input matrix passed all 96 windows, with no unrelated metadata
or mark reads on the gestures. Each cell below is worker / main CPU in
**ms for 36 moves**. Each drag drew 36 times.

| Fixture | Layers | Tour | Entities | Model | Library |
|---|---:|---:|---:|---:|---:|
| empty | 33.5 / 78.2 | 29.3 / 72.5 | 32.0 / 71.1 | 25.4 / 64.6 | 30.6 / 69.7 |
| demo | 30.1 / 72.7 | 32.1 / 83.1 | 31.6 / 78.2 | 26.9 / 63.8 | 31.4 / 68.7 |
| 64 | 37.0 / 79.5 | 30.3 / 75.5 | — | — | — |
| 1024 | 35.1 / 74.1 | 29.5 / 75.5 | — | — | — |
| 4096 | 29.7 / 58.2 | 29.4 / 89.1 | — | — | — |

The synthetic runs exercise Layers and Tour only. Small differences in
sampled CPU vary by run. The fixed-input demo Tour still used more main
CPU than the original 63.6 ms, within the limit set by the empty control.

Run `bun .claude/skills/run-iron/scaling-memory.mjs` with the same BASE
and optionally OUT for the raw byte counts. The probe visits the seven
demo pages one at a time, returns to the square, closes the hidden tabs
and opens the first 3D page again. The timeline remains visible.
All sizes below are MiB.

| Shown | Wasm capacity | Buffers | Textures | Total GPU | Live 3D worlds |
|---|---:|---:|---:|---:|---:|
| initial probe | 34.63 | 0.29 | 132.45 | 132.73 | 0 |
| heatsink | 36.00 | 4.73 | 201.78 | 206.50 | 1 |
| cantileverbeam | 39.00 | 1.84 | 200.00 | 201.84 | 1 |
| achromaticdoublet | 46.81 | 2.51 | 172.52 | 175.02 | 1 |
| isingmodel | 55.44 | 1.95 | 73.61 | 75.56 | 0 |
| low-passfilter | 70.56 | 2.23 | 117.15 | 119.37 | 0 |
| solarbattery | 70.56 | 1.99 | 117.15 | 119.14 | 0 |
| cryogeniccoax | 78.50 | 3.22 | 178.26 | 181.48 | 1 |
| hidden | 79.00 | 0.29 | 117.15 | 117.44 | 0 |
| closed | 79.00 | 0.29 | 117.15 | 117.44 | 0 |
| reopened heatsink | 81.38 | 4.73 | 201.78 | 206.50 | 1 |

The wasm column measures the engine worker's linear memory capacity
(`WebAssembly.Memory.buffer.byteLength`). It can stay at its high-water
mark when the allocator reuses freed space. It does not measure live
allocations or physical RAM. The census waits for submitted GPU work and
asks Chrome to collect garbage, then counts live, undestroyed WebGPU
buffers and textures through weak references. It includes mip levels
and sample counts and estimates depth24plus at four bytes per texel.
Swapchains, driver padding and native allocations with no live JS wrapper
are outside the count. These are logical resource bytes.

Hiding the demo pages released the 3D world. Closing their tabs made no
further measurable difference. Reopening Heatsink restored one world
and the same buffer and texture totals. The graph remained loaded.
The earlier panel build also had identical hidden and closed readings
(82.19 MiB wasm, 117.44 MiB GPU).
