# What lasts is worked out from the document at rest

**Status:** design, 2026-12-31, before any code. To be built after part C of [steps](steps-in-the-document.md#7-the-parts-it-is-built-in-a-b-c-d), before the trial lessons and before #65 is merged (the user's order). **Replaces** `unread_solve` and what §7 there lists as "still wrong".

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

> **What an edit makes last is worked out from the document at rest: with everything withdrawn that runs, is read, is tried or is kept for the session.**

One rule, for every edit, whether someone reads or not. At rest, a value is what the document says, or what a formula, a layout, a repeat, a condition, the theme or the network makes of that. Nothing else.

- **Withdrawn:** READING, CLIPS, MACHINES, STEPS, PRESENCE, QUERIES (programs too: they stand at their `initial`), EVENTS, STATE, SELECTION, hosts. Each producer says of itself which kind it is, beside `rank`; a new one must say so or it does not compile.
- **So there are two places of a thing under a constraint.** The **saved** one goes from edit to edit and never sees anything else. The **seen** one starts from it and follows what runs.
- **Seen**, a cluster is solved from where it was seen last, so motion is smooth and a double crank does not flip. It starts again from the saved place when it is first shown, when a text is left, after undo and redo, and when the reader jumps to another step. Where nothing runs, both have the same input and the same start, and are the same.

## How

1. A transaction runs on the store as today: requested ops, checked, copies translated into overrides.
2. If the document has constraints, those **translated** ops are applied to a copy at rest (`scratch`, all that runs withdrawn, every page awake). There the clusters are solved, as `post_apply` does now. Its derived ops and its report are taken over. (An edit of a copy that only a text shows is by then an override like any other, so nothing is refused that the page allowed.)
3. The store applies them and solves live, from what was seen.
4. `save` writes the document. It has no poses to add.

**A hand.** What is dragged is solved in the copy from where the hand left it: the seen places of that cluster are where the copy starts, with the same drivers and fingers. Where nothing runs that is what was seen, and nothing jumps. Where something does, the document has the nearest place that holds at rest, and what is seen stays where it was let go.

**Commands that write places they work out** (ungroup, and any that keeps something where it is) read from the same copy, by one function, `at_rest()`. To make them of what is seen is the same fault before `apply`.

**What goes:** `unread_solve`, `Reading.said`, `beneath_text` where it is used for saving, the poses in `save` and `solve_resting` for it, the rule that the next transaction writes a live solve, `committed` as far as it tells saved from seen. **Format, ops, undo, sync:** as they are.

**Cost:** a copy for each edit that is saved, if the document has constraints: 1.7 ms against 0.3 on the demo, 1.9 against 0.6 with 4,000 shapes more. Nothing in a frame. **Size:** no more lines than there are now; if it needs more than +50, stop and ask.

## What changes for people

- A clip or a program that moves a mechanism no longer leaves a trace in the file when something else is edited. (Today it does.)
- A mechanism that a program feeds is saved as it stands with the program's `initial`. When it is shown it goes from there to what the program says.
- An agent is told what its edit does to the document, not to what someone happens to look at.

## Tests, before the code

1. **Two stores.** Random edits by agents and hands, undo, redo, in a store where all sorts of things run and one where nothing does: a text (about this page, another, two in turn), tries, a clip that plays, a machine in another state, a trace, a program that answers late, session values, hidden pages. After every edit both documents are the same **to the last digit** for what an agent does, and for a hand in clusters that nothing moves. Drags in many small steps. The file after leaving, before another edit.
2. **A peer** that replays has the same, and a load.
3. **To let go moves nothing** that is seen, whatever runs.
4. **Motion:** the table above, "from the last frame", also while a text is read, scrubbed and played; the double crank does not flip.
5. **To read, scrub, play, try and leave, without an edit, changes no byte** of what is saved.
6. The faults of the four rounds of part A, each by itself.

## Attack it here

1. Is there a cluster for which "at rest" makes no sense, or that someone would want saved as it is seen? (A pose set up by scrubbing a clip and then drawn over?)
2. Two places of one thing: when do they part though nothing runs, and what does a person see then?
3. A program feeds a constraint, and `initial` is far from any answer. What is lost?
4. Is every page awake in the copy, at what cost, in a document of many pages?
5. Does an edit ever need what is seen to be right at all: a press whose formula reads a clip, a value typed back through a formula, a snap to what is drawn?
6. Solving seen things from the last frame makes what is seen depend on the way there. Where is that wrong for a text ("the same place is the same picture")?
7. Is something simpler?
