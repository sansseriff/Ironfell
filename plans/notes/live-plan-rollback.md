# Edit plans on the live store, rolled back (proposal, 2026-11-30)

Status: **dropped (the user, 2026-11-30, after council: Opus 5.5, Sol 6.2, Neon 4, each 3/10).**
Nothing here was built. Apply-then-undo is not an identity: undoing a create leaves a
saved tombstone, so the id counter can be neither restored nor left (`op.rs:354–391`,
`serial.rs:52`); the speculation's transactions enter `history.log`, the durable
log's feed; touched constraint clusters re-solve on the next edit (`committed`); and
deletes forget clocks, traces, accumulators, query answers, session state and paused
clips' held values for good (`apply_owner_diff`, `lib.rs:4205`). That trips §8's kill
criteria on reading alone, and EN-20, EN-15 and EN-16 rewrite the state it would
save. **Kept as the option, after `EN-11` and only if measured:** an edit of plain
verbs validated in the document's own journal (`run` then `docs.rollback()` +
`owners.rollback_tx()`, before settling), exact by construction, about 50–150 lines;
compound verbs keep the copy.

Originally: proposal for council review. The user asked for
it after `EN-18b` (2026-11-30): an agent making many small edits to an already large
document pays for a copy of the whole store on every edit.

## 1. The problem

An agent's edit is planned before it is applied. `edit::plan` (`edit.rs:162`) makes
`store.scratch()` (`lib.rs:741`), a clone of the whole `StoreCore`. On that clone it
applies each verb as its own transaction, reading the result between verbs: a later
verb can name what an earlier one made, and the planner validates as it goes. It
returns the authored ops (`Plan::ops`). The front end then applies those ops to the
live store as **one** transaction (`src-ui/model/edit.ts:61–68`). If the document
moved in between, a `stale` refusal makes it plan again.

The clone is the cost, and it grows with the document, not the edit. After `EN-18b`
(release, `document_scaling_time`):

| | Copy of the store | Whole edit plan |
|---|---|---|
| Demo, +0 copies (3,700 live nodes) | about 1 ms | 1.5 ms |
| Demo, +6 copies (20,400 live nodes) | about 9 ms (graph 7.3 ms) | 10.5 ms |
| 700 meters (48,000 live nodes) | | 4.8 ms |

The clone also doubles the store's memory for its lifetime: 38 KiB/meter, so about
27 MB for 700 meters.

Other users of the copy:
- `exact` transactions (`apply_now`, `lib.rs:5739`): a dry run on a scratch decides
  whether the solve honours the request, before the live store is touched.
- `parts::wire_between` (`parts.rs:1154`): releasing a wire that ends on another wire
  makes its junction on a scratch. Pin-to-pin wires no longer copy (`EN-18b`).
- `parts::circuit_ops` outside a plan (`parts.rs:1205`).

Structure sharing (persistent maps) was the earlier answer and was dropped after
council (2026-11-30). It would have taxed every live read to make this copy cheap.
This proposal removes the copy instead.

## 2. Goal and non-goals

**Goal:** an edit plan's cost and memory scale with the edit, not the document,
with the **same results as today**: the same `Plan` (ops, aliases, `op_verb`,
summary, errors) for every input. The live store is left **as it was** afterwards, as
far as anything outside the engine can observe.

**Non-goals:**
- Changing what the agent sees, or the plan → apply protocol. That is variant B (§6),
  which comes later if at all.
- Making ordinary transactions cheaper.
- Partial loading (`EN-11`).

## 3. Design: speculate on the live store, then undo

A plan runs on the live store inside a **speculation**:

1. **Open.** Record the bookkeeping that undo does not restore (§4), and switch off
   everything a viewer could see mid-plan: motion, glides, gesture interaction and
   history trimming.
2. **Run the planner exactly as today, on `&mut StoreCore` instead of the scratch.**
   Each verb is a real transaction through `apply`, so every check, maker, solve
   and graph update is the code path already tested.
3. **Close.** Pop the speculation's transactions off `history.past` and undo each, newest
   first, through the existing undo path (`run(…, true)` + `SettleMode::Undo`). Undo
   applies each transaction's recorded inverse, solver writes included, without
   solving, so the authored document returns exactly. Then restore the recorded
   bookkeeping.
4. The caller applies `Plan::ops` as one transaction later, as now.

This rolls back with **undo**, not the document journal, because undo is the
mechanism already proven to reverse a *settled* transaction. The journal
(`Docs::rollback`, `Owners::rollback_tx`) only reverses a transaction refused
*before* it settles; nothing today reverses the graph, makers or clocks through it.

A guard type owns steps 1 and 3, so an early return (a verb fails) still rolls back:

```rust
let mut spec = store.speculate();        // step 1
let plan = Planner::new(&mut spec).run(xml);  // step 2: spec derefs to &mut StoreCore
drop(spec);                               // step 3, also on `?` and early return
```

### Cost after the change

Each verb costs one apply and one undo, both proportional to what the verb touches:
for a single `set`, tens of microseconds, at any document size. Fixed costs per
transaction (`sync_touched`, demand bookkeeping, `check_owners` in test builds) are
paid twice per verb. Measure them at 1, 10 and 50 verbs, not just the probe's
one-verb edit.

## 4. What undo does not restore: the state inventory

This section is the risk. For every `StoreCore` field, the answer to: "after apply
then undo, is it as before? If not, what does the speculation do?" Fields are listed
in `scratch()`'s order. **Equal** means a function of the authored document plus
inputs that undo restores, so incremental recomputation returns it.

| Field | After apply + undo | Speculation does |
|---|---|---|
| `docs` (authored, views, scoped indexes) | Authored equal (inverse ops). Views and indexes equal (rebuilt from touched keys). **`next_id` / `next_relation_id` advanced** | Save and restore the id counters, so the later real apply mints the same ids the plan returned. Check that `Op::Create` with an explicit id does not depend on the counter |
| `docs.gone` (tombstones kept for undo) | Gains the plan's deleted nodes, then the undo restores them | Save and restore; the scratch cleared it |
| `owners` (template cache, recorded reads) | Equal, or warmer caches | Nothing; caches |
| `history` | `past` gains 2N entries; **`future` (redo) is cleared** by the first apply; **trimming to `horizon` drops the oldest real entries** | Take `future`; switch off trimming; pop the speculation's entries; put `future` back |
| `recent_keys` (idempotency) | Unchanged (plan transactions carry no key) | Assert none |
| `reactive` resolved values, errors, bindings | Equal (deterministic functions of inputs) | Nothing; the oracle checks it (§7) |
| `reactive` demand and rest (`unneeded`, `escaped`, `woke`, `pulled`) | **May differ**: the plan's edits and pulls wake cells, and nothing rests them again until demand is next decided | Record the woken cells and rest them again on close, or decide demand once on close. `check_demand` (test builds) must hold after close |
| `reactive` gesture and live-solve previews | **A live gesture's previews would be read by the planner** (the scratch cleared them) | Policy, §5 |
| `reactive.glide`, `motion` (tweens), `layout_preview` | **Changes start glides and tweens**, visibly | Suspend; the scratch dropped glides and put in-flight layout at its targets |
| `time`, `clocks`, `running_clips`, `animated`, `clips_end` | An edit to a clip or key can start or stop clips; undo reverses the document but clock state may not return | Save and restore, or prove a round trip is exact; tests with a playing clip |
| `machines`, `steps`, `running_steps`, `machines_dirty`, `machines_unsettled`, `machines.snap`, `machines.shared` | Undo **adds snaps** (`undo` extends `machines.snap`), so state jumps instead of playing back; `shared` counts up | Save and restore these fields |
| `clusters`, `committed`, `clusters_rev`, solver state | Undo applies recorded inverses without solving: authored equal. Cluster caches may differ | Oracle; any cache that differs must be a pure cache |
| Makers (`theme`, `context`, `layout`, `constraint`, `network`, `derived`, `repeat`, `owner`) | Equal (re-run from touched keys) | Oracle |
| `repeats`, `item_memo`, `repeat_inputs`, `repeat_dirty`, `repeat_problems`, `repeat_changes`, `item_shown` | Equal, or memo warmer | Oracle |
| `geometry`, `embed_topology`, `owner_index`, `active_owners`, `new_owners`, `owner_dirty_cells` | Equal | Oracle |
| `pending` (`Changes` for the host) | **Gains churn**: creates, then removes, of every node the plan made | Save and restore exactly. Any derived state that does not return exactly is then invisible to the host: the oracle is what makes this safe |
| `emitted`, `feedback`, `truncated`, `time_errors`, `expansion_problems` | Can gain entries | Save and restore |
| `session_version`, `session_state`, `presence*`, `interaction`, `observers` | Plan ops are authored, so mostly untouched | Assert unchanged in the oracle |
| Document `version` | **Advances by 2N** | Restore. The real apply's `expect_version` must still match, and autosave must not see a change |
| `gesture`, `ended`, `next_gesture` | `apply` **ends or cancels a live gesture** that conflicts | Policy, §5 |
| `demand`, `demand_dirty`, `planning`, `settle_depth`, `settling`, `restless` | `planning` makes `check_demand` skip the scratch today | `planning = true` during speculation, with the same exemptions; note `planning` also stops demand being decided |
| `drivers`, `fingers` (live solve) | The scratch emptied them | Policy, §5 |
| `producers`, `text_generation`, `contexts`, `theme`/`dark` | Unchanged by authored ops | Assert |

Two kinds of field need care:
- **Restored by saving them:** small bookkeeping, cheap to copy. Their total size
  must be measured, because a field that grows with the document would bring the
  copy back in miniature. `pending` and `history.future` are bounded by recent
  activity; the clocks' sets are bounded by what is playing.
- **Restored by recomputation:** everything else. This is where nuanced bugs would
  live, in any path where apply-then-undo is not the identity. The oracle in §7 is
  the defence, and the council should look hardest here.

## 5. Gestures, live solves and concurrency

The engine runs in one worker, and a plan runs inside one engine call, so nothing
else touches the store mid-plan. But the store can be **mid-gesture** when the
agent's edit arrives: the person is dragging. Today the scratch drops the previews,
the planner sees committed values, and the later apply may cancel the gesture.

Options:
- **(a) Defer.** The engine refuses to plan during a gesture with a `busy` result, and
  the front end retries after the gesture ends. Agent edits are already
  asynchronous, so the cost is latency.
- **(b) Copy during gestures only:** keep `scratch()` as a fallback while a gesture is
  live. That keeps two code paths, and the scratch's bugs stay alive.
- **(c) Park the gesture:** move previews and drivers aside, plan, then put them back.
  This is the most state to restore, and the riskiest.

**Recommended: (a).** It's the smallest change with the clearest behaviour. The same
holds for an active live solve (`drivers`/`fingers`) and a layout transition in
flight.

## 6. Variants considered

- **A (this proposal): speculate, roll back, then apply as one transaction.** The result
  is identical to today: the final state comes from one transaction and one solve.
  The edit is applied twice and undone once, all proportional to the edit.
- **B: plan and commit.** Keep the speculation's transactions on success, merged into
  one history entry, and roll back only on failure. This is cheaper (no undo or
  re-apply on success) and fits `edit.ts`, which applies straight after planning.
  But the result is N incremental solves, not one, and constraint solves can depend
  on the starting point, so the result could differ from A for the same edit. It
  also merges history entries and changes the protocol. **Later, if A's cost
  matters,** with a measured comparison of results.
- **C: journal everything.** Give the graph, makers and clocks the document's
  journal, and roll back without recomputing. That is exact by construction but
  means a journal in every engine component: the parallel-state-layers pattern
  `AGENTS.md`'s circuit breaker warns about. Rejected.
- **D: keep the copy, make it cheaper.** That was structure sharing, dropped.
  Further compaction is about 5% (`EN-18b`).

## 7. Verification

1. **Rollback oracle (built first, step 0).** `StoreCore::observable_eq(&self,
   before: &StoreCore) -> Result<(), String>`, test builds only. It compares the
   authored document (serialised), the id counters, version, history (past and
   future), `pending`, the resolved value and error of every needed cell, demand
   and rest sets, clocks and machine state, and the fields §4 marks "assert". In
   `differential` builds, every speculation clones the store on open and asserts
   `observable_eq` on close. That clone is test-only cost.
2. **Same plan as today.** While both paths exist (step 2), test builds run every plan
   both ways (scratch and speculation) and assert an identical `Plan` or identical
   errors. The suite has 82 planning call sites, plus `differential_random`'s
   scripts.
3. **Random failure points.** A fuzz script makes random multi-verb edits, fails
   one at a random verb (an unknown id, a refused op), and asserts `observable_eq`.
   Failure paths are where early returns skip cleanup.
4. **Clocks, machines and gestures.** Targeted tests:
   - a plan that edits a playing clip's keys;
   - a plan that edits a running machine's state, which snap must not leak;
   - a plan during a gesture, which (a) must defer;
   - a plan that deletes and recreates nodes, for ids and `gone`;
   - a plan of more than `horizon` verbs, for history trimming;
   - a plan on a page that is resting (pull, demand), and the same through exact transactions and `wire_between`.
5. **Probe.** `edit plan`, `place instance` and `let made` flat between +0 and +6
   copies, which removes the last accepted rows, and `document_scaling_time`'s edit
   plan within 1.2×. Add one probe row of a 20-verb plan.
6. The smoke test, and an agent probe with the fixture.

## 8. Steps, budget and kill criteria

0. **The oracle** (§7.1) and its tests against today's scratch (a scratch must
   already be `observable_eq` to its source: a useful check by itself). About 200
   lines.
1. **`Speculation`** guard: saves, suspensions and undo-based close. `edit::plan` takes
   `&mut StoreCore`; the 82 test call sites change `&store` to `&mut store`, mechanically.
   About 250 lines.
2. **Both paths in test builds**, compared (§7.2). Fix what the oracle finds.
   **Two rounds at most;** a third kind of drift stops the work (below).
3. **Switch** plans, exact dry runs and `wire_between` to speculation. **Delete
   `scratch()`** and the `planning` exemptions it needed, if nothing else uses them.
4. Measure, accept or remove the probe rows, and update `EN-18b` and the roadmap.

**Budget:** under +800 net lines through step 2, and net negative after step 3's
deletions apart from tests. Over +1,500 means stop and check in (`AGENTS.md`).

**Kill criteria**, any of which drops the work and keeps the copy:
- the oracle finds a third independent kind of apply-then-undo drift after two fix
  rounds, which would mean undo is not a reliable identity and a long bug tail lies
  ahead;
- saved bookkeeping that grows with the document;
- a plan's cost not flat with document size after step 3;
- variant A's results ever differing from today's on the comparison runs, which
  should be impossible: it would mean the speculation leaks into the real apply.

## 9. Questions for the council

1. Is undo a reliable identity for everything §4 marks "Equal"? Which paths do you
   expect to drift: demand and rest, clocks, machines, solver caches, repeats, or
   the theme?
2. Is the inventory complete? Which `StoreCore` state did it miss, or misjudge?
3. Is restoring `pending` safe, or does it hide derived changes the host must hear
   about?
4. Are deferring during gestures (§5a) and restoring the id counters sound?
5. Is variant A's double application cheap enough to beat the copy at every
   document size, given the fixed per-transaction costs times 2N?
6. Is the oracle strong enough to catch drift before users do, and are the kill
   criteria the right ones?
7. A bug-count estimate: how many distinct defects do you expect before steps 0–3
   are stable, and where?
