# Scaling and correctness gates

Extend [existing qualification](../renderer-qualification.md) and
[the live harness](../../../benchmarks/render/coax3d/standalone/README.md).
These are proposed checks. Current results cover a subset.

* Pair equal viewport, camera, output color, DPR, AA, data, panel subscriptions,
  animation and feature settings. Record build identity and backend. Alternate
  order or isolate fresh launches for irreversible changes. Report cold,
  warm, CPU per presented frame, idle CPU per second, worker p50/p95,
  retired instructions where available, draw/pass counts, GPU timing
  where supported, upload bytes, peak and resident memory. Separate input
  latency, JIT and waits. Verify the expected number of accepted answers,
  changed objects and presents. A dropped update never counts as speed.
* Demand sweep with zero, one, 160, 10k and 100k objects and 1M plot samples.
  Hold visible count fixed while total grows. Then vary visible count with
  constant dirty count. Finally change one, 1%, and all rows at constant
  visibility. Repeat with two views, one sleeping. Inspect work against
  changed and visible counts separately. Compare dense throughput against
  a simple contiguous rebuild. Report break-even points for indexing.
* Empty steady state needs zero new passes, writes, jobs or target allocations
  after the required clear. Static present-only exposure reuses prepared
  content. One moving object must avoid unrelated mesh or plot scans.
  An unused 3D feature should leave counts unchanged on a 2D-only page.
  Hidden work remains live when read by a visible dependent. Hold a high-DPI
  resize and memory pressure run long enough to verify release and recovery.
* Compare every changed scene to a fresh rebuild and independent references
  at 1×, 2×, 5K, fractional pan, extreme coordinates, tiny contours,
  linear and sRGB blends, masks, SVG emoji, nested cameras, transparent
  crossing, device loss and reordered async results. Use exact IDs, topology,
  event logs and scientific sample values. For pixels isolate edges, interior,
  area and flicker. Keep the known three-pose one-step tolerance only for
  the direct-forward control. Document deliberate oracle differences.
* Run real WebGL2, WebGPU and native Metal. A native reduced-limit device
  catches some errors but cannot validate GL translation or presentation.
  Check 60 and 120 Hz when available. The 120 Hz budget is 8.33 ms elapsed.
  Retain the 0.5 ms simple synchronous work target as a separate diagnostic.
  Require ≥50% paired median total CPU reduction for animated Coax in the
  matched editor, report dispersion and tail regressions. The prior 36.8%
  fullscreen reduction used different coverage and does not pass this gate.

Before removing redundant transform writes, let the camera's awake tail
expire and verify a pure material edit, geometry edit, light change or
removal wakes exactly the affected cameras. In src/bevy_app/scene3d.rs
the content scan checks transform and highlight changes. Materialization
currently reinserts pose on recolor. Prove the wake with explicit causes
before optimizing the scan. Count scans of sleeping cameras, texture
commands and converted targets, including lazy pipeline creation in
src/vector/retained.rs. Include a matched-exposure stock PBR image diff
before any 3D coverage claim. The forward self-comparison cannot replace it.

## Component recomputation and interactive latency · 21 December 2026

Proposed checks for iron_engine WebGPU. Keep the current Chromium automatic
frame hold enabled where supported. Changes to that default require both
latency and whole-app energy evidence below.

### Refraction as the first component test

Use [Refraction](../../../core/demo/gallery/refraction.xml) with its fixed
domains. Preserve the public plot interface and examine the existing
[plot children](../../../core/iron_document/src/std/plot_line.component.js) before
adding components. Authoring and computation boundaries need not coincide.
The [reactive plot](../../specs/plot.md#reactive-plot-components) separates
overlay motion from the geometry batch. Test the work behind each binding.

* Move the angle. Update rays, readouts and the marker including its label.
  Inside the plot require zero series scans, tick generation, grid rebuilds
  and unchanged series uploads after warmup. Hide and restore the marker
  across total internal reflection without projecting the entire page.
* Change an index. Verify changed curve samples, critical line and marker
  against a cold evaluation. Preserve unrelated axes for fixed limits.
  Separately test autoscale where a mark can legitimately change the domain.
* Change dimensions or scales and verify dependent geometry updates. Test
  two placements at different sizes and a sleeping consumer that wakes
  directly at the latest state. Include the existing two-meter test from
  [instance cache](../../specs/instance-cache.md) and the [3D jacket
  checks](../../bitter-lesson/mission.md#first-3d-check--fine-grained-reactivity-on-the-coax-cutaway).

### Recorder independent of frame hold

Correlate input sequence, worker tick, model request and answer, graph
change, view redraw and submission. Keep a bounded history and freeze it on
bursts. Distinguish measured times from inferred deadlines. A MessageChannel
release is neither GPU completion nor display presentation. A sleeping view
is not a dropped frame. For a selected frame expose the triggering read,
executed computation, output change, projection fallback reason, recordings,
packed bytes and actual writes separately. Check overhead with recording
off, recording alone and the visible overlay. Include browsers without SAB.

### Decision rule for Chromium

Keep location of rendering, input coalescing and isolation fixed. Compare
automatic scheduling, the same worker policy with the wait disabled, current
frameHold=off, worker rAF and fixed late. Disabling the controller changes
playback timing too. Use repeated interleaved runs on verified 60, 120 and
144 Hz displays, including high DPR, cheap pans, expensive slider edits,
bursts of uploads, busy DOM and playback. Include runs long enough to see
repeated bursts. Use an independent visual input marker and presentation
trace or high-speed capture. Compare absolute input-to-visible latency,
tails, consecutive misses and relative DOM/canvas timing. A synchronized
pair of late frames is still late.

Only retire or disable the default if a replacement matches or beats the
best latency across representative loads and the incremental cost of
holding exceeds 30% of whole-app power. Estimate that share as
(P_hold − P_matched_without_wait) / P_hold using baseline-subtracted
whole-app power at equal useful output, including worker, page, GPU and
browser overhead. Report uncertainty, equivalent-duration energy and thermal
conditions. CPU time, spin duration and worker-only ratios are insufficient.
If attribution or latency remains uncertain, retain the default.

### iron_engine frame inspector

In developer mode enable **Show FPS** on a composition and click its chart.
The readout counts that panel's redraws. The six-second inspector covers
the whole web engine. Click a column or **Slowest** to freeze, then step
between ticks. **Resume** clears the window. **Export** saves the displayed
window, including node names when recorded. Inspect exports before sharing.
**Trace reads** restarts with additional graph instrumentation. **Catch bursts**
restarts and freezes on two long ticks or two long page intervals within
100 ms. Long means over one median page interval for ticks and 1.5 intervals
for rAF, with at least 12 page intervals available. This heuristic can fire
on unrelated page work. The highlighted tick is the nearest in time.

**Auto-save >5 ms** keeps recording across panel closure and tab changes
in the same editor. It disables Catch bursts so a single incident cannot
stop capture. Pause, picking a tick or Slowest stops the recorder. Resume
starts a new window. Reload disarms capture but keeps saved data.
**Export saved** downloads one JSON file. **Clear saved** deletes this
origin's stored windows. No automatic upload. Inspect node names and
control labels before sharing.

A window is one drain containing a tick strictly over 5 ms plus up to
300 ms of preceding context. IndexedDB stores the latest 64 JSON windows
per browser origin. Adjacent windows can overlap. Use session and tick to
deduplicate. The slow array identifies triggering ticks and peak identifies
the largest. Interaction labels describe engine gestures and control
targets. Nearby browser events include panel and control labels, action and
CSS coordinates. These events are context, not proof of causality. Light
mode includes changed leaves for ticks already over budget at sampling.
Enable Trace reads before capture for graph evaluation details. Page rAF
and scheduler waits accompany a trigger but do not trigger storage alone.
An abrupt exit can lose the current drain.

The Chrome regression uses a real Refraction slider and a synthetic
26 ms worker delay. It verifies hidden capture, target name and property,
reload, combined export, clearing and eviction after 66 writes. Next
measure the recording cost during continuous overload and correlate
short engine ticks with compositor stalls.

* Capture is opt-in. Rust keeps 256 ticks and reports overruns. The inspector
  drains every 250 ms and retains up to 2,048 entries per stream. Pause
  freezes the last drain. It discards any subsequent pending batch. Closing
  stops capture unless auto-save is enabled. A stale reader cannot stop another panel's recording.
* Tick time spans JS entry through sampling near the end of the Rust tick.
  It includes stalls, worker motion handling and diagnostic work. Main-thread
  mouse dispatch and other work outside the tick are excluded. Graph rows
  include work since the last drain of the Store at a tick boundary, which
  can include edits before this tick. A newer read is evidence of a changed
  input, never proof of the only cause. Up to 48 rows prioritize queries.
  Only the first 24 changed leaves and 32 renderer events are shown.
* Model collection includes waiting and parsing within graph time. It
  doesn't measure JS execution. Match request and reply by node and sequence
  across ticks. Submit includes surface acquisition, canvas composition,
  queue submission and the present request. 2D packed bytes are distinct
  from the tracked raster, 3D and point writes. Those counters cover a
  subset of GPU transfers. No GPU completion or scanout is observed.
* Window and worker clocks use timeOrigin plus local timestamps. Motion
  sequence counts worker receipts. Page intervals use rAF timestamps.
  Scheduler estimates are optional. The live scheduler inset can include
  waits for release after computation. The Chromium policy is unchanged.

**Evidence.** Chrome WebGPU, Refraction, iron_engine. In a 2× trace the
angle edit changed the marks. Series and reference-line repeat evaluations
both ran and returned equal. The JavaScript query ran. Page projection
fell back at the incident arrow group (#A7, non-leaf or hidden occurrence).
One such tick recorded 59 changed leaves, 12 recordings, 59 placements and
424,856 packed bytes. That documents two separate sources of work. It
doesn't establish the cause of periodic long frames on a physical display.

**Next check.** Follow the [plot study](../research/plot-dataflow.md) for
the multi-series and automatic domain checks. Independently test retained updates of group
transforms against cold output including visibility, clipping and picking.
Track model execution, series visits and input bytes directly before
claiming savings. The [tracing study](../research/computation-tracing.md)
describes the remaining gaps in causal attribution.

**Recorder cost check.** Run `OVERHEAD=1 bun .claude/skills/run-iron/retained-trace.mjs`
with BASE set to the editor. Chrome headless, Metal, 1800×1120 at 2×,
automatic worker hold, iron_engine wasm-bench. Three interleaved passes per
condition, each with 73 adapter ticks and 72 full projections. Excluded
the initial pointer pass which closed the settings menu and had no edits.
Median of the three run medians measured by the independent adapter timer
was 2.88 ms closed, 2.95 ms recording, 2.94 ms with the light inspector
visible and 3.06 ms recording detailed reads without the UI. These short
runs cannot resolve small differences reliably or measure main-thread
observer cost, energy or input-to-display latency.

The ordinary script passed in Chrome at 2× automatic, 1× hold disabled,
1× main and 1× without isolation. Idle engine tick counts stayed flat.
A separate 26 ms artificial worker delay triggered a freeze with 16.67 ms
maximum page interval. No claim about Safari, Firefox or the source of
unsimulated bursts. Editor tests passed at both densities, plus the stream,
interaction and six smoke assertions. Native document tests passed with
692 successes and nine ignored after repairing stale gallery fixture paths.

[Fourier playback](../../../benchmarks/render/frame/fourier.md) exercised the recorder directly. [Retained follow-up](../../../benchmarks/render/frame/fourier.md#retained-follow-up-21-december-2026) requires zero requests and full projections during warm cursor motion. The editor test moves nested rectangular and elliptical clips, hides and restores a leaf and checks pixels against forced reprojection. [Repeat insertion during motion](../../../benchmarks/render/frame/fourier.md#incremental-collections) checks zero projections, actual row additions, removals and reuse. Next measure presentation independently.

### View contexts and chrome in iron_engine

The [Chrome context fixture](../../../.claude/skills/run-iron/retained-contexts.mjs)
sets a page notation, enters a group with a different palette, checks a
selected-state drag override, rejects a malformed rule and undoes the
change. At 1× and 2× it checks custom accent pixels, resize and rotation
cursors, resizing, red guide pixels during a sibling move, their removal,
and hover appearing and clearing. Native tests cover cancellation, undo,
a rotated resize, grid and modifier bypass. The frozen renderer supplies
the default colors, grip sizes, cursor assets and guide conventions.
The [tool fixture](../../../.claude/skills/run-iron/retained-tools.mjs)
reproduced a missed double-click 3.5 CSS px from a 2 px pen curve.
Round solid strokes now have a five CSS pixel minimum picking radius at
default tolerance. Dashes still use their painted outline. Plot image
comparisons park the pointer consistently to separate hover from document pixels.

The current scope is one 2D selection. Move snapping uses visible stable
siblings in the same composition. Verify resize and pen guides, nested
embeds, multi-selection and additional shape handles separately. Test each new
context mechanism on a JS-authored example as well as the built-in page.

### Picking and creation parity in iron_engine

21 December 2026. The frozen host still contains Iron interaction semantics.
Use those sources and their gesture fixtures as references. Keep durable
edits in iron_document and transient input and overlays in the active host.

1. **Picking.** [Candidate traversal](../../../engine-bevy/src/bevy_app/picking.rs#L636)
   uses spatial bounds, ancestor clips, paint order and local transforms.
   [Local tests](../../../engine-bevy/src/document_bridge/materialize.rs#L178)
   use fill winding and distance to the path with a fixed five-unit tolerance.
   iron_engine now uses its recorded paths, actual stroke widths and fills.
   [Chrome checks](../../../.claude/skills/run-iron/retained-plot.mjs) passed
   at 1× and 2× for curves, negative space, fills, trims and dashes over a
   rectangle, four plot pan origins, undo and a JS-authored inert overlay.
   [Drawing and selection](../../../.claude/skills/run-iron/retained-tools.mjs)
   passed at 1× and 2× in Chrome. Hover and press share a context target.
   Tests cover nested selection, modifier selection, Escape, movement under
   a stationary pointer, undo and JS-authored through, drag and edit rules.
   Sparse patches use the union of old and new bounds to invalidate hover.
   Full searches still scan reverse paint order. Next test same-version
   replacement and state-dependent policies, including interaction bindings.
2. **Rectangle and ellipse.** Follow [shape_tool.rs](../../../engine-bevy/src/bevy_app/shape_tool.rs).
   Route toolbar and keymap commands into one active tool. Resolve the
   destination and transform at press, including artboards and component
   mains. Preview the box without document edits. Check reverse drag,
   Shift aspect lock, Alt center, both together, grid and bypass, a 100×100
   click, Escape, release, selection, return to select and single undo.
3. **Pen.** Follow [pen.rs](../../../engine-bevy/src/bevy_app/pen.rs)
   and the [gesture fixtures](../../../.claude/skills/run-iron/gestures.txt#L73).
   Build on the same destination, coordinate conversion and overlay.
   Click places a corner, drag mirrors handles, first anchor closes,
   Enter or Escape finishes open. Verify one undo per point and no saved
   rubber band. Then test shape-preserving cubic splits including the
   closing edge, removal, snapping and handle editing. Retain editable
   path, contour and point identity. Test resulting document data as well
   as pixels and selection.

The same iron_engine Chrome runs verified shape previews, reverse drags,
centered circles, cancellation, click sizing, ellipse conversion and undo,
pen closure, insertion, removal, direct anchor and mirrored handle editing.
Eight native controls tests passed, including artboard placement, grid
bypass, exact cubic subdivision and closed seam removal. Component-main
destination search still approximates painted descendants with bounds.
Next cover clipped mains, conversion with binding cuts, unequal handles
and tool changes across panels. The frozen host was only a reference.


### Independent interaction layers in iron_engine

21 December 2026 · Chrome WebGPU on macOS, normal demo worker, 1× and 2×.
[Overlay fixture](../../../.claude/skills/run-iron/retained-overlays.mjs)
uses the same square, linked shadow and embedded assembly as the smoke test.
On 4a6d3c03 at 1×, moving onto and off the square visited 34 placements,
composed twice and rendered the embedded camera twice. The new path presents
twice with zero document placements, batch bytes, projections, compositions,
world rebuilds or camera draws. The hover crop changes and returns to the
original pixels. The overlay paints 7,056 physical pixels at 1× and 27,556 at
2×, with no paint on clear. These count rectangular target area, excluding
MSAA and final presentation. This establishes skipped work. It does not
measure input-to-display latency or guarantee lower frame time.

The [reactive execution study](../research/reactive-execution.md) distinguishes
membership, contents, resource handles and execution. The implementation uses
one settled Store delta and applies that distinction at three boundaries.

- Selection relations and the session nodes created on first selection are
  metadata. Keep resolved changes from selection bindings. A selection with
  no drawing consumers updates the overlay alone.
- Resolve highlight geometry through occurrence indices and group ranges.
  Keep the panel image and page batches across hover, selection, previews
  and guides. Paint a clipped premultiplied layer, reuse its texture and
  binding at equal extent and release it on clear or panel removal. Trim
  scratch attachments against live extents. A page edit currently refreshes
  active chrome conservatively.
- The 3D world reads composition membership and resolved mesh and pose leaves.
  A 2D position edit and duplication of the animated square both redraw the
  document while retaining the embedded camera image. Reuse requires the
  same world revision token, page, camera uniforms and target extent. Equal
  dimensions alone cannot establish validity. A world rebuilt in the same
  slot receives a fresh token. The live Coax and cube controls separately
  exercise changing views, reorder, empty and refill. The native
  `forward_pages_rebind_patch_and_retire` GPU test checked revision identity
  for two cameras before divergence, after catch-up and after replacement.

The [context fixture](../../../.claude/skills/run-iron/retained-contexts.mjs)
checks the four inset circle centers, cursor, 30-unit all-corner and Alt
single-corner results, Alt-drag retargeting, Escape and single undo.
The [clipboard fixture](../../../.claude/skills/run-iron/retained-clipboard.mjs)
uses real Ctrl and Cmd events and checks fragment identity, geometry,
one native paste event, fresh IDs and one undo per paste. Run it in a test
browser with clipboard permissions. Ctrl+V on macOS can request clipboard
access. The tab's last copy is available if reading is denied.

Next measure hit testing and overlay target allocation during rapid movement
over large scenes. Picking still searches painted items back to front. A
large group or widely separated guides can still cover most of a panel.
Check delayed consumers, device loss and simultaneous independent edits
before claiming general cache or gesture parity.

## Image placement and crop in iron_engine

Chrome at 1× and 2×, 21 December 2026. The retained-images test dispatches
file drops with a DataTransfer, then drives actual pointer and keyboard input.
A red/blue PNG uploaded 96,000 bytes (200 × 120 × 4). Cropping 60 px from
the left retained the original split in world coordinates. Cancel restored
the frame after pan and zoom. One undo restored the original and redo
restored the crop. Alt duplication and crop together added zero raster upload
bytes. This counter excludes geometry and compositing. JPEG and HEIC also
passed pixel checks. A simple SVG dropped as an editable rectangle and undo
removed its green pixels. The API import reported one node and no cuts.

The saved JSON carried a typed hash. The Document download opened in a
clean browser context with all three uploads and the expected hash. See
[scope format](../../specs/scopes.md) for the binary layout. The image_asset
worker RPC still transiently encodes bytes as base64. The worker holds verified
compressed PNGs for the document lifetime. Live pages share a texture by hash
and the bin holds a weak GPU reference. Missing asset arrival invalidates
waiting pages. No memory-pressure policy has been qualified.

Drop takes the first supported file. Source images are limited to 16 MiB,
8192 px per side and 16 MP. HEIC dimension validation follows decoding.
The stored PNG may be downsampled to fit 4096 px, 8 MP and 4 MiB. Crop keeps
that stored source intact. Double-click or Enter on a selected image in its
own editable view uses the crop context. Nested occurrences remain unverified.

The shell sends typed UiRequest messages. Drops and clipboard insertion use
Paste. The command registry now owns mod+v and clipboard reads use command
metadata. Native paste events still provide trusted browser access. The shell
still lists tool keys and held camera keys and handles lifecycle cancellation.
Move those lists to shared command metadata before claiming arbitrary key
remapping. Next test nested images, low-memory wake and [large SVG replay](../research/svg-residency.md).

## Large SVG import in iron_engine

21 December 2026, Chrome WebGPU headless, 1×, single runs. The 11 MB Prussia coat of
arms ended the session. kurbo 0.13.1 and 0.13.2 return NaN points when stroking some
short straight cubics whose handles meet an endpoint, and lyon panics on NaN. Nine of
7,987 outlines in that file were affected, none in two 50k-node maps. The renderer now
flattens such a path before stroking, and refuses non-finite input before lyon. Drawing
and dash picking share the helper. The file imports and draws.

CPU cost per drawn frame on the Paris map (50,628 nodes), before and after the kept
drawing was reused for view changes and split into segments for edits:

| | Before | After | Page items visited after |
| --- | --- | --- | --- |
| Pan | 35 ms | 8.7 ms zoomed out, 4.0 ms at 100% | 0 |
| Zoom | 78–134 ms | 7.4 ms, then one exact redraw | 0 until it settles |
| Drag one shape | 29.4 ms | 4.5 ms | 256 |

- **View changes.** `Scene::place` draws the kept ops through the move since they were
  built. A flat page still replays its bundle. A page with isolated layers recomputes
  their extents from the kept draws. Pages over 2,000 items zoom by scaling kept
  geometry between 0.5× and 2×, and redraw exactly 120 ms after the last zoom step.
  Smaller pages redraw exactly every zoom frame. Point plots always do.
- **Edits.** `Scene::cut` splits a page every 256 items wherever all layers and clips are
  closed, and `Scene::replace` swaps one segment. A layer around the whole page leaves
  one segment, so its edits still revisit everything. So do pages with 3D embeds and
  edits made before a zoom settles.
- **Watched IDs.** Importing 5,000 paths sent 6,022 lists (119 MB). `QuerySubscriptions`
  now sends one per batch, 2 in all. The inspector reads a selection with one
  `inspect_nodes` call and lists 8 colors at a time. It used to fail above 1,024
  nodes and build 61,063 elements for 5,000 colors. The inspector now appears 1.0 s
  after importing 5,000 paths and 3.7 s after 20,000.

**One node's change costs that node's part of the page (2026-12-22).** A recorded
session with a 14,407-node SVG beside the Fourier plots had 18 frames of 170 to
190 ms. Each time the plot resized, its pan and zoom handlers (`set` nodes, which
never draw) changed, and a change the patcher did not recognise projected all 29,570
shapes again. Now a change to something that cannot draw is skipped, and a clip,
layer, blur or hidden node projects only its own occurrence (`Page::respan`), widened
to the outermost layer around it. The scene's segments move with their items, so
added and removed rows redraw a few hundred shapes too. The same page while the plot
resizes: 175 ms to 5.5 ms a frame; when ticks come and go, 11 ms at most.

Made, deleted, reordered and reparented nodes follow the same path (`Page::rearrange`):
each changed parent keeps the children still in order (the run with
the most shapes), drops those that
left and projects the others at their place. Repeat rows are one case of it, which
replaced their own splicing (`Collection`, `Changes::collection_orders`). Beside the same
SVG, a create, reorder, delete or undo takes 6 to 21 ms instead of about 170, mostly
numbering the page's items again. Still a full projection: anything beside a mask at the
top of the page, edits to a component's own template or an embedded composition shown on
the page, and a changed image source. `retained-parts.mjs` checks the pixels.

`retained-large.mjs` compares the kept drawing with a full redraw, pixel for pixel, after
a pan, zoom, drag and undo at 1× and 2×. Timings cover the engine's CPU work, not GPU time.
Import is unchanged at ~7 s, mostly first tessellation. Next move that off the first frame.
The next section covers frame delivery and the raster tile decision.

### Frame delivery and implementation order

21 December 2026. Before is headless with `requestAnimationFrame`-paced synthetic wheel events.
After is a visible 2800×1450 window at 2× with real browser input, where a tiny document
delivers 58–59 frames/s. Single runs, private files. GPU is submit to `onSubmittedWorkDone`,
p50, so it includes queueing.

| | Before | After |
| --- | --- | --- |
| Paris fitted pan | 11 frames/s, 376 ms GPU, 1,921 passes (1×) | 56, 8.8 ms, 2 passes |
| Paris zoom at 100%, 2800×1450 | 52, 89 ms | 57, 13.9 ms |
| Tumskaya fitted pan (before: 3000×1560) | 38, 100 ms, 87 Mpx of new textures a frame | 57, 8.7 ms |
| Tumskaya zoom at 100% (before: 3000×1560) | 30, 208 ms | 60, 8.4 ms |
| Prussia fitted pan | 60, 9.7 ms, 50 passes (1600×1000) | 56, 13.3 ms |

Path count was never the limit. Four causes, all of them render targets:

1. **Lone opacity.** 2,437 Paris paths each had an isolated layer. `fold_opacity` moves an
   opacity layer around one fill or stroke into its color. Paths over 1,000 elements and
   point series keep the layer. Against the layered drawing, under 0.08% of channels
   differ by more than 2/255.
2. **Finished layers.** `Kept` holds the pixels of outermost layers clear of the panel's edges,
   up to 64 MB. Whole-pixel pans reuse them exactly and rough zooms stretch them.
   Layers crossing an edge, or sampling an embedded 3D view, redraw.
3. **The selection outline** got a new image size every view frame. `steady` gives it a few
   sizes, or the panel's own when it covers a quarter of it.
4. **The page's multisampled target** alone passed the scratch limit on a large panel, so any
   overlay evicted it. `surplus` never drops the largest target.

An apparent Paris limit of 45–50 frames/s came from synthetic wheel events sent inside
the page's frame callback, which the [frame hold](../worker-frame-hold.md) does not expect.
Use browser input to measure delivery. Removing unused shader varyings changed nothing.

Order:

1. ✅ Fold opacity and keep finished layers. A shared pass for small layers was not needed.
2. ✅ Trace the remaining Paris gap.
3. 🟡 Finished layers are kept. An edit inside a layer that wraps the page still revisits it all.
4. ✅ **No raster tiles.** All three files deliver 56–60 frames/s at this size. Reopen if a real
   file misses 60 on GPU time. Then take exact scale at rest, stretch in motion, fallback
   squares and a byte budget from [render cache](../../specs/render-cache.md).
5. ✅ **Import.** First picture: Paris ~7 s to 1.5 s, Prussia 1.3 s, Köppen-Geiger from past
   the 15 s request limit to 4.1 s. 4.7 s of the Paris import was the allocator calling
   `memory.grow` for 64 KB at a time, so `heap::reserve` makes room before a large import.
   `round4` no longer formats text. A page that gains over 1,000 items draws them in 40 ms
   slices (`Panel::loading`), so the app answers while Paris fills in by ~3 s, Prussia by
   2.6 s and Köppen by 21 s. Köppen's longest stall is 1.3 s, most likely one path, which
   cannot be split yet. Its 117,315 clip references are reported as not imported.
   A global allocator that took spare room inside an allocation failed dlmalloc's size check
   while seeding the demo, cause unknown. Reserve between operations, as now.
6. ✅ **Text editing on the canvas** ([text](../../specs/text.md) §7), then the
   [functions the port had dropped](test-cleanup.md#ported--22-december-2026). ✅ **3D
   spatial queries**: `engine/solids.rs` holds the triangles a page draws and a tree over
   each geometry, `engine/sight.rs` answers. On 320,000 triangles the tree takes 57 ms once
   and a pick then takes 0.1 ms (Chrome, single run). ✅ **Image planes** are
   solids too: a card sized to its crop, unlit, sharing its pixels on the GPU with 2D pages
   and with every other plane of the same image. Draws that blend now go from the farthest
   to the nearest in each camera, glass included; they went in document order. One that
   crosses another is still sorted as a whole. Pixels are filtered without mipmaps, so a
   detailed image seen from far away shimmers, as in the frozen engine. ✅ **Editing in 3D**
   is back ([how](#editing-in-3d)).
7. ✅ **Edge quality** ([measurements](#edge-quality)): what has stopped moving is drawn once
   more with 36 samples a pixel, and 3D is smoothed at all times. Next **rooms**.
8. ✅ **Rooms** with accounts ([how](../../specs/scopes.md#108-rooms-in-iron_engine-and-accounts-2026-12-22)). Restore diagnostics when a step needs one.

### One answer per group

22 December 2026. Three costs grew with everything inside a group. Each group now keeps its
own answer, and a change refreshes only that node and the groups above it.
Prussia, 29,414 shapes, 1445×1003 at 2×, headless, single runs.

| | Before | After |
| --- | --- | --- |
| Pan with everything selected, CPU per frame | 7.2–8.9 ms | 0.5–1.6 ms |
| Animating the whole drawing | 2.7 frames/s, 365 ms, 121 MB uploaded a frame | 60, ~3 ms |
| Animating an empty group in it | 7 frames/s, whole page projected | 60 |

* **Boxes** (`engine/boxes.rs`): a selection or snap box per node, in its own space and its
  parent's. A drag or animation drops only its own path to the root.
* **Motions** (`engine/motion.rs`): shapes of a moving group of 64 or more keep the position
  they were projected at. One matrix per group (`Op::Frame` in `core/render/mesh.rs`) carries
  them on the GPU. Nested groups, layers and clips inside a group follow. The list is redrawn
  once past twice its scale, and once more when a growing group settles.
* A group clipped or blurred from outside, or holding a 3D view, still places every shape.
  So does the first frame of a motion on a page wrapped in one layer (item 3).

`retained-motion.mjs` compares each state with a full redraw at 1× and 2×.

Port each old script with the feature it covers. Four still have no verdict.

## Editing in 3D

22 December 2026, `iron_engine`, Chrome, at 1x and 2x (`retained-3d.mjs`), with the arithmetic
in `engine/tests/stage.rs`.

- **One camera.** `stage::Stage` is a 3D page as a view shows it, in a panel or in a frame on a
  2D page. Drawing, pointing and the handles all use it, so they cannot disagree. The 3D pages
  are brought up to the document before anything asks where things are, and the framing holds
  still during a gesture.
- **Handles** (`gizmo.rs`): arrows and squares move, rings turn (Shift by 15°), blocks scale
  along the node's own axes. A press on a solid carries it across the view, or over the ground
  with Ctrl. `transform-gizmo` was not usable: it brings in `vello_cpu`, which
  `engine/check-deps.sh` forbids.
- **Turning.** A drag beside everything turns a panel's view for the session. In a frame that
  was gone into it writes `orbit.yaw` and `orbit.pitch`, and the wheel writes `orbit.zoom`, each
  one step in history. A frame that looks through a camera node does not turn.
- **2D pages on planes** (`space.rs`). Each is an ordinary view that is drawn into a texture
  before the 3D page, with its own handles over it, at the density its largest showing needs
  (steps of √2, 0.25 to 4 px per document px, 4096 px a side). The pointer reaches it through a
  homography, so every 2D tool works there unchanged. Turning a view uploads nothing; a plane
  that needs a finer picture costs its own redraw and one object row.
- **Going in.** A double click enters a frame or a plane, and Ctrl or Command reaches straight
  through. Esc leaves the innermost and selects it.

Not brought back: crop handles on an image plane in 3D (the inspector crops it), and mipmaps, so
a plane seen from far away shimmers. The text caret's input-method popup is placed as if a plane
were flat.

## Edge quality

22 December 2026, `iron_engine`. The reference is `vello_cpu` 0.1, which computes the exact
area of a pixel that a shape covers, fed finely flattened outlines because Vello bends curves
by up to a quarter pixel itself. `engine/tests/edges.rs` draws the same shapes on Metal and
compares every pixel an edge crosses. Differences are of 255.

| | 4 samples, root mean square / worst | 36 samples |
|---|---:|---:|
| Lines 0.25 to 1.5 px wide | 28.3 / 145 | 5.5 / 25 |
| Circles, turned boxes, stars | 23.3 / 81 | 5.8 / 26 |
| Inter at 9 to 20 px | 24.2 / 127 | 6.8 / 61 |

- **In motion, 4 samples** for what is large ([changed boxes](#changed-boxes) keep the rest fine). 3D views had no
  smoothing at all and now have the same 4.
- **At rest, 36.** 120 ms after the last change a panel is drawn at three times its size, in
  nine tiles of its own size, and each 3 x 3 block averaged (`core/render/gather.rs`). It needs
  one more target rather than nine times the memory, no new geometry, and it works for
  everything alike: text, clips, layers, images and 3D. Agents' pictures are always drawn so.
- **Pixel-aligned edges stay exactly as they were.** Moving the samples about instead would
  have blurred them, and shapes that meet show no seam, which computed coverage would add.
- **One tile a frame.** On the 14,407-node coat of arms at 2x the whole of it took the GPU up
  to 82 ms at once. Spread out, one frame takes about 25 ms for the layers and the rest about
  5 ms. A 50,326-node map stays under 13 ms a frame. The picture is swapped in when complete,
  and what changed meanwhile is drawn over it.
- Curves are flattened to 0.06 px instead of 0.12, which was the larger error at 36 samples.

Computed coverage for thin strokes (Rive's fade) was not needed at rest. A stroke under a pixel
that is animated over a large area can still shimmer. Handles and selection outlines are still drawn with
4 samples. Drawing in tiles moves the viewport outside the target, which WebGPU allows. It was
checked in Chrome only.

`frame_stats` says `settled` once nothing more will be drawn. Tests that compare pictures wait
for it (`settled.mjs`).

## Changed boxes

22 December 2026, `iron_engine`. One small animation used to redraw the whole view, so nothing
in it was ever drawn finely. A page now keeps up to eight boxes of what changed, in its own
units (`engine/damage.rs`), and each view draws only those over the picture it has.

- **Boxes** hold a shape's old and new place, with its strokes and blurs. They are drawn with
  as many samples, up to 36, as cost no more pixels than drawing the view once. Past half the
  view everything is drawn, with 4.
- **What stands still gets its fine edges** though something else moves. The finer picture is
  drawn a tile a frame as before, and boxes that changed since are drawn over it at the end.
- **A pan** moves the picture by whole pixels and draws the two strips it uncovers. A zoom, a
  resize and a page with a 3D view on it that pans still draw everything.
- **An embedded 3D view** that changed is a box of its page.

GPU time from submission to done, 1600x1000 at 2x, headless Chrome, single runs, median / worst:

| | Pan | A 40 px box turning | A shape over most of the page moving |
|---|---:|---:|---:|
| Coat of arms, 14,407 nodes | 7.4 / 15 ms | 2.7 / 4 ms | 10.3 / 19 ms |
| Railway map, 50,326 nodes | 5.5 / 7 ms | 4.1 / 8 ms | 5.6 / 9 ms |
| Koppen map | 5.7 / 10 ms | 10.6 / 94 ms | 170 / 235 ms |

Before, every frame drew the whole view; the last column is the nearest to that measured here,
not a run of the old build. The 94 ms was not traced. A tile of the finer picture is likely.

`retained-boxes.mjs` compares boxes and strips with a full redraw at 1x and 2x. A pixel may be
off by one of its 36 samples, because drawing from another corner rounds differently; one pixel
in some cases was. `engine/tests/edges.rs` compares a box byte for byte.

A frame that draws nothing at all reads 2 ms on the coat of arms and 10 ms on the Koppen map
here, so the small figures above are mostly the wait for a frame and not the box.

### Shapes out of the area drawn

22 December 2026, `iron_engine`. A page's shapes are kept in runs of about 256. Each run now
knows where it draws, a box for each moving group in it, and is passed over when that is out of
the box, strip or view being drawn. `frame_stats` counts them as `passed`.

Processor time to compose one edit of a 40 px box, less a frame that draws nothing, 2x:

| | Before | After |
|---|---:|---:|
| Coat of arms | 0.29 ms | 0.04 ms |
| Koppen map, 117,000 nodes | 1.7 ms | 0.2 ms |

A page without layers is replayed whole from a recording, which cannot skip. When the view shows
under half of it, it is now drawn run by run instead. `engine/tests/edges.rs` compares both with
drawing everything, byte for byte, with layers, clips, blurs and a moved group.

- A run that passes over a wide area, such as long coastlines, is still drawn for any box in it.
- Zooming the coat of arms in 12 steps still took 160 ms of processor time a frame on average.
  That is step 2 of the plan.
- Native `wgpu` 30 does not pass a clip's depth to a recording, so clips on a page without layers
  are wrong there. Chrome draws them right. It must be solved before a native host uses this.

What comes next is in [caching for massive documents](caching.md).
