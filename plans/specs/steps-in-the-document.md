# Lines of steps, and the texts that speak of them

**Status:** design, fourth version, 2026-12-30: **8.5/10 from both council members, "build it"**, with the last corrections of both in this text. Being built in four parts, A to D: [§7](#7-the-parts-it-is-built-in-a-b-c-d). **Where:** PR #65.
**The goal it is held against** (user): [setups, lines and runs](../notes/setups-lines-and-runs.md).

**Decided by the user:** steps are objects, and text links to them. `until` is split in `over` and `until`. Record is one idea, for time and for steps. When words are put in another order, the line is checked as SolidWorks checks a rebuild, and what does not work is marked where it is.
*Try, then Keep or Reset* (§5) is fine for now.
**Proposed, not confirmed:** words that are moved leave the steps where they are; the check says so, and one press puts the steps in the order of the words (§2).

## The idea

**Store what is a fact, as ordinary nodes. Work out the rest when it is asked for.** Making, moving, nesting, deleting, copying, undoing and syncing steps are what they are for any node. Nothing is deleted, moved, mended or written back because something else changed, without exception.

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

**Where a change may end.** It begins with its step. `over` ends with a later step, or with its own if there is none; `until` names a step that begins at that end or later. Neither may name a step it is in or that is in it, or one of another line. All else is broken (§4), and only that change is left out, not its step.

**What is seen at a place** is one formula. The changes are layers, in the order of the line; those of a step lie beneath those of the steps in it. Each has a weight, from 0 to 1 during its step (or up to the end of `over`), and back to 0 during the step `until` names. From the bottom up, the value is mixed towards each layer's by its weight; a switch or a word is the layer's
while the weight is over 0 and its return has not begun. The bottom is what is seen without the line, clips included. So a return goes to whatever lies beneath by then, and one that ends under a later change is not seen. It is worked out again when the place, the line or what lies beneath moves (a clip that runs). `held` and its guess go.

## 2. Words link to steps

A link is a mark, `go`, with a step's id, like the mention of a thing. A step has none, one or many. Links may cross; that means nothing. **Copied words are links to the same step. Deleted words delete no step.** Enter in the middle of a link leaves two links to one step. So the editor has nothing to name, split or mend.

**The line alone has the order, the nesting and the steps.** An edit of words changes links and nothing else, by a person, an agent or a peer. So how long someone waited, which text it was, and what was moved in the timeline before make no difference, and two texts can speak of one line.

When words and line differ, the text shows it (§4), and *Order the steps by the words* puts it right: it shows what will move and what that would break, is one transaction, moves nothing when they agree, and does not ask which words were moved. A step without words goes with the one before it. It moves steps among those they stand beside, never into another or out of it; what cannot agree so stays marked.
**They agree** when one who reads the text through meets the steps in the order of the line, each at one of its mentions; the words of a step in it count for a step. So a second mention, before or after, is no fault.

- **View blocks** link to a step too: what they set are that step's changes, and it takes no time. So every place in a line is a step.
- **The page is a matter of the line,** as all else that a step does: each step is about the page that was turned to last, whichever text did so. It is worked out by one rule (`line::pages`) for who reads, for the names in a text, and for a text that is written out. So a second text needs no view block, and a view block whose words are deleted still turns the page, and is seen as a ring.
- **A step without words** is a small mark in the text after the words of the step before it, or in front of a caption if that is a page, or of all; not text itself. Backspace behind it deletes the step, as it does a letter, but not one that another text has words for. When the last link to one goes, the mark is there at once, with *Delete the step*, which says if another text speaks of it.
- **A model** reads and writes `:go[It stops.]{#15 x=3}`, and `::step{#14 x=3}` on a line of its own for one without words. An id: that step, with these changes. No id: a new step, **after the last one that who reads the text through has met by then**, on the page that is shown there, and before what is in that and not met yet (so a look back does not put it early; *Make a step* does the same); `as=stops` names it, and others in the same edit can say `until=stops`. Changes with other ends are set apart: `{x=3; engine=true until=off}`. Ids and names are looked up
  once, for a whole edit, against the version it was read at. **No text takes a step away**, a new text for the whole neither: the reply says which steps have no words now, and still happen. To delete one is an op of its own; `line=new` starts another line and leaves the old one.
- Pasted in another text of the same line, or in one that has no line yet (it has this one then), it is a link as before. In a text of another line, and in another document, it is plain words. **An id is nothing in another document:** an imported text makes steps of its own, and what else it says by an id is left out and told.
- **What an agent writes over is what it read:** `iron.narrative` keeps the text it gave, and to write it anew when it is another by now, or was not read since the agent's last commit, is refused.

## 3. Making a step

- **+ in the timeline** makes one after the step one stands in, and turns Record on (§5). What one does goes in. + again is the next.
- **Words selected**, and *Make a step*: one, linked, in the place the words have.
- An agent, by text or by ops.

## 4. The check

Worked out with the story, after every edit; nothing about it is stored, and it stops no one. A step that cannot be carried out does nothing, and the others go on. Putting the words back clears it.

| Degree | When | Example |
|---|---|---|
| **Broken** (red): this change does nothing | what it changes is gone, or cannot have this value | the ball was deleted |
| | `over` or `until` end where they may not (§1) | "until it stops" was moved in front of "it rolls" |
| | something stronger decides the value: a layout, a formula | x of a shape in a stack |
| **Without effect** (amber) | taking the change out alters nothing, at any place in the line | a part is hidden before it was ever shown |
| **Out of order** (grey) | words and line do not agree (§2) | words were moved, or a step in the timeline |

- **Amber is worked out so**, with the formula of §1: the changes of the same value, with and without it, piece by piece. A change comes slowly, then fast, then slowly: that is two curves of the second degree which meet half way (`ease_in_out`). So a step is cut where a change of that value is half way, and in each piece the value is a polynomial of at most twice the degree that there are such changes. It is looked at in one place more than that in each piece, and to be equal there is to be equal everywhere (that three places in a step are too few, and one more than there are changes also: both found by Astra). Numbers, vectors, switches and words; of a colour nothing is said unless it is the same colour all along. To hide what is hidden is amber. To place a part before it is shown is not, nor is a value set again to outlast another's `until`. An `until` is looked at in the same way. Where what lies beneath runs, nothing is said. View blocks, which often say again how things are, are not counted.
- What is a wrong order to a teacher and changes something is not found, and it does not claim to.
- **It is said at the place that is wrong**: at the link that begins, at the words where the change ends, and at the block in the timeline. The panel's head counts them and goes to the next.
- Each has its ways out, by hand: *Take the end off*, *Delete*, and for the last degree *Order the steps by the words*.
- An agent gets the list for what it wrote in the reply. What it writes that is broken is refused, as now.

## 5. Record: what I do goes into where I stand

One button, one coloured frame, and a chip that names the place ("Recording values into step 2").

**Where one stands:** with a run on, at its step, and at no time of a timeline, also when that is open. Without, at the time of the timeline, as today. **Leave** (a button, Esc) ends the run: the pages are as the document has them. Before the first step one stands at none: Record waits, and + makes the first.

| Where I stand | On | Off |
|---|---|---|
| a time on a timeline | a key there | the animation that is there, or the thing itself (as today) |
| a step | a change in that step | if the line has set **any** value that this drag, number or slider changes: **all of it is tried**. Else the thing itself, as always |

- **One action, one outcome**, known before it begins and shown while it goes on: a value a try lies over counts as set by the line, and a whole try ends when any part of it does. It is never in part a try and in part an edit.
- **Recording is at the end of the step one stands in, and never takes one to another.** One goes to that end when Record is turned on, and when one comes to a step with it on. A change of this step that ends here is the one that is written, else a new one is made. If this step's change of that value goes on past it, or a step in it sets the value too, nothing is written, and the chip says where to go. So what is seen is what was entered. Keep follows the same rule.
- **Tried**: a stack in the run, unsaved, each a whole action. It lies over what the line had set there, and holds as long as that: to a later step that sets the same, or the step in which it goes back; not before the place where it was tried. Who goes where it does not hold, or leaves, drops it. The thing says "4, step 2 says 8", with **Keep** and **Reset**.
  - *Keep* writes all that is tried, of each value the newest, into the step one stands in ("Keep 2 values in step 2"), as one transaction; the tries go when that is done. It makes no step, and does not turn Record on.
  - *Reset* takes all of them off, and shows what the line says now.
- **Undo** takes back tries, latest first, as long as nothing was saved since; then the document's. **The order is that of what one did,** not of when it was saved: words typed before a try are sent before the try is taken. Any edit of one's own that is saved ends that: a try from before it is taken off with Reset. (Try 4, try 6, undo: 4. Keep, undo: what the step said, redo: 4.)
- **The time of a composition the line drives:** a drag on its ruler is an action like any other, on or off. Play is always a try, and never writes; Undo does not take it back and Keep does not write it.
- Record is about values. What one draws or deletes changes the document, and the chip says "values". It is a person's own, unsaved, off at first; it waits when its step is gone. Agents and peers say what they write to.
- **One place decides**, before keys and overrides are made of it, for every way a person changes a value: the values of one action in, one list of ops or one try out. The hook in `commit_gesture` goes into it. (Today there are three ways to a clip: a drag asks Record, the Inspector's fields always make a key, and what is set by a press on the canvas or by `inspect_set` goes beneath the clip, where nothing is seen of it.) Undo, replay, peers and agents do not pass it. Edits in the timeline itself change the animation, as now. The state editor
  keeps its own for now.

## 6. A run

`Run { line, at, far, trail, going, tried }` in the store, unsaved, and `on`: which run has the page. A text panel or the timeline asks for a run of its line. A run that is not on is a bookmark.

- `at` is a step, or none: not begun. In a step that has others, `far` counts across them. **It is written only when someone goes somewhere.** `trail` is what lay before it then; if `at` is gone, the reader stands at the end of the last of `trail` that is there. When it is back, so are they.
- The store plays: to a step, or through a paragraph's. Another run turned on ends that.
- The shell hears by an event of its own: who, at, far, the seconds that are left, and a number that goes up when someone *asks* to go somewhere; one module holds it, and a panel that opens late asks for it as it is. The view follows when the number goes up, never because of an edit.
- A run is stopped when no open panel has its line; hidden tabs are open.

**What it shows** is made whole, at one place, after a transaction has closed: apply, undo, redo, replay, and once after a batch of sync. Leaves go to the graph as now. **The time of a composition** is one function: what is tried, else what the line says, else the time of the one it is shown in if that is driven (of two, the first the line drives), else its own. A try that plays is moved on by the store. Clips, machines, clocks and the
transport ask it. No clock is written; its own time stands still beneath, and is what it goes back to.

## 7. The parts it is built in: A, B, C, D

All of it is one pull request, #65. Each part has its tests first, is measured, and is reviewed before the next.

| Part | What it is | What it is not yet | State | Lines, by hand, without tests |
|---|---|---|---|---|
| **A. What is seen while a text is read** | One time of a page. Layers over what lies beneath. What one changes where the text has set it is a try, and is not saved | Nothing on the page says that a thing is tried, and there is no Keep or Reset. Steps are still words | Built; four rounds, 7/10 and 7/10, open points in [solved-at-rest](solved-at-rest.md) | +490 |
| **B. Steps are objects** | `line`, `step` and `change` nodes, `over` and `until`; words are links; markdown in and out; schema 34 | The panels look as before, but for the dot of a step without words | Built 2026-12-31; four reviews, the last 8 and 8; what they found is put right | **+960**: 2,110 new, 1,150 away. The estimate was +80 |
| **C. One place of the reader** | A `Run` in the store, an event of its own; text and timeline both follow it | | | about +10: 100 new, 90 away |
| **D. What it is for** | The check, + for a step without words, Record, Keep and Reset, *Order the steps by the words* | | | at most +250, all new |

**The limit for A to C is about +1,000 (the user, 2026-12-30).** A and B are +1,270 together, so it is over, and C will take away less than that. The estimate of B was wrong by 700: it counted the three nodes and how a line is read, and nearly nothing for the ways in and out. Those are half of `line.rs` (980 lines, of which some 200 were in `reading.rs`): to find where a new step goes, to change a step that is there and touch nothing else, and to write a line out so that the same comes back in.

**B takes away** `own_steps`, `whole_steps`, `wholeSteps`, `stepId`, the JSON of a mark (`set`, `focus`, `id`), most of `story`, half of `resolve`, `Story::moved`, `held`, `until` in the editor. It adds the three nodes, how a line is read, how markdown is written to one (what is new, what is changed, after which step), and the mark of a step without words. A place becomes the id of a step and how far, not its number.
**C takes away** `here`, `far`, `came`, `stands`, `reader`, `open`, `playing` and the loop in `part()`.

### Whether a step is the right thing at all

The user's worry, and rightly (2026-12-30): only use will show it. So it is used **between C and D**, before anything is built on it, while the nodes are still cheap to change:

1. Four lessons that differ are made in it: a machine with parts that hide one another, a plot with a parameter, an algorithm with a loop, and the map of Iron. One is made by a person in the app, the others by agents who know only the page that agents get.
2. Then each is changed as lessons are: a step put in between, two put in another order, one split, a thing renamed, the words written anew, a second text for beginners on the same line.
3. Written down each time: what had to be said twice, what was looked for and not found, what broke and whether the check said so, and where someone went around steps.

**It is the wrong thing if** steps are mostly made to hold one change and are named by nobody; if a loop needs a step for each time round; if two texts on one line always end as two lines; if people pull at the changes and never at the steps; or if `over` and `until` are got wrong by most who use them. Then the changes, which are like clips, are what stays, and the step is thought over again.

### B, as it is built

`line.rs` (what a line comes to, the ways in and out), `narrative.rs` (blocks, markdown), `reading.rs` (where one is and what is seen), `tests/steps.rs`. Schema 34.

- **Taken:** a step with a page of its own is the one that takes no time (a view block's). So there is no flag for it, and the steps after it are about that page too, until another.
- **A change keeps the name of a value,** `heat=melting` or the clip of a `time`, and not the number it was then. If the name means another number later, so does the change.
- **A place is the id of a step, how far, and what lay before it** (`At`), which is what C's `trail` is.
- **Where a new step goes** is worked out over the whole text as it will be: what who reads it has met by then, out of all steps that are over with that. One without words counts as met with the one before it.
- **To write a text back changes nothing:** a change that is written as it stands is left as it is, also one that can do nothing at the moment. 150 random texts are read out and written back with ids (no step is touched) and without (another line, the same).
- `a_line_comes_to_what_a_second_reader_makes_of_it`: random lines, made and changed node by node, nested, with ends that may not be, beside another line and over a clip, held against a reader written from §1.

**First review (2026-12-31): Astra 6.5/10, Opus 7/10.** What they found by hand and by some 80 small scripts is in two tests (`what_the_first_review_found`, `what_the_other_first_review_found`), and three causes were behind most of it:
- *Where a new step goes was worked out in two passes* (what stands in the text, then what has no words). Now there is one row of events, in the order they are read.
- *The page was looked for in the words*, in three places, each in its own way. Now by the rule of §2.
- *A text could be written over one that had changed.* Now it is refused.

Also: what was tried stands in place of the uppermost layer it lies over, so that it goes back to what lies beneath that; a reader stays where they are when their step is split; dots go along with what is typed. The second reader now also holds the page and the focus of each step, and someone who stays while the line changes. **Second review: 7.5/10 from both.** What they found is in `what_the_second_review_found`. The largest change: a new step had its place from one walk through the text, and the page for its names from another, which had to agree. Now all steps get their places first, and the line, as it will be, says which page each is about (`lower`). `a_name_is_of_the_page_that_is_shown_where_it_stands` holds it, over random texts and places. Backspace took a step where a letter had been typed behind its dot; an imported text could change steps that are here; an agent could write twice after one reading.

**Third review: Astra 7.5/10, Opus 8/10,** each with 8.5 for what is mended since (`what_the_third_review_found`). Two rules were each kept in one place too few, and hold everywhere now: a dot stands where no letter is typed before it, also after the text is read again; and an id means nothing in another document, for values, ends, mentions and pages as for steps. Also: the store itself refuses to delete a step that another text has words for; two changes that have come to end together both stay; an agent's write goes to the text it read, not to another of that name; words that name what is gone are written back as they are.

**Fourth review, and a last check: 8/10 from both,** 8.5 for what is mended since (`what_the_fourth_review_found`). Backspace takes what was just typed first, a letter or a line, wherever the dot has come to stand by then; and then the dot (`fresh`). Two changes of one thing in one step are two, whatever is written of them. What is pasted or imported and cannot be had here is words: a view, a mention, a value; also when another document has been opened in the same tab.

Not taken: silent steps only as lines of their own (one between two links of a paragraph would have to go before or behind both).

**Known, and left so:** a text that tells a later step before an earlier one comes out in another document in the order of its words. Who stands at the end of a step with others in it, and one more is added to it, stands at the end of the one that was last. A step copied in the 0.4 s before the store has it is words. A step around others, that has no words itself while those in it have, comes out beside them when the text goes to another document. A line whose text was deleted stays, and nothing in the app shows it; an agent gets its id with the text (`line`). Words copied into another tab of the browser are words. What is broken is told and not yet refused (D).

### A, as it is built

`reading.rs`, `StoreCore::{playhead, play, try_values, untry, batch}`, `tests/trying.rs`. What is saved with Record on still goes by the ways of §5: D.

- *One place decides* whether an action is tried: `try_values`. `apply` asks it for every transaction of a person that only writes values, so none can forget to. A drag, the Inspector and a press ask before, as keys or session values would be made of theirs. `what_was_entered_is_what_is_seen` holds seven ways to it.
- *An edit comes to the same whether someone reads or not.* Iron saves where the constraints put things with every edit, and works that out from what is seen. While a text is read it is worked out on a copy of the store where no one reads (`unread_solve`), and that is what is saved, told and sent to peers; the page itself is not touched, so nothing that comes in, glides or plays is disturbed. In the copy a program that the text had given something else has said what it had said before the text was read. It costs what the plan of an agent's edit costs, some 4 ms on the demo for each edit that is saved, and nothing in a frame. `an_edit_comes_to_the_same_whether_someone_reads_or_not` makes random edits in a store that is read and in one that is not, and holds the documents, what is told and what a peer has of it against each other. (Two rules before this one were guesses and are gone: to take the text off the page for each edit, and to solve only what the edit names.)
- *An action is decided when it begins.* A drag, or what a program answers later, keeps all that was read then (`Began`), and nothing asks again (`write`). If the text was left since, nothing comes of it; if none was read then, it is saved. What a press calls is tried if the press was.
- *Whoever changes what a text lies over shows the text again.* That can be forgotten, so the store the tests use looks after every call whether what is shown is what it comes to now (`check_reading`).
- *Time, then clips, then the text, then machines and programs*, in one frame, whoever moves a page. The time of a page is worked out once (`times_read`).
- *A try remembers what the text had set where it was tried* (`Tried.over`), and goes when the text sets none of that there any more.
- *Undo* takes back a try with what a page that played went on to from there. Redo, like a save, is the last thing one did.
- *What is kept for the session* lies beneath the text, as a clip does, and a press that sets some of it is one action with the rest.

**Known, and left so:** what a program answers to a press is an act of its own, as it is a step of undo of its own where nothing is read. It is tried if the press was; if the press was saved and the answer is of something the text has set, that is tried. After a text is left, a slow program has not yet said what it makes of the old value again; an edit in that moment is solved with what it said last, as after any change to what it is given. a transaction with a key (a machine that says it again) is saved, never tried. What does more than write values (takes a formula away, adds a facet) is saved whole, also when one patch has a number the text sets; no control sends both. What is worked out from what is seen, by the formula of a press or back through one, is worked out from what the text shows. Words that wait behind an earlier write that is still on its way can be saved after a later try, and then undo takes them first.

**Still wrong in what is saved while a text is read** (fourth round, Astra 7/10, Opus 7/10, 2026-12-30). All but the taking apart of a stack need constraints on the page. The first two are met in ordinary use, and were seen again by hand:
- **Reading alone can change the file.** The text moves something on one page and goes on to another; the first page is hidden and rests as the text had it. Who leaves the text and saves, without an edit, saves that (Opus).
- **With any text open, a thing under a constraint can jump when a drag ends,** also where the text says nothing of it: 6 px in an example, 100 px at worst. The copy starts from the document and not from where the hand had it (Opus; new with `unread_solve`).
- An edit after the text has put a machine in another state, or after a second text, is solved with what the first had made of it (both).
- What a machine, a trace or a program first says while a text is read is still in the copy (`unread_solve`), and a constraint above it is solved with that. So is a program after going from one text straight to another.
- A stack is taken apart while a try lies on one of its children: the places of the others are saved as they are seen.
- One edit changes a copy that only the text shows, and something else under a constraint: the constraint is not solved, and an `exact` wish that cannot be met passes.
- A part of a mechanism that the text has moved is dragged: it can jump when it is let go, for it is saved as it comes out where no one reads.
- `save` while a text is read leaves out where a clip has a constraint put things.

**Decided (the user, 2026-12-31):** B is begun now. Meanwhile the cause of these is designed, in [What lasts is worked out from the document at rest](solved-at-rest.md), and both reviewers try to break that before any code. It is built after C, before the trial and before #65 is merged. Until then a page with constraints is not safe to read and save on this branch. (The first idea, to save no solved places at all, does not hold: a double crank flips over. Measured there.)

Along the way: an undo that would put a step into itself after a peer moved things failed, and stayed on top of the undo stack; a block typed before its insert was answered was inserted twice; a panel that was closed lost its last words (all found by Astra, and put right in A).

## 8. Tests, before the code

1. **A second, naive reader of lines**, from this page and not from the code: values at the beginning, middle and end of every step, with `over`, `until`, nesting, absent facets, clips beneath, times. Compared after every random edit, undo, redo, try, play and seek.
2. **Words change links only**: any edits of text, any waits, two texts, steps moved in the timeline between: the line is as it was. A step made in a text that agrees leaves it agreeing. *Order the steps*: agree after, or marked where the nesting forbids it; second mentions, steps without words, words that left the step around them, compared over the whole order and not among siblings.
3. **The check**: each row made, seen, and cleared by putting things back. Amber against the naive reader, on random lines, with the change taken out.
4. **Where a change lands**: every way of changing a value × every row of §5: what is seen after it is what was entered. Nothing in the document changes for a try. Drags of several values, several things, halfway in a step, before the first, with a timeline open too; a try over a return; try, try, Keep, undo; the same acts with the words sent at once, late, or after: the same undo.
5. **Times**: own, shown, leaf, clip and machine of every composition after each action, in one another, playing or not; a clock made meanwhile; Esc. After a stop all own times are untouched.
6. **Out and in** as a model writes: with ids no ops; without, the same line. Two new steps that name each other, changes with other ends, a text for the whole while another text speaks of the line.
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
| Steps that follow words undo what was done in the timeline, and depend on pauses | They do not follow; *Order the steps* does it when asked |
| A drag half tried, half saved; recording halfway | One action, one outcome; at the end of the step |
| Amber that cries wolf | What can be taken out without a difference, and nothing else |
| Which of two is the copy; crossing; Enter and the pause; steps without words; ids from elsewhere | There is nothing to decide: words are links |
| Undo does not know a peer's words use a step | A Ref in a change; for a link in text, the step's node is found gone, and the link says so |
| A version in the history does not say whose value it is | Tries are not in the document |
| Leftovers dropped on load | None are |
| `over` and `until` overlapping, over a clip, one end for two rows | Layers; ends belong to a change; the check |
| Machines, late clocks, one page of several taken | One function for time; a try is one page's |
| Same id twice after two people moved words | Two links to one step |
| Two people move steps in the line at once | As for any node: one order, the same for both |

## 11. What a whole lesson showed

2026-12-31: eight agents retold a film of 19:41 (3Blue1Brown's on the Fourier transform) as one text with 432 steps over eight pages ([the lesson](../../src-ui/demo/fourier/README.md), `?demo=fourier`), and were asked what was hard. It was the test of whether a step is the right thing. 374 steps lie on words, 58 (13 %) have none.

**It holds.** Every scene could be told by steps that change what means something. Each place is the same picture forwards and back, by hand or by number, with no work from the author. Words that link, names for values, and two ends in one pair of braces were liked by all. Nobody needed a master timeline.

**What was missing**, the most often met first. Nothing of it is built, and none of it is decided:

| Wanted | Written instead | What would do |
|---|---|---|
| This goes on evenly while I say other things (a clock, a sweep) | The value worked out by hand for each of up to 19 steps; `over=` gives each step an equal share, however long it is | `over=` shares by how long each step takes |
| Slowly, and softly at both ends | One or the other: a param with a pace goes evenly, one without takes 0.9 s, also for a sweep of eight seconds | How it moves belongs to the change, not to the param: a length, and a curve |
| This scene, from its beginning | A step without words that sets back all that was left behind. Forgotten ones came back 100 s later | A **setup** (§9): what stands at the beginning of a page, which a step can go to |
| Set it there, then let it run | Two steps, the first without words; or a value that only ever grows, taken round by the page | A value that jumps |
| This begins before that is done | The page decides which part of an input comes early, where no reader of the text sees it | A change that begins part of the way through its step |
| This picture fades into that one | Two inputs, `old` and `fresh`, or 0, 1, 2, 3, 4 with a meaning for odd and even | Open |
| Two chapters in one text | Names of steps are one list for the whole text: both said `spike`, and the text was refused | The next step of that name |
| `{a=1 b=2 over=x}` for b alone | It holds for both, without a word about it | Open: say it in the check |

About a third of the inputs of a page (up to 46) only say whether something is there yet. The timeline lists the params of the whole lesson, and not those of the page that is read.

**Against the signs in §7.** Steps that mostly hold one change, and are named by nobody: it is so. 313 of 440 (with the pages' own) hold one, 103 more, 24 none, and 22 have a name. What speaks for them is that 374 have words, which say what they are for. The other signs were not tried here: no loop, no second text, no person who made one by hand, and no lesson changed afterwards. So this answers whether a long lesson can be told in steps, and not yet whether steps are better than changes with words on them.

The first three are one thing seen from three sides: a step has no length, and a page has no beginning. Both are in §9 already, as Time and Setup.

**In question since (2026-12-31).** The user doubts that repairs lead anywhere, and the hardest chapter rewritten with all of them says the same: a fifth shorter, as many inputs. [Things, moves and cues](../notes/things-moves-and-cues.md) says why, and what could stand in place of steps. Parts C and D of §7 are replaced by [cues and moves](cues-and-moves.md), if that holds.

## Not in it

Offsets of marks when two people edit one paragraph (as for every link today); one text with several lines; ties to words; branches; a run with its own copy.
