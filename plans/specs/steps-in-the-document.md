# Steps and readers in the document

**Status:** design, 2026-12-30, to be attacked by both council members before any code. **Where:** PR #65. **What stays:** everything a person or an agent sees and writes
([narrative-panel.md §10](narrative-panel.md)), and how a picture is worked out from a place in the text (`Story::worth`).

## Why

Two rounds of review of #65 found some 50 defects. Most have one of three causes, and mending one brought up the next:

| What | Where it is now | So |
|---|---|---|
| **Which step is which** | a mark on words, told from another by its attributes, its number, or (since the last commit) an id that three rules keep in order | Joining, splitting, moving, pasting and typing each need a rule |
| **Who reads, and where** | a struct in the store, `here` and `far` in each panel, a global in the editor, a loop in `NarrativeView` that plays a paragraph | Each can be of another opinion |
| **A page's time** | written over, and written back later | It comes back wrong, or in the middle of a transaction |

All three stand beside the graph. Iron has a place for each: a node, a session node, a signal.

## The things

**1. `step`: a node, child of its narrative.** The words point at it: a `go` mark is `{ type: "go", step: "#12", start, end }` and says nothing else.

| Leaf | What |
|---|---|
| `step.set` | what it changes, as now: JSON, `{"#7.let.value":"3"}` |
| `step.until` | Ref to another step, or none |
| `step.focus` | what it brings into sight |
| `name` | the word that `as=` gives, or none |

- **The order is the text's alone.** Where a step is, is where its words are: from its first to its last stretch. So a step may have several stretches, with other words between, in one block or in two. Nothing has to be filled, split or merged.
- **Any marks make a story.** A step with a whole other step inside is around it. Two that cross are two steps, in the order they begin. Nothing a person can type is refused.
- **A step without words is no step.** The transaction that takes its last word away deletes the node, at one place (`narrative::plan`). Undo brings back both.
- **What is pasted or dropped is a new step** with everything the copied one had. At one place (`transformPasted`, which sees both).
- **In markdown a step carries its id** where a model reads it, as blocks do: `:go[The gap closes]{#12 gap=1}`. Written back with the id it is the same step; without, or with one of another text, a new one. An export for people has none. Nothing is matched by its words.

**2. `reader`: a session node, one for each narrative**, as each page has its clock. Never saved, never undone.

| Leaf | What |
|---|---|
| `reader.text` | Ref: which narrative |
| `reader.at` | Ref: the step or view block it is at, or none: not begun |
| `reader.far` | how far through that, 0 to 1 |
| `reader.to`, `reader.pace` | where it is on its way to, and how: `play` (each step in its own time, a paragraph too), `on` (straight there) |
| `reader.on` | whether it has the pages. At most one has: one command turns it on and the others off |

- **The store alone moves it**: `read(narrative, { to | by | at, far, how })` and `read_stop(narrative)`. Panels, timeline and keys send these and hold nothing. A paragraph is played by the store.
- **All who show it read it**: every panel of the text, the timeline, two panels of one text. A text that is not read keeps its reader where it was: that is the bookmark.
- **One place in the shell follows the reader that is on** and brings its page and focus into sight. One place turns it off: when no panel shows its text any more.
- **When its step goes**, it stands at the end of the last step before it that is left, or at none. One function, used for what a hand wrote as well.

**3. A page's time is laid over.** A step's `time=` is published on the clock's `t`, like any value on any leaf (`ProducerId::READING`). Clips follow a clock's `t` as it is read already (`sync_clock`).
Taken off, the clock's own `t` is there again: nothing is kept, and nothing is written back. Someone who moves the playhead or presses play has written to the clock, and the text lets go of it, as of any leaf.

**4. What a hand writes** is theirs from the reader's place on, as now. It is kept with the transaction that wrote it: when that is undone, the text has the leaf again. An undo is no hand.

**5. The story is made again after a transaction has closed**, never within one, at one place, for apply, undo, redo, replay and rollback.

## What goes

- `own_steps`, the ids in marks, `whole_steps`' and `wholeSteps`' filling and splitting, `stepId`, `gos` with its counting: the editor draws a mark by its step's id, and asks the story which number that has.
- `NarrativeEditor.until` and its rewriting of marks: pulling a block sets `step.until`, whatever is being typed.
- `here`, `far`, `came`, `stands`, `reader`, `open`, `playing`, `part()`'s loop, `telling`'s copy, `Reading.at`, `Reading.going`, `Story::moved` by number.
- `move_playhead`, `give_back`, `Reading.times`, the special case of time in `unread` and `theirs_now`.
- The four defects that are open: they are not mended but have nowhere to be.

**Limit:** hand-written code without tests may not grow over today's (606746d0). At +200 lines I stop and ask. No reader of the old form; the schema is 34.

## How we know, without asking a reviewer

Before the next review, tests that make up their own cases, some 100,000 each in the native run and in the editor's own tests:

1. **The same place is the same picture.** After any edits, undos, writes, drags and moves of the reader: equal to a fresh store that is brought to the same place (Opus's test of round 2, taken in, with writes by hand).
2. **Undo gives back the picture**, if the reader did not move.
3. **The reader stays**: an edit that leaves their step leaves them in it.
4. **Nobody reads: nothing is left.** After `read_stop` all leaves and clocks are the document's and their own.
5. **Out and in again is no edit**: a text's markdown with ids, written back, gives no ops.
6. **The editor**: any run of typing, joining, splitting, marking, pasting and undoing leaves every `go` with a live step and every step with words, and the text the store has is the text on the screen.

A defect that one of these could have found and did not is a hole in the test first.

## Later, and why this carries it

A step with time ([steps-and-time.md](../notes/steps-and-time.md) §3–5) is this node with a length, and with clips and their keys as children, which the engine's timeline draws already. The seconds move `reader.far`.
The one timeline drawn by the engine (§4.1 there) binds to `step` and `reader`, where the HTML one gets a list.

## Held against the older notes (after the user asked, 2026-12-30)

Read again: [setups, lines and runs](../notes/setups-lines-and-runs.md) (which wins where notes disagree), [the narrative layer](../notes/narrative-layer-and-storage-primitives.md),
[time, machines, scenarios](../notes/time-machines-and-scenarios.md), [patches](patches.md), [promotion](../notes/promotion-to-behaviour.md), vision 05 and 09. The reviewers were sent the design without this section.

**The same thought.** A step is the **change**, or move: an arrow that goes from 0 to 1, not a place to stop (narrative §3.3). What is in it is driven by it, `t_child = f(parent.t)` (§6.1). What stands at a place is the document and the overrides
up to there, worked out and never stored (§6.7). Place in the text counts, not seconds (§6.4). A piece of text becomes a node when something outside its paragraph refers to it (§5.2), which is the case for steps. A lesson
drives the inputs of things and does not reach into them (promotion §3).

**Not the same, and to be changed here before it is built**

1. **`reader` is a run.** "A run is a line brought to life", with its own time, and one line can be run many times (setups §3). One reader for each narrative would build the opposite in. So: `run`, a session node with `of` (its line), `at`, `far`, who moves it and
   `on`. For now one is made for a text. Nothing may take for granted that there is only one. What a run does not have yet is memory of its own: until then all share the page's.
2. **A step has a home, not an owner.** One change can be in several lines (narrative §4.1, §5.3). Its parent says where it is kept, and nothing may read more from it. It is deleted when no text at all points at it.
3. **How long a change takes, and how long it holds, are two things.** Patches §3.1 and narrative §6.5 have the second as the extent: this step only, from here on, up to there. Today `until` says the first of a number (the ball rolls until it stops) and the second of a
   switch (the engine runs until it is off). So a number cannot be so for a while and then go back, and `held` had to be guessed from the kind of value, which brought a defect of its own. Two words: to be decided with the user.

**Left out, and there is room for it**

- A **setup** with a name. A view block says one now, without a name (`::view{show=springs pitch=2}`).
- **Cut or continue** when a line comes to another setup (setups §7): always "continue" now.
- **What a drag means** while a text is read (narrative §6.5: it changes the step one is at). Now it changes the document, and lies over the text until a later step.
- Kinds of change and where they come from (recorded, authored); claims, observations, goals, questions; lines that branch. A `go` mark that only points at a node is the form that a claim or a goal needs too.

## What I am not sure of

- `step.set` as JSON, or a node for each change? One node for each is what keys will need. No defect came from it, so it waits.
- A reader for each narrative, or one that remembers? One for each is as clocks are, and `on` is then a rule that one command holds.
- Moving a sentence by cut and paste makes a new step: all it says is copied, and only a reader who stands in it falls back.
- Embedded pages: `sync_clock` writes the clocks of the pages that are shown in a page. Under a text these are written and not laid over. I would publish on them too.
