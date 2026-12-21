# Production work order

Run vertically against real documents. Keep one runnable stock control.
Do not remove Bevy, add a new runtime graph or rewrite the rasterizer in
this investigation. Each row ends in a decision. [Acceptance](qualification.md)

## First milestone · two views of one live document

Passed 20 December 2026 at proof scope for rows 1 and 1b in the normal
editor. Next verify simultaneous document and camera invalidation against
fresh pixels. The full qualification matrix and production producer remain open.
[Driver and scope](../../../benchmarks/render/coax3d/two-views.md)

* Pan one panel without moving the other. For stable camera bindings require
  fresh pixels in both, zero surrounding chunk recordings and zero content
  preparations after warming. Exercise fractional zoom and atlas reuse.
* Cover one tab for at least 30 updates. Require zero draws there while its
  sibling advances. The first resumed draw must use the latest revision.
* Use one JS-generated typed buffer and one upload per accepted revision
  across both cameras, with 10,000 instances and unchanged document node IDs.
  Verify marker pixels appear, move and disappear on disable.

After this proof, follow the [reference documents](reference-demos.md) for
larger acceptance workloads. [Trusted simulation components](simulation-components.md)
are a separate optional extension. No shared-memory dependency in this gate.

## Second milestone · sparse delivery and typed model output

20 December 2026 · [Reproduction and evidence](../../../benchmarks/render/coax3d/two-views.md#second-milestone--sparse-camera-updates-and-authored-point-batches).
The two-view camera control skips full page reconciliation and raster
scans on stable pixel updates. The ordinary code model API now delivers
typed 2D points and a named output to a second model. A single interior
point edit wrote one GPU instance. This covers the transport portion of
row 4. The piston lifecycle and a general 3D producer remain open.

## Third milestone · publication cost and concurrent edits

20 December 2026 · [Measurements and differential test](../../../benchmarks/render/coax3d/point-cost.md).
Two camera checkpoints match independent fresh editors on WebGPU and
WebGL2. Transaction inventory now reads the authored binding of a scene
without requesting its geometry. Status and inspection project metadata
directly. Point validation shares the bounds pass.

## Fourth milestone · persistent particles in two views

20 December 2026 · [Measurements and data audit](../../../benchmarks/render/coax3d/point-stream.md).
Two stateful code models separate a clock-driven group from stationary
geometry. Both panels consume one document. The stationary group had zero
evaluations during timed windows. WebGPU and WebGL2 passed the pause,
wake, reset, detached preview, undo and reload checks. Model reads now
project data before serialization and point summaries avoid contour creation.

## Fifth milestone · isolate publication, scheduling and presentation

20 December 2026 · [CPU attribution and backend comparison](../../../benchmarks/render/coax3d/engine-control.md).
Both Bevy builds already share a GPU series shader. With 960 movers,
current and Vello measured 8.41 and 8.61 ms CPU. Removing only the live
redraw trigger in an experimental build eliminated all data-only canvas
acquisitions. [Indexed publication](../../../benchmarks/render/coax3d/scattered.md)
saved 91% of isolated CPU for 960 scattered edits and lost at full density.
These are experiments. Production scheduling and packet formats are unchanged.

Next separate clock demand from visual invalidation with explicit coverage
for cameras, procedural draws, texture updates and sleep/wake. Then track
a sparse edit from producer to retained mesh with base revision recovery,
bounds shrinkage and two real readers. Preserve full snapshots for dense
updates. Profile foreground thread-pool work and idle main schedules before
setting an engine replacement budget.

## Work order

| Priority | Change | Ship or stop condition |
|---|---|---|
| 0 | Add wake and resource counters at the existing change drain, preparation, submission and presentation. Reproduce delayed atlas reuse and divergent revisions with two views. | Fix a demonstrated stale read before optimizing. Reject a general resource registry if existing keys and lifetimes suffice. |
| 1 | Keep a single live editor document. Trace camera-only updates through the existing bridge, isolate a texture-content wake from binding replacement and surrounding vector work. Keep one real panel, inspector, undo and selection active. | One accepted pulse updates four objects and one composite per affected view without fresh 2D recording. If counters already show zero, follow the next largest measured cost. |
| 1a | Compare stock, demand-gated Bevy and standalone with matching editor services. Separate renderer preparation from host wake cost. | Retain Bevy when gating removes the fixed cost. Abandon engine replacement if it cannot deliver a measurable incremental win with parity. |
| 1b | In parallel run the typed batch from [simulation](../research/simulation.md) through one instanced stream on the existing device. | Require one accepted revision, bounded copies and zero per-row JSON. No standalone port prerequisite. |
| 2 | Separate camera translation from placement uploads in a static panel. First use a safe unclipped span. Extend to clips and groups only after differential checks. | During an in-bounds pan no full traversal, placement upload or tessellation. Measure remaining draw encoding before choosing bundles, coalescing or tiles. |
| 3 | Recolor and independently move two Coax placements using stable geometry. Run on ordinary Bevy and standalone. Only if it beats gated Bevy, timebox a portable binding and surface feasibility spike to one engineering day. Stop on incompatible limits or duplication. Full cross-platform parity requires a separate decision. | Zero geometry bytes on color edits, correct sorting and picks. Keep Bevy if matched CPU, fidelity or maintenance costs favor it. |
| 4 | Expand the successful 1b proof through the existing code-model host. Use the piston, a gauge and a linked plot. | Correct pause, reset, replay, bounded transport and freeze/undo. No per-row scene JSON or document expansion. Stop at a CPU kernel if adequate. |
| 5 | Close 2D and 3D fidelity gaps on the same view. Prioritize isolated opacity, transformed embeds, assets, glyphs, AA, then advanced material features. | Parity gates precede replacing the production path. Removing an old subsystem includes deleting duplicate projection and state. |

Portable shader validation and correctness fixtures can start immediately.
Do not build a second editor around the isolated viewer. Keep its measured
role as a lower-cost reference. The whole-app 50% target stays in force. Derive a separate renderer budget
from attribution in row 0. If the measured removable share is below half,
prioritize host and model work rather than claiming a renderer can close
the entire gap.
