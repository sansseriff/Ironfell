# Cues and moves

**Status:** design, first version, 2026-12-31. Nothing of it is built. To be attacked by the council before any code. **Where:** PR #65, in place of parts C and D of [steps-in-the-document.md](steps-in-the-document.md).
**Why:** [things, moves and cues](../notes/things-moves-and-cues.md): a lesson of 432 steps, and one scene that agents built twelve times in six ways. **Held against:** [setups, lines and runs](../notes/setups-lines-and-runs.md).

**The user has decided:** steps are objects and text links to them. Pages are made of named parts. Record is one idea for time and for steps; *try, then Keep or Reset* is fine for now. Lessons will be components one day. The step system "adds far too much complexity for what it gives you".
**To be confirmed by the user:** no step inside a step (§7).

## 1. The idea

What an animation leaves behind when it runs is a list: this thing, this property, to this value, from when, for how long. **That list is what is stored**, one entry a node. Whoever wants to loop or calculate writes the list with a program, as agents write all else.

```
line
  cue "three"     on a page   length? 
    move  taken → 0      at 0     for 0
    move  taken → 3      at 0     for 1.05   soft
  cue "sweep"     length 2.6
    move  winding → 2    at 0     until the end of cue "grows"    even
```

- **A line** has cues, in the order they come. A narrative points at its line.
- **A cue** has a name, which is the only one of that name in its line; the page it turns to, if it turns one; what it brings into sight (`focus`); a length, if one is given; and its moves.
- **A move**: of what, which property, to what value; `at`, seconds after its cue begins; `for`, how many seconds it takes, or `with`, a cue at whose end it is done; `soft` or `even`.

Three nodes, as now (`line`, `step`, `change`): `change` loses `over` and `until` and gets `at`, `for`, `with`, `way`; `step` gets `length`. Schema 35.

## 2. What is seen

**The seconds of a line.** A cue is as long as it says, or else as the last of its moves takes (one done `with` a later cue does not count; if a cue has no other, it has to say a length). It begins where the one before it ends. So every move has a beginning and an end in seconds of the line. These are worked out and not stored: what is put in between makes all after it later.

**The value of a property**, at a moment: the moves of it that have begun, in the order they begin (then that of the line), each laid over what is beneath by how far it has come, from 0 to 1. At the bottom is the page without the text. That is the formula of today (`worth`) without its way back. It follows:

- A move goes from wherever the thing is. `for 0` sets it at once. Words, and true and false, change when the move begins.
- One that begins while another of the same property goes on takes over smoothly.
- The same moment is the same picture, whichever way one came.

**The reader** is at a cue, so many seconds into it. → plays the next cue and stops at its end; pressed during that, it goes to the end at once and on. ← goes to the end of the cue before. A cue that turns a page and takes no time is passed on the way.
**While the reader waits, the seconds of the line stand still,** and with them a move that goes on past its cue. What should go on by itself meanwhile (an engine) has a clock of its own, and a cue switches it on and off, as now.

## 3. How it is written

The text knows names and nothing else. They are ordinary links of markdown:

```md
::view[The machine.]{#start show=machine}

So [wind up three seconds of it,](#three) and the transform is [three of these arrows.](#arrows)

::cue{#again}
```
```js
tx.createNarrative('The transform', text, {
  three:  [[0, 0, { taken: 0, 'strip.lit': 1 }], [0, 1.05, { taken: 3 }]],            // [at, for, what, way]: soft if it says nothing
  arrows: [[0, 0.8, { 'others.slid': 1 }]],
  sweep:  { length: 2.6, moves: [[0, 'grows', { winding: 2 }, 'even']] },             // for: seconds, or the cue it is done with
});
```

- `iron.narrative(name)` gives the same two back, and `tx.setNarrative(name, { text?, moves? })` takes them. `moves` names the cues that change; the others stay. `three: null` deletes a cue, and its link is words again.
- **The name is who the cue is.** No ids in the text. The same name twice is two links to one cue. A new name is a new cue.
- **When a text is written anew, its cues take the order of the words**, and a cue without words goes with the one before it. (Today moved words move nothing, and an agent has to delete a step and write it again.) When a *person* edits words the cues stay where they are, as now; that they stand in another order is said.
- A cue whose words are taken away stays and still happens; the reply names it. `::cue{#name}` is one without words.
- Refused, each with a reason: a thing or property that is not there, a value of another kind, two properties of a name in one entry, `with` a cue that ends before the move begins, a cue that only has such moves and no length.
- What is made of it is the nodes of §1. Read back, entries with the same `at`, `for` and way that follow one another stand together.

## 4. The timeline

**There is one timeline, the one the engine draws.** With a text being read it shows the line: a row for each property that is moved on the page one is at, grouped by thing; a bar for each move; a mark with its name for each cue; the playhead where the reader is. Without, it shows the page's clips, as now. `StepsTimeline.svelte` and the switch between steps and seconds go.

- Pull a bar: its `at`. Pull its end: its `for`, and a move that was done `with` a cue gets seconds. Pull a cue's line: its length. Each is one value of one node, bound as a clip's bar is, so undo, snapping and peers are what they are for clips.
- A bar that is pulled before its cue begins stays at 0: to move it to another cue is to drag it over that cue's name.
- Press a bar: the thing is selected. Select a thing: its rows are marked.
- The place of the reader is kept once, in the store; text and timeline both follow it (this was part C).

## 5. Record

As §5 of [steps-in-the-document.md](steps-in-the-document.md) has it, with this for "a change in that step": where the cue one stands in moves the property already, the last of these moves gets the value; else a new move, `at 0 for 0.9 soft`. Recording is at the end of the cue one stands in. Keep and Reset as there.

## 6. What goes, what comes

| | Away | New | Net |
|---|---|---|---|
| `line.rs` (1,078): `over`, `until`, steps in steps, ids and changes between braces, both ways | −560 | +230 | −330 |
| `reading.rs` (632): the way back, `pace`, places across nested steps | −90 | +60 | −30 |
| `narrative.rs`, `facet.rs`, `types.rs` | −90 | +70 | −20 |
| The SDK and its guide: `pace`, the page on braces | −45 | +95 | +50 |
| Editor, panel, `convert.ts` | −120 | +50 | −70 |
| **M1, all of that** | **−905** | **+505** | **−400** |
| `StepsTimeline.svelte`, the switch, `telling` | −370 | | |
| The line in the engine's timeline, one place of the reader | −60 | +420 | |
| **M2** | **−430** | **+420** | **−10** |
| Record into a cue, Keep and Reset | | +250 | |
| **M3** | | **+250** | **+250** |

Without tests and demos. **These numbers can be wrong as the last ones were** (part B: estimated +80, came to +960, for the ways in and out were not counted). They are counted here, from the functions that are there. So: M1 is not done while it is more than +0. M2 and M3 stop at +250 each, and the user is asked. If `line.rs` does not get smaller, the design is wrong, and not the estimate.

**Each part stands by itself**, tests first, and is measured:

- **M1.** Store, text, SDK, reading. The lesson (432 steps) and the map of Iron are turned into it by a script that is thrown away; the film's seconds become lengths. The pictures at each second have to be those of today. `steps.ts` and the tests of the narrative are written for it.
- **M2.** The timeline.
- **M3.** Record. Then the user tries it by hand, and it is compared on a scene that nobody has prepared for.

## 7. What is not in it

- **A step inside a step.** The user wanted it (2026-12-30: "you can always have steps inside of steps"). In 432 steps nobody made one. What it is for, one thing going on across several others, is a move done `with` a later cue; what is a chapter is a heading. If it is wanted later it is a cue that is a parent, which nothing here forbids.
- **The way back of `until`.** 10 of 432 had one. The later cue sets the value.
- **A scene from its beginning.** Forgotten resets were the commonest slip, whatever it was written in. A page that is turned to could begin as the document has it, and a cue could say so. Open, and to be decided after M1.
- **Programs that give moves while they run.** Agents calculate them when they write. If a move has to follow a slider, it is a formula or a program in the part.
- **"Begins when that one is done", conditions, repeats.** Whoever needs them writes the list with a program. This is the line that is not crossed.
- Offsets between words and seconds, a voice, branches, several lines at once.

## 8. Attack it here

1. Standing still while the reader waits (§2). A sweep of 9 s under three cues stops three times. Is that right, and what would be better that keeps "the same moment is the same picture"?
2. Names as identity (§3): two people, undo, a name changed in the text, text pasted into another lesson, two chapters that both say `peak`.
3. Cues take the order of the words when an agent writes, and not when a person types. Is the seam where bugs will come from? What of two texts on one line?
4. `with` another cue: the only tie. Does it pay for itself, or is it the next `over`?
5. Seconds worked out of lengths: a cue is put in, deleted, or made longer by a peer while someone reads, or drags a bar.
6. Is a list of moves the right thing to store at all, against a script as the source, or clips on the page's own timeline that cues point into? Clips exist, with keys, curves and an editor. Why is a line of moves not simply that?
7. The table of §6: which of these numbers is wrong, and what did it leave out?
