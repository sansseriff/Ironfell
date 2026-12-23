# Model signals: one reactive graph, half of it in JavaScript

**Superseded by [one graph](one-graph.md)**, 23 December 2026. The tests, measurements and council notes here stand.

**Status:** a proposal, third draft, after two council rounds, 23 December 2026. Nothing is built in Iron. If accepted it replaces §3
and §7 of [incremental models](incremental-models.md); the measurements and checks there stay. Work keys `MS-0` to `MS-6`. **The Rust half is recommended. The signals API waits for two tests (§6).**

**Goal, in the user's words:** "performance comparable to plain html/javascript".

## 1. The fault

A code model is one cell. Its program takes all its inputs and returns a whole picture. The program knew which value fed
which shape, and that is lost at `return`. What follows exists to find it again: packing, unpacking, building values,
and running about 14 formulas on each changed shape.

## 2. The proposal

Two halves, joined by one **batch of writes**. They can be built and judged apart.

### 2.1 The Rust half: writes go straight to the leaves

A batch says `create`, `remove`, `order`, `set(item, leaf, value)` (a field that went is an explicit unset) and `output(name, value)`. A new producer publishes the values with
`Reactive::publish_delta`, onto the drawn nodes. No formula runs to carry a finished value to the screen.

- **The repeat stays** as the owner of a scene's keys, item scopes, order, `repeat.omit`, entering and leaving. The batch feeds its keys. Two views of one
  model keep separate picks and overrides.
- **A small cold record per item** keeps what is not drawn: key, name, `meta` and `drag`. Picking, drags and agents read it there.
- **The template's bindings go.** 34 of the demo's 42 repeats that draw a model's scene hold two paths and a text bound to `repeat.item.*`, and a bound leaf keeps a producer
  waiting (`offer`). In their place the scene group names its model, and each kind of shape has one drawn node whose leaves the batch drives. A template an agent has
  edited keeps its own formulas, over the item's values. **This changes the file format:** the schema is bumped, the demo is regenerated, and documents saved before stop loading.
- **Named outputs are published** as leaves of their own, for the readers outside a scene: 17 bindings in the demo, among them the heatsink's and coax's mesh geometry and
  the Ising history plots. Those readers create demand, as the visible page does.
- **A person's override wins.** An override and a template's default both reach the graph as a constant, and a producer's value hides a constant today
  (`read_with`). So the store keeps the set of overridden leaves as it makes copies, and `offer` and `handle_in` ask it. The model's value waits beneath, kept
  up to date. Removing the override shows the newest one.
- **Values are checked and typed on arrival** (paths, colours, columns), which formulas do today in `as_leaf_kind`.
- **The file holds** source, inputs, omissions and overrides, as now. Never the shapes.

### 2.2 The JavaScript half: a program is wired once

```js
defineModel(({ rx, D, field }, ui) => {
  const trace = ui.derived(() => traceAll(rx(), D(), field()));
  const spot  = ui.derived(() => spotSize(trace()));
  return {
    outputs: { rms: () => spot().rms },
    scene: [
      ui.rect({ key: 'card', x: 32, y: 572, width: 350, height: 396, fill: '@surface' }),   // constant: sent once
      ui.text({ key: 'rms', x: 1000, y: 160, content: () => spot().rms.toFixed(1) }),        // one live property
      ui.each(() => trace().rays, r => r.key, ray => ui.polyline({ stroke: '@line-d', points: () => toPage(ray().points) })),
    ],
  };
});
```

1. **Inputs are signals.** The engine writes `D = 16.2` and nothing else. Source and theme are sent when they change. Links between models are signals in JavaScript.
2. **A property given as a function is live.** One effect per item runs its live properties, normalises that item, and writes the
   leaves that differ from what it last wrote. (One property is often several leaves: a centred label's place depends on its text.) This is what a Solid or
   Svelte template does.
3. **`ui.each` matches by key.** `ui.when` shows or hides. An entry that is itself a function is rebuilt whole when it changes, which suits plots.
4. **`ui.selected(signal)`** wakes only the item selected and the one that was, so "one of N" does not wake N.
5. **Large or dense data** is one buffer, marked changed. When everything moves, a loop over a buffer beats any graph.
6. **Mistakes are caught.** Using `D` without calling it throws. Reading a signal during the setup throws unless inside `ui.untrack`. Keys are constants.

### 2.3 The batch, and recovery

- Batches are numbered per document, worker and model, and applied **in order, each whole or not at all**. A later batch never replaces an earlier one, since each says only
  what changed.
- The engine's next message names the last batch it applied. On a gap, JavaScript sends its present state in full. It holds that state already, so
  nothing is run again and no action or step is repeated.
- **A dependent model's batch names the batches it used,** and waits for them. Otherwise B's new picture could appear with A's old one, when A's batch is late or refused.
- **The last batch has nothing after it to show a gap,** so a batch not acknowledged within a frame or two is asked for again. An action's writes are separate and applied exactly once.
- A program that throws sends nothing for that model. What it had not sent stays marked unsent.
- A worker is replaced after 250 ms, as now. The program that hung is set aside before the others are wired again. `ui.state` is lost, as state is today.
- A model runs only while something wants it: a visible page that draws it, or a reader of an output.
- **A formula between two models** needs a second trip in the frame. It is bounded as now, and the cost report names it. A cycle is an error.
- The native host carries the same bytes. Its JSON mailbox cannot, and needs a binary path.

## 3. What was tested

A throwaway copy, outside Iron, of all six of the doublet's programs, wired this way, with their arithmetic untouched. Same Mac and Chrome. Every one of 18,274
shapes over 78 steps equalled what today's programs give, order included. (The first run did not, and found a fault in the test's own signals.)

**The whole page,** at frame pace: programs in a worker, one batch a frame, applied to SVG and WebGL. Median / 95th percentile, ms:

| | Programs | Pack and cross | Apply | Input to applied |
|---|---:|---:|---:|---:|
| Signals | 3.4 / 4.0 | 0.3 / 0.5 | 0.8 / 1.0 | **4.6 / 5.3** |
| Today's `run()`, compared in the worker | 3.4 / 3.9 | 0.3 / 0.5 | 0.8 / 1.1 | **4.5 / 5.2** |
| Signals, all on one thread, as a web page would | 2.6 / 3.2 | 0.2 / 0.3 | 0.7 / 0.8 | **3.4 / 4.1** |
| Signals, with the optics corrected (below) | 2.4 / 3.3 | 0.4 / 0.6 | 1.0 / 1.3 | **3.7 / 5.0** |

**One of N shapes moves,** JavaScript only, hot loop, with the same encoding on each side, ms:

| N, moving | Signals | `run()`, normalise, compare |
|---|---:|---:|
| 50, 1 | 0.003 | 0.07 |
| 800, 1 | 0.001 | 0.8 |
| 3,200, 1 | 0.005 | 3.2 |
| 800, 800 | 1.1 | 1.1 |

The council tried a stronger rival, comparing raw entries first and normalising only those that differ: 0.1 at 800 and 0.6 at 3,200. It is safe only for entries without arrays.

**The Rust half,** in Iron's own store, compiled to WebAssembly, at frame pace: 186 writes, a fifth of them outlines sent as text, take **0.2 ms among 235
shapes and 0.3 among 3,200**. Formulas, repeats and queries take 3.5 today. It leaves out decoding the batch, meshes, text, the override
check, the repeat's keys and drawing. The page above skips the plain 3D boxes and all shadows.

**What this says:**

- **The Rust half holds most of the gain,** and it needs no change to any program.
- **On the doublet, signals and comparing tie.** Everything on that page changes. Signals win where little does, and the more so the larger the scene.
  The demos have at most 301 items, where that is worth about 0.1 to 0.3 ms.
- **The doublet's program does 18 times more work than it needs.** `#84` traces 127 rays for each of 51 colours through a lens that is the same all round. Seven
  weighted rays give the same picture: no drawn value differed in 228 steps. That saves about 1 ms here, and would on a web page too.

## 4. What it can and cannot buy

The doublet, ms per drawn frame. The first line is measured, the others are ranges that add up. (The council corrected an earlier, rosier table.)

| After | Total | Why |
|---|---:|---|
| Now | 13.7 | |
| The Rust half | 8.0–8.5 | requests, packing, formulas and repeats fall from 6.9 to about 1.5, comparing and decoding included |
| The optics corrected | 7.1–7.6 | |
| Drawing | 5.7–6.8 | from 2.9 to 1.5–2.1 |
| Panels | 5.1–6.5 | their reads are 0.7 today |

The same page without Iron takes about 4.3, and about 3.4 with the optics corrected. So the plan **more than halves the cost and ends within about 2 to 3 ms of a plain page,** not level with it. Every
page then holds 60 Hz with room. The gap is
roughly 1 ms for a separate thread, comparing, packing and decoding, 0.3 for the writes, up to 0.5 more drawing, and up to 1 for open panels and the editor.

### What stays in the graph, and how fast it is

The graph is not bypassed. Model values are published **into** it, and formulas, layout, overrides, themes, undo and agents read them there. What goes is
the formulas that only copy: `x = item.x`, about 14 for each shape.

Those copies are slow for two separate reasons:

1. **Too many run.** Of 1,615 on the doublet, 175 had a changed input. This plan removes them.
2. **Each costs about 1.7 µs, and about an eighth of that is the formula.** On the doublet a third of the time is searching and editing sorted trees, and the rest is scheduling, ordering, hashing, allocating
   and comparing. **This plan does not fix that.** Ordinary formulas pay it too. In a scratch build of the store in WebAssembly, a value that 100 formulas read takes 0.4 ms at frame pace and
   one that 1,000 read takes 2.6 (0.06 and 0.7 in a hot loop).

So the graph needs a step of its own, `MS-6`: **direct wires and a remembered order.**

- **One array of cells.** A cell holds its value, its formula, its inputs and its readers, as numbers of other cells. A name (node and path) is looked up only when something is
  created, saved, picked or read from outside. Each link knows its place at both ends, so removing it takes constant time.
- **Each cell remembers its height,** one more than its highest input. A change puts its readers in the bucket for their height. Buckets run in order. An equal result wakes nobody, so the
  part of the graph that could change is never collected beforehand.
- **Only a new link can disturb the order,** and then only the cells after it that are no longer higher are raised.

This is the common ground of the engines read for it (source, 23 December 2026). Jane Street's Incremental stores heights and repairs them this way (`adjust_heights_heap.ml`). FSharp.Data.Adaptive, under Aardvark, stores a `Level`
and puts an object back in the queue if its level has changed (`Transaction.fs`). Solid's new core keeps a heap by height and adjusts it (`heap.ts`). Svelte 5 and alien-signals keep no order: they mark downstream and
then pull, and re-use a function's old links when it reads the same things again.

**A throwaway in Rust,** with Iron's own values and formula evaluator, in WebAssembly in Chrome. Hot loop / frame pace, ms:

| | Iron's graph | Leptos 0.2 | Direct wires |
|---|---:|---:|---:|
| 1,000 formulas read one value | 0.70 / 2.5 | 1.26 / 2.8 | **0.10 / 0.46** |
| A chain of 100 | 0.09 / 0.46 | 0.19 / 0.89 | **0.02 / 0.05** |

Adding and removing a shape with 13 formulas took 0.01 / 0.09 with 1,300 cells and the same with 168,000. The worst case, a new link that raises a chain of 10,000, took 1.6 once. 12,000 random
changes on random graphs equalled a fresh calculation. It lacks previews, cells that sleep, reads found while running, rules such as layout, producers' precedence and cycles, so some of the gain will be spent on those.

**Leptos** (MIT) is not the core to take. Its own notes put avoiding effects above raw update speed. Every cell sits behind a lock, and a formula that runs leaves its inputs' reader lists and joins them again, which
with 1,000 readers is a search and a shift each time. What is worth taking is its ownership: a scope that frees all it made.

**How to replace it.** `graph.rs` is 4,339 lines and everything rests on it. Change what is inside `Reactive`, keep its interface, and run old and new side by side with the differential harness until every test agrees. Then delete the old.

## 5. Building it

| Step | What | Done when | Net lines |
|---|---|---|---:|
| `MS-0` | `IM-0`'s checks, a trace of single frames from input to present, §3's page as a control with the same optics, and the optics corrected in the demo | They run, and record today's failures | +450 |
| `MS-1a` | The Rust half on the web, on a branch: batch, outputs, templates, overrides, recovery. Today's programs feed it, compared in the worker | Doublet at most 8.5 ms with the old optics, **and** beam, heatsink, filter, solar and Ising each at least a third below today. 3,200 shapes, 1 moving: the engine at most 1 ms more than for 50. The random history test passes: late, lost and last batches, an upstream failure, throws, restarts, swapped keys, removed fields, omissions, overrides, undo, hide and show | +600 |
| `MS-1b` | Native takes the same bytes. The old answer path, `PointPackets` and `reconcile_links` go | The same tests on native. Nothing of the old path left | −100 |
| `MS-2` | Drawing: kept glyph triangles, circles and rounded rectangles as instances, reused buffers. The beam's layout (1.4 ms) | Doublet's drawing at most 2.1 ms, beam's layout at most 0.5, pixels equal | +400 |
| `MS-3` | The two tests that decide the signals API | §6 | 0 |
| `MS-4` | If they pass: signals become the one API. 43 demo models, the library, plots and the prompt move. `run() → scene` and the comparing go | One API. No demo's drag slower | +300 |
| `MS-5` | The cost report in `iron.verify()`, worked examples | As in `IM-5` | +300 |
| `MS-6` | Direct wires and a remembered order inside `Reactive` (§4). Goes beside `MS-1`, not after | 1,000 formulas reading one value: under 1 ms at frame pace (from 2.5). A shape added to 3,000 or 30,000 costs the same. Old and new agree on every test, then the old is deleted | about 0: it replaces |

The panels' reads belong to the document-size work. The line counts are guesses: past a step's figure by 200 lines, or on the first sign of a second copy of the truth, stop and ask.

## 6. What would stop it

- **All of it,** if `MS-1a` leaves the doublet above 9 ms. Between 8.5 and 9, stop and ask.
- **The signals API** needs both of these. (a) *Agents:* 30 unfamiliar tasks in each style, checked by moving every input and comparing with a fresh start. Signals must be right at
  the first try about as often, with no value that silently stays old. (b) *Worth:* a gain of at least 1 ms on two real pages, or a scene of a size the user wants and `run()`
  cannot hold at 60 Hz. The doublet will not show it, so the pages must be chosen first. Otherwise `run()` with comparing stays as the one API.

## 7. Considered

- **A mutable, three.js-style API:** missed updates and cleaning up become the author's problem.
- **A compiler, as Svelte has:** hides what runs when, and is one more thing to maintain.
- **A real web page as a component:** near-web speed, but no picking, overrides or undo inside. Worth its own design, as a way out for some work and not as the answer.
- **More than 5,000 items in a scene** is refused today, and `repeat.max` stops at 10,000. Beyond that is instanced or buffer data, not items.

## 8. Council

GPT Astra 6.3 and Claude Opus 5.6, high effort. Gemini Neon 4 was asked for and is not available here. Round 1 (`96e54ea9`): both said *go with changes*, 6/10. They found that a model's value would have hidden
a person's override, that dropping the repeat would have broken picks and drags, that numbered batches alone would have lost values, and that the draft had not
compared itself with `run()` and a comparison. All are changed above.

Round 2 (`cc449b65`): both *go with changes*, 7/10. They found that outputs were missing from the batch, that the templates' own bindings would have blocked every direct write (and that removing them changes the file), that
a last lost batch and a refused upstream one were not covered, that the forecast was 0.5 to 1 ms too low, and that an API test with a few tasks proves nothing. The test's own code also missed swapped keys, removed fields and recovery after a
throw. All are answered above. The members differ on one thing: Opus would build the signals API only for a measured gain, Astra asks for gains in sparse and dense pages alike. §6 takes both. There was no third round.
