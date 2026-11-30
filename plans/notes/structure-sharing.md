# Structure sharing for edit plans (`EN-18b`, part 2)

**Status:** proposed 2026-11-29, for the user to check before any code. The user chose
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

## 6. Plan (if the user agrees)

1. **Spike, about a day, nothing merged:** swap `cells_by_key` and `nodes` (the two
   biggest) to each of two candidates; measure the clone at +0 and +6, the probe's
   rows, the live store's per-frame and per-edit cost (`document_scaling_time`), load of
   the large SVG import, and the differential suite's time. Report and pick one.
2. **The graph:** the five maps plus `unneeded`, through one adapter module. Probe and
   timings.
3. **The document and `ScopedIndexes`:** nodes, facets, relations, children and the
   indexes (persistent inner sets). The journal stays as it is; its helpers become
   generic over the map type.
4. **The rest of the clone** (~1.5 ms at +6): the per-root makers hold each root's
   value behind an `Arc`, so cloning copies one pointer per page.
5. **Exit:** the probe's `edit plan`, `place instance` and `let made` rows flat (no
   accepted rows left but save and the canaries); `document_scaling_time`'s edit plan
   at +6 within 1.2× of +0; frame and edit costs on the live store within 1.2× of
   today; every suite and the smoke pass.

Stop and check in if: the spike shows live reads or load more than 1.2× slower with
no way around it; or the net passes +1,000 lines.

## 7. What it leaves for later

- With `EN-11` loading documents in part, a store holds only what is loaded, so any
  copy shrinks with it. Sharing makes the copy independent of that.
- Option C's page shards may still be the right storage for `EN-11`; A does not rule
  it out, since the maps' types live in one adapter module.
