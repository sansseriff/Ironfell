# Steps, and who reads them

**Status:** second version, 2026-12-30, attacked twice (7.5/10 twice, no). **Its foundation is replaced, see the next section; §1, §2 and §5 below no longer hold.** A third version is to be written from it. No code yet.
**Where:** PR #65. **The goal it is held against** (user): [setups, lines and runs](../notes/setups-lines-and-runs.md).

## What the third version starts from

The user, 2026-12-30: *steps are objects, so we need a way of creating them; text is just something that links to steps.* And: *why would you not save a change that was made in the software?*

Versions one and two made steps objects but let the words say which there are, in which order and in which other. That is where the trouble with copies, crossings, splitting, steps without words and leftovers came from. The older notes had it right: a line is an ordering of changes, *with* commentary
(setups §3); a move is a row of its own (narrative note §5.3). [steps-and-time §1](../notes/steps-and-time.md), "a step is stored as a mark in the text", departed from them.

- **A line is a tree of `step` nodes**, in the order and nesting of the document's own tree. Making, moving, nesting, deleting, undo, copies and sync are what they are for any node.
- **Words link to a step**, as they link to a ball. A step can have no link, one or many. Copying words copies the link. Deleting them deletes no step. Links may cross and mean nothing by it.
- **A step is made** (proposed): with + in the timeline; from what one just did; by selecting words, which makes one and links to it; by an agent.
- **What one changes while a text is read**: see *Record*, next.
- **Open: paragraphs that are moved.** Do their steps move with them? Proposed: yes when the paragraph is dragged as a block; no when words are cut and pasted. Where words and steps are in another order, the text shows it and one press puts it right.

### Record (proposed 2026-12-30, asked for by the user as a generalization of the button of the timeline)

**Record on: what I do goes into where I stand.** One button, one coloured frame, and a chip that names the place.

| Where I stand | On: a change writes | Off: a change writes | Today |
|---|---|---|---|
| a time on a timeline | a key there | the animation that is there, or the thing itself | built (`key_ops`, in `commit_gesture`) |
| a state of a component | that state's look | the state editor has no off | built (`machine::record`, in `apply`) |
| a step | that step: its value for this, or a new change in it | **a value the text has set: tried, not written.** Any other: the thing itself, as always | no: it is written beneath the text's value |

- **Tried** is `leaf → (value, place)` in the run, unsaved. It is shown until a later step sets the same, or one goes back to before it. The thing says so: "4, step 2 says 8", with **Keep** and **Reset**. Keep is Record afterwards: it writes the value into the step one stands in. Undo takes a try back first when it is the
  last thing one did. This replaces the notes on who wrote what, and no history is looked at, for the document is not written.
- **A step is made by recording**: + makes one after this one and turns Record on; what one does goes in; + again is the next. No words are needed.
- The ruler of a composition the text drives is the same: off, a try; on, `time=` in the step.
- When a step has seconds, where one stands is a step and a time in it, and the first and the third row become one.
- Record is a person's own, unsaved, and off at first. Agents and peers say what they write to and are not redirected.
- **One place decides**: leaves and values in, ops out, for each way a person changes a value. Today there are two hooks and a way past them: with Record on, a number *typed* for an animated shape is written beneath its clip and nothing is seen to happen (tried 2026-12-30: 77 typed, still 200; dragged, 77 and a key). That is the same defect
  as the slider beneath a step. The two hooks go in the same change; the state editor keeps what it does.
- **Not solved by it**: a reader who moves something the text does not set still changes the document. That takes a run with its own copy.

## The idea

**Store what is a fact. Work out the rest when it is asked for.** Nothing is deleted, moved on, mended or written back because something else changed.

| Fact | Kept in |
|---|---|
| The words, and which are in which step | the block, as one leaf |
| What a step does | a node, `step` |
| Where a run is, and which run has the pages | the store, unsaved (`Run`) |
| What someone wrote while it was read | the run |

Worked out: the order and tree of steps, where a reader stands, what every leaf and every page's time is.

## 1. The text is a tree

`richtext.body` replaces `text` and `marks`: a list of runs, `"The "`, `{"t":"ball","b":1}`, `{"val":"#7.x"}`, and `{"step":"#12","body":[…]}` with runs and steps in it. No offsets.

- Steps are in one another or beside one another. They cannot cross, and two on the same words are one in the other. That is the tree [steps-and-time §1](../notes/steps-and-time.md) asks for.
- Words, looks and nesting are one leaf, so they are changed, undone and synced together, or not at all.
- An empty `body` is a step without words, with a place in the order: footage, later.
- Bold or code across a step's edge is a matter of each run, and never cuts a step. Markdown is written and read by going down the tree, always `:go[…]` around the looks.

**The editor keeps marks** (`go` with the step's id), for ProseMirror edits those well. One function makes a block's tree of them: a step goes from its first to its last run there, so what is put in the middle is in it; of two that cross, the later is cut
where the earlier ends. *Tried:* 60,000 random edits (typing, Enter, joining, bold, code, values, cut, copy, paste, plain text, drags of halves): always a tree, no word lost, back and forth the same, and no step gone but by an edit that took its words.
The block kind `code` keeps `go` too.

## 2. `step` is a node

Child of the narrative that has it: its home, which means nothing else. `step.set` (JSON, as now, with one Rust type that reads, checks, lists and writes it), `step.focus`, `step.over`, `step.until` (Refs), `name`.

- **A step that no text mentions is not in the story.** It is not deleted, so undo, a cut and a paste, two rewrites in one transaction and a sync that winds back find it. Those left over are dropped when a document is loaded, where no history can want them.
- **Which step a mention is** is decided at one place, the planner of narrative edits, with the whole final text before it:
  a mention of a step of this narrative is that step; a second one is a new step with the same contents, and of two the one that was pasted is the second; one of any other id is new. What is pasted carries what the step said when it was copied. When two
  copies are tied, the copies are tied to one another.
  So a move by cut and paste, or a drag, is the same step. Enter in the middle of a step makes two.
- **Raw ops, undo, replay and peers need no rule**: whatever they leave is a story. A mention of nothing is plain words.
- **A model reads and writes ids**, for blocks and steps: `:go[It stops.]{#12 as=stops}`. The same text written back is no op. Without ids it is a new text.

**`over` and `until`** (decided by the user):
- `over=stops`: how long the change takes, up to the end of that step. Without it, its own step.
- `until=off`: how long it holds, for any value. In the step `off` it goes back to what lies beneath by then: a number eases back during that step, a switch flips as it begins. That is a change like any other, so `held` and its guess by the kind of value go.
- A name that is not in the story: the change ends with its own step, and the step says what is wrong. Nothing holds for ever by accident.

## 3. A run

`Run { line, at, far, trail, going, theirs }` in the store, unsaved, and `on`: which run has the pages, one fact. A text panel asks for a run of its text and gets the one there is; **nothing takes for granted that a line has one**. A run that is not on is a bookmark.

- `at` is a step or a view block, by id; none: not begun. A story's places are its steps and view blocks in their order, each with a beginning and an end, so two view blocks in a row are two places.
- **It is written only when someone goes somewhere.** `trail` is what lay before it then. If `at` is not in the story now, the reader stands at the end of the last of `trail` that is. Undo, a rewind of sync, a rewrite: when the step is there again, so are they.
- In a step that has others in it, `far` counts across those.
- **The store plays**: on to a step, or through a paragraph, each step in its own time. If the goal is gone it stops where it is. Another run turned on ends it.
- **The shell hears of a run by an event of its own**: who, at, far, in how many seconds, and a number that goes up when someone *asks* to go somewhere. It is sent when a step begins and not for every frame; panels let the line under the words run by themselves, as now.
  One module holds the last one. Panels and timeline show it. The page and focus are followed when the number goes up, never because of an edit. A page is not opened over the text that asked.
- A run is stopped when no open panel has its text, hidden tabs being open: one place, by id.

## 4. What a run lays over a page

`Shown { leaves, times }`, made from the story at the place, whole, each time. One place makes it, after a transaction has closed and never within one: after apply, undo, redo, replay, and once after a batch of sync.

- **Leaves** go to the graph as now (`ProducerId::READING`).
- **Times:** the time of a page is what the run says, or else its own (`playhead()`, the one function clips, machines and pages ask). A page shown in one the run drives has that one's time, unless the run drives it too; of two that show it, the first in the story. All of it is
  worked out. **No clock is written.** The clock's `t` shows the same through the graph, and following a clock into the pages it shows is not done for a time that is laid over.
- **Playing:** a page whose time is laid over does not run by itself. Its own time stands still beneath.
- **Taking it:** seek, play, and a drag on the ruler are one function: the page's own time becomes the one that is *shown*, and the run lets go of it, until a later `time=`, which starts from there.

## 5. What someone writes meanwhile

A write by a hand, an agent or a program here lies over the text from that place on, until a later step sets the same. The run notes `(leaf, place, version)`. A note counts as long as that transaction is not undone, which is looked up in the history. So after an undo the one before
counts, or the text. Letting go at the value the document has already is noted too, without a version. What undo, redo and peers write is no hand's.

## 6. What goes, and how much

Offsets and all that cuts by them, `own_steps`, `whole_steps`, `wholeSteps`, `gos`, `stepId`, `resolve` by matching words; `here`, `far`, `came`, `stands`, `reader`, `open`, `playing`, the loop in `part()`; `Story::moved`, `held`; `move_playhead`, `give_back`, `Reading.times`. Schema 34, no reader of the old.

Three parts, each with its tests first, each measured: **A** page time, writes, and the point after a transaction (no change of format; if this does not come out clean, stop); **B** the tree, `step`, the planner, markdown; **C** runs, the event, the panels.
Hand-written code without tests may not grow over 606746d0. At +200 I stop and ask. A small one along the way: a block that was typed before its insert was answered is inserted twice (found by Astra).

## 7. Tests, before the code

1. **A second reader of stories**, 40 lines, naive, written from this page and not from the code: values at the beginning, middle and end of every step, with `over`, `until`, nesting, view blocks, absent facets, times. Compared after every random edit, undo, redo, write, play and seek. Debug assertions on.
2. **What was let go stays**: after a write, its value is what is seen; after its undo, what was seen before.
3. **Steps by label**: each edit says which steps may go, be made or change. Formatting and inserting change none. In ProseMirror with its real commands and clipboard, and against the store.
4. **Out and in**: with ids no ops; without, the same story.
5. **Clocks**: own time, shown time, leaf and clip of every page after each action, with pages in pages, two of them showing one, playing or not. After a stop all own times are untouched.
6. **Panels**: a model of several with a made-up host: open, close, rename, hide, switch, play. No panel shows it: nothing is left. Whoever asked last has the pages. A step that is played ends.
7. **Two clients**: rewind and reapply, edits of the same block, undo after a peer. Always a story, and the reader where they were.
8. **By hand, one each**: the defects of both rounds and of both attacks that these do not make by themselves; `inf`, names like `time`, work for one place of a drag.

Each test is run once against today's code, or with the rule it guards taken out, to see it fail.

## 8. Toward setups, lines and runs

| There | Here | Left open for it |
|---|---|---|
| **Place** | a composition | |
| **Setup** | a view block's `set`, without a name | a setup as a node; a step that goes *to* one |
| **Change** | a step: an arrow of 0 to 1, by itself and in others | kinds, recorded or authored; a home and not an owner, so a second text can mention it: the planner would have to learn that, and nothing else |
| **Line** | a narrative, whose order is the text's | branches |
| **Run** | `Run`: line, place, what it lays over, what was written in it | **its own memory and clock.** Now all runs share the page's. What a run does is in one `Shown`, made for one run, so it can one day be laid over that run's own copy and not the page |
| Cut or continue | always continue | on the view block |
| Played, presented, free | presented, and played step by step | seconds move `far`; `free` is no run on |

**Time** ([steps-and-time](../notes/steps-and-time.md)): a step gets a length, and `far` of a step that holds others is mapped by theirs: one function, which counts them as equal now. A change that needs keys becomes a clip under its step; the others stay in `set`. The engine's timeline takes
spans from the story as it takes them from clips. That needs clips to have another home than a page and is work of the next PR, not a line in this one.

## Not in it

What a drag means while one reads (it edits the document, as today); theme colours in steps; a step that is in two texts; words as anchors for ties.

## After the second attack

The rows on copies, leftovers, notes and steps without words are answered by the new foundation. Those on `over`/`until`, page time, loading late panels and sync still count.

Opus and Astra, apart from one another, tried it (scratch copies of the store, the real ProseMirror). **Holds:** page time that is worked out (own times came back exactly), one run, a place that nothing has to mend, one leaf for the words. **Does not hold**, found by both: three
places where the design throws away what it needs later. The answers proposed here take rules out where that is possible; they replace what is said above.

| Does not hold | Proposed |
|---|---|
| **Which of two is the copy** cannot be told from the final text: a copy pasted into the same paragraph wraps what lies between (§1, §2) | The editor names it when it goes in: what is pasted, dropped, or split off by Enter, and whose id is still in the text, is a new step at once. Whoever comes later never renames. Of two mentions with one id (two people moved it), the first counts; the other keeps its words and says so |
| **A version in the history** does not say if a write still stands: redo, merging, sync and a full history all change it (§5) | No history. A note is `leaf → (place, the document's value before)`. A write or redo by someone here makes or keeps it; an undo that brings back that value takes it away; going to a place before it lets go of it |
| **Dropping what is left over on load**: the log, an unsent write or a peer may still want it (§2) | Never dropped |
| **`over` and `until` at once, in one another, over a clip** (§2) | One formula. Changes are layers in the order of the text; each has a weight that rises over `over` and falls during `until`; the value is mixed from the bottom, which is what is seen without the text, clips too. An `until` that does not come after the end of `over` is an error, and is left out |
| **Taking the time of one page** among pages in pages (§4) | Taking any takes all: each page keeps the time it shows, and the run drives none until a later `time=` |
| **A step without words** has no place in the editor (§1) | Not in this PR. A block may be named wherever a step may, so that a longer step needs no second kind of reference |

While building: ids for an agent's edit are decided once, for the whole edit; a paste carries where it came from; step ids in a body are references that remote undo sees; machines and `ensure_clock` ask the one function for time; a panel that opens late asks for the run as it is now; an editor
that is closed sends its last words. Tests to add: who surrounds whom after each edit; random waits for the store; redo, merge and a full history; back to before a write; snapshot and log; a drag on the ruler, Esc, a clock made meanwhile, a machine.

**Size:** neither believes "no growth"; Opus expects +100 to +250.
