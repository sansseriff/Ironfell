# Handoff: Building the Unified Engine

**Date:** 2026-11-23 *(revised after reverting universal patch algebra `EN-3`–`EN-5c`)* · **Branch:** `master` · **Keys:** `EN-n` (`plans/README.md`, "Work keys") · **Status:** Active.

**What changed on 2026-11-23:** The universal N-axis patch algebra (`EN-3`–`EN-5c`, preserved on `archive/universal-patch-experiment`) added +11,800 net lines without deleting `Docs::copies` or shipping user-facing variation features, and was reverted in `cc9f380`. Read [`notes/postmortem-universal-patch-algebra.md`](notes/postmortem-universal-patch-algebra.md) first so we never repeat that mistake. Retired keys `EN-3`–`EN-6b` are never reused; new work continues under `EN-12`–`EN-16` alongside existing keys `EN-7`–`EN-11`.

## 0. Read first

1. This file.
2. [`notes/postmortem-universal-patch-algebra.md`](notes/postmortem-universal-patch-algebra.md) — why the universal patch algebra was reverted and the guardrails it establishes.
3. [`specs/engine.md`](specs/engine.md) — target architecture (4 orthogonal layers, recorded-read graph & `settle(mode)`, demand/time/host, settled decisions E1–E12; the lookup rule, §4.4).
4. [`specs/patches.md`](specs/patches.md) — the grounded discrete-variation, semantic-provenance, and node-inspectability plan (`EN-14`–`EN-16`).
5. [`.claude/skills/run-iron/SKILL.md`](../.claude/skills/run-iron/SKILL.md) — build, test, smoke, and durations.

## 1. Baseline (Stage 1 complete at `05df865` / `cc9f380`)

Everything in Stage 0 and Stage 1 is built, green, and stays:

- **In-place journaled transactions & read boundary** (`Document` rollback journal, `Tree`, `Changes`, `Store::take_changes()`).
- **Recorded-read graph, single write channel & `settle(mode)` (`EN-1`):** `structure::Key`, journaled per-root `ScopedIndexes`, keyed `Wiring` (`Cx::graph()` deleted), `sync_touched`, `MakerCx`, choke-point canaries.
- **Per-root Makers (`EN-2a`, `EN-2b`, `EN-2c`):** Layout & Pins makers, Constraints & Contexts makers, Network & DerivedBinding makers — all legacy layout/grouping/network hand rules deleted.
- **No refusal after derivation** (`18e3e61`) & **Order-free producer priority** (`95ff421`, `b0e2c68`).
- **Composition clocks & visibility gate v1** (`clocks.rs`, `run = always` override) + `work` choke-point & scaling probes.

## 2. Master Work Order

Every phase lands committed, pushed, and recorded in §2 here and `roadmap.md`'s Status table. Major milestones go through the council (`AGENTS.md`). Per `plans/README.md`, keys are never reused or renumbered.

### Completed & Retired Keys

| Key | Stage | Summary | State |
|---|---|---|---|
| **EN-0** | 0 · Stabilize | Round-3 review fixes (`b908d7b`) | **Done 2026-11-22** |
| **EN-1** | 1 · Spine | One write channel, locked-down `Cx`, scoped indexes, `settle(mode)` (`7a5840e`) | **Done 2026-11-22** |
| **EN-2a** | 1 · Spine | Per-root Layout & Pins makers (`6e5511e`) | **Done 2026-11-22** |
| **EN-2b** | 1 · Spine | Per-component Constraints & Contexts makers (`a26395a`) | **Done 2026-11-22** |
| **EN-2c** | 1 · Spine | Per-root Network & DerivedBinding makers (`05df865`) | **Done 2026-11-22** |
| **EN-3**..**EN-6b** | *(Retired)* | Universal N-axis patch algebra experiment (`14e4534`..`85c4c45`, archived on `archive/universal-patch-experiment`, reverted in `cc9f380`; see post-mortem) | **Retired 2026-11-23** |
| **EN-12** | 2 · Lean Core | Flat `Document::solved` (`Op::Solve`, schema 16, solver-free undo/redo/replay/load), split `gesture_preview` & `live_solve_preview`, zero-alloc `NodeId::expanded_parts()`, recorded-read `TemplateCache` (deleted `Document::scopes`, `Owners::solved`/`edited`/`wanted_slots`, `keep_solved`, `apply_recorded`, `release`, `solve::writes`, and `check_owners` solver exemption). **Net +334 lines in `src`: the "net-negative" checkpoint was missed** (§6). | **Done 2026-11-23** |
| **EN-13** | 2 · Lean Core | **Lean Lexical Virtual Views + minimal `ItemTable`:** virtual `Tree` over shared `Arc<Template>` + sparse facets + keyed `ItemTable` (`Arc<[ItemRecord]>`) + derived relations (`Arc<[Relation]>`) + in-place piece updates + single transaction-wide net `ViewDelta` + independent per-owner `NODE_BUDGET` safety cap (deleted `Docs::copies`, `apart`, `with_copies_in_document`, static `Owners` tables, and cross-owner budget accounting). **With EN-7, net +3,355 lines in `src`; the views subsystem is ≈ +2,400 net against the post-mortem's ~500, so the "net LOC dropped significantly" checkpoint was missed, and `views_spike` was never re-measured.** Measured at the council review (single runs, `instance_cost`): memory per meter 141.3 → 102.8 KiB (−27%), edit plan at 700 meters 26.7 → 18.0 ms, but a definition edit at 700 meters 19.8 → 31.3 ms (+58%) — see `EN-17`. `NODE_BUDGET` is now per owner, so the document total is uncapped (1,000 meters hold 67,000 expanded nodes; the old global cap was 50,000). | **Done 2026-11-24** |
| **EN-7** | 2 · Lean Core | **Deleted `regraph` & remaining wiring/repeats on virtual `Tree`:** per-parent `Key::LetsIn` `@name` lookup, `ThemeMaker` with cached light/dark tables, keyed `embeds_in` + post-commit 2D/3D `EmbedTopology` with O(1) `Docs::cyclic_embeds`, `ScopedIndexes` virtual global indexes, O(1) repeat root lookup, and `Scene` empty-source unframed embed restoration (deleted `regraph`, `Rescope`, `after_transaction` classifier, `theme_at`, `REPEAT_INPUTS`, `update_drawn`/`ensure_drawn`; removed 7 rows from `document_bridge::scaling`) | **Done 2026-11-24** |
| **EN-8a** | 3 · Scaling | **Epoch version stamps + local topological pass scheduling:** monotonic `epoch` with `leaf_changed_at` / `input_changed_at` / `key_changed_at` + per-cell `verified_at`/`changed_at`/`must_run` + `unneeded_may_be_behind` fast guard + stack-safe O(\|dirty\| + \|E(dirty)\|) `compute_local_ranks` & local `raise_queued` (deleted `Reactive::stale`, `GRAPH_STALE`, `IDLE_SWEEP`/`sweep`, `evaluated_at`/`propagations`, and global `height`/`raise`/`compute_heights`; fixed `run_native` setting `checked` before cycle-deferral `return 0`). Net +387 lines; the stamps sit on top of the cell-level `unneeded` set rather than replacing it (`EN-8c` removes it); `changed_at` is written and never read. | **Done 2026-11-24** |
| **EN-8b** | 3 · Scaling | **Owner-level `OwnerIndex` + `ActiveOwners` + delta clock gating:** `Owner` (`Composition(c)` / `Entity(e)` / `Free`), O(1) `Tree::root_of`, incremental `OwnerIndex` (compositions, `run = always`, figures, traces/accumulators/queries/entities/clips, and cross-owner reactive read counts), O(\|active\| + \|cross-owner edges\|) `compute_active`, delta `Clocks::pause`/`resume`/`forget`, `BTreeSet` `running_steps`/`running_clips`, O(1) `Steps::forget`/`Queries::forget`/`Player::forget`, and narrowed `sync_touched` clip refresh (deleted `StoreCore::gate`/`paused`, `Clocks::gated`/`GateKey`, `Reactive::reader_nodes`/`wired`, `Docs::reshaped`, `op::reshapes`, `Steps::prune`/`Queries::prune`, and `stamp()`; removed 62 rows from `document_bridge::scaling`). Net +1,119 lines. **Broke §5's "no new op classifiers" rule:** `sync_owners` (480 lines) classifies every forward and inverse op by hand into ~20 cached maps with no check against `OwnerIndex::rebuild`, and the council found four bugs in it (§6). `EN-8c.0` replaces it. | **Done 2026-11-24** |

### Active Work Order (`EN-8c.0` → `EN-8c` → `EN-17` → `EN-9` → `EN-10` → `EN-14` → `EN-18` → `EN-18b` → `EN-19` → `EN-21` → `EN-20` → `EN-15` → `EN-22` → `EN-16` → `EN-11`)

| Key | Stage | Builds | Deletes | Net-LOC target / Exit | State |
|---|---|---|---|---|---|
| **EN-8c.0** | 3 · Scaling | **Owner index correct by construction:** a per-root runtime summary (`PerRootMakers<RootRuntime>`: the root's run mode, traces, accumulators, queries, entities, outgoing `Figures` and `Animates`) recomputed from scratch over the root's subtree with recorded structural reads; the global owner maps are aggregated from the old-versus-new summary of each re-made root; `IRON_OWNER_CHECK` compares the aggregate with `OwnerIndex::rebuild` after every transaction. Relation edits resample only clips whose `Animates` changed. | `sync_owners`' op/inverse classifier and its reconciliation steps; the hand-kept reverse maps it needs | **Net negative.** Fixes by construction: Auto ↔ On Demand leaving a simulation running; a `Figures` link+unlink in one transaction; a move away from a parent deleted in the same transaction (undo); a running clip gaining a target leaving `wake.live` stale. Regression tests for each; differential suite with `IRON_OWNER_CHECK=1` green | **Done 2026-11-24.** As built: `clocks::RootRuntime` + `root_runtime` (reads only through the recording `Tree`, so owners of clip targets and of nodes under pictured entities record exactly what decides them), `OwnerIndex::apply(old, new) -> RuntimeDiff`, `StoreCore::sync_owner_makers` / `apply_owner_diff` / `note_machine_ops`; `sync_owners` now only collects moved subtrees (their cells' cross-owner reads) and the machine player's revisits. Deleted `add_figure_rel`/`remove_figure_rel`/`add_animates_rel`/`remove_animates_rel`, `figure_rels`, `figure_edge_counts`, `clip_rels`, `OwnerIndex::rebuild` and the op/inverse classifier. **Production −51 net lines** (`clocks.rs` +317/−155, `lib.rs` +224/−437); tests +184: five regressions in `reactivity.rs`/`time.rs`, each failing on `63a8199`. Plain 522, differential with `IRON_OWNER_CHECK=1` 530, scaling probe, fast smoke pass. |
| **EN-8c** | 3 · Scaling | **One demand notion: owner-level demand + pull on read** (engine spec §4.1). A cell is needed when its owner is in the demand set (shown compositions, `run = always`, `Free`, owners holding a constraint cluster, closed over cross-owner reads and `Figures`) — a rule, not a stored set. Owners entering demand bring their behind cells up to date; store code that reads a resting cell pulls it (evaluate its behind cone, leave it resting) and re-runs. No bridge cone in the first cut: a scaling row "a shown page reads one hidden value" decides whether one is needed. | `Store::necessity`, `Reactive::necessity`, `Reactive::unneeded`, `set_unneeded`, `relaxed`, `pinned`, `candidates`, `need`, `relax`, `exact()` (export uses `exact_all()`), `ROOTED`, `advance`'s necessity re-check | **Net negative** across `EN-8c.0` + `EN-8c`. Exact parity under `observe_all(false)` (`reactivity::*`, `differential_random`); a `debug_assert!` on any read of a resting cell outside a pull; new scaling rows (cross-owner read, unrelated relation edit) | **Done 2026-11-24** (`569ce7d`). As built: `StoreCore::sync_demand` (owner-level demand: `compute_active(…, held, demand: true)` seeded by every shown composition, `run = always` compositions, the free owner and cluster owners, closed over cross-owner reads and `Figures`); owners leaving it `rest` a whole owner's cells (`Reactive::cells_of`), owners entering it `wake_cells`; moved cells follow their new owner (`place_moved`); store reads of resting cells pull without pinning (`Reactive::pull`); host commands pull the nodes they act on (`Store::pull_nodes`); export, the agent's whole-document view, `author`/`table`/`link`, a binding checked for cycles and the rare fallbacks call `exact_all()`. Deleted `Store::necessity`, `exact()`, `Reactive::necessity`/`set_unneeded`/`relax`/`relaxed`, `pinned`, `candidates` (and `work::GRAPH_CANDIDATES`), `ROOTED`, `advance`'s necessity check and the `exact()` at the start of every transaction and action. **Production +29 lines (EN-8c.0 + EN-8c: −22).** The scaling table lost 85 rows (every `graph.nodes`/`natives`/`readers`/`descendants`/`relations`/`roots` row) and gained two under `EN-9` (`scratch()` still wakes every resting cell of its clone). `differential_random`'s partial-observation script keeps only the sheet `always` and reads the viewer back in half the seeds (a read back keeps the viewer in demand). Plain 522, differential with `IRON_OWNER_CHECK=1` 530, the 1,000-seed partial-observation run, scaling probe and fast smoke pass. **Council round 2026-11-24 (§6), both 6/10, fixed:** cells that moved, were made, or were woken by a read in a resting owner are placed with their owner (`StoreCore::place`, at the end of each transaction and in `sync_gate`), so a move is judged by the cell's owner, not the final tree; a pull rests again everything it woke; owners made outside demand rest; a query pulls its inputs before it asks; only an `Animates` link made or gone resamples clips; `apply_session` no longer wakes everything (the cycle check is structural); the settle fallback decides demand again; Convert to Path and the inspector's scrub read through `Store::current`; natives spanning owners never rest; the `unneeded_may_be_behind` guard is deleted (every rest set it). `IRON_OWNER_CHECK` now also checks demand (`check_demand`: kept demand equals a fresh decision, resting cells are exactly the cells of owners outside it, no awake cell reads a resting one, rooted natives excepted) and found two of these bugs itself. The partial-observation script moves random content to and from a second page that rests; scaling rows `cross-owner read` and `unrelated relation edit` added (only `allocations`/`store.clusters` grow, as for every transaction). The fixes are −11 lines; the test-only check +67 (production +56 net). Five regression tests. Plain 526, differential with `IRON_OWNER_CHECK=1` 530 (the 20-seed partial-observation run included), scaling probe and fast smoke pass; the 1,000-seed run fails at seed 334 on the structure lag below. A resting page's derived structure lags (repeat items are made by rooted natives from what its cells held when it rested; `ROOTED` used to keep repeat inputs evaluated), so the derived node set depended on what is observed. **Decided 2026-11-25 (user): pull on ask**, not per-cell demand for structure inputs. Built: a binding's read of a derived node that does not exist brings up to date what makes it (its authored instance or repeat) when that rests (`Reactive::take_missing`, `StoreCore::pull_makers` in `settle_reads`); a gesture commit does the same for what it previews; the Layers panel pulls the page it lists, the inspector the node it shows, and narrative value marks read through `Store::current`; the random script lists nodes as a host does, pulling first. Also fixed: an entity pictured only by an `on_demand` composition held still only if the composition itself held an accumulator — entity clocks now run only when pictured on an open path or by a `run = always` composition (free-running.md §2). Verified 2026-11-25: plain 528, differential with `IRON_OWNER_CHECK=1` 532, the 1,000-seed run (all but seed 634, below), scaling probe and fast smoke. Seed 634: a cycle through `deref` closed while its page rested reports "has no value" where the observed store reports "a cycle" — the same leaves fail, and in either order the evaluation is valid for a cycle, only the message depends on it (`IRON_SEED_FROM` resumes the run past a seed). **Council round 2 (2026-11-25, §6; Opus 7/10, Sol 6/10), fixed:** an ask now brings the whole resting page up to date (`StoreCore::pull_owners`, replacing `pull_makers` and the per-node cone in `pull_nodes`), so a node that should exist or should be gone, and what a rooted layout places, are current; `Store::current` records every node it reads and pulls their pages; a transaction pulls the pages of the derived nodes its ops name (what `exact()` at the start of `run` did, scoped); demand is decided at the end of every transaction inside the net view window (`reconcile_rest`, so a wake never reports an item made and dropped) and at the end of the outermost live settle when a cross-owner read changed; a run-mode or embed change marks demand for a fresh decision; a shown composition off an open path seeds no clock (deleting `comp_accumulators` and the figures gate), so a figure reading its entity no longer runs it; the edit plan's `scratch()` clone has no demand (everything in it is awake); `check_demand` also runs at the end of every transaction and exempts only rooted natives whose page rests. Six regression tests, each failing before. Round 3 (§6): clips follow demand rather than clocks; Figures followed only from open or `run = always` compositions; `scratch()` never decides demand; nested asks; four deletions. Open from round 2: a genuine `Animates` edit resampled every clip, moving a paused one (fixed in `EN-9`); the 1,000-seed script lists nodes by pulling every page, so structure lag lasting longer than a step is covered only by targeted tests (Opus); a binding that reads an item that legitimately does not exist pulls its page on every evaluation while something rests. Not done: panels re-asking when a value they showed moves (they show what they read when they last asked); the narrative "window" for values that run on time (observe the page while the block is in view). |
| **EN-17** | 3 · Scaling | **Why virtual views saved less than expected:** account for the whole-store memory per meter (−27% measured against the spike's "copies at 2.5% of materialized") and for the definition-edit slowdown at 700 meters (+58%); fix or re-baseline, and re-run `views_spike`-style numbers into this table | — | Measured explanation recorded here; regressions fixed or accepted by the user. Also: the differential suite takes ~155 s at `63a8199` (154 s measured 2026-11-24) against ~27 s recorded on 2026-11-22 — find which tests grew. The per-owner memory accounting built here is what the demand diagnostics proposal needs (`notes/demand-diagnostics.md`) | **Done 2026-11-25.** Explained and fixed. **Memory:** the spike measured only what views replaced (`Docs::copies`); views now cost 3.8 KiB a meter, as the spike promised. The rest of the store was never in the spike: each instance's graph cells and their expressions, derived anchor expressions, scoped indexes, the path registry. A new probe drops the store part by part (`Store::drop_in_parts`, `instance_cost::memory_by_part`; run it alone). What remains, per meter: derived makers 16.6 KiB (the anchor expressions, now held once), scoped indexes 10.4, graph dependents 7.7, bound cells 5.1, owner index and clocks 4.2, views 3.8, the path registry 67 paths (never freed; about 4.6 KiB). Fixed: derived expressions were held three times (the derived makers, `Reactive::derived`, each cell), now one shared `Arc<Expr>`; the path registry stored each path twice and took a lock on every read, now one step per path, read without a lock (its "no owner" is not an id, so `#0/5` reads back). **104.2 → 70.0 KiB a meter** (141.3 before `EN-13`: −50%). **Definition edit:** every instance got a new template, so the view diff compared every node of every instance, twice; now each pair of template revisions is diffed once and each view checks only the changed indices and its own overrides (`TemplateDiffs`); the differential reference turns this off and walks every node, so it checks the shortcut instead of sharing it (council: a mutation of `changed_nodes` fails 31 tests, 2 before the fix). **700 meters 30.1 → 5.4 ms** (19.8 before `EN-13`), 1,000 meters 43.6 → 8.2 ms, edit plan 16.7 → 7.1 ms. **Differential suite:** two tests are nearly all of it (`two_hundred_random_scripts`, ~1,500 CPU-s; `observing_part_of_the_time`, ~330 CPU-s; the other 535 tests take 6 s). The cost was the harness's snapshot asking `context_reads` and `hover_listeners` of every live node, each scanning every cell or `on` node (quadratic per step), plus the registry lock contended across threads. Now asked only of nodes that can have an answer, and the registry read without a lock: the full differential suite with `IRON_ATOMICITY=1 IRON_OWNER_CHECK=1` **212 → 25 s** (541 tests), the plain suite 2.3 → 1.2 s. Production +160 net lines, of which the probe is +45; harness and tests +72. Plain 538, differential 541, scaling probe and fast smoke pass. Not fixed: anchor positions are exponential in nesting depth (`anchor::outward` copies x and y into both of the next level's expressions); a `with` form would be linear but `handle::linear` does not invert through `with`. Placing a meter costs O(meters) (4.8 ms at 700: per-root makers re-run the whole composition), `EN-9` |
| **EN-9** | 3 · Scaling | **Store-side scaling burn-down:** clear the store's rows in `document_bridge::scaling`, extend the probe to every user-facing store operation, and guard whole-document walks (§4) | Whole-document passes on hot store paths | Every store row flat across both axes, or listed with the reason it is accepted and the user told | **Done 2026-11-25** (§4): 27 rows removed; the probe gained 7 operations (placing an instance, definition and machine edits, a gesture commit, the agent's view, the inspector) and found 3 more scans, now fixed; a debug tripwire on `Document::nodes`/`live_nodes` inside a transaction or frame. Accepted, listed: edit plans clone the store (`scratch()`), `fire` finds listeners by type, a theme switch rechecks every token reader. Council: Opus 7/10 on part 1 (fixed) |
| **EN-10** | 3 · Scaling | **Host-side scaling:** per-composition embed/control/3D indexes, touched spatial scopes only, per-composition paint order, incremental timeline lane planning, `gas::find` & `interaction` indexes | Host whole-document scans | Every row of `document_bridge::scaling` flat across both axes (store + host); `document_scaling_time` +6 ≤ 1.2× +0 | **Done 2026-11-26 (§4).** The scaling probe runs the host: every frame passes through the bridge's panel-view resolution, `sync_document` and `prepare_spatial` in a headless world, and every row is flat but the canaries and three accepted per-event costs. `document_scaling_time` at +6 copies is within 1.13× of +0 on every per-frame operation (structural preview 0.024 → 0.027 ms, structural edit 0.027 → 0.030 ms). Accepted, measured: an edit plan copies the store (3.6 → 26 ms at +6), a click finds listeners by type, a theme switch rechecks every colour-token reader (0.14 → 0.24 ms). |
| **EN-14** | 4 · Inspect & Vary | **First-class Node Inspectability & Provenance ("Ask the node"):** unified read-only `Store::inspect(node)` returning tree location, semantic derivation (`extends`/instance/slide/take), property provenance stack, incoming drivers (bindings, clips, machines, constraints, layouts), and outgoing consumers; expose in XML `<look id="#…" connections/>` and UI Inspector | Ad-hoc disconnected inspection helpers | Agent and UI can trace any animated/bound/derived component in one query; unit + agent-probe tests pass | **Done 2026-11-26:** `Store::inspect(node)` (`inspect.rs`) from what the store records (graph reads and dependents, producers and waiting claims, overrides, solves, previews, clusters, relations); the agent asks with `<look connections="#id"/>` (the view's `connections` field, no new protocol); the Inspector's Connections section reads it only while open. |
| **EN-18** | 3 · Scaling | **One lookup rule; clear the accepted whole-document passes** (engine spec §4.4, E12; decided with the user 2026-11-26). Write the rule down and make the code follow it: move the hand-built indexes into `ScopedIndexes`/`Key`, add one reverse-reference index, and remove every accepted per-event and per-frame pass (§4, "EN-18: plan") | The accepted list in `SCALING` (edit-plan store copy, `fire` by type, eager theme recheck, unscoped 3D entities, whole-document timeline plan, unscoped agent view pull, `exact_all()`); private indexes (`Document::root_names`/`root_types`, `Reactive::violated`, `Clusters::names`, the spatial scene's maps) as separate mechanisms | Every probe row flat at +6 copies within 1.2× of +0 with **no accepted rows** but save and the canaries; new rows for a click, selection, SVG export, a theme switch and inspecting an instance part; unscoped `nodes_of_type`/`nodes_with` callers each scoped or on §4.4's named list, as a table in the plan (each caller scoped by §4.4 kinds 1–3 or listed with a reason; no new kind of index, anything needing one goes to the user; council 2026-11-29); the spatial scene's `Option` scope and root keys collapse to `NodeId` (no loose scope since step 5). Exception: the agent's whole-document view pull stays until `EN-19`. | **Done 2026-11-30.** Steps 1–5, the audit (§4 step 1), the probe rows and the spatial keys done 2026-11-29; the reverse-reference index built (the user, 2026-11-29); the edit-plan rows accepted with `EN-18b`'s numbers, 1.5 / 10.5 ms at +0 / +6 (`83dfd34d`). 3D entities only for shown compositions moved to a host item beside `EN-11` (the user, 2026-11-30): microseconds per entity today, and the probe does not need it |
| **EN-18b** | 3 · Scaling | **Edit plans compute only what they read** (user, 2026-11-28): `scratch()` stops waking every cell; the planner reads through pull on ask, as `current` and views do. Then measure the copy, and only if it still grows, a cheaper copy (shared structure, or the live store rolled back) | `scratch()`'s `wake_all`; the probe's accepted `edit plan`, `place instance` and `let made` rows | Those rows flat at +6 copies within 1.2× of +0; every planning test passes; check in before +1,500 net lines | **Part 1 done 2026-11-29:** `scratch()` keeps the store's demand and rest state instead of waking every cell; a verb pulls the derived nodes it names that a resting page has not made yet, and the planner's value read goes through `current`; the owner check skips the scratch, which never decides demand. The probe's `graph.unneeded` and `graph.readers` rows are gone. **Measured:** the copy is still most of it, 2.8 ms at +0 and 23 ms at +6 (`document_scaling_time`, release), and of a 21.8 ms copy at +6 the graph (`Reactive`) is 14.3 ms and the document 4.4 ms; everything else is under 1 ms. **Structure sharing dropped (the user, 2026-11-30, after a council review: Opus 6, Sol 7, Neon 5.5, and Neon's follow-up).** Persistent maps would tax every live read, write, load and byte to speed up a copy made once per agent edit or wire release, never per frame; memory growing with the whole document is `EN-11`'s (a store holds what is loaded). **Part 2, instead: cleanups that cut live memory and the copy together**, each measured (`document_scaling_time`, `load_demo_time`, `playback_time`, `instance_cost::memory_per_meter`): (1) no repeated copies (`<place>`/`<make-component>` run on the planner's scratch; `<circuit>` hands its scratch to `wire_between`); (2) `scratch()` skips what a plan never uses, each checked; (3) `changed_at` deleted (written, never read); (4) `ScopedIndexes`' duplicate virtual indexes deleted; (5) `Slot::Bound(Arc<Expr>)`, `Value::Record` behind an `Arc`; (6) the graph's per-entry collections compacted (`dependents`, `cells_by_key`, `cell_keys`, `BoundNode`); (7) a small `OrderKey` inline; (8) why `cells_by_key` holds 23,000 entries. Then the remaining plan rows are accepted with their new numbers. `Leaf` to 16 bytes last, measured (the user asked for all three of Neon's tiers, 2026-11-30). **Progress (2026-11-30), release, `/tmp`-free numbers in the commits:** baseline memory 65.0 KiB/meter, edit plan 2.48 / 19.5 ms at +0 / +6, demo load 57.8 ms, playback step 0.84 ms. Done: (1) repeated copies (`8ce100d2`); (3) `changed_at`; (4) the global virtual indexes, replaced by a count per kind so the unscoped lookups walk the roots only when derived nodes of that kind exist, lazily (`check_invariants` checks the counts); (5) `Slot::Bound(Arc<Expr>)`, `Value::Record` fields behind an `Arc` (`Value` 48 → 32 bytes, `Slot` 56 → 32, `Expr` 56 → 48), and the graph shares the slot's expression instead of copying it. Now 56.6 KiB/meter, edit plan 2.28 / 18.1 ms, load 54.7 ms, playback 0.84 ms. Declined, measured: (2) skipping fields in `scratch()` (about 0.1 ms; a plan may need them); `root_of`'s expanded entries (it is also the set of live expanded ids). **Then (2026-11-30, second session):** (6) `SmallSet`, a sorted vector sized to its contents that spills to a `BTreeSet` past 32, for `dependents`, a binding's `deps` and `tracked`, `cells_by_key` and `cell_keys` (`dc69237f`): 56.6 → 49.6 KiB/meter, edit plan at +6 18.1 → 16.3 ms. The derived makers were an anchor's `wx`/`wy`/`wrot`: `outward` carried the anchor's literal origin and +x through every level (`sy·0`, `sx·1`), and `wrot` rebuilt both chains to subtract them; `bin` now folds `x·1`, `x+0`, `x−0`, `x/1`, `x·0`, and `wrot` is `atan2` of the +x direction carried through rotation and scale only; the makers' reader sets are `SmallSet`s (`0c2a03c2`): 49.6 → 38.1 KiB/meter, placing a meter 4.9 → 2.6 ms. (8) `cells_by_key`'s 23,000 keys: an `@name` lookup recorded every ancestor scope's let names and liveness, and an argument's declared-type check every definition child's name, 60 to over 100 keys per reader. A new key, `Names(parent)`, touched when a live child's `Name` changes (at the top level, only a `let`'s), is noted once per scope by `Tree::lets_named`/`children_named`, which read names quietly (`d890ed84`; two tests that fail without it): reverse entries at +6 254,000 → 72,000, edit plan at +6 16.1 → 10.5 ms, at +0 2.0 → 1.5 ms, demo load 54.1 → 50.8 ms. **Now 38.1 KiB/meter (from 65.0), edit plan 1.5 / 10.5 ms at +0 / +6 (from 2.48 / 19.5), demo load 50.8 ms (from 57.8), playback 0.81 ms.** Declined, measured: (7) `OrderKey` inline (no change in memory or time: derived nodes hold no key allocation that shows); `PerRootMakers` values behind an `Arc` (edit plan 10.5 → 10.4 ms, noise); `BoundNode` further (2.5 KiB/meter after `SmallSet`). Not done, the user's call: `Leaf` to 16 bytes (about 2 KiB/meter estimated, 5%; `LeafPath::field` as an interned id touches ~150 sites in four crates, and ordering leaves by intern id instead of name makes every leaf-keyed map's order depend on interning order, which for arguments is runtime order). What the +6 edit plan still spends (a `sample` profile): allocation, and `Value::clone` copying the graph's `resolved` map, whose `Str`/`Enum` hold a `String`; `Arc<str>` there would touch ~780 sites and is not in Neon's list. **Done 2026-11-30:** the rows accepted with these numbers (`83dfd34d`). Planning on the live store and rolling back by undo was proposed and dropped after council (`notes/live-plan-rollback.md`, all three 3/10); the plain-verb journal path noted there is the option after `EN-11` |
| **EN-19** | 4 · Inspect & Vary | **The agent moves through the document** (engine spec §5, user 2026-11-26): the first read is the document's index (roots by name and type, counts, the library, what is shown), not the whole tree; `<look scope="#page" depth="…"/>` opens a page or component, beside `<look expand>` and `<look connections>`; the manifest tells the model how to browse. A look pulls only what it covers | The agent's whole-document first read (`agent.ts`, the full tree plus the model view every request) | The first read's size and cost independent of hidden pages (a probe row); agent probes still pass on the demo; the agent reaches a hidden page's node through looks alone | **Done 2026-11-30 (`854fac44`, `59f18c42`):** the first read is the index (`Store::index_view`, `view::render_index`: one line per root with type, name and child count, which are shown, the library's definitions and theme tokens by name; pulls nothing), then the shown pages and the selection's page in full, then those pages' netlists; `<look scope="#id" depth="n"/>` opens anything else, pulling only that page. On the demo the first read went from ~317,000 characters (tree 254,000, model view 63,000) to ~6,400 (index 3,200 plus a median page); the app's first message was 4,431. Probe row `agent first read`: flat with one big page, one line per added root (accepted: the index is the roots; `EN-11` serves it from the manifest). Fixture agent probes and the smoke pass. Live agent probes (Codex, 2026-11-30, `.agents/probe/2026-12-01T06-34-47`): an edit on the shown page applied first try; "on the kepler page, make the orbiting planet red" sent `<look scope="#CC"/>` then `<set id="#CO" fill.color=…/>` (a hidden page's node reached through looks alone); a question about the oscillator page opened it and answered without an edit. Claude's calls first failed on an expired sign-in, which the bridge now reports (`AF-28`); after signing in, the same three prompts passed with Claude Opus 5.5 too (`.agents/probe/2026-12-01T06-40-11`). From vision 04 as well: the index carries the playhead (`time=`), and the prompt says the most recent view of a node is current |
| **EN-21** | 4 · Inspect & Vary | **Entities panel and agent/UI parity** (user, 2026-11-29): an Entities panel in the left sidebar beside Layers and Library, read from `EN-19`'s index: every entity with its definition, the pages picturing it (show in page), a marker for one pictured nowhere, awake or asleep; selecting one shows its inputs, ports and live values, wires, machine state, accumulators, traces and queries (from `inspect` and `machine_view`, read only while open). Edits: rename, set inputs (values or formulas), add inputs, open its machines, connect ports, place another picture on the current page, reset accumulators, delete it with its pictures and wires in one transaction. Parity: a checklist in this plan (not UI) of every verb of the agent's edit language beside the UI path that does the same; the rows with none today (unpictured entities, another picture of an entity, wires across pages, geometric constraints, document variables, accumulators/traces/queries, signal-driven machines, repeats and `when`, embeds and context rules) get a UI path over time: entity verbs in the panel, a constraint tool on the canvas, a document-variables section in the Document panel | — | The panel lists and edits every entity of the demo without the agent; the parity checklist written, each row with a UI path or a planned one | **Done 2026-12-02** (exit met: every entity of the demo listed and edited without the agent; the checklist written). **Part 1 done 2026-11-30 (`723cebd6`):** the panel in the strip (`layers entities model narratives library`), every entity under the model root with its definition, one chip per picturing page (show in page), marks for pictured nowhere and asleep (`Store::entity_awake`); choosing one selects it for the Inspector. **Part 2 done 2026-11-30 (`c47474d0`):** the details live in the Inspector, not a second copy in the panel (layers-panel.md phase 4, "the entity in the Inspector"): beside its inputs (values or formulas, wiring) and state, an entity shows its Outputs (live value, what each feeds), Wires in, and, selected from the panel, Pictured in (a chip per page). The Layers panel also gained double-click/F2 rename, merged range selection and no text selection on shift-click (`f70a1b2f`, `a86d2e33`). **Part 3 done 2026-12-02:** the Inspector's Over time list (an entity's accumulators, traces and queries, live, with Reset: session state, no undo step; `Store::state_nodes`, `reset_state`); the edits: rename (Entities panel, double-click or F2), add an input to the definition, Connect… (ports on the same pages, outputs first; `author::port_candidates`), Picture on <page> (`compose::picture_ops`), Delete with pictures and wires (`author::delete_entity_ops`); inputs and machines already had paths (fields; Edit states…). The demo had no entity with state, so a gallery page **Pulses** (pulsed `std:laser`, delayed `std:fiber`, dial, and a new `std:energy` meter integrating power) shows them; edits wire placed parts by port name (`$laser.out`). Fixed on the way: `author::connect` accepted two outputs; a wired input showed its argument, not its signal. The parity checklist is §4 above. **Left:** the checklist's planned paths, each its own task |
| **EN-20** | 4 · Inspect & Vary | **Composition time** (decided with the user 2026-11-26), in two parts (council 2026-11-29): **engine** (two clocks per composition, clips owned by a composition, schema bump, `Store::time` deleted as the single playhead) then **UI** (the bar explanations, run-mode wording, time state, the agent's view). Before code, decide with the user which playhead an entity follows when two pages at different playheads picture it (2026-12-06: the long-term answer is [`notes/setups-lines-and-runs.md`](notes/setups-lines-and-runs.md), memory belongs to runs; that note proposes an interim rule, clips keying an entity's inputs from one page only, for the user to confirm). every composition keeps **two clocks**, its **playhead** (authored time: `t`, playing, rate, loop; scrubbable; clips sampled at it) and its **live time** (free-running: simulations, machines, traces, accumulators; only moves forward), both driven by the session's master clock and both paused while hidden unless the run mode is Always. Clips belong to a composition (children of it or of its timeline; schema bump), and a clip follows its home composition's playhead. User-facing: the timeline follows the focused composition (named; its clips and machines; its transport); run-mode wording says what hidden does to time; restart a composition's live time; its time state visible (tab or timeline header); each clip bar says why it is not playing (refused: its target is bound; waiting: a machine or layout drives it, from `time_errors` and the graph's waiting claims); auto-keyframe on a bound leaf offers the formula's input or says why not; the agent's view shows each composition's playhead and whether its clock runs. Recording live motion into a clip is a later key of its own. Time remapping on embeds (offset, rate) waits for `EN-16`, since two embeds at two times need two sets of values | The one document-wide playhead (`Store::time`/`set_time`, the session clock as the only clock clips read); the whole-document timeline plan | A hidden composition's clips resume where they left off; two compositions play at different playheads; every refused or waiting clip says why on its bar; timeline and machine probes pass | **Done 2026-12-06** (§4 "EN-20: engine part"): clips in their page's timeline (schema 21), a clock per page, each clip at its page's playhead, a hidden page's playhead holds, embeds play in step until `EN-16`, the user's stopgap (an entity keyed from one page); the UI part (whose playhead, run-mode hints, why a clip does not drive its property, `playing` in the index). Left: restarting a page's live time, auto-keyframe offering a bound leaf's input |
| **EN-15** | 4 · Inspect & Vary | **Small Discrete Variation Layer (~350–500 lines) + Shared-property Machine States:** finite `Ordered`/`Unordered` axes (stable IDs + tombstones), values & `hidden` only, finite-set resolution/arrows/provenance, bubbling ops (`drag`, `widen`, `narrow`, `split`, `reset`); migrate `machine.rs` poses onto unordered local state patches so cyclic/partial-sharing machines work end-to-end | Legacy per-state channel-value storage in `machine.rs`; historical toy crate `src/iron_patch` | Cyclic 3-state triangle machine (`{A, B}` colour + `{B, C}` position) + smooth arrow transitions + bubbling ops + `plot-view.txt` pass; discrete variation core ≤ ~500 lines | **Done 2026-12-06** (§4) |
| **EN-22** | 4 · Inspect & Vary | **Promotion, part 1: timeline clips become a component's behaviour** ([`notes/promotion-to-behaviour.md`](notes/promotion-to-behaviour.md), the user 2026-11-29, council-reviewed): select clips animating one instance and "make it a behaviour": a new machine with a named state port on its component, states at the stops, transitions with the keyed motion as tweens on progress, the clips replaced by keys on the state argument, in one transaction; the property split, "make it an input" and a blast-radius preview; `<promote>` for the agent. Bounded as the note's §7 says | — | Promoting a clip and playing the timeline draw the same at every key boundary, forwards and backwards; undo is one step; the preview refuses a promotion that would break clips elsewhere; about 550–850 production lines, check in before 1,500 | **Done 2026-12-06** (§4) |
| **EN-16** | 4 · Inspect & Vary | **Decks, Takes, Ghosts & Narrative Arrows** (2026-12-06: to be respecified from [`notes/setups-lines-and-runs.md`](notes/setups-lines-and-runs.md) before work starts: slides and takes are setups and changes, ghosts are two runs)**:** ordered document axes (`slide`, `take`, narrative joints), `@slide`/`@take` readable by `when` for structural/topological changes, `<place … at="take=2" clock="…"/>` with isolated simulation state for ghosts/chaos comparisons (a second simulation state, the postmortem's pattern: check in with the user before building ghosts; slides and takes first, council 2026-11-29), Inspector & State Graph bubbling/provenance UI | Narrative extent special-cases | Slide deck (`[B, ∞)` vs `{C}` + `when` schematic branch), pendulum take+ghost race on shared clock, chaos comparison, and bubbling UX checks pass | Open |
| **EN-11** | 5 · Storage | **Chunked snapshots & point loading:** revise `specs/patch-storage.md` for the grounded engine (cut premature Postgres index tables), implement content-addressed chunks, Merkle manifests, partial loading; the agent's looks (`EN-19`) load only the chunks they cover, and its index read is served from the manifest, so a large document is never wholly in memory (engine spec §5). Shared roots (palette, library, timeline, narratives, model wires) are always awake, so always loaded: keep them small (council 2026-11-29). Host item, moved here from `EN-18` (the user, 2026-11-30): a Bevy entity only for the 3D nodes of shown compositions (`materialize.rs` makes one for every 3D node; the selection reflection and `sync_view_images` pass over them) | Whole-scope snapshot requirement for large scopes | `patch-storage.md` exits met | Open |

---

## 3. Checkpoints

| When | Decision / Gate |
|---|---|
| End of `EN-12` | Confirm net-negative LOC, solver-free undo/redo/replay/load, strict `gesture_in_progress()`, and recorded-read `TemplateCache`. |
| End of `EN-13` | Confirm `Docs::copies` is completely deleted, net LOC dropped significantly, and read performance matches `views_spike` expectations. |
| End of `EN-7` | **Cohesive Engine milestone:** `regraph`, `Docs::copies`, and all legacy hand refresh rules are gone. |
| End of `EN-8c` | **Met 2026-11-24** (production −22 lines across `EN-8c.0` + `EN-8c`; +34 with the council round's fixes, of which the test-only demand check is +67). **One demand notion:** `unneeded`, `necessity`, `relax`, `exact()` and `ROOTED` are gone, owner-level demand is the only answer to "is this cell needed", and `EN-8c.0` + `EN-8c` together are net negative. If not, stop and re-plan with the user before `EN-17`/`EN-9`. |
| End of `EN-10` | **Zero-Slope Scaling milestone:** all store and host scaling probes flat on both axes. |
| End of `EN-18` | Confirm the probe has no accepted rows but save and the canaries, the lookup rule is the only indexing mechanism, with the edit-plan rows accepted after `EN-18b`'s cleanups (structure sharing dropped, the user 2026-11-30). **Met 2026-11-30.** |
| End of `EN-20` | Confirm each composition's playhead and live time behave as decided, and that a clip that cannot play says why. |
| End of `EN-19` | Confirm the agent finds its way through a large document by looks, and that its first read no longer grows with the document. |
| End of `EN-14` | Confirm `inspect(node)` / `<look connections/>` makes derivations, animations, bindings, and consumers legible in one query. |
| End of `EN-15` | Confirm discrete variation core stays small (~350–500 lines) and delivers cyclic shared-property machines cleanly before building decks/takes in `EN-16`. |

Every checkpoint records the phase's **measured** net lines (`git diff --shortstat` over `src`) and any performance numbers it promised, in its §2 row. A checkpoint that is missed says so in the row; it is not marked as met.

---

## 4. Immediate Next Steps (`EN-22`, `EN-15` and `EN-20` done; `EN-21`, `EN-14`, `EN-18`, `EN-19` done)

### EN-11: the host item done (2026-12-06)

A Bevy entity only for the 3D nodes of shown compositions (moved here from `EN-18`):
`materialize::Modes` gains `shown_3d`, the 3D compositions shown directly or through an
embed on a shown page (`Store::pages_shown_from`), decided each frame with the Live
set; `wants_entity` asks it, so `sync_live` despawns a hidden 3D composition's entities
and spawns them again when it is shown. Observing everything keeps every 3D node's
entity, as before. Checked by screenshot: Main's embedded assembly and the Assembly tab
draw as before. Fixed with it: the scaling probe's machine pose (now a patch, `EN-15`)
and `index_view` finding each page's clock once, not once a line (the probe's
`agent first read` row had started to grow).

### EN-22: done (2026-12-06)

Promotion, part 1 (`notes/promotion-to-behaviour.md` §7 P1): clips on a page that
animate one instance's parts become a machine on its component, in one transaction of
ordinary ops (`promote.rs`, 346 lines with its helpers; `machine::new_machine_ops`
factored out of "Add state").

- **The plan** (`promote::plan`): each clip's target must be a picture's (or the
  instance's) copy of one of the component's own template parts, holding a constant.
  Stops: the first and last keys, or `at` times; a state per stop (`start`/`end`,
  `stop_1`…, or named). A channel per property, resting at the first stop's value, the
  template part bound to it; a `{state}` patch per later state with what differs; a
  transition per leg (`ms` the leg's length, linear) whose tweens are the keyed
  motion placed on progress (`start = (t_a − T_i)/D`, the left key's easing; words and
  held keys a zero-length tween at the key). The clips are deleted and one clip keys
  the new state input at each leg's start, its `span` the leg (machines.md §4.2).
- **Refused, with the reason:** a key inside a leg ("add a stop there"), motion
  across a stop, a part inside a nested instance, a bound leaf, a name already an
  input, and any other clip on the same parts of any instance (it would stop
  playing). Other instances that would start in a different look are named
  (`changes`), not refused.
- **Make it an input:** `inputs` names clips whose final value becomes an input of
  the component (default that value); every state showing it reads the input.
- **The agent:** `<promote entity clips machine states at inputs/>` in `<edit>`,
  answered with `<promoted definition machine states clip changes/>`; the manifest's
  machines topic says how.
- **The UI:** a wand on each timeline object row that is an instance's part opens
  "Make … a behaviour": the input's name, the states, the stops, the clips to include
  (checkboxes), and the engine's dry run (what it adds, or why not; which other
  instances change). Make behaviour applies it and opens the state editor on the
  component. `engine_api` `author` verb `promote` (`dry` plans only); timeline rows
  carry `instance`.
- Tests: `tests/promote.rs` (the same picture at nine times forwards and backwards,
  undo in one step; a key inside a leg asks for a stop and three stops make three
  states; a clip on another page's instance refuses it; an input). Driver script
  `promote.txt`.
- **Not done:** promoting into an existing machine; several instances at once (§6);
  relative motion; slides and narrative steps (P2, with `EN-16`).

### EN-15: done (2026-12-06)

Machine states take their values from **patches** (`variation.rs`, `machine.rs`;
schema 22). A `state` is only a name; a `patch` under the machine names the states it
applies in (`states="ice water"`, or `*`) and sets channel values as args. In a state a
channel takes the value of the narrowest patch naming it; among patches neither inside
the other, the later one wins (`variation::ties` lists those overlaps, and the state
editor colours them). The old per-state args are gone; `std:plot` and the manifest use
patches.

- **The core** (`variation.rs`, 152 lines with its test): `Region` (`*` or a set of
  names), `winner`, `ties`, `arrow` (patches entering and leaving). Machine glue in
  `machine.rs` is +180 net: `patches`, `setter`, `pose`, `arrow` (and the channels each
  leg moves), `write_ops`, and the operations.
- **Operations** (patches.md §3.4): an edit while pinned, or typed in the editor
  (`set_value`), goes to the patch that gives the value there, so the states sharing it
  change too, else the state's own patch; `own_value_ops` ("Only in b"),
  `widen_ops` (bubble up or push down a whole patch), `split_ops` (some values to other
  states; moving them all changes the region), `reset_value_ops` (the winning patch
  stops setting it; an empty patch goes). Renaming or deleting a state rewrites the
  regions; a patch left naming nothing goes.
- **Engine API**: `machine_author` verbs `set_value`, `own_value`, `widen`, `narrow`,
  `split`; the state view gives each state's `by` (patch, states, ties) and each pair's
  `moves`.
- **State editor**: each value set in the pinned state has a link button (accent when
  shared, the count of states, warning colour on a tie) whose menu says where it is set
  and offers Only in, Not in and Also in; other columns mark shared values.
- **Decision:** regions name states by **name**, not by node id: machines already name
  states everywhere (the state input, transitions), and an instance's copy of a machine
  resolves the same names. A rename rewrites the regions in the same transaction.
  Ordered axes (slides, takes) and tombstones wait for `EN-16`, respecified from
  `notes/setups-lines-and-runs.md`.
- Deleted: per-state channel values, and the historical `src/iron_patch` crate (3,119
  lines).
- Tests: `tests/state_patches.rs` (the triangle: `{a, b}` share a colour and `{b, c}`
  a position; each leg moves only what differs, round the cycle; edits, only-in, reset;
  widen, narrow, split; rename and delete), `variation` unit test. Suite, differential
  (`IRON_ATOMICITY=1 IRON_OWNER_CHECK=1`), smoke and `plot-view.txt` pass; the editor
  checked by screenshot.
- **Not done:** `inspect` does not yet name the patch behind a machine-driven value;
  a patch sets channel values only (a part's `hidden` goes through a channel bound to
  it).

### EN-20: engine part (2026-12-06)

Each page has its own playhead; clips belong to a page. Decided with the user
2026-12-06: the stopgap below until runs exist
([`notes/setups-lines-and-runs.md`](notes/setups-lines-and-runs.md)).

- **Clips live in their page:** composition › `timeline` › clip › key. A
  timeline is no longer a root (`may_be_root`) and goes only directly in a
  composition; a clip only in a timeline (`op::check_parent`). A clip's page is
  `time::home` (the composition holding it), so the owner index keys clips by
  that page, not by their targets' owners (`clocks::root_runtime`): a clip
  runs while its page does, whatever it animates. Schema 21.
- **One session clock per page** (`clock.page`, a ref), made on demand
  (`Store::ensure_clock(page)`). `Store::time`/`set_time`/`clock` are deleted;
  `playhead(page)`, `set_playhead(page, t)`, `clip_time(clip)`,
  `clock_of(page)`, `clips_on(page)`, `playhead_epoch()` replace them.
- **Each clip samples at its page's playhead** (`time::sample_clips` takes a
  time per clip). States keyed on the timeline use their clip's page time
  (`machine::clocked`); the player revisits them when the playhead epoch moves.
- **A page's playhead plays only while the page runs** (`advance_playheads`:
  shown, or run mode always): a hidden page's clips resume where they left
  off. Each stops at its own last clip (`clips_end(store, page)`).
- **Embeds play in step (interim, until `EN-16` maps time per embed):**
  driving a page's transport (`clock::set_on`) drives the pages it shows
  through embeds, and a moved playhead (a ruler scrub's preview included)
  carries to them (`sync_clock`). The timeline lists their clips with the
  page's (`timeline_items`, `pages_shown_from`).
- **The stopgap for entities (the user, 2026-12-06):** a node outside the
  pages (an entity's input, a model `let`) keeps one value however many pages
  show it, so the clips keying it come from one page; a second page's
  `animates` link is refused, naming the page (`op::link`).
- **Where new clips go:** a key or "draw on" on a node goes on that node's
  page; on an entity's input, the timeline's page (`timeline_view::page_for`),
  its timeline made when missing. Paste puts clips in the pasted-into page's
  timeline; `<clip in="#page">` in an edit goes in that page's timeline.
- **The transport and the API** act on the timeline's page
  (`timeline_view::page`: the focused one, else the first); `clock_read`
  reports `page`. The agent's index gives each composition's `time=`.
- **Snapping** treats a clip-driven target as moving only while its own
  page's playhead plays.
- **Tests:** `tests/playheads.rs` (two pages at their own playheads; a hidden
  page holds and resumes; an entity keyed from one page only; where a
  timeline and a clip may go); the suite (603), the differential suite with
  `IRON_ATOMICITY=1 IRON_OWNER_CHECK=1`, the scaling probe, smoke, timeline,
  pulses, fiber and snapping-motion pass. The timeline needs a page now: a
  document with only a library has no timeline view.
- **UI part (2026-12-06):** the time readout's tooltip names whose playhead
  it is; the Run menu's hints say what hiding does to the playhead and live
  parts; a clip's property row says why it does not drive its property (its
  error, such as a bound target, or "waiting: its component's states / auto
  layout drives it now"), a warning triangle with the reason as its tooltip
  (`timeline_rows` `why`); the agent's index marks a playing page
  `playing="yes"`. **Not done:** restarting a page's live time (Reset per
  entity exists in the Inspector), and auto-keyframe on a bound leaf offering
  its formula's input (the Inspector's ◇ says why it cannot key it).

### EN-21: agent/UI parity checklist (written 2026-12-02)

Every verb of the agent's edit language (`src/iron_document/src/edit.rs` `VERBS`,
node markup, the reads in `manifest.ts`) beside the UI path that does the same, so a
person can do without the agent what the agent can do. "Planned" names where a
missing path goes. Checked against the code on 2026-12-02; "to check" means a path
may exist that was not confirmed.

| Agent verb or form | UI path today | Gap and plan |
|---|---|---|
| Node markup: `rect`, `ellipse`, `path`, `text` | Tools: rect, ellipse, pen, text (`palette.tools`) | — |
| `table` (create, replace rows) | Table tool; Inspector Table section (rows, columns, presets, merge) | — |
| `empty`, `port` (in a main) | Tools: empty, port (main editing) | — |
| `group` | Cmd+G, canvas menu Group (2026-11-30) | — |
| `<wrap ids>` | Cmd+G (the same `group_ops`) | — |
| `slider`, `std:*` components (`<place def>`) | Library panel: drag a card onto a page | — |
| `<place entity>` (another picture) | Inspector "Picture on <page>" (EN-21, 2026-12-02) | Choosing a position: placed at 40, 40, then shown; drag it after |
| `composition` (a page) | "+" menu New composition | — |
| `embed` | none found | Planned: drag a page tab or a Layers composition onto a page makes an embed |
| `let` (a document variable, a named value) | none | Planned: a Document variables section in the Document panel (list, add, edit value or formula) |
| `repeat.*`, `when.is` | Inspector fields if the facet exists (Other); no way to add one | Planned: "Repeat…" and "Show when…" in the canvas menu on a group |
| `constraint` nodes (geometric) | none (the Inspector's Constraints are frame pinning, not geometric) | Planned: a constraint tool on the canvas (pick two anchors, a kind) |
| `on` (actions: click, drag, wheel) | none | Planned: an Interactions section in the Inspector (event, target, write) |
| `accumulate`, `trace`, `query` (create) | none; inspect and Reset only (EN-21) | Planned with `on`: an Over time "add" in the Inspector for a main |
| `machine`, states, transitions | "Edit states…" (machines panel) on a main or an instance with states | — |
| `clip`, keys | Timeline: auto-key, keyframes, Draw on | — |
| `token` (`palette`) | Colour picker "add token" | — |
| `narrative` blocks, `<write>`, `<rewrite>` | Narratives panel (markdown editing) | — |
| `typeset-math`, parts | none found beyond the agent (`math.txt` drives `__iron.edit`) | To check; planned: a TeX field in the Inspector for a `typeset-math` node |
| `import-svg` | Paste or drop SVG (`importSvg`) | — |
| `circuit` (parts, wires) | Schematic tools (W, R, C, L, E, I, G, P) | — |
| `context` (rules) | none | Planned last: a contexts editor; rules are data an advanced user writes rarely |
| `<set>` leaves | Inspector fields (values or `=` formulas), canvas drags | — |
| `<add>` facets | Inspector "+" (fill, stroke, effects, trim, corners) | Facets without a section (repeat, when) as above |
| `<delete>` | Delete key; entity with pictures and wires: Inspector Delete (EN-21) | — |
| `<reparent>` | Layers drag | — |
| `<link rel="connects">` (wire ports) | Canvas: drag a port onto a port; Inspector Connect… (EN-21, ports on the same pages) | Wires across pages: Connect… lists only entities sharing a page; planned: a "more" item listing the rest |
| `<link rel="figures">` / `<link-figures>` | none for plain shapes | Planned: "Picture of…" in the canvas menu on a shape (choose an entity) |
| `<link rel="animates">` | Timeline auto-key | — |
| `<unlink>` | Delete the wire or clip | — |
| `make-component` | Cmd+Alt+K, canvas menu | — |
| Definition inputs (`port_spec`) | Main: Add port / Add input; instance: Inspector "+ Input" (EN-21) | — |
| Entity rename | Entities panel double-click or F2 (EN-21); Layers rename for pictures | — |
| `<look>`, `<look connections>` (reads) | Inspector, Layers, Entities, "Why it looks and moves as it does" | — |
| `<topic>` | — (agent-only: prompt text) | — |


### EN-18: plan (written 2026-11-26)

Why: `EN-9` and `EN-10` flattened every per-frame row but accepted several per-event passes one at a time, while the user was away, and built some indexes by hand. The user wants one consistent way of avoiding whole-document passes (engine spec §4.4) and the document eventually loaded in part (`EN-11`), where any pass left becomes a full load.

1. **The rule in code.**
   - **Done (2026-11-28); corrected on reading:** `Document::root_names`/`root_types` are not private maps. They are members of `Document`'s derived indexes (with `by_type`, `by_facet`, `by_source`, `by_target`), kept by its mutators, restored by its journal and checked by `check_invariants`, so they stay. The one gap: a root renamed did not touch `Key::Roots`, so a reader asking for a name no root had yet was not told when a root took it. `renote_root` now notes it (canary in `tree.rs`).
   - `Reactive::violated` and `Clusters::names` are graph state (cached results of cells), not document indexes; they stay with the graph.
   - The spatial scene's maps (`by_root`, `shown_in`, `listed`) stay host-side, but keyed by root and updated from `Changes` only.
   - Audit the ~78 unscoped `nodes_of_type`/`nodes_with` callers: each becomes scoped (§4.4, kinds 1–3) or joins the named list with a reason. **Done 2026-11-29**: 65 sites once step 5 had removed the rest, as below.

   **Scoped (34 sites).** One new lookup, `Tree::root_of_type` (the document's roots-by-type index, `Key::Roots`), for the singleton roots; everything else uses lookups that already existed.

   | Site | When it ran | Now |
   |---|---|---|
   | `plug::port_anchors` (`Store::port_anchors`, `begin_plug`, `plug_targets`, `unplug`; the host's `hot_port`, `joint_at`) | **every pointer move** over a page, every plug-drag frame | the page's anchors (`nodes_with_in`); `unplug` asks the pages of the wire's ports and the pages picturing their entities (`port_pages`) |
   | `attachment::validate` and the snapshot before it (`run`) | **every transaction** | the roots the ops touch (`attachment::roots_touched`, before and after): a point and its control share a page or template |
   | `author::ports_of` (the pin chrome of a selected component), `edit_port` ×2, `engine_api::port_json` (inspector) | frame while a component is selected; inspector | the definition's descendants: a spec's anchors are in its template |
   | `port::validate_connection` | each connect op | `relations_to(to)` |
   | `gas::find` ×2 | every version change (host) | the cylinder by root name; the gauge in the library |
   | `standard::root_of`, `copy::top_of_type`, `composition::model_root`, `new_entity_ops`, `timeline_view::key_ops`/`new_clip_ops`, `palette::ensure_ops`/`add_ops` | paste, compose, a gesture's keys, a missing token, linking | `Tree::root_of_type` |
   | `standard::find` | each placement of a standard part | the library's children |
   | `engine_api::document_netlists`/`document_netlist`, `capture::start`, `parts::sheet_named` | requests | the roots (`compositions`, `roots_named`) |
   | `parts::next_designator`, `entity_named`, `netlist`, `make::make`, `view::render_model` ×2 | placement, agent verbs, Make component, the model view | the model root (`nodes_of_type_in`) |
   | `parts::delete_subject_ops` | delete of a part | the wires at its ports (`relations_to`) |
   | SVG export's `solve_resting` | each export | `Store::solve_resting_for(page)`: the resting units the page reaches (itself, pages it embeds, entities they picture); save keeps the whole-document solve |
   | `demo.rs` `definition` | never | deleted (dead) |

   **Through the reverse-reference index (5 sites; built 2026-11-29, the user).** `Document::refs_to`, a derived index of live nodes' constant `Ref` leaves by the node they name, kept by the facet writes (`insert_facet`, `remove_facet`, `set_leaf`, `tombstone`), journaled, rebuilt by `reindex` and checked by `check_invariants`; `Tree::refs_to(n)` notes `Key::RefsTo(n)`. Authored holders only: every site asks about authored nodes. `expand::holders_of(def)` and `expand::main_of(def)` read it.

   | Site | When it ran | Now |
   |---|---|---|
   | `timeline_view::inside_plan` | **frame**, while a transition is pinned | `main_of(pin.def)` |
   | `engine_api::machine_view` | **200 ms poll** while the state editor is open | `main_of(def)` |
   | `author::entities_of` | port_spec creates; the inspector on a main | `holders_of(def)`, entities |
   | `author::pictures_of` | the Resizable toggle | the main, and the uses figuring linked holders |
   | `copy::mains_to_instances` | paste of a main | `holders_of(def)`, linked entities |

   **Named, with a reason (26 sites).**

   | Site | Why it stays |
   |---|---|
   | `author::static_coordinates` (create control, move pivot) | asks about every copy of a control at any nesting depth (overrides, constraints, bindings through `bound_slots`, clips): a user action, kept whole until a case needs it |
   | `Store::publish_selection` (every transaction) | visits only nodes with a `selection` facet, through the facet index: its cost is the selection's readers, not the document. Scoping it further needs a change signal on that index, since an instance's expansion makes `selection` nodes without an op naming them |
   | `Store::resample`, its paused-clips branch (keyframing edits) | samples every paused clip to keep what they hold; per-clip resampling (kind 4) belongs with `EN-20`, which moves clips under their compositions |
   | `port::derived_signals` via `signal_loop` (each connect op) | an edit, not a frame; should walk from the new edge as `Tree::binding_cycles` does, with `EN-20`'s schema work |
   | `contexts::put_ops` | the agent's `<context>` verb; contexts may sit in any root and are few |
   | `has_actions`, `set_selection`'s check, `live_of_type` | O(1): the first entry of a facet index, or a one-node session type |
   | `refresh_text` | loops only when a font loads |
   | `iron_spatial::template_order` | a full scene rebuild, which is load-like |
   | `time::sample`; `Machines::advance(None)` | load and observe-all only |
   | `port::network` ×3, `expand_oracle::top_owners`, `anchor::anchors`, `check_keyed_constraints`, `constraint::usable`, `expand::drawn_repeats`, `expand::stale_overrides` | oracles and invariant checks |
   | `scaling.rs` ×4, `demo.rs` ×3 | the probe, the demo's construction, a test |

   The probe has new rows for **selection** (store and host highlights; the headless host now runs `update_highlights`), **SVG export** of the shown page and **inspecting an instance part** with an override. All are flat.
2. **Clicks and hover — done (2026-11-28).** `on.node` is deleted (schema 17; the user agreed): an action listens on its parent, so `handlers` and `hover_listeners` find actions among the `on` nodes of the clicked node's own root (`nodes_of_type_in`). Hover had the same whole-document scan on **every pointer move**, not only clicks. The probe's `fire` row is flat and a `hover` row is new.
   - **Deferred, the user's request: a doubly indexed reference system.** A `Ref` leaf (an instance's definition, an override's target, a future "listen elsewhere" action) is indexed only forwards. When a feature needs "what refers to this node" (listening on another node, `inspect`'s completeness over `Ref` leaves), build it once for every `Ref` leaf: `Document`'s derived indexes for authored nodes and `ScopedIndexes` for derived ones, noting `Key::RefsTo(n)` (engine spec §4.4). Not before a feature needs it.
3. **The accepted passes:**

   | Pass | Fix |
   |---|---|
   | `fire` finds listeners by type | the reverse-reference index |
   | A theme switch rechecks every colour-token reader | **Measured 2026-11-28 (the first diagnosis, token copies per instance, was wrong: tokens live only in the palette root).** A switch updates only awake readers; the growth is hidden pages that are always awake because **constraint clusters hold their owners in demand** (`EN-8c`): pendulum, circuit, RC charging, thermal and their twins. **Decided (user, 2026-11-28), option C:** a hidden cluster's page freezes like any other. A transaction follows what it changed through the dependency graph (resting cells included, so the cost is the change's cone); a cluster it reaches is woken, solved and recorded in that same transaction (EN-12: solved poses are saved, undo/redo/replay restore them), so saved content still never depends on the viewport. Delete `held_owners`. Fallback if fragile: B, keep only each cluster's cone awake. **Done (2026-11-28):** clusters no longer hold their owners. (1) A cluster spanning several owners holds them **together**: if one is in demand, all are, since its solve reads every operand (`decide_demand`, from an owner → tied owners index; the random partial-observation scripts found this, seed 919). (2) `solve_reached_clusters`, before `post_apply` solves: a resting owner holding a cluster wakes when the transaction names it, derives something in it, or touches an owner it reads (`OwnerIndex::readers_of`, the reverse of `read_by`; edits to `Free`, which nearly every page reads, are followed leaf by leaf to their direct readers); a resting page the transaction gives a constraint wakes too. Waking every resting page a transaction names broke seed 919 (a shown node solved against a stale operand); not understood yet, so the wake is kept to cluster pages. The pendulum page now rests. **The theme row still grows:** circuit network islands are rooted natives owned by `Free`, so pages with circuits (circuit, RC charging, thermal) stay awake. Network values are derived, not saved, so they could rest like formulas: for the user to decide |
   | Every 3D node has an entity; `render_active_shapes` and `sync_embed_cameras` pass over them every frame | entities only for shown compositions, per root, as 2D |
   | The timeline plan lists every clip and machine | **Done (2026-11-28).** The timeline lists the focused composition's clips and machine lanes, and those of the pages it embeds, transitively (`Store::timeline_items`: the owner index's `clips_by_owner`, `entities_by_owner` and `figures_of_comp`, and `EmbedTopology::shown_from`). The host sets `Store::timeline_focus` from the last view the pointer was over that shows a document page (`timeline_focus_system`). With no focus, the loose roots' (`Owner::Free`). Until `EN-20`, the one playhead's end covers the clips of every composition in demand (`clips_in_demand`) |
   | `view_current` with no scope pulls every page | **Done (`EN-19`, `854fac44`):** the agent reads the index (`Store::index_view`, no pulls) and scoped views only; nothing calls an unscoped view per request |
   | `current`'s `exact_all()` fallback | **done:** `exact_all` and `settle_live`'s same fallback (wake every cell after four rounds of reads reaching further) are deleted. No test in either suite reached them. **Done (user, 2026-11-28):** four rounds stay (`CATCH_UP_ROUNDS`; four unpredicted cross-page hops are plenty). Running out counts in `Store::catch_up_overruns`, and the host logs a warning; nothing wakes the whole document. Test `reactivity::a_long_chain_of_resting_pages_is_current_when_read` |
   | Edit plans copy the store (3.6 → 26 ms at +6) | **Moved to `EN-18b` (user, 2026-11-28).** The copy is the smaller cost: `scratch()` then wakes every cell so the planner can read anything. The fix is a plan that computes only what it reads, as views do (`current`, pull on ask); a cheaper copy (shared structure, or the live store rolled back) only after that, and only if still measured. Check in before +1,500 lines |
4. **Probe rows:** a click (`fire`), selection, SVG export of a shown page, a theme switch, and `inspect` of an instance part with an override. Save stays a canary until `EN-11`. **Done 2026-11-29** (selection, SVG export and instance part added; all flat).
5. **One sleep policy, no `Free` (decided with the user, 2026-11-29).** Done now, inside `EN-18`: its exit depends on it (the theme row), and `EN-20` (composition time, clocks per unit) and `EN-19` (the agent's index of pages and entities) build on it. The rules, for everything:
   1. **Units are pages (compositions) and entities.** Every entity is a unit, pictured or not. **Shared definitions** (the palette, the library, document variables) are not units: always available, and they may never read a page (checked, as a definition's formulas may already read only its own nodes).
   2. **A unit is awake** if a shown page shows it (a page on screen; an entity a shown page pictures), or an awake computation reads from it. A read of something asleep by a view, the agent, the inspector or a host command wakes it for that read (pull on read).
   3. **A computation** (formula, constraint, circuit network, state machine) **is awake if any unit it writes into is awake**; its reads then wake their sources by rule 2. Edits produce saved results: an edit wakes what it changes and the units whose computations it reaches, so constraint poses are solved inside the edit, then everything sleeps again.

   What changes:
   - **`Owner` becomes a unit tag in its own module** (`demand.rs`, out of `clocks.rs`, which keeps time only; renamed from `Owner` to avoid `engine::owners::Owners`, the template cache). `Owner::Free` is deleted, with its special cases in the owner index and demand.
   - **No shape outside a page.** The registry lists the types that may be a top-level root (composition, model, library, palette, timeline, session, narrative); any other created without a parent is refused by the store, whatever sends it (agent, paste, tools). An `<edit>`'s top-level node needs `in=` naming a page or something in one, else it is refused with "say which page it goes in"; the manifest says so. `nest::loose_roots`, the viewer's loose drawing and picking's loose paths are deleted; tests that build shapes at the root wrap them in a page. Schema bump.
   - **Deleted special cases from today:** the multi-page cluster groups (`cluster_groups`, rule 3), `Free` edits followed leaf by leaf, network islands' rooted handling.
   - **Follow-on (recorded, not now):** each definition's templates as explicit library compositions, so a template's 2D or 3D context is stated rather than implied by the page its picture is placed in (the user, 2026-11-29).

   Exit: the theme row flat with no accepted reason; the long partial-observation run passes (seed 634's known failure aside); every page, entity and wire of a hidden page sleeps.

   **Done 2026-11-29.**
   - **No shapes outside a page:** `TypeSpec::may_be_root` (composition, model, library, palette, timeline, session, narrative, let); the store refuses any other root (`op::check_parent`), the planner refuses a top-level node without `in=` (a definition is told to go in a library), the manifest says so, and `serial::load` refuses such a file (schema 18). A copy fragment's document is loaded with `serial::load_fragment`, which allows roots; fragments made in a scratch store (`table::fragment`, the SVG import) lay their content out in a scratch page and `copy::lift` puts it at the fragment's root. Deleted: the viewer's loose drawing (`PanelView::loose`, `nest::loose_roots`, `Home::Loose`, now `Home::Outside`, drawn by no panel; `DocumentChanges::roots`) and the spatial scene's loose scope. The demo's pendulum is made in its page. About 160 tests moved into pages (`tests/page.rs`).
   - **Units:** `Owner` moved to `demand.rs` as `Unit { Composition, Entity, Shared }`; every entity is a unit; a native that writes nothing belongs to what it reads, so multi-page clusters tie their pages through their watchers. Deleted: `cluster_groups`, `cluster_ties`, the `held` seeds of `compute_active`, `cell_reader_nodes` and rooted islands' always-free case.
   - **Kept, deviating from the plan:** shared nodes are not forbidden from reading pages; they are awake, so what they read is, clock included (rule 2; the user confirmed 2026-11-29: a document variable reading a hidden page keeps it awake).
   - **Hidden constraints solve on wake, not in the edit (the user's option 2a, 2026-11-29).** Rounds 1–4 of the council kept finding paths by which an edit reaches a hidden page's cluster that a prediction at edit time missed (through document variables, deleted or moved nodes, relay pages, one solve feeding another, rewired readers, constraints switched on or off). Each fix added code and the next round found another kind of path. Now a hidden page's clusters solve when it wakes (shown, or read by something awake), and `Store::solve_resting` solves every resting page holding one before a save or an SVG export; `save` writes the live poses it holds. Deleted: `solve_reached_clusters`, the transaction cone, `OwnerIndex::readers_of`/`reached_from`, `held_owners`, `Reactive::readers_of_node`/`cell_writes`/`edge_changed`. The council's ten reach reproductions are kept as tests of the saved file (`constraints::saved_pose`). Trade-offs, accepted: a hidden page's solve starts from its last pose, so it can differ from one an observed store solved step by step, and undo of an edit does not carry the hidden page's solve; with documents served from the cloud and loaded in part (`EN-11`), a page nobody opens keeps its last solved pose.
   - **Other council fixes kept (rounds 2–4):** a picture of a nested entity wakes its outermost entity (`compute_active`, `timeline_items`), and an entity changing unit remakes the clock decision; the library's steppers are not indexed (`root_runtime`); a native writing a shared node and a unit counts both (`OwnerIndex::cell_units`; only a watcher drops shared); `solve_resting` wakes the resting cells a page reads with it (`Reactive::wake_held`), so a hidden page relaying a value is current; paste orders made roots before pasted ones.
   - **Accepted:** cluster watchers stay rooted: live-solve work on a hidden page whose operand moves outside a transaction (a host signal, a clip with shown and hidden targets, a library context edit). Saved poses are right either way.
   - **3D passes scoped (2026-11-29):** the outline pass reads the highlights (`render_active_shapes`), and the default framing of a 3D view walks its own composition's nodes (`sync_embed_cameras`), not every 3D entity. Remaining host item, recorded: every node still has a Bevy entity whether or not its page is shown (`materialize`); the highlight reflection (`selection_reflect_system`, per selection change) and `sync_view_images`' change check (per frame, cheap) still pass over 3D entities. Creating entities only for shown compositions is a larger host change, not needed for `EN-18`'s probe.
   - **Known:** asking a resting page from outside (`Store::resolved` after a pull) updates its operands but does not re-solve its clusters, so it can show an unsolved pose until shown (Opus, round 2). Saved content is unaffected.
   - **Behaviour change:** an entity no shown page pictures has a paused clock (its machines, accumulators and traces hold) unless something awake reads it (`reactivity::an_entity_sleeps_unless_a_shown_page_pictures_it`).


#### EN-18 in iron_engine · 23 December 2026

[Hidden-page measurements and guards](../benchmarks/render/hidden-pages.md).
Visible Tour marks follow their own reads. Pulling sleeping inputs through
a layout, repeat or constraint does not start the hidden page's clock.
Layers and Inspector read diagnostics by displayed row. The current rules in
`demand.rs` supersede the early restrictions above. A shared variable reading
a page keeps that page awake, just like a shown page reading it.
The [follow-up audit](../benchmarks/render/hidden-pages.md#follow-up-audit-of-iron_engine)
covers the dock, SDK, saving, presence and every side panel. A model hidden
before its first request now waits for demand. A one-shot model read follows
upstream requests without starting a clock. Hiding the last 3D page drops
its drawing, closing its tab releases no further measured GPU bytes.
The graph stays loaded. Next measure snapshot and compaction work separately
under [large documents](specs/large-documents.md).

### EN-14: done (2026-11-26)

1. **`Store::inspect(node)`** (`inspect.rs`) answers, for any live node (authored or an instance part):
   - **where it is:** its parents out to its page;
   - **what it derives from:** for an instance part, the part, its owner and the owner's definition (a `use` follows its `figures` relation to the entity), out through each instance; an instance names its definition; a template node names its definition;
   - **why each leaf has its value:** the layers it is read through, weakest first, in `graph::read_with`'s order (default, template, override, authored, solved, producer, binding, live solve, preview), the last one winning. Leaves at their default are left out, and so is the name;
   - **what drives it:** what its bindings read, the producer driving each leaf (a layout names the parent), producers waiting on a leaf, its constraint clusters, its parent's layout, and the document's relations pointing at it (the session's own, such as `selects`, are left out);
   - **what it drives:** every binding and engine computation (network, layout, pins, repeat, constraints) that reads one of its leaves, and the relations it holds.

   Everything comes from what the store already records, so nothing that affects the node can be missing. It reads the store as it is, so callers pull first.
2. **The agent:**
   - it asks with `<look connections="#id …"/>` (`reply.rs`; `agent.ts` counts it as a look, so it shares `MAX_LOOKS`);
   - the answer comes back through the existing view call's `connections` field (`ViewQuery`), rendered as `<connections>` after the view (`inspect::render`), so the protocol is unchanged. `view_current` pulls the nodes asked about;
   - the manifest's VIEW section describes the verb.
3. **The Inspector:** a Connections section (`ConnectionsSection.svelte`), collapsed by default, reads the `connections` command (`engine_api::document_connections`) only while it is open, for a single selection.
4. **Tests:** `tests/inspect.rs` covers a binding (both ends), an instance part with an override, a layout and the agent's rendering through the view; `time::an_animated_node_names_its_clip` covers a clip. The fast smoke passes, and the section was checked in the app on the demo's bound `shadow`. The scaling probe's `inspect` row asks for the connections too.

Not done: a machine-driven leaf names the instance, but not the machine or its transition's progress; leaves are walked by the facets the node holds, so a producer writing a leaf of a facet the node lacks would be missed (none is known to); and `inspect` lists no discrete variation patches or slide/take coordinates yet (`EN-15` adds them), and it does not say which later slides or states shadow an edit (patches.md §5, question 2), because those patches do not exist yet.

### EN-10: part 2, done (2026-11-26)

1. **A template's structure edit rebuilds only that template** in the spatial scene (`Scene::rebuild_root` builds templates as it builds compositions), and the references showing it follow its union through `settle`. The host reference now edits a template that another template references (`host_reference_follows_derived_structure`); taking the template rebuild out fails it.
2. **Embed bookkeeping is indexed:** `shown_in` (what each root shows) and `listed` (which `shown_by` and `camera_embeds` lists each embed is in), so a root's rebuild clears only its own embeds, not every list.
3. **Roots by name and by type** (`Document::root_names`, `root_types`; `Tree::roots_named`, `roots_except`), kept by `place`, `unplace` and the name facet's writes, put back on rollback, and checked by `check_invariants` (the journal's random rollback test found a write path the first version missed). They answer, without a pass over the roots:
   - a panel naming its page (`panel_views::resolve`); a panel with no page keeps the first 2D composition while it stays one;
   - the session pages (Latency, Library, the timeline), which replaces part 1's remembered ids;
   - the loose roots the viewer draws and the spatial scene indexes (`nest::loose_roots`, `scene::loose_roots`), every frame.
4. **The headless host resolves panel views** (`resolve_panel_views`), with a viewer that names its page, so the probe measures it; putting the old pass back fails 27 rows.
5. **Measured the exit** (`document_scaling_time`, release, +0 and +6 copies, 3,728 and 20,426 live nodes): idle, drag, constant edit and playing unchanged; structural preview 1.13×, structural edit 1.11×.
6. `instance_cost::memory_by_part` builds only without `differential` (its `Store` is the facade there).

**Judgment calls (no user available):**
- **Edit plans keep their copy of the store.** Planning on the live store and putting it back (apply into a history of its own, undo, then drop the tombstones and restore the id counters and version) is sound for the document, but every plan would then pass through live motion, layout glides, an open gesture and running machines; a leak there changes the user's document, where a copy's cannot. A plan costs 3.6 ms at +0 and 26 ms at +6 copies (an agent's edit, a placement). If it matters later: run the trial on the differential facade's subject only, so every planning test checks that nothing leaked.
- **`fire` and theme stay accepted:** a click finds `on` listeners by type (an `on.node` may name any node; an index by target would need maintaining on every `on` write), and a theme switch rechecks every colour-token reader, 0.24 ms at +6. Both run per user event, not per frame.
- **3D entities are not scoped to what is shown:** every 3D node has an entity (`materialize.rs`), so `render_active_shapes` and the plane corners in `sync_embed_cameras` pass over every 3D entity, hidden compositions' too. Microseconds per entity at present sizes; scoping entities to shown compositions is host work for a later phase. `latency_view` now reads the name index.

### EN-10: part 1 (2026-11-25)

The scaling probe runs the host (`host_reference::headless`: the bridge's `sync_document` and `prepare_spatial` after every frame), so what the host does per operation is measured with the store's. With the host in, almost every operation grew; fixed:

1. **The timeline is planned only while a view shows it** (`Store::shows`), or before it is built. The plan lists every clip and machine of the document, so it is O(what is shown) while the timeline is on screen. Hidden, it is marked stale and planned when shown again. It is found by its remembered id, not a pass over the roots every frame. Test `a_hidden_timeline_is_planned_when_it_is_shown_again`; `timeline.txt` passes.
2. **Session pages (Library, Latency) are found by remembered id,** not a pass over the roots every frame.
3. **The paint order is deleted** (`paint_order`, `NodeMap::paint_index`). Nothing but the host reference read it, and it walked the whole document after every structural change.
4. **The spatial scene:**
   - `rebuild_root` finds a root's entries by index (`by_root`), not a pass over every entry;
   - an update clears and commits only the scopes it wrote (`touched`), not every scope.
5. **Embeds.** `nest::shown_compositions` and `embeds_under` (every frame) read the per-root scoped index of the compositions involved, not every embed in the document.
6. **Interaction state** publishes only the nodes whose state changed (`Store::publish_delta`), not every node with an `interaction` facet.
7. **The gas simulation** looks for its `cylinder` page among the shown compositions only (`Store::shown_compositions`).
8. **A select tool's reachable controls** come from the composition root's scoped index of empties.
9. **A probe operation, "template structure edit",** found a store scan: `expand::check_context` walked every binding in the document; it now walks the definition's own.

Left for part 2:
- **A template's structure changing rebuilds the whole spatial scene:** `Scene::rebuild_root` does not build templates, only `rebuild` does. An incremental attempt failed the host reference and was reverted.
- **Embed bookkeeping:** `rebuild_root` still retains over every embed (`embeds`, `shown_by`, `camera_embeds`, `shown_roots`), which is O(embeds).
- **Host passes outside the headless host:** `scene3d`, `planes`, `panel_views::resolve`, `latency_view`.
- **`document_scaling_time`'s +6 ≤ 1.2× +0 exit:** not yet measured.
- **The `EN-9` council review was cut short** (Opus rate-limited, Sol over its usage limit); run it again with `EN-10`'s.

### EN-9: what was done (2026-11-25)

How whole-document walks are kept off hot paths (decided with the user, 2026-11-25): the scaling probe, which measures what grows with the hidden document, rather than `scan_all_*` names and a `clippy::disallowed_methods` lint. Whether a call is a whole-document walk depends on its arguments (`nodes_of_type(model)` is one node, `nodes_of_type(entity)` every entity), so a name-based lint flags cheap calls and needs exemptions that churn with every refactor, and nothing in this repository runs clippy. The probe's weakness is coverage, so it now exercises every user-facing store operation. Neither catches a walk in a path no test reaches.

1. **Constraint problems by index.** `Reactive::violated` keeps the cluster natives whose last run found a constraint that does not hold; `cluster_problems_where` visits only those, and a transaction compares problem nodes before writing messages only for new ones. Held owners are recomputed only when a moved cell's node is one a cluster names (`Clusters::names`).
2. **Paste and placement scoped to what they touch.**
   - Paste:
     - copied roots are sorted by their ancestors' sibling positions;
     - connections, constraints and clips are found from relations into the copy;
     - the model and library are found by type;
     - the model's last entity is looked up only when a main is pasted.
   - A placement copies the document only when it must first make a library, model or standard definition.
3. **Host commands pull what they act on.** The agent's view (`Store::view_current`) pulls the pages it covers, then reads through `current`. The SVG export reads through `current`, and `author`/`table`/`link` pull the `#…` ids their arguments name. A scoped view writes only its own problems (`problem_notes_where`). `exact_all()` is left only as `current`'s fallback.
4. **Machine edits revisit the instances of the edited definition** (`Owners::owners_of_body`), not every entity; a derived machine part revisits its own instance. The differential reference still visits every instance, so it checks the narrowing.
5. **A clip structure edit samples the running clips;** paused ones hold. This closes the issue open since `EN-8c` round 2.
6. **Probe coverage.**
   - New operations:
     - placing an instance;
     - a definition edit and a machine edit, on a component only the shown page uses;
     - a gesture commit;
     - the agent's view;
     - the inspector.
   - An allocation tracer: `WORK_TRACE=allocations` in `scaling::trace_one_count`.
   - Each listed row says why it is accepted.
7. **A tripwire.** In debug builds (every test run), `Document::nodes`/`live_nodes`, which always visit every node, panic inside a transaction or frame unless the caller holds `work::allow_scan("why")`. None does today.

Accepted, listed in `SCALING` (superseded 2026-11-26: the user made clearing them `EN-18`):
- **Edit plans clone the whole store** (`scratch()`, every agent edit and placement); the clone, not waking it, is the cost. A clone-free planner (the real store with a rollback across the plan's transactions) is an API change across `edit.rs`, `compose.rs` and `parts.rs`.
- **`fire` finds listeners by type** (an `on.node` may name any node): O(`on` nodes) per click.
- **A theme switch rechecks every cell that reads a colour token,** hidden ones too.

Decided:
- **`NODE_BUDGET` stays per owner,** with no document cap: every runaway repeat or expansion is bounded by its owner's cap, and a document cap made one owner's result depend on unrelated owners (what `EN-13` removed).

Not covered by the probe's axes (they grow hidden pages, not the shown one):
- placing a meter costs O(meters in its composition) (per-root makers re-run the whole composition);
- anchor positions are exponential in nesting depth (`EN-17`).

---

## 5. Rules

- **One track, one set of keys (`EN-n`).** Never reuse or renumber retired keys (`EN-3`–`EN-6b`).
- **Scope-creep circuit breaker (`AGENTS.md`):** If a simplification phase reaches **+1,500 net lines** without having deleted the old mechanism it replaces, **stop immediately and check in with the user**.
- **Delete as you go.** A phase is not done until its "Deletes" column is actually gone.
- **One real consumer before generalizing.** Never generalize a new abstraction across 3+ subsystems before one concrete user-facing workflow uses it end-to-end.
- **No new op classifiers or stamps.** Until a family is converted to cells, it refreshes coarsely by touched keys in its scope.
- **Commit and push** each completed phase, updating §2 here and `roadmap.md`'s Status table (`AGENTS.md`).

---

## 6. Council reviews

### 2026-11-29: review of `EN-18` step 5 (`c616fa16`)

Members: Claude Opus 5.5 6.5/10 (first run hit a rate limit, rerun), GPT Sol 6.2 5/10, Gemini 4 Neon (user-requested third member) 6/10, all high effort. Agreed findings, all fixed (step 5's "Council round 1 fixes"): plain-text paste refused; a shared reader of a hidden page stale; shared edits followed one hop; paste into a document without a model or timeline refused; multi-unit natives never resting; nested and library entities as units; `check_demand` rejecting a legal shared read. Plan advice taken: the `EN-18` audit is a table, each caller scoped (§4.4 kinds 1–3) or listed with a reason, no new kind of index; the spatial scene's `Option` scope keys collapse in it; `view_current` is an explicit exception to `EN-18`'s exit until `EN-19`; `EN-20` splits into an engine part (two clocks, clips owned by a composition, schema) and a UI part, with recording live motion a later key and the playhead an entity follows when two pages at different playheads picture it decided with the user first; `EN-16`'s ghosts (a second simulation state) wait on a circuit-breaker check-in; `EN-11` keeps shared roots small, since they always load. Open for the user: Opus and Sol suggest `EN-19` before `EN-20`.

Round 2 (`472dee30`): Opus 7/10, Sol 6/10, Neon 7/10. Fixed (step 5's "Council round 2 fixes"): a chain from a page through a shared variable to a hidden cluster (and a deleted shared node) unsolved; a picture of a nested entity waking a unit that does not exist; library steppers running; a native writing a shared node and a unit resting; docs contradicting the code; the advice above carried into the work-order rows. Recorded, not changed: a shared read keeps the page it reads awake, clock included (rule 2; the user to confirm); rooted watchers' live-solve work on hidden pages; a resting page asked about from outside can show an unsolved pose. Two more regression tests, each failing on `472dee30`.

Round 3 (`c0b40038`): Opus 8/10 (no correctness bugs; the cone's cost recorded), Neon 7.5/10 (the same cases as Sol's), Sol 6/10 (deleted or moved shared inputs, a solve feeding the next hidden cluster, a moved nested entity's clock), fixed as step 5's "Council round 3 fixes".

Round 4 (`43733693`): Opus 6/10, Sol 6/10, Neon 6/10 (a hidden relay page; a deleted repeat item; a deleted `@name` provider; a stale cache of the units holding clusters; constraints switched on or off through a shared value). Scores stopped improving because every finding was another path the edit-time prediction missed; the user chose to stop the rounds and solve hidden clusters on wake and before a save (option 2a), deleting the prediction.

### 2026-11-26: round 2, round 1's fixes (`33082b2`)

Opus 5.5: 8.5/10, nothing to fix. Sol 6.2: no score (usage limit again).

- The fixes held: the stale timeline plan cannot collide with a real one (`end` ≥ 10), and `MACHINES` names the instance whose machine it is, nested ones included.
- **Done:** `Store::shows`, now asked on idle frames, allocates nothing and stops at the first observer. The move test is now an idle instance whose resting state moves away (`a_state_moved_to_another_definition_leaves_the_old_ones_instances`); it passes with either revisit path removed, and with both, because the machine's recorded reads of the definition also catch it (E4), so it guards the outcome. `inspect::a_relation_reads_by_its_name` covers `aligns_to`.
- **Left:** a failing `sync_themed` reopens the gate every frame (as a theme switch always has); a pinned state's channels name themselves as their driver; no test of the name facet's readers.

### 2026-11-26: review of `EN-9`, `EN-10` and `EN-14` (`21edcf3`..`9770e13`)

Opus 5.5: 7.5/10. Sol 6.2: no score (its ChatGPT usage limit was reached before it began).

- **Fixed: a hidden timeline stayed stale when shown again.** A plan skipped while hidden was marked stale only on a theme change, and the host's idle gate never let a newly shown timeline through, so a key moved while the timeline was closed kept its old bar until the next edit. Every skip now marks the plan stale (`Plan::is_stale`), and `sync_document`'s gate lets a stale, shown timeline through.
- **Not a bug: a machine part moved to another definition.** Opus read `note_machine_ops` as revisiting only the new definition's instances; but the instance's derived copy of the part goes, and `vd.removed` revisits its owner. `machines::a_transition_moved_to_another_definition_leaves_the_old_ones_instances` passes without a change and now guards it.
- **Fixed in `inspect`:** the name facet's readers and drivers show (only its `why` line is left out); a machine-driven leaf names its instance; relation kinds use their names (`aligns_to`, not `alignsto`); the manifest lists `live solve`.
- **Left:** machine and transition progress in `inspect`, leaves without a facet (both under `EN-14`'s "Not done"); `roots_named` noting only the names it found (no recording reader uses it); a panel's remembered first composition across a load; `Scene::show`'s defensive unlisting; the probe's instance-part inspect and selection/SVG rows; `renote_root`'s loop over root types (a handful).

### 2026-11-24: review of `EN-8c.0` + `EN-8c` (`f4ef731`, `569ce7d`)

| Delegate | Verdict | Score |
|---|---|---|
| Claude Opus 5.5 | A real step forward, not circling; the architecture is right, owner moves and Convert to Path still stale, coverage trimmed | 6/10 |
| GPT 6.2 Sol | `EN-8c.0` a real simplification; owner-level demand needs a correctness pass | 6/10 |

Both: keep the per-root summaries (no bugs found in them; `IRON_OWNER_CHECK` sound for what it covers). Every bug found sat where rest state is kept by transitions (an owner entering or leaving demand, a move, a pull) rather than derived, the same weakness as the classifier `EN-8c.0` replaced. So the round added a check of the rule itself (`check_demand`) rather than more reviews, and it found two more bugs of the class on its first run.

| Finding | From | Outcome |
|---|---|---|
| A rect moved out of a group that moves into the same composition in one transaction stays stale (owner change judged from the final tree) | both | Fixed: every moved subtree is placed; placed at the end of the transaction (the 1,000-seed run found it shown stale until the next advance) |
| A hidden query asks with its resting input's old value | Sol | Fixed: inputs pulled before `Queries::advance` |
| Convert to Path bakes a hidden reader's stale value into the document | both | Fixed: `Store::current` |
| Pulled and newly made cells of a hidden owner stay awake | both | Fixed: a pull rests what it woke; new and read-woken cells are placed |
| A link at a running clip resamples every clip, advancing a paused one | Sol | Fixed |
| Selection changes wake the whole document (`apply_session`'s `exact_all`) | both | Fixed: removed |
| The settle fallback leaves every owner awake (`demand_dirty` not set) | Opus | Fixed |
| A native spanning owners can be rested by a move | Opus | Fixed |
| `unneeded_may_be_behind` no longer guards anything | Opus | Deleted |
| A constraint made on a hidden page may solve from stale inputs | Opus | Not a bug: test added, passes |
| An owner made outside demand never rests; a cell woken by a new cell's read stays awake | `check_demand` | Fixed |
| An accumulator pictured only by a shown On Demand composition keeps stepping | Sol | Fixed 2026-11-25: entity clocks follow the open path |
| `differential_random` never rests random content | Opus | Fixed: content moves to and from a page that rests (what runs on time is not moved: its clock pauses by design). It found two more bugs (a move shown stale until the next advance; fixed) and the structure lag below |
| A resting page's repeat items lag its values, so the derived node set depends on what is observed (`deref` by id reads the fallback; node lists differ; a gesture commit writes to an item that went) | 1,000-seed run | Fixed 2026-11-25: pull on ask (user's decision) |

### 2026-11-25: round 2, the fixes (`ea9d466`, `24c5233`)

| Delegate | Round 1 | Round 2 |
|---|---|---|
| Claude Opus 5.5 | 6/10 | 7/10 |
| GPT 6.2 Sol | 6/10 | 6/10 |

Both: round 1's fixes are real, with no regressions; the placement step and checking the rule (not the transitions) are the right direction; production stays small. Not ready for `EN-17` until pull on ask covered every asker.

| Finding | From | Outcome |
|---|---|---|
| A transaction's wake ran after its net view delta closed: an item made and dropped is reported as both | Sol | Fixed: demand decided inside the window |
| A targeted ask (`pull_nodes`, `current`) misses items that should exist or be gone, and a rooted layout's output (it pulls a cone, which stops at the awake native) | both | Fixed: an ask pulls the whole page |
| A transaction naming an item of a resting page sees its old items (a set fails as a bad id, or succeeds on a dropped item) | Opus | Fixed: `run` pulls the pages its ops name |
| A figure that reads its entity runs it from an `on_demand` composition | both | Fixed: only open compositions seed clocks |
| A run-mode or embed change, or a publish pointing at a dropped item, is stale until the next advance | Sol | Fixed: demand decided at the end of every transaction and live settle |
| A gesture on an item that went commits through its binding's source | Sol | Not a demand bug: the observed reference commits the same |
| A genuine `Animates` edit resamples every clip | Sol | Open: `EN-9` (`resample()`) |
| The 1,000-seed script pulls every page each step, hiding lag that lasts longer | Opus | Accepted: targeted tests instead (its picks filter on each store's own tree) |
| `check_demand` skips the end of a transaction; exempts every rooted native | Opus | Fixed |
| Reconciling inside a settle nested in another's stages | Opus | Fixed: only the outermost settle reconciles |

### 2026-11-25: review of `EN-9` part 1 (`0312343`)

| Delegate | Score |
|---|---|
| Claude Opus 5.5 | 7/10 |
| GPT 6.2 Sol | not asked (usage limit) |

Opus: the constraint-problem index (same problems, same order; `violated` changes only where `extra` is written, and a native is removed in one place) and the paste rewrite (same roots, extras and drops, in the same order) match the old behaviour. The engine API commands it traced read only named nodes, their pages, or what pulled cells read.

| Finding | Outcome |
|---|---|
| A `Skeleton` view reads no leaf, so through `current` it pulled nothing and showed a resting page's old items | Fixed: `view_current` pulls the pages the view covers first; test over every fidelity, failing before |
| `top_of_type` took the lowest id, not the first in root order, with two models or libraries | Fixed: root order |
| `named_nodes` parsed any string (a table cell `"a"`) as an id | Fixed: `#…` only |
| A command reading a node its arguments don't name, on another page | Not found; left as a risk |

### 2026-11-25: review of `EN-17` (`45a09ae`)

| Delegate | Score |
|---|---|
| Claude Opus 5.5 | 8/10 |
| GPT 6.2 Sol | no score (ChatGPT usage limit reached before it reported) |

Opus: the three optimizations are correct, with no wrong output found. It checked:
- the template fast path reads only what `changed_nodes` compares or what each view's overrides hold;
- revisions only ever grow;
- the registry's ordering and bucket arithmetic, with a stress test on 8 threads;
- derived `Arc`s are compared by value.

All timings reproduced.

| Finding | Outcome |
|---|---|
| The differential reference (`full_views`) took the same template fast path as the store it checks, so a broken `changed_nodes` failed only 2 tests | Fixed: `TemplateDiffs::off` in the reference; the same mutation fails 31 |
| `memory_by_part` cannot see the registries (never freed); `memory_per_meter` reads 65.4 after another test warms them | Fixed: the probe prints paths per meter; the row says to run it alone |
| A path of one step used owner 0, so `#0/5` read back as `#5` | Fixed: a "no owner" value that is not an id; test |
| `collect_changed_nodes` lost its doc comment and `allow` | Fixed |
| The snapshot's context reads could ask non-live nodes | Fixed: live only |

Opus's registry stress test is kept (`id_registry.rs`).

### 2026-11-25: round 3, round 2's fixes (`e5584b9`)

| Delegate | Round 1 | Round 2 | Round 3 |
|---|---|---|---|
| Claude Opus 5.5 | 6/10 | 7/10 | 7/10 ("converging") |
| GPT 6.2 Sol | 6/10 | 6/10 | no score (usage limit reached mid-review; its nine reproductions were triaged) |

Opus: round 2's fixes are sound; round 3 found one rule edit with two side effects plus bookkeeping to delete, so the work is converging; ready for `EN-17` once those two are fixed. Triage by the intended use (lessons with pages, simulations, narrative, a timeline, an agent editing through edit plans), as the user asked: fix what is likely or possible; for what is rare or very rare, only check the engine does not panic (each fails on the test's own assertion).

| Finding | From | How likely | Outcome |
|---|---|---|---|
| A scrub does not move a clip on a shown `on_demand` page (clips followed the clocks) | both | Likely | Fixed: clips follow demand (`run_clips` in `sync_demand`), deleting their handling from `sync_gate` |
| An edit plan that makes a page and edits a new item fails: the plan's clone decided demand and rested hidden pages | both | Likely (agent edits) | Fixed: `scratch()` sets `planning`; demand is never decided in it |
| Reading one value of a hidden page runs every entity it pictures | Opus | Possible | Fixed: Figures followed only from open or `run = always` compositions |
| An ask inside an ask (`current` in `current`) loses the outer ask's record | Sol | Possible | Fixed: the inner one runs plainly |
| A shown `on_demand` page's trace shows no first output | Sol | Rare | Not fixed; no panic |
| Two hidden pages chained through a layout, asked through `current`, read the old layout | Sol | Rare | Not fixed; no panic |
| A tree read (not a value read) inside `current` sees a repeat's old items | Sol | Rare | Not fixed; no panic |
| A page embedded inside a hidden page's repeat, newly shown, is stale for a frame (and trips `check_demand`) | Sol | Very rare | Not fixed; no panic in release |
| An embed change leaves `check_demand` skipped for that transaction | Opus | Rare (test coverage) | Not fixed |
| A long headless session without `advance` rests new owners again every transaction (quadratic) | Opus | Rare | Not fixed |
| A refused delete of an item publishes the pull's view changes | Sol | — | Not a bug: the observed reference has the item too |

Deleted as duplicates (Opus): `sync_gate`'s own demand block (it calls `reconcile_rest`), `reconciling` (folded into `settle_depth`), `pull_missing`, the free-owner filter in `pull_owners`. Four regression tests, each failing before.
| Missing scaling rows (cross-owner read, unrelated relation edit) | both | Added |

### 2026-11-24: direction review of `EN-12`..`EN-8b` (`63a8199`)

Question: since the revert, is the engine going in a better direction, or in circles?

| Delegate | Verdict | Score |
|---|---|---|
| Claude Opus 5.5 | Sideways, leaning better; at risk of circles in `EN-8c` | 6/10 |
| GPT 6.2 Sol | Better | 6/10 |

Agreed: the "Deletes" columns are real, and the scaling probe's removed rows are genuinely flat (the test fails in both directions). The size checkpoints were missed: `iron_document/src` grew +4,715 (+10%) against the experiment's +6,904. `sync_owners` is a new hand-written op classifier, against §5. `EN-8c` should use owner-level demand rather than exact per-leaf need counts; its main risk is store code reading a resting cell and getting a stale value without an error.

Disagreed: Sol wanted a bridge cone (so one cross-owner read does not wake a whole hidden owner); Opus wanted none in the first cut. Decision: none in the first cut, plus a scaling row that would show the cost.

Verified findings (all checked against the code):

| Finding | From | Goes to |
|---|---|---|
| Auto ↔ On Demand on a shown composition does not dirty the gate, so its simulation keeps running (`lib.rs` `sync_owners` watches only `Always`) | Sol | `EN-8c.0` |
| A `Figures` link and unlink in one transaction is indexed as linked: the added-relation pass checks only that the endpoints are live; moving an entity's only figure out of a hidden composition leaves its accumulator frozen | Sol | `EN-8c.0` |
| The old owner of a reparented node is read from the post-transaction tree, so a move away from a parent deleted in the same transaction (an undo) keeps the subtree under a dead owner | Opus | `EN-8c.0` |
| A running clip gaining a target in another composition leaves `animated` and `wake.live` stale (recomputed only when `running_clips` changes) | Sol | `EN-8c.0` |
| Any relation edit resamples every clip (`sync_touched` treats `Key::Relation(s)` as clip structure): cost grows with hidden clips, and a paused hidden target moves | Sol | `EN-8c.0` |
| Editing a machine state or definition scans every entity in the document (`machines_full`) | Opus | `EN-9` |
| Definition edit at 700 meters +58% slower; memory saving well short of the spike's | Opus | `EN-17` |
| `NODE_BUDGET` per owner leaves the document total uncapped | Opus | `EN-9` (decide) |
