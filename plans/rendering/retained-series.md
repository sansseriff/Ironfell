# Retained 2D visuals · first integration decision

18 December 2026 · Trial D · [Evidence](../../benchmarks/render/demand/README.md)

## Decision

Keep Bevy for the device, render scheduling and 3D. Keep Vello for general
vector work. Give the existing display list a typed reference to an ordered
XY series. Make `std:plot_line` the first consumer. Stop adding synthetic
renderer comparisons before this vertical slice. Its acceptance test is
a real editable plot with two views, a cursor and an animated 3D neighbor.

Retain three distinct things. The document owns identity and authored
inputs. A named output owns the latest samples and their revision.
A device cache owns disposable buffers and derived precision levels.
No second document graph or application-side GPU handles are needed.

## Original path and remaining consumers

[plot_line.xml](../../src/iron_document/src/std/plot_line.xml) used to pass the
parent frame and column names into [plot_layer.js](../../src/iron_document/src/std/plot_layer.js).
The kernel projects every point, rounds coordinates and joins SVG commands.
A pan can therefore replace the entire line. The built-in series loop in
[plot.js](../../src/iron_document/src/std/plot.js) separately thins points and
writes path strings. Neither gives the backend durable sample identity.
[Code-model scenes](../../src-ui/model/scene.ts) already accept numeric
`path.xy`, but the normalizer copies and rounds it. A retained series must
preserve its identity and exact source values through this boundary.

## Component-facing contract

Preserve the current ports, contexts and slots. A plot author still selects
a data source, column and paint. The kernel owns domain mapping, gap rules
and axis calculations. The first supported case is a solid open line with
sorted X, finite runs, linear axes and an axis-aligned view. Existing Vello
drawing covers unsupported paint, interpolation and projection. Choose by
semantics and backend capability. No sample-count switch.

A proposed code-model call for an equivalent non-plot component is

```js
ui.series({
  key: "voltage",
  data: output("scope", "voltage"),
  transform: dataToLocal,
  stroke: "@series-1",
  strokeWidth: 1.5
})
```

This sketch is a design target. Neither helper ships in the editor yet.
The scene key identifies the occurrence for selection and ordering.
The resolved producer instance, named output, column selection and
generation identify the shared data. A view or index in the draw list
cannot serve as its identity. Keep large samples out of formula evaluation
and scene serialization. A producer that can supply only a full result
publishes a replacement. Never require range information it does not own.

## Engine contract

The [executable prototype](../../benchmarks/render/demand/series.rs) exercises
the update and view operations on one store per series. The proposed
production integration adds keys, resource lifetime and style.

| Operation | Responsibility |
|---|---|
| Publish snapshot | Store a complete sample revision once per resolved output. Preserve stable source indices and explicit gaps. |
| Publish range | Require the current base revision, a newer revision and an in-bounds span. Replace lengths or reorder via snapshot. Recover missed updates from the latest snapshot. |
| Record series | Add a typed command to [DrawCmd](../../src/vector/display_list.rs) carrying a resource reference, local bounds, transform and stroke. Keep the existing clip, opacity, painter order and group semantics. |
| Resolve view | Combine the occurrence transform with panel camera and physical pixel scale. Pass the visible range and error requirement to the backend. Two views may select different ranges of the same buffers. |
| Prepare | Upload changed XY spans once per device and revision. Invalidate blocks touching either side of a changed edge. Coalesce duplicate repairs. Use a current finer level while optional work is pending. |
| Present | Update coverage and wake composition for changed data or placement, even if the camera is asleep. A pure cursor overlay can reuse coverage. |
| Inspect | Invert the occurrence and view transforms. Search the original samples, return the output key, revision and sample index, and respect gaps and clips. |
| Release | Drop view-local coverage when a panel closes. Reclaim unreferenced resources, reject late patches for an old generation and rebuild from snapshots after device loss. |

Use the existing [chunk and instance recordings](../../src/document_bridge/chunks.rs).
A recorded reference may remain stable while the data revision changes.
Connect the resource change to every dependent view's invalidation and
raster-cache validity. Otherwise a cached parent can hide an updated child.
A data write should not require walking unrelated chunks. Keep the
series draw at its recorded position, splitting vector runs where needed.
The shared three-channel experiment cannot establish arbitrary painter order.

## First production slice and exit

1. Wire one real `std:plot_line` from its named columns to a retained series.
   Separate data changes from camera or frame changes before projection.
   Preserve the public plot interface. Verify a pan creates no SVG string,
   republishes no samples and performs no geometry upload on a warm view.
2. Draw the same series in an overview and detail panel. Share the source
   and GPU upload, retain view-local placement and clipping. Change one
   point via an `iron_document` transaction, then undo and redo. Verify
   both panels and original-sample picking on the first presented frame.
3. Exercise a gap, a spike, a shared endpoint, interleaved text, selection,
   an overlapping translucent layer, an idle camera and a closed panel.
   Verify fallback for dashed and smoothed lines. Verify no recurring work
   after refinement settles. Record browser CPU, GPU and transferred bytes
   alongside the current plot on this same document.
4. Start with one correct precision level. Permit a coarse overview
   when the view can reuse it. Defer intermediate zoom levels during
   navigation. An idle view needs an explicit bounded continuation if
   refinement is scheduled. Do not keep the engine continuously awake.

Reuse the resource and placement lifecycle for a second primitive only
when a second real consumer needs it. A scatter plot could share mark
instances. A heatmap could retain a texture. Neither should inherit
ordered-X picking, chord simplification or series block storage.

## First production integration · 18 December 2026

[Series](../../src/iron_document/src/retained.rs) is the resolved primitive.
A component can bind an open path to this record using its own column and
frame signals. For example,

```xml
<path d="{= record(series: record(xs: $xs, ys: $ys, x0: 0, x1: 10, y0: -1, y1: 1, w: 640, h: 180))}"
  fill.opacity="0" stroke.color="@series-1" stroke.width="2"/>
```

The two series are immutable snapshots. The graph reuses their source
bounds and ordering when the view changes. A gap breaks the stroke.
Ordered-X picking searches the original sample interval. Unordered X
uses a linear scan. Selection, trim, export and unsupported stroke styles
can request an ordinary outline lazily. The existing `std:plot_line` ports
select this path for solid, unsmoothed linear series. Other projections,
dashes and smoothing still use the JavaScript kernel. Its retained-case
input is constant and carries no samples. The parent plot still owns axes,
labels and automatic series. Existing documents keep embedded definitions.

[GPU execution](../../src/vector/series.rs) uses the two shared column
allocations as a revision key. Each finite edge is an instance of a quad.
A view retains a cropped premultiplied texture at its exact painter position.
Maximum coverage prevents dark joins inside a stroke. Stroke layers remain
separate for alpha and ordering. The coverage budget is 64 MiB per target.
Extra strokes fall back to ordinary Vello paths. A changed snapshot still
requires a CPU pass to compare edges. A matching allocation uploads the
changed interval, copying unchanged regions on-device for shared buffers.
Length or gap changes can require a complete upload. This is full precision
level selection only, with f64 columns rebased before f32 GPU conversion.

The [browser check](../../.claude/skills/run-iron/retained-line.mjs) runs
with `bun .claude/skills/run-iron/retained-line.mjs` against the wasm-bench
build at `BASE` (default port 5379). Use `GFX=webgl2` for pixel checks,
`DENSE=1` for 16,384 samples and optional `COAX_FIXTURE` for the mixed
document. `EMBEDDED=1` keeps the fixture's original line definition as a
control. Otherwise the script clears the line import tag in memory, so
new placements get the current definition. It never saves over the fixture.

### Evidence and next check

- Native document suite passed 689 tests with nine ignored. This includes
  internal plot pan with unchanged column allocations, picking, a gap,
  isolated samples and dashed, smooth and logarithmic fallbacks.
- Chrome on M5, wasm-bench, WebGPU and WebGL2. The run-iron smoke passed
  six assertions on each. Two different plot sizes in one panel rendered
  the same five-point source. One point edit, undo and redo restored the
  expected colored pixel counts and centroids. WebGPU instrumentation saw
  one 64-byte edge upload at creation and 32 bytes per change. The GPU
  copies unaffected edges when another occurrence needs the prior buffer.
- [Mixed pan windows](../../benchmarks/render/retained-pan.csv) used the
  private coax document, two different plot sizes, 16,384 shared samples
  and a 1680 × 1000 browser viewport at DPR 1. Two fresh-browser pairs,
  retained first then embedded first, each panning out and back by
  120 × 60 px over 60 input steps. CSV times are worker milliseconds,
  all medians except frame p95. Counts cover 60–61 frames per window.
  Phases overlap schedules. These are elapsed worker measurements, not
  aggregate Chrome CPU, GPU timestamps or display refresh.
- The first implementation excluded entire chunks containing a series
  from the atlas. This raised median encode from 0.14 to 0.52 ms.
  Tile bakes now bind their own stroke textures. Final encode was
  0.14–0.16 ms. One 262,128-byte edge upload served both plots. The first
  movement can build coverage for newly visible tiles. Both warm return
  runs had zero series uploads, uniform writes and coverage passes.
- Median warm frames were 3.47 and 3.44 ms embedded, 3.72 and 3.42 ms
  retained. Picking fell from 0.22 to 0.10 ms. No consistent whole-frame
  gain. Pink pixel counts stayed constant within each pan but differed
  between the two renderers. Stroke AA still needs an image quality review.

**Next check.** Isolate camera-only motion at the panel compositor. On an
unchanged content revision, measure translating cached tiles and requesting
only exposed regions, with editor feedback kept separate. Compare the
same pan against today's full view preparation. Keep invalidation for
animated embeds, changed content, clipping, fractional motion and zoom.
The 50% CPU target remains open. Also outstanding are independent panels
and panel closure, first-presented-frame checks, named producer revisions,
cursor and selection overlays, device recovery and GPU timing. Two plot
occurrences in one panel do not verify that entire lifecycle.
