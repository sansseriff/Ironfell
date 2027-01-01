# The Fourier lesson

A lesson told in steps, after 3Blue1Brown's film "But what is the Fourier Transform? A visual introduction"
(<https://www.youtube.com/watch?v=spUNpyF58BY>). It follows the film scene by scene, so that the two can be laid side by side.
The words, the programs and the drawings are our own. **Nothing of the film is in the repository**: no picture, no sound, no
transcript. Keep it so, and never copy a sentence of the film into `told.md`.

| | |
|---|---|
| `chapters/NN-name/told.md` | the text with its steps, as an agent writes a narrative. Its page is called `fourier-name` |
| `chapters/NN-name/inputs.json` | what the steps can change: the page's params, each a value or `{ value, pace, names }` |
| `chapters/NN-name/page.js` | the program that draws the page from them (`defineModel`) |
| `lib/stage.module.js` | the screen in units (8 high, (0, 0) in the middle, y up), type, curves, arrows, axes, planes, braces, boxes, fades |
| `lib/machine.module.js` | a signal, its wound up curve, its centre of mass and the plot of that |
| `lib/creatures.module.js` | the letters pi, and their bubbles |
| `type.ts` | Computer Modern outlines for what programs write as ``T`…` `` (TeX, `\class{f}{f}` marks a part to colour) |
| `fourier.ts` | puts chapters into a document: `make(page, ['winding'])` |
| `check.ts` | pictures of the lesson at seconds of the film, beside the film's |

## Open it, change it

`?demo=fourier` opens the lesson, a document made from this folder (`src-ui/demo/fourier.json`). After a change run
`BASE=<dev server> bun src-ui/demo/fourier/fourier.ts` (~5 s); `tests/fourier-lesson.test.ts` fails until then. `film.ts` records
the lesson at the film's own times, with the film's sound, into a folder outside the repository.

## Times

In `told.md` a step may begin with `@12.5-14`: in the film it happens from 12.5 s to 14 s. The builder takes it out, so the
document has no seconds in it. They are only for `check.ts`, which stands at the step that a second of the film belongs to, so
far through it. Steps follow one another: each begins when those before it are done. Between two steps the picture rests.

## How to write a page

**Not as it is done here.** Each page is one program with up to 46 inputs, because the brief for it said so. From outside that is a single thing: its arrow or its formula has no name that a step can use, and most of the inputs only say whether something is there. Make a page of named parts
(the guide's PARTS, `src-ui/model/code-prompt.ts`; why: [things, moves and cues](../../../plans/notes/things-moves-and-cues.md)). What follows holds for what is inside a part.

- An input is something that means something: how fast the signal is wound (`winding`), how much of a curve is drawn
  (`drawn`), what is looked at (`looking`). Not a number for each shape. The program works out the picture from them, for any
  value, in any order: a reader can go back, and can drag them.
- Numbers go from value to value along the step (slow, fast, slow). One with a `pace` (units a second) goes evenly. Words,
  true and false change at the beginning of the step.
- What runs round and round (the hand, `hand`) only ever grows, and the page takes it modulo a round. Then it need not be set back.
- `M.fade(key, () => opacity, () => [items])` for what comes and goes. Every key is unique in the page.
- A step lies on the words that say the same. Two things at the same moment are one step. What has no words is `:step{…}`.
