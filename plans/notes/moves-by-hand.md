# Moving things by hand: a small trial

**Status:** built 2027-01-01 on `t3/moves-trial`, for the user to try; kept or thrown away after that. **Open it:** `?demo=winding`.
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

- Adding a movement or changing where it goes (the Inspector can change a key's value), several pages, cues written by agents, tests beyond what it stands on.
- What comes after moves when a bar is let go, not while it is pulled.
- A movement goes from a value that is written down, not from wherever the thing is. So if two of one property in a cue are pulled over one another, it jumps.
- A clip can only move a setting that was written on the part itself.
- A cue that is deleted leaves dead links in the text, as any mention does.

## If it is kept

It says that clips can be what moves, which [cues and moves](https://github.com/sansseriff/Ironfell/blob/t3/iron-map/plans/specs/cues-and-moves.md) §7 denied, because putting one in would shift all that follows. With cues it does shift, and by itself. So that design has to be looked at again from here, before anything of it is built.
