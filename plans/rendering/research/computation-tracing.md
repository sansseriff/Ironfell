# Why did a JS plot run in iron_engine?

Source review at Iron `bb2cd6ecbe9d`. Proposed checks below have no timing results.
Start with a trace of the existing graph and one cursor drag. Separate the cost of
running JS from publishing its answer and rebuilding a drawing.

## What the implementations actually observe

**Salsa** records keyed query reads in the active query. An untracked read lowers
durability and marks the query untracked. Deep verification asks whether each input
changed since the old **verification** revision. After execution, an equal result can
keep the old **change** revision even though its dependencies have changed. Salsa
guards against provisional results, active cycle heads and reduced durability.
`WillExecute` and `DidValidateMemoizedValue` distinguish work from reuse. Neither
event names the input that failed validation. Capture that edge at the decision.
[Reads][sr] · [verification][sv] · [backdating][sb] · [events][se]

**FSharp.Data.Adaptive** passes the caller through an evaluation token. A read
adds the caller to the input's outputs. Transactions notify and enqueue dependents.
A dirty map can pull its input and skip its function on `cheapEqual`. A bind can
detach the previous inner value when its selector changes. This input comparison
doesn't establish equality of a newly computed result. In **Aardvark**, even after
`GetChanges` updates the task list, update and draw each walk the current list.
Count notifications, function calls and draws separately.
[Caller][fc] · [transaction][ft] · [map and bind][fm] · [render tasks][ar]

**React Compiler** derives a minimal set of safely hoistable property accesses per
reactive scope from its intermediate representation, including optional chains.
Generated code compares cached dependencies with `!==` and stores scope outputs.
This is a static decision about what can be checked before executing a scope.
It supplies neither a log of the branch actually taken nor semantic equality for
fresh results. Recreated input arrays miss identity checks, in-place edits can
escape them, and Iron's NaN auto values compare unequal to themselves.
[Dependency inference][ri] · [generated checks and stores][rc]

## Where the plot spends work

Paths below are relative to [iron_document/src](../../../core/iron_document/src/).

* `std/plot.xml:122,173–174,247–250` feeds cursor and interpolated value into
  the same input record as series and scales. `std/plot.js:270–299,319–348`
  builds paths before the cursor and returns both under `data`. Recording every
  read of this one invocation still makes cursor motion a valid reason to rerun.
  Comparing paths afterwards saves downstream work only. To skip construction,
  isolate the cursor calculation, consuming the resolved plot layout, scales,
  cursor, interpolated value and formatting inputs. Keep the public ports.
* `std/plot_line.xml:12–19` already selects series directly for solid unsmoothed
  linear lines. Preserve that control. The JS fallback in `std/plot_layer.js:5–42`
  looks up `data[name]` dynamically. Record the selector and selected column,
  including a missing key. Changing the selector must replace the old edge
  even when the two columns yield identical paths.
* `graph.rs:1386–1440,3917ff` already filters changed producer leaves and tests
  selective wakeup. Publish independently consumed outputs there. A single
  changed record still invalidates readers of that leaf. Compare small typed
  outputs by Iron value semantics and reuse immutable series revisions for large
  payloads. Account for withdrawals. Avoid a full series scan on cursor motion.

## Smallest experiment

1. Add an opt-in bounded trace at demand, invalidation, execution and publication.
   Correlate edit/frame, instance, kernel version and request ID. Record the first
   failing input path and old/new revisions, or cold start, source edit or forced
   run. Record read-set changes, equal/changed/removed output keys, stale replies,
   consumer calls, JS time, bytes transferred and drawing uploads. Link each wake
   to its cause. A first failing edge is sufficient evidence, not an exhaustive list.
2. If broad inputs dominate, instrument immutable host reads at port, field and
   column granularity. Track presence, enumeration and length where observed.
   Bound tracking at whole columns for sample loops. Commit reads only with the
   accepted answer. Keep conservative whole-input invalidation on unsupported
   access or failure until recovery. Version font metrics used by `ui.measure`.
   Require explicit clock and randomness inputs or disable reuse for impure code.
   A proxy inside JS cannot save bytes already serialized by the host.
3. Replay cursor-only motion with fixed axes against a fresh evaluation. Require
   matching cursor, labels, paths and picks, zero warm path builds and zero series
   uploads after splitting. Switch equal columns, edit the old then the new one,
   insert a missing column and undo. Only current reads should wake the layer.
   Change scale or font metrics as positive controls. Compare tracing off/on.

[sr]: https://github.com/salsa-rs/salsa/blob/7699c1c05bbef4231d4fe76b55114f64d46b9986/src/active_query.rs#L107-L162
[sv]: https://github.com/salsa-rs/salsa/blob/7699c1c05bbef4231d4fe76b55114f64d46b9986/src/function/maybe_changed_after.rs#L585-L635
[sb]: https://github.com/salsa-rs/salsa/blob/7699c1c05bbef4231d4fe76b55114f64d46b9986/src/function/backdate.rs#L15-L59
[se]: https://github.com/salsa-rs/salsa/blob/7699c1c05bbef4231d4fe76b55114f64d46b9986/src/event.rs#L34-L61
[fc]: https://github.com/fsprojects/FSharp.Data.Adaptive/blob/27f195ef03db4d4aa88ac39088bbe2b79e9b9d00/src/FSharp.Data.Adaptive/Core/AdaptiveObject.fs#L140-L197
[ft]: https://github.com/fsprojects/FSharp.Data.Adaptive/blob/27f195ef03db4d4aa88ac39088bbe2b79e9b9d00/src/FSharp.Data.Adaptive/Core/Transaction.fs#L239-L255
[fm]: https://github.com/fsprojects/FSharp.Data.Adaptive/blob/27f195ef03db4d4aa88ac39088bbe2b79e9b9d00/src/FSharp.Data.Adaptive/AdaptiveValue/AdaptiveValue.fs#L240-L325
[ar]: https://github.com/aardvark-platform/aardvark.rendering/blob/6b3a2eba8a8bc01d7c8599acdbee810a0cd5c776/src/Aardvark.Rendering/RenderTasks/AListRenderTask.fs#L54-L89
[ri]: https://github.com/facebook/react/blob/b8346a23d1f3d2d9343c87efcae3bd9421cd3047/compiler/packages/babel-plugin-react-compiler/src/HIR/PropagateScopeDependenciesHIR.ts#L54-L107
[rc]: https://github.com/facebook/react/blob/b8346a23d1f3d2d9343c87efcae3bd9421cd3047/compiler/packages/babel-plugin-react-compiler/src/ReactiveScopes/CodegenReactiveFunction.ts#L570-L680
