# What lasts is worked out from the document at rest

**Status:** design, third version, 2026-12-31, before any code. First version 7/10 (Astra) and 6.5/10 (Opus), second 7.5 and 7: the rule stands; handing finished transactions to a second store did not, and is gone. A third round is held before it is built, on the code as it is then. To be built after part C of [steps](steps-in-the-document.md#7-the-parts-it-is-built-in-a-b-c-d), before the trial lessons and before #65 is merged (the user's order). **Replaces** `unread_solve` and what §7 there lists as "still wrong".

## The trouble

Iron saves, with every edit, where the constraints have put things (`derived_ops`), and works that out from **what is seen**. What is seen has more in it than the document: a text that is read and what one tries over it, clips at the playhead, machines in some state, traces, what programs have answered so far, values kept for the session. All of it can come into the saved places. For a clip that is an old habit of Iron
(`a_live_solve_is_written_by_the_next_transaction`); since a text can be read it is met every day: to read alone can change the file.

Three rules were tried in part A, each for reading only, and each let something else through: take the text off the page for each edit (things came in again), solve only what the edit names (consequences were lost), solve on a copy that stops reading (machines, programs, hidden pages and the hand still carried it over).

## Why it cannot simply be left unsaved

That was the first idea: the document has what someone set, and the rest is worked out whenever it is wanted. It was measured on this branch, where a text that is read has its mechanism solved anew from the saved place in every frame. Two full turns in 400 frames:

| | from the saved place, every frame | from the last frame |
|---|---|---|
| crank and rocker | largest step 3 px | 3 px |
| **double crank** (both arms go round) | **167 px: it flips over** | 10 px |
| **slack chain of 4** | **39 px** | 3 px, but ends 92 px from where it began |
| tight chain of 8 | 3 px | 3 px, ends 20 px off |

Which way a linkage is folded, and where a slack chain lies, does not follow from the document's other values. It depends on how it came there. **So it is a fact, and must be saved.** What must not be is that it came there by something that is not in the document.

## The rule

> **What an edit makes last is worked out from the document at rest. Nothing that is only seen comes into it.**

At rest: nothing is read or tried, clips stand at 0, machines are in their first state, programs at their `initial`, no clock, choice, pointer or value kept for the session. **Who drives what is declared in the document and stays:** a part with a clip, a machine or a program on it is held for the solver, also at a time when that says nothing of it. A text and a try are not in the document, so they hold nothing.

## How

**One store owns the edit, as today:** it checks, writes, answers, keeps undo, tells peers, holds the hand. Only the question *where do the constraints put things now* is asked elsewhere: of a **rest graph**, made from the document by `with_document`, without its session.

- It is a **cache**: good for one version of the document and of the fonts. If it is not of this version, it is made again. So undo, redo, sync, a load and a refusal have nothing to tell it, and it can be thrown away at any time. It is made at the first edit that has a mechanism to place. An edit goes into it in some 5 µs; to make it takes 1, 4 and 18 ms for 300, 3,000 and 12,000 formulas, and 19 MB for the last (Opus, native).
- It is given the ops as they were recorded, which skips the checks they have passed, **with the drivers and the edited leaves** that translating copies found. It gives back derived ops and the report. An `exact` wish is held against that.
- The store applies ops and derived ops as **one**, checked together, before anything is written. If a copy that only a program or a text shows cannot take it, that is said of the copy and does not refuse the edit of the document.
- A copy that is not there at rest keeps its saved place, until what it hangs on is taken out of the document.
- **What a formula or the network could not work out** is not made of what it once was: at rest it has no value, and a mechanism that needs it keeps its saved place. The reply says so. So an open document and the same one loaded save the same.

This is `unread_solve` with a clean graph in place of a copy with the text taken off, for every edit and not only while a text is read.

## Two places of one thing

The **saved** place goes from edit to edit. The **seen** place starts from it and follows what is outside.

- **A mechanism is fed** when one of its inputs reads otherwise here than at rest. One rule, by what the cluster is known to read, and no list of producers. What is not fed stands at its saved place.
- While it is fed it is solved from where it was seen in the last frame.
- **An edit, an undo or a replay starts only those mechanisms again whose saved place or inputs it changed.** (Today undoing a rename throws a double crank over, by 170 px.)
- **To start again is to walk** from the saved place to now: along the time for a clip, along the values for a text or a program, in steps in which nothing turns by more than 12° or goes further than a tenth of its size. (A crank is right up to 24°, and wrong at 48°. A fixed number of frames is not enough: two turns in one step of a text went wrong.) At most 500 steps, some 25 ms; if it takes more, it is put there in one step.
- To drag a ruler or along words goes on from the last place seen, unless it jumps by more than one such step.

**A slack chain** has no one right place for a time: it came out 2 px off at 3° a step and 43 px off after a way back. That is seen, and never saved.

**A hand.** Nothing feeds the mechanism: all of the pose it is let go in is saved, also when what was dragged is back at its old value. (Today that pose is thrown away: 92 px.) Something feeds it: what is dragged is saved, and the rest as it stands at rest with that. What is seen stays until something else moves it.
**A pose that is dragged at 2 s is not a pose for 2 s.** Opened again and played there it can stand elsewhere, 26 px in an example, as today when it is played from 0. The gesture's reply says "placed at 0 s; at 2 s the clip moves it". To hold a pose at a time takes a key.

## What reads which

| Reads | What |
|---|---|
| what is seen | a snap, a handle, a value typed back through a formula, a press, a key at the playhead, *unbind* |
| what is seen without the text, tries, playheads and session, but with what programs have answered | *Add Auto Layout*, *Make Component*, copy, ungroup, which items a repeat leaves out |
| the rest graph | where the constraints put things |

The middle row is no new graph: `beneath`, which reads past a producer, for the producers of who looks. (From the rest graph, a box whose width a program says would be 0 wide, and its neighbour would jump.)

## What goes, what changes

**Goes:** `scratch` and `stop_reading` in `unread_solve`, `Reading.said`, the poses in `save` and `solve_resting` for it, the rule that the next transaction writes a live solve, `committed` as far as it tells saved from seen. **Format, ops, undo, sync:** as they are. **Size:** if it needs more than +50 lines, stop and ask.

For people: a clip or a program that moves a mechanism no longer leaves a trace in the file when something else is edited. A mechanism that a program feeds is saved as it stands with `initial`. An agent is told what its edit does to the document, not to what someone happens to look at.

## Tests, before the code

Each with what must come out, written down, and seen to fail today where it can:

1. An edit that touches nothing of a mechanism writes nothing of it, and moves nothing of it that is seen: a rename, its undo, a peer's.
2. No edit writes a leaf that a clip, a machine or a program drives, unless it names it; also with a clip that starts at 1 s, at 0.
3. After an edit what it set is seen, or the reply says why not.
4. To read, scrub, play, try and leave without an edit changes no byte. To let go moves nothing.
5. A crank turned once round by hand keeps its pose. A pose dragged at 2 s is saved for 0 s, and the reply says it.
6. A new constraint to an item that a program made is taken. An edit of a copy is a driver: asked for 200, it is 200. A copy that cannot take the crop does not refuse the page.
7. An agent sets what a hand holds: the drag ends, and its value stays.
8. *Add Auto Layout* gives 30 beside a box that a program made 60 wide, and 20 while a text has moved it. A repeat loses one item for one.
9. A formula that was well and fails: open and loaded save the same.
10. Two turns by a clip and by a text, there and back, opened directly: the cranks are as when it is played.

And two stores beside each other, one where all sorts of things run and one where nothing does, with random edits, drags in small steps, commands, undo, redo, peers and loads: documents, replies, refusals and inverse ops are the same. Where an edit names what a program made, the second store has the program too, and nobody who looks.

## What the attacks found, and where it is answered

| Found | Now |
|---|---|
| A part with a clip on it becomes free, and the solver writes it; also before the clip begins | Who drives what is declared, and stays |
| Places of copies that programs make are lost | Kept |
| A formula that fails keeps what it once was, and so does the network | At rest it has no value |
| Clocks and values kept for the session are no producers, and are forgotten | The rest graph has no session, and "fed" has no list |
| After a loop seen and saved differ though nothing runs | Not fed: it stands at the saved place. A hand saves the pose |
| A start in one big step finds the other fold | One walks, by how far things turn |
| A finished transaction given to a second store: refused there, or without its drivers, its key, its reply | There is no second store; one owner |
| *Add Auto Layout* and a repeat go wrong without any constraint | The table |
| The tests held the rule against itself | Ten that do not know it |

## Attack it here

1. Is a cache by version right when a batch of a peer changes the document several times, and when a hand is in the middle of a drag?
2. "Fed" is asked of what the cluster is known to read. What does it not know: items of a repeat, a parent that moves, a layout?
3. What is a tenth of its size for a chain, and does the limit of 500 steps ever cut a walk that people meet?
4. Is something simpler?
