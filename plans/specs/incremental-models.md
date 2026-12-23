# Incremental models

**Status:** a design, 23 December 2026. Nothing here is built. Work keys `IM-0` to `IM-6`.
**Superseded in part:** [model signals](model-signals.md) replaces the design and the build plan (§3, §7). The measurements, checks and review here stand.
**Covers** a code model's answer, from an input that moves to the shapes that are drawn.
Whole-document reads (the Tour, Layers, the Inspector) are a separate piece of work.

**The rule this design sets:** a model may describe its whole picture on every run. What the
engine then does must follow **how many values changed**, not how many were described.

## 1. What a frame costs now

iron_engine at ccc39148, fast build, M5, headless Chrome 159, 2×, the demo with
the Tour closed. Two drags of 1.3 s each, pointer moving every 7 ms, no builds running. A
sampling profiler (150 µs) put every sample of the engine's worker into one stage. ms per drawn
frame. Treat differences under about 0.2 ms as noise.

These are averages, not one frame followed from input to submit; `IM-0` adds that trace. On the beam,
doublet, airflow and Ising pages every round of answers drew a frame. The filter drew on 54 of 76 rounds
and solar on 29 of 77, so their figures include rounds that drew nothing. Per round they are lower: the filter
6.2 working and 1.0 waiting, solar 3.3 and 1.0.

| Stage | Beam load | Doublet rim | Filter cutoff | Grows with |
|---|---:|---:|---:|---|
| **Waiting** for the models | 1.1 | 3.1 | 1.4 | what the models compute, plus their packing |
| Asking: writing the models' inputs | 0.3 | 1.4 | 0.8 | program text, theme colours, linked data |
| Receiving: JSON | 1.0 | 0.9 | 1.2 | **items described** |
| Receiving: building values | 0.6 | 0.5 | 0.6 | **items described** |
| Repeats | 0.3 | 0.4 | 0.3 | **items described**, squared (§2) |
| Queries and clocks | 0.2 | 0.3 | 0.4 | values compared: described |
| Evaluating bindings, with waking them | 4.1 | 2.8 | 1.5 | items changed × **every field they have** |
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
before it, per round of answers. Bindings are counted from the template, not observed:

| | Items described | Items changed | Bindings woken | Bindings whose field changed | Answer | The scene's changes |
|---|---:|---:|---:|---:|---:|---:|
| Heatsink airflow | 176 | 32 | 757 | 79 (10%) | 67 kB | 2 kB |
| Beam load | 301 | 196 | 3,355 | 675 (20%) | 125 kB | 21 kB |
| Doublet rim | 235 | 116 | 1,615 | 175 (11%) | 103 kB | 15 kB |
| Filter cutoff | 256 | 23 | 545 | 50 (9%) | 101 kB | 6 kB |
| Solar | 135 | 11 | 261 | 23 (9%) | 80 kB | 14 kB |
| Ising T | 98 | 11 | 260 | 18 (7%) | 80 kB | 42 kB |

Binary geometry is not in these counts. The doublet also sends 186 kB of it per frame, and the
airflow 390 kB, on every run. The capture does not show how much of it changed.

**What is asked.** 21–89 kB goes to the models per frame. Their own inputs are 0.3–1 kB of that
(Ising 4). The rest is the program's source, sent every time (11–24 kB), the theme's colours, once
per model (2–16 kB), and data that the models' worker made itself a moment earlier (1–53 kB).

One round of the doublet, captured again on its own, is 155 kB: 33 of source, 28 of colours, 94 of linked data and 1 for
everything else, the dragged value included. The linked data is the *previous* step's, and 94 kB of it is never read: the
upstream model runs in the same round, so the worker replaces it with the fresh answer.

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

**Nothing changes for a program, for the file format, or for what a formula, a pick, an override or an agent
reads.** The document's graph stays the only copy of the truth that anything reads. What changes is that
an answer is applied to the last one, so that everything unchanged in it is *the same object*. Everything
after that can then see what changed by looking, without being told.

### 3.1 The worker sends what changed

A request already has a sequence number. That number becomes the answer's **revision**. A request names
the revision the engine holds, and the answer is the difference from it:

```
request  { node, seq: 57, holds: 41, inputs, used: { rays: 40 } }
answer   { node, seq: 57, from: 41, used: { rays: 56 },
           scene: { removed: [at], changed: [[at, { x, text }]], added: [records], order?: [at] },
           outputs: { fc: … }, size? }  + number columns
```

**When an answer is accepted.** All of these must hold, or it is dropped whole and the engine's revision
stays where it was:

1. It answers the model's **newest** request. This check exists today and stays. Two requests can both say
   `holds: 41`. The base alone would let the older one in.
2. Its `from` is the revision held, for this document, this worker and this model.
3. It parses completely, and every position and column in it is in range.

**What the worker keeps.** The answer the engine last named, and those made since. A request that names a newer
one frees the older ones. A timeout of the 8 ms wait changes nothing: the request stays open.

**When the base is missing.** The engine counts worker generations. A new worker, or a new document,
holds nothing, so the engine sends `holds: 0` and gets everything. If a base is missing for any other reason, the
engine asks for the *finished* answer in full. It does not run the model again, because running a
stepping model or an action twice would change its state.

**What is compared.** Every item is normalised as now, into records and columns the worker owns, and those are
compared: items by key, fields by value, columns by their numbers. A program that writes into an array
it returned last time is therefore still seen correctly. Today's errors for missing, repeated and colliding keys stay.
Equality is the store's: NaN equals NaN.

**Actions and steps** always run. An action's writes stay a separate part of the answer, applied once, even
when the picture that came with them has been overtaken. Undo works on the authored inputs, as now.

**One format.** The worker writes the bytes once, and Rust reads them once. The engine worker's JavaScript looks
only at a fixed header. Raster values travel as columns. The native host gets the same bytes: today its
JSON mailbox turns a column into a list of numbers, in which a NaN becomes `null`.

### 3.2 Unchanged things are the same object

The engine makes the next `query.value` from the last one. The scene is a new list that points to the old
records, except for those that changed. In a changed record, unchanged fields and columns are the old ones.

So a repeat finds what changed by comparing pointers. That should be about 10 ns for an unchanged item, against about 6 µs
now at 3,200 items. That pass still visits every item. It is the one cost left that follows the number described, and at
3,200 items it should be some 0.05 ms. Insertions, indices, limits, `repeat.omit`, entering and leaving, and keyed overrides go
through the same code as now, for scenes from one model, from several, and for ordinary lists.

The engine keeps the size the model sent beside the size it published, since it damps the second.

### 3.3 The engine wakes only the readers of what changed

A binding often reads a record through literal names only: `item.x`, or `get(get(#m.query.value, 'data'),
'fc')`. For each leaf it reads that way, the binding keeps the paths, found when it is installed. When the
leaf changes, the engine looks up those paths in the old and the new value. If all are equal, the binding is not run.

- **Anything else is always woken:** a computed name, an alias (`let r = item`), a whole-record reader, a
  native reader.
- **Only a plain change of value takes this path.** Removing an override, a new template, a port or
  context bound elsewhere, and recovering from an error use today's path.
- A binding that is *only* a path is written directly. That exists today for 3D poses alone
  (`Reactive::invalidate`). It becomes the general case, and the special one goes. Conversion, errors, order and
  publishing stay as they are.

This gives named outputs for nothing: a readout of `cutoff` sleeps while `curve` changes. It helps every
repeat over records, not only models.

### 3.4 Data stays where it was made

- Source text and theme colours are sent once per worker, and again when they change.
- A link from one model to another names the output and the revision. The worker reads its own answer, and
  gives the program a private copy, so that a program that sorts its input harms nobody. (Today plain data is
  shared inside one round.)
- **A dependent answer says which revisions it `used`.** If one of them is not what the engine holds, because
  that answer was dropped or failed, the dependent model is asked again. This is today's rule (`reconcile_links`),
  decided by number and not by comparing the data.
- A new worker has no answers to link to. The engine sends the data in the request, from what it holds. Models
  that had settled are not run again.
- A model with no state whose inputs and revisions are all unchanged does not run.

### 3.5 Layout and drawing

- Layout keeps each item's bounds and measures again only those that changed. The union stays the engine's, so an
  omitted item, an edited template and a different font give the right box. (An earlier draft took the box from the
  worker, which gets those three wrong.)
- A changed raster redraws its own shape. It does not project the page.
- Triangles for a glyph are kept per font, glyph and size range. Most shapes re-recorded on
  the filter are numbers in labels.

### 3.6 What existing models get

Everything above, with no change to their programs or to saved documents. These are **scenario estimates**. The bytes that
changed and the share of bindings that would run are measured. The savings on drawing, on comparing and
on copying are guesses, and `IM-6` replaces them.

| ms per drawn frame | Working now | Working, estimate | Waiting now | Waiting, estimate |
|---|---:|---:|---:|---:|
| Heatsink airflow | 8.6 | 4.5 | 2.6 | 2.5 |
| Beam load | 11.7 | 5.4 | 1.1 | 1.0 |
| Doublet rim | 10.7 | 5.3 | 3.1 | 2.9 |
| Filter cutoff | 8.3 | 3.6 | 1.4 | 1.2 |
| Solar | 8.8 | 4.2 | 2.7 | 2.4 |
| Ising T | 7.6 | 3.0 | 1.4 | 1.1 |

**This does not reach 1–2 ms on these pages.** An orbit with no models costs 1.3 ms, and a small
model that moves one shape 1.4. That is the floor today. What stays above it here is real change
(the beam moves 170 boxes), the panels' reads (0.4–0.8 ms, the other piece of work) and drawing.

**The worker still reads the whole scene**, on its own thread: a program that returns a fresh picture must be
read to learn what is new. That is 0.4–0.8 ms of the waiting here. The engine's work follows the change. The worker's follows
the description.

## 4. What agents are steered to do

Returning the whole scene is the ordinary way, and it stays the right one. No rules about
keeping old objects or writing patches. Two things still cost: how long the program runs, and
values that really change.

- **One deforming thing is one mesh.** The beam is 168 boxes, all of which move on every step. As one
  mesh with a colour per vertex it is one item and two columns.
- **Prefer the library** for plots, tubes and copies, whose unchanged parts are the same objects.
- **Separate physics from pictures**, with named outputs. Then a colour change does not run the
  physics. Most demos already do this; solar is one model of 135 items.

**Splitting is not a cure by itself.** The doublet is already six models and is one of the slowest pages, because a
drag of the rim changes something in all six. A boundary saves work only where one side of it stays still. After
`IM-3` the engine finds what stays still inside a model too, so a boundary is then for the program's own running
time, for reuse and for reading, not for the engine's sake.

**Worked examples,** in the SDK's searchable idioms, each with its measured cost per drag step, before and after:

1. A page as physics, picture and controls: which part runs for which slider. Solar is the case to rewrite.
2. A component whose ports take the dragged value, so what a formula can move follows the pointer with no model run.
3. Many moving parts as one mesh or one path. The beam is the case.

They are written after `IM-3`. Written now, they would teach ways round faults that are about to go.

**A cost report,** so that this is seen and not remembered. `iron.verify()` already ends a turn. It will
also open each page, 2D or 3D (today it looks at 2D pages only), in the detached engine, move each slider
and drag ten fixed steps, and add:

```
cost of a drag, per step
  load        2.1 ms engine · 0.4 ms models · 6 models ran
  ⚠ "beam 3D model": 170 of its 177 items change on every step. Draw them as one mesh
    (ui.mesh3d with positions and colors).
  ⚠ "planner page": 6.2 ms to run. Move what does not depend on `peak` into its own model.
```

A warning appears for: more than 100 items changing per step, a program over 2 ms, more than
1 MB of changed columns (the beam as one mesh is about 0.15), a model that ran and changed nothing on most steps, or a page over its budget.
Counts are exact. Times are labelled as this machine's.

## 5. Budgets as checks

**Counters, which are exact** and fail on any machine. They live in `frame_stats` and in Rust tests. Some follow
the change: `items_changed`, `fields_changed`, `bindings_run`, `records_copied`, `items_measured`, `ask_bytes`,
`answer_bytes`, `page_projections`. Others count the passes that are allowed to be linear, so that none
hides: `items_normalised` and `column_bytes_compared` in the worker, `slots_compared` in the engine.

1. **The slope test.** 1 of N squares moves, for N = 50 and 3,200. Every counter of the first kind must be
   equal. `slots_compared` may be at most 2 N. This is the test that would have caught the problem. Because a
   counter sees only the passes somebody counted, a time goes with it: the engine's work at 3,200 is at
   most 1 ms more than at 50 (today 38 ms more).
2. **The proportion test.** On each demo drag, the bindings that run for scene items are only those that read a
   changed field.
3. **The size test.** Each demo asks for at most 6 kB a frame. An answer is at most 1 kB plus twice its changes. A
   first answer and a reorder are counted apart.
4. **The truth test.** A random history (values, keys added, removed and reordered, overrides, undo, actions, steps, a
   worker restart, late and dropped answers) is replayed twice: with differences, and with full answers and every
   reader woken. The store and the pixels must be equal after every step.

**Times, on this Mac,** run alone. *Frame* is working plus waiting, since both block the engine's thread.

| | Median | 95th percentile |
|---|---:|---:|
| Holds 60 Hz (16.7 ms) | 8 ms | 11 ms |
| Holds 120 Hz (8.3 ms) | 4 ms | 6 ms |

The rest of each interval is for the browser and the GPU. The check reports both percentiles, and the time
from input to present, at both rates. By the estimates above, the doublet lands at 8.2 ms, on the wrong side of the
60 Hz line, because its own program takes 2 ms. The other five hold 60 Hz. **None is under the 120 Hz line:** Ising
comes to 4.1, the filter to 4.8, the rest to 6.4 or more. They need less model time or less real change.

## 6. A review of the merged work

Asked for plainly: which of it is by construction, and which was a patch.

**Structural, and stays.** Pages patch the shapes that changed and draw only changed boxes. 3D scenes keep
their rows and share them between cameras (`TD-2`). Shadows are redrawn only when a caster or the light moves (`TD-6b`). Geometry
keeps separate GPU streams. A chain of models answers in one trip, in the frame that asked if it is done within 8 ms.
Orbiting at 1.3 ms is the evidence.

**Local fixes, to replace.**

| | What it did | What replaces it |
|---|---|---|
| Matching linked inputs after the fact (`reconcile_links`, #38) | Hides that the engine and the worker hold the same data without knowing it | Links by revision (§3.4) |
| Binary columns beside the JSON (#40) | Made geometry cheap to read, but still sends all of it on every run, by a side channel (`PointPackets`) | One answer that holds only changed columns (§3.1) |
| A fast path for 3D poses (`TD-1`) | Avoided the cost of nine axes for one facet | Literal paths for every record (§3.3) |
| Reusing an equal series by its position (#40) | Misses after a reorder | Comparison by key in the worker, and shared records (§3.2) |

**What we missed.** The performance work was judged by frames drawn per second. At 60 it looked
finished while using most of the frame. The 3D plan set exact limits for GPU work and none
for the work before it. I approved those checks. They would have passed with the numbers in §1. The
rule in §5 is the correction: a claim that cost follows change needs a test that varies the size.

## 7. Building it

Each step lands alone, deletes what it replaces, and is measured with the same drags.

| Step | What | Done when | Net lines |
|---|---|---|---:|
| `IM-0` | Counters, the four tests, a trace of single frames from input to present, the drag profile as a checked-in script | They run, and record today's failures | +400 |
| `IM-1` | Ask only for what the worker lacks, links by revision (§3.4). Repeats without the quadratic search. A raster redraws itself | At most 6 kB asked per frame on all six drags. Ising: no page projections. 3,200 items, 1 changed: repeats under 6 ms (from 21; `IM-3` removes the rest) | +250 |
| `IM-2` | Literal paths and direct bindings (§3.3) | The proportion test passes. 800 items, 200 changed: evaluation under 1.5 ms (from 5.3) | +200 |
| `IM-3a` | Differences and shared records on the web (§3.1, 3.2), tried on the filter first | The slope, size and truth tests pass on the web | +300 |
| `IM-3b` | The same bytes on the native host. `PointPackets` and the old answer path go | The truth test passes there, columns bit for bit | +100 |
| `IM-4` | Kept item bounds, kept glyph triangles | Beam: at most 40 items measured per frame (from 124). Filter: triangles under 0.5 ms (from 1.0). Five demos hold the 60 Hz row, and the doublet's number is reported | +200 |
| `IM-5` | The cost report in `iron.verify()`, the prompt, three worked examples (§4), the beam as one mesh, solar split | A page built with 200 moving boxes gets the warning, with the same counts each time. Each example's cost is checked by a test. The beam's drag changes fewer than 40 items | +300 |
| `IM-6` | Measure again, decide what 120 Hz still needs | §1's tables, before and after | 0 |

About +1,750 lines, of which 400 are tests and 300 the report. `IM-3` is the largest and riskiest step.
It adds about 750 lines and must remove about 350. `IM-1` and `IM-2` do not depend on it and help every
page by themselves. If `IM-3` as a whole passes +600, stop and ask.

**Order with the document-size work.** Start `IM-1` from master once that work's first PR has merged. It adds
`Reactive::stale_inputs`, which finds sleeping inputs through a repeat's reads by item scope. `IM-2` and `IM-3a` must keep it
right if they change what a repeat reads or how items become cells.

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
- **A repeat that names its model** (`repeat.source`), with the difference passed to it directly. An earlier draft had
  it. It would save the last 0.05 ms, and cost a change to the file format and a second way to make items.
- **Outputs kept as text until something reads them.** The doublet's rays are 30 kB per frame that only another model reads,
  perhaps 0.4 ms. Decide in `IM-6`, by measurement.
- **Skipping the normalising of items that look unchanged.** A program can alter an array in place, and an item
  can change with its group or the theme.

## 9. The same page without Iron

The doublet's captured frames were replayed in a plain page on the same Mac and Chrome: the same 169 flat shapes and
labels in SVG or canvas, two deforming lenses and 57 lines in WebGL, everything uploaded on every step. Main thread
time per step, two runs of 156 steps:

| | ms |
|---|---:|
| SVG, setting every attribute | 2.2 |
| SVG, setting those that differ | 1.7–2.2 |
| Svelte 5, one keyed `each` | 1.8–1.9 |
| Canvas, redrawing everything | 2.2–2.5 |

With the 2.0 ms the six programs take, about **4 ms, against 13.7 in Iron now and 8.2 by the estimate.** The page is simpler than
Iron's: placeholder lens shapes and dots, plain shading, no shadows, no panels, and nothing can be selected, undone or overridden. It is a
yardstick, not an equal.

**What it teaches.** None of these pages is clever. Svelte compares every attribute of every shape on every step, and that is
still cheap, because its program, its data and its picture share one memory and a comparison costs almost nothing. Iron pays
about 1.7 µs for each formula it runs, and about 3.9 ms on the doublet for getting requests and answers between its threads.

**The threads are not what is slow.** Copying 300 kB takes 0.005 ms here, and posting it to a worker and back 0.1. The 3.9 ms
is translation: 1.4 to write the request as text, 0.6 to normalise the scene, 0.5 to pack it, 0.9 for the JSON on the engine's side
and 0.5 to build Rust values. An answer is written as text three times and read three times. So the model's own thread can stay,
and nearly all of this can go. So a second rule stands beside the first:
**a value the program has already computed should not need a formula to reach the screen.** `IM-2`'s direct write is that rule for bindings
that only pass a value on. `IM-0` keeps this page as a control, and `IM-6` reports against it. If evaluation and repeats together
still cost more than 0.7 ms on the doublet after `IM-3`, the next step is to make nodes only for the items a person has touched.

## 10. Review

GPT Sol 6.2 reviewed the first draft (`ef217284`) at high effort against the code and the captured data. Its verdict was
*sound after fixes*. It found that a matching base was not enough to accept an answer, that a dependent answer must
name what it used, that three shortcuts were unsafe (skipping normalising, the worker's box, following aliases), and that
the filter's and solar's numbers were per round and not per frame. All are changed above. The shared
records of §3.2 came out of answering it, and replace the riskiest part of the draft.
