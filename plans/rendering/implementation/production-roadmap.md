# Retained renderer implementation

20 December 2026. Work in [engine](../../../engine/README.md). Keep
[engine-bevy](../../../engine-bevy/README.md) frozen as a comparison and
native host. Shared logic lives in core. Every performance result must name
the executable, entry point, document, backend, and capabilities exercised.

3D work from 22 December 2026 is ordered in the [3D engine roadmap](engine-3d-roadmap.md)
(`TD-1`–`TD-10`), waiting on the user's approval.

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
and partial tools still limit parity. A changed frame
can rebuild projections for all visible panels. SDK inspection currently
builds a spatial index per request. The whole-app goal of at least 50% less
CPU per frame on animated Coax remains unverified.

## C · Reactive retained editor, WebGPU

The original architectural decisions still fit the editor. The exception is
the earlier proposal to develop both hosts. Bevy is frozen. The measurements
below exercise the normal Svelte worker and iron_engine, with one live Store.
No second reactive graph, benchmark worker or captured page is involved.

### What the source review changed

* **Aardvark.** FSharp.Data.Adaptive Traceable/History.fs (Read, GetChanges)
  keeps reader progress separate from the producer. PreparedRenderObject.fs
  ties resource ownership to prepared users. Iron already settles dependencies
  and produces Changes. Editor::tick takes one batch. Each Page checks its
  recorded node set without draining anyone else's changes. World maps
  generated identities to draw slots and excludes repeat prototypes. Panels
  independently retain camera, selection, target and prepared commands.
  A hidden view loses its observer and local targets. Reopening reads current
  state once. A remaining consumer keeps shared geometry alive. The last
  close releases those caches immediately. No grace timer or history queue.
  This covers synchronous readers and snapshot catch-up. Independent delayed
  readers needing intermediate events would require a different contract.
* **Rive.** The mutation IDs and cached triangulation in rive_render_path.cpp
  inform the distinction between local commands, placement and GPU contents.
  Page::update patches all occurrences of eligible leaves. Equal commands
  keep their recordings. New pixels in a camera target leave the texture
  binding and surrounding drawing order intact. A replacement target gets
  a new binding. Preserve painter order across transparent draws. The
  [coverage study](../research/antialiasing.md) still applies. Retention
  alone says nothing about winding, subpixel edges or overlapping opacity.
* **ThorVG.** tvgPaint.cpp propagates inherited flags and restricts fast
  paths for masks and clips. Iron records visited ancestors even when they
  suppress drawing. Only unclipped leaves with stable membership reuse
  inherited transform and alpha. Ancestor, visibility and clip changes
  can reproject the page. Structure and relation changes currently invalidate
  all live pages. A 3D material crossing the opaque boundary rebuilds the
  ordered list. No speculative reordering or flattening of isolated groups.
* **Packed simulation.** One code-model state owns a typed array. The existing
  query sequence and typed packet deliver a snapshot. Geometry::run_item
  instances one marker over a persistent XY vertex buffer. Compare against
  the last actual upload, coalesce neighboring changes and bound fragmented
  writes. A new revision still takes a linear CPU scan and copies. A producer
  range protocol would need revision-gap recovery before trusting its hints.
  Per-particle document identity, physics, shared-memory plugins and replay
  are outside this proof.

### Verification in the real editor

| Exercise | Evidence and counter |
|---|---|
| Static document | No extra ticks over the stream test's quiet interval. The worker requests time for animation or unsent queries. Input, replies, resize and fonts can wake it. Chrome itself still uses CPU. |
| Inspector and undo | retained-editor.mjs changes one square and its bound shadow. Two leaf_patches, zero projections, changed pixels, exact original crop after undo. Passed at 1× and 2×. |
| Pan, zoom and orbit | Unchanged sibling draw count, no new projections or world rebuilds on pan/zoom. Reverse pan restores the fresh crop. Camera changes still replay cached placements in the affected 2D view. This does not establish constant-time panning. |
| Animated Coax | One camera, one composite, four object patches and 640 bytes per warm viewer draw. Zero 2D projections and 3D rebuilds. Cutaway pixels change. |
| Linked JS stream | retained-stream.mjs exercises 10,000 points in two views, one allocation, 80,000 initial bytes and eight bytes for one edit. A covered view skipped 54 draws and resumed with matching relative marker pixels without uploading again. |
| Regression | Six ordinary smoke assertions, dependency guard, site build, frontend check (11 warnings), 104 document and 28 spatial tests, one ignored benchmark, sparse prefix test and frozen WebGPU and WebGL2 compile checks. |

### Measured cost and next check

[Raw windows](../../../benchmarks/render/coax3d/retained-editor-c.jsonl) ·
[driver](../../../.claude/skills/run-iron/retained-cost.mjs). M5 Mac, Chrome
Metal WebGPU, 1680 × 1000 at 1×, wasm-bench, regular editor. Compare A/B
39fb63b7 against C, both without Bevy or Vello. Restore the matching worker
and WASM together. Launch order A/B, C, C, A/B. Each fresh browser samples
the static demo once, then warms the private Coax document for 4.5 s and
samples three 1.8 s windows of 108–109 viewer draws. Each row sums CPU time
from CDP and retired instructions from the macOS process counters across
the same Chrome processes at both endpoints. Idle units are per second.
Active units are per viewer redraw, not per confirmed display scanout.
The final conservative geometry invalidation guard was added after timing.
Rechecked warm work counts in the editor test.

| Median of six active windows | A/B | C |
|---|---:|---:|
| All Chrome CPU ms | 6.43 | 6.37 |
| Renderer process CPU ms | 4.76 | 3.49 |
| GPU process CPU ms | 1.61 | 2.78 |
| All Chrome retired instructions, millions | 55.06 | 13.51 |

Process medians need not add. Total CPU ranges overlap (5.45–7.05 and
5.32–7.00 ms). The first pair favored C and the second favored A/B.
The instruction savings reproduce. The 50% CPU objective is **unmet**.
GPU process CPU is host work, not device execution time. These counters
cannot tell whether frequency, driver waits or command processing explains
the discrepancy. Idle Chrome CPU was 61–78 vs 45–46 ms/s, two observations
each. Sleeping the engine leaves the browser and shell running.

C median elapsed ms per viewer draw from frame_stats.work, including waits,
are 0.001 layout, 1.405 graph (including 0.390 model collection), 0.011
projection checks, 0.146 spatial (including 0.009 camera setup), 0.309
2D assembly and encoding, 0.088 surface and submission. These are worker
intervals, not additive to process CPU. Collection includes reply decoding
and waiting, not independent JS execution time. The bytes counter covers
forward writes, not 2D placements, textures or browser presentation.

**Follow-up · iron_engine WebGPU.** The [scheduling audit](../../../benchmarks/render/coax3d/retained-rates.md)
reconciles the original discrepancy. Chrome executed fewer cycles at a
lower effective rate. Under similar performance-core conditions, Chrome
CPU fell 56%. Ordinary scheduling still misses the 50% objective.

**High refresh and pan.** [Verified display runs](../../../benchmarks/render/coax3d/retained-pan.md)
on iron_engine WebGPU at 144 Hz supersede the placement replay limitation
above for eligible pages. Coax and all three grids pan without reprojecting,
walking placements or repacking. The 2,048-leaf grid fell from 42.88 to
6.10 M Chrome instructions per draw. Coax time did not improve. Six smoke
assertions, 1×/2× editor and nested clips, linked point stream, site build,
seven mesh tests and reference WebGPU/WebGL2 compile checks passed.

**5K editor.** [24 measured windows](../../../benchmarks/render/coax3d/retained-5k.md)
on iron_engine WebGPU verified 5120 × 2880 textures at ~60 redraws/s on
the scaled LG and ~144 with downscaled output on the ARZOPA. With Coax
panning, Chrome GPU process instructions more than doubled from 1440p to
5K while renderer instructions stayed nearly flat on the LG.

**First demo qualification, 21 December.** [Controls and results](../../../benchmarks/render/coax3d/retained-demo.md)
cover iron_engine WebGPU. The JS construction API and single Store serve
the original documents. The [resource study](../research/resource-management.md)
informs sharing primitive handles within a world, caching automatic bounds
until geometry or poses change, and tracking camera-local uploads. New
material values preserve meshes. Device-sized storage pages replace the
draw cap. A hidden view releases its private attachments on the next render.
Other consumers keep shared meshes alive. The last reader releases the
world and matching unused scratch targets without a timer. WebGPU owns
in-flight references. This favors low idle memory over warm tab retention.
The counters measure live owners, not driver reclamation time.

The [compositing study](../research/compositing.md) informs subtree isolation
and painter order. Overlapping children share an opacity pass, glyph layers
use retained clip and blend commands, and heatmaps share a page texture
across sibling cameras. Same-size raster revisions reuse the allocation.
Reprojection may still recolor and compare all cells. Filter layers may use
full panel bounds. 3D upload ranges are sparse but submission still scans
objects. No automatic switch to single-sample rendering.

**Next unmet check.** Test local crops against independent references, device
loss and waking under memory pressure. Verify physical high-refresh 5K when available. Profile
many stencil transitions, isolated effects, offscreen embeds, zoom and edit memory. Separately
force a fresh render at each mutation and compare pixels across clips, scale
changes, divergent views and resource retirement before widening reuse.
The automatic 3D camera still scans bounds, forward submission scans the
draw list, and structural updates remain broad. No native or WebGL2 claim.

### Further source study

Do focused reviews when a failing fixture identifies a decision. For pan,
follow Aardvark's command compilation and binding lifetimes through a view
change. For transparent groups and masks, trace ThorVG's intermediate
allocation and Rive's overlap and coverage rules with a pixel oracle.
For 3D, check Filament visibility and material preparation before widening
the forward path. The earlier 140-file inventory is a starting point.
Reading thousands more lines without a specific failure would not explain
the Chrome process measurements. The [qualification gates](qualification.md)
remain open for production quality.

## Engine maturation

21 December 2026, first implementation pass. Active editor iron_engine WebGPU,
M5 Chrome with Metal, normal `?demo` and `?demo&showcase=0` entry points.
The old engine is a frozen reference. See the [additional source review](../research/adaptive-updates.md).

1. **Reactive scene.** Preserve recordings by node and equal commands across
   sibling insertion. Recompute occurrence placement and order. Stage all edits
   before publication. Non-drawing leaf inputs can rely on their downstream
   changes. Pure transforms of plain empty parents can refresh their immediate
   leaves. Visibility, changed mask membership, nested or clipped dependencies
   that cannot be reconstructed locally still trigger traversal.
2. **Interaction.** Pick a retained occurrence and map into its composition.
   Resolve the context chain before selecting or moving a shape. Numeric
   tracks, sliders and rings drive Store handles. Step, cycle and toggle act on
   release. The timeline DOM and canvas use the same plan. Axis navigation
   changes session fields. Retiming and trimming use reversible bindings.
   The historical timeline script aimed at y=137 while the live row was at
   y=93. Its subsequent undo deleted the demo. Derive test positions from
   the current rows. Never count a printed diagnostic as a passing assertion.
3. **2D.** Following the [compositing study](../research/compositing.md),
   isolate a mask and the following sibling group and use source-in. Preserve
   enclosing layer boundaries when refreshing a leaf. Bound blur and shadow
   passes by integer extents including shader taps and offsets. At 1× and 2×,
   check outside, interior and opposite edge, move the mask without full
   projection and require byte-identical undo. The Pulses crest now fades
   without painting the mask black.
4. **3D.** A world retains one sorted change set. Each forward camera owns its
   last revision token. A current camera skips object and mesh comparison.
   An immediate successor writes adjacent changed slots together within a page.
   On missed revisions or world replacement reconcile the latest frame. No
   missed-frame queue. An orbit on the live assembly processed zero upload
   rows. Coax processed four per warm draw. The native Metal forward harness
   verified a four-byte camera change, three rows in two writes across a page
   boundary, a second camera missing two edits, equal center pixels and release.

**Evidence.** Run `bun run test:engine` at DPR=1 and DPR=2 with BASE and
COAX_FIXTURE. The [interaction test](../../../.claude/skills/run-iron/retained-interactions.mjs)
checks 633 → 505 nm, unchanged placement, linked pixels, undo, Escape, idle
sleep, 2.60 s scrub, clip and key drags and column buttons. Three native
controls tests passed, including a meter needle driving its bound pivot.
Run `cargo test --target aarch64-apple-darwin -p iron_engine --test controls`
and `cargo test --target aarch64-apple-darwin -p iron-render-bench --bin iron-render-bench forward_pages_rebind_patch_and_retire -- --ignored`.
The renderer passed 27 gallery tabs in both themes at light 1× and dark 2×,
32 vq-1 comparisons (worst RGB MAE 0.695/255), emoji, stream and six smoke
assertions. The gallery and vq checks preceded the final control-only extension.
Brotli q11 WASM was 2,639,949 bytes.

**Next unmet checks.** Pulses at 3600 × 2240, 126 redraws in 2.10 s,
averaged 0.03 full projections per redraw (previously one), 15.47 leaf patches,
0.75 ms projection, 2.15 ms composition and 601,071 packed bytes. Composition
and bytes barely changed. Separate dynamic band tessellation from copying
unchanged neighbors and count actual GPU transfers before choosing a new
batch layout. Test a pinned frame against a cold traversal and measure at
physical high refresh. Verify exact shape picking, hover, resize, actions,
timeline keyboard behavior, toggle and cycle in the browser. Check hidden
resource pressure and device loss. 3D still visits draws during submission.
No production parity or overall CPU reduction claim.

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
