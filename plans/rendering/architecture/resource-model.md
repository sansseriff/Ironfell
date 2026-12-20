# What a retained handle means

Use [existing Iron caches first](../research/resource-management.md).
A handle has an owner and a lifetime. A content change can leave the
binding valid. A buffer relocation can invalidate the binding without
changing logical content. Avoid any single version used for both.

| Owner | Key and retained data | End of validity |
|---|---|---|
| Document or producer | Document instance + stable node or local key + generation. Typed output revision and changed intervals. | Deletion, reset, replacement or loss of source. |
| CPU geometry | Immutable source identity with lifetime witness, topology, fill/stroke semantics and required error class. | Changed geometry or insufficient accuracy. A coarser view can reuse finer work within budget. |
| Device cache | Device epoch, allocation identity, layout/usage, binding generation, live length. | Device loss, replacement, ownership change or incompatible usage. |
| View | View ID, ordered occurrences, local placements, visibility, scale, clip and target dependencies. | View changes, membership/order, relevant resource revisions or demand loss. |
| Submission | Concrete bound resources and staged bytes referenced by encoded work. | Safe backend retirement. Logical removal can happen earlier. |

Treat the table as review questions. Add machinery only for reproduced failures.
Apply these as invariants on current entries, without five new registries.
Pin shared arrays or verify a weak witness before address reuse. For a
changed shared source, mutate in place only with exclusive ownership and
matching base revision. Otherwise retain the old allocation for other
readers and write a new one. Two encodings before one submission cannot
rely on successive queue writes to the same uniform bytes. Use distinct
ranges or buffers. Native explicit recycling needs completion evidence.

First skip building the next slice and scanning it when no input changed.
Start with the existing `Words::write` and `changed_range` behavior in src/retained_buffer.rs
for small records. It computes one enclosing interval by scanning unchanged
ends. Distant edits can upload everything between. Where producers already
know ranges, carry them to the consumer with a base revision. Merge adjacent
writes by measured call cost. Missing history requires a current snapshot.
Track resident capacity separately from live bytes, high-water marks,
temporary peak and rebuild counts. Release on view closure, trim under
pressure and never evict a dirty destination's last valid source silently.

Reproduce a possible atlas hazard before redesign. Prepare view A, withhold
its sampled image, force B to evict the page, then finish A. Either keep the
lease or detect generation mismatch and reprepare. Compare to fresh output.
Repeat after resource replacement and device loss. The risk is unconfirmed.
