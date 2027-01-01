# Cues and moves

**Status:** design, second version, 2026-12-31, after a first round of the council (5 and 6 of 10; what they found and where it went: §8). Nothing of it is built. **Where:** PR #65, in place of parts C and D of [steps-in-the-document.md](steps-in-the-document.md).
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

**The value of a property** at a place: the moves of it that have begun, in their order, each laid over what is beneath by how far it has come. At the bottom is the page without the text. That is `worth` of today without its way back.

- A move goes from wherever the thing is. `secs 0` sets it at once. Words, true and false change when it begins.
- One that begins while another of the same property goes on takes over smoothly.
- **A move may take longer than its cue.** Then the cue says its length, and the move goes on during the next ones.

**The reader.** → plays the next cue and stops at its end; pressed meanwhile, it goes to the end and on. ← goes to the end of the cue before. A cue that turns a page and takes no time is passed on the way. *Play on* goes to the end of the paragraph, or of all, without stopping.
**Where the reader stops, all moves stop.** A ball that rolls for 9 s in a cue of 3 hangs in the air while one reads. Who does not want that gives the cue its 9 s. What lives by itself (an engine) has its own clock, and a cue switches it on and off.

## 3. How it is written

**The text only names cues. It never makes one and never orders them.**

```md
::view[The machine.]{open}

So :go[wind up three seconds of it,]{three} and the transform is :go[three of these arrows.]{arrows}
```
```js
tx.createNarrative('The transform', text, {
  open:   { page: 'Machine' },
  three:  [[0, 0, { taken: 0, 'strip.lit': 1 }], [0, 1.05, { taken: 3 }]],     // [at, secs, what, easing]
  arrows: [[0, 0.8, { 'others.slid': 1 }]],
  sweep:  { length: 2.6, moves: [[0, 8.9, { winding: 2 }, 'linear']] },
  again:  [[0, 0, { taken: 6 }]],                                                // no words: after the one before it here
});
```

- **Who a cue is, is its id**, as with every node; a link in the text holds that. A name is how it is written. If two have the same one (two people, an undo), both are written by their ids until one is renamed, and a name that could be either is refused.
- A link to a name that no cue has is refused, with the names there are. So a slip of the pen makes nothing.
- **Where a new cue goes:** after the cue whose words come before its own in the text; without words, after the one before it in the list. Those that are there never move. To put them in another order is an act of its own, `tx.orderCues(text, ['a', 'b', …] | 'words')`, and the answer to a commit says where words and line differ.
- `iron.narrative(name)` gives both, `{ markdown, cues }`, in the order of the line. `tx.setNarrative(id, { markdown?, cues? })`: of `cues`, those that are named are written anew, `null` deletes one (refused while the text given with it still names it), the others stay. A list of several such objects may be given; a name in two of them is refused, where one object would drop the first without a word.
- **One guard for both.** What was read is kept as it was, words and moves, and to write over either when one of them is another by now is refused. Else an agent would undo a bar that a person has pulled.
- Refused, each with its reason: a thing or property that is not there, a value of another kind, one that a formula or a layout decides.
- `time` is a property of a page, in seconds: so a cue plays the page's own clips.
- Out of the document: a markdown file with the cues in a block of code at its end, and back in the same way.

## 4. The timeline

**One timeline, the one the engine draws.** While a text is read it shows its line: a row for each property that the cues of this page move, grouped by thing; a bar for each move, a mark for one that takes no time; for each cue a line with its name; the playhead where the reader is. Else the clips of the page, as now. `StepsTimeline.svelte` and the switch go; the brackets of chapters and paragraphs go with them, for the text shows them. ← → over the timeline and keeping the place in sight stay.

- Seconds of the line are for drawing: a cue begins where the one before ends. A press there becomes a place.
- **Pull a bar: `at`. Pull its end: `secs`. Pull a cue's line: its length.** A bar's x reads `at` and no other leaf of the line, its width only `secs`; so each has one leaf to give way (`handle.rs`), as a mark at its end would not. What lies before it is written into the view as a number, and the view is made anew when that changes.
- If a peer makes an earlier cue longer while one pulls, the bar jumps once.
- Ticks and grid only for what is in sight (today's loops would make 400,000 for this lesson from near).
- **The reader belongs to the line**, and is kept once, in the store; text and timeline both follow it.

**To be shown before the rest of M2:** one bar on the engine's timeline whose beginning and end can be pulled, and undone.

## 5. Lines of code

By hand, without tests, demos and what is generated. In brackets what the two reviewers say, apart from one another.

| | Net | Stop and ask the user at |
|---|---|---|
| **M1.** Store, text, SDK, reading, the commands of the engine | −100 (Opus −230 to +120, Astra −120 to +260) | **−50** |
| **M2.** The engine's timeline draws the line; one reader; `StepsTimeline` goes | +200 (0 to +300, +190 to +530) | **+300** |

The first version said −400 and −10. That was wrong in the way the last one was: most of `line.rs` is the way in and out, and a good part of it stays (finding names, cues without words, touching only what is another). **So little code goes. What goes is the number of rules**: four words of a language in the text, nesting, two kinds of ends, a way back, pace, ids in the text, steps made by writing, and a second timeline.

**M1 is done when** the lesson and the map of Iron are turned into it by a script that is thrown away, with the film's seconds as lengths, and the pictures at each second are those of today; but not inside the 12 sweeps that used `over`, which shared by steps and not by time. Those are looked at one by one.
**After M2 the user tries it by hand.** Then a scene that nobody prepared for, in Iron and on a plain page, and changed by others.

## 6. What is not in it

- **Record, Keep and Reset.** Decided on after the user has tried M2. To keep in mind (Astra): a value recorded at the end of a cue of 0.3 s must be seen at once as it was left, so the move ends there, and does not take the usual 0.9.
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
| An agent that corrects a comma puts the cues in another order, also for the other text | both | an act of its own (§3) |
| A bar that was pulled is undone by an agent, without a word | both | one guard (§3) |
| `with` is the next `over` | Opus; Astra for it | gone (§6) |
| One second of the line can be two pictures | both | a place is a cue and seconds in it (§2) |
| `soft` and `even` are a second vocabulary | Opus | the easings there are |
| Both ends on one node cannot be pulled | both | one leaf each for x and width (§4) |
| Values that a layout decides are accepted and do nothing | both | refused (§3) |
| A page's own time, `focus`, export had been forgotten | both | §1, §3 |
| Record at a short cue | Astra | out, with a note (§6) |
| The numbers | both | §5 |
