# What lasts is worked out from the document at rest

**Status:** design, second version, 2026-12-31, before any code. The first got 7/10 (Astra) and 6.5/10 (Opus): the cause and the direction were right, and as it was written it would have saved wrong places for mechanisms with a clip on them. What they found is answered in the last section. To be built after part C of [steps](steps-in-the-document.md#7-the-parts-it-is-built-in-a-b-c-d), before the trial lessons and before #65 is merged (the user's order). **Replaces** `unread_solve` and what §7 there lists as "still wrong".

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

> **What an edit makes last is worked out from the document alone, in a store where no one looks. What is seen is a second store, that hears of every edit as a peer does.**

A transaction is worked out where nothing is read, played, tried, pressed or picked, so nothing of that can come into it: there is nothing to withdraw, and nothing that can be forgotten. The other store has the panels, the reader, the playheads and the hand. It is given the finished transaction, with its derived ops, by the way a peer is given one today (`replay`), and lays over it what it lays over.

- **Rest store:** made from the document by `with_document` when it is first needed: when the document has a constraint and something outside the document feeds one. From then on it goes along with every transaction, undo and redo. Until then there is one store, as today.
- **Who drives what is in the document, and stays.** A clip on `c.x` holds `c` for the solver, at the value the document has for it. The same for a machine, and for a program, at its `initial`. What the *viewer* brings is not there at all, neither as a value nor as a driver: a text, a try, a clock, a choice, the pointer, what is kept for the session.
- **Which copies there are** is asked of the store that is seen, for an edit may name a copy that only a program or a text has made. The ops are translated there, as today, and go to the rest store as the overrides they have become. The place of a copy that a program makes is kept while its maker is in the document, and not let go of because the program has not answered there.

## Two places of one thing

The **saved** place goes from edit to edit. The **seen** place starts from it and follows what is outside.

- **A mechanism that nothing outside feeds stands at its saved place.** So when the last thing that fed it is gone (the text is left, the clip is taken off, the clock stands at 0), it goes back there. There is no difference that stays though nothing runs.
- While it is fed, it is solved from where it was seen in the last frame, so it does not jump.
- **After a jump one walks.** First shown, loaded, another step, a seek, undone, or the saved place of this mechanism has become another: it starts at the saved place, and what feeds it goes from its value at rest to its value now in small steps, each solved from the one before. One big step finds the other fold of a double crank; steps of 4, 8 or 16 frames found the right one at 49 of 49 places (Opus). It is done for the mechanisms concerned and no others: to undo a colour turns no linkage over.
  For a slack chain where one gets to depends on the way there, also so. That is seen, and not saved.
- **What an edit sets is seen, or the reply says what lies over it.** A live place that covers a leaf the edit wrote is taken off.

**A hand.** Where nothing outside feeds the mechanism, what is seen when it is let go is what is saved: all of the pose, also when what was dragged is back at its old value. (Today a crank that is turned round once, to exactly where it was, throws its new pose away and jumps back 92 px.) Where something does feed it, the rest store walks what was dragged from its old value to the new one, from the saved place; what is seen stays where it was let go. Motion that came from outside is not saved with it.

## What reads which

| Reads what is seen, for it is what the person means | Reads the rest store, for it is worked out |
|---|---|
| a snap, a handle, a value typed back through a formula | sizes and gaps for *Add Auto Layout*, *Make Component*, copy, ungroup |
| a press, with the numbers its formula shows | which items of a repeat are left out, when one more is |
| a key at the playhead | where the constraints put things |
| *unbind*, which keeps the number one sees | "it is so already", when it is asked before a write |

What is worked out has no other store at hand: these commands take the rest store as their argument. If there is none, the one there is.

**When it cannot be solved at rest** (a program's `initial` is impossible, or far from any answer): the mechanism keeps its saved place, the edit is saved, and the reply says that it could not be placed and why. An `exact` wish is held against the same store, and is refused if it cannot be met there or if what it names is not there.

## What goes, and what it costs

**Goes:** `unread_solve`, `Reading.said`, `beneath_text` for saving, the poses in `save` and `solve_resting` for it, the rule that the next transaction writes a live solve, `committed` as far as it tells saved from seen. **Format, ops, undo, sync:** as they are.

**Costs:** a second reactive graph for a document that has constraints and something that runs: its memory once more, and once the time to load (0.15, 4.5 and 16 ms for 1, 30 and 100 pages in a probe of Astra's). An edit is applied there and replayed here: about 0.3 ms more on the demo, where a copy for each edit costs 1.4. Nothing in a frame. **To be measured before it is kept:** the memory on the largest page we have. If it is more than some 20 % of the tab's, a copy for each edit is made instead, by the same rule.
**Size:** about as many lines as there are now. If it needs more than +50, stop and ask.

## What changes for people

- A clip or a program that moves a mechanism no longer leaves a trace in the file when something else is edited. (Today it does.)
- A mechanism that a program feeds is saved as it stands with the program's `initial`, and walks from there to what the program says when it is shown.
- To capture a pose that is only seen is an act of its own, and there is none yet.
- An agent is told what its edit does to the document, not to what someone happens to look at.

## Tests, before the code

Some of these do not know the rule, so that they cannot agree with a mistake in it:

1. An edit that touches nothing of a mechanism writes nothing of it.
2. No edit writes a leaf that a clip, a machine or a program drives, unless it names it.
3. After an edit what it set is seen, or the reply says why not.
4. To read, scrub, play, try and leave, without an edit, changes no byte. To let go moves nothing that is seen.
5. Save, load and walk to the same time gives the same picture, for the cranks. A colour undone in the middle of a turn moves nothing.
6. A crank turned once round by hand keeps the pose it was left in.

And two stores beside each other, one where all sorts of things run and one where nothing does, with random edits, drags in small steps, commands (*Add Auto Layout*, *Make Component*, ungroup, delete an item of a repeat), undo and redo: the documents are the same to the last digit, and so are the **replies, the refusals and the inverse ops**; a peer and a load have the same. Then the motion of the table above, read, scrubbed and played. Then, each by itself: a bar between a part with a clip and one an agent sets; the place of a copy that a program makes, after an edit elsewhere; a formula that failed, was well for a while because of something outside, and fails again; an impossible `initial`; a formula on a clock; the faults of the four rounds of part A.
Each is seen to fail on today's code first, where it can.

## What the first attack found, and where it is answered

| Found | Now |
|---|---|
| With clips withdrawn, a part with a clip on it becomes free, and the solver writes it (Opus) | Who drives what stays |
| Places of copies that programs make are lost with every edit (Opus) | Kept while the maker is there |
| A formula that fails keeps the last good value, network answers likewise, so taking a producer away does not take away what it did (Astra) | The rest store never had it |
| Clocks and values kept for the session are no producers, and are forgotten (Opus) | They are not in the rest store |
| After a loop seen and saved differ though nothing runs (both) | It goes back to the saved place; a hand saves the pose itself |
| A hand that comes back to the old value has its pose thrown away (Astra) | A pose is enough for a transaction |
| An edit under a live place is not seen (Opus) | The live place is taken off |
| A start from the saved place in one step finds the other fold, 167 px (both) | One walks |
| Hidden pages have to be woken in a copy (Astra) | Nothing sleeps in the rest store that an edit asks for |
| *Add Auto Layout* saved 80 for 20, a repeat lost two items for one, without any constraint (Astra) | The table of what reads which |
| The tests held the rule against itself (both) | Six that do not know it |

## Attack it here

1. Two stores are two of everything that is not in the document. What must be told to both, and is not a transaction?
2. The seen store is given the transaction as a peer is. What does `apply` do today for the one who acts that `replay` does not: the reply, the selection, presses, `exact`, `idempotency_key`, undo?
3. Is a clip's part held at the value of the document the right thing for a mechanism that only exists because of the clip?
4. When is a mechanism "fed from outside"? Is that cheap to know, and can it be wrong?
5. Is something simpler?
