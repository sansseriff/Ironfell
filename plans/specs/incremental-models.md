# Incremental models

**Status:** a design, 23 December 2026. Nothing here is built. Work keys `IM-0` to `IM-6`.
**Covers** a code model's answer, from an input that moves to the shapes that are drawn.
Whole-document reads (the Tour, Layers, the Inspector) are a separate piece of work.

**The rule this design sets:** a model may describe its whole picture on every run. What the
engine then does must follow **how many values changed**, not how many were described.

## 1. What a frame costs now

iron_engine at ccc39148, fast build, M5, headless Chrome 159, 2×, the demo with
the Tour closed. Two drags of 1.3 s each, pointer moving every 7 ms, no builds running. A
sampling profiler (150 µs) put every sample of the engine's worker into one stage. ms per drawn
frame. Treat differences under about 0.2 ms as noise.

| Stage | Beam load | Doublet rim | Filter cutoff | Grows with |
|---|---:|---:|---:|---|
| **Waiting** for the models | 1.1 | 3.1 | 1.4 | what the models compute, plus their packing |
| Asking: writing the models' inputs | 0.3 | 1.4 | 0.8 | program text, theme colours, linked data |
| Receiving: JSON | 1.0 | 0.9 | 1.2 | **items described** |
| Receiving: building values | 0.6 | 0.5 | 0.6 | **items described** |
| Repeats | 0.3 | 0.4 | 0.3 | **items described**, squared (§2) |
| Queries and clocks | 0.2 | 0.3 | 0.4 | values compared: described |
| Evaluating bindings | 4.1 | 2.8 | 1.5 | items changed × **every field they have** |
| Layout | 1.4 | 0 | 0 | every item in a model's box, if any changes |
| Recording, triangles, 3D rows | 1.8 | 2.2 | 1.6 | shapes changed |
| Composing and submitting | 0.6 | 0.8 | 0.5 | passes |
| Panels asking for values | 0.4 | 0.7 | 0.7 | open panels (the other piece of work) |
| Everything else | 1.0 | 0.7 | 0.6 | |
| **Working, in all** | **11.7** | **10.7** | **8.3** | |

The models' own thread, in the same frames: running the program took 0.2, 2.0 and 0.5 ms.
Normalising, keying and packing the answer took 0.8, 1.1 and 1.0. So for the beam and the filter
most of the wait is not the model's arithmetic.

**What was described, and what changed.** Every answer of the same drags, compared with the one
before it, per frame:

| | Items described | Items changed | Bindings woken | Bindings whose field changed | Answer | The scene's changes |
|---|---:|---:|---:|---:|---:|---:|
| Heatsink airflow | 176 | 32 | 757 | 79 (10%) | 67 kB | 2 kB |
| Beam load | 301 | 196 | 3,355 | 675 (20%) | 125 kB | 21 kB |
| Doublet rim | 235 | 116 | 1,615 | 175 (11%) | 103 kB | 15 kB |
| Filter cutoff | 256 | 23 | 545 | 50 (9%) | 101 kB | 6 kB |
| Solar | 135 | 11 | 261 | 23 (9%) | 80 kB | 14 kB |
| Ising T | 98 | 11 | 260 | 18 (7%) | 80 kB | 42 kB |

Binary geometry is not in these counts. The doublet also sends 186 kB of it per frame, and the
airflow 390 kB, on every run whether or not it changed.

**What is asked.** 21–89 kB goes to the models per frame. Their own inputs are 0.3–1 kB of that
(Ising 4). The rest is the program's source, sent every time (11–24 kB), the theme's colours, once
per model (2–16 kB), and data that the models' worker made itself a moment earlier (1–53 kB).

**Made-up models, to separate the two costs.** N squares, of which K move. ms per drawn frame:

| N described, K changed | Receive | Repeats | Evaluate | Record | Working |
|---|---:|---:|---:|---:|---:|
| 50, 1 | 0.2 | 0.1 | 0.2 | 0 | 1.4 |
| 200, 1 | 0.7 | 0.3 | 0.3 | 0 | 2.0 |
| 800, 1 | 2.5 | 1.8 | 0.4 | 0 | 5.7 |
| **3,200, 1** | 7.5 | 20.9 | 1.9 | 0 | **39.8** |
| 800, 50 | 2.6 | 1.7 | 1.7 | 0.4 | 7.6 |
| 800, 200 | 2.6 | 1.7 | 5.3 | 1.4 | 12.6 |
| 800, 800 | 2.5 | 1.9 | 19.9 | 5.6 | 33.4 |

One moving square should cost the same in every row of the first four. From 50 to 3,200 it costs 29 times more.

## 2. Why: three faults, and two smaller ones

The first reading was that unpacking the scene and re-expanding the repeat is the main cost. That is
true of large scenes. In the demos it is a fifth to a third of the work. On the beam and the doublet the
second fault costs more.

1. **An answer has no memory of the last one.** The worker sends everything. On the web an
   answer with columns is written to JSON three times and read back three times
   (`packAnswer`, `answer_buffer.ts`, `collect_queries`), then built into values and compared.
2. **An item is one value.** `repeat.item` is a single leaf holding a record. When a text's `x`
   moves, all of the item's bindings run: the outline, fill, stroke, width and dash of the three
   nodes its template makes. That is about 25 µs an item.
3. **The two sides don't remember what the other holds.** The engine sends back source, colours
   and data that the worker already has.
4. **A model's box is measured by walking its shapes** (`layout.rs`, `content_bounds`), although
   the worker has already worked out each item's bounds.
5. **Plain defects.** `settle_repeats` looks for each old leaf in a list of the new ones, so its time
   grows with the square of the items. Any change to a raster makes its whole page project again
   (`panels.rs`, `FacetKind::Raster => return Err`), which is most of Ising's drawing time.

## 3. The design

**Nothing changes for a program.** It still returns `{ data, scene }` in full. There is one new
fact shared by both sides: the **revision** of an answer.

### 3.1 The worker sends what changed

The worker keeps the last few normalised answers of each model, by revision. A request names the
revision the engine holds. The answer is the difference from that one:

```
request  { node, seq, holds: 41, inputs }
answer   { node, seq, from: 41, to: 42,
           scene: { removed: [ids], added: [records], changed: { id: { x, text } }, order?: [ids] },
           outputs: { fc: … }, box?: [w, h] }  + number columns
```

- **It cannot drift.** The engine applies an answer only if `from` is the revision it holds. If not, or
  if the worker does not have it (it was restarted, the document was replaced, an answer was dropped), the next
  answer is a full one, which is the same message with `from: 0`. There is no log to replay and
  no order to keep: a difference is always between two whole answers.
- **Items are compared by key, fields by value.** `order` is sent only if the keys' order changed.
  Numeric arrays are compared as arrays and sent only if they differ.
- **Unchanged items skip normalising.** An item whose raw fields equal last time's keeps its record.
- **An identical answer is a few bytes** and wakes nothing. On the filter 48 of 76 plot answers were.
- **The answer is written once and read once.** The worker writes the bytes, and Rust reads them.
  The engine worker's JavaScript looks only at a fixed header (batch, node, sequence). Numbers in rasters
  travel as columns, not as JSON.

### 3.2 The engine wakes the readers of the fields that changed

The item stays one leaf, so overrides, picks, undo and agents see what they see today. A change
to a record leaf now carries **which fields** changed. A binding that reads a record only through
named fields (`item.x`) is woken only if one of them is among them. Anything that reads the whole
record is always woken. The fields a formula reads are found once, when it is installed.

A binding that is only `item.x` is written directly, without the evaluator's queue. That fast path
exists today for 3D poses alone (`Reactive::invalidate`). It becomes the general case, and the special one goes.

This helps every repeat over records, not only models.

### 3.3 A repeat over a model takes the difference

`repeat.source` names the model and which of its lists to draw. It replaces the formula
`get(#m.query.value, 'scene', list())`. The repeat touches the added, removed, moved and changed
keys. Order, `repeat.omit` and keyed overrides work as now. Repeats over ordinary formulas keep
comparing their list, in time proportional to it.

### 3.4 Outputs are separate, and data stays where it was made

- `query.value` holds the model's outputs only, by name. The rule in §3.2 then gives named outputs for
  free: a readout of `cutoff` sleeps while `curve` changes.
- An output reaches the engine as text and is parsed when something first reads it. The doublet's
  ray trace is 29 kB per frame that only other models read.
- A link from one model to another names the output and its revision. The worker reads its own copy,
  frozen so that one model cannot alter it for the next. A model whose inputs and linked
  revisions are all unchanged does not run.
- Source text and theme colours are sent once per worker, and again when they change.
- If the worker is replaced, the engine asks again for whatever is unanswered, in full. The native
  host already does this. The web loader's own copy of that logic goes (`retrySources`).

### 3.5 Layout and drawing

- The worker sends the scene's box when it changes. Layout reads that. It measures the shapes itself
  only if a person has overridden one of the items.
- A changed raster redraws its own shape. It does not project the page.
- Triangles for a glyph are kept per font, glyph and size range. Most shapes re-recorded on
  the filter are numbers in labels.

### 3.6 What existing models get

Everything above except better decomposition, with no change to their programs. The demo file is
regenerated for the new schema. Estimates from the stages in §1, to be replaced by measurement:

| | Working now | Working, estimate | Waiting now | Waiting, estimate |
|---|---:|---:|---:|---:|
| Heatsink airflow | 8.6 | 4.5 | 2.6 | 2.1 |
| Beam load | 11.7 | 4.9 | 1.1 | 0.6 |
| Doublet rim | 10.7 | 4.8 | 3.1 | 2.4 |
| Filter cutoff | 8.3 | 3.6 | 1.4 | 0.8 |
| Solar | 8.8 | 4.1 | 2.7 | 1.8 |
| Ising T | 7.6 | 2.9 | 1.4 | 0.7 |

**This does not reach 1–2 ms on these pages.** An orbit with no models costs 1.3 ms, and a small
model that moves one shape 1.4. That is the floor today. What stays above it here is real change
(the beam moves 170 boxes), the panels' reads (0.4–0.8 ms, the other piece of work) and drawing.

## 4. What agents are steered to do

Returning the whole scene is the ordinary way, and it stays the right one. No rules about
keeping old objects or writing patches. Two things still cost: how long the program runs, and
values that really change.

- **One deforming thing is one mesh.** The beam is 168 boxes, all of which move on every step. As one
  mesh with a colour per vertex it is one item and two columns. This is the only demo that needs its model rewritten.
- **Prefer the library** for plots, tubes and copies, whose unchanged parts are the same objects.
- **Separate physics from pictures**, with named outputs. Then a colour change does not run the
  physics. The demos already do this.

**A cost report,** so that this is seen and not remembered. `iron.verify()` already ends a turn. It will
also open the page in the detached engine, move each slider and drag ten steps, and add:

```
cost of a drag, per step
  load        2.1 ms engine · 0.4 ms models · 6 models ran
  ⚠ "beam 3D model": 170 of its 177 items change on every step. Draw them as one mesh
    (ui.mesh3d with positions and colors).
  ⚠ "planner page": 6.2 ms to run. Move what does not depend on `peak` into its own model.
```

A warning appears for: more than 100 items changing per step, a program over 2 ms, more than
100 kB of changed columns, a model that ran and changed nothing on most steps, or a page over its budget.
Counts are exact. Times are labelled as this machine's.

## 5. Budgets as checks

**Counters, which are exact** and fail on any machine. They live in `frame_stats` and in Rust tests:
`items_described`, `items_changed`, `fields_changed`, `bindings_run`, `ask_bytes`, `answer_bytes`,
`page_projections`.

1. **The slope test.** 1 of N squares moves, for N = 50 and 3,200. Everything except
   `items_described` must be equal. This is the test that would have caught the problem.
2. **The proportion test.** On each demo drag, `bindings_run` for scene items is at most the number of
   bindings whose field changed.
3. **The size test.** Each demo asks for at most 6 kB a frame. An answer is at most twice the size of its changes.
4. **The truth test.** After every step of a random sequence (values, keys added, removed and
   reordered, overrides, undo, a worker restart, dropped answers) the store and the pixels equal those
   of a fresh document that got full answers.

**Times, on this Mac,** run alone. *Frame* is working plus waiting, since both block the engine's thread.

| | Median | 95th percentile |
|---|---:|---:|
| Holds 60 Hz (16.7 ms) | 8 ms | 11 ms |
| Holds 120 Hz (8.3 ms) | 4 ms | 6 ms |

The rest of each interval is for the browser and the GPU. Every demo should pass the 60 Hz row after `IM-3`.
By the estimates above, Ising and the filter come near the 120 Hz row and the other four do not: each would
frame at 5.5–7.2 ms. They need less model time or less real change.

## 6. A review of the merged work

Asked for plainly: which of it is by construction, and which was a patch.

**Structural, and stays.** Pages patch the shapes that changed and draw only changed boxes. 3D scenes keep
their rows and share them between cameras (`TD-2`). Shadows are redrawn only when a caster moves (`TD-6b`). Geometry
keeps separate GPU streams. A chain of models answers in one trip, in the frame that asked.
Orbiting at 1.3 ms is the evidence.

**Local fixes, to replace.**

| | What it did | What replaces it |
|---|---|---|
| Matching linked inputs after the fact (`reconcile_links`, #38) | Hides that the engine and the worker hold the same data without knowing it | Links by revision (§3.4) |
| Binary columns beside the JSON (#40) | Made geometry cheap to read, but still sends all of it on every run, by a side channel (`PointPackets`) | One answer that holds only changed columns (§3.1) |
| A fast path for 3D poses (`TD-1`) | Avoided the cost of nine axes for one facet | Field changes for every record (§3.2) |
| Reusing an equal series by its position (#40) | Misses after a reorder | Comparison by key in the worker |

**What we missed.** The performance work was judged by frames drawn per second. At 60 it looked
finished while using most of the frame. The 3D plan set exact limits for GPU work and none
for the work before it. I approved those checks. They would have passed with the numbers in §1. The
rule in §5 is the correction: a claim that cost follows change needs a test that varies the size.

## 7. Building it

Each step lands alone, deletes what it replaces, and is measured with the same drags.

| Step | What | Done when | Net lines |
|---|---|---|---:|
| `IM-0` | Counters, the slope, proportion and truth tests, the drag profile as a checked-in script | They run, and record today's failures | +350 |
| `IM-1` | Ask only for what the worker lacks. Repeats in linear time. A raster redraws itself | At most 6 kB asked per frame on all six drags. 3,200 items, 1 changed: repeats under 6 ms (from 21). Ising: no page projections | +150 |
| `IM-2` | Field changes and direct bindings (§3.2) | The proportion test passes. 800 items, 200 changed: evaluation under 1.5 ms (from 5.3) | +200 |
| `IM-3` | Answers as differences, repeats by source, outputs by name (§3.1, 3.3, 3.4). Schema bump | The slope, size and truth tests pass. Every demo holds the 60 Hz row | +500 |
| `IM-4` | The scene's box from the worker, glyph triangles kept | Beam: no layout run in the drag. Filter: triangles under 0.4 ms (from 1.0) | +200 |
| `IM-5` | The cost report in `iron.verify()`, the prompt, the beam as one mesh | A page built with 200 moving boxes gets the warning. The beam's drag changes fewer than 40 items | +300 |
| `IM-6` | Measure again, decide what 120 Hz still needs | §1's tables, before and after | 0 |

About +1,700 lines, of which 350 are tests and 300 the report. `IM-3` is the largest and riskiest step.
It adds about 1,000 lines and must remove about 500. `IM-1` and `IM-2` do not depend on it and help every
page by themselves. If `IM-3` passes +700, stop and ask.

## 8. Considered, and not proposed

- **Asking programs to return patches,** or to keep their old objects. It is easy to get wrong, silently.
- **A graph cell per field.** 800 items of 25 fields would be 20,000 cells. A set of changed fields on the
  existing leaf does the same.
- **Drawing scene items outside the graph.** Overrides, picks, undo and agents would need a second copy
  of the truth. That is what [the patch-algebra post-mortem](../notes/postmortem-universal-patch-algebra.md) warns against.
- **Running models inside the engine's thread.** It would save the wait, and give up the sandbox and
  the browser's JavaScript compiler.
- **Fewer nodes per item.** Each 2D item makes three nodes and shows one. After `IM-2` the idle two cost
  nothing in a drag, only when the page opens. Measure that first.
- **Several model workers at once.** Useful where independent models are slow. None of the demos' chains
  would gain much.
