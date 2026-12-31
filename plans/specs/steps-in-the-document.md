# Lines of steps, and the texts that speak of them

**Status:** design, third version, 2026-12-30. No code before both council members expect it to hold. The first two (fe6fb176: 6/10 twice; f853541f: 7.5/10 twice) let the words say which steps there are. **Where:** PR #65.
**The goal it is held against** (user): [setups, lines and runs](../notes/setups-lines-and-runs.md).

**Decided by the user:** steps are objects, and text links to them. `until` is split in `over` and `until`. Record is one idea, for time and for steps. When words are put in another order, the line is checked as SolidWorks checks a rebuild, and what does not work is marked where it is.
*Try, then Keep or Reset* (§5) is fine for now.
**Proposed, not confirmed:** steps follow their words however those are moved (§2).

## The idea

**Store what is a fact, as ordinary nodes. Work out the rest when it is asked for.** Making, moving, nesting, deleting, copying, undoing and syncing steps are what they are for any node. Nothing is deleted, mended or written back because something else changed.

## 1. The line

```
line "how a clutch works"
  step  #12
    change  #7.x → 8     over? until?
    step  #14            (a step in a step)
  step  #15
narrative → line
  paragraph  "It [rolls](#12) and then [stops](#15)."
```

- **`line`** is a root, with `step`s in the order they happen. A narrative has a Ref to its line; two texts can speak of one line, and a line needs no text.
- **`step`**: a name, `page` (the composition it is about), `focus`. In it, in order: `change`s and other steps.
- **`change`**: a node like a `clip`: a Ref to the thing, the property, the value; `over` and `until`, Refs to steps. Each change has its own, so its row in the timeline can be pulled by itself, and later it can have keys.
- Everything that is pointed at is a Ref, so what follows references today (undo beside a peer, deleting, copying) follows these.

**What is seen at a place** is one formula. The changes are layers, in the order of the line. Each has a weight, from 0 to 1 during its step (or up to the end of `over`), and back to 0 during the step `until` names. From the bottom up, the value is mixed towards each layer's by its weight; a switch or a word is the layer's
while the weight is over 0 and its return has not begun. The bottom is what is seen without the line, clips included. So a return goes to whatever lies beneath by then, and one that ends under a later change is not seen. `held` and its guess go.

## 2. Words link to steps

A link is a mark, `go`, with a step's id, like the mention of a thing. A step has none, one or many. Links may cross; that means nothing. **Copied words are links to the same step. Deleted words delete no step.** Enter in the middle of a link leaves two links to one step. So the editor has nothing to name, split or mend.

**Steps follow their words.** When an edit of the text by a person or an agent here changes the order of links, the same transaction puts the linked steps in the order of their first links: among siblings, in the places those had. Steps without words stay where they are; nesting is not touched. Typing changes no order and moves nothing.
*Tried* (`/tmp/held/follow-probe.py`): 47,000 random edits, cutting, pasting, copying and dragging any stretch, nested and wordless steps among them: always in agreement after, nothing lost, and typing or copying never moves a step. It is a sort, about ten lines.
The other way does not hold: a step moved in the timeline leaves the words alone, for no one can rewrite those. Then the check (§4) says so.

- **View blocks** link to a step too: what they set are that step's changes, and it takes no time. So every place in a line is a step.
- **A step without words** is a small mark in the text after the words of the step before it, not text itself. When the last link to one goes, the mark is there at once, with *Delete the step*.
- **A model** reads and writes `:go[It stops.]{#15 x=3}`, and `::step{#14 x=3}` on a line of its own for one without words. An id: that step, with these changes. No id: a new step after the one linked before it. Ids are looked up once, for a whole edit. Writing a whole narrative anew takes away the steps it no longer names, and the reply says which.
- Pasted in another text of the document it is a link as before. In another document it is plain words.

## 3. Making a step

- **+ in the timeline** makes one after the step one stands in, and turns Record on (§5). What one does goes in. + again is the next.
- **Words selected**, and *Make a step*: one, linked, in the place the words have.
- **Keep**, after trying something (§5).
- An agent, by text or by ops.

## 4. The check

Worked out with the story, after every edit; nothing about it is stored, and it stops no one. A step that cannot be carried out does nothing, and the others go on. Putting the words back clears it.

| Degree | When | Example |
|---|---|---|
| **Broken** (red): it does nothing | what it changes is gone, or cannot have this value | the ball was deleted |
| | the step at the other end of `over` or `until` is gone, or comes before it | "until it stops" was moved in front of "it rolls" |
| **Without effect** (amber): it happens, and nothing is seen | the value is so already, all through the step | a part is hidden before it was ever shown |
| | the thing is hidden from its beginning to its end | a part moves before it appears |
| **Out of order** (grey) | words and steps are in another order | a step was moved in the timeline |

- **It is said at the place that is wrong**: at the link that begins, at the words where the change ends, and at the block in the timeline. The panel's head counts them and goes to the next.
- **The cause, not its consequences.** Each step is compared with what the ones before it leave. A hide that was moved away is amber; the steps after it are not.
- Where the value beneath cannot be known (a live simulation, a clip) nothing is said.
- Each has its ways out, by hand: *Put it after "it rolls"*, *Take the end off*, *Delete*. For the last degree: *Order the steps by the words*.
- An agent gets the list for what it wrote in the reply. What it writes that is broken is refused, as now.

## 5. Record: what I do goes into where I stand

One button, one coloured frame, and a chip that names the place ("Recording into step 2").

| Where I stand | On | Off |
|---|---|---|
| a time on a timeline | a key there | the animation that is there, or the thing itself (as today) |
| a step | a change in that step | a value the line has set: **tried**. Any other: the thing itself, as always |

- **Tried** is `value, place` in the run, unsaved. It is shown until a later step sets the same, or one goes back to before it. The thing says "4, step 2 says 8", with **Keep** (Record afterwards: into the step one stands in) and **Reset**. If it is the last thing one did, undo takes it back.
- **The time of a composition the line drives** is the same: a drag on its ruler, or play, is a try; with Record on it is a change of time in the step.
- Record is a person's own, unsaved, off at first. Agents and peers say what they write to.
- **One place decides**, for a drag, a typed number and a slider alike: leaves and values in, ops or tries out. The hook in `commit_gesture` goes into it. (Today a number typed with Record on goes beneath the clip and nothing is seen: 77 typed, still 200.) The state editor keeps its own for now.

## 6. A run

`Run { line, at, far, trail, going, tried }` in the store, unsaved, and `on`: which run has the page. A text panel or the timeline asks for a run of its line. A run that is not on is a bookmark.

- `at` is a step, or none: not begun. In a step that has others, `far` counts across them. **It is written only when someone goes somewhere.** `trail` is what lay before it then; if `at` is gone, the reader stands at the end of the last of `trail` that is there. When it is back, so are they.
- The store plays: to a step, or through a paragraph's. Another run turned on ends that.
- The shell hears by an event of its own: who, at, far, the seconds that are left, and a number that goes up when someone *asks* to go somewhere; one module holds it, and a panel that opens late asks for it as it is. The view follows when the number goes up, never because of an edit.
- A run is stopped when no open panel has its line; hidden tabs are open.

**What it shows** is made whole, at one place, after a transaction has closed: apply, undo, redo, replay, and once after a batch of sync. Leaves go to the graph as now. **The time of a composition** is one function: what is tried, else what the line says, else the time of the one it is shown in if that is driven, else its own. Clips, machines, clocks and the
transport ask it. No clock is written; its own time stands still beneath, and is what it goes back to.

## 7. What goes, and how much

`own_steps`, `whole_steps`, `wholeSteps`, `stepId`, `gos`, the JSON of a mark, `resolve` by matching words; `here`, `far`, `came`, `stands`, `reader`, `open`, `playing`, the loop in `part()`; `Story::moved`, `held`; `move_playhead`, `give_back`, `Reading.times`, `theirs` and what feeds it. Schema 34.

In parts, each with its tests first and each measured: **A** the one time, tries, the one place for writes, the point after a transaction, layers (no change of format; if it does not come out clean, stop). **B** line, step, change, links, following, markdown. **C** run, event, panels. **D** the check, +, Record, Keep.
**Size**, hand-written without tests, over 606746d0: A to C at most +200. D is new and at most +250. Over either I stop and ask.

Along the way: a block typed before its insert was answered is inserted twice; a panel that is closed loses its last words (both found by Astra).

## 8. Tests, before the code

1. **A second, naive reader of lines**, from this page and not from the code: values at the beginning, middle and end of every step, with `over`, `until`, nesting, absent facets, clips beneath, times. Compared after every random edit, undo, redo, try, play and seek.
2. **Following**: the probe above, against the store and the real editor, with random waits; a step moves only when its words did.
3. **The check**: each row made, seen, and cleared by putting things back; with random lines, "without effect" is compared with the naive reader before and after.
4. **Where a change lands**: every way of changing a value × every row of §5: what is seen after it is what was entered. Nothing in the document changes for a try.
5. **Times**: own, shown, leaf, clip and machine of every composition after each action, in one another, playing or not; a clock made meanwhile; Esc. After a stop all own times are untouched.
6. **Out and in** as a model writes: with ids no ops; without, the same line.
7. **Panels**: a model of several, opened, closed, hidden, switched, late. No panel shows it: nothing is left.
8. **Two clients, and a load from snapshot and log** at any point: always a line, the reader where they were.
9. **By hand, one each**: the defects of the four rounds so far, as a list in the test file.

Each is run once against today's code, or with its rule taken out, to see it fail.

## 9. Toward setups, lines and runs

| There | Here | Left open for it |
|---|---|---|
| **Place** | a composition | |
| **Setup** | what a view block's step sets | a named one; a step that goes *to* it |
| **Change** | `step` with its `change`s | kinds; recorded: Record makes them, and a playthrough is a line |
| **Line** | `line`, apart from its texts | branches |
| **Run** | `Run` | its own memory and clock. Until then a reader who moves something the line does not set changes the document |
| Cut or continue | always continue | on a step |

**A lesson as a component** (user, 2026-12-30: "entire lessons will become like components someday": a source, and variants or instances of it, where editing an instance is a diff on the source). A try is the smallest form of that: a value over the line's, held by one run and not saved. An instance is the same, saved: Keep then has two places to go, this
instance or the source. Because line, step and change are ordinary nodes, the instances and overrides Iron has for components are what to use, not a second kind. Whether a `line` can stand in a definition as it is has not been tried. To keep in mind while building: `tried` is keyed by what it lies over, as an override is.

**Time** ([steps-and-time](../notes/steps-and-time.md)): a step gets a length, a `change` gets keys, `far` is mapped by the lengths, and where one stands is a step and a time in it: then both rows of §5 are one. The engine's timeline draws the line. Nothing of §1 is replaced for it.

## 10. What the attacks said, and where it is answered

| Found | Now |
|---|---|
| Which of two is the copy; crossing; Enter and the pause; steps without words; ids from elsewhere | There is nothing to decide: words are links |
| Undo does not know a peer's words use a step | A Ref in a change; for a link in text, the step's node is found gone, and the link says so |
| A version in the history does not say whose value it is | Tries are not in the document |
| Leftovers dropped on load | None are |
| `over` and `until` overlapping, over a clip, one end for two rows | Layers; ends belong to a change; the check |
| Machines, late clocks, one page of several taken | One function for time; a try is one page's |
| Same id twice after two people moved words | Two links to one step |
| Two people move steps in the line at once | As for any node: one order, the same for both |

## Not in it

Offsets of marks when two people edit one paragraph (as for every link today); one text with several lines; ties to words; branches; a run with its own copy.
