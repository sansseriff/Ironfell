# Steps, and giving them time

Status: **agreed in outline with the user on 2026-12-30. Steps without time are built ([narrative-panel.md §10](../specs/narrative-panel.md)), time is not.** Settles how a narrative relates to seconds. Builds on
[narrative-layer-and-storage-primitives.md](narrative-layer-and-storage-primitives.md) (§3.3 moves, §6.1 moves in moves, §6.4 the narrative clock),
[setups-lines-and-runs.md](setups-lines-and-runs.md) (§5: presented or played) and the temporal solver of
[time-machines-and-scenarios.md](time-machines-and-scenarios.md) §4 and vision 04 §4.2. What the user decided is marked (user); the rest is proposed.

## 0. The model

1. **Everything that moves has a line of its own, and a hand on it.** A change is a short line from 0 to 1, an engine an endless one of turns, a sentence one of words. None is special: the master timeline is the outermost.
2. **Who moves the hand?** The reader (arrow keys, along the words), a motor (its own clock, which can be paused or put elsewhere), or another line (a step in a step). One at a time, and it can be another later.
3. **A tie holds two lines together at a point**: this point here and that point there happen together (user). Between ties, lines stretch. While nothing has seconds a tie means *wait for each other*; once things have, it is an
   equation for the solver (§5), which moves the moment or changes a speed. On an endless line a tie can be at a phase ("piston at the top"), and the next one counts.

A step in a step is tied to it at both ends, so ties are drawn by hand only between things that are not one in the other.
Built: lines, the three movers, and steps in steps. Not built: ties between other lines, and the solver.

> How steps and readers are kept is being changed: [steps-in-the-document.md](../specs/steps-in-the-document.md). There `until` is split: `over` says how long a change takes, `until` how long it holds (user, 2026-12-30).

## 1. A step

A **step** goes from 0 to 1 (user). It is the arrow of the older notes, not a place to stop. In it are words, changes of values, media, and other steps.

- **Of any size** (user): a word, a phrase, a paragraph, a chapter. Steps hold steps, and the outer one drives the inner ones: `t_inner = f(t_outer)`.
- **Words are one of the things in a step, not what holds it** (user: "narrative text is just another type of 0→1 sequence"). A step can have none.
- **Most of the tree comes from the text**: chapter (heading), paragraph, sentence. A person marks only phrases. Steps nest and never overlap by halves.
- The arrow key goes to the next step of the level one is at. Another key goes in or out a level.
- **A step is an object, and text links to it** (user, 2026-12-30). This replaces "a step is stored as a mark in the text", which is how it is built now. It has its own place in the line and can be made without words. See
  [steps-in-the-document.md](../specs/steps-in-the-document.md).

The text panel and the timeline show the same tree: one as prose, the other as blocks.

## 2. Without time

A new step has order and no seconds. The timeline shows steps as equal blocks. One can move, split and rewrite them.
Dragging along words works, since that needs a position only. What a press on "next" shows moves at the player's pace, which is no part of the text.

### 2.1 What goes on by itself

An engine runs while a clutch is explained (user). That is no change with a progress: nothing in it is on its way to an end. The text says from where to where it is **on**
(`engine.running=true until=off`), and it turns by a clock of its own, whatever step is read and while the reader waits. An on/off value or a word with an `until` is so for that long, and
then as it was. Going back brings back everything but where the engine has turned to. Once the steps under it have time, that too is a function of time: seconds since it began.

To do: draw such a block so that it is seen to go on (it is hatched now); a button that holds all of it still while one works.

## 3. Giving it time

To the user, a conversion that can be made and unmade (user). In the document, **dimensions added to a sketch**: before, only the order is given; after,
lengths are. The step, its words and its values are the same objects in both, so whatever is edited in one form is edited in the other.

- **What drives, and what rides along** (user). One thing in a step sets its length. The others are fitted to it.
- **What has a length of its own**: footage and recorded sound, exactly; words, by a speaking pace, until a voice gives the real times; a number someone typed. A change of a value has none: it stretches.
- **By default the most rigid one drives**: footage, then a voice, then words, then a change. A person can choose another.
- **What rides** stretches with the step (the default), keeps its own length, or is tied to something: an edge to a word, an edge to another edge.
- **Two rigid ones that disagree** (6 s of voice, 8 s of footage) are shown as a conflict, with the ways out: trim, hold the last frame, change the speed, let one run over. Never solved in silence.
- **Lengths go both ways in the tree**: up (a chapter is as long as what is in it) or down ("this chapter takes 30 s", and what can stretch does).
- A step without time inside one that has it gets an estimated length, drawn as such, so that any mixture plays.
- Times count from the step's own beginning. Steps with time can be moved about like others.
- Taking the time off puts the lengths and ties away and does not delete them. Words that were rewritten are timed anew; ties to words that are still there hold.
- **Only what can be reached at any time can be given time** (narrative note §6.7). A live simulation, or a person's hand, has to be recorded first. The recording is then footage.

## 4. How a person does it

1. Select a step, in the text or on the timeline, and press **Give it time**. The block widens, and its rows appear: words, changes, media, steps.
2. The row that drives has a lock, and its length in black. The other lengths are grey and in brackets, as a driven dimension is in CAD.
3. **Set the length by this**, on any row, moves the lock there. The change can be seen before it is made.
4. Drag an edge onto a word: it snaps, and a tie is drawn. Drag the end of the step: that is a typed length, and it drives.
5. **Take the time off** gives the equal block back.

### 4.1 One timeline, with time in places

Raised by the user on 2026-12-30: giving time is a stage of the timeline of steps, not another mode of it. A piece can have true seconds while what is around it has none. The switch
Steps/Seconds that was built first goes against this and against §3. It does not turn one into the other either: *Seconds* shows the clips of the page in front, which need not have to do with the text. So it goes.

- **One ruler, in stretches.** Steps without time are equal cells with a number. A step with time is as wide as its seconds, with ticks of its own from 0. All stretches with time share one scale (px per second), so they can be compared.
- **Keys are to be had inside a stretch with time only** (user, earlier).
- **Seconds count from the beginning of the stretch.** A time since the beginning of everything exists once all before it has time, or by estimates, drawn as such. A film needs that, reading does not.
- **At the end of a stretch with time** the reader's hand takes over again: it stands at its end until they go on. Going on early goes to its end, as it does with any step today. (proposed)
- **A change that lies over both kinds** is tied to steps and not to seconds: it stretches, or goes on by itself (§2.1).
- **Clips of a page that no step speaks of** have their own clock. They are shown when the page is looked at and no text is being read; a step can take one in (`time=`), and is then as long as it is.

**Drawn by the engine**, like the timeline there is (timeline.md §12.3): one generated composition with the names and buttons beside it in HTML. `StepsTimeline.svelte` was made in HTML because that was quickest, not for a
reason that lasts. It is a second timeline with its own dragging, playhead and scrolling, and keys inside a step would have to be drawn there a second time. It is deleted when the engine draws steps.

## 5. The solver

Vision 04 and the time-machines note ask for the layout solver on the time axis: `seq` and `par`, fixed lengths, `grow`, least and most. Keep that vocabulary: order is required,
lengths and ties strong, staying put weak. A tree of steps with ties inside a step needs one pass up and one down, not iteration. `iron_solve` solves positions of shapes by iteration;
use it here only if ties across the tree turn out to be wanted. The solved times are derived, never stored. Lengths belong to the narrative. The clock that goes through them belongs to a run of it (setups note §5).

## 6. What follows, not to be built now

- **A component can carry its own steps** (user): a laser comes with the story of how it works. Names in a step are found from where it stands, so the same steps play on the instance that was placed.
- **Footage is a step that comes with its time** (user), so a video editor is this with footage in it. [video-and-media.md](video-and-media.md): a figure with a media fill whose source time is a leaf, which a step takes from 0 to 1.
  Decoding, sound in step with it, and export are work of their own, and none is built.

## 7. What it changes in the work under way

Stays: values set by name, named values, the state at any position worked out from the order (`reading.rs`), going along the words, narratives written by agents.
Goes: `dur` and `ease` in the text, and lengths taken from words without being asked for. New: steps with ids, in a tree.
