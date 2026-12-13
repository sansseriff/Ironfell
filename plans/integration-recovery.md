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

## 1. Correctness and durability — active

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

## 2. Scope and asset lifecycles

- Define document-owned asset reachability for live use and retained history.
  Replace raw facet scans and whole-directory copies. Cover deleted images,
  bindings, overrides, unopened logs, duplication, export and import.
- Make publication atomic or resumable across interrupted uploads and
  concurrent edits. Do not expose partial scopes or overwrite newer edits.
- Separate offline recovery, lock contention, terminal errors and cached
  views. Keep browser transport and storage under engine recovery decisions.
- Exit when a fresh browser opens each published fixture with all required
  assets, retries are safe and failed opens leave no orphan replicas.

## 3. Geometry and manipulation

- Share evaluated geometry across materialization, bounds, visibility,
  pointer picking and SDK rays. Keep CPU geometry available after GPU extraction.
- Integrate crop handles into manipulation. Remove duplicate projection,
  hit testing and reset logic. Validate the rectangle atomically on merge.
- Exit when pointer and SDK hits agree after extraction and real handle
  drags at 1× and 2× pass cancel, undo, redo and concurrent edit checks.

## 4. Execution and readiness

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

Record completed slices and outstanding gates below.
