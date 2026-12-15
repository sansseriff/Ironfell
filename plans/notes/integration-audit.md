# Integration review, 13 December 2026

> **Historical audit, superseded by recovery results · 2026-12-15.** The [Iron product plan](../bitter-lesson/mission.md) supersedes this queue. Keep the evidence below for reference. Earlier status labels and instructions are historical.

Scope of review — December 1 onward, plus older code that supplies the same operations. This is a decision record. Items marked open still require work.

## December 10–12 findings

| Finding | Decision and evidence |
|---|---|
| 2.1 Presence | Removed the HTML drawing layer and second peer map. Typed iron_sync messages, selection chrome and engine navigation own peer display and follow. The shell retains the participant controls. Tested at 1× and 2×, including Escape and departure. |
| 2.2 Images | Schema 27 stores typed asset references. Publication, copy and archive export walk authored references including inactive formula choices. Render demand follows evaluated views. A logged scope replays before export. Portable copies verify PNGs and exclude unrelated bytes. |
| 2.3 Crop | Expanded crop rectangles share validation and a conflict identity. Chrome verified pointer cancellation, commit, undo, redo and reset. An invalid computed rectangle still needs a visible editor diagnostic. |
| 2.4 Scope lifecycle | Publishing opens the shared scope under a version guard. The normal scope lock, log, workspace and chat cache apply. Tested reload with an unsent edit and opening the URL in a second browser without a cache. Account discovery remains open. The current access model cannot safely list a person's documents. |
| 2.5 Sync | See [scopes §10.7](../specs/scopes.md#107-shared-presence-protocol-and-recovery-2026-12-13). Engine decisions drive changed outbox writes. Browser client ID and local version fence socket callbacks and suppress redundant wakes. Transport retry, heartbeat and OPFS stay with the browser. A cache log includes remote transactions and rebases, so sending it directly would replay other people's edits. |
| 2.6 SDK | Removed the outline formatter, scene-link parsing and reconstructed visibility camera. Editor and SDK share document views, model ownership, projection, mesh picking and near clipping. Geometric evidence cannot determine transparency. Rendered previews still need Bevy, fonts and JS models. A scratch store alone cannot supply them. One isolated worker per batch shares request tracking and compiled wasm. Settlement retains a bounded fallback for work with no completion event. |
| 2.7 Contracts | Scope metadata, validation, byte copying and hashes are shared. Room open takes a named request. Generated mesh limits and a named shape feed early JS errors. Rust validates independently because saved data bypasses JS. Geometry absence uses the document's existing null representation, not numeric zero. Keep absent numeric look overrides until look resolution so a real zero survives. The prompt uses the editor's capture declarations. Rust JSON replies are still tested across the boundary, not universally generated. |
| 2.8 Process | Keep harness evidence separate from product behavior. Stage changes by ownership, identify the old path being removed, check the governing spec and report test scope. The explicit line allowance for this cleanup does not change the normal repository rule. |

## Wider register

| Area | Disposition |
|---|---|
| Timeline rows and transport | Open. Move row changes to timeline invalidations before deleting sampling. Playback and pointer motion can change time and scroll with no document commit. A commit subscription alone would freeze those displays. |
| State editor playback | Keep frame scheduling for interpolation. Open work is to drive the editor and transport from one engine playhead when they share a clock. A transition preview has its own start and cancellation. |
| Idle UI | View strip and narratives use shared subscriptions. Attachment editing follows selection, version and session. Composition settings sample producer liveness only while open. Machine controls still need instance-state invalidation before removing their refresh. |
| Completion timers | Scope installation and preview fonts use events. GPU picture tickets still require completion or cancellation. Replace polling when the bridge delivers a terminal event for both. Keep latency instrumentation separate from product readiness. |
| SDK builders | CSS, layout and component authoring are JS conveniences. Keep their output as ordinary transaction intents. Open work is to replace metadata scans with a single consistent transaction read where profiling shows repeated reads. |
| Provenance | Scene ownership and model bindings come from the document. Remaining expression heuristics for repeats and diagnostic text must stay advisory until inspect exposes the corresponding structured relation. |
| SVG and bounds | Builder estimates are only useful before materialization. Use engine spatial reads for evaluated geometry. Open work is an exact precommit path bound for curves and arcs, with a test against rendered bounds. |
| Collaboration summaries | Keep transaction identity and ordering in the engine. A merge summary needs local pending edits as well as committed changes. Replacing it with a committed-only feed would omit conflicts. Prefer structured node IDs to extracting them from messages. |
| Discovery | Code and markup prompts serve different callers. Share the actual declarations for discovery. Further replacement of text scanning should use TypeScript syntax when declarations exceed the current subset. |
| Camera authoring | Keep lookAt as a pure script operation for hypothetical cameras, verified by independent matrix tests. All evaluated projection and visibility use the engine. |
| Protocol | Generated named commands feed the SDK, previews, scopes and rooms. Reply types cover the migrated families. SDK discovery uses the TypeScript parser at build time. Remaining work includes JSON payload schemas and explicit dependency IDs for query invalidation. |
| Helpers | Shared wasm compilation, storage and asset validation are in use. Preserve snapshot bytes across transport to retain wide integers. Chat image sizing and document PNG ingestion have different output requirements. Only share decoding when both preserve those requirements. |
| Shortcuts | Keep focused input handling local. Move duplicate global bindings to the command registry with tests for text entry, canvas focus and timeline focus. |
| Inspector and tools | Deleted the older-engine section fallback. Keep presentation labels in UI. Move tool availability and repeated state colors to existing command and theme definitions when editing those controls. Probe naming remains an API cleanup. |
| Chat and preferences | Chat attachments are private local history. Publishing them with document assets would leak unrelated data. Open work is a local-only blob store with history deletion semantics. Keep device preferences separate from per-scope workspace state. |
| Formula floor | No new algorithmic floor functions. Remove unused algorithm helpers only after checking bundled formulas, examples and public formula tests. Follow the formula VM inventory. |
| Selection dispatch | The branch named legacy currently handles 3D, plane traversal and sliders. Its camera and through-plane information are required. Unify only once the common drag path preserves that information and passes gesture tests. |
| Bench size | Keep reproducible controls and one fresh-agent trace distinct. Pixel motion and semantic linkage are separate evidence. Do not infer visual diagnosis from successful edits. Keep generated runs outside source control. |

Retain text measurement at the font boundary, the ProseMirror edit buffer until flush, frame holds for input delivery and explicitly gated development diagnostics. Each handles state that a durable transaction cannot represent at the same point in time.
