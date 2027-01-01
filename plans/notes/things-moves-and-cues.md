# Things, moves and cues

Status: **a proposal, 2026-12-31. Nothing of it is built or decided.** The user, after the Fourier lesson was told in 432 steps: "I can't help but feel we've definitely gotten some kind of abstraction wrong here. If you made this
video in plain Python or JavaScript, it would be simpler and easier … Step system adds far too much complexity for what it gives you … you're constantly grabbing handles to objects, manipulating them and aligning them with some
narrative you have. Why is there no obvious, consistent semantic structure that we can define that as that makes for a UI/UX substrate for iron."

If it is taken, it changes what [steps-in-the-document.md](../specs/steps-in-the-document.md) calls a step and a change (§4), and replaces the syntax of [narrative-panel.md](../specs/narrative-panel.md).

## 1. The hardest chapter, written three ways on paper

`07-transform` of [the lesson](../../src-ui/demo/fourier/README.md), 164 seconds. *Repaired* has all that [§11](../specs/steps-in-the-document.md) of the steps plan wishes for. *Script* is an ordinary animation program beside the text.

| | steps, as built | steps, repaired | a script |
|---|---|---|---|
| Places with words, and without | 57, 21 | 49, 0 | 49, 0 |
| Characters in the text that are not text | 1,554 | 1,258 | 434 |
| Changes written in the text | 134 | 111 | 0 |
| What the moves set: inputs, or properties of things | 46 | 46 | not counted |
| The script | | | 53 lines, 3,450 characters, 81 moves |

The repairs save a fifth and leave the 46 inputs. 35 of those say only whether something is there, or how far it is drawn. The script sets such things too, as properties; in the trial (§5) each way had as many of them. So a script does not save
them by being a script. They go only if every thing has them from the start. This table counts characters on paper. It does not show that anyone works faster.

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

**Steps are that list with half of it left out.** A step is one move, or several with one and the same window. It has no length, cannot say "at once, then", cannot begin late or run on past the next one. `over`, `until`, `as`, `;`, steps in steps and steps
without words were each made to get around one of these.

The first version of this note said: nobody writes an animation as such a list, so the source has to be a script. The trial says otherwise. Left free on a plain page, one of two authors wrote a table of moves under the names of the cues, and nothing else:

```js
'wind-three': [[971.8, 972.2, { long: 0 }], [972.45, 972.45, { taken: 0, green: 1 }], [972.45, 973.5, { taken: 3 }]],
```

## 3. Why Iron has such trouble with it

1. **We drew each page as one program, and names stop at a program's door.** (Corrected 2026-12-31: this said that Iron cannot take hold of what a program draws. It can, if the thing is a part of its own.) Tried:
   - A **component with a program inside**, placed as `arrow`: a step can say `arrow.length=150`, `arrow.opacity=0.2` and `arrow.x=100`. All three work today, and for place and opacity its author did nothing.
   - **Inside one program** every shape has a name too, its `key`, which is required. But steps do not look there (`line.rs`, `named` passes over what is derived), so only the raw id works (`#19c/~ball.opacity=0`), and only for what the document keeps of a shape: `cx`, or how thick a path's line is, is refused.
     `ui.group`, which is how a program says "these five shapes are the formula", is dissolved before the document hears of it (`live.ts`): its place and opacity are worked into the shapes.
   - A **code model placed by itself** has a name and neither place nor opacity that a step can set.

   The lesson has eight pages, each one program of 64 to 153 lines, with 13 to 46 inputs. That was not the agents' choice: the lesson's README and the brief asked for one `page.js` a page, and the kit draws things as functions, as one does in JavaScript. So what came and went inside it cost an input each. Our guide added to it: "if a step needs many
   values, the page lacks an input". That is right for what a *reader* turns, and wrong for what an *author* moves.
   A whole scene made of such parts: §5.1.
2. **Iron keeps values, and animation is verbs.** All of the document is "this property is this". Undo, overrides and the inspector are about that, and it is good for a drawing. "Flash it", "go round once, then stop" has no place there, so it becomes values that someone has to set back.
3. **The text carried the program.** Three things with three lives were written in one line: the words, what happens, and how long it takes. Rewording a sentence meant editing around the other two.
4. **Time was refused, and everybody had it in a drawer.** Each author worked from seconds kept in notes beside the steps, which the builder threw away. Not wanting a master timeline was right; not wanting to say "two seconds" was not.
5. **The panels came first.** Blocks on a timeline and marks in a text were designed as what is *stored*, so that they could be edited. Then programs had to fit them. They are views.

None of this is the price of having a UI.

## 4. What it would be

- **Things.** What a page shows is made of named parts: a component where a thing has settings of its own (`arrow.times`), a named group with its drawing in it where it has none. Where it is and how strongly it is seen come with every part. **Parts are first of all how a person and an agent read the document** (user,
  2026-12-31: "we WANT them to use components well because that just simplifies our understanding of the doc"); that they can be moved by name follows from it. So reaching into a program by name (`picture.arrow`) may come on top, and not in place of parts: a page of one program would stay unreadable, however much of it could be reached.
- **Cues.** A name on some words. That is all the text knows of the animation.
- **Moves.** A cue has a list of them. Each: a thing, a property, to where, when it begins (seconds after the cue), how long it takes (0: at once), which way (soft or even). Moves of one cue follow or overlap as they like, and one may run on past the next cue. A move takes the thing from wherever it is.
- **Programs can make moves.** Where a loop or a calculation is wanted, a code model gives a list of moves, as it gives a list of shapes now. These are seen on the timeline like the others, and say which program made them.

So moves are in the document by hand or from a program, as shapes are. The language for writing them by hand ends there: no conditions, no nesting, no `until`. **Whoever needs more writes code.** That is the rule that keeps it from growing as steps did.

**What a person sees and does**

| Where | What is there | What can be done by hand |
|---|---|---|
| The text | Words with cues. Point at one: the things it moves light up | Write, put a cue on other words, make a new one |
| The timeline | A row for each thing on the stage now, a bar for each move, a line for each cue | Pull a bar: when it begins. Pull its end: how long it takes |
| The picture | Select a thing: its moves | With Record on, drag it: a new move at the cue one stands at, or another end for the move one stands in |
| A program's moves | The same bars, marked as made | Go to the program |

Every bar made by hand is one entry, so pulling it is an ordinary edit with an ordinary undo. That was the weak point of a script as the source: a bar that came out of a loop or a sum has no one number behind it.

**What becomes of steps.** `line`, `step` and `change` stay as nodes: a step is a cue, a change is a move, with a beginning, a length and a way. Out go `over`, `until`, `as`, `;`, changes written in the text, steps in steps, steps without words, and `pace` on a param. The order stays in the line. How much that is in lines has not been worked out.

**It is not "fix the steps" under another name, though it lies nearer to that than the first version of this note did.** The repairs wished for in the steps plan add words to the language in the text. This takes the language out of the text.

## 5. The trial (2026-12-31)

The same 57 seconds (961 to 1018 of the film) were built by fresh agents in three ways, twice each, by Opus 5.6 and Astra 6.3. The things in the picture were drawn for all alike. Then the other model, which had not seen the scene, made three later changes to each: a sweep that
takes longer and goes on under three other things; a sentence that moves with what happens at it; something new in the middle.
**All six scenes and all 18 changes came out right**, by pictures at 88 moments each against the film, against each other and against the version before.

| (scene built by Opus, by Astra) | plain page | steps | script with cues |
|---|---|---|---|
| To build it, s | 382, 217 | 391, 179 | 167, 135 |
| Characters written | 9,445, 11,633, with a player and a page | 5,053, 4,773 | 5,581, 5,395 |
| Inputs or properties | 19, – | 18, 18 | 20, 20 |
| Change 1, the sweep, s | 38, 71 | 45, 108 | 31, 98 |
| Change 2, s | 23, 14 | 29, 28 | 18, 23 |
| Change 3, s | 20, 13 | 19, 23 | 24, 19 |
| Steps without words, after change 2 | 0 | 7, 7 | 0 |

- **Agents manage all three.** Two scenes each is too few to call one faster. Steps are the shortest to write, and their changes cost hardly more.
- **What steps could not say cost something that time and length do not show.** Both authors, apart from one another, made second copies of three inputs (`wound2`, `replaySeconds`) because a step cannot say "from here again". The sweep became four steps, then eight, each with a value worked out by hand
  (2.03646, 2.03333, 2.03125 …), all of which are wrong as soon as anything near is moved. Each of the seven without words is one more key for the reader. And the film's lengths are in notes that the document never gets, so a reader sees a move of two seconds in 0.9.
- **In the script, and in the table, the sweep was one number.** On both plain pages it also broke the player, which took moves to be over when the next begin; Iron has to get that right once.
- **No way cured the forgotten reset.** "At once back to 6 s, the arrow once, the beats gone" was three things to remember, in every one.
- **Lengths or ends?** With lengths, those who knew the ends did sums. With ends, making something early longer means shifting all after it. Both complained.

### 5.1 Do agents make parts?

The same scene again, as a script that builds the page, with nothing said about how to build it up. What stands on the page, as Iron lists it:

| Guide | By | Things on the page | Loose params | s |
|---|---|---|---|---|
| as it was | Opus | one program, `picture` | 18 | 682 |
| as it was | Astra | one program, `Transform` | 16 | 227 |
| PARTS, first draft | Opus | look, strip, beats, coil, centre, name, formula, strike, speed, twoMore, fiveMore, arrow, two, lines | 5 | 495 |
| PARTS, first draft | Astra | spotlight, lines, signal, rate, coil, centre, arrow, pair, five, integral, strike, frame, name, beats, two | 11 | 252 |
| PARTS, as it is now | Opus | plane, coil, look, two-more, five-more, arrow, centre, speed, strip, beats, formula, name, two | 5 | 300 |
| PARTS, as it is now | Astra | plane, coil, speed, centre, light, integral, strip, arrow | 5 | 201 |

- **They do not by themselves, and they do when the guide says so.** The old guide spoke of components as something to define once and place many times, no example made one, and it said "if a step needs many values, the page lacks an input". The pictures are as good in all of them.
- **A draft that named groups first left settings loose** (`times`, `brace`, `flight`): a group has none of its own. So a component comes first now.
- What is loose beyond what several things share is there because of steps (`longer`, `expand`): a fresh start, and one thing after another inside a step (§4, moves).
- Found by it and repaired: a param given to a component came in as its id (`NaN` in the picture, without a word); and a part whose opacity nobody had written stayed faded on the screen when the reader went back (`graph.rs`, `driven`).
- One scene, two agents each, and it was told by somebody who wanted parts. Whether the guide does it for other pages is not known.

**Iron says so, too** (`parts` in what a commit answers): a program that draws straight onto a page out of six params or more that no other program uses. Of the six pages above it names the two that are one program, and nothing in the demo. Whether agents then do it has not been tried.

### 5.2 What the trial does not show

One scene, chosen from a chapter I had just rewritten, and the wanted times were given as a table, which helps whatever looks like a table. I wrote the script kit, and knew what steps were bad at when I chose the first change. The `over=` that shares by how long steps take would
have saved most of that one. Agents did the work; no person tried any of it by hand. The moves that §4 proposes were not tried in Iron: the table on the plain page is the nearest to it.

## 6. What speaks against it, and what is not known

- **If most moves come from programs after all**, the timeline is for looking only. In the chapter above there was one loop and one stagger in 53 lines; in the trial, one helper used twice.
- **Moving one bar does not move those after it.** A way to pull all that follow is needed, and "begins when that one is done" is the first word with which the language would start to grow again.
- **A reader who turns something** while the script holds it: the try with Keep and Reset (steps plan, §5 there) is needed here as well.
- **What lives on by itself** (an engine running, a simulation) is not in the trace. It is switched on and off by it, as now.
- **Two texts on one line of cues**, and two people in one, have not been thought through.
- The syntax in the text, its parser and its editor marks, a few days old, are thrown away.
