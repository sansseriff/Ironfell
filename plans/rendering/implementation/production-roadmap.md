# Retained renderer implementation

20 December 2026. Work in [engine](../../../engine/README.md). Keep
[engine-bevy](../../../engine-bevy/README.md) frozen as a comparison and
native host. Shared logic lives in core. Every performance result must name
the executable, entry point, document, backend, and capabilities exercised.

## A · Independent build and isolated reference — complete

The workspace defaults to iron_engine. The [build](../../../engine/build.sh)
checks the normal and build dependency closure for Bevy and Vello. The
benchmark viewer requires the explicit coax-probe feature. Its worker and
specialized update rules stay under benchmarks. The default editor excludes them.

* On M5 Chrome WebGPU the [isolated driver](../../../.claude/skills/run-iron/coax-viewer.mjs)
  matched three distinct 960 × 714 pinned Coax crops with maximum absolute
  channel errors 1, 1, 1 on the 0–255 scale. The live control also ran six
  one-second windows. Both full windows accepted a JS answer and patched
  four objects per tick. Those timings belong to the isolated probe.
* The release-site build emitted one Iron WASM. The frozen WebGPU smoke
  passed six assertions. The WebGL2 reference, Bevy probe and native host
  type-checked. Native and WebGL2 still use the reference implementation.

## B · Normal web editor — complete at integration scope

The Svelte shell uses one live Store and a shared canvas with independent
panel cameras. The previous whole-window takeover and document copy are
gone. An edit through the inspector, drag or SDK reaches the same Store.
Scope installation stays pending through the reset event so the first SDK
transaction cannot race a late document replacement. Picking a shape inside
a 2D embed maps the pointer back through that occurrence before dragging.

* [Smoke](../../../.claude/skills/run-iron/smoke.txt) passed all six assertions
  on retained WebGPU. It moved the square from (500,420) to (620,340) and
  its bound shadow to (720,340), undid and redid the move, rejected an
  invalid transaction atomically and reloaded the saved document.
* [Editor check](../../../.claude/skills/run-iron/retained-editor.mjs) passed
  at 1× and 2×. It checks the actual WASM response, inspector edit, binding,
  history, split 2D/3D panels, isolated pan, zoom and orbit, resize, close
  and a new document with a JS SDK commit. With the private animated Coax
  fixture at 1×, replacing the demo kept drawing and changed cutaway pixels.
  This is a liveness check. The pinned comparison above covers only A.
* 104 document unit tests and 28 spatial tests passed, with one spatial
  benchmark ignored. Frontend checks passed with 11 warnings.

This milestone establishes a usable subset. Fixed lights, bounds-based picks,
missing image planes and partial tools still limit parity. A changed frame
can rebuild projections for all visible panels. SDK inspection currently
builds a spatial index per request. The whole-app goal of at least 50% less
CPU per frame on animated Coax remains unverified.

## C · Stop here until the research review

Before implementing C, reread the research discussion in the original thread,
the [source studies](../research/README.md) and [architecture](../architecture/rendering-architecture.md).
Recover the decisions and rejected approaches for Aardvark reader progress
and resource lifetime, Rive draw ordering and coverage, and ThorVG geometry,
invalidation and compositing. Map each proposed optimization to a specific
current call site, a correctness test and a counter. Review with the user.

The first unmet check is a matched cost breakdown in the **regular retained
editor**. Separate camera, model, layout, 2D preparation, 3D preparation and
presentation work. Count retired instructions and active CPU. Prove idle,
pan, a one-object edit and sleep/wake against fresh pixels before carrying
the earlier simulation and sparse-update experiments into this engine.

## Historical Bevy experiments

The numbered milestones and work order below describe the earlier host.
They supply controls and acceptance cases only. A–C above govern current work.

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

## Historical work order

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
