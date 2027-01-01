# Cues and moves

**Status:** design, third version, 2026-12-31. The council has been over it twice (5 and 6 of 10, then 7 and 7; what was found and where it went: §8, §9). Both would build M1 after the changes made here, without a third round. Nothing of it is built. **Where:** PR #65, in place of parts C and D of [steps-in-the-document.md](steps-in-the-document.md).
**Why:** [things, moves and cues](../notes/things-moves-and-cues.md): a lesson of 432 steps, and one scene that agents built twelve times. **Held against:** [setups, lines and runs](../notes/setups-lines-and-runs.md).

**The user has decided:** steps are objects and text links to them. Pages are made of named parts. The step system "adds far too much complexity for what it gives you".
**To be confirmed by the user:** no step inside a step (§6).

## 1. What is stored

What an animation leaves behind when it runs is a list: this thing, this property, to this value, from when, for how long. **That list is stored**, one entry a node. Whoever wants to loop or calculate writes the list with a program.

```
line
  cue "open"      page Machine
  cue "three"
    move  taken → 0      at 0   secs 0
    move  taken → 3      at 0   secs 1.05   ease_in_out
  cue "sweep"     length 2.6
    move  winding → 2    at 0   secs 8.9    linear
```

- **A line** has cues, in the order they come. A narrative points at its line. **The line alone has the order.**
- **A cue** has a name, a page if it turns to one, a `focus`, a length if one is given, and moves. It is as long as it says, or else as the last of its moves takes.
- **A move**: of what, which property, to what; `at`, seconds after its cue begins; `secs`, how long it takes; an easing, of those Iron has (`time.rs`).

The nodes are those of today (`line`, `step`, `change`), by these names. `over`, `until`, a step in a step and `pace` go; `length`, `at`, `secs`, `easing` come. Schema 35.

## 2. What is seen

**A place is a cue and so many seconds in it**, and nothing else is one. The end of a cue comes before the beginning of the next: between them lies what happens at once. So the same place is the same picture, as far as the line drives it, whichever way one came.

**The value of a property** at a place: the moves of it that have begun, each laid over what is beneath by how far it has come. Which lies on top: the one that began later on the line; of two that begin together, the one that is stored later. At the bottom is the page without the text. That is `worth` of today without its way back, and with one thing put right: it takes the plain target as soon as the weight is 1 (`reading.rs:193`), which would cut off what `overshoot` and `spring` do past the end. It takes it when the move is over.

- `at` is 0 or more. It may lie behind its cue's length: then the move begins during a later cue.
- An easing that is not given is `ease_in_out`; for a page's `time` it is `linear`, as a clip would else speed up and slow down.
- A move goes from wherever the thing is. `secs 0` sets it at once. Words, true and false change when it begins.
- One that begins while another of the same property goes on takes over smoothly.
- **A move may take longer than its cue.** Then the cue says its length, and the move goes on during the next ones.

**The reader.** → plays the next cue and stops at its end; pressed meanwhile, it goes to the end and on. ← goes to the end of the cue before. A cue that turns a page and takes no time is passed on the way. *Play on* goes to the end of the paragraph, or of all, without stopping.
**Where the reader stops, all moves stop.** A ball that rolls for 9 s in a cue of 3 hangs in the air while one reads. Who does not want that gives the cue its 9 s. What lives by itself (an engine) has its own clock, and a cue switches it on and off. The same at the end of the line: what its last cue leaves no time for does not finish, and the commit says so.

## 3. How it is written

**The text only names cues. It never makes one and never orders them.**

```md
::view[The machine.]{open}

So :go[wind up three seconds of it,]{three} and the transform is :go[three of these arrows.]{arrows}
```
```js
tx.createNarrative('The transform', { markdown: text, cues: [
  { name: 'open',   page: 'Machine' },                                                   // and focus?, length?
  { name: 'three',  moves: [[0, 0, { taken: 0, 'strip.lit': 1 }], [0, 1.05, { taken: 3 }]] },   // [at, secs, what, easing?]
  { name: 'arrows', moves: [[0, 0.8, { 'others.slid': 1 }]] },
  { name: 'sweep',  length: 2.6, moves: [[0, 8.9, { winding: 2 }, 'linear']] },
  { name: 'again',  moves: [[0, 0, { taken: 6 }]] },                                      // no words
] });

const { id, rev, markdown, cues } = await iron.narrative('The transform');               // each cue now with its id
cues.splice(4, 0, { name: 'back', moves: [[0, 0.5, { winding: 0 }]] });
tx.setNarrative(id, { rev, markdown, cues });
```

**`cues` is the whole line, in its order.** This one rule takes the place of all those about where a new cue goes.

- An entry with an id is that cue, and what is written is all of it: a page, a length or a focus left out is gone. To rename it, write another name; links in the text hold the id and follow. One without an id is new. Another order of the array is another order of the line.
- **One that is left out is deleted**, refused if any text still names it, this one or another on the same line. The answer to a commit names each that was deleted, and each that has lost its words. Without `cues` the line stays as it is, without `markdown` the text.
- Entries that say what is there already change nothing. Else a move keeps its id if it is of the same thing and property, and at the same place among those, so that undo and a pulled bar still find it.
- **What was read is what may be replaced.** `rev` stands for words and moves, ids, order and all, from one reading. Without it, or if there is another by now, it is refused; it is looked at once, against the document as it was before this transaction. Programs have a `rev` in the same way. Today the SDK hands in the last that it has read, which need not be the one the edit was made from (`code-tools.ts`, `asRead`).
- **Who a cue is, is its id**; a name is how it is written. If two have the same one (two people, an undo), the links in the text are written by id until one is renamed, and a name that could be either is refused.
- First the line is made, then names are looked for, on the page each cue is on, then the links of the text. A link to a name that no cue has is refused, with the names there are. So a slip of the pen makes nothing.
- A second text on a line: `createNarrative(name, { markdown, line: id })`; it has no cues of its own.
- Refused, each with its reason: a thing or property that is not there, a value of another kind, one that a formula or a layout decides. What becomes so later (a thing deleted, a layout switched on) is told when it is read, as now; it can be written back as it was, for that changes nothing.
- Values by name (`heat: 'melting'`) stay. `time` is a property of a page, in seconds, so a cue plays the page's own clips; a clip's name in its place goes, as nobody used it.
- `<write>` and `<rewrite>` write words, with links by name; cues and moves are nodes, as others are, for whoever edits in that way.
- A person who puts a page into the text makes its cue with it, behind the last one named before the cursor.
- Out of the document: a markdown file, with the array at its end in a block of code `cues`, without ids and with names that are made different where two are the same; and back in the same way, as a new text.

## 4. The timeline

**One timeline, the one the engine draws.** While a text is read it shows its line: a row for each property that the cues of this page move, grouped by thing; a bar for each move, a mark for one that takes no time; for each cue a line with its name; the playhead where the reader is. Else the clips of the page, as now. `StepsTimeline.svelte` and the switch go; the brackets of chapters and paragraphs go with them, for the text shows them. ← → over the timeline and keeping the place in sight stay.

- Seconds of the line are for drawing: a cue begins where the one before ends. A press there becomes a place.
- **Pull a bar: `at`, not below 0. Pull its end: `secs`. Pull a cue's line: its length, if one is given;** most cues have none and last as long as their moves, and their lines are drawn and not pulled. A bar's x reads `at` and no other leaf of the line, its width only `secs`; so each has one leaf to give way (`handle.rs`), as a mark at its end would not. What lies before it is written into the view as a number, and the view is made anew when that changes.
- If a peer makes an earlier cue longer while one pulls, the bar jumps once.
- Ticks and grid only for what is in sight (today's loops would make 400,000 for this lesson from near).
- **The reader belongs to the line**, and is kept once, in the store; text and timeline both follow it.

**To be shown before the rest of M2:** one bar on the engine's timeline whose beginning and end can be pulled, and undone, and a cue's line with a length.
**What a person can do after M2 is retime**, and delete a move that is picked. To change a value or add a move by hand is Record (§6). Whoever tries it has to know that, or the wrong thing is judged.

## 5. Lines of code

By hand, without tests, demos and what is generated. In brackets what the two reviewers say, apart from one another.

| | Net, as expected | Stop and ask the user at |
|---|---|---|
| **M1.** Store, text, SDK, reading, the commands of the engine, the editor. `StepsTimeline` goes here (−318), for it draws and pulls what is no more | −300 | **−200** |
| **M2.** The engine's timeline draws the line; one reader | +500 | **+600** |

Together about +200, and +400 at the most. The second version had −100 and +200 with the deleted timeline counted in M2, and would have stopped M1 at −50, which is in the middle of what both reviewers expect (−55 and +70): a stop that is sure to be hit says nothing. **M1 has about 170 more lines of room by this, and both together 150; the user is to know it.** Against it stands a condition: M1 is not done while `line.rs` and `reading.rs` together are not shorter than today's 1,710 lines, or `over`, `until`, `pace` or a step in a step is left anywhere.

The first version said −400 and −10. That was wrong in the way the last one was: most of `line.rs` is the way in and out, and a good part of it stays (finding names, cues without words, touching only what is another). **So little code goes. What goes is the number of rules**: four words of a language in the text, nesting, two kinds of ends, a way back, pace, ids in the text, steps made by writing, where a new one goes, and a second timeline.

Between M1 and M2 no timeline shows a text. #65 is not merged in between.

**M1 is done when**

1. **The second reader agrees.** `tests/steps.rs` already holds 50 random lines against a naive reader of its own. It is written anew from §2, and first: moves that begin late, run past their cue, take over from one another; the beginning, middle and end of each, and both sides of what happens at once; through edits, undo and deletion.
2. **The one-minute scene of the trial**, written as moves, is the same at its 88 moments. It has the long sweep and "at once, then", which a lesson turned over by a script has not. It stays outside the repository, as all of the film does.
3. **The lesson and the map of Iron** are turned over by a script that is thrown away, and are as today at the beginning, middle and end of each step. Not at each second: that overlooks 24 steps that take no time and 95 with no whole second in them. Not inside the 12 sweeps that used `over`; those are looked at one by one. The pauses of the film (290, 356 s) stay out of the line, for → would make a reader wait through them; the script that compares with the film knows them.
4. Two texts on one line, an edit from an old `rev` refused, a cue renamed, one moved, one deleted: each once.

**After M2 the user tries it by hand.** Then a scene that nobody prepared for, in Iron and on a plain page, and changed by others.

## 6. What is not in it

- **Record, Keep and Reset.** Decided on after the user has tried M2. To keep in mind (Astra): a value recorded at the end of a cue of 0.3 s must be seen at once as it was left, so the move ends there, and does not take the usual 0.9.
- **A guess where a new cue belongs** from its words, and being told at each commit where words and line differ: a text may do that on purpose.
- **A step inside a step.** The user wanted it (2026-12-30). In 432 steps nobody made one. What it is for is a move that goes on during later cues, and chapters are headings.
- **A move tied to the end of another cue.** 12 of 565 changes had such an end. The reviewers differ: Astra would keep it, for a sentence put in later would then move the end along; Opus calls it the next `over`, with two refusals, two exceptions and a reference that can go missing. It is left out. The price is a number to put right in a long sweep.
- **The way back of `until`** (10 of 565): the later cue sets the value. Not the same where something runs beneath; the ten are looked at.
- **A page from its beginning.** Forgotten resets were the commonest slip, whatever it was written in. Open; after M1.
- Conditions, repeats, "when that one is done": whoever needs them writes the list with a program. **This line is not crossed.**
- Pulling a bar into another cue, several lines at once, a voice, one page driven by two at once.

## 7. Why not something else

- **A script as the source.** A bar that comes out of a loop has no one number behind it, so nobody can pull it. Agents were as fast without.
- **Clips.** A clip stands in the timeline of one page and runs by its clock, holds values at times, and says nothing before its first key. A move goes from wherever a thing is, several lines can move one page, and a line goes over many. What can be shared is shared: curves, mixing, ruler, rows, drawing, gestures.
- **Cues as places on a page's timeline.** To put one in would be to shift all that follows, on each of eight pages.

## 8. What the first round found

| Found | By | Now |
|---|---|---|
| Names as identity break with an undo, two people, two chapters, a slip | both | ids; names are spelling (§3) |
| An agent that corrects a comma puts the cues in another order, also for the other text | both | only another order of `cues` does (§3) |
| A bar that was pulled is undone by an agent, without a word | both | one guard (§3) |
| `with` is the next `over` | Opus; Astra for it | gone (§6) |
| One second of the line can be two pictures | both | a place is a cue and seconds in it (§2) |
| `soft` and `even` are a second vocabulary | Opus | the easings there are |
| Both ends on one node cannot be pulled | both | one leaf each for x and width (§4) |
| Values that a layout decides are accepted and do nothing | both | refused (§3) |
| A page's own time, `focus`, export had been forgotten | both | §1, §3 |
| Record at a short cue | Astra | out, with a note (§6) |
| The numbers | both | §5 |

## 9. What the second round found

Both gave 7, and each said that two changes make it a 9: the cues as one list in order, and another test for M1.

| Found | By | Now |
|---|---|---|
| Where a new cue goes is guessed from words: wrong for a second mention, for one without words, for the first; JavaScript puts names that are numbers in front | both | `cues` is the whole line, an array (§3) |
| Read twice, edit from the first: written over all the same | Astra | `rev` (§3) |
| `overshoot` and `spring` are cut off | both | §2 |
| Which of two moves lies on top; how low `at` goes; the usual easing | both | §2 |
| No way to rename; a deleted cue takes another text's words with it | both | §3 |
| A layout that is switched on later | Opus | told when read (§3) |
| Two cues of a name mean something else in another document | Astra | different names on the way out (§3) |
| Most cues have no length to pull | Opus | only a given one is pulled (§4) |
| The test of M1 overlooks what is new and refuses what is right | both | §5 |
| The stop of M1 | Opus: +100 and a condition. Astra: leave it, and expect to hit it | Opus's (§5) |

Where they differed on the list: Astra would leave alone what an edit does not name, Opus would take the array as the whole. The whole is one rule, and leaving alone needs a second one for deleting and a third for where things go. Its danger is an agent that hands in a part; against that stand `rev`, the refusal for cues with words, and the commit that names what went.
