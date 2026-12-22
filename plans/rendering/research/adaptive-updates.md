# Ordered edits and 3D submission in iron_engine

Source review at Iron `3a0654e3`. Proposed checks, no timing claims.
Extends [reactive execution](reactive-execution.md) and [batching](batching-and-visibility.md).
The following additional files are outside the original coverage tally.
Paths start at each permanent clone in `~/Documents/PROGRAM_LOCAL/iron-renderer-references`.

## Keep occurrence order separate from resource ownership

* FSharp.Data.Adaptive `27f195ef03db`, under `src/FSharp.Data.Adaptive/Datastructures/`.
  In `IndexList.fs`, `InsertAt` finds neighbors by rank and allocates an
  `Index.between` them for an interior insertion. Existing keys survive.
  In `IndexListDelta.fs`, `IndexListDelta.Add` stores one operation per key.
  Adding a `Remove` operation records deletion. Calling the delta's own
  `Remove` erases the pending operation, which has different semantics.
* aardvark.rendering `6b3a2eba8a8b`,
  `src/Aardvark.Rendering/RenderTasks/AListRenderTask.fs`.
  `AListRenderTask.processDeltas` applies indexed Set/Remove to ordered content.
  `set` and `remove` count references to shared tasks and dispose on last removal.
  `PerformUpdate` and `Perform` still visit the reader's entire state.
  For a move, hold old references until the whole edit is resolved so removing
  the last occurrence first cannot retire a resource still needed later.

## Pulses exposes two different costs

In `engine/panels.rs`, `Page::update` stages every affected occurrence before
applying edits. One missing occurrence or failed `engine/projection.rs`
`Item::refresh` sends the page through `Page::project`. There, matching by
old vector offset plus ID and commands loses reuse after a front insertion.
Even a successful patch leaves the intersecting page dirty. `Panels::render`
requests a rebuild and `Painter::paint` resets the scene and walks every placement.

1. First count fallback reasons, new recordings, `leaf_patches`, `projections`
   and `placements` separately. During reprojection try the old offset first,
   then search the old `occurrences[id]` for equal commands. Share only immutable
   `Recorded` data. Recompute order, inherited transforms, bounds and bindings.
   Raster keys currently depend on position. A node can appear through two embeds.
2. For fixed membership, return changed indices to each panel rebuilding the
   same page. Patch only ranges with stable layout and bindings. If command
   counts, clip scopes or effect boundaries change, rebuild the enclosing
   balanced range or fall back to full replay. Preserve painter order.
3. Freeze identical trace samples in `core/demo/gallery/pulses.xml`.
   `core/iron_document/src/std/signal_fiber.xml` drives twelve repeated bands
   under one blur and a blurred fade mask over the signal. Compare the crest,
   mask edges and meter against full projection at 1× and 2×. Advance one tick,
   insert a sibling first, undo, then hide one of two embeds. Require unchanged
   title and caption recordings to survive the insertion. Check both placements
   before removal. A moving trace makes unsynchronized screenshots ambiguous.

## Carry changed object slots to each camera

Filament `3cd45c525741`, under `filament/src/`.

* `details/InstanceBuffer.cpp`, `FInstanceBuffer::setLocalTransforms` checks
  the supplied subrange and increments the revision only on a difference.
  One difference copies that range. `prepare` still computes model and normal
  matrices for every requested instance, including changes inherited from a root.
* `ds/DescriptorSet.cpp`, `DescriptorSet::setBuffer` compares handle, offset
  and size. `commitSlow` replaces the set and repopulates every valid binding.
  Keep bindings through in-place writes. Rebind after buffer replacement.

In `engine/panels.rs`, `World::update` already knows each changed slot after
comparing the draw. It discards the indices. `Painter::spatial` calls
`engine/render3d/forward.rs` `Forward::record_shared` per camera, where
`upload` compares every object on every page even for zero object writes.

**First experiment.** Keep this update's changed slots and a world revision.
A camera current on the same world can skip object comparison. A camera at
the immediate predecessor can compare just those slots and coalesce adjacent
writes within each buffer page. On a missed revision, world replacement,
reorder, alpha partition change or buffer recreation, resync from the full
frame. Keep camera uniforms, geometry checks and draw submission independent.
A camera index alone cannot identify the world after an embed reorder.

Extend `forward_pages_rebind_patch_and_retire` with two cameras, one skipping
two edits. Check identical input, orbit alone, adjacent edits across a page
boundary, glass transitions and a singular parent recovering. Compare pixels
with a fresh renderer. Count object comparisons, bytes, binds and draws.
Orbit alone should compare zero object rows while still submitting the view.
