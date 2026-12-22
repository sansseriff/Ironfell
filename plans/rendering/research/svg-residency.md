# Large editable SVGs in iron_engine · 21 December 2026

Restore editable import now. Qualify large artwork separately **before** adding a
tile cache. The cost of Vello encoding was one reason for the original cache.
Replaying resident draws has a different cost. A raster copy can save fill and
draw work but cannot fix a linear pointer query or a full document projection.

The web editor uses iron_svg on drop, paste and importSvg. It keeps packed path
anchors and can share repeated definitions. Use share=false as an experimental
control. The library reports cuts for unsupported features through the import
API. A successful simple rectangle test says nothing about fidelity on a
complex illustration.

## What the frozen engine teaches us

* [Chunks](../../../engine-bevy/src/document_bridge/chunks.rs) grouped consecutive
  siblings in painter order and recorded them relative to the parent. A moving
  group could translate many drawings by changing their frame. An isolated
  opacity group, clip or drawing parent could not safely be split like ordinary
  siblings. Embedded views could need distinct textures per occurrence.
* [Projection](../../../engine-bevy/src/document_bridge/render.rs) and
  [retained drawing](../../../engine-bevy/src/vector/retained.rs) separated change
  discovery from reuse of recorded work. Preserve sharing across panels and
  instances. Reuse local geometry independently of brush, placement and selection.
  Keep a stable occurrence key through reorder. A transform is a mutable input,
  except where it changes geometric accuracy or compositing semantics.
* [Raster layers](../../../engine-bevy/src/vector/raster.rs) cached cold ordered
  runs in atlas tiles at a scale and subpixel phase. They prioritized visible
  squares, resampled during motion, restored exact pixels at rest, and filled
  missing areas with another scale or clipped live drawing. During regrouping
  they kept the previous coverage until the replacement was ready. Hot edits
  could leave most of a layer intact. Preserve those correctness properties.
  Retire the Bevy extraction pass, Vello-specific encoding estimates and fixed
  hot timers as requirements. A timer cannot establish that pixels are valid.

## Integration with Iron's graph

1. Extend [existing readers](adaptive-updates.md) of settled document changes.
   Track ordered membership and touched occurrences, including shared definition
   fan-out. Update spatial bounds for rendering and picking together. Keep the
   vector source authoritative for exact hits, even with cached pixels.
2. Distinguish geometry, paint, placement, clip, effect and child content
   revisions. Mark both prior and new coverage including stroke and filter
   expansion. Propagate through masks and dependent blends or redraw the
   whole isolated group if the affected pixels cannot be bounded.
3. Each view acknowledges its own revision. Pan updates placement and queries
   newly exposed regions. Zoom reuses geometry within its error bound. Where
   direct replay is expensive, test a derived raster layer keyed by ordered
   content revision, scale, phase and compositing context. Overlays stay live.
   A changed texture binding invalidates dependent commands. New content in an
   existing binding only invalidates dependent pixels.
4. Sleeping views release demand. Keep shared resources pinned for other
   consumers and in-flight work. Allow an idle cache only within a byte budget,
   with rebuild cost and recent reuse guiding eviction. Wake at the latest
   revision, reconciling current membership if deltas expired. Device loss
   discards GPU handles while preserving source assets. No second signal graph.

## Experiment and stop condition

Compare the frozen engine, direct iron_engine and an optional tile prototype
on the same viewport and source. Include a repeated diagram, dense unique
paths and a nested clip/opacity illustration. Vary total and visible counts
independently. Measure import to first correct pixels, warm pan, fractional
zoom and settle, one path edit, definition edit, whole-group drag, reorder,
undo, two views at different scales, sleep under pressure, wake and device reset.

Check pixels against uncached output and hit targets against exact paths.
Require no stale squares, doubled alpha or gaps. Record p50/p95/p99 CPU and
GPU times separately, retired instructions where available, candidate count,
projected nodes, packed and uploaded bytes, draws, tile misses and peak bytes.
A warm pan over unchanged coverage must rebuild no geometry. A local edit must
leave unrelated recordings intact. Only ship tiles if they improve measured
interaction tails within a memory budget and preserve fidelity. Address picking
or invalidation first if those dominate. See [render cache](../../specs/render-cache.md)
and [instance cache](../../specs/instance-cache.md) for the historical design.
