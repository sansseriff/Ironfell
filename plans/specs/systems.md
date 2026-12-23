# Systems: simulation at the leaves of the graph

**Status:** Designed 2026-12-22, at the user's request. Not built. It is `TD-11` in the
[3D engine roadmap](../rendering/implementation/engine-3d-roadmap.md), and turns the
[typed producer study](../rendering/research/simulation.md) into an API. It replaces the
earlier optional plan for trusted simulation components.

## 1. The idea

The reactive graph is good at a few hundred things a person edits. It is the wrong place
for ten thousand things that change 120 times a second. So a component may own **tables**:
packed typed columns that its own code steps through. The graph sees one node, whatever
the number of rows.

```text
document inputs ──▶ one component node ──▶ named numbers (count, pressure) ──▶ the graph
                      │ tables: x y z vx …      
                      │ systems, in order       ──▶ columns ──▶ GPU instances
   events, ray hits ──▶
```

It has an ECS's data layout and its loops. It has no scheduler, no component joins and no
second reactive graph: the systems run in the order the author lists them.

## 2. The API

Names may change while building; the ownership in §3 may not.

```js
export default defineModel({
  inputs: { gravity: 9.8, running: true },
  rate: 120,                                    // steps per second
  tables: { ball: { x: 'f32', y: 'f32', z: 'f32', vy: 'f32', hp: 'f32' } },

  start({ ball, random }) {
    for (let i = 0; i < 1000; i++) ball.add({ x: random(), y: 2, z: random(), hp: 1 });
  },

  systems: [
    function fall({ ball, inputs, dt }) {
      const { y, vy, count } = ball;            // Float32Array columns
      for (let i = 0; i < count; i++) { vy[i] -= inputs.gravity * dt; y[i] += vy[i] * dt; }
    },
    function damage({ ball, events }) {
      for (const e of events.hit ?? []) {
        const i = ball.row(e.row);              // -1 once that ball is gone
        if (i >= 0 && (ball.hp[i] -= e.args.amount) <= 0) ball.remove(e.row);
      }
    },
  ],

  view({ ball }, ui) {
    return {
      data: { alive: ball.count },              // ordinary outputs: bind to them anywhere
      scene: [ui.instances({ key: 'balls', geometry: ui.sphere(0.05),
                             rows: ball, position: ['x', 'y', 'z'] })],
    };
  },
});
```

## 3. Who owns what

**Iron owns** the fixed clock, row identity, adding and removing rows, event order, the
random seed, ray queries, transport to the GPU, picking, and when to sleep. These are the
parts that are easy to get subtly wrong and must agree with undo and with other views.

**The code owns** every algorithm: integration, collisions, neighbour grids, rules. Iron
adds no physics functions. A model that wants a grid or a solver writes or imports one.

* **Rows** are dense, and removing one moves the last into its place. A row's key (a
  number and a generation) never means a different row later, so a pick or an event for a
  removed row finds nothing.
* **Steps** are fixed. Drawing never changes the number of steps, and two views of one
  component never step it twice. After a pause it resumes instead of catching up.
* **A step is not an edit.** Tables are session state: never saved, never undone. `Keep`
  on a selected row, or a freeze of the whole table, writes it into the document as one
  undo step. A change to an ordinary input during a run is a normal, undoable edit.
* **Reset** happens when the code or a declared `resetOn` input changes, when the worker
  restarts, or on request.
* **Sleep.** With no visible view and nobody reading an output, there are no steps.

## 4. Events between things that were never connected

A bullet hits a target that knows nothing about the gun.

1. A system in the gun calls `world.ray(from, direction, { then: 'hit', args: { amount: 1 } })`.
2. At the end of the step the engine answers that step's rays together, against the same
   triangles and cuts that picking uses. A part's moving pose counts; a hidden or cut part
   does not.
3. If the nearest thing hit belongs to a component that declares a `hit` event, Iron
   delivers it before that component's next step, with the part, the row if any, the point,
   the normal and the sender. Otherwise the nearest ancestor that declares it receives it.
   Nothing declares it: nothing happens. The sender always gets `rayDone` with the result.
4. The receiver's own systems decide what a hit does.

The sender names an event, not a receiver, and never writes into another component. A
receiver's list of events is part of its interface, beside its ports. `emit(name, args)`
sends without a ray, to components in the same context that declare the name.

Events are applied in order of step, sender and sequence, so a run repeats exactly. The
answer arrives one step after the question (8 ms at 120 steps a second), because models
run in a sandbox apart from the scene. Rays against a component's **own** rows are its own
code and have no delay.

A simulated event changes tables only. It never writes the document, so a running game
cannot fill the undo history. A person's press can still run an ordinary action, which can.

## 5. What it replaces

* Using `state` with a clock input as a hand-made time step. `state` stays for actions
  that are not about time.
* The separate packet for `ui.points`, if it still exists: points become an instance table
  drawn in 2D, using [kernel geometry](kernel-geometry.md)'s columns.

`trace` and `accumulate` stay: they are graph values, for one number at a time.

## 6. Not included

Queries across components' tables, systems shared by several components, parallel systems,
GPU-run systems, saved runs and rewinding. Each waits for a real model that needs it. The
sharing one would need the wider design rejected in
[rejected techniques](../rendering/research/rejected-techniques.md).
