# One graph: a direct-wire core in Rust, and signals in JavaScript

**Status:** a plan for council, 23 December 2026. Nothing is built. Work keys `OG-0` to `OG-6`. It replaces the plans in
[model signals](model-signals.md) and [incremental models](incremental-models.md); the measurements in both stand and are not repeated here.

**The user's decisions:** rewrite the reactive core after FSharp.Data.Adaptive (Aardvark), Solid 2 and Jane Street's Incremental. Make signals the way JavaScript models are written. Speed "comparable to or
faster than plain js/html" comes before keeping anything working. Breaking changes are welcome: no old API, file or shim is kept.

## 1. Do the two fit together?

Yes, because they are the same thing on both sides of a thread. Each half is a graph of cells joined by direct links. Neither compares pictures. They meet in one kind of cell:

> **A model is a cell in the Rust graph.** It reads cells (its inputs) and writes cells (its shapes' leaves and its outputs). It has a height like any other. It happens to run on another thread.

Three things follow, and each removes a mechanism that exists today:

- **Order comes from the heights.** When the pass reaches a model, everything it reads is settled, and everything that reads it waits. So `A → formula → B` beside `A → B` cannot mix an old value with a new one.
  (Today: `link_batch`, `reconcile_links`, `ask_again`, a second pass.)
- **One question at a time for each model.** A model that is running is not asked again until it answers. New inputs wait, and the next run takes the latest. So no answer is ever overtaken, and none can be lost behind
  another. (Today: newest-only dropping, revisions, and the difference protocol of the earlier plans.)
- **A finished value is written once, to the cell that is drawn.** (Today: a record per item, and about 14 formulas that copy out of it.)

**Rust orders the models. JavaScript orders what is inside a model.**

```
 slider ─▶ [D] ─▶ (formula) ─▶ ┌ model A ┐ ─▶ [ray 3 · path] ─▶ drawn
                               │ signals │ ─▶ [out rms] ─▶ (formula) ─▶ [label · text] ─▶ drawn
                               └─────────┘        └──────────▶ ┌ model B ┐ ─▶ …
 height 0          1                2                 3             4
```

## 2. The Rust core

### 2.1 Cells and links

All cells are in one array. A cell has: its value now, whether it failed, its height, its inputs, its readers, and flags (queued, asleep, stale, tracked). Links are cell numbers, and each end knows its place in the other's
list, so a link is added or removed in constant time. **Names are for the edges of the system:** a map from (node, path) to cell number is used to create, save, pick, inspect and delete, and never in a pass. A leaf that nothing reads or
drives has no cell. It is read from the document.

A formula's compiled program refers to its inputs by position in its own list, so evaluating does no lookups at all.

| Kind of cell | Runs |
|---|---|
| **Source** | never: a slider's value, a clock, a theme colour, a font revision, a structural fact (`structure::Key`) as a counter |
| **Formula** | its program |
| **Rule** | layout, a network, a cluster, a repeat: today's `Native`s, with the same trait. It finds its reads while running and writes several cells |
| **Model** | on the other thread (§3) |

### 2.2 A pass

1. A change to a source queues its readers in a bucket for their height.
2. Buckets run from low to high. A cell whose new value equals its old one wakes nobody.
3. At a height with models due, they are all sent together, and the pass goes on with what does not depend on them. Then it waits, up to the frame's budget, and continues above.
4. Every cell that changed is added to one list. The page patcher, the panels, the queries and the geometry revisions each read that list from where they left off. (Today four sets: `changes`, `touched`, `woken`, `marked`.)

What could change is never collected beforehand, and nothing is sorted.

### 2.3 Order when links change

Adding a link from a reader to an input that is not lower raises the reader, and then only those above it that are no longer higher. Removing a link leaves heights as they are: too high is safe. A rule or tracked formula that reads something not yet
settled raises itself and goes back in the queue, as in Aardvark and Solid. If raising comes back to where it started there is a cycle: the link is refused, the cell fails with the cycle's names, and it is tried again
when a link among those cells goes. When a cell reads the same things as last time its links are left alone, as alien-signals does.

### 2.4 Several claims on one leaf

A leaf can have an authored constant, a producer's value (clip, layout, model…), a person's override, a formula, a live solve and a drag's preview. The cell keeps **the winning value in place**, and a small side
record only if there is more than one claim. The order, lowest first: authored or template constant, producers by rank with models lowest, **a person's override**, formula, live solve, drag preview. A claim beneath is kept up to date, so
taking away the top one shows the right value at once. This is the rule in `read_with`, `offer` and `waiting`, plus overrides, in one place.

### 2.5 Sleeping pages

A cell no visible page or question needs is asleep. A change marks it stale and does not run it. The mark passes on to readers that are asleep and stops at any already marked, so each is marked once however long a drag goes on. Waking runs what is stale,
in order. This replaces the epoch stamps and `unneeded`.

### 2.6 What it must keep

Errors by cell with the last good value kept, "depends on …" messages, tracked reads (`deref`), history rules, glides, previews, the frame tracer, `Clone`, and answers to reads at any time. Only `graph.rs` and `lib.rs` touch the graph's
insides today (214 functions, 43 fields), so the outside can stay still while the inside changes.

### 2.7 Repeats

A repeat over a formula's list has a cell for each field of each item that something reads: `item.x` is a cell, not a lookup in a record. When the list changes the repeat matches items by key and sets the fields that differ. This is what Solid's `For` over a store
does, and the only place where Rust matches old with new. A repeat that draws a model gets its keys, order and values from the model, and keeps what it owns now: item scopes, `repeat.omit`, entering and leaving, limits, a cold record of key, name, `meta` and
`drag`.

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
| `D()` | an input, a theme colour or a size, as a signal |
| `ui.derived(f)` | a value worked out from others, kept until one changes |
| `ui.state(v)` | the model's own signal, written by actions and by `ui.tick(dt => …)` |
| a property given as a function | live. Given as a value, constant |
| `ui.each`, `ui.when`, `ui.selected` | lists matched by key, optional parts, "one of many" without waking the rest |
| `ui.buffer(array)` | numbers changed in place and marked changed: meshes, grids, point clouds |
| `ui.plot`, `ui.lathe`, components | take functions for any property, and return live parts |

- **The signals are a library:** alien-signals 3.2.1 (MIT, 47 kB unpacked), not our own. Ours had three faults in one day. The doublet's six programs on it gave 18,274 of 18,274 shapes as today.
- **Each item is one effect.** It runs its live properties, normalises that item, and writes the leaves that differ from its last write. A model writes no bounds; the engine works those out.
- **Between models** an output is a signal in JavaScript, let through when Rust says the reader may run. It crosses to Rust only if a cell there reads it.

### 3.2 Mistakes that would be silent

Setup-once has known traps. Each must be loud: an input used without `()` throws. A signal read during setup throws, unless in `ui.untrack`. A key given as a function throws. **And `iron.verify()` drags every input, then compares the live picture
with one wired afresh.** Any property that froze, or an array changed in place without a mark, shows up as "`rms.content` stayed at 12.1; it should be 13.4: the function reads `D` outside". This one check catches the whole family.

### 3.3 The crossing

One batch each way, as bytes, in shared memory. To JavaScript: `{ run: [model…], set: [input cell, value…] }`. Back: for each model, `[cell number, kind, length, bytes]…`, with `create`, `remove` and `order` first. Leaves are named once, when an item is made.
Numbers and columns are raw, text is UTF-8. The native host carries the same bytes.

- **A model's part is applied whole or not at all.** If its program throws, its writes are dropped, its cell fails with the reason, and the last good picture stays. The items that had not been sent are sent with the next success.
- **A new worker** (a crash, or a run over 250 ms) wires every model again from the present inputs. The model that hung is set aside with an error. `ui.state` starts again, as state does now.
- **A model slower than the frame's budget** is left running. What reads it keeps its old value. The frame that receives the answer goes on from there.

## 4. What has been measured

M5, headless Chrome 159, frame pace unless said, ms. Scripts in `.agents/bench/model-signals/`.

| | Iron now | This design, throwaway | Plain JavaScript |
|---|---:|---:|---:|
| 1,000 formulas read one value | 2.5 | **0.46** | 0.29 (alien-signals) |
| A chain of 100 | 0.46 | **0.05** | 0.04 |
| Add and remove a shape of 13 formulas, among 168,000 cells | not measured | 0.09 | |
| The doublet's real batch, 132 writes, 68 kB: pack / copy, decode, store and run formulas | about 6.9 for the same work | **0.15 / 0.16** | |
| 3,200 shapes, 1 moving: the program's side | 3.2 (building and comparing) | 0.005, hot loop | 5.1 in all, a Svelte page with a keyed `each` over fresh rows |

The Rust throwaway uses Iron's own values and formula evaluator, in WebAssembly. 12,000 random changes to random graphs equalled a fresh calculation. **It has none of §2.4 to §2.7.** Those will cost something, and `OG-1` finds out what.

## 5. What to expect

The doublet, ms per drawn frame. The first line is measured, the rest are estimates.

| After | Total | What falls |
|---|---:|---|
| Now | 13.7 | |
| The core (`OG-1`) | 11–12 | formulas, repeats and queries from 3.5 to about 1–1.5 |
| Models as signals (`OG-2` to `OG-4`), optics corrected | 6.5–7.5 | requests, packing and unpacking from 3.4 to about 0.4; copying formulas to none; programs from 2.6 to about 2 |
| Drawing (`OG-5`) | 5–6.5 | from 2.9 to 1.5–2 |
| Panels (the document-size work) | 4.5–6 | their reads are 0.7 |

A plain page takes about 3.4 with the same optics. **So on a page where everything moves, Iron ends 1 to 2.5 ms behind.** On a page where little moves it should end **ahead**, and further ahead the larger the page, because an ordinary web page checks everything it
drew and this checks nothing. `OG-0` holds both comparisons, so that the claim is tested and not hoped for.

**What is left after that** is the second thread. The same programs took 3.4 there and 2.6 on one thread, at frame pace. Running trusted, quick models on the engine's own thread would save that, and give up the guard against a program that hangs. `OG-6` decides, on numbers.

## 6. Building it

| Step | What | Done when | Net lines |
|---|---|---|---:|
| `OG-0` | Exact counters (cells run, links followed, names looked up, bytes crossed), a trace of single frames from input to present, two plain pages as controls: the doublet, and 3,200 shapes with 1 moving. The doublet's optics corrected | They run on today's engine and record its failures | +450 |
| `OG-1` | **The core** (§2.1 to 2.6), inside `Reactive`, with today's outside. Old and new run side by side in the differential harness; then the old is deleted | 1,000 formulas on one value: under 1 ms. **No name looked up in a pass.** A shape added among 3,000 or 30,000: the same cost. Every test, 10,000 random scripts and the smoke agree. No demo slower | −700 |
| `OG-2` | **The model cell and the batch** (§1, §3.3), with repeats (§2.7), overrides, outputs, sleeping, web and native. Enough of the JavaScript half to run the doublet and the filter, on a branch. Schema bump | Doublet at most 8 ms with its old drawing. The random history test passes: slow and hung models, throws, restarts, overrides, omissions, undo, hide and show, `A → formula → B` beside `A → B` | +700 |
| `OG-3` | **The API, tried by agents.** The rest of §3.1 and all of §3.2, the prompt, three worked examples. 30 unfamiliar tasks by fresh agents, against `run()` today | Right at the first try as often as `run()`, and nothing wrong that `iron.verify()` did not say. If not, change the API and the prompt and try again | +500 |
| `OG-4` | **Move everything.** 43 demo models, the library, plots. Delete `run() → scene`, the scene records and their templates, `query.value` for code, `answers.rs`, `columns.ts`, most of `query.rs` | None of the old path left. All six drags at least a third below today | −1,200 |
| `OG-5` | **Drawing:** kept glyph triangles, circles and rounded rectangles as instances, reused buffers, the beam's layout | Doublet's drawing at most 2 ms, pixels equal | +400 |
| `OG-6` | Measure against both controls. Decide on the engine's thread, and what 120 Hz needs | §5, before and after | 0 |

`OG-1` and the JavaScript half of `OG-3` can be built at the same time, and `OG-5` at any time. `OG-2` needs `OG-1`. All of it starts after the first PR of the document-size work, whose `stale_inputs` walks today's cells and must be rewritten with them.
The line counts are where to stop and ask: past one by 300, or at the first second copy of the truth.

**The order is chosen so that each step is worth having alone.** After `OG-1` every formula in Iron is faster, even if nothing else is built.

## 7. What would stop it

- **`OG-1`,** if with previews, sleeping, rules and claims in place 1,000 formulas take more than 1.5 ms. Then find out why before going on.
- **`OG-2`,** if the doublet stays above 9 ms.
- **`OG-3`,** if after two rounds of changes agents still get signals wrong clearly more often than `run()`. Then ask the user: the engine's side stands whatever the program's side looks like.

## 8. The open question: one graph in the literal sense

The user asks why JavaScript needs a signals library at all. It could be a thin wrapper: `ui.derived(f)` makes a cell in the Rust graph whose program is the function `f`, and `D()` reads a Rust cell and records the link. One graph, one
algorithm, every signal visible to the tracer and to agents, no batch, and no library.

**The functions still have to run in JavaScript, so what matters is what a crossing costs.** Measured in Chrome:

| | |
|---|---:|
| Rust calls a JavaScript function, same thread | 7 ns |
| JavaScript calls Rust, same thread | 2 ns |
| A round trip between two threads, waiting on shared memory | 5,000 ns |

The doublet runs 268 functions a step. On one thread their crossings cost some hundredths of a millisecond. On two they would cost about 1.3 ms and more for each read. **So the choice is not about signals. It is about the thread.**

| | A. A model is a cell, on its own thread (§1–3) | B. Each function is a cell, on the engine's thread |
|---|---|---|
| Speed | packing and waiting, about 0.4 ms, and the programs run slower there (3.4 against 2.6) | neither |
| A program that never ends | its worker is replaced after 250 ms, and nothing else notices | the engine stops. Someone outside must notice, start it again, and restore the document |
| What a program can reach | its own worker | the engine's memory and the document, unless shut off |
| Slow programs | the picture stays live around them | every one holds the frame |
| macOS, where the engine is native and JavaScript is in the web view | the same bytes to another process | needs a JavaScript engine inside the app (the system's own, with permission to compile) |
| Values such as a ray trace | stay in JavaScript | stay in JavaScript, with a cell in Rust that only knows they changed |

A middle way: the program looks the same in both, so **the thread can be decided later or for each model** (new code on its own thread until it has proved quick, then on the engine's). That is the reason to fix the API first. The plan is A, with B
as what `OG-6` decides. Council is asked whether that is the right way round.

## 9. Considered

- **Taking Leptos's graph** (MIT). It took 2.8 ms on the first test, against 2.5 for Iron today: every cell has a lock, and a formula leaves and rejoins its inputs' lists on every run. Its ownership is worth copying: a scope that frees what it made.
- **Marking and then asking, in Rust too,** as Svelte and Leptos do. It needs no heights, and it walks everything downstream on each change, including what an equal value would have spared. Rules that write many cells, and models that answer later, need an order anyway.
- **A JavaScript engine compiled into Iron.** 40 to 150 times slower than the browser's without its compiler.
- **A real web page as a component.** Still worth its own design, for work that needs no picking or overrides inside.
