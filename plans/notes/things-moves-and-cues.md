# Things, moves and cues

Status: **a proposal, 2026-12-31. Nothing of it is built or decided.** The user, after the Fourier lesson was told in 432 steps: "I can't help but feel we've definitely gotten some kind of abstraction wrong here. If you made this
video in plain Python or JavaScript, it would be simpler and easier … Step system adds far too much complexity for what it gives you … you're constantly grabbing handles to objects, manipulating them and aligning them with some
narrative you have. Why is there no obvious, consistent semantic structure that we can define that as that makes for a UI/UX substrate for iron."

If it is taken, it replaces most of [steps-in-the-document.md](../specs/steps-in-the-document.md) and the syntax of [narrative-panel.md](../specs/narrative-panel.md).

## 1. The hardest chapter, written three ways on paper

`07-transform` of [the lesson](../../src-ui/demo/fourier/README.md), 164 seconds. *Repaired* has all that [§11](../specs/steps-in-the-document.md) of the steps plan wishes for. *Script* is an ordinary animation program beside the text.

| | steps, as built | steps, repaired | a script |
|---|---|---|---|
| Places with words, and without | 57, 21 | 49, 0 | 49, 0 |
| Characters in the text that are not text | 1,554 | 1,258 | 434 |
| Changes written in the text | 134 | 111 | 0 |
| Inputs of the page | 46 | 46 | 0 |
| The script | | | 53 lines, 3,450 characters, 81 moves |

The repairs save a fifth and leave the 46 inputs. 35 of those say only whether something is there, or how far it is drawn. So repairs do not get there. This table counts characters on paper. It does not show that anyone works faster; §5 is for that.

Some of it, in both:

```
So :go[wind up three seconds of it,]{taken=3 from=0} and the transform is :go[three of these arrows.]{copies=1 until=six}
:go[Wind up six,]{room=6 taken=6 as=six} and it is :go[six of them.]{copies=1 until=more}
```
```
So [wind up three seconds of it,](three) and the transform is [three of these arrows.](three arrows) [Wind up six,](six) and it is [six of them.](six arrows)
```
```js
cue('three');         play(c.signal.to({ taken: [0, 3] }));
cue('three arrows');  play(c.copies.to({ laid: [0, 1] }));
cue('six');           play(hide(c.copies), c.signal.to({ room: 6 }));  play(c.signal.to({ taken: 6 }, 1.6));
cue('six arrows');    play(c.copies.to({ laid: [0, 1] }));
```

## 2. There is an obvious structure. It is what a run leaves behind, and we made people write it

Whatever an animation program looks like, running it gives the same plain list: **this thing, this property, from here, to there, from when, until when, at these words, said by this line.** That is the trace.
A timeline is a picture of it, text with marks is another, and so is the list of what a thing on the stage goes through.

Nobody writes an animation as that list. One writes verbs, loops, "and then", "meanwhile", a helper for what happens three times. **A step is an entry of the trace, and we asked for the trace by hand.** All that steps grew
(`over`, `until`, `as`, `;`, steps in steps, steps without words) is a way to say in data what a program says with a line after a line, a `for` and a variable. The crusade's own rule forbids that: what is an algorithm is code.

## 3. Why Iron has such trouble with it

1. **What a program draws is not a thing to Iron.** A script says `c.arrow.hide()`. In Iron the arrow belongs to its program, and the way in is an input that is declared in one file, read in a second and set in a third. Tried today: a step can move or fade a
   *single* drawn shape by its raw id (`#19c/~ball.opacity=0`), and not by its name; a group is not there at all; what the program itself calls a shape's properties (`cx`, `strokeWidth`) cannot be set. So each thing that comes and goes cost an input.
   Our own guide made it worse: "no input for each shape, only what means something". That is right for what a *reader* turns, and wrong for what an *author* moves.
2. **Iron keeps values, and animation is verbs.** All of the document is "this property is this". Undo, overrides and the inspector are about that, and it is good for a drawing. "Flash it", "go round once, then stop" has no place there, so it becomes values that someone has to set back.
3. **The text carried the program.** Three things with three lives were written in one line: the words, what happens, and how long it takes. Rewording a sentence meant editing around the other two.
4. **Time was refused, and everybody had it in a drawer.** Each author worked from seconds kept in notes beside the steps, which the builder threw away. Not wanting a master timeline was right; not wanting to say "two seconds" was not.
5. **The panels came first.** Blocks on a timeline and marks in a text were designed as what is *stored*, so that they could be edited. Then programs had to fit them. They are views.

None of this is the price of having a UI. It is the price of making the UI's picture of the animation its source.

## 4. What it would be

- **Things.** What a program draws has a name and properties, and can be taken hold of from outside by that name, whether it was drawn by hand, by a program or came as a component. Every thing has a few in common (there or not, where, how far drawn). Its author adds those that mean something (`winding`).
- **Moves.** A thing, a property, to where, how long, in which way. Together, after one another, or not waited for.
- **Cues.** A name on some words, and the same name in the script: here the script waits for the reader. This is all the text knows of the animation.
- **The script** is the source: a small program in the document, one for a scene. Inputs stay what they are good at: what a reader may turn, and what one component gives another.
- **The trace** is worked out by running the script once, and is not stored. From it follows the picture at any place, forwards and back. (How that is done is no research: 40 lines in the trial below.)

**What a person sees and does**

| Where | What is there | What can be done by hand |
|---|---|---|
| The text | Words with cues. Point at one: the things it moves light up | Write, move a cue to other words, make a new one |
| The timeline | A row for each thing that is on the stage now, a bar for each move, a pin for each cue | Pull a bar's end: its length. Pull a bar: what it waits for |
| The picture | Select a thing: its moves, and the line that says each | With Record on, drag it: a new move after the cue one stands at, or the other end of the move one stands in |
| The script | All of it | All of it, by a person or an agent |

An edit by hand is an edit of the script: the number or the line that the bar came from. That works where one place in the script made one bar. Where a loop made ten of them, pulling one is pulling all ten, and the timeline must show it before it is done. What no single place
in the script stands for (a bar whose length was worked out) cannot be pulled, and says which line made it. **Structure is changed in the script and not by hand.** That is less than a video editor promises. It is also as far as anyone can see that it can be kept honest.

**Who owns what.** Iron: names that last, undo, the links between words, things and lines, taking hold of something, places that can be reached exactly. Code: what happens in which order.

## 5. A trial

The same 57 seconds are built by fresh agents in three ways: a plain page with a canvas, steps, and a script with cues (on today's engine: one input, `at`, whose names are the cues). The things in the picture are drawn for all three alike. Then another agent makes the same three later changes to
each: a slower sweep while other things go on, a sentence that moves with what happens at it, and something new in the middle. *Under way.*

## 6. What speaks against it, and what is not known

- **Pulling a bar that a program made** is the risky part. If it turns out that most bars come from loops or helpers, the timeline is for looking only. The chapter above has one loop and one stagger in 53 lines, but one chapter by one author says little.
- **Someone who writes no code** can move, time and cue, and needs an agent for the rest. With steps they can do more by hand, in theory; nobody has.
- **A reader who turns something** while the script holds it: the try with Keep and Reset (steps plan, §5 there) is needed here as well.
- **What lives on by itself** (an engine running, a simulation) is not in the trace. It is switched on and off by it, as now.
- **Two texts on one script**, and two people in one script, have not been thought through.
- It throws away work that is a few days old: steps, changes and lines as nodes in the document. Links from words, going along the words, the reader's place and the panel stay.
