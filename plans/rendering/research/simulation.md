# Batched simulation through JavaScript

**Start with the existing producer contract.** Iron's piston already implements
most of the desired semantics. In `src/document_bridge/gas.rs::step_and_publish`
a host producer integrates 160 particle structs, checks composition liveness,
updates Bevy transforms and publishes one pressure signal. Bindings see the
gauge. The particles have no separate document histories. Keep this example
as a correctness control. Move the loop and visualization into a batch before
considering more general ECS facilities.

## What is expensive

`src-ui/runtime/code_model_worker.ts::runJob` retains state by node, source
and reset inputs. It normalizes the scene and passes the payload through
JSON. Even the shared answer buffer transports length-prefixed UTF-8 JSON
(4 MiB total, with a message fallback). A typed array inside state is useful
today. Returning every position through that path would reintroduce conversion
and allocation. `Store::resolve_query` rejects obsolete answers by sequence.
That protects publication but cannot reverse worker-side mutations.

[Probe](../../../.claude/skills/run-iron/packed-producer.mjs) ·
[Raw run](../../../benchmarks/render/results/packed-producer.json).
Run `bun .claude/skills/run-iron/packed-producer.mjs` on macOS. Chrome
158.0.8127.37, M5. One dedicated worker integrates two coordinates with
fixed 1/120 s steps and flips velocities at box edges. The test sends
one request at a time and returns identical Float32 positions to the page.
Both paths pack the same active rows (every 625th slot for the sparse case). One stringifies an ordinary array, parses
and converts back. The other transfers the staging buffer and returns it
for reuse. Outside timing, all Float32 bit patterns are compared in order with the first JSON window. The raw run includes each iteration.
Two windows each in JSON, transfer, transfer, JSON order, five warmups and
20 timed iterations per window. Means of round-trip wall times in ms.

| Capacity | Active | JSON | Transfer | Binary bytes |
|---:|---:|---:|---:|---:|
| 0 | 0 | 0.015 | 0.015 | 0 |
| 1 | 1 | 0.0125 | 0.0125 | 8 |
| 160 | 160 | 0.045 | 0.0175 | 1,280 |
| 100,000 | 160 | 0.0375 | 0.0175 | 1,280 |
| 10,000 | 10,000 | 0.7025 | 0.040 | 80,000 |
| 100,000 | 100,000 | 7.150 | 0.2125 | 800,000 |

Small differences are below useful timer precision. Empty rows force a
message to measure overhead. A sleeping producer should send none.
The dense integration loop averaged about 0.18 ms. This test omits Iron,
realistic interactions, arbitrary scatter and index transport, the shared response protocol,
Wasm copies, spatial indexing, upload, presentation and retired instructions.
It shows where to experiment, with no implied speedup for Iron as a whole.

## Proposed API and ownership

Illustrative model code. The batch and step interfaces below are proposals.
Keep the model's external inputs and outputs as component ports.

```js
step({ dt, inputs, events }, state, output) {
  const {x, y, vx, vy, count} = state;
  for (let i = 0; i < count; ++i) {
    vy[i] += dt * inputs.gravity;
    x[i] += dt * vx[i];
    y[i] += dt * vy[i];
  }
  output.instances("dots", {x, y}, {first: 0, count});
  output.signal("active", count);
}
```

* One producer owns mutable, typed position and velocity columns. Dense
  row is an implementation detail. A stable local key plus generation
  maps picks to rows. On swap removal repair the moved key, mark the
  destination dirty, shrink live length and invalidate old picks. Test
  generation reuse and deterministic iteration. Avoid reorder when order
  affects interaction or transparent drawing.
* Apply spawn, despawn, parameter and pointer events in sequence between
  steps. Use a seeded RNG, fixed tick number and bounded catch-up. Pause a
  hidden producer only if no other view or graph consumer needs its output.
  Reset elapsed origin on resume. Decouple simulation rate from presentation.
  Entering a second view never advances the simulation twice.
* Schedule **one** stateful job per producer at a time. Distinguish ticks
  from demand-driven query evaluation. Tag results by document instance,
  node, reset generation, sequence and base revision. Accept state advances
  once, buffer inputs during execution, discard old generations after edits
  or worker restart. Define reset or replay for scrubbing. A skipped visual
  publication requires a complete next snapshot or a delta from the last
  acknowledged revision. Never drop an input event with a superseded frame.
* Start asynchronous. Transfer an immutable staging buffer and a small
  validated header, keep simulation state worker-local, return the staging
  buffer after consumption. A blocked engine worker cannot receive a normal
  postMessage during Atomics.wait. Target next-frame consumption, measure
  latency, retain the last complete snapshot under backpressure. If same-frame
  coupling is required, investigate explicit shared slots with ownership and
  admission limits. Native must test its own JS transport. Validate sizes,
  finite coordinates, offsets and allocation limits before GPU writes.
* Publish aggregate signals with existing producer ownership and conflict
  checks. Deliver bulk ranges to a retained instance stream shared across
  views. Couple them by accepted revision so a gauge and its positions agree.
  Keep ordinary scalar and selection dependencies cheap. Where a model
  needs individual editable parts, promote those selected parts explicitly
  via transactions. Freeze a scalar with Store::freeze. Define an explicit
  snapshot operation for durable arrays before promising particle history.
* Use portable instanced vertices first. Benchmark interleaved Particle
  records against separate columns with the same algorithm. Filament's
  SoaCache::insertNew demonstrates why stale generations must be removed
  before row reuse. Its trackInstanceBuffer delays history changes to a
  common commit. Borrow those invariants. GPU kernels become candidates
  only after profiling CPU integration, transfers and readback together.

## Integration boundary

In the first experiment send one immutable XY batch as a transferable beside
the ordinary scalar result. Join by generation and sequence in ModelLoader.
The engine worker validates both halves and copies the packed columns into
bounded Wasm staging memory through one typed call. Bind two Float32
instance-rate attributes to the same buffer at their column offsets. Carry
key-to-slot changes separately. Publish pressure and expose the new ranges
only after the complete result is accepted. Count JS-to-Wasm bytes and GPU
writes separately. This is a copy budget, not a zero-copy claim.

ModelLoader.restart replaces a shared worker. Treat restart as a generation
change for **all** stateful producers on it, even idle producers. Initially
reset from their declared initial state, surface that reset, cancel stale
jobs, and explicitly report unacknowledged inputs. Never blindly retry a
stateful action against empty state. Test A timing out while B has advanced
and has one pending event. Require checkpoint and ordered replay before
claiming continuity across restart.

## First application test

Run the piston in two views at 0, 160, 10k and 100k particles with a fixed
seed. Compare pressure, bounce sequence, picked IDs and a freeze/undo cycle
against the same integrator with matched precision. Test a sleeping tab,
an offscreen producer feeding a visible gauge, stale answers, restart,
non-contiguous changes, queue saturation and a disappearing last view.
Require no per-particle JSON, graph nodes or draw calls. If transfer still
dominates, test an engine-local Wasm kernel before adding a GPU compute API.

```
deep|iron/src/document_bridge/gas.rs|step_and_publish and producer liveness
deep|iron/src-ui/runtime/code_model_worker.ts|runJob, freshState, serialization
reviewed|iron/src-ui/runtime/answer_buffer.ts|header and canWait
reviewed|iron/src-ui/runtime/model_loader.ts|batch, timeout and collection
reviewed|iron/src/iron_document/src/lib.rs|register_producer, publish_delta, freeze, resolve_query
reviewed|iron/src/iron_document/src/graph.rs|publish_delta, held signals
reviewed|filament/filament/src/details/Scene.cpp|insertNew, trackInstanceBuffer
```
