# Integration recovery

> **Completed recovery and verification record · 2026-12-15.** The [Iron product plan](bitter-lesson/mission.md) supersedes this queue. Keep the evidence below for reference. Earlier status labels and instructions are historical.

Started 2026-12-13 after the three-model review of a1e195e1..d8955379.
The bounded recovery pass is complete. The [mission](bitter-lesson/mission.md) owns product work. The [integration register](notes/integration-audit.md)
records the earlier cuts. Review findings are hypotheses until tested.
The verification log below records the scope and limits of the checks.

For each change, identify the owner of the decision, write a failing test at
the boundary, remove the redundant path and record the verification here.
Keep renderer resources, host transport and document semantics separate.
A phase closes only when its exit checks pass. Keep independent fixes small
enough to review and revert separately.

## Reopened checks after review of 21790c5b

Keep the verified changes below. The earlier exits covered individual
workflows. Reopen their intersections in order 1A → 1B → 1C → 2A → 2B →
3A → 3B. Phase 4 resumed after the delayed asset check. Start each increment with a
reproduction, distinguish observed failures from source-review risks, and
record the removed path and the next unmet check in the verification log.
No implementation change is implied by this plan.

### Shared design decisions

- Iron owns authored meaning, identity, transactions and reversible edits.
  Share document values and local coordinates between views. Iron's 2D
  layout, drawing and spatial queries continue using their existing paths.
  Bevy consumes evaluated geometry in 3D only. Neither a GPU handle nor
  the current tab determines what belongs in a saved document.
- Start with the smallest existing operation that has two consumers.
  Reuse reference traversal, point/rectangle math, transform inversion,
  handle resolution and transaction validation. Require a second concrete
  use before extracting a generic framework. A gradient needs endpoints,
  a trim needs an ordered interval, and a curve needs control points.
  They can share drag, cancellation and history without becoming rectangles.
- Change serialized types once per verified format change, bump SCHEMA,
  update all producers, consumers and fixtures together, and remove the old
  representation. No parallel persistence, compatibility readers or migrations.

## 1. Correctness and durability — reopened

### 1A. One decision about permission to edit

**First failing check.** In two real tabs, start a drag in A, take over
in B, then try pointer, inspector, SDK, undo and redo writes in A. Assert
no authored version advance or late storage append. Repeat with an unsaved
committed edit and a deliberately delayed storage write.

- The browser owns the lock. The installed store enforces write permission
  at the transaction boundary and reports the reason. Derive UI capabilities
  from that result. Replace the independent read-only decisions in
  [Scopes](../src-ui/runtime/scopes.ts) and LiveRoom. A disconnected room
  with a working journal may still edit. A lost lock may not.
- Prefer cooperative handoff. Stop new edits, cancel the active gesture,
  flush accepted work and release before the next owner reads. Associate
  asynchronous work with the installed scope and ownership generation.
  Reject stale completions even on reopening the same ID. If takeover is
  forced, show exactly what was last durable. Never promise recovery of
  bytes that were only in a lost process.
- Keep the existing pinned/scrubbed replay checks. Only fresh authoring
  interprets local session state.

### 1B. One recoverable revision for every copy

- Preserve the pre-exchange journal and decision cursor. Use existing room
  replay to recover a consistent revision from an identified base plus
  undecided writes. A partially rewound store cannot be a rescue source.
  Do not replay a journal blindly over a cache that may include those edits.
- Give Duplicate and Export one snapshot operation. Report scope, revision,
  pending coverage and whether the result is accepted, locally committed,
  cache-only or unavailable. Preserve in-memory rescue after a failed
  journal write when the store is still intact. If the base is unavailable,
  refuse a complete-copy claim and retain the journal for retry. Allow
  explicit discard separately from ordinary cache cleanup.
- Interrupt commit, journal, cache append, acknowledgement and remote
  replay in turn. Reopen offline, then retry online. Compare values in
  both copies and the original. Verify each write reaches one decision.
  Include failed reconnect after rewind, cache quarantine, repeated room
  selection and continuous peer presence while local edits await flushing.

### 1C. Undo and transport boundaries

- Apply the same reference walk in both directions to undo and redo.
  Test remote deletion of a local input and a remote formula referring
  to a locally created node. Undo must preserve the peer's valid work and
  leave independent entries usable. Test move versus peer fill before and
  after acknowledgement. Document reconnect's current history reset until
  inverses can be proved valid against the recovered base.
- Distinguish a permanently oversized message from a temporarily full
  native mailbox. Split oversized batches, reject only an impossible
  single payload, and resume temporary refusals in order on capacity.
  Keep one bounded queue and one sequence owner. Test bursts of valid
  images interleaved with pointer, keyboard and room messages. Assert
  ordered delivery, no session loss and bounded memory.

## 2. Scope and asset lifecycles — reopened

### 2A. Authored references and live demand

Use the existing dependency machinery at two different times. A reactive
read tells us what affects the current result. Saving must also retain
choices that have never been evaluated.

| Question | Owner | Rule |
| --- | --- | --- |
| What must travel with this revision? | Document | Walk typed references in the live authored snapshot, including inactive choices. |
| What does this view need now? | Evaluation and renderer | Follow resolved inputs and request missing bytes when needed. |
| What can be reused or evicted? | Host and renderer | Cache verified bytes by content hash and textures by renderer lifetime. Eviction never edits the document. |

- Replace arbitrary image hash strings with a typed asset reference backed
  by the existing content hash. Extend slot and expression traversal beside
  `Expr::deps` and `refs_to`. Start with a deterministic walk at snapshot
  time. Add an incremental index only if measured costs justify it, using
  the existing change feed. No second reactive graph or hash regex scan.
- Walk constants, nested data, both formula branches, definitions, overrides,
  ports and poses without evaluating code or materializing every view.
  Code models select among declared asset inputs. Report undeclared outputs
  explicitly. Exclude tombstones and session state. Retain locally undoable
  bytes separately from portable membership. Avoid garbage collection while
  a pending journal, history entry or in-flight copy still needs them.
- Replace the evaluated-only manifest in publication and portable files.
  Keep live demand separate from transfer. Remove eager document-wide
  fetching where per-view demand suffices. Coalesce requests, retry transient
  failures and ignore late results for another scope.
- Test day/night images with the inactive choice never rendered, a hidden
  page, nested overrides and delayed code-model output. Publish, duplicate
  and export, then switch choices in clean destinations. Verify deleted-only
  bytes stay private. Measure requests separately so a large hidden page
  need not fetch or decode its images on open.

### 2B. One portable document contract

- Build on 1B and 2A. Editor, library, temporary documents and remote copies
  use the same revision, manifest and byte verification. Keep storage and
  transport adapters thin. Remove raw temporary-page downloads, unchecked
  library import and reliance on an unlisted source bucket during open-copy.
  Preserve exact document bytes. A missing asset must be named before a
  complete copy is accepted. Keep the source editable and recoverable.
- Publication stages verified dependencies for that exact revision and
  commits them together. Distinguish missing staged assets from an existing
  scope. Restage only missing bytes, and resume only the matching revision.
- Round-trip through every entry point with missing, extra and damaged
  bytes, an unopened log and an interrupted upload. Race a local edit
  against publication. Verify no orphan bucket, partial room or overwritten
  edit. Repeat in a fresh browser with the source cache unavailable.

## 3. Geometry and manipulation — reopened

### 3A. One rectangle edit through every authoring path

- Reuse `kurbo::Rect` in f64 for local geometry, as Iron already does for
  layout and spatial queries. Separate destination bounds in document
  units from a source region in normalized top-left texture coordinates.
  A full source is [0, 0, 1, 1]. Validate finite, ordered, positive bounds
  inside the unit square before conversion. A generic layout rectangle
  need not obey that policy. Keep existing transform and sizing semantics.
- Make the source rectangle one logical write with named edge access.
  Prototype a typed rectangle slot with edge projections against existing
  reversible bindings first. Require one owner and one conflict identity
  through component translation, direct overrides, recording, replay and
  undo. If projecting a slot would duplicate the solver, keep addressable
  leaves and group them at the document edit boundary instead. Ship one
  representation only. Never copy inherited edges into permanent overrides
  merely to complete a transaction or rewrite untouched formulas.
- Validate the final affected rectangles after expansion, including nested
  instances. Reject invalid authored changes atomically. For invalid runtime
  values report the affected object without breaking unrelated queries.
  Drag and Reset use the same capability decision. Reset an override to
  inheritance and preserve bindings. Remove the post-translation edge
  completion workaround once equivalence tests pass.
- Cross two peers' left 0.6 and right 0.3 edits on ordinary, nested,
  overridden and argument-driven images. Require one complete valid result
  or explicit rejection, unchanged template and siblings, and consistent
  undo, redo, save and reload. Test tiny crops and every handle modifier.

### 3B. Share geometry and manipulation, keep renderers independent

- A textured rectangle is a use of geometry, an asset and a source region.
  No image-specific rectangle hierarchy. Share the local mapping
  `uv = source.min + local01 * source.size` with explicit Y orientation.
  Use existing Iron 2D image drawing where applicable. No new 2D feature
  or Bevy dependency is required to close this phase.
- In 3D compare Bevy 0.20's Rectangle mesh and remapped UVs against the
  existing quad. Reuse the builder if winding, corner orientation, CPU
  picking and triangle identity agree. Otherwise retain one tested quad
  conversion. Reuse Image and StandardMaterial handles across crops.
  Never mutate a shared material to store a per-instance region.
- Derive exact bounds, visibility and ray hits from the same evaluated
  geometry. Keep padding explicit for pointer affordances only. Missing
  textures and malformed meshes must have consistent visibility and pick
  behavior without suppressing valid neighbors.
- Compare ordinary resize and crop through Manip. Share local grip math,
  projection, pointer capture, cancellation and history. Leave source-bound
  constraints and the uncropped ghost specific to crop. Test viewport-edge
  drags, perspective, flipped transforms, GPU extraction, delayed textures,
  SDK rays, pointer hits, cancel and concurrent edits at 1× and 2×.
  Prove two instances can crop one texture independently without reupload.

## Reopened phases 4 and 5 · council review of 9439390a

The earlier verification log remains evidence for the cases it exercised.
The following two tracks supersede the earlier exits. Work in order
4A → 4B → 4C → 5A → 5B → 5C, closing individual findings alongside
the foundation that owns them. Keep unrelated fixes independently testable.

### Track A — foundations

#### 4A · Independent document access and execution

Humans and agents target persistent document IDs through explicit handles.
An installed store is one live instance of a document. Give each replacement
a fresh runtime identity even when the scope and authored version match.
Keep clipboard origin stable. Bind operations before their first read and
validate the target at application. Preserve ordinary version checks within
an instance. Keep all writes in iron_document transactions.

Use the existing store and headless execution infrastructure. An agent
can continue on A while the editor displays B. Resolve “this selection”
once, on request. Keep selection, camera and viewport participant-local.
A disposed instance must reject outstanding work. Reopen explicitly and
revalidate before resuming. Centralize write permission and separate
per-run output from document history. Test two independent agents, shared
human/agent edits, a same-ID/version reload and an A-to-B switch with
colliding node IDs. No scheduler, distributed compute, agent coordination
or management UI belongs in this recovery.

#### 4B · Execution and rendering readiness

One operation coordinates models, fonts, textures and rendering for SDK,
agent and preview pictures. Report observed revisions and explicit terminal
outcomes. Reconcile acknowledgements with later notifications. Test ongoing
peer edits, delayed resources and replacement during queued and active work.

#### 4C · Worker lifecycle

Own initialization, cancellation, failure and disposal together. Release
obsolete resources, settle each job once, isolate independent work and
preserve selective invalidation. Verify recovery and idle traffic.

#### 5A · Authoritative protocol

Generate paired request and reply contracts from Rust. Remove caller-selected
reply types, redundant maps and ambiguous operation variants. Prefer
structured payloads. Changing a Rust shape incompatibly must fail consumer
checks, with negative type fixtures and serialization tests.

#### 5B · Scene identity and editing

Separate existence, placement, evaluated geometry, dependencies and writable
sources. Check selection, picking, inspection, explanation, annotation,
deletion and undo on transformed nested views with multiple models, arbitrary
keys and reversible controls. Use existing document and spatial decisions.

#### 5C · SDK consolidation

Measure large-scene work, remove repeated scans and obsolete adapters,
align discovery with real behavior and retain reproducible user workflows.
Compare performance and correctness before and after each deletion.

### Track B — council correctness register

Each row starts open, including hypotheses. Close individually as fixed and
verified, eliminated by consolidation with replacement evidence, or disproved
with a reproducible check. Record the test or measurement and revision.
A phase-level pass alone never closes a row.

| ID | Priority | Regression requirement | State |
|---|---|---|---|
| 4A-1 | P0 | Delay SDK and chat writes across equal-version A/B switches. B remains unchanged. | Verified by document-target and reinstall Chrome smokes, plus code-tools-binding for delayed undo. |
| 4A-2 | P1 | Reinstall the same scope and version. Old waits, previews and image bookkeeping cannot survive. | Verified by reinstall smoke using load and scope_open with a pending HTTP model, SDK run, preview and a hydrated texture. |
| 4A-3 | P1 | Interleave scripts and verify isolated logs, images and document-local annotation history. | Verified in code-tools-binding tests. |
| 4A-4 | P1 | Takeover, room stop, reinstall and duplication agree on effective writability. | Verified in scopes tests and Chrome takeover. |
| 4B-1 | P1 | Commit then capture and preview before the next frame in both browser modes. | Verified by readiness smoke in worker and main modes and protocol-lifecycle before the frame. |
| 4B-2 | P1 | An isolated snapshot finishes at its captured revision during peer edits. | Verified by readiness smoke and preview-shots. Replacement still cancels. |
| 4B-3 | P1 | Chat and SDK pictures agree with delayed models, fonts and textures. | Verified by ready-picture delayed resource tests and identical chat and SDK PNGs in readiness smoke. |
| 4B-4 | P1 | Preserve successful commit feedback across peer edits and label later observations. | Verified by code-tools-binding with commit revision 5 and observation at 7. |
| 4B-5 | P2 | Repeated unchanged idle font events cause no redraw loop. | Verified by ready-picture duplicate idle events and preview-shots with five distinct changes. |
| 4C-1 | P2 | Failed worker handshake exposes no partial worker or blocked collection. | Verified. Refused shared buffer discarded before collection. Fresh request passed. |
| 4C-2 | P2 | A failed batch send preserves unrelated running jobs. | Verified. Failed send preserved the running job and its worker. |
| 4C-3 | P2 | A silent startup expires and a later job recovers. | Verified. Silent startup expired and the next request succeeded. |
| 4C-4 | P2 | Message decoding failures settle model and preview requests exactly once. | Verified. Repeated decoding failures settled once and the preview queue recovered. |
| 4C-5 | P3 | Successful previews release abort listeners on long-lived documents. | Verified. Three successful previews left zero tracked listeners. |
| 5A-1 | P1 | Remove unchecked duplicate replies and catch drift at compile time. | Generated replies replace the SDK, detached engine and scope maps. Protocol negative fixtures and bun run check pass. |
| 5A-2 | P1 | Distinguish spatial variants and transaction plan versus commit replies. | Separate tx_plan and tx_apply with structured requests. Chrome checked no mutation on plan and rejection after replacement. Spatial fixtures distinguish reports and hits. |
| 5A-3 | P3 | Match optional and null fields across serialization and consumers. | Serde dispatch tests and Svelte checks cover nullable bounds, optional fields and pending logs. |
| 5B-1 | P1 | Enumerate visible mixed-model scenes without inventing an owner. | Chrome listed a two-source placement, found its item by ID and hit, and returned a null edit owner. |
| 5B-2 | P1 | Placed bounds agree with translated and scaled hits and annotations. | Rust checked nested transforms. Chrome marked [220,10,260,30] and resolved the placed lens/左 item. |
| 5B-3 | P2 | Preserve Unicode and punctuation keys through explain, deletion and undo. | Chrome scene-views checked lens/左 through get, explain, delete and undo. |
| 5B-4 | P2 | Distinguish computed, instance-owned and time-driven values. | agent_api and explain tests distinguish source, instance, computed and time. |
| 5B-5 | P2 | Show correct source units and conversion for a slider with unit 10. | Chrome read 2 as 20 and used the reported inverse to produce 70. Rust also checked 10 mW. |
| 5B-6 | P2 | Multiple figures never select an arbitrary first edit target. | agent_api and explain tests cover two views of one entity. |
| 5B-7 | P2 | Derived kernels identify editable placed instances. | Placed plot kernel ownership is covered in agent_api and explain tests. |
| 5B-8 | P2 | Ordinary repeat copies direct edits to a valid template or override. | Repeat copies and their authored templates are covered in agent_api and explain tests. |
| 5B-9 | P2 | Explain every dependency without privileging the first model. | Tests cover two upstream models through intermediate formulas and mixed placements. |
| 5C-1 | P2 | Measure targeted scene reads against 5,000 unrelated items. | Targeted scene median fell from 0.862 to 0.008 ms with items, and 0.834 to 0.002 ms for groups only. |
| 5C-2 | P2 | Remove repeated metadata queries and artificial limits including layout reports. | One indexed call per metadata inventory. Tests cover 505 models and request counts. |
| 5C-3 | P2 | Match documented status, hit and explanation fields to engine output. | Discovery includes the actual explanation interfaces, idle status and optional hit sceneItem. |
| 5C-4 | P2 | Capture documentation belongs to Frame and Pixels, not Box. | Discovery tests check comments on CaptureFrame, CapturePixels and Box. |
| 5C-5 | P2 | Detect equal-length declaration edits and handle empty types and union formatting. | Equal-length staleness, empty declarations and reformatted unions passed. |
| 5C-6 | P3 | Preserve engine explanations for missing nodes. | Missing and omitted node tests preserve the engine reason through get and explain. |

Final gate completed in one three-member review. The verification log records the fixes and their regression checks.

## Verification log

### Phase 1 · 2026-12-13

- 738915f5 confines machine recording to fresh edits. The same remote edit
  now serializes identically in unpinned, pinned and scrubbed sessions.
- 983823e6 reuses expression dependencies and constant references when
  filtering history after remote deletion. Both undo and redo regressions pass.
- 5e813133 uses one segment enumerator for read, replacement and quarantine.
  The pending receipt survived a damaged segment and snapshot replacement
  in memory, simulated OPFS and an isolated Chrome OPFS check.
- de529529 shares crop validity across commands, renderer and drag solver.
  Tiny crops retain positive area across all handles, Shift and Alt. Zero
  movement leaves the original rectangle intact. Atomic peer merges and
  browser pointer coverage remain in Phase 3.
- 9e355147 sizes native batches in Rust, isolates image transfers and
  reports capacity refusals without advancing the sequence. Four desktop
  bridge tests passed, including a 4 MiB payload encoded in base64. Three
  adapter tests cover ordering, isolated refusal and fatal errors. These
  are transport tests, not a full desktop import through the file picker.

All 276 frontend tests passed. Protocol, TypeScript and Svelte checks
reported zero errors and 11 warnings. The document and sync suites passed 853 tests with 12 ignored. The engine
passed 68 with 7 ignored. The WebGL2 editor smoke passed. The image smoke
timed out once waiting for its composition menu, then passed on rerun.
It exercises the crop command. It does not drive the handles.

### Phase 1 exit · 2026-12-13

A failed exchange now fences the old store and reconnects from the cursor
and undecided bytes captured before reconciliation. A journal refusal stops
the room, prevents further document writes and leaves the previous cache
intact. A local rescue copy remains possible after a storage failure.
An edit whose first journal write fails cannot survive process loss.

The Rust gap test injects an acknowledgement followed by a version gap
beside a new local edit. Chrome injected malformed and gap frames and
verified one reconnect and one server application per edit under the same
replica. A forced journal refusal blocked the next commit and sent nothing.
Room, reload, presence and editor smokes passed. Document and sync tests
passed 854, native engine 68 and frontend 276.

### Phase 2 · 2026-12-13 · first slice

- Rendering, active duplication, publish and open-copy use the document's
  evaluated live image set. Deleted mesh facets stay out of transfers.
  Publication preflights local bytes and retries interrupted uploads only
  against an identical server snapshot. Joining by ID protects local forks.
- The engine freezes cached and lock-contended opens. A cached replica can
  reconnect under its own lock. A browser test forces a failed download,
  checks refusal of an edit and rejoins without advancing the server.
- Verified 69 engine tests (7 ignored), 277 Bun tests and frontend checks
  (11 existing warnings). WebGL2 editor, room, recovery, reload and image
  smokes passed. Interrupting the first asset PUT and retrying produced
  the original PNG and correct rendered colors in a fresh browser.
- Remaining work includes atomic relay visibility, failed-install replica
  cleanup, bindings and overrides fixtures, and retained-history policy.
  The engine-free library still duplicates the verified local asset bucket
  alongside unopened logs. Raw JSON export alone carries no PNGs. Resolve
  these together with a document-owned archive manifest before phase exit.

### Phase 2 exit · 2026-12-13

- Publication stages verified images privately. Creating the scope links exactly
  the evaluated dependencies in one transaction. A missing image rolls back
  creation. An identical retry succeeds, while a different snapshot cannot
  replace a local or published document. A failed engine open creates no OPFS
  replica journal. Existing journals survive refused opens and deletion guards.
- Duplicate and Export on the library page now open the editor for replay.
  There is one evaluation path, with no bucket enumeration or manifest cache.
  A local scope keeps its bytes through undo and redo until scope deletion.
  Portable files and new copies carry only live dependencies at save time.
  The file wrapper preserves original snapshot text and verifies each PNG hash.
- Evidence includes 675 document suite tests (9 ignored), 279 Bun tests,
  frontend checks, WebGL2 editor, sync, recovery, reload, presence and image
  smokes. A linked template test covers bound and overridden image leaves
  across save, undo and redo. Two clean profiles verified portable import and
  publication retry by checking the original PNG and rendered colors.
- Abandoned private staging bytes can remain until storage reclamation.
  Client-number allocation remains per connection, including failed opens.

### Phase 3 · 2026-12-13 · evaluated geometry and picking

- Reproduced a visible plane that the SDK hit but a pointer could not
  reselect after render extraction. Image meshes now retain CPU vertices.
  Rendering, query triangles and crop chrome share corners and extents.
  Subtracting normalized bounds before conversion to f32 keeps narrow
  crops near the far edge from collapsing.
- One geometry resolver and hit routine serve SDK rays and visibility samples.
  The pointer uses the materialized CPU mesh when present and the same
  resolver otherwise. Indexed buffers are validated once per inspection.
- 68 engine tests passed (7 ignored), including matching triangle order
  and narrow-crop bounds. The image smoke at 1× and 2× now deselects and
  clicks a rendered pixel, compares the selected identity to the SDK ray,
  cancels a real corner drag, repeats it and verifies one commit, undo and
  redo. Visibility and the standard WebGL2 editor smoke passed.
- Crop now uses Manip and shares grip selection, projection and plane
  intersection with ordinary editing. Reset uses authored facet defaults.
  Each authored crop carries all four slots through history and replay,
  so concurrent edits cannot combine different rectangles. Final constant
  bounds are validated after the transaction. Formula-driven edges still
  require evaluation-time checks.
- The 1× and 2× browser runs also passed with a simultaneous SDK crop
  during a pointer drag. The SDK edit survived release with one version
  increment. Separate document tests cover peer replay and rollback.
  The WebGL2 editor smoke, 279 frontend tests and document/sync suites passed.

### Phase 4 · 2026-12-13 · affected models and deadlines

- The engine reads committed slots, creations and solver writes through
  the document change tracker. Placed controls reach their own kernels
  and external readers. Each graph cell is visited at most once, with
  no silent cutoff at 10,000. The SDK no longer tracks candidate models.
- A successful commit reports timedOut separately and keeps busy and
  published evidence. Both immediate and timed-out subscriptions close.
- The browser inspection smoke reads 15 immediately after setting a
  placed slider to 7 through two external models (double, then add one).
  The editor smoke passed. Document and sync passed 857 tests with 12
  ignored. All 281 frontend tests passed. Type checks reported zero
  errors and 11 warnings.
- Still open under §4 are document identity and version checks across
  asynchronous work, font and asset readiness, worker restart ownership,
  and idle UI invalidation.

### Reopened 1A and initial 1B · 2026-12-13

The old two-tab fixture failed with an unflushed edit. Cooperative Web Lock
transfer now waits for the old store to cancel its gesture, freeze and
drain before releasing. A nonresponsive owner causes a timeout instead
of forced takeover. In Chrome, two tabs with delayed OPFS writes kept the
same committed demo after transfer and reload. The old engine rejected
an SDK transaction and keyboard history did not change the snapshot.
All 12 scope tests and the standard WebGL2 smoke passed. Duplicate and
Export now share a guard for partial replay and uncertain cached outboxes.
Next check is interruption between journal and cache and after failed replay.

### Reopened 1C transport · 2026-12-13

The native mailbox now distinguishes temporary congestion from an impossible
message. Its capacity signal wakes the single bounded webview queue. Accepted
batches alone advance the sequence. Six Rust bridge tests, eight adapter
tests and the WebGL2 smoke passed, including a simulated early wakeup and
interleaved 4 MiB images, pointer events and document calls. The SDK can
still receive an explicit refusal if the webview queue itself fills.
Next check is undo of a creation a peer now depends on.

### Reopened 1B–3B · 2026-12-13

- A cache without a known journal base refuses a complete copy. A simulated
  replay failure followed by a 404 stayed fenced through the transition to
  stopped. Export and Duplicate preserved the original journal. Library
  deletion requires confirmation of the exact pending record under the
  writer lock. A later edit invalidates that confirmation. An intact store
  can still be duplicated after journal refusal. Reconnect resets undo.
- A peer's formula now protects the input it references from local undo.
  The regression failed before the change. Document and sync suites passed,
  including 685 document integration tests.
- Schema 27 stores typed asset references. Snapshot transfer walks authored
  constants and expression literals, including inactive choices. Dynamic
  code can drive a choice between declared assets through a formula. Raw
  strings cannot construct arbitrary asset references at runtime. The host
  retains original bytes for the lifetime of a scope. No per-asset garbage
  collection was added. Live demand follows the displayed or captured pages.
- Editor, library and temporary files use the same verified JSON envelope.
  Remote copies read into the destination without creating a source bucket.
  Missing staged hashes can be restaged once for the same snapshot. Concurrent
  downloads share bounded retries. 288 Bun tests passed. UI checks reported
  no errors and 11 warnings.
- Crop keeps reversible numeric leaves. Completing untouched edges was
  removed. Validate constant rectangles after expansion and group conflicts
  by the affected rectangle. Compatible peer edge changes can combine.
  Invalid dynamic results are diagnosed when inspecting the affected mesh.
  Reset removes overrides to restore inheritance. Bevy builds the 3D
  rectangle and reuses texture and material handles. Source mapping uses
  kurbo coordinates. Iron's 2D document has no new renderer dependency.
- 76 native engine tests passed, seven ignored. A perspective regression
  caught double rejection at a clipped boundary. Projecting the validated
  view point through the camera matrix fixed it. Both WASM backends built.
  WebGL2 passed the standard smoke, delayed takeover, inspection, visibility,
  preview shots and image checks at 1× and 2× (including a clean-profile
  switch to an inactive image). Visibility was rerun after the WebGPU build
  triggered a dev-server reload. Next check is publication against the
  matching schema and reconnect after an interrupted exchange.

### Cross-process checks at 5890ab50

The matching local relay passed 26 tests. In Chrome an interrupted upload
left no visible room. Retry and a fresh remote copy rendered both image
choices. Malformed and gap frames alongside a write reconnected once and
sent it once. Journal refusal stopped edits. Reload restored an unsent
creation exactly once.

Remaining evidence limits are WebGPU pixels, a delayed code-model-driven
image switch and exhaustive interruption timing. Runtime bindings can
produce an invalid source region. Such a mesh is omitted until corrected,
and a targeted visibility query reports why. A missing journal base still
requires reconnect or explicit discard. The next design check is whether
to expose recovery provenance and invalid regions directly in the editor.

### Delayed asset verification · 2026-12-13

A code model with 200 ms debounce now chooses day or night through typed
formula literals. A fresh-profile import contains both hashes before the
first settled read. After publication only day is demanded. Changing the
input waits for the model and renders blue pixels from night. Duplicate
also passed. The standard smoke and both Rust manifest tests passed.
Plain model JSON (even an object shaped like an asset) decodes as data.
Removed the test-only undeclared hash scan. Rechecking a reloaded snapshot
cannot see live answers. The first run exposed a read before model
publication, so Phase 4 must check readiness before capturing pixels.


### Phase 4 · 2026-12-14 · capture and worker lifetime

- Live pictures and previews wait for model publication and image bytes,
  then accept a frame only if the font set stayed idle throughout the draw.
  Five simulated font changes forced a sixth frame. The old fourth-frame
  success shortcut is gone. Capture and image demand share the same Rust
  lookup for composition names, IDs and cameras.
- Document replacement or a newer authored revision cancels obsolete
  pictures and previews. Chrome switched scopes with a preview worker
  held at startup. It terminated with no attached image. A replacement
  during model settlement returns a successful commit marked stale and
  omits new-document observations. Reusing a version number cannot reuse
  a previous document's query cache. Installation checks engine identity,
  frozen state and lock ownership before resuming room edits.
- A startup failure used to repeatedly respawn the model worker. The test
  now sees one failure per queued model and no replacement until new work.
  Session startup and bridge errors share disposal. Idle strip and narrative
  subscriptions no longer request every node. Ten animation updates caused
  zero new list reads and the next commit refreshed both lists.
- 295 Bun tests and 76 active native engine tests passed (seven ignored).
  UI checks had no errors and 11 warnings. Both WASM variants built.
  WebGL2 checks covered standard smoke, previews, delayed model images,
  named capture, inspection, visibility and takeover.
- Limits: readiness currently considers all live models and pending fonts
  in the engine. Font fetch failures still use the engine's fallback.
  WebGPU compilation provides no pixel evidence. Next is Phase 5's typed
  protocol and SDK consolidation.


### Phase 5 · 2026-12-14 · Protocol and SDK consolidation

- Scopes, rooms, previews, selection and code tools use generated command
  objects. Operation-specific reply types and negative compile fixtures
  cover scene reads and room storage. Removed the public document client's
  positional call method. Only the two deliberately malformed dispatch
  fixtures use the raw diagnostic. Named requests still lower to the
  existing transport. JSON payloads and Rust replies do not all have
  generated schemas.
- The document now returns the ownership chain and each model input's
  dependencies and optional writable source. SDK consumers must read
  the input array by name. A computed input has no implied write target.
  Ambiguous scene dependencies have no single owner. Nested components
  point to the outer editable instance without inventing an override path.
- Scene reads enumerate expanded items per placement. Removed the
  one-group-per-model map, fabricated IDs and hit-ID parsing. A native
  regression found all 505 views. In Chrome two views in different
  compositions returned three distinct items after one omission.
  The second view's spatial hit, scoped query and get agreed. A two-input
  sum exposed both dependencies and no editable source.
- Discovery indexes TypeScript declarations at build time. Chrome caught
  a difference in Unicode escaping with raw templates under Bun and Vite.
  The regular template passed both environments. The new scene-views
  smoke checks overloads and a scene-kind signature in the browser.
- Verification passed 300 Bun tests, 868 document and sync tests and 77
  native engine tests. Sixteen Rust tests were ignored. Type checking
  reported zero errors and 11 existing warnings. Both WASM variants built.
  Chrome WebGL2 passed standard smoke, malformed dispatch and atomic reload,
  scene views, inspection and parameter edits, visibility, takeover, preview
  shots and image-plane pointer, archive and pixel checks.
- Next unmet evidence is WebGPU pixel parity. Broad SDK inventories still
  read all matches. Profile them before replacing those reads with a
  transaction-specific metadata query. Feature trials remain paused.

### 4A checkpoint · 2026-12-14 · local document execution

A browser SDK run can name a persistent local document with
`runInDocument(id, script)`. Each run uses the same detached engine as
preview, a separate participant with empty selection, and normal Scopes
storage. Acquire the Web Lock before reading. Reject locked, remote or
partially replayed targets. Drain before release and leave last-open alone.
The run has a two-minute deadline after WASM preparation. In-editor code
continues to share the editor store. No remote background execution yet.

The engine checks instance identity on both apply paths, including while a
replacement is queued. Clipboard identity stays stable across a reload.
The SDK owns logs and pictures per run and annotation history per instance.
Effective writability uses confirmed engine state, lock and room state.

Evidence from WebGL2 Chrome in document-target-smoke, takeover-smoke,
inspect-smoke, scene-views-smoke, preview-shots-smoke and the standard smoke
(no page errors). Two concurrent runs persisted separate compositions in A
and C while the editor stayed on a third document. Reopening confirmed the
contents. An equal-version switch rejected a delayed SDK edit. Reloading the
same scope changed the instance and rejected both stale apply calls.
320 Bun tests passed. Native library tests passed 79 with 7 ignored.
The generated contracts and TypeScript checks passed with 11 Svelte warnings.

Next exercise a same-scope reconnect with pending model work, a preview and
a previously supplied texture. Verify delayed chat end to end with a local
fixture. Check SDK undo during the interval before a reset notification.
Then continue 4B readiness and its independent Track B regressions.


### 4A and 4B verification · 2026-12-14 · follow-up to 8b5e3907

The browser SDK now runs against a named local or shared document.
A detached run takes the writer lock, uses Scopes for storage and LiveRoom
for shared edits, waits for relay acknowledgement and preserves last-open.
An occupied target refuses a second writer. Use the editor SDK for a shared
edit in the displayed store. Selection is sampled once per run when read.
SDK undo is awaited and checks instance identity at the engine.

Browser and native chat use the document client. Chat, SDK, detached and
preview pictures share readyPicture. Acknowledged edits retire old model
readiness before the frame arrives. A live picture retries across edits
and reports the observed version or a retry error after three crossed draws.
A preview retains the snapshot version. Only replacement cancels it.
Commit feedback distinguishes the applied version from the later observation.

Chrome WebGL2 passed the standard smoke without page errors, document-target,
reinstall, readiness (main and worker), preview-shots, inspect, takeover and
room smokes. The disposable local relay acknowledged a detached edit while
another document remained visible. Mock chat exercised actual UI and SDK
turns without a paid provider. Reloaded 3D captures retained 30,104 red and
30,104 blue pixels. Bun passed 330 tests. Native library passed 79 tests
with 7 ignored. Both WASM backends built. Project checks passed with 11
Svelte warnings. WebGPU pixels and native webview chat were not exercised.

Next start 4C-1 with a failed worker handshake and a subsequent successful
job. Keep the remaining Track B rows separate from that check.


### 4C verification · 2026-12-14 · follow-up to 5af74565

The model-loader and preview-shots tests reproduced all five failures before
the fixes. Worker startup now has a ten-second deadline separate from the
250 ms program limit. DetachedEngine owns termination and listener cleanup.
338 Bun tests passed. Project checks passed with 11 existing Svelte warnings.
WebGL2 Chrome passed smoke, idle (zero changed, encode and sync), inspect,
preview-shots, document-target and reinstall. Failure injection used fake
workers. Next is 5A, generating paired request and reply contracts.

### 5A–5C verification · 2026-12-15

The final review covered protocol dispatch, SDK reads and editing ownership.
All five findings have regression coverage. The document now visits each
binding once per traversal and propagates affine coefficients in dependency
order. A 30-level doubling chain retained one source and scale 1,073,741,824.
The other cases cover microwatt conversion, repeated component kernels,
CSS-like argument names on shared entities and omitted records keyed by index.

The release benchmark used 50 warm reads of three items alongside 5,000
unrelated scene items and 5,000 rectangles. Median time with items fell from
0.862 to 0.008 ms. Groups alone fell from 0.834 to 0.002 ms. Transaction
metadata now takes one inventory request instead of nine plus one per definition.

351 Bun tests, 836 document tests and 82 native engine tests passed.
Project checks passed with 11 Svelte warnings. Both WASM backends built.
WebGL2 Chrome passed six standard smoke assertions with no page errors,
scene-views including annotation targeting, inspect, preview-shots,
document-target and reinstall. A separate slider check read level 2 as 20
and used the reported scale to set the model input to 70.

The reply generator covers the migrated callers. 35 other operations remain
typed as unknown. Debug dispatch checks serde records, with opaque payloads
left to their owning types. WebGPU pixels and deployment were outside this
pass. Resume the mission's M2 authoring trial without another recovery round.
