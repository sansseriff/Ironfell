# Guide refresh

The previous guide described the October 28 engine. This refresh covers the
checkout through `6a2f005`, from the reactive rewrite through scoped host reads
and EN-14 node inspection. It also records EN-18 changes observed in the
working tree. The engine handoff tracks planned work, including EN-20.

| Status | Pages | Coverage |
| --- | --- | --- |
| Finished | Start here, Orientation | Reading paths, engine map, extension points and the boundary between shipped mechanisms and plans |
| Finished | Foundations 1–4 | Stable addresses and schema 16, journaled writes, recorded dependencies, settling, reconciliation and host authoring |
| Finished | Parts 2, 5 and 9 | Shared lexical templates, overrides, figures, embeds, typed ports and scoped networks |
| Finished | Parts 3, 4, 7 and 13 | Inverse handles, split previews, constraint demand, recorded solve poses and gesture ownership |
| Finished | Parts 6, 8, 10 and 11 | View textures, retained chunks, spatial changes, session and host frame order |
| Finished | Part 12 | Open embed paths, owner clocks, evaluation rest and wake, current reads, rendering and producer freeze |
| Finished | Part 14 | Context rules, layout destinations, view focus, schematic pin anchors and atomic wire junctions |
| Finished | Part 15, new | Keyed structure, presence, local state, actions, machines, steppers and asynchronous queries |
| Finished | Part 16, new | Markup authoring, model reads and edits, table edits and cell identity, narrative and scoped persistence |
| Finished | Part 17, new | Worked extension paths for data, contexts, native cells, host producers and views |
| Finished | Field guide | Refreshed entry points and added index entries for the rewritten engine |

Validation covers the full guide build, a repeat build, local links and fragments,
checked-in code excerpts and searchable symbol locations. The refresh was checked
as documentation using the source and the guide tools.

## Repository-wide source audit

The initial refresh traced selected engine paths. The [Rust source audit](rust-audit.md)
records the completed file-by-file pass across all tracked Rust sources.

The follow-up has covered the store driver, lexical expansion, geometry and
measurement, component placement and ports, and the differential harness. It
added worked examples for repeat feedback, pointer action writes, held
connectors and network warm starts. The clock chapter now explains owner-wide
pulls and when a transaction wakes moved structure inside its net delta.

## Checkpoint at `2428cf4`

The guide now covers clips following evaluation demand on On demand pages,
held samples during clip edits, nested current reads, scoped agent skeletons,
and scratch plans evaluating newly derived items. The component and identity
chapters explain the shared template diff and path registry. The extension
chapter links the hidden-document scaling and per-instance memory probes.
Source snippets and the field guide have been re-anchored to the new checkout.

The production files in `src/iron_document/src/` have all been read. The
integration-test pass has started with tables, schematics, reply parsing,
client and session isolation, scopes and identity, embeds, and path storage.

The layout, solver, spatial and native host crates have also been read in full.
This pass added examples of table measurement, unreachable constraint drivers,
unframed embed recovery, browser renderer recovery, and native frame time.

## Checkpoint at `6a234e4`

The guide now incorporates EN-9 and EN-10's scoped model notes, named panel
resolution, hidden timeline planning, per-template spatial rebuilds and the
headless bridge scaling fixture. The vector renderer has been read in full.
Its chapter now follows the distinct lifetimes of a recorded drawing, an
encoded device-space scene and a view texture. Source links have been
relocated for the latest checkout.

All 23 pages have completed a rewrite pass. The Rust audit has reached 206
of 283 files and 88,011 of 122,830 tracked lines, with 77 files and 34,819
lines pending. Remaining areas include Select and manipulation, the demo and
stress fixtures, the document integration tests, and the SVG, text, patch,
inspector and measurement crates. The file ledger is the resume point.

## SVG, text and timeline follow-up

At this checkpoint the file-by-file pass covered 237 of 283 tracked Rust files,
or 96,919 of 122,830 tracked lines.

Part 16 now follows SVG export through a current read and import through a
validated paste fragment. Part 17 traces how font arrival can reflow an existing
layout. Part 12 adds a producer freeze and undo example. The audit separately
records both EN-14 inspection files in the working tree and the changes that
feed their view query. The guide version still identifies the landed engine.

## Select and patch model follow-up

Select has been read end to end. Part 7 now explains how the pressed panel
determines the set of movers, which selection geometry invalidates the overlay
and how a pivot edit compensates a control's children. Part 16 distinguishes the
canvas clipboard command from the host's current-read SVG export. The
orientation points to the standalone patch experiment and the integration
postmortem.

At this checkpoint the audit covered 246 of 283 tracked Rust files and 105,372
of 122,830 tracked lines.

## Checkpoint at `6a2f005`

The demo bridge has been read in full. The clock chapter points to the actual
hidden Lorenz and gate-reuse fixtures. The tools and ports chapters incorporate
the gesture ownership, pivot, follower-to-mate and attachment tests.

EN-14 landed during the audit. Part 16 explains the Connections inspector and
agent request. Part 8 covers the hidden timeline catch-up fix. Part 12 documents
EN-20's per-composition clocks as planned work beside the current shared
playhead. The working tree also contains the first EN-18 changes to action
lookup, the schema, root-name invalidation and scoped-read fallbacks. The guide
identifies those changes as work in progress. Excerpts and field-guide links
resolve against the working tree.

The audit ledger covers 252 of 285 tracked Rust files and 109,367 of 123,432
tracked lines. The 33 pending entries contain 14,065 lines across document
integration tests, the markup example, Bevy inspector and latency tools.

## Integration fixture pass

All 23 guide pages have completed the rewrite, including the three new parts.
The audit has reached 282 of 285 tracked Rust files and 120,951 of 123,432
tracked lines. The three remaining files cover copying separate objects,
document spine invariants and template behavior. Part 12 now walks through the
hidden plot's state-machine regression, including the difference between its
last evaluated pose and the local clock's pause boundary.

## Completed source audit at `6a2f005`

All 285 tracked Rust files and 123,432 lines are recorded in the audit ledger,
including integration tests, examples, tooling and archived Rust files. This
pass also checked the ten Rust diffs present in the working tree. Part 2 now
walks through nested override precedence and item-local references.

The full guide build and structural check passed for 23 pages, 1,267 local
links and 290 field-guide entries. The work was limited to the guide directory.
Rust builds and tests were outside this documentation pass.
