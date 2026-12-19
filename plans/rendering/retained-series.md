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

## Where the current implementation loses information

[plot_line.xml](../../src/iron_document/src/std/plot_line.xml) passes the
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
