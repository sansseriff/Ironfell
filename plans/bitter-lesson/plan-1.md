# Bitter-lesson plan 1: the component boundary, kernels and the plot pilot

> **Completed foundation, superseded work order · 2026-12-15.** The [Iron product plan](mission.md) supersedes this queue. Keep the evidence below for reference. Earlier status labels and instructions are historical.

**Status:** Drafted 2026-12-08; revised 2026-12-08 after two 3-member architecture
council reviews (adding `BL-10` and staging Plan 2). **`BL-10` built 2026-12-08**
**`BL-2` and `BL-1` built 2026-12-08** (see their "Done" notes; `BL-1` built
`std:button` and `std:clock`, moved from `BL-5` because `BL-1` deletes the helpers
they replace, user decision 2026-12-08). **`BL-4` built 2026-12-08.** **`BL-3` built 2026-12-08** (core; scales and heatmap
deferred, see its note). **`BL-11` steps 1–3 built 2026-12-08/09** (step 4 staged for Plan 2). **`BL-3` follow-up 1 done 2026-12-09.** **`BL-5` built 2026-12-09** (event out ports staged for Plan 2). **`BL-6` built 2026-12-09** (instanced meshes staged for Plan 2). `BL-3` follow-ups 2 (scales), 3 (heatmap), 4 (overrides) and 5 (preview) done 2026-12-09. **`BL-9` built 2026-12-09.** **`BL-7` done 2026-12-09** (the rule in the prompt and `formula-vm.md` §0; the audit staged as Plan 2 item 11). **`BL-8` run 2026-12-09** ([`round-2/`](round-2/README.md)): the exit is met on checks, typed RPCs, the plot's floor functions and Task 4's cost; Task 3's cost is a tie at 1.09×; blind visual parity is missed (HTML 21 of 22). Plan 2 is [`plan-2.md`](plan-2.md) (drafted 2026-12-09), which takes up §5 (its §5 says what happened to each item); 
the full order is §3. Plot features may grow past budgets (user, 2026-12-08). Budget overages are accepted (user,
2026-12-08). Crusade rules:
[`README.md`](README.md). Keys: `BL-1`–`BL-10`.

**Branch & required reading (start here):**
- Work on branch **`code-model-experiment`** (contains the prototype `CodeModel`,
  [`src-ui/model/code-tools.ts`](../../src-ui/model/code-tools.ts), and the benchmark
  harness; not merged to `master`).
- Read [`README.md`](README.md) (thesis, formula-vs-code rule, deletion budget),
  [`round-1/README.md`](round-1/README.md) + [`round-1/1-cost.md`](round-1/1-cost.md) +
  [`round-1/2-visual.md`](round-1/2-visual.md) (benchmark findings and blind visual
  judging), and [`specs/code-model-experiment.md`](../specs/code-model-experiment.md) §7
  (the Round 1 friction list) before starting implementation.
- Key code pointers for `BL-10`:
  [`src-ui/model/code-tools.ts`](../../src-ui/model/code-tools.ts) (current SDK &
  `CodeHost`), [`src-ui/model/scene.ts`](../../src-ui/model/scene.ts) (`normaliseScene`),
  [`src/engine_api.rs`](../../src/engine_api.rs) (existing RPCs to wrap),
  [`src/iron_document/src/edit.rs`](../../src/iron_document/src/edit.rs) (edit planner to
  share between XML and `tx_apply`), and
  [`src/iron_document/src/op.rs`](../../src/iron_document/src/op.rs) (`Op::Create`).

**Evidence:** the code-model benchmark, four tasks, Opus 5.5 at high effort
([`specs/code-model-experiment.md`](../specs/code-model-experiment.md) §7). Round 1's evidence is in [`round-1/`](round-1/) (cost and checks, blind visual judging, findings). §1 below summarises it.

**Goal:** put code mode on a real scoped TypeScript DOM/spatial/provenance/intent RPC
over the Rust core (`BL-10`), make the component boundary rich enough that agents
compose library parts instead of hand-drawing them, move algorithms out of the reactive
floor into kernels (starting with the plot), and close the interaction gaps the red team
found.

**Exit:**
- Re-run Tasks 3 and 4 (the red team), plus Tasks 1 and 2 to catch regressions.
- Iron at ≤ 1.0× Arm A's cost on Tasks 3 and 4.
- Functional checks at parity or better.
- Blind visual judging at parity on finish and on explanatory value.
- No floor function that exists only so the plot can stay pure XML.
- Code mode reads and writes through typed RPCs: zero `host.save()` full-document dumps
  and zero `<edit>` XML string building in `code-tools.ts`.

## 1. What the red team showed

**Wins to keep.** These are the boundary:
- Undo across agent and human edits.
- Overrides that survive regeneration. Task 2: HTML lost a manual offset when it
  migrated its own storage format.
- Durable multi-turn state.
- Less agent code: 0.4–0.7× on three tasks.
- Cheaper turns on the brief's tasks: 0.72× and 0.67× cost.

**Losses to fix, with their causes:**

| Loss | Cause | Item |
|---|---|---|
| Plots hand-drawn: a quarter to a third of Arm B's code | The SDK had no plot; `std:plot` was unreachable without the markup | `BL-1`, `BL-3` |
| Plot limited to three series, marks as parallel lists typed `any` | Port types are flat; there is no list or record type | `BL-2` |
| Nothing can be drawn in a plot's data coordinates from outside | Composition is wiring only; the plot's frame is private | `BL-3` |
| No typed table (Task 3 got drag-scrub boxes) | No text or number field | `BL-5` |
| Quench, Sweep and Optimize needed counter-bump workarounds | A button can only write a value | `BL-5` |
| No Shift-to-paint; a stroke painted half a band (Task 4) | Pointer events carry no modifiers and no strokes | `BL-5` |
| Weak 3D: no ray lines, no glass, fixed camera (Task 3) | Scene 3D is primitives only | `BL-6` |
| The Ising lattice lived in the worker's `globalThis` | Code models are pure; nothing declares runtime state | `BL-4` |
| 16k lattice cells exceed the scene's item cap | Every cell is a keyed item | `BL-6` |
| Stale duplicate buttons after re-run turns | `create*` always creates | `BL-5` |
| Red X marks left behind (Task 1) | Redline cleanup isn't part of the delta the agent reads | `BL-5` |
| Lower finish and explanatory value; dead space, small 3D thumbnails (blind judging) | No layout help in code mode, no annotation parts, small and flat default 3D embed | `BL-9`, `BL-6` |
| 1.5× cache reads on Task 4 | Repeated capture and index round trips, much of it checking hand-drawn axes | `BL-10`, `BL-1`, `BL-3`; measure again at exit |
| Code-mode SDK scales poorly and hides XML glue (`host.save()`, XML-regex `boundsOf()`, `<edit>` strings, 50 ms settle polling, unstable `scene.ts` keys) | Prototype SDK built over legacy full-save and XML edit endpoints before a typed DOM RPC existed | `BL-10` |

**Blind visual judging**
([`round-1/2-visual.md`](round-1/2-visual.md)).
Two judges, Opus 5.5 and Sol 6.2 at high effort, scored nine pairs blind.

- **Content was even.** Both arms show the same share of what was asked (4.56/5 each).
- **Presentation went to HTML.** It was preferred in 6/9 pairs (Opus) and 7/9 (Sol).
  Iron trailed on finish (2.78 against 4.00, and 3.78 against 4.33), on explanatory
  value (3.78 against 4.78, and 4.11 against 5.00) and on 3D (2.5 against 4.0–4.5).
- **Iron won the BGA figures** for restraint.
- **What HTML added** that Iron's pages lacked: reference envelopes, dimension lines,
  derived readouts, and large 3D views with depth cues.
- **Iron's own faults:** dead space, colliding axis text in hand-drawn plots, small
  flat 3D thumbnails.

The judges put the gap down to authoring more than the toolkit. But the authoring
followed Iron's defaults: small 3D embeds, hand-drawn plots, no annotation parts.
`BL-3`, `BL-6` and `BL-9` address that.

## 1.5 Architectural boundaries (council decisions, 2026-12-08)

Two unanimous 3-member architecture reviews (Opus 5.5, GPT-6.2 Sol, Gemini 4 Neon, all
at high effort) settled the boundaries that govern Plan 1. **Product motivation:** an
unhandicapped agent with plain HTML/SVG/Three.js (`benchmark-code-model.ts` Arm A)
matches or beats Iron on numerics and ad hoc visuals, so Iron's real value prop is the
**human-in-the-loop persistent boundary**—unified undo across agent and human edits,
manual overrides that survive regeneration, mouse reparenting/direct manipulation,
redlines/selection, typed ports/contexts, and linked 2D↔3D views. Every boundary below
protects that split:

1. **Keep `tx.*` (one-shot structure) + `ui.*` (live scenes); no JSX/TSX or browser-DOM
   layer in Plan 1.** One-shot `iron_run` scripts mutate `iron_document` via `tx.*` and
   are discarded on commit, so human drags and reparenting never leave stale code behind.
   Live `CodeModel` / kernel `run(inputs, ui)` functions stay pure scene emitters driven
   by parameters and `overrides`. Revisit narrow precompiled TSX only if Round 2 (`BL-8`)
   shows genuine nesting friction.
2. **Keep `iron_document` authoritative in Rust.** The 60–120 Hz hot path (Vello 2D,
   Bevy 3D, `iron_spatial`, `iron_layout`, `iron_solve`, `VirtualViews`, native RT,
   future `solidcore` CAD) reads shared Rust memory with zero FFI or GC pauses. The
   0.1–10 Hz agent surface sits cleanly over it as a thin typed TypeScript API (same split
   as Figma's TS-over-C++ and Blender's Python-over-C++).
3. **Scoped async RPC → immutable DTOs + local synchronous JS wrappers.** No Figma-style
   lazy Proxy handles (Iron's engine is off-thread behind a Worker / native IPC mailbox,
   where per-property getters cause N+1 waterfalls and torn reads) and no JS mirror or
   `SharedArrayBuffer` state copy (WKWebView's `WebContent` process cannot map Rust OS
   shared memory into a JS `SharedArrayBuffer`, and a mirror would create a parallel
   state layer).
4. **Submit typed intents (`tx_apply`), never raw `Op`s and never `<edit>` XML.** Raw
   `Op::Create` ([`op.rs`](../../src/iron_document/src/op.rs)) requires pre-allocated
   `NodeId`s (`next_ids` only peeks and would race), fractional `OrderKey`s, full defaults
   and resolved `#id`s. Typed JSON intents reuse Rust's existing planner
   ([`edit.rs`](../../src/iron_document/src/edit.rs)) atomically with the XML parser
   bypassed.
5. **Strict capability isolation for live kernels.** `iron.tree()`, `iron.find()`,
   `iron.connections()`, and `iron.inRect()`/`near()` belong **only** in agent scripts
   (`iron_run`) and modal tools—never inside reactive `CodeModel` / kernel `run(inputs,
   ui)`, so recorded-read reactivity stays sound and cycle-free.
6. **Flush before bounds/spatial reads.** `SpatialScene` is 2D-only (`kurbo::Rect`) and
   normally updates on Bevy's frame tick (`prepare_spatial`). Any
   `doc_tree(includeBounds)` or `spatial_query` RPC must synchronously pull resting pages
   and flush `ChangeInbox` into `SpatialScene` before answering, so
   `await tx.commit(); await iron.inRect(...)` never observes 1-frame-stale bounds.
7. **Compact indented non-XML outlines for LLM reads.** Scripts inside `iron_run` read
   typed JS objects; tool output shown to the LLM (`iron_index`, `tree.outline()`) uses a
   compact 1-line-per-node indented non-XML outline (~30–50% fewer tokens than nested
   JSON, without `<tag>` syntax that primes the model to hallucinate `<edit>` markup).
8. **Transport-agnostic RPC boundary.** Route all `BL-10` calls through the `CodeHost` /
   `engine_api` request-response interface with zero Tauri-Channel-specific coupling inside
   `code-tools.ts`, so Plan 2 can benchmark and swap native transport to a `TCP_NODELAY`
   binary loopback WebSocket without touching `iron_document` or the SDK.

## 2. Items

### BL-10: Scoped TypeScript DOM, spatial, provenance and typed-intent RPC (build first)

Replaces the prototype `code-tools.ts` plumbing (`host.save()`, XML-regex `boundsOf()`,
`<edit>` string concatenation, snapshot diffing, and settle polling) with a small typed
Rust RPC surface before `BL-1`, `BL-5`, and `BL-9` build on top of it.

- **Scoped DOM tree & server-side find (`doc_tree`, `doc_find`).**
  - Why `host.save()` ([`code-tools.ts:65`](../../src-ui/model/code-tools.ts#L65)) must
    die first: `Store::save()` triggers `solve_resting()` across every hidden page,
    violating `EN-18`'s sleep/demand policy as well as serializing the whole document.
  - `await iron.tree(scope?, { depth, expand, includeDerived, includeBounds, limit })`
    pulls **only** covered pages, defaults to `includeDerived: false` (reporting
    `childCount` / `derivedCount`) and a hard safety cap (e.g. `limit: 500`, returning
    `{ truncated, total }` so 15k-node documents like Prussia never flood IPC).
  - Returns immutable DTOs wrapped locally in lightweight JS `TreeNode` objects with
    synchronous `.children`, `.parent`, `.findAll(pred)`, `.bounds`, `{ authored,
    resolved }` leaf values, and `.outline()` (compact indented non-XML text for the
    LLM).
  - `await iron.find({ in, type, name, def, hasMeta, limit })` filters in Rust using
    existing scoped indexes and returns only matching DTOs.
- **2D spatial queries (`spatial_query`).**
  - `iron.inRect(comp, rect)`, `iron.atPoint(comp, pt)`, `iron.near(comp, pt, r)` and
    `iron.bounds(ids)` backed by `iron_spatial`'s 2D `SpatialScene` (`kurbo::Rect`).
  - Synchronously pulls resting pages and flushes `ChangeInbox` → `SpatialScene` before
    querying (do not rely on Bevy's frame-tick `prepare_spatial`). 3D bounds/raycasts
    remain a separate explicit 3D API later.
- **Provenance & change feed.**
  - Wrap existing [`engine_api.rs`](../../src/engine_api.rs) commands rather than
    rebuilding them: `connections` (`Store::inspect` already derives `Serialize`),
    `counterparts`, `problems`, `scope_log`, `selection`, `schema`, `version`,
    `leaf_json` → typed TS helpers `iron.connections(id)`, `drives(id)`, `drivenBy(id)`,
    `figures(id)`.
  - Add a scoped `changes(sinceVersion)` RPC to drive `iron.humanDelta()` (param changes,
    override diffs, human annotations with spatial coverage via `spatial_query`, and
    deletions) without snapshotting the whole document in JS.
- **Typed intent transactions (`tx_apply`) and settle (`settled`).**
  - Refactor [`edit.rs`](../../src/iron_document/src/edit.rs) so both legacy XML `<edit>`
    (kept temporarily until Plan 2 deletes it) and one typed JSON `tx_apply` command
    (`create`, `set`, `delete`, `reparent`, `place`, `link` with `$alias` refs and
    `{ bind }`) lower into the **same** Rust intent IR and planner—do not write a second
    planner or emit raw `Op`s from TS. Agent-facing `tx.*` syntax stays unchanged.
  - `settled(models, version)` RPC waits for dirty `code_model` nodes cleanly instead of
    polling `query.status` every 50 ms.
- **Scene key-stability fix ([`src-ui/model/scene.ts:154-190`](../../src-ui/model/scene.ts#L154-L190)).**
  - Fix `normaliseScene` so an item's `key` is not silently altered by parent group
    prefixing (`${prefix}/${key}`), lossy 60-character `/`→`-` sanitisation (`safeKey`),
    or traversal-order `_` suffixing on collisions—so regrouping or reordering generated
    items never detaches human `overrides[key]`.
- **Deletes (in the same change):**
  - `code-tools.ts`'s `host.save()` full-document dump and cache (`doc()`), XML-regex
    `boundsOf()`, `<edit>` XML string builder (`esc`, `attr`, `attrs`, `this.parts`),
    `internals()` context-name scan, `snapshot()` full-doc diffing in `humanDelta()`, and
    the `60 × 50 ms` polling loop in `settle()`.
- **Budget:** +450 net lines (~400–650 lines of Rust RPCs and DTO wiring minus ~300 lines
  of deleted JS save/XML/polling glue).
- **Done 2026-12-08, over budget: +811 net lines without tests** (+958 with them).
  - Rust: `iron_document::agent_api` (`agent_tree`, `agent_find` with a leaf filter
    and `authoredOnly`, `agent_changes` from `log_since`, `query_busy`);
    `edit::plan_intents`, lowering JSON intents to the planner's own elements
    (`plan_elements`, shared with `<edit>`); engine RPCs `doc_tree`, `doc_find`,
    `doc_changes`, `spatial_query` (after `flush_spatial`, which runs
    `prepare_spatial` out of frame), `tx_apply` (planned and applied as the model in
    one call, so it never goes stale) and `settled`.
  - TS: `code-tools.ts` builds intents and reads DTOs through `CodeHost.call` and
    `CodeHost.subscribe` only. New in the SDK: `iron.tree()` / `iron.find()` returning
    `TreeNode`s with `.outline()`, `connections`/`drives`/`drivenBy`/`figures`,
    `inRect`/`atPoint`/`near`/`bounds`. `settle()` subscribes to `settled` (timeout
    10 s) instead of polling; it returns in ~30 ms after a source change.
  - The scene group no longer needs an `iron:scene` context: it carries
    `affords.style="select: through"` itself, and `sceneGroups()` finds it by its
    `repeat.each` binding.
  - `scene.ts`: a key is what the program gave (groups don't prefix it, nothing is
    rewritten); `itemId` makes an injective repeat id; duplicate keys are an error.
  - Why over: the deleted JS glue was replaced by intent building of similar size
    (`code-tools.ts` 456 → 542 lines, including the new `TreeNode` wrapper and
    spatial/provenance helpers), and the Rust side came in at ~700 lines, at the
    top of the plan's 400–650 estimate. Plan 2's deletion of the XML agent path is
    where this is meant to be paid back.
  - Verified: `tests/agent_api.rs` (6), `code_model::a_code_model_is_busy_…`, plain
    and differential suites, `smoke.txt`, `math.txt`, and the SDK driven end to end
    in the page (IDIOM 1, `humanDelta` with a drawn mark's `covers`, a failing
    commit's error naming its call, selection through the scene group).

### BL-1: A component library for the agent, imported on demand

- **Catalogue.** `iron.library.list()` returns each definition's name and one-line
  description, covering `std:*`, the document's own and the user's. The core prompt
  gets one line about it.
- **Describe.** `iron.library.describe(name)` returns a TypeScript section generated
  from the definition's port specs (§3), plus one example. Common ports come first;
  `show="settings"` ports fold into `advanced`.
- **Place.** `tx.place(def, parent, {x, y, w, h, inputs})` places any definition,
  lowered through `BL-10`'s typed `place` intent in `tx_apply` with zero XML. Each input
  is a constant or `model.out("path")`, which becomes the live binding.
- **Validate.** Inputs are checked against port datatypes, with errors that name the
  port.
- **Also an MCP tool,** `iron_library`, for the benchmark harness.
- **Deletes:** the hand-written `createSlider`, `createButton` and `createClock` helpers
  in `code-tools.ts` and their prompt text. They become `std:slider` (exists), `std:button`
  (new, `BL-5`) and `std:clock` (new), placed through `tx.place`.
- **Budget:** +250 net lines.
- **Done 2026-12-08, +~350 net lines without tests** (+441 with them).
  - Rust `library.rs`: `catalogue` (the standard parts with a one-line `about`, then
    the document's own definitions) and `describe` (TypeScript from the port specs:
    `Type::typescript` for declared ports, the default's type otherwise; settings
    ports under `// advanced`; outputs; the entry's `example`). RPCs `library_list`,
    `library_describe`; MCP tool `iron_library`.
  - New `std:button` (`label`, `target: node | auto`, `prop`, `verb: set | toggle |
    step`, `to: any`, `by`; one `<on click>` whose write reads them) and `std:clock`
    (`playing`, out `seconds`; an accumulator, pressing it toggles `playing`).
    `std:slider` gained `label`, `readout`, `suffix`, `step`, `digits`; its `unit` is a
    declared `any`.
  - Engine changes they needed: a `node` type (a reference; `"#12"` as text
    coerces); `$name.node` in a formula is the node itself; a declared `any` input
    takes any value (an undeclared one keeps its default's kind) and parses its text
    as such; `set` on a placed picture with input names sets its entity; an alias
    handle follows a chain of plain references (a part bound to its input bound to
    the entity's argument), so a press can toggle a component's input; a colour
    type takes `'#rrggbb'` text.
  - SDK: `iron.library.list()` / `describe(name)`; `tx.place(def, parent, {x, y, w, h,
    name, inputs})`, inputs as constants, nodes, JS arrays (series or lists) and
    objects (records), or live values `ref.out(name)` / `tx.out(id, name)`; code
    models take `Out` inputs. `index()` lists placed parts and placed sliders;
    `humanDelta()` reports a component's input changes (`gap.level`). The prompt's
    IDIOM 1 places a slider and a button. Deleted: `createSlider`, `createButton`,
    `createClock` and their prompt text.
  - Validation: inputs are checked against the port types by the planner and
    `validate_entity`, errors naming the port (`place std:button "Reset": to: …`).
  - Not done: idempotent creation by name (still `BL-5`).
  - Verified: `tests/library.rs` (catalogue, describe, a button stepping and
    resetting, a clock running and pausing), plain and differential suites,
    `smoke.txt`, `slider.ts`, and in the app: IDIOM 1 placed and settled, a dot drag
    reset by a real click on the placed button, a real slider drag reported by
    `humanDelta`.

### BL-2: Structured port types

- **Grammar.** `list(T)`, `record(field: T, …)` and per-field defaults join the type
  grammar ([`specs/types-and-units.md`](../specs/types-and-units.md) §2). The values
  already exist in the floor.
- **Inspector.** It shows a `list(record)` as a repeatable group with add, remove and
  reorder.
- **TypeScript.** It is generated as arrays of interfaces.
- **Re-cut `std:plot`'s ports:**
  - `series: list(record(ys, color, style, label))`
  - `marks: list(record(x, y, label, color))`
  - `lines: list(record(axis, at, label, style))`
- **Schema bump.**
- **Deletes:** `ys2`, `ys3`, `color2`, `color3`, `style2` and `style3`; the parallel
  `marks_x`, `marks_y`, `marks_label`, `hlines` and `vlines` ports; and their
  coercion lets in `plot.xml`.
- **Budget:** +300 net lines.
- **Done 2026-12-08, +~390 net lines without tests** (+437 with them).
  - `types.rs`: `list(T)` and `record(field: T = default, …)` parse, print, check
    (recursively; one value is a list of one; a left-out field takes its default;
    an unknown or missing one is an error naming it), connect (`feeds`) and print as
    TypeScript (`Type::typescript`, for `BL-1`'s generated APIs). `ListEdit` (add,
    remove, move, set one field from text) edits a constant list and re-checks it.
  - `std:plot`: `series: list(record(ys, color, style, label))`,
    `marks: list(record(x: like(xs), y: like(ys), label, color))`,
    `lines: list(record(axis, at, label, style))`, each drawn by one repeat. Deleted:
    `ys2`, `ys3`, `color2`, `color3`, `style2`, `style3`, `marks_x`, `marks_y`,
    `marks_label`, `marks_color`, `hlines`, `vlines`, their coercion lets and the two
    copied series paths. Reference lines gained labels. `concat` takes a list of
    numbers (the y range gathers the lists); `BL-3` deletes this XML anyway.
  - The eight gallery pages that used the old ports moved to the lists (enzyme's
    guides are now labelled); `manifest.ts`'s plot text and `columns.ts` (pasted
    columns past `ys` go into `series`) follow.
  - Inspector: `ListField.svelte`, a repeatable group with add, remove and reorder,
    over a new `inspect_list` RPC (one undo step, checked against the port's type). A
    list written as a formula stays a formula field.
  - Schema 24: documents carry their own copy of the old plot.
  - Over budget because of the inspector group and its RPC (~170 lines).
  - Verified: `types::` unit tests, `plot::` (11, two new), the gallery's
    no-binding-errors test, plain and differential suites, `smoke.txt`,
    `plot-view.txt`, and in the app: list ports drawn, `inspect_list` edits and a
    refused colour, the inspector's rows, the enzyme page captured.

### BL-3: The plot as shell plus kernel (pilot of component kernels)

**The shell (native component definition; XML fixture until Plan 2 decides fixture vs.
TS data literals)** keeps what must stay native:
- the typed ports;
- the **view** (`zoom`, `centre`), as a port that can be bound from outside, so two
  plots can share it;
- the pan and zoom actions, applied as a native group transform with no lag;
- the frame;
- an `overlay` slot that provides `@frame`, the data-to-box mapping, as a context.

**The kernel (JS)** computes:
- ticks and tick labels;
- the curves, decimated with LTTB (a downsampling method that keeps a curve's shape);
- markers, bars and areas;
- the legend, with label collision avoidance.

Every part the kernel draws is keyed, so a person can drag or restyle it through the
overrides record (`Handle::Entry`).

**New scales:** log, symlog, time and categorical. New kinds: heatmap and image, using
`BL-6`'s raster item.

**Latency.** Pan has no new tick positions to compute: ticks are emitted for a range
wider than the visible one, and the native transform moves them immediately. Zoom
re-densifies ticks one frame late.

Measure whether trusted std kernels can run synchronously in the frame, inside a time
budget. If they can, there is no lag at all. That decides whether `BL-4` needs a
synchronous tier.

**Deletes:**
- **Floor functions:** `ticks`, `nice_lo` and `nice_hi`, and `path_data`'s generators
  `points`, `polygon`, `smooth`, `circles`, `segments`, `line`, `arc`, `bars` and
  `area` (`series.rs`, `vm.rs`, the `expr.rs` name list, `manifest.ts`).
- **The other users of those functions.** Today they are `plot.xml` and three gallery
  pages: `interference.xml`, `oscillator.xml` and `kepler.xml`. Those pages move to
  code models or to the new plot.
- **`plot.xml`'s drawing machinery:** about 150 of its 214 lines (the `xp`/`yp`
  mapping, tick repeats, per-style paths).
- `interp` and `sample` stay only if a binding outside the plot still needs them.

**Budget:** net negative. The kernel, of a few hundred lines of JS, replaces more Rust
and XML than it adds.

- **Done 2026-12-08 (core), over budget: +59 net lines without tests** (+167 with
  them), against "net negative". User decisions: kernel plus a native runner, the
  2–3 frame lag on data changes accepted.
  - **Kernel per instance.** The kernel is a `code_model` in `plot.xml`'s template
    (`source="kernel:plot"`, filled from `std/plot.js` by `standard::definition_ops`),
    so each placed plot runs its own, with its own inputs and box; no engine change was
    needed (`tests/code_model.rs`, `a_code_model_in_a_definition_runs_per_instance`).
  - **Shell** (`plot.xml`, 222 lines, was 211): ports, ranges (auto now pads the data's
    range by 5% instead of rounding to nice values, since the shell can't run the kernel
    synchronously), the view with native pan and zoom, frame, titles, axis lines,
    the vis machine, and repeat templates that draw what the kernel returns. Until
    the kernel answers for the live view, a native transform carries its drawing there
    (grid and curves are drawn three views wide, so a pan shows them at once; labels
    and zoom density catch up on the answer).
  - **Kernel** (`plot.js`, 177 lines): ticks on 1/2/5 steps in the shown unit, labels,
    grid, every series by style (LTTB-thinned to the area's width), bars, areas,
    marks, reference lines, the cursor and its readout, and a legend placed in the
    corner covering the fewest points (new). Each part is keyed.
  - **Native:** `NativeAdapter` runs a `ModelLoader` in the webview and answers through
    the same `query_result` call, so code models (and the plot) work in the native app
    over the existing transport; Plan 2 item 4 can swap the transport underneath.
    Compiled and type-checked; not run in the native app (no scripted native driver).
  - **Deleted:** `ticks`, `nice_lo`, `nice_hi`, `smooth`, `circles`, `segments`,
    `line`, `arc`, `bars`, `area` (`series.rs`, `vm.rs`, `expr.rs`, `manifest.ts`),
    `nice_step` and `svg_arc`. **Kept:** `points`, `polygon` and `bezier`: plain
    serialisers the same-frame diagrams use (the oscillator's spring follows a dragged
    block; interference and kepler follow sliders), so `interference.xml` and
    `oscillator.xml` stay formula pages. `line`/`arc` callers (`kepler`, `refraction`,
    `fourier`, `std:meter`) now build SVG path text with `str()`; `along` takes path
    text too.
  - **Tests:** the plot tests run the real kernel through bun (`tests/run-kernels.ts`,
    `tests/kernels.rs` `settle`). The library card's plot preview is baked without a
    kernel, so it shows frame and axes but no curve.
  - **Measured — synchronous kernels:** a plot kernel run takes 0.06–1.5 ms in the page
    (15 gallery plots; the high end is first runs). The 2–3 frame lag is the round
    trip through the host's frames, not compute, so a synchronous tier fits the frame
    budget. In the wasm engine worker it could call JS directly. Native would need an
    embedded JS engine. That decision is for Plan 2; nothing was built.
  - **Not done:** log, symlog, time and categorical scales; heatmap and image (needs
    `BL-6`'s raster item); dragging or restyling a kernel part through the overrides
    record.
- **`BL-3` follow-ups** (order: §3 step 4; follow-up 1 right after `BL-11`, the rest
  after `BL-6`). Plot features may grow past the budget (user, 2026-12-08).
  1. **One bad input blanks the plot.** A query whose input fails to evaluate asks
     nothing, so a cursor in the wrong unit (a `std:slider`'s W against plain xs, found
     by `kernel-latency.ts`) leaves the plot empty where the old plot lost only its
     cursor. The shell should give the kernel what evaluates and report the rest on
     the port, not withhold everything.
     **Done 2026-12-09.** A query whose input fails still asks nothing (on purpose: a
     code model keeps its last answer rather than run on half its inputs); the shell
     chooses instead, with a new formula function, `iferror(value, fallback)` (the VM
     runs `value` as a function of nothing, so any error in it, a failed read
     included, stops there; wiring, not an algorithm). `plot.xml` wraps the kernel's
     extras (series, marks, lines, style, color, grid, cursor, `y_at`): one that fails
     reaches the kernel as none, and its own port still shows the error. Test:
     `plot::a_cursor_in_the_wrong_unit_loses_only_the_cursor` (fails on the old shell:
     no series drawn). Found on the way: `like(xs)` accepts any unit when xs is plain
     (deliberate, for function plots), so such a cursor draws its line at its SI
     magnitude; only `y_at_cursor` (`interp`, strict) fails, so the line has no
     value label.
  2. Log, symlog, time and categorical scales (the view's pan and zoom in the scale's
     space). **Done 2026-12-09.** Ports `x_scale` (linear, log, symlog, time, category),
     `y_scale` (linear, log, symlog) and `categories` (a list of names). The shell keeps
     the base range and the view in the scale's space: a plain number in the axis's
     unit, through `log10` or `sign·log10(1 + |v|)` (wiring: the view's pan and zoom
     reverse through it, and the outputs `x_lo`… map back). A linear axis keeps its exact
     old formulas. The kernel applies the same transform to every point and generates
     each scale's ticks as code: whole decades (with 2 and 5 over a decade and a half or
     less, round numbers under one), zero and ± decades for symlog, calendar steps for
     time (seconds since 1970, UTC: seconds to years, labelled at the step's grain), and
     one slot per name for category (bars as wide as a slot allows; xs default to 0, 1,
     2… when empty). Values a log axis cannot place are gaps, not errors. Found on the
     way: a script's `xs: []` binds `list()`, which a series port refused, so the
     library's heatmap example never worked; an empty list is now an empty series
     (`types.rs`). Tests: `plot::a_log_axis_spaces_decades_evenly_and_zooms_in_log_space`,
     `log_y_skips_non_positive_values_and_symlog_takes_both_signs`,
     `time_ticks_on_the_calendar_and_categories_label_their_slots`. Not built: a symlog
     threshold other than one unit, time on y, dates in local time.
  3. Heatmap and image, on `BL-6`'s raster item. **Heatmap done 2026-12-09:** a
     `heatmap` port, `record(z, cols, x0, x1, y0, y1, colormap)`; the shell binds `z`
     to a `raster` inside the drawn group (the data never round-trips through the
     kernel), the kernel places its box in the view (row 0 at `y0`, flipped by
     `sy = -1`), and the auto ranges hold its extent. Test:
     `plot::a_heatmap_is_a_raster_over_its_extent`; in the page, a 64×64 field under a
     curve, panning with it. **Image (RGB pixels) not built:** the raster colours values
     by a map; a grayscale image is a heatmap with `colormap: 'gray'`. A colour image
     needs RGB cells in the raster; no client yet, staged as Plan 2 item 10 (§5).
  4. A kernel part dragged or restyled through the overrides record (`Handle::Entry`).
     **Done 2026-12-09.** The plot has an `overrides` let (a constant record, so a
     gesture can commit it) passed to the kernel. The kernel keys what it draws and
     reads it: `legend` (x, y in the plot area; else the emptiest corner), `m0`… (a mark
     label's offset dx, dy; labels are now their own repeat, so the ring stays put) and
     `s0`… (a series' `width`). Legend and mark-label items carry a `drag` record naming
     the field, so the existing `Handle::Entry` path writes them, one undo step a drag.
     Three engine changes made that reach a component's parts: `model_of_scene` follows
     lets to the code model (the plot's repeats read `get($kd, …)`); an Entry measures
     from the dragged part's own value, not the item's x (a legend label is 24 px right
     of its swatch); and the select tool's `Control::Part` gives a press on such a part
     to the part, ahead of the plot area's pan. Test:
     `plot::a_person_drags_the_kernel_s_legend_and_labels_through_the_overrides`; in
     the page, a mouse drag moves the legend and does not pan. Restyle is numbers only
     (an Entry writes numbers); colours stay on the `series` port. No inspector UI
     for the record beyond the let itself.
  5. The library card's plot preview, baked without a kernel, shows no curve. **Done
     2026-12-09:** the kernel's answer for the preview's inputs is kept beside it
     (`std/plot.preview.json`, `standard::kernel_preview`) and resolved into the bake
     (`standard::preview_store`, shared with the test);
     `plot::the_library_preview_keeps_the_kernel_s_current_answer` runs the real kernel
     and fails when the file is stale (`IRON_WRITE_PREVIEW=1` rewrites it; run-iron
     skill), and checks the card has its curve. Baked colours are constants, so the
     curve keeps its light-theme colour in the dark theme.

### BL-4: The kernel runtime

- **Pool.** One worker, or a pool sized to the CPU cores, hosts every kernel and code
  model. This extends `CodeRunner` (`src-ui/runtime/model_loader.ts`).
- **Compilation.** Each definition's code is compiled once into a module. Each
  instance is that module plus small state, keyed by its path in the instance tree.
- **Batching.** In each frame, `Queries::advance` collects the dirty code nodes and
  sends the worker **one** message: that part of the graph, its inputs from outside
  it, and the topological order. The worker evaluates the chain and returns one batch.
  A ten-deep stack of components costs one round trip, and intermediate values are
  still published to the document.
- **Memoisation** by input hash. A kernel reruns only when its own inputs change.
- **Capabilities.** Each instance gets a capability object: its inputs, its declared
  state, its contexts (`@frame`, `@theme`, `@units`), `emit(scene)` and its actions.
  It has **no** general access to the document—specifically, `BL-10`'s `iron.tree()`,
  `iron.find()`, `iron.connections()` and `iron.inRect()`/`near()` are never exposed
  inside live `CodeModel` or kernel `run()` functions, keeping recorded-read reactivity
  sound and cycle-free.
- **Declared runtime state** (`state: { … }`, reset when named inputs change) lives in
  the worker and never in the document. It is never forced into document storage
  ([`notes/postmortem-universal-patch-algebra.md`](../notes/postmortem-universal-patch-algebra.md)).
  A snapshot is written to the document only on request.
- **Deletes:** the per-request worker hop for chained code models, and the
  `globalThis` workaround pattern from the prompt's examples.
- **Budget:** +400 net lines.
- **Later plans:** a "solve" tier (long jobs with progress, Python through Pyodide or a
  native process) is out of scope here.
- **Done 2026-12-08, +217 net lines without tests** (+252 with them), within budget.
  - **Batching** (`Queries::ask_again`, `Document::chain_code_models` in `lib.rs`):
    when a code model is asked, every code model downstream of it (breadth first
    through `owner_index.live_queries`) is asked in the same frame, and the batch is
    ordered upstream first. Each request carries its **links** (`query::links`): the
    input fields that read another model's `data` (`record(k: get(#a.query.value,
    'data', …))`, as `tx.out` writes them), with the path inside it. `CodeRunner`
    sends the frame's code requests as one worker message; the worker runs them in
    order and substitutes an upstream model's fresh `data` into the linked inputs,
    so a chain answers in one round trip (a two-deep chain answered 24–48 ms after
    the commit in the page). Each model is still answered and published on its own.
  - **Memoisation:** a model without declared state is not rerun when its source
    and inputs equal its last run (per node, in the worker).
  - **Declared state:** `defineModel({ state, resetOn, run(inputs, ui, state) })`.
    `state` is a value or a factory; the worker keeps it per node and starts it
    fresh when the source or an input named in `resetOn` changes. Never in the
    document. A bare `defineModel(…)` now registers the model (not only
    `export default`).
  - **Overruns:** the 250 ms timer runs per model (the worker reports each start).
    An overrun stops the worker and fails only that model, named; the models still
    waiting in its batch go to a fresh worker (about 285 ms in all). Before, one
    endless loop failed every model in flight.
  - **Prompt:** CODE MODELS documents chains rerunning together, memoisation and
    `state`/`resetOn`. The branch's prompt had no `globalThis` example left to delete.
  - **Not done** (staged for Plan 2, §5 item 6): a worker pool (one worker still); the
    capability object (`@frame`, `@theme`, `@units` contexts, `emit`, actions) beyond
    `run(inputs, ui, state)`; compiling per definition rather than per source text;
    snapshots of state into the document on request.

### BL-11: Same-frame kernel answers (added 2026-12-08, before `BL-5`)

`BL-4` made a chain of code models one round trip, but the engine handles queries only
in its once-per-frame `advance`: a request goes out at the tick after its input
changed, and the answer, stored at once by `query_result`, is published at the tick
after that. In the page that is 33–34 ms, two 16.7 ms ticks, against 0.06–1.5 ms of
kernel work. Goal: as low as possible, zero frames when the kernel is fast, at most
one when it is not, in the browser and in native. Before `BL-5`, because `BL-5` adds
interaction on kernel-drawn items, where a frame of lag shows.

1. **A frame-accurate latency test.** Input changed → kernel output on screen, counted
   in frames (not through engine RPCs, which may themselves wait for ticks). In the
   run-iron tooling; reports browser and native. Every step below is judged by it.
2. **Scheduling: at most one frame, everywhere.** Requests go out in the frame their
   input changed; an answer is published when it arrives, waking a frame when the
   engine is idle. Removes the second tick, native included.
3. **The bounded wait (browser): zero frames when fast.** Send early, collect late
   (user, 2026-12-08): a request goes to the code worker the moment its input is known,
   straight from the query pass (not at the end-of-frame event flush); the engine goes
   on with everything not downstream of it (the rest of the sync, transform
   propagation, other pages, panels and 3D views, drawing compositions without kernel
   output) while the worker computes on its own thread; it collects as late as
   possible, just before the kernel's composition is drawn, and syncs only the
   kernel's readers. Measure that window first (the engine's `perf` spans): a 0.06–1.5
   ms kernel plus the hop inside it costs no added frame time. At the collect point
   the engine worker blocks with `Atomics.wait` on a shared answer buffer (the frame
   hold's pattern, `frame_hold.ts`), for at most what the frame's budget leaves (from
   the tick estimate, so early mode keeps landing), then applies the answers and
   re-evaluates their readers before drawing. A late answer falls through to step 2. Without
   cross-origin isolation, step 2 alone. The code worker stays a separate worker: it
   writes answers into the buffer and nothing else, and the overrun timer still stops
   it.
   **Implementation notes (checked 2026-12-09):**
   - Requests leave the engine only after the whole frame today: `motion::advance` and
     `motion::ask_queries` push `EngineEvent::Queries` into `HostEvents`, and
     `flush_events` (`src/web_ffi.rs`) sends them after `app.frame()`, through
     `rustBridge.send_event_from_worker` (`wasm_events.ts`) to `ModelLoader.request`.
     Sending early needs a direct call from the query pass into that bridge (or a
     second, immediate send for `queries` events only).
   - The code runner lives in the engine's own worker (`src-ui/worker.ts` makes
     `BrowserRuntime('worker')`, which owns `ModelLoader` → `CodeRunner`), so the code
     worker is its child: a `SharedArrayBuffer` passes to it in a normal `postMessage`.
     `BrowserRuntime` also has a main-thread mode, where `Atomics.wait` throws: there,
     skip the wait (steps 1–2 behaviour).
   - While the engine blocks it cannot receive messages, so answers must come back
     through the shared buffer itself: payloads are variable-size JSON (a plot's can be
     tens of KB), so a byte area with length-prefixed answers plus a sequence counter
     to `Atomics.wait` on; an answer too big for the area falls back to the normal
     message, published next frame.
   - The collect point is a system before the composition's drawing (after
     `GestureSystems`' sync, before the 2D layer is encoded); it resolves what arrived
     (`resolve_query`), runs `Store::ask_queries` to publish, and syncs.
   - The code worker's per-model 250 ms overrun timer stays in `CodeRunner` (it runs in
     the engine worker, which is blocked only up to the frame budget).
   - Judge with `kernel-latency.ts`: expected `0 frames` for fast kernels, and the
     frame-hold readout's tick estimate should not grow by the kernel's time.

4. **Native: measure, then decide.** The latency test times the webview round trip.
   If it fits the budget, the engine thread waits on a channel with a timeout over the
   current route; if not, kernels run in-process on an embedded engine
   (JavaScriptCore, after checking its JIT under the hardened runtime). Folded into
   Plan 2 item 4 (the transport benchmark), with kernel round trip as one of its
   measurements; Plan 1 builds steps 1–3.

- **Exit:** in the browser, a kernel that answers within budget shows its output in
  the same frame as the input change; otherwise the next frame. Native at most one
  frame.
- **Budget:** +400 net lines.
- **Steps 1–2 done 2026-12-08.**
  - **Latency test:** the engine counts, per code model, frames from the one its input
    changed in to the one its answer is published in (`Queries` counts frames by the
    host's time, so two passes in a frame are one frame; `query_lags` RPC;
    `kernel-latency.ts` in run-iron). Published in PreUpdate or before the gesture's
    sync means drawn that frame.
  - **Found:** `query_result` did not wake an idle engine, so an answer could wait for
    an unrelated frame (a mouse move) before it was drawn; and drags are written in
    PostUpdate, after `advance`, so a drag's code models were asked a frame late (two
    frames behind the slider; the first count said one, because it started from the
    frame the query noticed).
  - **Fixed:** `query_result` grants frames; `motion::ask_queries` runs the queries again
    after the tools, before the gesture's document sync (`Store::ask_queries`).
  - **Measured:** browser, every model on both paths (engine call and a real slider
    drag; a two-model chain; the plot kernel): 1 frame, 30/30 and 41/41, and every drag
    request made in the drag's own frame. Native routing shares the fix; not measured
    in the native app.
- **Step 3 done 2026-12-09.**
  - **Send early:** in the browser `motion::send` hands the requests to the host at
    once (`send_event_from_worker`), from `advance` in PreUpdate or from the
    after-the-tools pass, instead of queueing them for the end-of-frame flush. Native
    still queues them (`HostEvents`).
  - **Collect late:** `motion::ask_queries` (PostUpdate, before `GestureSystems`'
    sync) then calls `rustBridge.collect_queries()` when a query is pending: the
    engine worker drains the code worker's answers from a shared buffer
    (`answer_buffer.ts`: a lock, length-prefixed JSON records, a counter to
    `Atomics.wait` on), waiting until 8 ms into the tick (`KERNEL_WAIT_MS` in
    `browser_runtime.ts`), and returns them as JSON; Rust resolves them
    (`resolve_query`) and publishes (`Store::ask_queries` again) before the sync, so
    they are drawn this frame. JS never calls back into the engine mid-frame.
  - **Between frames** the code worker posts a `poke` per answer written, and the
    engine worker drains on it and answers through `query_result` as before; an
    answer too big for the 4 MB area goes as the message itself. A `started` message
    for a job already answered through the buffer is ignored, so the overrun timer
    is never armed for a finished job. Each new code worker gets a new buffer (a
    stopped one may hold the lock).
  - **Main-thread mode** (`?runtime=main`, where `Atomics.wait` throws) has no buffer:
    steps 1–2's single frame.
  - **Measured** (`kernel-latency.ts`, which now also prints the new `kernel_wait`
    perf phase): worker mode, **0 frames** for every model on both paths (tx A, B
    30/30; drag C and the plot kernel 41/41). The wait costs p50 0.08 ms / max 0.16
    ms per frame for engine-call changes (the request left in PreUpdate, so the
    answer is usually there by the collect point) and p50 0.32 ms / max 0.47 ms for
    drags (asked just before it, so the whole round trip including the plot kernel).
    Only a first run, which compiles the source, reached the 8 ms cap. Frames p50
    1.9–2.6 ms. `?runtime=main`: 1 frame, no wait. An endless-loop model beside a
    normal one: it fails with the overrun message, the other answers.
  - **Budget:** step 3 +243 net (runtime ~+150, the rest comments, the harness's
    timing readout, docs), so `BL-11` is about +513 against +400. Over; accepted
    under the user's budget rule (status line).

### BL-5: Interaction from the red team

- **`std:field`.** A typed text or number field bound to a `let`. Its commit goes
  through the same undo path as a drag. Task 3's prescription table is the test.
- **`std:button` and event ports.** (`std:button` itself was built in `BL-1`; this
  item adds event ports and actions to it.)
  - Out ports of kind `event` (`clicked`, `picked(series, i)`, `cursor_moved(x)`).
  - A handler can write a value, step one, or call a code model or kernel **action**
    (`{ model, action, args }`), run once as one undo step.
  - **Deletes:** the counter-bump idiom from the prompt and examples.
- **Pointer events with modifiers and strokes.**
  - One general pointer/modifier/stroke action hook on scene items (avoiding one-off
    flags per task): a drag record can declare `stroke: true`, so the whole stroke arrives
    as one action, with modifiers, and commits as one undo step.
  - Task 4's paint and Shift-to-paint are the test.
  - **Deletes:** the drag-handle grid workaround, which isn't Iron code but is the
    pattern the prompt led to.
- **Idempotent creation.** `create*` and `tx.place` take a stable name. A second call
  replaces the first, so re-run turns can't stack duplicates.
- **Redline lifecycle.** `humanDelta` (backed by `BL-10`'s `changes(since)` and
  `spatial_query`) reports redlines, and the agent's prompt says to remove them once
  acted on.
- **Budget:** +400 net lines.
- **Progress** (built in this order, one commit each: idempotent creation, redlines,
  `std:field`, event ports and actions, strokes; the order inside the item is free).
  - **Idempotent creation, done 2026-12-09.** `edit::upsert`, run by
    `plan_intents` before planning: a `create` or `place` whose parent the document
    has, naming a sibling of the same type (a place: the same part), becomes a `set`
    on it (a place's box on its picture, its inputs on its entity; a create's
    children, a template, are left as they are), and its alias is pre-bound in the
    planner so later intents read it as they would a node just made. The k-th node of
    a name in a script updates the k-th sibling of that name. Errors and `op_verb` still
    name the caller's intents. The prompt's `Tx` says a name is a node's identity.
    Found: `code-tools.ts` already promised this for `place`, and nothing did it.
    Test: `library::a_script_run_twice_updates_its_nodes_instead_of_stacking_copies`;
    in the page, a script run twice keeps its ids and redraws (3 dots, then 5).
    +161 net.
  - **Redline lifecycle, done 2026-12-09.** `humanDelta` gives each mark a `target`
    (the scene item centred under it, nearest its centre) and sorts `covers` the same
    way (Task 1's X matched 18 items, the package among them); it remembers the marks
    it has reported and lists those still on the page as `outstanding` on later turns
    (they used to drop out after one). The prompt calls marks instructions, not
    design, and IDIOM 3 deletes `annotations` and `outstanding` in the commit that acts
    on them; the MCP tool's description and Task 1's human check (`target`) follow.
    Checked in the page: an X over one of five dots on a trace targets that dot, is
    outstanding the next turn, and is gone once deleted. Kept in the page's memory, so
    a reload forgets what was reported (the log does not say who drew what).
  - **`std:field`, done 2026-12-09.** Found that typing into bound words already
    existed (the text tool inverts `fmt`/`str` through the handle and commits through
    the drag's `preview_target` + gesture commit), behind a double-click on a selected
    text. Built on it: `std/field.xml` (label, box, entry `fmt($value)` on a fixed
    frame across the box), a `std:field` context whose rule gives the entry
    `affords.activate="edit"` (a new option: a click types into its words, all
    selected; `select.rs` `Control::Edit` hands it to the text tool), Enter commits a
    one-line edit (`TextEdit::single_line`), and `fmt(ref)`/`str(ref)` of a text source
    alias to it, so a text field writes words. Library entry and prompt mention.
    Tests: `library::typing_into_a_field_writes_the_param_it_shows` (number and text,
    one undo step); in the page, click, type 7.5, Enter: the param and a code model
    reading it follow, Cmd+Z restores. Not done: Tab to the next field.
  - **Code-model actions and strokes, done 2026-12-09.** `defineModel({ actions: { name(args,
    inputs, state) } })`: an action mutates the model's state and may return
    `set: { input: value }`. A call is a query request with an `action`
    (`Queries::act`, `Store::call_action`, sent with the queries); the worker runs the
    action, then the model, and answers with what it draws and `writes`;
    `motion::take_answer` (both answer paths) writes them through the inputs' sources
    (`handle::input_source`, `Store::apply_action_writes`) as one transaction, or shows
    why not as the model's error. Callers: the `on` facet's new `model`, `action`,
    `args` (so `std:button` gained those inputs), and a scene item with
    `drag: { action }`, which a press turns into a stroke (`select.rs`
    `Gesture::Stroke`): each move sends its new point (`phase: 'move'`, a preview whose
    `set` is ignored), the release all of them (`phase: 'end'`, its `set` one undo
    step), with shift, alt and meta. Escape or view closure sends the full path
    as a non-writing `cancel` (see plan 2). The prompt says to call an action instead of
    bumping a counter param. `emit`'s queue, never drained, is capped at 256.
    Undo covers what actions write to inputs, not the model's state (painted spins stay
    on undo; Quench's T goes back). Tests:
    `library::a_button_calls_a_code_model_action_whose_writes_are_one_undo_step`; in the
    page, an Ising-like lattice: a stroke paints 9 cells, a Shift-stroke clears 3,
    Quench randomises and sets T 1.5, Cmd+Z puts T back.
  - **Not built: event out ports** (`clicked`, `picked(series, i)`, `cursor_moved(x)`
    as ports another node's handler listens to). Actions cover both red-team checks
    (Task 4's Quench and paint) without a routing layer; a plot that reports a picked
    point to a model is the first client that needs one. Staged as Plan 2 item 8 (§5).
  - **Budget:** about +590 net for the item (idempotent creation 161, redlines 22,
    field 94, actions and strokes about 310) against +400; over, accepted under the
    user's budget rule.

### BL-6: Scene items for data-heavy and 3D work

- **`raster` item.** `{kind: 'raster', w, h, data: Uint8Array | Float32Array,
  palette | colormap}`, drawn as one texture and hit-tested by cell. It replaces 16k
  keyed cells, and the plot's heatmap uses it.
- **Typed-array geometry** for paths: `{kind: 'path', xy: Float32Array}`, with no SVG
  string round trip.
- **3D:**
  - `polyline3` (ray bundles);
  - opacity and transmission on meshes (glass);
  - an orbit camera on 3D embeds, held in the embed's view port (shareable, `BL-3`
    style).
- **Item cap.** Raised for raster and instanced items only.
- **Budget:** +450 net lines.
- **Implementation notes (surveyed 2026-12-09):**
  - **Order:** typed paths and the `mesh3d` opacity bug first (small), then the raster
    item, then `polyline3`, glass, the orbit camera, the cap.
  - **Typed arrays do not survive the worker:** `code_model_worker.ts` sends
    `JSON.parse(JSON.stringify(…))`, which makes a `Float32Array` `{"0": …}`, a record
    in Rust. `normaliseScene` must `Array.from` them; a plain number array becomes a
    `Value::Series` (`query::from_plain`).
  - **A Series on `path.d` draws nothing, silently:** `graph.rs` `as_leaf_kind` turns a
    string into `Geometry` and passes anything else through. One arm there (interleaved
    x, y → polyline, as `series.rs` `points`/`polygon` build) gives typed paths; and
    `scene.ts` `bounds()` reads `d` as text.
  - **Bug: `mesh3d` `opacity` is never applied** (`scene.ts` fades `fill` by the group's
    opacity only; the 3D template binds no `op`). Alpha in `fill.color` already blends
    (`materialize.rs` `assign_mesh_materials`); no transmission or roughness yet.
  - **Raster:** a new node type (registry, facet, `materialize.rs` type lists and
    `Shape2d`, `nest.rs` `draw_shape`, `geom.rs` `local_bounds`, `render.rs` `node()`);
    its `Image` made like `materialize.rs` `uv_debug_texture` (`Rgba8UnormSrgb`, or the
    hybrid renderer's convert pass shifts colours), published in a resource keyed by node
    as `EmbedImages` is, drawn with `DrawCmd::Texture`. The sampler is hard-coded linear
    (`hybrid.rs`): a heatmap needs nearest. Hit test: `contains_local` on the box; the
    cell is `floor(local / cell)` (no sub-node payload in `Hit2D`). Every repeat copy
    instantiates every template child, so rasters get their own repeat group in
    `createCodeModel`, not a child of each item's.
  - **3D lines:** none exist; gizmos do not mark embed cameras dirty. A `LineStrip` mesh on
    a `Doc3d` entity does (1 px wide on WebGPU).
  - **Orbit camera:** none; embeds copy a camera node's pose (`embed_camera`) or
    auto-frame. Reuse the plot's pattern (view lets written by `on` drag and wheel,
    `plot.xml`), with a camera node bound to yaw, pitch and distance lets.
- **Progress:**
  - **Typed paths and `mesh3d` opacity, done 2026-12-09.** A path item takes `xy`
    (numbers or a `Float32Array`, `Array.from`'d in `normaliseScene`); a number series
    on `path.d` is a polyline (`graph.rs` `as_leaf_kind`), a NaN pair breaking it; a JSON
    array of numbers and nulls is a series with NaN gaps (`query::from_plain`); scene
    bounds skip the gaps. `mesh3d` `opacity` goes into its colour's alpha. Test:
    `code_model::numbers_on_a_path_are_its_points`; in the page, a 2,000-point
    `Float32Array` wave draws with its gap and right bounds. The 3D opacity checked as
    the record's colour (`#4dabf766` for 0.4), not drawn. +50 net.
  - **Raster, done 2026-12-09.** A `raster` node type (`Size` box, `Raster` facet:
    `cols`, `rows`, `values`, `colormap` viridis/magma/gray/rdbu, `palette`, `lo`,
    `hi`); `iron_document::raster::rgba` colours it (tested); the bridge's
    `raster_images::sync_raster_images` keeps one `Image` a raster (rewritten only when
    its texels hash differently), and the 2D layer draws it as a texture stretched over
    its box, now nearest-sampled (`DrawCmd::Texture::nearest`, `ImageQuality::Low`). Its
    box picks like a rect, so `drag: { action }` strokes over it (the model works out
    the cell). Code models: a `raster` item goes to its own list and repeat group
    (`<name> rasters`, at most 64), apart from the 5000 items; up to 4096 cells a side.
    Test: `code_model::a_raster_colours_its_cells`; in the page, a 128×128 spin lattice
    (one image, crisp) painted by a stroke and a 32×32 magma heatmap, display list p50
    0.09 ms. +266 net.
  - **`polyline3` and glass, done 2026-12-09.** A `line3` node type (`line3.points`, x, y,
    z interleaved, NaN breaking it) becomes an unlit line-list mesh
    (`materialize::build_line_meshes`); code models' `polyline3` items go to their own
    repeat group (`<name> lines`, at most 2000) in 3D. `mesh.look` matte or glass:
    `MeshColor` carries a `Look`, and the material cache is keyed by colour and look
    (glass: mostly clear whatever the colour's alpha, roughness 0.06, reflectance 0.9,
    both faces; no screen-space transmission, which WebGL2 lacks). `mesh3d` takes
    `glass: true`. In the page: a glass lens, a block and nine rays in an embedded 3D
    bench. Lines are 1 px, and the embed's scaled texture greys the thinnest. No Rust
    test (rendering only). +95 net.
  - **Orbit camera, done 2026-12-09** (gesture: the user's choice, double-click enters).
    An `orbit` facet on embeds (`yaw`, `pitch`, `zoom`; NaN yaw and pitch: the default
    direction), leaves another embed can bind to share the view. The derived view
    (`scene3d::sync_embed_cameras`) looks from the orbit's direction and divides its
    distance by the zoom; `EmbedView` now carries its embed. In the select tool, a
    double-click on a 3D embed's empty space enters it (`SelectTool::orbiting`); there a
    drag orbits (`Gesture::Orbit`, previewed, one undo step "orbit"; the facet is added on
    the first drag) and the wheel zooms (previewed, committed once it rests, as the
    plot's; scrolling up zooms in); Esc or a press elsewhere leaves. In the page: drag
    yaw 0 → 1.6, pitch 0.57 → 0.17, wheel zoom 1 → 1.82, Cmd+Z puts the zoom back. No
    on-canvas cue shows the embed is entered yet. +100 net.
  - **Item cap:** rasters (64, up to 4096² cells) and 3D lines (2000) sit apart from the
    5000 items. Instanced meshes (thousands of one shape) are not built: no client yet;
    staged as Plan 2 item 9 (§5).
  - **Budget:** about +510 net for the item against +450; over, accepted under the user's
    budget rule.

### BL-7: Formula versus code, written down and enforced

- The rule in [`README.md`](README.md) goes into the agent's prompt (code mode) and
  into [`specs/formula-vm.md`](../specs/formula-vm.md) as the floor's scope.
  **Done 2026-12-09:** `formula-vm.md` §0 (the rule and the audit table); the code-mode
  prompt's FORMULA OR CODE rule (`code-prompt.ts`). The audit's algorithm rows are
  §5 item 11.
- **Audit** the floor's function list (`expr.rs`) against the rule. List every other
  function that exists only so a component avoids code; that list is the input to
  plan 2.
- **Budget:** documentation only.

### BL-9: Presentation defaults that make the good choice the easy one

- **Layout in code mode.** `tx.stack` / `tx.grid` (one-shot Flexbox/Grid containers in
  `iron_document` over `iron_layout`, [`specs/layout-and-tables.md`](../specs/layout-and-tables.md))
  and `ui.stack` / `ui.grid` (for computed scenes) let `tx.place` and code models fill
  their space instead of placing panels by hand.
- **Lightweight annotation parts in the library:**
  - `std:dimension` (a dimension line with its value);
  - `std:callout` (a leader and a note, anchored to an item);
  - `std:band` (a reference envelope or limit band);
  - `std:legend`.

  Keep these minimal in Plan 1 (all four can go in a plot's `overlay` slot from `BL-3` or
  a figure); only expand the set if Round 2 shows agents still hand-drawing annotations.
- **3D embed defaults:**
  - a camera that frames its content;
  - key and fill lights;
  - a ground grid;
  - a size proportionate to the 2D views;
  - camera presets on the embed's view port.
- **Agent prompt.** One short "explaining a result" idiom: a headline readout, a
  reference value, units, and one colour rule shared by diagram, legend and readout.
  Both judges named that as what the best screens did.
- **Deletes:** the hand-placed absolute coordinates in the prompt's examples.
- **Budget:** +350 net lines.
- **Built 2026-12-09** (about +265 net).
  - **Layout:** `tx.stack(parent, { dir, gap, pad, align, w, h })` and
    `tx.grid(parent, { columns, gap, w })` make a group with the existing `layout` facet,
    and what is placed in it is laid out (its x, y ignored). `place`/`embed` take
    `fill` (`layout_item.w`/`h`), so a plot shares a fixed width's room. Two engine
    changes: `place` accepts `layout_item.*` (`compose.rs`), and a placed part or
    embed with a box lays out and fills as a rect (`layout.rs`). Found on the way: the
    plot's axis titles were 240 px boxes, so a short plot's rotated y title overhung
    its frame and a layout placed it 33 px low; they are now as long as the area.
    `ui.stack`/`ui.grid` in a code model's SDK return item positions and cells.
  - **Parts:** `std:dimension`, `std:callout`, `std:band`, `std:legend`; `std:readout`
    gains `label`, `size` (body or headline), `color` and `reference` /
    `reference_label`. The plot has no `overlay` slot yet, so they sit beside or over
    it, not inside.
  - **3D:** embeds already framed their content and had key and fill lights; the
    ground is now ruled every unit (every fifth darker), `tx.embed` defaults to
    480 × 360 and takes `view` (`iso`, `front`, `side`, `top`: the orbit's start).
  - **Prompt:** IDIOM 1 places into a stack; a new IDIOM 2, explaining a result: one
    headline readout with its unit against a reference, and one colour per meaning
    shared by drawing, legend and readout. The library's examples place into a stack
    (a callout and a band mark a spot, so they keep x, y).
  - Tests: `library::a_stack_lays_out_placed_parts_and_a_plot_fills_the_room_left`,
    `library::annotation_parts_place_and_draw`; in the page, a two-column result screen
    built with no hand-placed coordinates but the stacks'.

### BL-8: Re-run and red-team again (exit)

- Re-run Tasks 1–4 on both arms with the same model and effort, plus blind judging.
- Fix the harness's known weak spots first: name matching, and pixel noise (already
  fixed).
- Add one new red-team task that leans on composition: a component of components
  where a kernel reads another kernel's output. That task seeds plan 2.
- Record the results here and in the roadmap.

**Done 2026-12-09** ([`round-2/`](round-2/README.md)):
- **The exit is partly met:**
  - functional checks: met (Iron 44/46, HTML 37/41);
  - typed RPCs: met;
  - no plot-only floor functions: met;
  - cost on Task 4: met (0.90×);
  - cost on Task 3: a tie, at 1.09×, inside the ±20% noise.
- **Blind visual parity was missed, by more than in round 1:** HTML won 21 of 22
  judgments. The judges blamed:
  - `BL-9`'s ruled 3D ground and grey falloff, which they read as viewport defaults;
  - small 3D framing;
  - sparse plot ticks;
  - text collisions nothing in Iron prevents.
- **Task 5 (composition) showed code mode cannot define a component.** The agent
  hand-copied four code models per cascade: 1.44× cost and 5.3× tokens. Kernels reading
  kernels worked.
- **The round found and fixed a product bug:** a button could not reset overrides a drag
  had stored as a formula (`Store::fire_at`).
- **Harness fixes:**
  - one visible-and-on-top button finder;
  - labels matched on Arm B;
  - slider tracks taken from drawn bounds;
  - text nodes joined with spaces;
  - only a page's own overrides checked;
  - per-turn cost kept as `sessionCostUsd`.

  Still open: the red-X focus click becomes a pen point.

The losses feed [`plan-2.md`](plan-2.md).

## 3. Order and dependencies

1. **`BL-10` first** (scoped TS DOM, spatial, provenance, `tx_apply`, `settled`,
   `scene.ts` key-stability fix). `BL-1`, `BL-5`, and `BL-9` all build on `code-tools.ts`,
   so landing `BL-10` first avoids writing throwaway `<edit>` XML or `host.save()` glue
   and removes the 15k-node scaling wall up front.
2. **`BL-2` (types), then `BL-1` (library and generated APIs).** `BL-1`'s generator needs
   the structured types to produce a usable API, and `tx.place` lowers directly through
   `BL-10`'s `tx_apply`.
3. **`BL-4` (runtime), then `BL-3` (plot pilot), then `BL-11` (same-frame kernel
   answers).** The plot is the runtime's first real client; `BL-11` removes the lag it
   showed, before `BL-5` builds interaction on kernel-drawn items.
4. **Then, one at a time** (revised 2026-12-09; these were "in parallel", but items are
   built one at a time):
   1. ~~`BL-11` step 3~~ (done 2026-12-09; step 4 is staged for Plan 2, §5 item 4).
   2. ~~`BL-3` follow-up 1: one bad input blanks the plot~~ (done 2026-12-09).
   3. ~~`BL-5`~~ (done 2026-12-09; event out ports staged for Plan 2).
   4. ~~`BL-6`~~ (done 2026-12-09; instanced meshes staged for Plan 2).
   5. ~~`BL-3` follow-ups 2–5~~: scales, heatmap, kernel parts through overrides, the
      library preview (done 2026-12-09; image staged for Plan 2).
   6. ~~`BL-9`~~ (done 2026-12-09).
   7. ~~`BL-7`~~ (done 2026-12-09).
5. **`BL-8` last** (re-run Tasks 1–4 + 1 new composition task + blind visual judging);
   check in with the user before it starts. Done 2026-12-09.

Expected net change: under +2,000 lines for the whole plan once `BL-3`'s deletions land
(`BL-10`'s +450 is offset in Plan 2 when the legacy XML agent path is deleted after
`BL-8` passes).

**Execution discipline:**
- Build **one `BL-*` item at a time** in the order above, verifying each with Rust/JS
  tests and the `run-iron` smoke before moving on.
- Breaking changes and schema bumps are welcome (`AGENTS.md`): never add
  backwards-compatibility shims or migrations, and delete the replaced code in the same
  change.
- **Stop and check in** if any item exceeds its net-LOC budget, if `BL-3` doesn't come
  out net negative, or before running long (>1 min) steps such as the full smoke or
  `BL-8`'s Round 2 benchmark.

## 4. Open questions

- ~~Can trusted kernels run synchronously in the frame?~~ **Answered:** a kernel run
  is 0.06–1.5 ms (`BL-3`); synchronous is not needed, a bounded wait in the frame is
  (`BL-11`).
- ~~Where kernel source lives?~~ **Answered by `BL-3`:** with the definition in the
  document (`std/plot.js` copied in when the definition is), run in the sandbox.
- **Which std components follow the plot** in plan 2 (slider, readout, table), and
  whether `std/*.xml` component shells stay as tiny pure-Rust fixtures or move to TS
  `defineComponent` data literals once the legacy XML agent path is deleted.
- **The scope of generated APIs:** whether `describe` should also expose a
  definition's internal keyed parts (matplotlib-style "artists") for overrides, or
  only its ports.

## 5. Staged for Plan 2 (explicitly out of scope for Plan 1)

**Superseded by [`plan-2.md`](plan-2.md)** (2026-12-09), whose §5 gives each item below its disposition.

Keep Plan 1 focused on passing `BL-8` without scope creep. The following work follows
immediately once `BL-8` exits:

1. **Legacy XML deletion pass (large net-negative LOC):** retire legacy XML agent mode
   and delete `manifest.ts` (~857 LOC), `reply.rs` (~440 LOC), `view.rs` XML agent views
   (~661 LOC), and `<edit>` XML agent parsing in `edit.rs` (~1,201 LOC); settle whether
   `std/*.xml` shells stay as tiny Rust fixtures or move to TS `defineComponent` data
   literals.
2. **Typed protocol codegen & sandboxed `iron_run` worker:** upgrade
   [`scripts/generate-ui-protocol.py`](../../scripts/generate-ui-protocol.py) (or adopt
   `ts-rs`/`specta`) so RPC DTOs and `iron.d.ts` facet types are generated from Rust with
   zero drift, and move `iron_run` off the page main thread (`new AsyncFunction` in
   `code-tools.ts` currently has `window` access) into an isolated worker.
3. **First-class MCP server:** promote
   [`.claude/skills/run-iron/code-bench/mcp-server.ts`](../../.claude/skills/run-iron/code-bench/mcp-server.ts)
   into a supported Iron feature so external agents (Claude Code, Codex, Antigravity) can
   drive Iron alongside local files and Python/CAD tools.
4. **Native Tauri loopback WebSocket transport:** microbenchmark a `TCP_NODELAY` binary
   loopback WebSocket against Tauri Channels on macOS WKWebView; migrate native
   `CodeModel` and engine RPC traffic off WKWebView's UI main thread (decommissioning
   Tauri Channels for engine traffic if faster/lower-jitter).
   **Kernel round trip** (from `BL-11` step 4): measure engine → webview code worker →
   engine against the per-frame wait budget (`kernel-latency.ts`). If it doesn't fit,
   run kernels in-process on the native engine's side with an embedded JS engine
   (JavaScriptCore first, after checking its JIT under the hardened runtime; V8 the
   heavier option; QuickJS likely too slow) so native reaches zero added frames too.
5. **More std components as shell plus kernel** (§4's open question): which follow the
   plot (slider, readout, table), decided from `BL-8`.
6. **Kernel runtime, the rest of `BL-4`:** a worker pool; the capability object
   (`@frame`, `@theme`, `@units` contexts, `emit`, actions); compiling per definition;
   state snapshots into the document on request; and the "solve" tier (long jobs with
   progress, Python through Pyodide or a native process).
7. **Optional narrow TSX A/B test:** only if Round 2 (`BL-8`) shows genuine nesting
   friction with `ui.stack` / `ui.grid`, run a precompiled TSX vs. `ui.*` A/B on the
   exact same scene schema.
8. **Event out ports (from `BL-5`):** `clicked`, `picked(series, i)`, `cursor_moved(x)` as
   out ports of kind `event` that another node's `on` handler listens to, so a plot can
   report a picked point to a code model's action. `BL-5` built the actions and their
   callers (a button, a stroke) but no routing between components; the first client
   that needs it (a plot pick driving a model) decides its shape.
9. **Instanced meshes (from `BL-6`):** a code model's thousands of one shape (particles,
   a crystal lattice) drawn as one instanced mesh, apart from the 5000-item cap, as
   rasters and 3D lines already are. No client yet.
10. **Colour images in a raster (from `BL-3` follow-up 3):** RGB(A) cells, so a plot or a
    code model can show a photo or a rendered image, not only values through a colour
    map. No client yet.

11. **Delete the floor functions that avoid code (from `BL-7`):** the audit in
    [`specs/formula-vm.md`](../specs/formula-vm.md) §0 lists them by family. Go
    outright, with no uses: `fold` `any` `all` `zip` `enumerate` `slice` `reverse`
    `fill` `flatten` `minimize` `maximize` `solve_root` `argmin` `argmax` `min_by`
    `max_by` `find` `sort_by` `unique` `mean` `cumsum` `diff` `dot` `integrate`
    `window` `blur` `grid` `dist_seg` `path_len` `path_at` `path_tangent`. Rewrite
    their users as code first, then delete: `spectrum` (blackbody, interference),
    `sum` and `step` (gallery), `points` and `polygon` (interference, fourier, kepler,
    oscillator), `bezier` `along` `along_band` (`std:signal_fiber`). Keep `range`,
    `series`, `sample`, `interp`, `map`, `filter` and `flat_map` while `std:plot`'s
    shell needs them in the same frame. Other machinery found avoiding code: the
    plot shell's auto range (min and max over every series, mark and line in
    formulas, so its out ports read without the kernel), a candidate for a kernel
    that answers the ranges too.

12. **Components defined in code mode (from `BL-8` Task 5):** the agent could not make
    the RC stage or the cascade reusable, so it copied four code models per cascade by
    hand (1.44× cost, 5.3× tokens). Add `tx.defineComponent`: ports, kernels and child
    parts declared once, placed many times, with per-instance overrides. Composition is
    the boundary Iron is meant to own.
13. **3D presentation defaults (from `BL-8`):** both judges called `BL-9`'s ruled ground
    and grey falloff "viewport defaults" in nearly every 3D pair. Remove the grid by
    default, frame the model to fill the embed (fit on first draw), use a light, plain
    background and keep translucent glass legible.
14. **Text that knows its size (from `BL-8`):** captions collided, readouts were
    clipped and labels piled onto vias in every Iron task. Give scene text a measured
    box the kernel can read, and a label-placement helper (`ui.labels`, avoiding the
    scene's items and each other), so the author can see a collision and avoid it.
15. **Plot ticks on short plots (from `BL-8`):** Task 2's plot showed a single y label.
    Keep at least three ticks per axis whatever the plot's height, and give log axes
    formatted labels (1k, 10k).
