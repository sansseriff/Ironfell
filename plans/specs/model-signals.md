# Model signals: one reactive graph, half of it in JavaScript

**Status:** a proposal, second draft after council, 23 December 2026. Nothing is built in Iron. If accepted it replaces §3
and §7 of [incremental models](incremental-models.md); the measurements and checks there stay. Work keys `MS-0` to `MS-5`.

**Goal, in the user's words:** "performance comparable to plain html/javascript".

## 1. The fault

A code model is one cell. Its program takes all its inputs and returns a whole picture. The program knew which value fed
which shape, and that is lost at `return`. What follows exists to find it again: packing, unpacking, building values,
and running about 14 formulas on each changed shape.

## 2. The proposal

Two halves, joined by one **batch of writes**. They can be built and judged apart.

### 2.1 The Rust half: writes go straight to the leaves

A batch says `create`, `remove`, `order` and `set(item, leaf, value)`. A new producer publishes the values with
`Reactive::publish_delta`, onto the drawn nodes. No formula runs to carry a finished value to the screen.

- **The repeat stays** as the owner of a scene's keys, item scopes, order, `repeat.omit`, entering and leaving. The batch feeds its keys. Two views of one
  model keep separate picks and overrides.
- **A small cold record per item** keeps what is not drawn: key, name, `meta` and `drag`. Picking, drags and agents read it there.
- **A person's override wins.** Overrides are stored constants, and today a producer's value hides a constant (`read_with`). So a leaf with an
  override makes the model's value wait beneath it, kept up to date, and dragging such a leaf is allowed (`handle_in` locks it today). Removing the
  override shows the newest model value.
- **Values are checked and typed on arrival** (paths, colours, columns), which formulas do today in `as_leaf_kind`.
- **The file is unchanged:** source, inputs, omissions, overrides. Never the shapes.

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
- A program that throws sends nothing for that model. What it had not sent stays marked unsent.
- A worker is replaced after 250 ms, as now. The program that hung is set aside before the others are wired again. `ui.state` is lost, as state is today.
- A model runs only while something shows it: demand comes from the visible page, since no formula reads the answer any more.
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

**One of N shapes moves,** JavaScript only, hot loop, ms:

| | 50 | 800 | 3,200 |
|---|---:|---:|---:|
| Signals | 0.002 | 0.002 | 0.004 |
| Today: build and normalise, before any packing | 0.07 | 0.96 | 4.0 |

With 800 of 800 moving, signals take 1.3 and today's way 1.0.

**The Rust half,** in Iron's own store, compiled to WebAssembly, at frame pace: 186 writes, a fifth of them outlines sent as text, take **0.2 ms among 235
shapes and 0.3 among 3,200**. Formulas, repeats and queries take 3.5 today. It leaves out the override check, the repeat's keys and drawing.

**What this says:**

- **The Rust half holds most of the gain,** and it needs no change to any program.
- **On the doublet, signals and comparing tie.** Everything on that page changes. Signals win where little does, and the more so the larger the scene.
- **The doublet's program does 18 times more work than it needs.** `#84` traces 127 rays for each of 51 colours through a lens that is the same all round. Seven
  weighted rays give the same picture: no drawn value differed in 228 steps. That saves about 1 ms here, and would on a web page too.

## 4. What it can and cannot buy

The doublet, ms per drawn frame. The first column is measured, the others are estimates that add up:

| | Now | Rust half | and the optics corrected | and drawing | and panels |
|---|---:|---:|---:|---:|---:|
| Programs, and preparing shapes | 2.6 | 2.6 | 1.7 | 1.7 | 1.7 |
| Requests, packing, unpacking | 3.4 | 0.3 | 0.3 | 0.3 | 0.3 |
| Formulas, repeats, queries | 3.5 | 0.3 | 0.3 | 0.3 | 0.3 |
| Drawing | 2.9 | 2.9 | 2.9 | 1.5 | 1.5 |
| Panels and the rest | 1.4 | 1.4 | 1.4 | 1.4 | 0.7 |
| **In all** | **13.7** | **7.5** | **6.6** | **5.2** | **4.5** |

The same page without Iron takes about 4.3 now (3.4 to apply, and about 1 of style, layout and paint) and about 3.4 with the optics corrected. So **near parity is in reach, within
about 1 ms, and only if drawing and panels are part of the plan.** Neither API reaches it alone.

## 5. Building it

| Step | What | Done when | Net lines |
|---|---|---|---:|
| `MS-0` | `IM-0`'s checks, a single-frame trace, and the page of §3 as a control | They run, and record today's failures | +450 |
| `MS-1` | The batch and the Rust half (§2.1, 2.3), web and native. Today's programs feed it, compared in the worker for now. Requests carry only what changed. The old answer path goes | Doublet at most 8 ms. 3,200 shapes, 1 moving: the engine at most 1 ms more than for 50. The random history test, with late and lost batches, throws, restarts, omissions, overrides, undo, hide and show, equals a fresh page every time | +500 |
| `MS-2` | Drawing: kept glyph triangles, circles and rounded rectangles as instances, reused buffers | Doublet's drawing at most 1.6 ms, pixels equal | +400 |
| `MS-3` | **A test of the API with fresh agents,** before it is built in: the same unfamiliar tasks in both styles | §6 | 0 |
| `MS-4` | The JavaScript half. 43 demo models, the library, plots and the prompt move to it. `run() → scene` and the comparing go | One API. Every demo's drag at least as fast as after `MS-2` | +300 |
| `MS-5` | The cost report in `iron.verify()`, worked examples, the optics corrected | As in `IM-5` | +300 |

The panels' reads belong to the document-size work. The line counts are guesses to stop at, not estimates to trust: at 1.4 times a step's figure, stop and ask.

## 6. What would stop it

- **All of it,** if `MS-1` cannot bring the doublet under 9 ms.
- **The signals API,** if fresh agents get it right at the first try clearly less often than `run()` (by more than one task in ten), or leave a value that silently does not update.
  `MS-1` and `MS-2` stand either way, and `run()` with comparing stays as the one API.

## 7. Considered

- **A mutable, three.js-style API:** missed updates and cleaning up become the author's problem.
- **A compiler, as Svelte has:** hides what runs when, and is one more thing to maintain.
- **A real web page as a component:** near-web speed, but no picking, overrides or undo inside. Worth its own design, as a way out for some work and not as the answer.
- **More than 5,000 items in a scene** is refused today, and `repeat.max` stops at 10,000. Beyond that is instanced or buffer data, not items.

## 8. Council

GPT Astra 6.3 and Claude Opus 5.6, high effort. Gemini Neon 4 was asked for and is not available here. Round 1 (`96e54ea9`): both said *go with changes*, 6/10. They found that a model's value would have hidden
a person's override, that dropping the repeat would have broken picks and drags, that numbered batches alone would have lost values, and that the draft had not
compared itself with `run()` and a comparison. All are changed above.
