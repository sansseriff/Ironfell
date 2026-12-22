# Routing a settled change

Extend ChangeInbox and the existing consumers. Capture early and late
changes, old and new bounds, relation and slot changes, marks and removals.
Never let one view steal another's drain. While a consumer sleeps retain a
coalesced pending cause or rebuild from current state on resubscription.
Use a bounded per-consumer cursor only if the measured rebuild cost warrants it.

| Event | Work to schedule | Work that should stay cold |
|---|---|---|
| Rebind to equal value | Repair dependency edges, inspectability and ownership | GPU writes if semantic output is equal |
| New pixels in same embed texture | Wake affected compositors, propagate damage | Recut surrounding vectors, rebuild bind group |
| Replacement texture or device | Validate epoch and rebuild affected bindings, restore contents | Recompute authored data when CPU sources survive |
| Local translation | Update placement, old/new spatial bounds and affected views | Tessellate unchanged shapes unless clip or accuracy depends on placement |
| Pan | View parameter, exposed spans and composition | Graph evaluation of view-independent content |
| Zoom or DPR change | Recheck detail, strokes, sampling, target dimensions | Regenerate every source path unconditionally |
| Reorder, reparent, hide, delete | Remove old membership and add new, repair ordering, damage both locations | Recreate shared assets still valid elsewhere |
| Series value change | Affected points, adjacent segments and summary ancestors | Rebuild unrelated series or axes with unchanged domain |
| Camera orbit | View data, culling, transparent order and relevant passes | Rewrite static world transforms or 2D surroundings |

For unknown or unsupported dependencies invalidate the smallest proven
safe enclosing group. Log why. Recover missing inputs on readiness events.
Never clear a deferred wake just because the graph is clean. Handle a
visible-to-empty transition by clearing old pixels once. Hidden-to-visible
restores current content before replay. Expose and presentation may require
a cached composite even if nothing is dirty.

Use the [reactive trace](../research/reactive-execution.md) to pick the
narrowing point. The standalone Live::invalidate name filter and a root
transform shortcut are evidence for the experiment only. Production must
handle templates, repeated occurrences, nested clips and view-dependent
layout through caller-recorded dependencies.
