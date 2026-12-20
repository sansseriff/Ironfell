# Rendering architecture decisions

19 December 2026 · Proposed implementation direction following the source
reviews. The benchmark viewer remains experimental. The [roadmap](../implementation/production-roadmap.md)
defines the proof required to change production.

[Explore the architecture interactively](explorer.html) · Open the HTML in a browser to trace a frame, switch a dependency or change simulation demand.

## Keep one authority and two ways to represent things

Iron owns identity, dependencies, authored values, undo, preview, time,
demand and component interfaces. One frame consumes a coherent settled
snapshot. Graph and renderer can live on the same worker. Device resources
and transient producer state remain outside the saved graph.

* Use document nodes when a person needs individual identity, bindings,
  reversibility or overrides. A 3D assembly can have two placements, shared
  geometry, distinct material parameters and separately pickable ports.
* Use a typed collection when a million samples, instances or particles
  implement one component. Keep stable local keys where picking or events
  require identity. Let a producer operate on dense rows and publish a
  revision, changed ranges and named summaries. Only selected outputs pay
  for graph dependencies. See [simulation](../research/simulation.md).

A single document can mix both. A gas chamber owns a particle batch, an
editable piston and a pressure output feeding a plot. Hiding the particles
removes visual work. A visible gauge can still demand simulation. The
renderer does not decide how often the simulation advances.

## What we take from Aardvark

Its adaptive graph supports a very similar demand model. Differences lie
in the observers and side effects. Iron can extend its existing evaluator
without translating F# transactions, dynamic closures or native code generation.

| Capability | Iron decision | First proof |
|---|---|---|
| Re-establish active dependencies when pulling even a cached value | Preserve recorded reads through projection reuse. A branch change replaces its subscriptions. | Switch an embed A → B with equal current pixels. Later A changes stay silent and B changes arrive. |
| Independent collection readers | Fan out the existing change drain once. Each active destination acknowledges its own work. | A sleeping view catches up after delete, reorder and slot reuse. |
| Dirty input with unchanged output | Compare at the producer boundary using trusted revisions or existing equality. Track rebinding separately. | Temperature changes while the cable geometry stays resident. |
| Adaptive resource acquisition | Keep logical demand, CPU representation, device binding and GPU use distinct. | Releasing one view leaves another view and submitted work valid. |
| Adaptive rendering tasks | Retain ordered spans and their actual dependencies. Rebuild only affected preparation. | Pan changes a view parameter. Dynamic transparent order still sorts where required. |

[Evidence](../research/reactive-execution.md) · [Resource model](resource-model.md) ·
[Invalidation](invalidation-model.md)

## Frame ownership and cost

1. A wake comes from input, a due producer, completed asynchronous work,
   changed demand, resize, exposure or recovery. Coalesce causes. A visible
   static document can sleep after presentation. A host heartbeat, if
   unavoidable, must return before graph or renderer traversal.
2. Apply transactions and previews through the existing Store. Advance only
   demanded clocks, accept current results and settle using existing ordering.
   Take changes once and route to present consumers, including nonvisual ones.
3. Reconcile membership before content. Update local geometry, material,
   placement, visibility and pass dependencies independently. A camera's
   new pixels can require composition with no edits to its surrounding scene.
4. Prepare work for dirty visible targets. Share immutable assets and
   producer outputs. Preserve view-specific order, density and attachments.
   Execute required passes in dependency order. Acknowledge a dirty target
   only after its result is valid. Present only if needed.
5. Retire allocations on the device's timeline. Record event causes, reused
   results, allocations, commands and bytes alongside CPU and wall time.

A dormant feature must not add an always-run system. Allocate no 3D pipeline
for a graph-only page and no plot atlas for a cube. Compile lazily with
explicit prewarming where first interaction requires it. A dense scene
may need linear work in genuinely changing rows or visible spans. For tiny
scenes use the same data directly without indexing, sorting or building
command caches unless a measured cost justifies them. Run dense streaming
updates as a contiguous pass when sparse bookkeeping costs more. Count
precision, correctness and memory alongside time.

## Ownership decisions

Keep wgpu and the retained 2D implementation. Maintain separate implementations
of [2D coverage](rendering-2d.md) and [3D visibility](rendering-3d.md).
Share contracts and concrete buffer or target helpers when both use them.
Keep Bevy as the stock editor and advanced rendering control. Remove an
engine dependency only after a matched editor view passes the qualification
matrix. Vello, Skia, Rive and ThorVG provide references and oracles. No
port, extra global scheduler or general graph framework is authorized by
these findings.
