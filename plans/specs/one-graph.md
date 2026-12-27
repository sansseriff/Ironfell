# One graph: a direct-wire core in Rust, and signals in JavaScript

**Status:** approved by the user on 23 December 2026, after two council rounds, and being built on `t3/one-graph`. Work keys `OG-0` to `OG-8`, and `OG-9` to `OG-12` approved on 25 December (§6, "The two ends of the graph"), with the tiny engine (`benchmarks/pair/straight.ts`) as north star: as fast as plain JavaScript and HTML, or faster. It replaces the plans in
[model signals](model-signals.md) and [incremental models](incremental-models.md); the measurements in both stand and are not repeated here.

**The user's decisions:** rewrite the reactive core after FSharp.Data.Adaptive (Aardvark), Solid 2 and Jane Street's Incremental. Make signals the way JavaScript models are written. Speed "comparable to or
faster than plain js/html" comes before keeping anything working. Breaking changes are welcome: no old API, file or shim is kept. A panel the user is not using is **completely frozen** while something moves (`OG-8`).

## 1. Do the two fit together?

Yes, because they are the same thing on both sides of a thread. Each half is a graph of cells joined by direct links. Neither compares pictures. They meet in one kind of cell:

> **A model is a cell in the Rust graph.** It reads cells (its inputs) and writes cells (its shapes' leaves and its outputs). It has a height like any other. It happens to run on another thread.

**The settling loop.** Models are run between passes of the graph, not inside one, because a model can add shapes, layout and the solvers settle after a pass, and both can feed a model:

1. Settle everything that is not a model: formulas, layout, solvers, repeats.
2. Send the models that are **ready**: due, and with no model still to answer in this frame among anything they read, directly or through others. A chain of models joined only in JavaScript goes in one message and runs there in order. Quick models go first, by their last
   time, since they share a worker.
3. Apply each answer as it arrives, whole, and **run its readers before that model may be asked again.** Go back to 1.
4. Stop when nothing is due, or the frame's budget is spent. If something is due and nothing is ready, that is an error that names the cells, never a silent stop.

So `A → formula → B` beside `A → B` cannot mix an old value with a new one inside a frame.

**A model slower than the frame** holds nothing up. Once it misses the budget, its last answer counts as settled, and layout, formulas and other models go on with it, for this frame and the next until it answers. The engine does not wait again for a model that missed its last
budget. During a fast drag a reader may therefore show that model's answer of a moment ago beside today's slider, as now. It catches up when the drag pauses.

**One question at a time for each model.** It is not asked again until it answers, and the next run takes the latest inputs. No answer is overtaken, so no answer's changes can be lost behind another's.
- Each message carries a **run number**, and each cell a **generation**, so an answer from before a delete, an undo, a new source or a new worker is recognised and dropped.
- An answer names the runs of the models it was built on. If one of those was dropped or failed, **it is dropped too**, and so on down the chain.
- After a drop the model is wired afresh from the present inputs, and its `ui.state` goes back to what it was at its last accepted answer (JavaScript keeps a copy until the next is accepted. Only a dead worker loses it).
- **An action's `set` is a person's edit, not part of the picture.** It has its own number and its own receipt, is applied once, and survives a picture that was dropped. It is refused only if the document changed under it, and the person is told.

**Late links: how layout and a model feed each other.** 33 demo models give a size, and nine read the size they were given. The size a model *reads* is a link of its own kind: it has no height, "ready" does not look through it, and after layout it makes the model due again if the
size moved by 2 px or more, at most twice for each outside change. The size sent and the size used are both kept, so a small change that was ignored is not forgotten. Any other loop is an error that names its cells.

**Rust orders the models. JavaScript orders what is inside a model.**

```
 slider ─▶ [D] ─▶ (formula) ─▶ ┌ model A ┐ ─▶ [ray 3 · path] ─▶ drawn
                               │ signals │ ─▶ [out rms] ─▶ (formula) ─▶ [label · text] ─▶ drawn
                               └─────────┘        └──────────▶ ┌ model B ┐ ─▶ …
```

What this replaces: `link_batch`, `reconcile_links`, `ask_again`, newest-only dropping, a record per item, and about 14 copying formulas for each shape.

## 2. The Rust core

### 2.1 Cells and links

All cells are in one array. A cell has: its value now, whether it failed and why, its height, its generation, its inputs, its readers, and flags (queued, asleep, changed, maybe, tracked). Links are cell numbers, and each end knows its place in the other's
list, so a link is added or removed in constant time. **Names are for the edges of the system:** a map from (node, path) to cell number is used to create, save, pick, inspect and delete, and never on a link that has not changed. (`deref` finds a cell by name when its target
moves.) A leaf that nothing reads or drives has no cell. It is read from the document.

A formula's compiled program refers to its inputs by position in its own list, so evaluating does no lookups at all.

| Kind of cell | Runs |
|---|---|
| **Source** | never: a slider's value, a clock, a theme colour, a font revision, a structural fact (`structure::Key`) as a counter |
| **Formula** | its program |
| **Rule** | layout, a network, a cluster, a repeat: today's `Native`s. It finds its reads while running and writes several cells. The trait changes to cell handles, for reads and for results |
| **Model** | between passes, on the other thread (§1, §3) |

### 2.2 A pass

1. A change to a source queues its readers in a bucket for their height.
2. Buckets run from low to high. A cell whose new value equals its old one wakes nobody.
3. A budget of runs stops a pass that does not settle, as now.
4. Every cell that changed is added to one list. The page patcher, the panels, the queries and the geometry revisions each read that list from where they left off. (Today four sets: `changes`, `touched`, `woken`, `marked`.) An entry says what moved: the value, the
error or its reason, a mark, or a glide's target. An equal value with a new error still wakes its readers.

What could change is never collected beforehand, and nothing is sorted.

### 2.3 Order when links change

When a cell's links change, its height is worked out again from its inputs, **up or down**, and then its readers' heights, lowest first. (Raising only, as the first draft had it, lets heights climb for ever when two cells keep changing places.) A queued
cell moves to its new bucket. A rule or tracked formula that finds an input not yet settled raises itself and goes back in the queue, as in Aardvark and Solid. Links that have not changed are left alone, as in alien-signals.
**Before a link is made,** if the input is not lower, the cells between are searched for a way back. If there is one it may be a true loop, or only two cells trading places (`a = s ? b : k`, `b = s ? k : a`), so the cell is put off until the rest of the pass has run. It
is tried again whenever any link has gone, in this pass or a later one, and only then fails, with the loop's names. An edit takes away all its old links before it adds new ones.

This was the untested part, and is tested now, on random graphs against working everything out afresh: 2.4 million values with links changed between passes and found during them; 1.6 million more with links that may point anywhere, so that true loops come and go, 762,000 of
them on or behind a loop; and 4,000 flips of two cells that trade places. None wrong.

### 2.4 Several claims on one leaf

The cell keeps **the winning value in place**, and a small side record only if there is more than one claim. The order does not change from today: authored constant or stored solve pose, producers by rank, formula, live solve, drag preview. Overrides in
components are resolved when a copy is made, as now. **One rule is new: on a leaf a model writes, a person's override wins.** A claim beneath is kept up to date, so taking away the top one shows the right value at once.

A rule that reads **beneath its own claim** (layout reads the size an author gave, under the size it set) has a link of its own kind, woken by the lower value even if the winning one is equal. A leaf that glides has two cells, what is shown and where it is
going, because some readers want the second.

### 2.5 Sleeping pages

A cell no visible page or question needs is asleep. It is marked and not run. There are **two marks**, as in Solid: *changed* for a direct reader, *maybe* for those beyond. Each cell is marked once, however long a drag goes on. On waking, a *maybe* cell first
asks its inputs, and runs only if one really changed. *Maybe* becomes *changed* if a direct input changes later. A question about a hidden page that would need a model answers at once with the last value, marked stale; an agent can ask for a read that waits. A sleeping cell that gains a link to a marked one is marked too. Demand stays with owners, as now.

### 2.6 What it must keep

Errors by cell with the last good value kept, "depends on …" messages, `KeepLast` (a solver that did not converge keeps its claims and harms no reader), rules that start from their last answer, side results, previews and solves with separate
lives, temporary pulls, the frame tracer, and reads at any time. A copy of the graph (`scratch`, for planning an edit) never runs a model. Only `graph.rs` and `lib.rs` touch the graph's
insides today (214 functions, 43 fields). `Store`'s surface stays. `Reactive`, `Native`, `Cx` and the evaluator's reads change together.

### 2.7 Repeats

A repeat over a formula's list has a cell for each field of each item that something reads: `item.x` is a cell, not a lookup in a record. When the list changes the repeat matches items by key and sets the fields that differ. This is what Solid's `For` over a store
does, and the only place where Rust matches old with new. A repeat that draws a model gets its keys, order and values from the model, and keeps what it owns now: item scopes, `repeat.omit`, entering and leaving, limits, a cold record of key, name, `meta` and
`drag`.

### 2.8 Panels hold still

**A panel the user is not using does no work while a value is moving, and catches up once when it stops.** This is the user's rule. It holds for panels made of HTML (Layers, Inspector, page settings, Tour) and for those the engine draws (the timeline).

- *Moving* means values that no commit has kept: a drag before release, playback, a running simulation. A commit, an undo, a load or a quarter of a second of stillness ends it.
- *Using* means the panel under the pointer that is down, or the one with the keyboard. Dragging a number in the Inspector keeps the Inspector live, and nothing else.
- Pages are not panels. Two pages that show one value stay linked while it moves, as does a page's frame inside another. The timeline's playhead moves while it plays, and nothing else of the timeline does.
- An agent's reads and `settled` waits are answered always. Nobody sees them, so they are not a panel's.
- The engine keeps one set of what changed while held (`Unsent`, `engine/editor.rs`). It sends no event for a held panel until the hold ends, and the panel asks nothing, so it costs nothing on either thread, and nothing is lost.

Most of today's cost here is HTML panels asking for values each frame, not the timeline: page settings, Layers and the Inspector, 1.4 ms of the doublet's frame with the events that prompt them. The scaling work (#56, #57) already cuts part of it.

**Built (`OG-8`, 23 December).** In all six drags of the demo no panel reads and no `stateChanged` is sent. Engine worker, working time per drawn frame, ms, M5, Chrome 159 at 2×, profiled; "before" is `ccc39148`, so it includes #56 and #57's share:

| | airflow | beam | doublet | filter | solar | Ising |
|---|---:|---:|---:|---:|---:|---:|
| Before | 8.6 | 11.7 | 10.7 | 8.3 | 8.8 | 7.6 |
| After | 7.6 | 11.1 | 10.1 | 7.2 | 7.1 | 6.9 |
| of which panels and their events | 0.80 → 0.01 | 0.41 → 0.01 | 0.72 → 0.16 | 0.76 → 0 | 0.84 → 0 | 0.65 → 0.20 |

The doublet's corrected optics (`OG-0`) also cut its wait for the models from 3.1 to 2.3. The check is `.claude/skills/run-iron/held-panels.mjs`.

## 3. The JavaScript half

### 3.1 What a model looks like

```js
defineModel(({ rx, D, field }, ui) => {                       // runs once
  const trace = ui.derived(() => traceAll(rx(), D(), field()));
  const spot  = ui.derived(() => spotSize(trace()));
  return {
    outputs: { rms: () => spot().rms },
    actions: { focus: () => ({ set: { back: bestFocus(trace()) } }) },
    scene: [
      ui.rect({ key: 'card', x: 32, y: 572, width: 350, height: 396, fill: '@surface' }),
      ui.text({ key: 'rms', x: 1000, y: 160, content: () => spot().rms.toFixed(1) }),
      ui.each(() => trace().rays, r => r.key, ray => ui.polyline({ stroke: '@line-d', points: () => toPage(ray().points) })),
      ui.when(() => trace().lost > 0, () => ui.text({ key: 'lost', x: 56, y: 492, content: () => `${trace().lost} rays miss` })),
    ],
  };
});
```

| | |
|---|---|
| `D()`, `ui.size()` | an input, or the box layout gave it, as a signal |
| `ui.derived(f)` | a value worked out from others, kept until one changes |
| `ui.state(v)` | the model's own signal, written by actions and by `ui.tick(dt => …)` |
| a property given as a function | live. Given as a value, constant. A callback, such as a plot's `format`, is listed as one and never live |
| `ui.each`, `ui.when` | lists matched by key, optional parts |
| `ui.buffer(array)` | numbers changed in place and marked changed: meshes, grids, point clouds |
| `ui.plot`, `ui.lathe`, components | take functions for any property, and return live parts. `plot.X` and `plot.Y` follow the plot's range |

- **The signals are a library:** alien-signals 3.2.1 (MIT, 47 kB unpacked), not our own. Ours had three faults in one day. The doublet's six programs on it gave 18,274 of 18,274 shapes as today. **It is wrapped, not used bare:** a function that throws in it can stop
  itself and others from ever running again. Ours keeps a failure as a value and throws it where it is read, and no effect lets one escape. A failure stands until that item runs well or is removed, and a model publishes only when none stands.
  Tested: the failing readers recover, and the rest never notice.
- **Each item is one effect.** It runs its live properties, normalises that item, and writes the leaves that differ from its last write. A model writes no bounds; the engine works those out.
- **Between models** an output is a signal in JavaScript, let through when Rust says the reader may run. It crosses to Rust only if a cell there reads it.

### 3.2 Mistakes that would be silent

Setup-once has known traps. Each must be loud: an input used without `()` throws. A signal read during setup throws, unless in `ui.untrack`. A key given as a function throws. (`if (D)` cannot be caught this way.) **And `iron.verify()` drags every input, then compares the live picture, outputs and drags
with a model wired afresh** from the same inputs, clock and `ui.state`. Any property that froze, or an array changed in place without a mark, shows up as "`rms.content` stayed at 12.1; it should be 13.4: the function reads `D` outside". This one check catches the whole family. A model that uses
unseeded randomness is reported as one that cannot be checked.

### 3.3 The crossing

One batch each way, as bytes, in shared memory. To JavaScript: `{ run: [model, run number…], set: [input, value…], act: [action…] }`. **Actions are a queue: in order, each once, never
merged,** since a brush needs every point. Clock time is merged into one step with a ceiling, so that a slow simulation falls behind the clock and is not taken for a hung one. Back: for each model, `[cell number, kind, length, bytes]…`, with `create`, `remove` and `order` first. Leaves are named once, when an item is made.
Numbers and columns are raw, text is UTF-8. The native host carries the same bytes. Today it never waits for a model
(`collect` returns nothing), so its picture is a frame late. It needs a path for bytes that can be waited on, and its speed is not known.

- **A model's part is applied whole or not at all.** If its program throws, its writes are dropped, its cell fails with the reason, and the last good picture stays. The items that had not been sent are sent with the next success.
- **A new worker** (a crash, or a run over 250 ms) wires every model again from the present inputs. The model that hung is set aside with an error. `ui.state` starts again, as state does now.
- **The tracer and agents** can ask a model for its signals by name: what ran, how often, how long.

## 4. What has been measured

M5, headless Chrome 159, frame pace unless said, ms. Scripts in `.agents/bench/model-signals/`.

| | Iron now | This design, throwaway | Plain JavaScript |
|---|---:|---:|---:|
| 1,000 formulas read one value | 2.5–3.4 | **0.54** | 0.29 (alien-signals) |
| A chain of 100 | 0.46 | **0.06** | 0.04 |
| Add and remove a shape of 13 formulas, among 168,000 cells | not measured | 0.09 | |
| The doublet's real batch, 132 writes, 68 kB: pack / copy, decode, store and run formulas | about 6.9 for the same work | **0.15 / 0.16** | |
| 3,200 shapes, 1 moving: the program's side | 3.2 (building and comparing) | 0.005, hot loop | 0.2, Svelte with fine-grained state (3.5 over fresh rows) |
| the same, the whole page | not measured | not measured | 3.3 with fine-grained state, 5.1 over fresh rows |
| The doublet's programs and the graph, input to settled: on their own thread / on the engine's | | **4.0 / 3.9**, and 3.8 / 3.5 with the optics corrected | |

The Rust throwaway uses Iron's own values and formula evaluator, in WebAssembly. **It has none of §2.4 to §2.7.** Those will cost something, and `OG-1` finds out what. Iron's 2.5 goes through
`Store::preview` and its settling, and the prototype's 0.54 does not. The runs of the doublet leave out shapes that come and go, and
their drags.

## 5. What to expect

The doublet, ms per drawn frame. "After" is an estimate, and the parts are rounded.

| | Now | After | A plain page |
|---|---:|---:|---:|
| The model's own code | 1.7 | 1.7 | 1.7 |
| Rays traced for nothing | 0.9 | 0 | 0 |
| Requests, packing, unpacking | 3.4 | 0.3 | 0 |
| Formulas, repeats, queries | 3.5 | 0.3 | 0 |
| Drawing | 2.9 | 1.5–2 | 1.6 |
| Panels and the editor | 1.4 | about 0.9, less with `OG-8` | 0 |
| Claims, previews, layout, sleeping: not in the prototype | | 0–2 | |
| **In all** | **13.7** | **5–7** | **3.3**, measured with the corrected optics |

**So on a page where everything moves, Iron ends 1.5 to 3.5 ms behind,** at about half of today's cost or less. What is left is the panels and the editor (0.9), the crossing and the graph (0.6), a little drawing, and what is not known.

**Times at frame pace are not amounts of work.** The doublet's corrected programs take 0.8 ms back to back, 1.4 once a frame after 4 ms of other work, and 3 to 4 once a frame from rest. It is the same on a page's main thread and in a worker, so a worker is not slower, as an earlier note supposed. A slower clock and cold caches
both fit; the cause is not confirmed. Two results follow. A bench that does little else each frame (§4's 4.0 and 3.9) reads high, and council's forecast of 6 to 7, built on it, is the cautious end. And halving the work does not halve the time. `OG-0` must record work (counters, and time back to back) beside time at frame pace.

On a large page where little moves,
the page's own code costs next to nothing on either side, and what is left is painting. Chrome takes 3.3 to move one of 3,200 SVG shapes. Iron redraws only what moved, so it can be ahead, but that has not been measured. `OG-0` measures it.

## 6. Building it

| Step | What | Done when | Net lines |
|---|---|---|---:|
| `OG-0` | Exact counters, a trace of single frames from input to present, and plain pages as controls with the same optics: the doublet, and 3,200 shapes with 1 moving in fine-grained Svelte and in WebGL. The doublet's optics corrected | They run on today's engine and record its failures | +450 |
| `OG-1` | **The core** (§2.1 to 2.6). Two whole stores, old and new, on the same scripts in the differential harness. Today's graph tests first, then links that change, true loops, late links, sleeping. Then the old is deleted | 1,000 formulas on one value, by `Store::preview`, with a claim, a glide and a sleeping page present: at most 1 ms. No name looked up on a link that did not change. A shape added among 3,000 or 30,000: the same cost. Every test, 10,000 random scripts and the smoke agree. No demo slower | −500 |
| `OG-2` | **The API, tried by agents,** in the JavaScript prototype, with no change to Iron. All of §3.1 and 3.2, the prompt, three worked examples. The models with state, steps, plots and rasters converted (`#6I`, `#5b`, `#96`). 30 unfamiliar tasks by fresh agents, against `run()` today | Right at the first try as often as `run()`, and nothing wrong that the check did not say. If not, change the API and try again | +400, outside the engine |
| `OG-3` | **The model cell on the web** (§1, §3.3), with repeats (§2.7), overrides, outputs, actions, sleeping, recovery. The doublet, filter, heatsink and Ising run on it, on a branch. Schema bump | Doublet at most 8.5 ms with its old drawing. The random history test passes: slow, hung and failing models, a node deleted or undone while its answer travels, a chain whose first answer is refused, an action whose picture is dropped, a slow model through a long drag, hide and show, overrides, omissions, `A → formula → B` beside `A → B`, and the size loop | +1,100 |
| `OG-4` | **The same on native,** with a path for bytes that can be waited on. First show that an answer can arrive while the app's main thread waits | The same tests there. Its latency is measured and reported | +250 |
| `OG-5` | **Move everything.** 43 demo models, the library, plots. Delete `run() → scene`, the scene records and their templates, `query.value` for code, `answers.rs`, `columns.ts`, most of `query.rs` | None of the old path left. All six drags at least a third below today | −1,400 |
| `OG-6` | **Drawing:** kept glyph triangles, strokes straight to triangles, reused buffers, the beam's layout | Doublet's drawing at most 2 ms, pixels equal | +400 |
| `OG-8` | **Panels hold still** (§2.8) | In a drag on a page, with the Inspector, Layers, Tour, timeline and page settings open: no read, no event and no redraw for any of them, and after release each equals a freshly opened one. The panel in use follows every frame | +150 |
| `OG-7` | Measure against the controls. Decide what is next | §5, before and after | 0 |

`OG-1`, `OG-2`, `OG-6` and `OG-8` do not depend on each other. `OG-3` needs the first two. The branch starts from the document-size work (#56 and #57), whose `stale_inputs` walks today's cells and must be rewritten with them. The line counts are guesses that say where to stop
and ask: past one by 300, at +1,500 in all before `OG-5` has deleted, or at the first second copy of the truth.

### `OG-1` as built (23 December)

`core/iron_document/src/graph.rs`: cells in one array, joined by numbered links that know their place at both ends, with stored heights. The old graph is gone.

| | Before | After |
|---|---:|---:|
| 1,000 formulas on one value, `Store::preview`, once a frame | 2.5 to 3.4 ms | 0.87 ms |
| The same, over and over | 0.70 ms | 0.14 ms |
| A chain of 100, once a frame | 0.46 ms | 0.13 ms |
| 1,000 formulas beside a layout's claim, a glide under way and a hidden page of 1,000 more | not measured | 0.91 to 0.96 ms |
| One shape added and removed among 300, 3,000 or 30,000, once a frame | not measured | 0.3 ms at each size |

Wasm, release, Chrome 159, M5. The demo's six drags, engine worker's working time per drawn frame, ms, two runs of each in alternation, at 2×:

| | airflow | beam | doublet | filter | solar | Ising |
|---|---:|---:|---:|---:|---:|---:|
| Old graph | 7.6 | 10.9 | 10.0 | 7.3 | 7.5 | 6.9 |
| New graph | 6.4 | 7.6 | 7.8 | 6.5 | 6.6 | 5.8 |

- **Agreement.** Every test passes, plain, `differential`, `structure-oracle` and `work`, as do 10,000 random scripts against a rebuilt graph, and the smoke. Old and new were also run side by side on 10,000 other scripts (about 405,000 steps). An audit of the graph after each step (`Reactive::audit`: links, heights, values, loops) found nothing.
- **Where they differ, by intent.** A loop is reported at once. Some sessions where the old graph gave up ("did not settle") settle. A layout on a loop is retried with fresh inputs where the old one read out-of-date ones on hidden pages. Seed 634 of the observing test, a known failure, passes. Seed 879 fails in both graphs: a hidden page's repeat keeps its old items until it is shown, so an edit naming an item differs.
- **Names.** (Corrected 25 December: which formulas to run is found without names, but a formula that runs still finds each input's cell by its leaf, `evaluate`. `OG-10`.) A formula never looks up a name for a link that did not change. A rule (layout, a solver) is Rust code that asks for leaves by name, so it still finds each one by name.
- **Lines: +167, not −500.** The estimate was wrong: links, heights and waking are shorter, but loops that come and go, claims changing hands and sleeping need their own code, and the audit adds 68. This is past the stop-and-ask line in the table above.

### `OG-2`, first half: the prototype (23 December)

The API runs, outside the engine. Nothing in the app imports it. The trial by agents has not been run.

- **`src-ui/model/live.ts`:** all of §3.1 on alien-signals 3.2.1, with today's `normaliseScene` for each item. `live-check.ts` is §3.2's check. `live-prompt.ts` is what an agent reads, with three worked examples.
- **The three hard models are converted** (`tests/fixtures/live/`): Ising (`#6I`), planner (`#5b`), trade-off (`#96`). Each equals its `run()` original in every field, order and output through 60 random steps of inputs, strokes and clock ticks.
- **Mistakes are loud:** 19 kinds throw with the fix in the message. For the silent ones, one signal read at a time was frozen in the three models, 180 in all. 46 of them ever show in a long random session, and the check finds all 46. It says nothing of the sound models.
- **Speed:** the doublet's six programs take 0.94 ms back to back in Chrome, against 0.91 for the bare prototype of §4, same shapes and signals. (§4's 0.8 was measured on another run.)
- **Decided while building:** `ui.state(() => …)` starts again when a signal it reads changes, which replaces `resetOn`. During a stroke an action sees the inputs as they were before it. `ui.buffer` is changed through `.edit`, so there is no mark to forget. `ui.tick` takes `{ while }`. Inside a function `ui.plot`, `ui.labels` and `ui.lathe` give plain values; in setup, with functions for options, they follow.
- **Known gaps:** a mesh that only turns has its constant geometry copied again, as today. Nothing yet joins models in JavaScript or packs bytes; both are `OG-3`.
- **Lines:** about 570 for the runtime and check, 140 of instructions, 200 of tests, and 407 of converted models that replace 408. The estimate was +400.

**The trial is built, not run** (deleted after `OG-5`; it is at `ef53f49d`). 30 tasks unlike the demo and the examples, each with a reference in both styles. An agent has no tools: it gets the instructions, the same three examples in its style and the task, answers with a source, and hears only what Iron would say (`run`: whether it throws; signals: the check too), up to three rounds. A hidden session of 240 random steps, in inputs, strokes, presses, clock and box size, compares it with the reference in what the task names.

- `bun trial.ts --agent ref` is free: 30 of 30 in both styles. Leaving out any item a task names is noticed (`tests/signal-trial.test.ts`). An agent's code runs where it can write no file, reach no network and start nothing.
- `--agent claude` says what it would run, and runs it only with `--go`.
- **Building it mended the check.** It never shortened, reordered or emptied a list, so it found 88 of the 136 freezes that show in the 30 references. It now finds 132 of 137. What is left is mostly state that should have started again when an input changed, which it cannot know.
- **The signal arm hears more than the run arm,** by design: the check is part of the API. "Right at the first try" is before any of it.

**The trial (23 December).** Opus 5.6, high effort, 60 runs, $2.47 in all.

| | `run()` | signals |
|---|---:|---:|
| Right at the first try | 30 of 30 | 30 of 30 |
| Wrong, and nothing told it so | 0 | 0 |
| Tokens written, a run | 1,199 | 1,067 |

**The step's condition holds.** Three limits: both arms are at the ceiling, so it shows that signals are no worse on models of this size, not that they are better. It is one model of one maker. No answer needed `ui.buffer`, and none used `ui.untrack`.

The first scoring said 25 and 26. All nine misses were the scoring's or the brief's: a circle's outline taken off its radius, rounding that added up, and three things a brief left open and the reference had fixed. Each was read before the scoring was changed, the change holds for both styles, and the answers were scored again as they were (`--rescore`).

### `OG-3`, first half: the doublet runs on it (23 December)

A document's model can be `code:live` (`code:js` since `OG-5`): a program written with signals. The demo itself is unchanged; the check and the bench put the six converted models in.

| Doublet, dragging a rim, ms a drawn frame, 2× | Today's models | Live |
|---|---:|---:|
| Engine, all of it | 9.7 | **6.15** |
| its own work | 7.5 | **4.45** |
| waiting for the models | 2.2 | 1.7 |
| telling the models | 1.4 | 0.06 |
| reading what they say | 1.3 | under 0.3 |
| formulas and repeats | 1.0 | 0.7 |
| drawing | 2.9 | 3.0 |

Three quiet runs of the live side: 6.12, 6.21, 6.15. The step's limit was 8.5. **Two thirds of what is left of the engine's own work is drawing,** which is `OG-6`.

- **What crosses.** A model is told the inputs that changed. One that reads another's outputs reads them in the worker (`links`), so they never cross. It answers with the items and fields that changed, as bytes (`pack.ts`, `query/live.rs`), for every model a change reached, asked or not.
- **Smaller than §3.3.** The repeat and its template stay, and `query.value` still holds the picture, patched in place, with untouched items the same objects. Undo, overrides, hiding and selection work as they did, unwritten. The model cell in the graph may not be needed.
- **A formula hears only of the fields it reads** (`#4.value.x`). Worth 0.1 ms on the doublet. It is in the graph for everyone.
- **Outputs** are sent if something in the document reads them, and otherwise once, 0.1 s after the last change, or to whoever asks.
- **One run is out at a time.** What is asked meanwhile goes in the next: the newest inputs, every action. An answer is never dropped, since the next builds on it.
- **A model that never ends** is stopped after 250 ms in one function, named, and the others are told everything again in a new worker. Its last picture stands. A long run of short functions is left alone.
- **A hidden page's models are let go,** keeping their state, and set up again when an input has moved.
- **Found on the way:** a page made anew while its fine picture was being drawn tile by tile could draw wrongly or panic (`Scene::reset`), in the drawing work this branch stands on. Fixed, with a test.
- **Checked:** the six models equal their originals field by field through random edits and strokes. `live-models.mjs` finds the same pixels as today's models at rest, in a drag, after an undo, a native drag, a hidden page and a button, at 1× and 2×.
- **Lines:** about +1,150 without tests and converted models, against +1,100. Nothing is deleted before `OG-5`.

**Not done then:** `ui.tick`, the other pages and the long random history test, which are the second half, and warnings, the opt-in model trace, and one slow model holding up the others in its run. Native came with `OG-4`.

### `OG-3`, second half: five more pages, and time (23 December)

The heatsink, beam, filter, solar and Ising pages have live models too: 29 more, 35 in all. `demo.json` has had them since `OG-4`.

| Engine, ms a drawn frame, 2×, two runs of each in turn | airflow | beam | doublet | filter | solar | Ising |
|---|---:|---:|---:|---:|---:|---:|
| Today's models, all of it | 7.8 | 7.6 | 8.85 | 7.0 | 7.8 | 4.9 |
| Live, all of it | **4.7** | **5.4** | **5.1** | **3.6** | **5.5** | **3.5** |
| Its own work, today's | 5.25 | 6.6 | 6.6 | 5.4 | 5.2 | 3.2 |
| Its own work, live | 3.5 | 4.35 | 3.35 | 2.9 | 4.15 | 2.1 |

**The filter and solar also draw half as often,** 57 and 29 times in a drag, from 112 and 58. One step of the drag used to come in two answers, the page's and then the simulation's.

- **Time.** An answer says whether the model's `ui.tick` runs. If so the engine gives it the seconds since the last frame, once a frame, with whatever input changed. A model that is not done gets one longer step, and a hidden one none.
- **Found on the way, in the engine as it is:** a shape that changed in the same edit that rearranged its list could keep its old drawing until the page was drawn anew. The solar page showed it, on letting go: a new axis, and curves on the old one. Any list could. Fixed, with a test of random edits to a list of 400.
- **Letting go set the page's model up twice,** once without its links, since the release was asked for without them. A live ask now works out its own links.
- **Checked:** each model equals its original through random inputs and strokes. The models of all the pages but Ising's together, told what a person does in any order, some of them left and shown again, end as fresh ones do. In the app `live-models.mjs` finds the same pictures in a drag, let go and undone, at 1× and 2×, but for a pixel of the heatsink one shade off. Ising runs, pauses, is painted, and gets no time when hidden. Its lattice is not today's flip for flip, since time comes at other moments.
- **Lines:** +67 without tests and converted models, so the step is at about +1,220 against +1,100.

**Not done:** warnings, the opt-in model trace, and one slow model still holds up the others in its run.

### `OG-6`, first part: letters are cut once (23 December)

What a drag cuts into triangles was timed by kind of shape first. In four of the five demos read, **text is 63 to 92% of it** (Ising 32%, where long curves are 64%; solar gave no reading). Circles and rounded rectangles are about 0.05 ms, so drawing them as instances is dropped from this step.

A text now says which outlines it is made of (`SharedPath`, `iron_text::Letters`). The renderer keeps each as triangles, by outline, size and slant, and places them. A translucent text is still cut whole, since letters that touch would show twice.

| Engine's own work, ms a drawn frame, 2×, the doublet on live models | airflow | beam | doublet | filter | solar | Ising |
|---|---:|---:|---:|---:|---:|---:|
| Before | 6.3 | 7.5 | 4.7 | 6.4 | 6.3 | 5.7 |
| After | 5.35 | 6.6 | 3.95 | 5.25 | 5.05 | 5.4 |
| of which cutting, before and after | 1.21, 0.25 | 0.76, 0.13 | 1.07, 0.44 | 1.06, 0.26 | 1.80, 0.64 | 0.96, 0.67 |

Two runs of each, in alternation. Of five demo pages that hold still, two differ, by one pixel each and 4 in 255. The doublet's drawing is 2.4 ms, and the aim is 2.

### `OG-6`, second part: lines are cut along their length (23 December)

A stroke was outlined and the outline then solved for triangles. A line of straight pieces (rays, axes, dashes, plot curves) now gives its triangles directly: two a piece, and its joins and caps (`core/render/strip.rs`). A see-through line must cover no place twice, so it takes this way only if it never turns back and its turns have room; see-through dashes only if the line is straight. Those left over, and paths with curves, are outlined as before.

| Cutting, ms a drawn frame, two runs of each | airflow | beam | doublet | filter | solar | Ising |
|---|---:|---:|---:|---:|---:|---:|
| Before | 0.27 | 0.12 | 0.43 | 0.27 | 0.66 | 0.64 |
| After | 0.14 | 0.08 | 0.21 | 0.14 | 0.27 | 0.08 |
| Engine's own work, before and after | 5.3, 5.2 | 6.65, 6.55 | 3.95, 3.75 | 5.3, 5.2 | 5.2, 4.9 | 5.25, 4.7 |

Solar's own work varied by 0.7 ms between runs, so read its row by the cutting. 6,000 random lines are held against the definition of a stroke, and seven kinds of line against an exact renderer, where they come as near as their outlines do. On the demo pages edges differ by at most 21 in 255, but for five pixels of Ising's trace (52).

The doublet's drawing is now 2.2 ms, and the aim is 2.

### `OG-6`, third part: memory is used again (23 December)

**The engine's memory grew through a drag:** on the doublet from 47 to 171 MB in 20 seconds, and on. It was the cache of laid-out texts, up to 4,096 of them at about 30 KB, which took one more for every new number a label showed. It now keeps those asked for lately (at most 1,024) and those in use, and a text of one colour holds its outline once. The doublet settles at 58 MB and Ising at 51.

A frame of the doublet made 146 buffers and 25 textures and threw them away. Meshes now take their buffer from a pool (`core/render/pool.rs`), which gives one out again only after what was drawn with it has been submitted. The targets for parts of a page outlive a drag's trims, and go when the page rests. That leaves 2 buffers and 10 textures (the layers of see-through groups).

| ms a drawn frame, two runs of each | airflow | beam | doublet | filter | solar | Ising |
|---|---:|---:|---:|---:|---:|---:|
| Composing and sending, before | 0.53 | 0.55 | 0.87 | 0.53 | 0.52 | 0.33 |
| After | 0.48 | 0.43 | 0.59 | 0.44 | 0.53 | 0.33 |
| Engine's own work, before and after | 5.1, 5.0 | 6.6, 6.4 | 3.7, 3.3 | 5.3, 5.2 | 5.3, 5.45 | 4.7, 4.55 |

The pictures are the same to the pixel, still and after a drag. **The doublet's drawing is 1.8 ms, within the aim of 2.**

### `OG-6`, fourth part: an image changes in place (23 December)

Ising's 1.6 ms of reading was not slow lookup. **An image whose pixels changed made the engine read its whole page again,** every shape, each frame. It now takes the way every other change does: its pixels go into the texture that is there, and only where it lies is drawn again. No drag of the six demos reads a whole page any more.

| Ising, ms a drawn frame, two runs of each | before | after |
|---|---:|---:|
| Reading and recording | 1.62 | 0.42 |
| Engine's own work | 4.5 | 3.3 |

A test gives an image new pixels, more and fewer rows, and none, and holds the page against a fresh one. It found that the first version left the old picture standing, since an image's drawing command does not say what is in it. After a drag, all six pages are the same as when drawn from nothing, but for one pixel of Ising (6 in 255) that was there before.

**Drawing is done as planned.** What is left of it in Ising is making the changed numbers' texts and colouring the image's cells, 0.15 ms each. The engine's own work in the six drags is now 3.3 to 6.5 ms, and on the five pages whose models are not live yet 1.4 to 2.6 of it, a third to a half, is the exchange with them. On the doublet, whose models are, that is 0.07. Moving the rest is `OG-3`, second half.

### Does memory leak? (25 December)

`soak.mjs` does 27 everyday things over and over (drags, tabs, panels, zoom, edits, playback, loading), each coming back to where it began, and after every round counts what is held: the engine's own blocks, each script's memory after a clean-up, every kind of GPU object, the graphics process. `TRACE=1` says where what stays was asked for.

| | before | after |
|---|---:|---:|
| Graphics memory at its highest, MB | 1,400 to 5,500 | 240 to 330 |
| The graphics process, MB | 360 to 4,570 | 310 to 520 |
| Engine memory in use, the doublet / all tabs, MB | 44 / 79 | 24 / 43 |

- **In a browser a dropped texture is not freed.** wgpu leaves it to JavaScript's garbage collector, which knows nothing of its size, and an idle page never collects. A page that needs 100 MB had gigabytes standing behind it. `core/render/target.rs` frees each once its last use is over and the frame is sent. A binding must not outlive its `Target`: the browser then drops the whole frame, almost silently, which the soak listens for.
- **Two real leaks,** both in the document: what the session deletes (the timeline is made anew for each page with clips) stayed for an undo that never comes, and a counter for every node that ever moved, which nothing read. The first is forgotten now, the second deleted.
- **Every shape's triangles kept room for 20 KB,** a rectangle's too. They are trimmed. Texts lately seen are kept to 256, from 1,024.
- **What still grows, by design:** undo, 6 KB an edit, and a shape made and undone, half a kilobyte, kept for peers. Neither has a limit.
- **Speed** is as it was, within 0.1 to 0.2 ms a frame. **The pictures** are the same.
- **Not covered:** the native app, rooms, imported images (kept until the document closes) and hours of use.

### `OG-4` as built: live models in the native app (25 December)

**Where they run: in macOS's own JavaScript engine, inside the app,** on a thread of their own (`src-native/src/models.rs`). The main thread asks and waits up to 8 ms, as the web's engine does. The script (`native_models.ts`) is the web's own two sides, `live_runner.ts` and `live_models.ts`, so merging, resting, failing and stopping are the same code.

First tried, with throwaway programs, an answer while the main thread waits:

| | Half take | |
|---|---:|---|
| The worker in the web view, over a local socket, once a frame | 1.4 to 2.1 ms | and an open port |
| JavaScriptCore in the app | **0.04 to 0.19 ms** | a chain of two small models |

| Native, a drag at 60 a second, 1600 × 1000 at 2×, `dev-opt` | airflow | beam | doublet | filter | solar |
|---|---:|---:|---:|---:|---:|
| A frame's work on the main thread, half take, ms | 5.8 | 6.5 | 7.2 | 5.0 | 4.8 |
| of it, waiting for the models (their own work too), mean | 1.7 | 1.3 | 2.8 | 1.2 | 2.8 |
| Frames that went on without their answer | 0 | 0 | 0 | 0 | 0 |

Before, every native answer came at least a frame late, 15 to 16 ms after it was asked for.

- **It needs a signature.** Without the `allow-jit` entitlement macOS only interprets JavaScript, 20 times slower and without a word. `native:build`, `native:dmg` and `native:run` sign the app for itself (`src-native/entitlements.plist`).
- **Stopping a model that never ends** needs a setting of JavaScriptCore's that is in no public header (`JSC_usePollingTraps`), and a time limit that is not either. A test holds both. If a later macOS drops them, a model with an endless loop stops all models until the app is started again. The rest of the app goes on.
- **Less apart than on the web.** There a model runs in the browser's sandboxed process. Here it runs in the app's own, given nothing but its inputs. A fault in JavaScriptCore itself would be a way into the app. That matters once documents come from strangers.
- **Only macOS.** Another system needs its own engine, or the socket.
- **Found on the way:** a change on its way to a model that had just been stopped threw, and took the other models' changes with it, on the web too. It is passed over now, and the engine asks that model anew.
- **`demo.json` has the 35 live models.**  The coax page's models are the old kind, and on native those still run in the web view and answer late.
- **Checked:** the demo's pictures are the same as Chrome's on six pages, the filter's but for 14 pixels one shade apart. `src-native/test/live.js`: 29 checks of drags, undo, redo, a fresh document, the simulation, a hidden page and a stuck model.
- **Lines:** about +550 without tests, against +250. A quarter is the framework's C declarations and what a browser gives models that JavaScriptCore does not. **The branch is at about +3,760 since the plan was approved,** past the +1,500 at which it says to ask.

### Web, native and a plain page, side by side (25 December)

Five plain pages were made for this: each demo page's own live models on the page's one thread, drawing straight to SVG and WebGL. They leave out Iron's own shapes (sliders, headings), shadows, picking and undo. Native is built at the web's optimisation level (`wasm-bench`, 3); the table under `OG-4` is `dev-opt`, 1. One drag at 60 a second, 1600 × 1000 at 2×, M5. Iron: a drawn frame's tick, half take. Plain: the main thread's mean, with style, layout and paint. GPU work and Chrome's other processes are in none of them.

| ms a frame, of which the models | airflow | beam | doublet | filter | solar |
|---|---:|---:|---:|---:|---:|
| Plain page | 2.5, 1.5 | 2.5, 1.5 | 2.8, 1.9 | 2.5, 1.0 | 2.0, 1.2 |
| Iron in Chrome | 5.7, 1.6 | 6.6, 1.4 | 5.7, 2.2 | 4.6, 1.2 | 4.5, 1.8 |
| Iron native | 5.9, 1.7 | 5.9, 1.3 | 6.7, 2.6 | 4.6, 1.5 | 5.9, 3.9 |

- **Reaching the models is no longer what separates Iron from a plain page.** Waiting for them costs 0 to 0.3 ms more than calling them there (solar asks twice for each frame it draws, so its figures are higher).
- **What is left is Iron's own:** on the web 1.4 to 3.3 ms in the graph and 1.7 to 2.7 in drawing. A plain page's whole share for that is 1 to 1.5. The beam is worst: 169 boxes move, each by up to four numbers.
- **Native is not faster than the web.** Submitting a frame shows there (0.6 to 1.5 ms), where Chrome hands it to another process.
- **The same model code takes 3 to 5 times longer once a frame than back to back** (JavaScriptCore, the heatsink: 3.2 and 0.6). The processor slows down and its caches go cold between frames. It holds for a plain page too.

### `OG-5`, one kind of code model (25 December)

A code model is a program with signals, `code:js`, everywhere: the 43 of the demo, the plot library's four, the fixtures, the examples and what agents are told (`code-prompt.ts`, whose three examples the tests run). `run(inputs, ui)` is gone, and with it: requests chained through links, `answers.rs`, the shared columns, the preview inputs of a stroke, the model trace, the coax drag benchmark that read it, and the trial that compared both styles (its results are above). Schema 31.

| Lines | added | deleted |
|---|---:|---:|
| Core, engine, app and native | 340 | 1,330 |
| Tests, scripts, benchmarks | 500 | 2,860 |

- **Checked before the old path went:** the last eight models beside their originals, record for record, and all seven pages side by side in the app (43 checks). Afterwards `live-models.mjs` compares each page with a second window that has just loaded the same document.
- **Two faults it brought out.** An agent that read a model's outputs got none when nothing in the document used them: whoever waits for a model now waits for its outputs too. A points cloud that became empty kept its last points on the screen: a change now also says what an item no longer has. Both have tests.
- **Speed is unchanged** (web, ms a drawn frame): 5.3 to 5.7 heatsink, 6.2 to 6.5 beam, 5.4 to 5.6 doublet, 4.4 filter, 4.0 to 4.6 solar.
- **Not done: the scene records and their templates.** Each shape a model draws is still an entry of a repeat, with a formula for every property. §2 wanted these gone. It is most of what the graph costs, and is taken up next, with measurements first.
- **Known:** undo pressed within a millisecond or two of a stroke's release comes before the stroke is written, because its last action is the model's to answer. Only a script is that quick.
- **Two finished experiments still speak of `run()`** (`code-bench/e3`, `code-bench/vfs`): they compare ways of writing a document from before this plan, and are left as they were.

### Why Iron is still slower than a plain page (25 December)

Processor time by thread, from Chrome traces, both sides warmed up, ms a frame. 1600 × 1000 at 2×, M5, Chrome 159, iron_engine WebGPU. JavaScript still being compiled in helper threads (0.3 to 1.4 on both sides) is left out.

| | doublet | beam | heatsink |
|---|---:|---:|---:|
| Iron: engine thread | 3.5 | 5.1 | 4.1 |
| Iron: models' thread | 2.0 | 1.2 | 1.4 |
| Iron: Chrome's graphics process | 1.3 | 0.8 | 0.9 |
| Iron: page and input | 0.4 | 0.8 | 1.0 |
| Plain page: main thread, models and SVG | 2.8 | 2.6 | 1.9 |
| Plain page: Chrome's graphics process | 1.5 | 1.2 | 1.2 |

- **The gap is the engine's own thread.** The models cost about the same on both sides, and the graphics process slightly less for Iron.
- **Little changes in a frame:** 114, 191 and 30 shapes. A frame with 1 box moving costs the engine 0.7 ms, each further moving box 9 µs (SVG 3), a text 23 (11), a line of 50 points 22 (19). 300 boxes that do **not** move cost 0.1 to 0.6 ms a frame.
- **The browser is not out of reach.** A flat engine of 130 lines (`.agents/bench/plain/flat2d.ts`: a list of shapes, triangles in one buffer, letters from an atlas, one draw call) draws the same pages from the same models in 1.0, 0.6 and 0.7 ms beside the models. SVG takes 0.8, 0.9 and 1.2. It has no picking, selection, undo, themes or zoom, and misses a few letters.
- **Why the engine takes 4 to 8 times that:** each shape a model draws is an entry of a repeat, made of three nodes (shape, decoration, label) with 22 formulas that copy one field each, whatever it is. Evaluating them is not the cost: a box that moves runs two, and all formulas together are 1 to 2% of the engine's time (400 moving boxes, by each function's own time). The rest is finding, checking and reading: drawing 26%, hashing and map lookups 16%, reading nodes and values 16%, allocation 9%, the graph's own steps 8%, copying and comparing 6%, other 18%. A box costs 14 µs among 100, 10 among 400 and 12 among 1,600. A box is written as SVG path text, sent, parsed and cut again. The beam lays its page out twice a frame (1.0 ms) though nothing in it is laid out anew, and changed texts are measured again (0.2 to 0.3).

**Correction (25 December).** The plain page runs the same programs under Iron's own signal runtime, so it carries that runtime's waste too (0.2 to 0.45 ms, below). A page written by hand would be that much faster than the table says.

### One slider step, counted (25 December)

Temporary counters in the engine (`.agents/bench/plain/tally.patch`) and in the programs' runtime, during a drag in the demo, averages for each drawn frame. Counts do not depend on the machine's speed.

| | doublet | beam | heatsink |
|---|---:|---:|---:|
| Properties that really change | 186 | 796 | 83 |
| Searches for a value by name | 4,392 | 15,129 | 3,709 |
| Formulas visited to ask whether a change concerns them | 1,595 | 3,397 | 920 |
| Fields compared to answer that | 1,686 | 3,438 | 878 |
| List entries walked | 234 | 301 | 168 |
| Formulas run that copy one field of a shape | 213 | 687 | 179 |
| The page's own formulas run | 10 | 13 | 12 |
| **Steps for each changed property** (the first five rows of work) | **44** | **29** | **71** |
| In the programs: shapes rebuilt / fields compared | 223 / 2,764 | 226 / 7,043 | 99 / 2,155 |

The rows are different kinds of step, added as if equal: the ratio says where to look, not how long it takes. What they show:

- **A change is exact when it starts and is widened four times.** A program knows which property moved, and its runtime rebuilds the whole shape and compares every field (0.45 ms doublet, 0.2 beam and heatsink; the comparing itself is 0.04). The answer is merged into a whole record, and every reader of the record is visited. The graph's changed leaf becomes a changed *node*, and drawing reads 14 or more properties of it again by text name. And a program's whole answer is one leaf, `query.value`, so whatever reads its size wakes when any shape moves.
- **The beam's layout** runs twice a frame, reads 4,071 values by name, takes about 1 ms, and moved nothing in 100 frames of 100. It wakes once because the readouts' size is inside `query.value`, and again because that program gives no size, so layout measures the texts it drew.
- **The heatsink's body is not rebuilt** by the airflow, and its section is a clip plane on the GPU already. What is sent each frame is a colour for each of about 18,000 vertices, worked out in JavaScript: about 1 ms a frame of engine and program time (4.2 to 3.5 and 1.4 to 1.15 ms with the colours worked out once), and 317 against 39 KB to the GPU.

This is not new. [Incremental models](incremental-models.md) §1 counted the same on 23 December (1,615 bindings woken on the doublet, 175 whose field changed; the beam's layout 1.4 ms). §1 and §2.7 here were meant to end it, and `OG-1` to `OG-5` were called done without that part. `9a1509cc` made each reader compare its fields, which is cheaper than running it and is still a visit to every reader.

**Corrections after council (25 December).** The table is good for finding waste and is no score: the beam has the best ratio and the worst time. "Properties that really change" comes from a separate run of the programs, not from the drag that gave the other rows. 59, 82 and 24 of them are a shape's bounds (`bb`), sent for picking as this page said, and read by nothing but tests: without them the ratios are 64, 32 and 99. And it missed the largest count of all, two list searches that grow with the square of the items (`lib.rs:2570` and `settle_presence`): about 24,000 comparisons on the doublet, worked out from the code. **The heatsink's plain page is not a fair one.** It draws what the programs' scenes hold, and the heatsink's body and its 18,000 colours are meshes of the document, which it never draws. Its 3.1 ms must not be compared with Iron's 7.4.

### The two ends of the graph: `OG-9` to `OG-12`

**Status:** fifth draft, 25 December, after three council rounds (§10), the user's questions and a search that counts every line (below). **All of it approved by the user on 25 December,** with the north star below. `OG-11a`'s number is still what decides whether the way chosen is the right one: if a rectangle misses it, find out which part of Iron costs too much and replace that part before going on. Built so far: `OG-9`, part of `OG-10`, `OG-10b`, `OG-11a`, `OG-11b`, `OG-11c`, `OG-11d` and part of `OG-12` ([below](#a-programs-shape-is-a-node-og-11a-and-og-11b-as-built-25-december)). The first draft gave drawing a list of its own with two writers, the document and the programs. Both reviewers turned it down for the same reason: a program's shape would exist in the renderer and not in the document, and everything that asks about shapes would have to ask twice.

**The north star: the tiny engine,** [`benchmarks/pair/straight.ts`](../../benchmarks/pair/straight.ts). It runs the same programs on Iron's three threads, with overrides, in half the instructions of a plain page and a sixth of Iron's. **The long-term goal is to be as fast as plain JavaScript and HTML, or faster,** and the tiny engine is why that is a goal and not a wish. It is a measure and a guide, not a second engine: nothing is built on it and Iron is not replaced by it. Iron's document, undo, overrides, editor, graph and drawing stay. What is written anew, and the old way deleted, is the way a changed value goes from a program to the screen. How to use it:

- Every step is compared with it (`run.mjs --floor`), and says what it still costs above it and what for.
- A thing Iron must have is added to the direct way with its price written down. What is dear is seen when it is added.
- When a step gives a choice, take the one where a value's place is found once and kept.
- As Iron learns to do more the direct way (3D, curves, groups), the tiny engine is given the same, so that there is always a least to compare with.

**The rule:** once it is known which property changed, that is never widened to a record, a shape, a node, an answer or its neighbours.

**One owner.** Every shape on a page is a node of the document, and its values are resolved in one place: person's override, preview, glide, program, constant. What drawing keeps is made from those values, can be thrown away and made again, and has one writer.

**Programs write leaves.** This is [model signals](model-signals.md) §2.1, approved with §2 here and measured there at 0.2 ms for 186 writes among 235 shapes (without decoding, text, meshes, the override check, repeat keys and drawing). The first draft did not mention it.

- A program's shape is **one derived node, of a kind there is** (`rect`, `ellipse`, `path`, `text`, `group`, `raster`, `mesh`, `line3`), **with no formulas.** An answer says (item, property, value), and the value is published as the program's claim on that leaf. No record is merged, no list walked, no formula run. Values are checked for type and for being finite on arrival.
- **What a program last said is kept, by item and property,** in place of the merged record. It is the claim itself. A node made later takes its values from there and the program is not asked: an omission undone, a second group showing the same program, a page that wakes. What it costs in memory is measured.
- **The repeat keeps** keys, order, `repeat.omit`, entering and leaving, and item scopes. It runs when a shape comes, goes or moves in the order, and not otherwise. It may join several programs, as now.
- **An override wins.** The store keeps the set of overridden leaves, since an override and a default are both constants to the graph. The program's value is kept up to date beneath it, and taking the override away shows the newest.
- **A template an agent edited** keeps its formulas, over the item's values. The demo has one (`#Av`). The schema is bumped, and older documents stop loading.
- A small record that is not drawn holds key, name, `meta` and `drag`.
- **Items have numbers across the thread,** given by the program's runtime, good for one setup and never used twice in it. One number may be several nodes. An answer is taken whole or not at all, and one from an earlier setup, a deleted node, an undo or a restarted worker is dropped before it touches anything. After a drop the program answers whole.
- Each output, the size and the status are leaves. `query.value` goes.
- **`normaliseScene` goes,** and nothing takes its place as a step that sees a whole shape. It turned every kind into one record of a path and a text, because one template of a path and a text drew them all. With nodes of their own kind there is nothing to translate into. Its work goes to where it is done once:

| What it does for a whole shape, each time | Then |
|---|---|
| Says what is wrong: a missing key, an old name, an unknown action | once, when the item is made: its set of properties never changes |
| Defaults | written once, when the item is made |
| `font-size` and `fontSize` to Iron's leaves | a table for each kind, looked up once, when the watcher is made |
| Rectangles, circles and lines to path text | gone: Iron has a rectangle and an ellipse, and a line is a path of two points as numbers |
| Text placed by its middle or baseline, by measuring it | Iron places it. It measures the text anyway, so now it is measured twice. A text gets two new leaves, for the anchor and the baseline ([text.md §9.1](text.md#91-placing-a-text-by-a-point)) |
| A group's place and opacity worked into each child | a real group: moving it is one write. Opacity then fades the group as one picture, as CSS does, where children overlap: **a visible change, shown to the user first** |
| Bounds, rounding | gone |
| Theme colours | the colour's own watcher reads the theme |
| What a drag drives | written once. Its present value is a property like another |

- **One watcher for each of Iron's properties,** made when the item is made: a function of the program's own functions. Where Iron says a thing another way than the program does, the watcher works it out: a rectangle of negative width has its left edge at `() => Math.min(x(), x() + width())`. (A circle needs nothing: Iron's ellipse has a centre and radii too.) A function that several watchers read, such as a pose of three numbers, is worked out once. It checks its one value and sends it.
- **Finished shapes** (`ui.items`, and a plot or labels given as plain values) are matched by key and compared property by property, as Svelte and Solid treat a list of new objects. Plots and axes made in setup give live items, and are not compared.

**Into a program, the same rule.** Today each program has one formula that makes a record of all its inputs, the theme's colours with them, and `Queries::tell` compares the whole of it, field by field, with what was told last. And a program that reads another gets its outputs as one record, so what reads `beam().sigmaMax` runs again when any output changes: half of the beam's 142 derived values run in a slider step and give what they gave before.

- **Each input is a link of its own.** A slider, a formula's result, the size a layout gave, the theme, the clock or another program's output writes that one signal. What changed in a frame goes in one message.
- **A record is followed by field.** What reads `beam().sigmaMax` follows `sigmaMax`. The program is written as before.
- **A list says what moved.** When one item comes, goes or changes place the order of the whole scene is sent now. It becomes: this one, before that one.

**Between Rust and programs, back and forth in one frame.** §1's settling loop was approved and is not built as written. Measured in the app (`.agents/bench/plain/bounce.mjs`, `diamond.mjs`), a slider, a Rust formula, a program, a Rust formula, a program, and so on:

| Programs in the chain | the last value belongs to the slider's, in 90 moves | after one move |
|---|---:|---|
| 1, 2, 3 | 90 | in the same frame |
| 4, 5, 6 | **0** | **a frame late** |

A bounce adds about 0.05 ms, so it is not time that ends it: `editor.rs` goes round three times and no more. And a program that reads the slider and also another program's output through a formula **runs twice in each frame, the first time with the new slider and the old output** (180 runs in 90 frames, 90 of them on such a mix). The mix is put right before it is drawn, but the program has seen it. So, as §1 says: only programs that are *ready* are asked, those with nothing they read still to come, and it goes round until nothing is due or the frame's time is spent (8 ms now). What is cut short goes on in the next frame, and a true loop is an error that names its cells.

**A group is a shape like another.** It has its own place, opacity and clip, and what it holds is placed within it. Moving it is one write and wakes nothing inside. It hides nothing: hiding is what a component is for, with its inputs, outputs, named parts and slots.

**One item joins, leaves or moves.** Today the whole list is made again, five times over: the program sends the order of its scene, `Picture::apply` builds its lists anew, `settle_repeats` its keys, `want_items` a view and an order key for each item, and the page its index. 4.2 ms for one item among 1,000, where a node added to the document's own page costs 0.62. The document's way is the one to follow: a node holds its own order key, and one that comes gets a key between its neighbours (`OrderKey::between`). So:

- An answer says *item 41, before item 7*, *item 12 gone*. The program's own list may still be an array it makes anew, matched by key in `ui.each`, as Svelte and Solid do.
- **A repeat's item holds its order key,** made once, between its neighbours. `want_items` gives keys by counting from the start, so an item put first renames the order of all. The keys of a repeat are an ordered set.
- **One view is made or removed,** with its scope, its place in `presence` and its own undo record. The owner's other views are not built, compared or put back. The change of structure names that item, which is what drawing and the 3D page already take for a node of the document.
- `item.index` is worked out for those that read it. With nodes that have no formulas nobody does.
- **What may still grow:** moving a block of numbers up by one place. Not a lookup, a comparison or an allocation for each item.

**Nothing works out what changed.** A change arrives as (item, property, value), is written, and marks what draws it. What is left of settling is reading the message, the writes, the page's own formulas that read them, and layout when a size changed. Two comparisons stay, and Svelte and Solid have both: a formula that gives an equal value stops there, and a list made anew by a formula is matched by key.

**Drawing follows cells.** The graph's log of changes holds each cell's number and drops it when it is read (`graph.rs`, `drain`). It is kept. Each drawn node holds the numbers of the cells it draws from, made when it is first drawn, so a change says which property moved and no name is looked up. A cell that drawing holds is counted as named, so it is not freed and its number is not given to another leaf (`release`). A constant that nothing reads has no cell and needs none: when it gets one, the node's numbers are made again. A place moves triangles that exist.

**A shape that changed leaves its neighbours alone.** Today the whole page is placed and packed again in each frame of these drags: 529 items for 89 changed on the doublet, 380 for 48 on the beam, and 300 and 220 KB sent to the GPU. There are two reasons. A page with a 3D picture never patches (`panels.rs`, `embeds.is_empty()`). And a patch redoes every segment that holds a change, about 256 items each, so changes spread over a page redo all of it. Measured with the 3D picture deleted: 528 and 379 placed, and the same time. Lifting the first alone gains nothing here.

**Stages,** ms a frame of the engine's thread, two runs each (`.agents/bench/plain/embed.mjs`). `OG-9` gives each a timer of its own.

| | doublet | beam | made of |
|---|---:|---:|---|
| Settle | 1.25 | 2.85 | `graph_ms` less waiting for programs. 1.0 of the beam's is layout |
| Project | 0.86 | 0.48 | nodes that changed, read and drawn again |
| Compose | 0.83 | 0.54 | placing and packing the page, passes, submitting |
| 3D | 0.61 | 0.81 | |

| Step | What | Done when | Net lines |
|---|---|---|---:|
| `OG-9` | **Count, and compare fairly.** Fixed counters for each stage, each reported apart and never added: lookups, readers visited, list entries, formulas, layouts, items projected and placed, outlines cut, allocations, bytes copied and uploaded. Instructions in a native test, as the total that hides nothing. A program's rectangle moves by `x` among 100, 1,000 and 10,000: first, middle and last, and an equal write. Also text, outline, 3D pose, an output, and a page with a 3D picture. The values, bounds and picture equal a fresh store's. **Controls that must fail:** a list walk, a stale answer and a needless outline put in on purpose. Compose split into placing and the rest. **The matched pair** ([`benchmarks/pair`](../../benchmarks/pair/README.md), built 25 December): one program text, in Iron and on a plain page. Its instructions are the measure against a web page, and the demo's plain pages are no longer used for that | They run on today's engine. What fails today is recorded with its number, and may only fall | +450 |
| `OG-10` | **Small repairs, after the baselines.** **The 3D page places only what moved** when a program's list is written. The three searches in a list for each item (`settle_repeats` twice, `settle_presence`). A formula's inputs found by position (`evaluate`), and its port's declared type read when it is compiled, not each run (`types::declared`). `bb` no longer sent, its check for finite numbers kept. **A program's size is a leaf of its own,** and the beam's readouts state theirs | List searches grow with the items, and `shapes`, `texts` and `solids` of the scan fall. One solid moved: one placed. Formulas with 1, 4, 5 and 100 inputs find no cell by name, tracked reads as before. The beam's load drag runs layout 0 times. A box that hugs a program of no stated size is still measured | +100 |
| `OG-10b` | **A program runs when it is ready,** round after round until nothing is due or the time is spent. In JavaScript too: a program linked straight to another waits while something it reads through Rust is still to come. An answer that is out of date is dropped before it is applied (`query.rs` `answer` applies it first today). Not here: `ui.state` restored, and the rest of §1 | A chain of 1 to 8 programs is right in the frame of the move. In both diamonds, through a formula and through a direct link, the last program runs once a frame and never on a mix, counted inside its own function | +150 |
| `OG-11a` | **One rectangle, the whole way, on the table that everything after uses.** First the survey of what treats a program's shape as a node: selection, overrides, omission, timeline, convert to path, contexts, inspector, snapping, SVG export, `sceneItems`, scene inspection, model status, templates. **An item's record:** number, scope, parent, order key, and the number of the cell for each property. Programs write through it and drawing reads through it. One group holds some of the rectangles, one joins at the front, and one is drawn without its neighbours placed again: small, but each through the real contract, so that no later step makes a table of its own | One property changed: 1 leaf written, **0 cells found by name,** 0 formulas, 0 list entries, 0 neighbours placed, and not one draw call for each shape. One joins at the front: its own view only. The random history test is given failure, a late answer, a restart, omission, override, undo and hiding. **On the pair's bars alone, a changed rectangle costs at most 60,000 instructions** (290,000 for a shape now, 6,000 at the least). Show the user the price of each part, and go on. Above 100,000, a plain page's, the dear part is replaced first | +600 |
| | ***Each deletes what it replaces, and passes its own rows of the scan*** | | |
| `OG-11b` | **The other kinds that hold nothing,** 2D and 3D. Their templates and their part of `normaliseScene` go | `shapes`, `texts` and `solids` level in the scan, but for lines on its list | −150 |
| `OG-11c` | **One item joins, leaves or moves** (above), in a program's own list. What else it needs: subscriptions for each item (`owner_deps` is one list for the owner), positions not kept by number (`item_scopes`), relations and undo for each item. Near `NODE_BUDGET` or `repeat.max`, and in a repeat within a repeat, the owner is built whole as now | One among 1,000, first, in the middle and last: settle at most 0.5 ms (2.6 now). Siblings compared by order and not by key, against a fresh store. A list whose keys grow past 24 characters is numbered again | +300 |
| `OG-11d` | **Inputs and outputs by field.** `query.value` goes, with `stir`'s search and the look at every held program (`ticking`, `tell_data`, the flush). The runner sends what changed, not the whole of what it was told | `inputs`, `outputs` and `programs` level | −50 |
| `OG-11e` | **Groups, and text placed by a point.** The last of `normaliseScene` goes | Pictures equal, or shown to the user first | +100 |
| `OG-12` | **The rest of drawing by cell,** on pages with a 3D picture too. The page's own index follows one item (`Page::index` is made whole now, for a document's node too). `collect` goes | One shape changed: 0 finds by name, 0 neighbours placed, 0 triangles made. `nodes` and `add` level | +200 |

**Taken out:** fields of a document's own records (was `OG-13`), and what Svelte and Solid found (was `OG-14`), which is a design of a language and gets a plan of its own, still wanted by the user. **3D's own passes** (each solid recorded for the picture and the shadow, the bounds of all looked through) are a quarter of the 3D page's engine time and are not in this plan. They are looked at after `OG-11a`.

**It also stops, and asks,** if a later step misses its limit.

**Not here, each with a plan of its own:** colours of a surface worked out on the GPU, a cut's face filled by the engine, solid booleans.

**What to expect.** The forecasts in ms that stood here are withdrawn. They compared pages that were not the same (no shadows, no mouse, our own runtime on both sides), and compared milliseconds, which do not follow work: the processor slows down when it has less to do. The matched pair, two rounds, a frame:

| | Iron, million instructions | plain page | Iron, ms | plain page |
|---|---:|---:|---:|---:|
| 2D | 74 to 77 | 25 to 35 | 9.6 to 10.5 | 6.6 to 7.2 |
| 3D | 51 to 52 | 21 | 8.2 to 8.7 | 9.1 to 9.8 |
| Both | 114 to 120 | 36 to 43 | 10.4 to 11.8 | 8.0 |

**Iron does two to three times the work of a plain page for the same picture. Where it goes:**

| Engine's thread, by samples of a drag, 25 December | 2D | 3D | Both |
|---|---:|---:|---:|
| Taking in what programs changed (`OG-10`, `OG-11`) | 47% | 46% | 47% |
| Reading, placing and packing changed shapes and neighbours (`OG-12`) | 31% | 6% | 20% |
| 3D | 0 | 25% | 12% |
| The rest | 22% | 23% | 21% |

| Million instructions a frame, all of Chrome | Iron | plain page |
|---|---:|---:|
| The handle alone (page `still`) | 19.6 | 7 |
| 2D | 75 | 25 to 35 |
| Both | 117 | 36 to 47 |

**What does not depend on the changes leaves room:** 20 million, where the plain 2D page is 25 to 35 with everything. The cost is in each change: about 290,000 instructions for each of the 193 shapes that change on the 2D page, against 100,000 to 150,000 on the plain one.

**The least it can cost** (`benchmarks/pair/straight.ts`, 25 December, after the user asked why Iron could not cost what a plain page does in the simplest case). The same program text, the same picture, WebGPU. Iron's three threads and round trip, each value kept as the program's and checked for a person's override. What is different: **a property is given its place in the GPU's buffer once, when the shape is made, and a change is a number and that place.**

| Million instructions a frame | Handle alone | 2D page | The 193 changed shapes, each |
|---|---:|---:|---:|
| Iron | 19.4 | 75 to 76 | 290,000 |
| Plain page, SVG | 7.1 | 26 to 28 | 105,000 |
| The least, one thread | 12.5 | 12 to 14 | 6,000 |
| The least, Iron's three threads | 13.5 | 13 to 15 | 6,000 |

| **One changed rectangle** (page `bars`: 120 of them) | Iron | Plain | The least |
|---|---:|---:|---:|
| Instructions, all of Chrome | 288,000 | 169,000 | 3,000 |

(The last column for the least is from the page's process alone, 2.9 to 3.8 million: the graphics process varies by more than the difference. Processor time does not fall with it: 7 to 8 ms, as the plain page.)

**So nothing in the design stands in the way: not threads, WebGPU, overrides, or programs apart from the document.** Iron spends fifty times the least on a change because it does not hold where a number goes. It is sent as a description (a shape, a record, a path's text, a node and a name), and each stage works out again what it was about. The fifth draft proposed 1.5 times a plain page, from what today's stages would save. **That was the wrong way round and is withdrawn. The goal stays 1.2 times a plain page's instructions on 2D,** which leaves 60,000 for each changed shape, ten times the least.

**`OG-11a` is from the least and not down from today.** The rectangle's path is (place, number) from the program to the GPU's buffer, and each thing Iron must have is added to it with its price written down: a cell others can read, an override, undo, a preview, a group, zoom, clipping, selection, a neighbour that is not a rectangle. What costs more than its worth is seen when it is added. **Not shown yet:** 3D, curves and gradients, text that is shaped, a formula of the document between a program and a shape.

**Each step** deletes what it replaces before it is called done, and lists the parts of its row that were not built.

### A program's shape is a node: `OG-11a` and `OG-11b` as built (25 December)

**What it is now.** A shape a program draws is one node of its own kind (`rect`, `ellipse`, `path`, `text`, `raster`, `mesh`, `line3`), without a formula in it. [`drawn.json`](../../core/iron_document/src/drawn.json) lists each kind's leaves, and both sides read it.

- **In JavaScript** each leaf of each shape has one watcher (`drawn.ts`, `live.ts`). A property that changes runs the watchers that read it and no others. An answer says (shape's number, leaf's number, value).
- **In Rust** a shape keeps its cells by those numbers (`drawn.rs`, `Places`). The value is written to the cell, and what reads that cell hears of it. Nothing is found by name on the way.
- **A person's change wins,** and the program's value stays beneath it: programs are the lowest of the writers of a leaf (`ProducerId::PROGRAMS`). Take the change away, and the program's value is there again.
- **The list a group repeats** is light: who is there, what kind, in which order. It changes when a shape comes, goes or moves in the list, and not when one changes.
- **Gone:** `normaliseScene`, scene records and their boxes, the templates of 25 formulas (`shape`, `decoration`, `label`), and the groups apart for 3D lines and for images. The file format is 32.

| Million instructions a frame, all of Chrome | At the start | Now | Plain | The least |
|---|---:|---:|---:|---:|
| `still`, the handle alone | 19.6 | 20.2 to 21.3 | 7.1 | 13.5 |
| `bars`, 120 rectangles | 54.4 | 27.2 | 27.6 | 13.9 |
| `flat` | 75 | 40.4 | 28.4 | 13 to 15 |
| `both` | 117 | 51.9 | 34 to 47 | |
| **One changed rectangle** | **288,000** | **54,000** | 170,000 | 3,000 |

**Under the aim of 60,000.** It was 71,000 until drawing kept each value under a number in place of its name, and a shape on its own was drawn from its values without asking again what it is (`Scene::alone`). What is left, roughly, from samples of a native build: 12,000 to read the values and make the commands, 13,000 to cut and write the triangles, 6,000 to know what to redraw, 15,000 to 20,000 in the program, the crossing and the store, 4,000 in the graphics process. **What stands out now:** the 21 million of a frame in which nothing else changes, and dots and numbers, which cost several times a bar each. In the scan `shapes`, `texts` and `nodes` are level from the small page to the large one. A step on 1,000 shapes was 36 million instructions and is 1.6. `solids` went from 88 million to 2.6 on the large page, and still grows a little.

**What looks different,** each less than a pixel or put right: dashes round a circle or a rounded box begin where SVG has them. Centred text is no longer rounded to a thousandth of a pixel. A group's opacity was applied twice and is applied once. An image is drawn at its place in the scene and inside its group, where it was always on top and in the page's own pixels. The inspector shows a shape's own values and not formulas.

**A press finds a shape by what is painted,** and not by its box: an unfilled rectangle over the page took presses meant for what was under it.

**Not built of these rows:** one group holding some of the rectangles as a real group, and a neighbour that is not placed again when one joins, which are `OG-11c` and `OG-11e`. A group is still worked into its shapes' own places and opacity.

### A program runs when it is ready: `OG-10b` as built (25 December)

**The rule:** a program is not asked while something it reads through Rust is still to be answered in this frame. `Queries::hold` decides, from the programs being asked, those not answered yet and those whose clock runs. `Reactive::programs_after` follows their answers through formulas and rules to the inputs of others.

- **In the worker too.** A program that follows another there directly, and also reads something of it through Rust, is **kept back**: what it follows stays as it last was for it until it may run (`back`, `live_models.ts`). Then it runs once, on what belongs together.
- **A frame goes round until nothing waits,** or the host has waited 8 ms. It was three times and no more.
- **Nothing waits for a slow program.** One that did not answer in the frame it was asked in holds nobody back until it does again.
- **Programs that read each other** go round eight times in a frame. If they still change, a problem names one of them.
- **An answer from before a program was set up anew is dropped,** before it touches the picture.

| Dragged for 1.5 s in the app | Before | Now |
|---|---|---|
| A chain of 4, 6 or 8 programs with formulas between | a frame late, always | in the frame of the move, always |
| A program that reads the slider, and another's output through a formula | twice a frame, once on a mix | once a frame, never on a mix |
| Waiting for a chain of 8 | | 0.31 ms a frame |

Tests: `core/iron_document/tests/live_model.rs` (chains of 1 to 8, both diamonds, a loop, a slow one, an old answer) and `tests/live-model.test.ts`. **Not looked through for "ready":** a size a program gives and layout then hands to another, which goes round as before.

### One item joins, leaves or moves: `OG-11c` as built (25 December)

**Only what differs is looked at.** Two lists that begin and end alike are compared by what is between.

- **The program says** where the order differs: so many went from this place, and these are there now (`Moved`).
- **An item keeps its order key.** One that comes gets a key between its neighbours, and one that moves changes its own and no other. When a key grows past 24 characters all are given anew (`owners.rs`, `records`).
- **Its record and its view are the same objects as before.** What the store installs, indexes and undoes is the difference (`views.rs`, `between`).
- **A list of programs' shapes** is mended where it changed (`lib.rs`, `respliced`): no key is made again for those that stay.
- A repeat without time to enter or leave keeps no book of who is present.
- The checker compares where items stand, and no longer their exact keys, which now depend on how they came.

| One item among 1,000, a step on the engine's thread, native | Before | Now |
|---|---:|---:|
| Joins at the end | 2.35 ms, 37 million instructions | 0.87 ms, 8.7 million |
| Joins at the front | 7.0 ms, 138 million | 0.88 ms, 8.7 million |
| Of that, settling the document | about 1.8 ms | about 0.3 ms (aim: 0.5) |

**What still grows with the list,** each a few instructions for each item: pointers compared and copied, the page's index of who is drawn where, and the walk over the group's children (`OG-12`). About 290 neighbours are placed again, those that share a buffer. **Not built:** the same mending for a list that is not a program's (a repeat over a table), whose item index changes for all that follow. It has the stable keys and views.

### Inputs and outputs by field: `OG-11d` as built (25 December)

**What reads one output runs when that one changes.** A formula says what it reads inside a record, however deep (`Expr::fields_of`), so `get(get(#m.query.value, 'data'), 'y')` follows `y`. It followed `data`.

- **Who follows whom is an index** (`Queries::followers`). It was found by asking every program held about every link, again for each program that ran: 40 programs in a chain cost 40 × 40.
- **In the worker a run answers for the programs whose functions ran,** and not for each that is set up. Whether a program wants time is followed like its shapes.
- **A program's text is one text,** and not some eight copies a frame. The runner keeps one record of what each was told, and says a program's number once, when it is set up.
- An answer with new values for known outputs changes those places of the record.

| A step on the engine's thread, native, thousand instructions | Before | Now |
|---|---:|---:|
| One of 10, of 100 outputs changed, each read by a formula | 1,660, 2,780 | 1,610, 1,760 |
| 4, 40 programs in a chain | 2,080, 15,730 | 1,930, 7,580 |
| 10, 100 programs, one asked | 1,714, 1,800 | 1,700, 1,750 |
| 10, 100 inputs, one changed | 1,581, 1,655 | 1,570, 1,630 |

**Not built, with its price:**

- **`query.value` stays,** as the record of what a program gives. The plan had a leaf for each output. Following by path gives the same runs, and every document and template keeps its form. What is left is about 1,600 instructions for each further output.
- **An input is still a field of one formula's record,** made anew when one changes: about 700 instructions for each input, and as much for each theme colour. A link of its own for each is worth building if a program with hundreds of inputs turns up.
- **Which programs' outputs someone reads** is asked of each held program once a frame (`tell_data`): about 600 instructions each.

### What moves is not cut again: `OG-12`, first part, as built (26 December)

**The compiler was in the numbers.** Counted by thread (`benchmarks/pair`, `--threads`), the largest item of a frame in which only the handle moves was Chrome optimising our WebAssembly in the background, 5 of 21 million instructions, which fades within a minute. The benchmark now warms the page up. Without it a flat page costs 27.9 million a frame and the plain one 24.6 to 28.6.

**Built.**

- **A dot that only moves keeps its triangles.** `Item::go` places a shape whose own transform is all that changed, without drawing it, and `Scene::overwrite` writes its old triangles elsewhere. One dot cost 43,000 instructions and costs 2,000.
- **A shape that is drawn with other triangles has room.** Each shape's place in the buffer says how many it can hold (`Source::room`). One that outgrows it gets half as much again, and from then on what it draws is written over its own place. Before, one changed digit packed and uploaded the 256 shapes round it.
- **A text reads its font from what the drawing kept.** `text::measure` takes any `Reads`, and its properties are looked up by name once. What a text draws is its letters and where they go (`Ink`); the outline of all of it is made only for who asks.
- **A page with a 3D picture is patched as any other.** It was made whole each frame if one shape did not fit its place.
- **A page nobody touches rests.** The loop that keeps the page and the canvas in step (`FrameHold`) asked for sixty frames a second for ever; it now rests between interactions. Such a page cost 2.4 million instructions each sixtieth of a second and costs 0.1, less than the plain page's 0.6. The timeline's own loop runs only while the pointer is over it.
- **Tables of our own keys are found by a multiplication** (`tables.rs`), in the engine as in the graph.

**A fault it had for an hour:** the spare room was not a whole number of triangles, and everything after that shape was joined wrongly. `metal_shapes_written_over_match_a_fresh_editor` has texts in it now and found it.

**Second part, the same day.**

- **A surface is kept as places, normals, colours and triangles apart** (`Geometry`), and its nine numbers of place, turn and size as one plain value (`Pose3`). A surface that waves sends its places and normals, and one that is recoloured only its colours.
- **A list is kept in stretches of 64 shapes, was 256, and a shape's room goes with it** when others join or leave. One joining item costs 3.0 million instructions of 100 items and 6.0 of 1,000, from 3.4 and 7.9.
- **A see-through shape no longer keeps its neighbours from being written over.** One with only a fill, or a fill and a line, is written over itself.
- **A fault older than this:** a see-through shape stayed behind when a large group round it began to move. Its finished picture was kept as the page's, not the group's. `Kept::placed` now asks where the layer opens today. The same test found it, and now compares exactly for all but a moved group, where the edge of a letter may cross one of a pixel's four samples.

Warmed up, in million instructions a frame, Iron and the plain page: bars 22.6 and 27.0, flat 27.6 and 26.3, both 36.9 and 47.6, solid 26.7 and 18.9. Three of the four are inside the goal, and the 3D page is not. (Corrected the same day: the plain page's texts were being selected by the drag. Without that flat is 1.1 and both 1.03 times the plain page.)

**What stands out now:** a 3D page costs 1.4 times the plain one. A frame has four passes where the least has one, and most of what the graphics process does is Apple's driver, by the pass. A number is some 280 vertices of 32 bytes, 220 KB a frame for twelve. Memory is asked for and given back for a tenth of the engine's time.

**What was left of `OG-10` is built too (26 December).** A program's size is a leaf of its own (`query.size`), so a layout with a program in it is worked out again for a new size, and not for new data (test: `a_kernel_sizes_itself…`, which counts layouts). The beam's load drag runs none. A formula's declared type is read when the formula is made, or when the declaration changes (`Formula::declared`). The page's index follows the item that joined or left (`Page::reindex`): one joining 1,000 costs 4.7 million instructions, 7.9 at the start of the day.

**Third part, the same day: the changed boxes of a page go in one pass.** The pair's pages have one box that changes. The demos have up to eight, and each had a pass to draw it and a pass to put it in its place, and drew every see-through layer again. **The heatsink had 16 passes a frame, the beam 21 and the doublet 67,** where the pair has 4. This was not seen from the pair, and is why the demos stayed far behind when the pair was level.

- **All boxes are drawn beside each other in one pass** and put in their places in a second (`Gather::sheet`). A layer is drawn once for all of them.
- **A small layer is drawn at once.** It went through the four tiles meant for a whole page, eight passes for a label.
- **The small parts of 3D surfaces that change go in one write** (`Piece`). Each of the doublet's 57 rays had four writes of 40 to 96 bytes.

| Demo, warmed up, million instructions a frame | This morning | Now | Its plain page (not the same program) |
|---|---:|---:|---:|
| Heatsink | 56 | 52 to 54 | 25 |
| Beam | 53 to 57 | 49 | 30 |
| Doublet | 80 to 85 | 61 to 63 | 63 |

**Looked at and left:** vertices of 16 bytes in place of 32. Copying 440 KB a frame is few instructions. What costs is the number of writes and passes.

### OG-12 · What getting a WebGPU picture onto the screen costs (26 December)

Chrome 159, Metal, M5. The pair's `still`, 1600 × 1000 CSS pixels at 2×. These are **million CPU instructions per drag update** in the browser and helpers, renderer processes and graphics process, respectively. The tiny engine uses the same three threads as iron_engine. One change at a time, first from the original opaque canvas, then from premultiplied. Each row is a separate launch, 3 seconds measured after warming the drag. The computer was shared. Counts vary even between repeats. Private targets and missing draws are controls that cannot show the requested picture.

| Tiny engine on WebGPU unless marked | Browser | Page | Graphics | Observation |
|---|---:|---:|---:|---|
| SVG | 2.38 | 2.28 | 1.46 | Same input |
| Opaque, preferred BGRA, one canvas, writeBuffer, single sample, one submit, late acquisition, no labels or timestamps | 2.39 | 2.68 | 8.26 | Draw only on change |
| Repeat | 2.91 | 2.62 | 7.52 | Noise floor for small differences |
| Page thread | 3.04 | 2.56 | 7.33 | Same order as worker |
| Premultiplied | 3.30 | 2.40 | 6.81 | Also cheaper in repeats below |
| RGBA8 | 3.12 | 2.96 | 16.09 | Much dearer |
| Add copy and sampling usage | 3.46 | 2.62 | 7.66 | No clear saving |
| 1× backing | 2.83 | 2.63 | 4.00 | Fewer pixels |
| 540 CSS px tall at 2× | 3.01 | 2.62 | 5.25 | Cost follows backing area |
| Offset by 2 px | 2.91 | 2.62 | 7.51 | Little effect |
| translateZ(0) | 3.00 | 2.65 | 7.50 | Little effect |
| Skip moving value upload | 3.08 | 2.62 | 7.31 | Almost all cost survives |
| Four mapped staging buffers | 3.12 | 2.70 | 7.33 | No reliable gain |
| Extra empty submit | 3.42 | 2.86 | 7.99 | No gain |
| Acquire before upload | 3.48 | 2.65 | 7.68 | Little effect |
| Same draw to a permanent private texture | 2.34 | 2.00 | 1.19 | No presentation |
| Private, no writes | 3.05 | 2.00 | 1.09 | Small upload cost |
| Clear only | 3.82 | 2.68 | 8.04 | Removing geometry is insufficient |
| Acquire alone | 3.37 | 2.59 | 8.75 | Browser still has to present |
| No GPU work | 3.29 | 2.06 | 0.50 | Input, programs and compositor |
| Present on every animation tick | 3.02 | 3.01 | 9.89 | Extra presents per update |
| Labels | 2.93 | 2.67 | 8.31 | Within variation |
| Write timestamps | 2.91 | 2.65 | 7.82 | Within variation |
| 4× MSAA | 3.93 | 2.70 | 8.34 | Single sample still expensive |
| Reset canvas width every frame | 2.86 | 2.65 | 8.48 | No gain |
| Premultiplied, repeat | 2.94 | 2.41 | 7.28 | Reference for following rows |
| Copy private texture to canvas | 3.07 | 2.46 | 8.21 | Presentation remains |
| Scissor to 120 × 120 | 2.99 | 2.41 | 7.81 | Presentation remains |
| CSS clip to middle fifth | 2.98 | 2.46 | 7.87 | Presentation remains |
| 320 × 200 CSS size only | 2.93 | 2.43 | 7.51 | Same backing |
| 320 × 200 backing | 2.94 | 2.41 | 2.24 | Loses detail |
| Present alternate updates | 2.89 | 2.10 | 3.98 | Half as many pictures |
| Explicit BGRA | 2.95 | 2.43 | 7.84 | As preferred |
| Upload initial values only | 2.97 | 2.42 | 7.76 | Unchanged pixels still cost |

On another two pairs the graphics counts were 8.43 and 8.46 opaque, 7.63 and 7.99 premultiplied. The tiny engine now uses premultiplied like iron_engine. Its clear is opaque and all blends preserve that alpha.

In the first run unnamed graphics threads accounted for 6.06 million instructions per update, against 0.15 for SVG and 0.29 for the private texture. In separate three-second `sample` windows 107 of 109 samples on Metal's command queue were in IOGPUCommandQueueSubmitCommandBuffers → iokit_user_client_trap for the visible tiny engine, 60 of 61 in iron_engine, 8 of 9 in SVG and 13 of 13 for the private texture. Sampling identifies where that thread spends time. It cannot attribute instructions inside the kernel. The backing-size and private-target controls implicate submission of the presentable surface. WebGPU gives no guarantee the next canvas texture keeps the previous pixels. Keep the full-size final composition and optimize what goes into it.

### OG-12 · Fewer writes and draws for a changed page (26 December)

iron_engine keeps a selection drawing when its commands and bounds match, skips an unchanged frame transform when there are no moving groups and copies resolved boxes directly when there is no downsampling and the destination allows copies. A moving outline still needs painting. A small item remains at most 64 KiB, but consecutive items can share a 512 KiB buffer. Adjacent edited vertices go together. Changed indices go together independently. Neither upload crosses untouched items. On a sliding list, keep a reused slice that accounts for over half the bytes when compacting the rest.

Chrome 159, M5, iron_engine WebGPU, fast build, `benchmarks/pair/run.mjs`, 2×. Millions of CPU instructions per frame as **total / graphics**. Single runs on a shared computer include compiler work and variable presentation overhead. Small differences are inconclusive. In a separate trace `quicksort` went from 28.1 to 21.1 indexed draws and 11.0 to 7.7 writes per frame. `readouts` went from 58.0 to 18.1 indexed draws and 103.4 to 15.1 writes. `still` went from four writes to three with the same four passes.

| Page | Starting revision `4e88ac3a` | Changed boxes, overlays and uploads | + opacity sheets (trial) | + shared overlay (trial) | Final, four color targets |
|---|---:|---:|---:|---:|---:|
| `still` | 19.7 / 11.1 | 18.0 / 8.9 | 16.7 / 8.8 | 16.2 / 8.4 | 16.4 / 8.5 |
| `quicksort` | 23.9 / 11.5 | 23.2 / 10.6 | 23.0 / 10.7 | 23.4 / 10.6 | 23.5 / 11.1 |
| `day` | 28.5 / 11.7 | 26.4 / 10.1 | 26.8 / 10.5 | 26.5 / 10.4 | 26.7 / 10.6 |
| `faded` | 107.5 / 48.4 | 107.2 / 47.4 | 38.8 / 21.5 | 38.7 / 21.5 | 52.7 / 33.0 |
| `flat` | 31.5 / 10.9 | 27.2 / 8.9 | 28.2 / 9.5 | 27.7 / 9.4 | 28.2 / 9.6 |
| `both` | 39.5 / 10.7 | 37.0 / 9.6 | 37.9 / 9.9 | 37.5 / 9.3 | 37.2 / 9.5 |
| `solid` | 31.9 / 12.3 | 27.1 / 9.9 | 27.3 / 10.0 | 26.7 / 9.6 | 28.0 / 10.5 |
| `sparse` | 18.6 / 9.6 | 18.2 / 9.4 | 18.4 / 9.6 | 17.2 / 8.7 | 17.3 / 8.5 |
| `heat` | 40.8 / 10.7 | 40.1 / 10.2 | 42.2 / 11.1 | 39.9 / 10.3 | 40.4 / 10.8 |
| `spin` | 33.2 / 11.5 | 30.4 / 10.3 | 30.5 / 10.2 | 31.8 / 10.3 | 31.5 / 10.0 |
| `scatter` | 44.8 / 10.2 | 44.8 / 9.6 | 45.0 / 10.1 | 44.2 / 9.3 | 43.8 / 10.2 |
| `readouts` | 54.6 / 12.7 | 51.4 / 10.4 | 50.7 / 10.6 | 57.2 / 11.4 | 51.2 / 11.3 |

The first compaction change failed the rolling upload budget. Keeping the dominant slice restored it. One parallel Metal run timed out waiting for an editor to settle. The full iron_engine suite passed with two test threads. The smoke and retained overlay, box and large-page checks passed at their requested densities. Next tackle the 123 passes per frame on `faded`.

### OG-12 · Fading a fill and its outline together (26 December, first trial)

This iron_engine trial drew outer opacity layers with one solid mesh side by side, in sheets of at most 2048² enlarged pixels in area. **Superseded below** after comparing the result with the starting revision. Each cell keeps the local viewport, scissor, four samples and downsampling of a separate layer. The page reads the finished pixels in painter order, applying opacity once. A single cell takes the ordinary layer path. The sheet lives across refinement tiles but no single shape pins it afterwards. Nested effects keep their individual passes.

A change of opacity can update the layer immediately around an item's triangles. A moving shape keeps those triangles. The new Metal comparison caught a three-byte difference after moving 60 shapes. The previous bounds had enlarged a layer's viewport, changing sample rounding. Use tight bounds for a lone faded shape. The test compares a shared cell with the isolated shape, then edits 60, one and nine shapes against fresh pages at both densities.

On `faded` WebGPU passes fell from 122.7 to 8.0, textures created from 60.1 to 2.0, writes from 114.6 to 66.0, measured separately from the instruction counts above. The full iron_engine suite (160 tests), smoke and both densities of retained overlays, edges, boxes, parts, motion, large pages and editor passed. Next try sharing a box sheet with a moving selection.

### OG-12 · Share the box pass with a moving outline (26 December)

iron_engine prepares changed selection and hover drawings before painting a page. If a solid draw fits in the free bottom right of a box sheet no larger than 1024 × 1024, draw it there at its own scale with four samples. The final pass reads only that corner. A panel can keep showing the corner while another drawing uses scratch space of the same size. The next resolve takes a different target until the panel releases its reference. Complex overlays, those on 3D planes and those without a suitable box pass keep their own target.

In the WebGPU trace `still` went from four passes to three. The corner rarely fits on `quicksort` (3.95 passes) or `readouts` (4). No reliable instruction saving beyond earlier changes. The overlay trial column uses a new `quicksort` run after a Vite reload invalidated the first (five frames). Two low-frame runs during Fourier verification, `sparse` 19.4 / 9.8 and `heat` 43.5 / 11.1, were repeated at 181 frames. Other launches gave `still` 17.5 / 8.8 and `readouts` 55.8 / 10.4. Running the saved iron_engine builds in both orders gave `readouts` 59.9 / 13.3 and 56.8 / 13.8 initially, 51.6 / 11.2 and 51.7 / 10.5 on the first opacity trial, and 51.4 / 10.8 and 57.0 / 10.5 with shared overlays. Graphics work consistently fell. The dedicated workers varied from 34 to 40 even on the same revision.

### OG-12 · Resolve four opacity layers at their original origins (26 December)

**The two trial columns above include a rejected optimization. Use the final column for the verified result.** The first iron_engine sheets matched fresh pages but changed 13–17 pixels by up to three channel levels when compared with `4e88ac3a` in Chrome on `faded` at 1× and 2×. Switching texture sampling methods made no difference. Explicitly rounding vertex positions still missed pixels. Rendering one cell at the origin restored exact matches.

The final version keeps **four color attachments** in one multisample pass. Each gets one fill and outline at the original viewport origin. The fragment shader writes transparent black to the other three, preserving what they hold under source-over blending. Copy the resolved rectangles onto a sheet, downsample once, then composite each in order with its opacity. Only solid outer layers up to 512 enlarged pixels on each side share the pass. Scratch for four attachments and their resolves is bounded at 20 MiB. For `faded` this takes 21.9 passes, 60 copies, four new textures and 66 writes per frame. Compare 122.7 passes, 60 textures and 114.6 writes initially. For `scatter` the first final run overlapped the screenshot checks and measured 47.4 / 10.5 at 156 frames. The table uses the repeat alone at 181 frames. There is no clear change on that page. Next reduce the remaining one mesh upload per moving layer. The visible 3200 × 2000 WebGPU canvas still costs about 7–8 million graphics-process instructions even in the tiny engine.

Compared Chrome RGB screenshots of `still` and `faded` on iron_engine with the starting WebAssembly binary at the same two drag positions (180 and 353 document pixels), at 1× and 2×. All eight matched exactly. All 161 iron_engine tests passed with two test threads. Metal compared each color attachment to an isolated render, a shared outline to a fresh page after moving and recoloring, and two separated edits to the same number of adjacent edits. The two pairs each sent exactly twice the bytes of one edit. In a separate stress run a selected ellipse at 48 fractional positions per density matched a fresh page all 96 times, including 94 uses of a shared corner.

Smoke passed all six checks. Across the changes the retained editor, overlays, boxes, edges, parts, motion, large pages, planes and images passed at both densities. Images required a retry after the Vite reload. The other available retained scripts passed except `retained-trace.mjs`. Its first four modes passed, then its burst test clicked the inspector covering the slider. The starting binary reproduced the timeout. Moving the inspector aside in a temporary copy made the burst and archive checks pass. The pan check used 32, 512 and 2048 shapes. The private Coax fixture for cost and Coax pan and the scaled LG setup for pass controls were unavailable.

### What was left of `OG-11`: `OG-11e` (26 December)

**Text placed by a point is built** ([text.md](text.md) §9.1). A program gives the place, and the engine measures.

**Real groups are not built, and wait for the user.** A group is worked into its shapes' own places and opacity, by signals, so a grouped shape follows the same rules as any other. What that costs is on the pair's new page `group`, 120 still bars in a group that moves:

| Million instructions a frame | Iron | Plain | Over the page with the handle alone |
|---|---:|---:|---|
| `group` | 20.7 | 8.7 | 4.5 and 2.1 |

A real group would take about 4 of the 4.5. It needs an item that has another parent than the list it is in, which some ten places take for granted: the reference expansion, contexts, paths for agents, tables, selection. An estimate is 250 to 350 lines where this step has 100, and none of the 43 demo programs uses a group. **By the rule of this plan that is a stop:** ask first.

### What the council found in the code (26 December, first round)

Two reviewers read the finished change and tried to break it: Opus 5.6 gave 6 of 10 and Astra 6.3 gave 4. What they reproduced is fixed, each with a test that fails without it.

| Where | What was wrong |
|---|---|
| **Drawing** | What an edit asked of each item was kept in two lists by its number, and only one followed when others left. It is one list now (`Redrawn`) |
| | A large group that began to move in the edit that changed its first shape wrote past the end of a buffer |
| | Shapes in the middle of a group that went far were taken for off the page: what each stretch covers was worked out where the edit was, and not after it (`Cover::first`) |
| | A copy exactly on another shared its place in the buffer, which is written over since `OG-12` |
| | Three changed boxes side by side could give a place before the picture's corner that the draw could not say |
| **Programs** | One that failed at first said nothing and never drew: the store waited for a first whole picture, and the worker thought it had sent it |
| | An action that threw took the rest of that frame's changes with it, and the actions after it |
| | What an action set was written over a later edit. It is refused now, and says so, and the program is told the document's inputs again |
| | One that rested woke without those it follows |
| | A formula between two programs had the first one's outputs once and no more |
| | One that fails gives those that follow it what it last gave, as the store does |
| | An edited `ui.buffer` did not reach another program. `ui.state(() => x())` came back as it was after a rest although `x` had changed |
| | What is no data (a bigint, a record in itself) failed every program asked with it |
| | A loop beside `defineModel` or in a clock's `while` was no program's, so nothing stopped it |
| **Values** | A `get` in a `get` was not run again when the record ended at another field, though each has its own default |
| | A text placed by its line in a box a layout makes taller was placed for the box it had |

The two small gaps of `OG-10` and `OG-12` are closed with them: a formula reads its inputs in their order, whatever their number, and what is kept of each drawing is looked through only once half of it is new.

### The second round (26 December)

Both read `a7b981ad`. Opus 5.6 gave 7.5 of 10, Astra 6.3 gave 6. The drawing held against far harsher random edits than before, and nearly all that was left is at the worker's edge, where the runner, the worker and the store each think they know what was said. What they reproduced is fixed, with tests.

| Where | What was wrong |
|---|---|
| **Actions** | One could go to another program put in its place, or write where its input no longer comes from. One called right after an edit, before any frame, went with the input from before it and was refused |
| **Rest** | Programs were put away one by one, so one could be read after what it follows was gone. State began again, or did not when it should. State that cannot begin stopped the whole run |
| **Links** | A link to another output with the same value was not told |
| **Failing** | What a failed step did reached those that follow it, half a change of a buffer too |
| **Data** | A name, an action's answer or a path that is no data ended the run for every program. Each now fails by itself: what of it was written is taken back |
| **A new worker** | Outputs sent only once were gone after a restart. All are sent again |
| **Outputs** | One that became nothing kept its last value |
| **3D** | A part scaled flat could pass for one that stayed |
| **Groups in groups** | When both moved, the inner one's shapes went with the outer one, or the outer one's place was taken from a shape the inner one carried. This is older than the change |

The random test of pages now has a group in a group, and sees the fresh page from where the kept one is: a page that opens fits itself, which had passed for wrong pictures.

### A wider set of pages (26 December)

The six pages the engine was tuned on said little about others, so there are 22 more (`benchmarks/pair`): ten written without looking at the engine, and twelve of what Iron is for, three of them walkthroughs of algorithms. Measured with the engine as it was, Iron over plain:

| | Mean | From | To |
|---|---:|---:|---:|
| The six it was tuned on, without the handle alone and the group | 1.07 | `bars` 0.83 | `solid` 1.36 |
| Ten more | 1.55 | `spin` 0.71 | `faded` 3.94 |
| Twelve scenes | 1.79 | `swings` 0.95 | `replay` 3.04 |

**The more a page changes, the nearer Iron is.** A light page pays for the frame itself: some 8.6 million instructions more than the plain page, of which 7 in the graphics process. Beyond that, `readouts` lays out and uploads each changed number by itself, and `faded` draws a layer for each see-through shape with a line. These are next: the frame and the layers in the drawing, the numbers in the text.

### What is left, and whose it is (26 December)

| Over the handle alone, million instructions a frame | Iron | Plain |
|---|---:|---:|
| 120 bars | 5.9 | 20.2 |
| Flat page | 10.9 | 20.7 |
| 3D alone | 10.5 | 13.7 |
| Both | 20.5 | 28.8 |

**What a program changes costs Iron less than it costs the plain page.** What is behind is the frame itself: 16.2 million with the handle alone, where the plain page has 6.6 and the tiny engine 12.7. Of those 16.2, the page's own process has 5.3 and the graphics process 8.4. Chrome spends some 5.4 million more in the graphics process on a page that shows WebGPU than on one of SVG, the tiny engine's too. So a page where next to nothing changes will not be level with SVG, and 3D alone is 1.3 times. About 3.5 million a frame is Iron's own to win.

### Defects carried over from replaced plans

A plan that is replaced must say what became of each.

| Found | Where | Now |
|---|---|---|
| Repeats grow with the square of the items | `incremental-models.md` §2, `IM-1` | `OG-10`. It was lost when that plan was replaced |
| All 22 readers of a shape's record visited | `incremental-models.md` §1 | `OG-11` |
| Scene records and templates | `OG-5` | `OG-11` |
| The beam's layout | `OG-6` | `OG-10` |
| A width that changes becomes new path text, sent, read and cut again | "Why Iron is still slower" above, `scene.ts` | `OG-11`: a rectangle is a rectangle |
| A program makes a whole shape again for one property | above, `live.ts` `item` | `OG-11a` |
| A formula with a declared type finds the port by name and reads its type's text on every run | council, `types::declared` | `OG-10` |
| One changed number of a 3D pose reads all nine again | council, `scene3d.rs` | `OG-11b` |
| Each change searches the held programs, and each run flushes them all | council, `query.rs` `stir`, `live_models.ts` | `OG-11d` |
| A program's whole input is made and compared for one changed field | the user's question, `query.rs` `tell` | `OG-11d` |
| What reads one output of a program runs when any changes: other programs, and formulas too, which are followed only as far as `data` (one of 100 outputs changed, 107 formulas ran) | the same, `live.ts`, `graph.rs` `same_to`; formulas by `benchmarks/scan` | `OG-11d` |
| One item moved sends the order of the whole scene | the same, `live.ts` `flush`, `pack.ts` | `OG-11c` |
| A fourth program in a chain is a frame late, and a program can run on a mix of new and old | the user's question, `editor.rs`, §1 | `OG-10b` |
| A press or a mouse that passes searches the page's items from the top | council, `panels.rs` `hit` | open: 0.01 ms a move with 100 shapes, 0.09 to 0.15 with 1,000. An index of boxes when a page needs it |
| Each edit asks every child of the page whether it is a main definition | `benchmarks/scan`, `editor.rs` `view_focus` | open: small, 1,000 lookups |
| A linked program whose size alone changed did not say so | council, 25 December | fixed, with a test |
| One 3D solid moves and the page places all its program's solids again, since a change to `repeat.each` is taken for a change to what is in it: about 2 ms of a 4.7 ms step with 1,000 solids | `benchmarks/scan`, `scene3d.rs` 458 | `OG-10`: what was made, removed or reordered is already told apart. `OG-11b` stops the list being written at all |
| One item joins a list and the whole list is made again: keys, order, views, the page's index, the packet. 0.9 ms with 100 items, 4.2 with 1,000 | `benchmarks/scan`, page `joins` | `OG-10` takes the squares out, `OG-11c` the owner's part, `OG-12` the page's index |
| What was published is found by name, twice | council, `graph.rs` `publish_delta`, `driven` | `OG-11a` |
| A program linked straight to another sees its new answer beside an old value from Rust | council, `live_models.ts` `link` | `OG-10b` |
| The runner copies all a program was told, and sends the table of owners, on each run | council, `live_runner.ts` | `OG-11d` |
| The bounds of every solid are looked through when one moves | council, `scene3d.rs` `whole`, `lighting` | open, with 3D's passes |
| One of 256 neighbours changes and all are placed again; seen also for plain nodes, not only for programs | `benchmarks/scan`, page `nodes` | fixed in `OG-12`: only the one is written |
| Every frame looks at every kept drawing to see whether its owner lives | `benchmarks/scan`, `mesh.rs` `collect` | fixed: only once half of them are new |
| Every 3D solid is recorded again each frame, for the picture and for its shadow | `benchmarks/scan`, `forward.rs` | left: a plain three.js page does it too |

**A search for more of the same** ([`benchmarks/scan`](../../benchmarks/scan/README.md), 25 December). One thing changes on a page of many, at two sizes, and every line that ran is counted: a line that runs more on the larger page is a scan, suspected or not. Native, the engine's thread, without the card or the browser:

| Page | What there is many of | Small, ms a step | Large, ms a step |
|---|---|---|---|
| `shapes` | 100, 1,000 shapes of one program | 0.42 | 1.94 |
| `texts` | 100, 1,000 texts of one program | 0.40 | 1.89 |
| `solids` | 100, 1,000 solids of one program | 0.64 | 4.73 |
| `joins` | 100, 1,000 items, and one more each step | 0.93 | 4.22 |
| `first` | the same, each new one at the front | 2.24 | 13.55 |
| `linked` | 4, 40 programs, each reading the one before | 0.35 | 1.06 |
| `nodes` | 100, 1,000 of the document's own nodes | 0.31 | 0.35 |
| `programs` | 10, 100 programs that stand still | 0.33 | 0.37 |
| `outputs` | 10, 100 outputs of one program | 0.29 | 0.39 |
| `inputs` | 10, 100 inputs of one program | 0.29 | 0.31 |
| `boards` | 10, 100 other pages | 0.29 | 0.28 |

The same with other things done, on pages of the document's own nodes:

| What is done | Small | Large |
|---|---|---|
| The mouse passes over shapes | 0.01 | 0.09 |
| One node is edited | 0.22 | 0.28 |
| One node is added | 0.32 | 0.62 |
| That is undone, and done again | 0.34 | 0.57 |

**The graph's middle holds: nodes, inputs and other pages cost almost nothing more.** What grows is where a program's list enters the document, and what 3D does with it. A step passes when its rows stop growing, but for lines on a list of those allowed. **It is a search and not yet a gate:** `OG-9` makes it fail by itself on a new line, adds an item that joins at the front and in the middle, a 3D join and linked programs, and holds counts that do not grow, such as the 256 neighbours, to a number. Not searched: panels open beside the page, typing, loading, a group moved, two pages of one program.

**Each step is worth having alone.** After `OG-1` every formula in Iron is faster, even if nothing else is built.

## 7. What would stop it

Between "done" and "stop" the answer is the same everywhere: find out why, and ask.

- **`OG-1`,** if 1,000 formulas take more than 1.5 ms with everything in place.
- **`OG-2`,** if after two rounds of changes agents still get signals wrong clearly more often than `run()`. The engine's side stands whatever the program's side looks like.
- **`OG-3`,** if the doublet stays above 9.5 ms.

## 8. Why JavaScript has signals of its own

The user asks why the JavaScript side is not a thin wrapper on the Rust graph: `ui.derived(f)` makes a Rust cell whose program is `f`, and `D()` reads a Rust cell. **A function written in JavaScript can only run in JavaScript,** so Rust would call across for each one.

| | |
|---|---:|
| Rust calls a JavaScript function on the same thread | 7 ns |
| A round trip between two threads | 5,000 ns |

On one thread that is cheap. On two, the doublet's 268 functions would cost 1.3 ms and more. So it needs the models on the engine's thread, and then a program that never ends stops the engine, and native, where the engine is not in a browser, needs a JavaScript engine of its own.

**And there is little to gain.** Council suggested the best form of it: a model is still one cell with signals inside, called on the engine's thread, with the same bytes. Both were built and timed on the doublet: **4.0 ms from input to settled on its own thread, 3.9 on the engine's.** The gap
all of us expected, about 1 ms, came from comparing a worker with a page's main thread, and not from crossing. So the models keep their own thread and its protection, and the choice stays out of the API, should it ever change.

## 9. Considered

- **Taking Leptos's graph** (MIT). It took 2.8 ms on the first test, against 2.5 for Iron today: every cell has a lock, and a formula leaves and rejoins its inputs' lists on every run. Its ownership is worth copying: a scope that frees what it made.
- **Marking and then asking, in Rust too,** as Svelte and Leptos do. It needs no heights, and it walks everything downstream on each change, including what an equal value would have spared. Rules that write many cells, and models that answer later, need an order anyway.
- **A JavaScript engine compiled into Iron.** 40 to 150 times slower than the browser's without its compiler.
- **A real web page as a component.** Still worth its own design, for work that needs no picking or overrides inside.

## 10. Council

GPT Astra 6.3 and Claude Opus 5.6, high effort. Round 1 (`8ce841e7`): both *go with changes*, 6/10. Both found that a height gives order but not readiness, that messages need a run number and a generation, that layout and a model can feed each other, that sleeping needs two marks, that heights must come down as
well as go up, that a failure in the signals library spreads, and that the large-page comparison was unfair. Both would build models on their own thread. All are answered above.

Round 2 (`60c3291d`): *go with changes*, Astra 7.5/10 and Opus 7/10. Both agreed the shape is right and that models keep their own thread. They found that a slow model would have starved its readers through a whole drag, that a model reading its own size could never be ready, that two cells
trading places would have looked like a loop, that a refused answer must take those built on it with it, that an action must outlive its picture, and that the forecast was about 1 ms hopeful. The rules above answer these. The graph's were built and tested in the prototype, the slow model's and the
size loop's in a small simulation (`settle.mjs`), and the rest are tests for `OG-1` and `OG-3`. There was no third round.

**On `OG-9` to `OG-13` (25 December), the same two at high effort.** Round 1 (`e824c043`): both *go with changes*, Opus 5.5/10 and Astra 6/10. Both: Iron is converging in the middle of the graph and not yet at its ends; the drawing list must not own a program's shapes; the counts find waste and are not a score; the small repairs come first; 3D features are separate. Opus found that writing leaves had been designed and measured and was left out, the searches that grow with the square, bounds nobody reads, and neighbours placed again. Astra found that the heatsink's plain page draws no body, that formulas still ask for their inputs by name, that a size alone was not sent, and that the size of a stretched group needs a rule. They differ on order: Opus would write leaves at once, Astra would change drawing first and try one kind of shape. The draft takes one kind first, then all, then drawing.

Round 2 (`0ec8063e`): both *go with changes*, Opus 7.5/10 and Astra 8/10. Both: `OG-9` can start, and `OG-10` after its baselines; no further design round is needed for either. Both found that cell numbers are given out again, that `graph_ms` holds the wait for programs, and that the rule for sizing would not have let the beam's layout sleep. Opus found that nothing said where a program's values live when no node shows them, that rules of model signals §2.1 had been dropped (overridden leaves, edited templates, the schema), that the random history test covers no failure, override or undo, and that the forecast compared with a page that carries our own runtime. Astra found that a page with a 3D picture never patches, a third list search, and the need to take an answer whole. All are answered above. One suggestion was tried and does not hold by itself: with the 3D picture gone, as many items are placed. 

Round 3 (`e492c4b5`), after the search and with the user's question whether this is whack-a-mole: both *go with changes*, 7/10. **Both say it is not:** most rows of the table come from three causes, a change widened, an owner or list treated as one thing, and drawing invalidated in blocks. Both warn that the search looked mostly at programs and says nothing about the gap to a plain page. **Neither believes in 20% from this plan;** both propose 1.5 times. Both reject 200 lines and 0.5 ms for `OG-11c`, call the search a detector and not a gate, take `OG-13` and `OG-14` out, and expect the seams to be redone unless their contracts are tested together now. Opus: a program's group has no parent to live under (`views.rs` `parent_of`), so the item's table must be designed once, in `OG-11a`; keys made between neighbours fail the oracle; `OG-11b` was four projects. Astra: readiness decided in Rust does not stop a mix through a direct link; the circle in the plan disagreed with Iron's ellipse; prove one rectangle drawn without its neighbours before every kind. Opus would build joining before groups, Astra would defer it until flat lists pass: the draft does both. Checked in the code before they were taken: the parent, the oracle, the two finds by name, the late answer, the runner's copy, the ellipse. **Astra's test of the ceiling** was done in a cheap form, the page `still` above. A replay of recorded changes into drawing alone was not done; `OG-11a` answers it with one kind.
