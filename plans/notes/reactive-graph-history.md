# The reactive graph's history, June to December 2026

**Date:** 2026-12-25. Written from git and the plans of the time, for a council asked whether Iron is converging on a good design or moving trade-offs around. Numbers are as recorded then, on different documents and builds: compare within a row, not between rows. Commits can be read with `git show`; plans at a commit with `git show <commit>:<path>`.

**The user's concern, in their words:** "This is by far not the first time I've suggested using svelte or solid's design principles, only to learn that the reactive graph was using string references, list scanning, and now I'm learning about node scanning and throwing information away issues in the current design."

**Size.** `graph.rs` is 4,641 lines, after 113 commits: 9,592 lines added and 4,951 deleted.

## In order

| When | What was done | What it recorded | What it left |
|---|---|---|---|
| Jul–early Sep | No reactive graph. Work on Bevy and Vello drawing | | |
| 18 Sep (`d4f2e37b`) | First graph, 243 lines, for sliders | | Leaves found by (node, path) in maps |
| 10–18 Oct (`5ee0b931`, `1c554ddb`, `50b36f1a`) | Clips, ports, networks and simulations write through it, as layered producers | | Rebuilt whole when structure changes |
| 9–10 Nov (`e35499fa`, [`reactivity.md`](../specs/reactivity.md)) | After reading Svelte 5's source, and Solid and Incremental: errors as values, keyed lists, state, tracked reads | Its table notes that Svelte gives each item its own sources and Solid tracks each property, and says "Iron's `graph.rs` is already this design without `bind`" | An item is one value. Structure still rebuilt whole |
| 14 Nov (`639f07ba`) | Found: a plot step that changes the number of ticks expands the whole document and rebuilds the graph | Any structural edit at 1,000 meters 161.7 ms, placing one 79.9, a constant 12.5 | |
| 15–21 Nov (`bf7d13fa` … `1f416fd1`, "reactive engine", phases 0–5) | Owners, templates, demand, change sets, layout, repeats and constraints as native cells, the old pipeline deleted | At 700 meters: place 0.62 ms, structural edit 0.35, constant 0.17 | Tests for whole-document work begin (`6be431bd`): all 19 operations then grew with a hidden document |
| 22 Nov (`7a5840ec` … `05df865c`, `EN-0` to `EN-2`) | One write channel, makers for each root | | |
| 22–23 Nov (`EN-3` to `EN-5c`) | One patch algebra for every override, preview and clock | +11,800 net lines, no feature | **Reverted** (`cc9f3800`, [post-mortem](postmortem-universal-patch-algebra.md)) |
| 23–30 Nov (`EN-7` to `EN-18`, [`handoff-engine.md`](../handoff-engine.md)) | Copies as virtual views, stamps, demand by owner, indexes for each page | 85 scaling rows flat, with exceptions kept on purpose (an edit's plan copied the store: 1.5 against 10.5 ms with six more copies). Memory a meter −27%. A definition edit first got 58% slower, then was fixed. Two "fewer lines" checkpoints missed (+3,355) | Most work no longer grows with the document. What one change costs from end to end was not counted |
| 2 Dec (`222f71b6`) | Formulas compiled to bytecode, records with shared shapes | A search in one formula had cost 28 ms, against 0.11 in Rust | |
| 7–13 Dec (`077bcbaa` … `f7bc3e82`) | Code models: algorithms move to JavaScript | | A model answers with its whole picture. Three nodes and 22 formulas for each shape |
| 18–21 Dec (`39fb63b7`, `36baae72`) | A retained renderer in place of Bevy and Vello | Reads and records again only nodes that changed | Fed by the existing set of changed nodes. A page with a 3D picture, or with changes spread over it, is still placed whole |
| 23 Dec ([`incremental-models.md`](../specs/incremental-models.md), [`model-signals.md`](../specs/model-signals.md)) | Two designs for answers that say what changed, both replaced the same day. The second had programs write straight to their shapes' leaves | Doublet 13.7 ms a frame. 1,615 bindings woken, 175 whose field changed. Leaf writes tried in Iron's store: 0.2 ms for 186, against 3.5 | Leaf writes were taken into the next plan and not built. Two list searches that grow with the square of the items were to be fixed, and were lost with the first plan |
| 23 Dec (`39977780`, `83b6b709`, `OG-1`) | The graph rewritten: cells in an array, numbered links | 1,000 formulas 2.5–3.4 → 0.87 ms. +167 lines, not −500 | Links that say *who to run* are direct. A formula still asks for each input's leaf by name, with more than four inputs through a map. Its two ends are as before |
| 23–25 Dec (`OG-2` to `OG-6`) | Models written with signals, sending what changed. Letters, lines and buffers reused | Doublet 9.7 → 5.4–5.6 ms of engine a frame | Changes merged back into whole records on arrival |
| 25 Dec ([plan](../specs/one-graph.md) §6) | One slider step counted | 29 to 71 steps for each property that changes | `OG-9` to `OG-13`, proposed |

## Choices that went back and forth

- **Order:** heights kept on every cell, then worked out for each pass (`ba034ed3`), then kept again and repaired where links change (`39977780`).
- **Finding a cell:** maps by leaf, maps by `CellId` (`808c698e`), numbers in an array (`39977780`). Code outside the graph still asks by name.
- **What is needed:** need for each cell (`46a1a41f`), then demand by owner (`569ce7d0`), then sleeping flags with two marks (`39977780`), with demand still by owner.
- **Copies:** in the document, then in a second document, then virtual (`8fe32755`).
- **A model's answer:** whole, then compared on arrival, then only what changed, then merged into the whole again and compared by each reader.

## What each round tested

- November: that work does not grow with the size of the document. Whole-document walks fail a test.
- `OG-1`: the time of 1,000 formulas, and agreement with the old graph on random scripts.
- `OG-3` to `OG-6`: the time of six drags.
- Parts of the way were tested for one change: `retained-stream.mjs` checks that one edit uploads exactly eight bytes.
- Nothing tested how much work **one changed property** causes from its source to the GPU. §1 of `incremental-models.md` had measured part of it.

## What the council said (25 December)

Both reviewers checked this note against git and corrected it in the places above. Both answer the question the same way: **converging in the middle of the graph** (growth with the document, links between formulas, errors, compiled formulas), **not yet at its ends** (a program's values coming in, changed values going out to drawing). Finding a cell and the copies were steps forward and not trade-offs. The order of work and what counts as needed did go back and forth.

**Why it recurs, in their words.** Astra: the project "repeatedly adopts a framework's scheduler and leaves the granularity of producers, storage and consumers unchanged." Opus: "In Solid the last link is an effect holding the DOM node. Iron's last link is a set of names."

**How to tell a gain that lasts:** a test fails when it is lost, and what it replaced was deleted in the same change.
