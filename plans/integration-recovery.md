# Integration recovery

Started 2026-12-13 after the three-model review of a1e195e1..d8955379.
This plan owns the cleanup queue. The [integration register](notes/integration-audit.md)
records the earlier cuts. Review findings are hypotheses until tested.
Keep feature expansion paused while correcting durability and convergence.

For each change, identify the owner of the decision, write a failing test at
the boundary, remove the redundant path and record the verification here.
Keep renderer resources, host transport and document semantics separate.
A phase closes only when its exit checks pass. Keep independent fixes small
enough to review and revert separately.

## 1. Correctness and durability — complete

- Apply authoring transforms only to fresh edits. Replay the same finalized
  transactions unpinned, pinned and scrubbing. Compare serialized documents.
- Preserve pending writes through damaged cache recovery and compaction.
  Test both in-memory and browser file layouts.
- Preserve pending bytes and decision cursors on reconciliation failure.
  Recover by reloading accepted state and retrying undecided writes with the
  same identity. Prevent further writable edits if recovery is unsafe.
  Inject gaps, rejection, disconnection and failed persistence. Verify each
  local transaction reaches a durable decision exactly once.
- Use document reference traversal for remote undo and redo dependencies.
  A peer deleting a formula input must leave unrelated history usable.
- Prevent invalid crop clamps for every accepted rectangle and modifier.
  Test oversized native image transfers without terminating the session.

## 2. Scope and asset lifecycles — complete

- Define document-owned asset reachability for live use and retained history.
  Replace raw facet scans and whole-directory copies. Cover deleted images,
  bindings, overrides, unopened logs, duplication, export and import.
- Make publication atomic or resumable across interrupted uploads and
  concurrent edits. Do not expose partial scopes or overwrite newer edits.
- Separate offline recovery, lock contention, terminal errors and cached
  views. Keep browser transport and storage under engine recovery decisions.
- Exit when a fresh browser opens each published fixture with all required
  assets, retries are safe and failed opens leave no orphan replicas.

## 3. Geometry and manipulation — complete

- Share evaluated geometry across materialization, bounds, visibility,
  pointer picking and SDK rays. Keep CPU geometry available after GPU extraction.
- Integrate crop handles into manipulation. Remove duplicate projection,
  hit testing and reset logic. Validate the rectangle atomically on merge.
- Exit when pointer and SDK hits agree after extraction and real handle
  drags at 1× and 2× pass cancel, undo, redo and concurrent edit checks.

## 4. Execution and readiness — active

- Derive affected models from committed leaves, including downstream readers
  of placed controls. Surface traversal limits and timeouts explicitly.
- Bind preview, capture and model completion to document identity and version.
  Require the relevant fonts, assets and rendering work for each request.
- Give each worker one lifecycle owner. Cancel stale callbacks and pending
  requests on restart. Restore selective UI invalidation for global queries.
- Exit with delayed model and font tests, cross-scope preview cancellation,
  worker startup failure and idle-panel traffic tests.

## 5. Protocol and SDK consolidation

- Move remaining raw RPC calls through typed commands and replies. Delete
  compatibility entry points as their callers move.
- Distinguish direct editable sources, computed dependencies and scene
  identities. Remove first-reference guesses and discovery text parsing.
- Verify multiple views of one model, large scenes and computed inputs.
  Remove obsolete harness paths and contradictory documentation. Retain
  reproducible controls and tests of the actual user interaction.
- Exit when type checking covers each migrated contract and runtime tests
  establish agreement between SDK answers and editor behavior.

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
