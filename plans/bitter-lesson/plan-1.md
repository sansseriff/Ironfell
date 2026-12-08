# Bitter-lesson plan 1: the component boundary, kernels and the plot pilot

**Status:** Drafted 2026-12-08. Nothing built yet. Crusade rules:
[`README.md`](README.md). Keys: `BL-1`–`BL-9`.

**Evidence:** the code-model benchmark, four tasks, Opus 5.5 at high effort
([`specs/code-model-experiment.md`](../specs/code-model-experiment.md) §7). Per-task
reports are in [`notes/code-model-bench/`](../notes/code-model-bench/). §1 below holds
the blind visual judging of the same runs.

**Goal:** make the component boundary rich enough that agents compose library parts
instead of hand-drawing them, move algorithms out of the reactive floor into kernels
(starting with the plot), and close the interaction gaps the red team found.

**Exit:**
- Re-run Tasks 3 and 4 (the red team), plus Tasks 1 and 2 to catch regressions.
- Iron at ≤ 1.0× Arm A's cost on Tasks 3 and 4.
- Functional checks at parity or better.
- Blind visual judging at parity on finish and on explanatory value.
- No floor function that exists only so the plot can stay pure XML.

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
| 1.5× cache reads on Task 4 | Repeated capture and index round trips, much of it checking hand-drawn axes | `BL-1`, `BL-3`; measure again at exit |

**Blind visual judging**
([`notes/code-model-bench/visual-judging.md`](../notes/code-model-bench/visual-judging.md)).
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

## 2. Items

### BL-1: A component library for the agent, imported on demand

- **Catalogue.** `iron.library.list()` returns each definition's name and one-line
  description, covering `std:*`, the document's own and the user's. The core prompt
  gets one line about it.
- **Describe.** `iron.library.describe(name)` returns a TypeScript section generated
  from the definition's port specs (§3), plus one example. Common ports come first;
  `show="settings"` ports fold into `advanced`.
- **Place.** `tx.place(def, parent, {x, y, w, h, inputs})` places any definition. Each
  input is a constant or `model.out("path")`, which becomes the live binding.
- **Validate.** Inputs are checked against port datatypes, with errors that name the
  port.
- **Also an MCP tool,** `iron_library`, for the benchmark harness.
- **Deletes:** the hand-written `createSlider`, `createButton` and `createClock` helpers
  in `code-tools.ts` and their prompt text. They become `std:slider` (exists), `std:button`
  (new, `BL-5`) and `std:clock` (new), placed through `tx.place`.
- **Budget:** +250 net lines.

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

### BL-3: The plot as shell plus kernel (pilot of component kernels)

**The shell (XML)** keeps what must stay native:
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
  It has no general access to the document.
- **Declared runtime state** (`state: { … }`, reset when named inputs change) lives in
  the worker and never in the document. It is never forced into document storage
  ([`notes/postmortem-universal-patch-algebra.md`](../notes/postmortem-universal-patch-algebra.md)).
  A snapshot is written to the document only on request.
- **Deletes:** the per-request worker hop for chained code models, and the
  `globalThis` workaround pattern from the prompt's examples.
- **Budget:** +400 net lines.
- **Later plans:** a "solve" tier (long jobs with progress, Python through Pyodide or a
  native process) is out of scope here.

### BL-5: Interaction from the red team

- **`std:field`.** A typed text or number field bound to a `let`. Its commit goes
  through the same undo path as a drag. Task 3's prescription table is the test.
- **`std:button` and event ports.**
  - Out ports of kind `event` (`clicked`, `picked(series, i)`, `cursor_moved(x)`).
  - A handler can write a value, step one, or call a code model or kernel **action**
    (`{ model, action, args }`), run once as one undo step.
  - **Deletes:** the counter-bump idiom from the prompt and examples.
- **Pointer events with modifiers and strokes.**
  - A scene item's drag record can declare `stroke: true`, so the whole stroke arrives
    as one action, with modifiers, and commits as one undo step.
  - Task 4's paint and Shift-to-paint are the test.
  - **Deletes:** the drag-handle grid workaround, which isn't Iron code but is the
    pattern the prompt led to.
- **Idempotent creation.** `create*` and `tx.place` take a stable name. A second call
  replaces the first, so re-run turns can't stack duplicates.
- **Redline lifecycle.** `humanDelta` reports redlines, and the agent's prompt says to
  remove them once acted on.
- **Budget:** +400 net lines.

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

### BL-7: Formula versus code, written down and enforced

- The rule in [`README.md`](README.md) goes into the agent's prompt (code mode) and
  into [`specs/formula-vm.md`](../specs/formula-vm.md) as the floor's scope.
- **Audit** the floor's function list (`expr.rs`) against the rule. List every other
  function that exists only so a component avoids code; that list is the input to
  plan 2.
- **Budget:** documentation only.

### BL-9: Presentation defaults that make the good choice the easy one

- **Layout in code mode.** `tx.place` and code-model scenes can target a stack or grid
  (`iron_layout`, [`specs/layout-and-tables.md`](../specs/layout-and-tables.md)), so
  panels fill their space instead of being placed by hand.
- **Annotation parts in the library:**
  - `std:dimension` (a dimension line with its value);
  - `std:callout` (a leader and a note, anchored to an item);
  - `std:band` (a reference envelope or limit band);
  - `std:legend`.

  All four can go in a plot's `overlay` slot (`BL-3`) or a figure.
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

### BL-8: Re-run and red-team again (exit)

- Re-run Tasks 1–4 on both arms with the same model and effort, plus blind judging.
- Fix the harness's known weak spots first: name matching, and pixel noise (already
  fixed).
- Add one new red-team task that leans on composition: a component of components
  where a kernel reads another kernel's output. That task seeds plan 2.
- Record the results here and in the roadmap.

## 3. Order and dependencies

1. `BL-2` (types), then `BL-1` (library and generated APIs). `BL-1`'s generator needs
   the structured types to produce a usable API.
2. `BL-4` (runtime), then `BL-3` (plot pilot). The plot is the runtime's first real
   client.
3. `BL-5`, `BL-6` and `BL-9` in parallel with 2. They touch the SDK and the renderer, not the
   kernel runtime.
4. `BL-7` alongside. `BL-8` last.

Expected net change: under +1,500 lines for the whole plan once `BL-3`'s deletions
land. If `BL-3` doesn't come out net negative, stop and check in.

## 4. Open questions

- **Can trusted kernels run synchronously in the frame?** If yes, there is no lag
  between a drag and kernel output for std components. `BL-3` measures this.
- **Where kernel source lives:** with the definition in the document (sandboxed), or
  in the app bundle for `std:*` (trusted and precompiled).
- **Which std components follow the plot** in plan 2 (slider, readout, table), and
  whether the markup language still has a role beyond being the file format.
- **The scope of generated APIs:** whether `describe` should also expose a
  definition's internal keyed parts (matplotlib-style "artists") for overrides, or
  only its ports.
