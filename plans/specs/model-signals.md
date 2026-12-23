# Model signals: one reactive graph, half of it in JavaScript

**Status:** a proposal for council, 23 December 2026. Nothing is built. If accepted it replaces §3 of
[incremental models](incremental-models.md) (differences between whole answers); the measurements and checks there stay.

**Goal, in the user's words:** "performance comparable to plain html/javascript". A plain Svelte page replaying the doublet's captured
frames takes about 4 ms a step, 2.0 of it the optics. Iron takes 13.7.

## 1. The fault

A code model is one cell. Its program takes all its inputs and returns a whole picture. The program knew which value fed
which shape, and that is lost at `return`. Everything after it exists to find it again: normalising, packing, unpacking,
comparing, and running about 14 formulas on each changed shape. Comparing two whole answers (the earlier design) makes that cheaper. It does not
stop the program rebuilding everything, nor the engine being told nothing.

## 2. The proposal

A model's program runs **once**, to wire signals to shapes. After that only the functions whose signals changed run, and each
writes one property of one shape into the engine's graph.

```js
defineModel(({ rx, D, field }, ui) => {
  const trace = ui.derived(() => traceAll(rx(), D(), field()));
  const spot  = ui.derived(() => spotSize(trace()));
  return {
    outputs: { rms: () => spot().rms, rays: () => trace().rays },
    scene: [
      ui.rect({ key: 'card', x: 32, y: 572, width: 350, height: 396, fill: '@surface' }), // constant: sent once
      ui.text({ key: 'rms', x: 1000, y: 160, text: () => spot().rms.toFixed(1) }),         // one live property
      ui.each(() => trace().rays, r => r.key, ray =>
        ui.polyline({ key: () => ray().key, stroke: '@line-d', points: () => toPage(ray().points) })),
    ],
  };
});
```

1. **Inputs are signals.** The engine writes `D = 16.2` and nothing else. Source and theme are sent when they change.
2. **`derived` is lazy, cached and cut off** when its new value equals its old one, as in Solid, Svelte 5, Vue and Preact.
3. **A property given as a function is live.** It becomes an effect. A property given as a value is a constant.
4. **`ui.each` matches by key.** Each item has its own signal. This is the only place where new things are matched with old.
5. **One flush, one batch.** The engine sends its changed inputs, JavaScript settles, and one list of writes comes back:
   `create`, `remove`, `order`, `set(cell, value)`. Numbers and arrays travel as typed columns.
6. **Links between models are ordinary signals in JavaScript.** An output crosses only if something in Rust reads it.
7. **Large data** (meshes, grids, point clouds) is a buffer the program writes and marks changed, by range.

## 3. The Rust half

- A new producer publishes these writes with `Reactive::publish_delta`, straight onto the drawn nodes' leaves (`path.d`,
  `paint.stroke`, `transform2d.x`). There is no item record, no `repeat` over `query.value`, and no formula per property.
- `offer` already gives a bound leaf to its binding and lets the producer wait. A person's override is that binding. Removing it uncovers the model's value.
- Node ids come from the model and the key, as `NodeId::item_scope` does now, so picks, overrides, `repeat.omit`, undo and agent reads keep their
  addresses. The file stores the program, the inputs and the overrides, and never the shapes, as now.
- Actions, steps and state: `ui.state(initial)` is a signal the program owns. An action or a step writes it in the same flush. An
  action's `set` still becomes one undo step on the authored inputs.
- **Recovery.** JavaScript owns this state, so a new worker, a new document, or a lost batch means: run the setup again and
  publish everything. Batches are numbered. There is no difference protocol and no merging, since each cell has one writer.

## 4. What is hard

- **Reading a signal outside a function freezes it.** The setup runs with reads forbidden unless marked (`ui.untrack`), and the error names the property.
- **A formula between two models** makes a second trip across the threads in one frame. Today's chain does that too, for a formula.
- **Structure that depends on data** needs `ui.when` and `ui.each`. Programs with free control flow (loops that push shapes) must be turned inside out.
- **A runaway or slow program** still has to be stopped without losing the last picture (8 ms wait, 5 s limit today).
- **43 demo models, the standard library, plots, tubes and the prompt** are written for `run() → scene`. The old way would be deleted, not kept beside.
- **Agents.** Is this easier or harder to write correctly at the first try than returning a picture?

## 5. What it can and cannot buy

The doublet, ms per drawn frame, measured now, and a guess for afterwards:

| | Now | Guess | |
|---|---:|---:|---|
| The optics | 2.0 | 2.0 | the same arithmetic |
| Translating requests and answers | 3.9 | 0.3 | about 175 values and two meshes |
| Formulas, repeats, queries | 3.5 | 0.4 | writes to cells with no formula |
| Drawing: record 0.7, triangles 1.0, 3D 0.5, compose 0.8 | 2.9 | 2.9 | **untouched by this proposal** |
| Panels and the rest | 1.4 | 1.4 | another piece of work |
| **In all** | **13.7** | **7.0** | the plain page: about 4 |

So signals alone do not reach the goal. Drawing must fall by about half as well, and the panels' reads must go.

## 6. The test before any engine work

A throwaway page, outside the repository: the doublet and the filter rewritten this way, with a small signals core in a
worker, a batch of writes, and a stand-in for the engine's cells. It must show: (a) time in JavaScript per step, against the present programs and the
Svelte page; (b) values and bytes crossing; (c) that the result equals the present programs' output at every step; (d) that a fresh agent,
given a page of instructions, writes a new model correctly.
