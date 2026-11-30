# Structure sharing for edit plans (`EN-18b`, part 2)

**Status:** proposed 2026-11-29; **revised 2026-11-30 after a council review** (Opus
6/10, Sol 7/10, Neon 5.5/10; §8). For the user to check before any code. The user chose
structure sharing over running the plan on the live store and rolling it back.

## 1. What the copy is for

An edit plan (the agent's `<edit>`, `<compose>`, `<circuit>`, a placement, an exact
transaction's dry run) applies each verb to a **scratch store** as it goes. The scratch
shows the planner what the edit so far has made: new ids, laid-out sizes, items a repeat
now makes, the reason a verb is refused. The live store must not change while the
plan is made, so `StoreCore::scratch()` clones it.

Part 1 (`1bce56b3`) stopped the scratch waking every cell, so a plan now **computes**
only what it reads. What still grows with the hidden document is the **clone itself**.

## 2. Measured (release, the scaling probe's fixture, 2026-11-29)

| | +0 copies | +6 copies |
|---|---|---|
| A whole edit plan (`document_scaling_time`) | 2.8 ms | 23 ms |
| `scratch()`, the clone | 2.7 ms | 21.8 ms |
| of which the graph (`Reactive`) | 1.8 ms | 15.0 ms |
| of which the document (`Document`) | 0.5 ms | 3.0 ms |
| of which the per-root indexes (`ScopedIndexes`) | 0.2 ms | 1.1–1.4 ms |
| everything else (owners, makers, repeats, machines…) | 0.2 ms | ~1.5 ms |

Inside the graph, five maps are 11 of its 15 ms at +6:

| Map | Entries at +6 | Clone | What it is |
|---|---|---|---|
| `cells_by_key` | 23,033 | 4.2–4.5 ms | structural key → the cells that read it (a set each) |
| `nodes` | 36,508 | 3.1–5.5 ms | one per bound leaf: its expression, dependencies, context, stamps |
| `cell_keys` | 11,451 | 1.6–1.7 ms | cell → the keys it read (a hash set each) |
| `dependents` | 24,712 | 1.6 ms | leaf → the cells that read it (a set each) |
| `resolved` | 36,074 | 0.6–0.7 ms | leaf → current value |

Each entry holds its own small collections (sets, a context map), so a clone makes
tens of thousands of allocations. That is the cost, and it is proportional to the
whole document, while the plan changes a handful of entries.

## 3. What structure sharing means

Replace the few big maps with **persistent maps**: trees whose nodes are
reference-counted and shared between copies.

- **Clone** copies one pointer and bumps a count: O(1), whatever the size.
- **A write** to a shared tree copies only the path from the root to the changed entry
  (a handful of nodes for 36,000 entries) and leaves the rest shared. The copy and the
  original then differ in those few nodes.
- **A read** walks the tree as a `BTreeMap` read does.

So the scratch costs what the plan **writes**, not what the document holds. The live
store keeps using the same maps, with the same code, and pays nothing at clone time
because it never clones.

What it does **not** add: no second copy of any state, no overlay ("read here, else
there"), no sync between layers, no new invalidation. The maps hold the same data and
are written by the same code; only their representation changes. That is the
difference from the failure in `notes/postmortem-universal-patch-algebra.md`, which
grew parallel state layers.

## 4. Options

| | How | Production lines (estimate) | Risk |
|---|---|---|---|
| **A. A persistent-map crate** for the maps that dominate (recommended) | Swap the type of about 15 maps: the graph's five plus `unneeded`; the document's `nodes`, `facets`, `relations`, `children` and its indexes (whose inner sets must be persistent too: `by_type[rect]` holds every rect); `ScopedIndexes`' maps. Adapt the calls whose API differs (`entry`, ranges, `retain`, first and last keys). Make the journal's `put`/`flip` helpers generic | ~400–700 changed, **net +100 to +300** (an adapter module of type aliases and helpers) | Reads on the live store get slower (more pointer chasing); load and full rebuilds most. Measured before deciding (§6) |
| B. Our own persistent map | As A, with a persistent B-tree written here | A's lines plus **~600–900** for the map and its tests | Our own data structure to maintain. Only if no crate fits |
| C. Shard by page | Each big map split by top-level root, each shard behind an `Arc`; clone copies one pointer per page; a write clones the shard of the page it touches | **~1,000+**: every graph access needs the root of its leaf | Fits `EN-11` (pages as load units), but a larger rewrite now; cross-page keys are awkward |
| D. Overlay by hand | The scratch reads through the live store and keeps its writes in a side table | **1,500+**, every access path doubled | A parallel state layer, the postmortem's pattern. Not recommended |
| E. Smaller entries only | Compact the per-entry collections (sorted vectors instead of sets) | ~100 | Halves the constant at best; still grows with the document |

**About +1,500 lines.** That number is `AGENTS.md`'s circuit breaker, not an estimate.
For A, I expect well under it: the change is a type change, not a new mechanism. If A
approaches +1,000, something is wrong (most likely an API mismatch spreading through
call sites), and I would stop and check in. B is where several hundred lines would be
justified, and only if §6 rules out the crates. D is where 1,500 would go, and I would
not build it.

## 5. Crates

| Crate | License | Structure | Notes |
|---|---|---|---|
| `immutable-chunkmap` 2.1 | MIT OR Apache-2.0 | B-tree of chunks | Built for cheap clones and fast reads; its API is the least like `BTreeMap` |
| `rpds` 1.2 | MIT | red-black tree (binary) | Familiar API with in-place `insert_mut`/`remove_mut`; deeper trees, so slower reads |
| `imbl` 7.0 | MPL-2.0 | B-tree of chunks | The most `BTreeMap`-like and the most used; MPL is file-level copyleft (it applies to the crate's own files, not to Iron), but it is a license to agree to |

## 6. Plan (revised after the council)

Each step is measured before the next is started; the work stops at whichever step
meets the budget.

**Budget (the exit):** an edit plan at +6 copies within **5 ms** (`document_scaling_time`,
release), and the live store no slower (below). The probe's bytes and allocation rows
for plans are then re-accepted with their new numbers. The earlier exit ("no accepted
rows") is dropped: every field `scratch()` clones grows those counts, so meeting it
meant converting some 50 more fields one at a time. That was the main scope-creep risk
all three reviewers found.

0. **Remove the repeated clones (no new dependency, ~30–100 lines).**
   - `<place>` and `<make-component>` inside an `<edit>` run on the planner's own
     scratch, not a second clone of the live store replaying the edit so far
     (`compose_els(self.store, …)`, `edit.rs` ~613, `compose.rs` ~81).
   - `<circuit>` passes its scratch to `wire_between` instead of `wire_between` cloning
     it once per wire (`parts.rs` ~1146, ~1281); `wire_between` clones only when it
     splits a wire.
   - The scratch does not clone what a plan never uses, each one checked by reading
     its uses first (candidates the council named: `geometry`, `observers`, `advanced`).
   - Re-measure, per field, at +0 and +6.
1. **Cheap baseline (no new dependency, ~100 lines).** Keep the standard maps but put
   their large values behind an `Arc` (`BoundNode`'s fixed part, the per-leaf sets),
   so a clone copies tree nodes and bumps counts instead of rebuilding every set; and
   put cold substructures the scratch rarely writes behind `Arc::make_mut`. No change
   to how the live store reads. Measure; stop here if within budget.
2. **Only if still over budget: persistent maps for the graph's largest maps.** `imbl`
   if the user accepts MPL-2.0 (the only candidate whose API fits without rewriting
   call sites: `rpds` lacks `entry` and returns no old values, `immutable-chunkmap`
   lacks `get_mut`); values behind an `Arc` (a shared write copies a 16–64-entry
   chunk, values included); `Counted` given the same counting methods for the new type,
   with a test that the counts still move. Inside `graph.rs`, `work.rs` and the few
   signatures that name the types (`read_with`, `resting_state`).
3. **The document and `ScopedIndexes`: not in this work.** Only after a user check-in,
   if the graph alone misses the budget; else left for `EN-11`, whose page-level
   loading shrinks the copy anyway. The per-root makers' `Arc` (the old step 4) is cut.

**Measured at each step**, native and wasm: `document_scaling_time` (+0, +6, p50 and
p95), `playback_time` with `FOURIER_CLIP=1` (a 60 Hz frame of reads and stamps),
`load_demo_time` and the large SVG import (load and rebuild), and
`instance_cost::memory_per_meter` and `expanded_instances_cost`. Not the differential
suite's time: its journal shadow clones the document every transaction, so it moves
for reasons unrelated to production.

**Stop and check in if:**
- a step passes **+300 net lines**;
- edits spread beyond signatures outside `graph.rs`, `work.rs`, `lib.rs`'s `scratch()`,
  `edit.rs`, `compose.rs` and `parts.rs`;
- a live frame, edit, load or rebuild gets **more than 1.1× slower** (wasm), or memory
  per meter more than 1.15×;
- step 2 would need persistent sets nested inside persistent maps;
- no crate is acceptable: writing our own map (option B) needs the user's sign-off,
  never a drift into it.

**Bugs this guards against** (the council's ranking): the live store slowing with no
test noticing (the measurements above); `Counted` silently counting nothing through
`Deref`, which the probe would read as a pass (the count test); set `insert` and
`remove` returning the opposite sense in `imbl` (`Option`, not `bool`), and empty-key
handling that differs between the document (kept, journaled) and the graph (pruned):
explicit helpers with `BTreeSet`'s meaning; missed invalidation (a test where a plan
changes a structural key, reads a resting derived item, and leaves the live store
unchanged after the plan and after a refusal). The journal shadow, `check_invariants`
and `IRON_OWNER_CHECK` already catch most rollback and index slips.

## 7. What it leaves for later

- With `EN-11` loading documents in part, a store holds only what is loaded, so any
  copy shrinks with it. Sharing makes the copy independent of that.
- Option C's page shards may still be the right storage for `EN-11`; A does not rule
  it out, since the maps' types live in one adapter module.

## 8. Council review (2026-11-30)

| Member | Score | Scope creep | Main points |
|---|---|---|---|
| Claude Opus 5.5 | 6/10 (7.5–8 with changes) | medium: low if graph only, high with the old exit | The exit needed every cloned field converted; cut the makers step, make the document conditional; repeated clones in `<circuit>` (once per wire) and `<place>`; an `Arc`-values baseline first; `imbl` for the graph; live slowdown is the real risk, correctness low |
| GPT Sol 6.2 | 7/10 | medium | Approve a graph-only spike; measure clone, first write and drop, p95 and dense scenes; `Counted` can silently stop counting; keep the journal records; a test that a plan leaves the live store unchanged |
| Gemini 4 Neon | 5.5/10 | high as written | The exit's 24-allocation slack forces converting 50+ maps; chunk copy-on-write clones fat values; small persistent sets cost memory; `imbl` set polarity; `ScopedIndexes::check_invariants` misses three indexes; step 0 first and the MPL decision before the spike |

All three: do the cheap fixes first, exit on a time budget, convert the graph only, and
stop before the document. All three found the plan's direction sound and its exit
condition the cause of the creep.
