# Deciding what belongs in Iron

Use the [mission](../../bitter-lesson/mission.md) as product authority.
A specialist's recommendation is a candidate. [Architecture decisions](../architecture/rendering-architecture.md)
and the [ordered work](../implementation/production-roadmap.md) settle conflicts.

1. Preserve stable identities, reversible manipulation, overrides, inspectable
   typed ports, linked views and undo. Reject changes that make a gesture a
   stream of authored edits. The [patch postmortem](../../notes/postmortem-universal-patch-algebra.md)
   explains why a single storage model for all these lifetimes failed.
2. Price the zero case first. A feature contributes no scheduled body, GPU
   pass or persistent full-resolution target before its first consumer.
   Track startup and retained memory separately. Continuous time is opt-in.
3. Price changes by their effect. A million fixed samples in two cameras,
   one moving marker and an edited axis tick are different kinds of work.
   Preserve source precision, gaps, hit identity and painter order. Count
   submitted work even when cached geometry makes preparation cheap.
4. Keep WebGL2, browser WebGPU and native viable. A faster optional backend
   must have a tested portable path and a reason to maintain both.
5. Prefer mechanisms that improve a named real interaction. Preserve useful
   gameplay concepts such as fixed steps, event queues, stable handles,
   batched updates and instancing. Scope excludes a general game framework,
   film production, CFD and field solvers. Those can supply data externally.
6. Demand a correctness oracle, cost counter and deletion or rejection rule
   before adoption. A renderer can win one stage and lose whole-app CPU.

Read the [engine](../../specs/engine.md), [runtime boundary](../../vision/10_engine-boundary.md),
[free-running views](../../specs/free-running.md), [3D components](../../specs/component-3d.md),
[ports](../../specs/ports-3d.md), [plot](../../specs/plot.md), [repeat](../../specs/repeat.md),
[render cache](../../specs/render-cache.md), [model interop](../../specs/model-interop.md)
and [qualification](../renderer-qualification.md) as design context. Several
describe proposals or superseded mechanisms. Check live code for implementation.
