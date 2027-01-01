# Moving things by hand: a small trial

**Status:** built 2027-01-01 on `t3/moves-trial`; the user has tried it: better than the steps, and not enough (below). **Open it:** `?demo=winding`.
**Why:** the steps of PR #65 were too much machinery for what they gave. Agents built and changed the same scene as well with a plain script. So what would make it worth having is a person who takes hold of the animation, and nobody had tried that.

## What it asks

1. Does one see from the bars what goes on?
2. Is it better to pull a bar than to tell an agent "make the arrow slower"? If not, words that start a plain script are enough, and far less code.
3. What does one reach for that is not there?

## What it is

It takes what there was: **a movement is a clip** on its page's timeline, and **words are linked to what happens by an ordinary mention**. New is one thing between them:

- **A cue** (`cue`, in a page's `timeline`): a name, a pause before it, and clips. It begins where the one before it ends, and lasts as long as the last of its clips. So to make a movement longer moves all that comes after.
- A click on the words plays it and stops. → plays the next, ← goes to the end of the one before. Of all that the text knows only the link, so words can be changed as one likes.
- The timeline draws thick bars and a line with the name of each cue, and goes along with what plays.

The scene is one minute of the Fourier lesson. Its page is as an agent made it that had only the guide (PARTS) to go by; the clips move its parts by their names.

## Not in it, known

- Several pages, cues written by agents, tests beyond what it stands on.
- The bars that come after move when a bar is let go, not while it is pulled; the picture goes with the pull.
- A movement goes from a value that is written down, not from wherever the thing is. So if two of one property in a cue are pulled over one another, it jumps.
- A clip can only move a setting that was written on the part itself.
- A cue that is deleted leaves dead links in the text, as any mention does.

## What the user said, 2027-01-01

- "This is better than what we had before."
- The picture did not follow while a bar was pulled. **Done:** time is told by what is being pulled (`time::Pulled`).
- "I don't even know how to add such a formula to this timeline using only the user interface." **Done:** ◇ beside a setting makes a movement of half a second in the phrase that is played and puts the playhead at its end, where one types what it comes to; a value alone does the same; ◇ at an end takes it away. (Before, ◇ stretched a movement of another phrase.) A click on what a part draws now takes the part, its rows come into sight, and ⌘Z works after typing in the Inspector.
- Pulling a bar is "a small advantage over just making everything with the agent in code".
- **Open, and the real one:** "I want to see the code that defines components, or at least the relations that tie them together." From outside one cannot know what a setting does: Y moves the formula and its frame, and not the red cross over it.

**Proposed for that, not built:** to open a part (a double-click). In place of the page one sees the part alone: its settings on the left, each thing that its program draws on the right by its key, and a line from a setting to each thing that follows it. The lines are what the program read when it drew (each shape is an effect of its own on signals, `live.ts`), not something written down a second time. Point at a setting: what follows it lights up in the picture. Point at a thing: its settings do, and the lines of code that draw it. From there a setting is pulled, moved over time, added or taken away.

## If it is kept

It says that clips can be what moves, which [cues and moves](https://github.com/sansseriff/Ironfell/blob/t3/iron-map/plans/specs/cues-and-moves.md) §7 denied, because putting one in would shift all that follows. With cues it does shift, and by itself. So that design has to be looked at again from here, before anything of it is built.
