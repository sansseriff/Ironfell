# Does an algorithm's picture grow more slowly than the algorithm?

Research, 27 December 2026, at `4d620096` (`origin/t3/light-pages`). Nothing in the repository was changed. File references are to that commit. Code and measurements are in [`walkthroughs/`](walkthroughs).

## The answer

**Partly.** Iron already does the hard half: a picture can be a function of a recorded step, so any step can be asked for, in any order. The author still writes by hand **what happens between two steps**: which value went where, what came, what left, how fast. That grows with every new kind of thing that moves.

- **Works today** when one array moves and little comes or goes (linear search, merge sort).
- **Works poorly** when things come and go or several structures move (a call stack, a priority queue, a heap shown twice).
- **In code size, Iron today does not beat SVG.** On four algorithms it took 14 to 49% more tokens. It needed 9 to 16 animation decisions on the three larger ones, where SVG needed 17 to 42.

**Most of the gain is one plain helper of 24 lines** (706 tokens). The author gives a list of states and a function that draws one state. The helper works out the motion from the keys. Animation decisions fall to 1 or 2 per program and stay there. It needs no engine change, and it is not special to Iron: the same helper could run over SVG.

**What only Iron can give is the testing arena.** A program's picture is a set of named shapes with values, at any step, without a screen. I ran three checks on quicksort this way in about 15 ms. They found a real fault in my own walkthrough and caught three of four faults I planted.

## 1. What the three scenes are made of

Every token, sorted by hand ([marked copies](/tmp/council59/scaling/measure)). I count tokens because these files put up to 400 characters on a line. "≈ lines" is the same share of the file's lines.

| | quicksort (70 lines) | mergesort (48) | paths (39) | Grows with |
|---|---:|---:|---:|---|
| The algorithm | 11% ≈ 8 | 15% ≈ 7 | 30% ≈ 12 | itself |
| Recording steps | 16% ≈ 11 | 17% ≈ 8 | 10% ≈ 4 | kinds of step, variables |
| Step to places and colours | 15% ≈ 10 | 9% ≈ 4 | 14% ≈ 5 | variables, structures, views |
| **Easing and between steps** | **16% ≈ 11** | **16% ≈ 8** | **10% ≈ 4** | **each kind of thing that moves** |
| Layout, still drawing, text | 41% ≈ 29 | 41% ≈ 20 | 34% ≈ 13 | structures and views |
| Controls | 0 | 0 | 0 | paid once |
| The rest | 2% | 2% | 2% | paid once |

- **The largest part is layout and text, not animation.** No animation helper touches it.
- **Paid once:** which step it is, and the easing curve ([quicksort.js:31-33](../../benchmarks/pair/scenes/quicksort.js)). Both files write it again, because a model cannot import ([live-prompt.ts:8](../../src-ui/model/live-prompt.ts)).
- **The price also shows as motion that is missing.** `paths.js` has the richest data structure and the least animation. Its queue rows jump 24 px when the order changes ([paths.js:34](../../benchmarks/pair/scenes/paths.js)).

**What the speed test caused, and not Iron.** The same text must run on `plain.ts`, which has no `ui.items`, `ui.labels`, `ui.plot`, `ui.size` or theme colours ([plain.ts:82-90](../../benchmarks/pair/plain.ts)). So the scenes use hex colours, one handle from 0 to 1, no controls and a function per property. The between-steps code is not the test's fault: Iron offers nothing for it.

## 2. The ladder

I wrote four algorithms three ways ([code](walkthroughs)): plain SVG, Iron today, and Iron with the helper.

| | Algorithm alone, tokens | SVG | Iron today | With the helper |
|---|---:|---:|---:|---:|
| Linear search | 52 | 358, **7** decisions | 535, **4** | 391, **1** |
| Quicksort and its call stack | 166 | 1,191, **42** | 1,561, **16** | 961, **2** |
| Heapsort, array and tree | 203 | 1,061, **22** | 1,209, **10** | 884, **2** |
| Dijkstra with its queue | 265 | 1,171, **17** | 1,364, **9** | 1,032, **1** |
| Paid once, not in the rows | | 474 | 0 | 706 |
| Adding the tree to heapsort | | 364, **7** | 339, **4** | 250, **0** |

A *decision* is a place in the code where the author says what moves from where to where, how long, in what order, how something enters or leaves, or when a highlight goes on or off. Each is marked `/*!*/` in the files.

**How each grows**
- **SVG:** with every kind of event. Each highlight must also be taken off again.
- **Iron today:** three decisions at the start, then 1 to 6 for each kind of thing that moves or comes and goes.
- **With the helper:** one, plus one if two things must pass round each other.
- **Tokens grow more slowly than the algorithm in all three, SVG too.** Size is not where SVG fails. SVG fails on decisions, and written this way it cannot go backwards.

**What the helper saves,** outside the algorithm and its record: 36, 55, 43 and 36% of the tokens. The real `mergesort.js`, rewritten, went from 1,454 to 1,214 tokens (17%) but only from 48 to 47 lines. Its values and texts were identical at 801 positions; only the outline around the runs now slides instead of jumping.

**It must be in the toolkit.** Pasted into each program it costs 706 tokens and saves 144 to 600, so it never pays.

**How sure I am**
- *Sure:* all twelve programs run. The Irons ran on the real model runtime ([live.ts](../../src-ui/model/live.ts)) and put every item in the same place at 860 positions. Two looks differ: an entering call's colour, and line widths that now ease. SVG ran on a stand-in page to the right results. I did not run any of it in the Iron app.
- *Fairly sure:* the order of the three, and the shape of the growth.
- *Not sure:* the exact decision counts. I wrote all three versions and chose what counts. Someone else could differ by a third. SVG is written event by event, as the question describes; written as states I expect it would come near the helper's column.

## 3. What the author does by hand today

| | Today | Could the runtime derive it? |
|---|---|---|
| Identity as a value moves | Keys exist and are required. The author still looks up "where was I, where am I next" ([quicksort.js:46](../../benchmarks/pair/scenes/quicksort.js)) | Yes, from the keys |
| Motion between two states | By hand, per property | Yes |
| Enter and leave | By hand. `ui.each` drops an item at once ([live.ts:503](../../src-ui/model/live.ts)). The document's own repeats have `enter_ms` and `exit_ms` ([facet.rs:493](../../core/iron_document/src/facet.rs)), but the API an agent sees does not mention them | Yes |
| Linked views | **Good.** Models read each other's outputs in the same frame ([live-prompt.ts:37](../../src-ui/model/live-prompt.ts)). Each view still animates itself | The motion, yes |
| Backwards and scrubbing | **Good,** if every step is recorded whole | Already |
| Emphasis as a meaning | Possible: `tx.token` makes named colours. No agreed names | Advice is enough |
| Speed, pauses, controls | `std:clock` plays but has no input to seek ([clock.component.js:9-12](../../core/iron_document/src/std/clock.component.js)). `std:slider` scrubs but does not play | A library part |
| Words tied to a step | By hand, and easy to get wrong (section 5) | A default, yes |
| The reader's own input | The scenes work out their steps once, at setup. Steps in a `ui.derived` do follow; I tested it with the helper | Already |

**The engine's own animation is the wrong tool here.** Layout glides and machine transitions start at an event and run on a clock ([graph.rs:430](../../core/iron_document/src/graph.rs)). A walkthrough needs the picture at step 7.4, whichever way you came. Clips can be scrubbed, but the agent's SDK has no verb to make one. Do not wire transitions into models for this.

## 4. What others found (from memory, not looked up)

| | Idea to take | What failed, or its limit |
|---|---|---|
| BALSA, Tango | Mark the *interesting events*. Tango: smooth paths between them | A handler per kind of event, so cost grows with events |
| State mapping (Pavane) | Draw the state, not the event | Cannot tell a swap from two writes unless values have identity |
| Manim | `Transform` between two pictures | Imperative script, video out, nothing to ask it |
| Motion Canvas | Signals with a scrubbable timeline | The timeline is still written by hand |
| Keynote's magic move, Reveal's auto-animate | **Two pictures and matching names give the motion** | Two slides only. Wrong matches when names are guessed |
| FLIP, Svelte `animate:` and `crossfade`, View Transitions | The same for layout, by key | Starts at an event, on a clock. Cannot be scrubbed from a state |
| D3 joins | Enter, update and exit as one idea | Three branches written for every mark, and interrupted transitions |
| Penrose, Bluefish | Say relations, not coordinates | A solver between author and picture; small moves can jump |
| Observable | Cells that follow each other | Motion is left to the author |
| Python Tutor | **Record everything, draw any step, no work for the author** | One generic picture, no meaning |
| Bret Victor | See all steps at once, and change the input | Each example was made by hand |

The helper is Python Tutor's record, Keynote's matching and a drawing function.

## 5. The testing arena

**Against what?** The recorded state on one side, the drawn shapes by key on the other. **When?** At every step and part way between, before the person sees it.

These ran ([checks.ts](/tmp/council59/scaling/measure/checks.ts)); `look` is the proposed call, `x(i)` the author's own layout:

```js
for (let k = 0; k <= last; k++) {
  const { out: { step: s }, items } = look({ at: k });
  // The algorithm: left of i nothing is over the pivot, from i to j nothing is under it.
  s.A.slice(s.lo, s.j).forEach((c, n) => expect(s.lo + n < s.i ? c.v <= pivot : c.v > pivot));
  // The picture: each value stands in its cell, and one frame is drawn for each call.
  s.A.forEach((c, i) => expect(near(items.get('box' + c.id).x, x(i))));
  // The viewer: one thing moves at a time, and the words name what moves.
  const moving = moved(items, look({ at: k + 0.3 }).items);
  expect(kinds(moving).size <= 1 && names(moving).some((n) => words(k + 0.3).includes(n)));
}
```

| | Algorithm | Picture | Viewer |
|---|---|---|---|
| My quicksort | holds | holds | **5 wrong** |
| Planted: `>=` for `<=` | caught | | |
| Planted: `i` not moved on | caught | | |
| Planted: boxes stay where they began | | caught | |
| Planted: a call never leaves the stack | **missed** | **missed** | |

- **A real fault.** At step 30, 6 and 5 change places while the words say "3 is left of i." The words were those of the step before. With the helper one changed name fixes it everywhere. Today each property chooses for itself.
- **A miss worth knowing.** The stack was wrong in the state and the picture agreed with it. A check finds only what it asks.
- **A trap in `paths.js`.** The grid shows each cell's *final* distance from the moment it is found ([paths.js:29](../../benchmarks/pair/scenes/paths.js)). That is true only because of this cost rule. I made vertical moves cost 2 more, and the grid and queue disagreed at 14 of 230 steps. Pixels would not have shown it.
- **One fault I found only by eye.** Halfway through a heap swap, one tree node hides the other. All three versions do it, and none of my checks asked.
- **`quicksort.js`:** in 20 of 59 steps two boxes, `i` and the code highlight all move at once.

**What exists**
- `wire()` gives every shape and value without a browser ([live.ts:548](../../src-ui/model/live.ts)). `live-check.ts` already uses it, but only in the repository's tests.
- Agents have `iron.sceneItems` (key, meta, bounds) and `iron.get(id).data`, for the current step only.

**What is missing**
- **Any step without a commit.** To look at 54 steps an agent must commit 54 times, each an undo step for the person. `tx.preview` returns pictures, not shapes.
- **Text and colour of a shape** in `sceneItems`.
- **More than one step in `iron.verify`.** It looks at each page once, as it stands.
- **The state itself.** `quicksort.js` gives out only the step's number ([quicksort.js:36](../../benchmarks/pair/scenes/quicksort.js)).

## 6. What would get us there

Sizes are estimates.

| | Change | Where | Size | What goes from the three scenes | Risk |
|---|---|---|---|---|---|
| 1 | **`ui.steps(states, at, draw)`** | Toolkit, `live.ts` | +50 lines, +1 example | 240 tokens in mergesort (measured), some 350 in quicksort and 100 in paths (guessed). Few whole lines. Paths' queue would move | Wrong keys give wrong motion. All shapes are redrawn each frame: 0.4 ms for 624 shapes, program side only |
| 2 | **`iron.trial(model, inputs[])`**: run a copy at many inputs, return outputs and shapes by key | SDK and model worker | +150 lines | Nothing. It makes section 5 possible | A new way to run code: needs the 250 ms stop, and a limit on what it returns |
| 3 | **Advice:** record whole states with ids; give the state out; name colours by meaning (`@compared`, `@settled`); draw views as separate models | Prompt | +15 lines | Nothing | More prompt to read |
| 4 | **A player part:** play, step, scrub | Library | +120 lines | Nothing; they have no controls | Overlaps the other agent's work |
| 5 | **`iron.verify` along `at`:** covered, too many at once, off the page part way | SDK, on 2 | +60 lines | Nothing | False alarms. Advice, not errors |

**Not these:**
- A declarative language for algorithm animation. I agree with the brief: it competes with code and loses at the first unusual algorithm.
- Interesting-event handlers, or engine transitions for models.
- `ui.steps` with many options. If it needs more than `move` and `pass`, the author should write code.

**On the crusade's rule.** `ui.steps` replaces code, so it comes close to "never add what exists to avoid code". I think it passes: the algorithm, layout and drawing stay code. It owns only identity between two states, which is the boundary's job.

## The first step

Build change 1 alone on a branch. Give fresh agents three algorithms not used here: red-black insertion, a hash table that resizes, and an LRU cache. Half get `ui.steps`, half do not, three runs each: 18 programs. Run the checks from the test side with `wire()`, so change 2 is not needed yet.

**It fails if** the median program with `ui.steps` is not at least **25% smaller** outside the algorithm and its record. My ladder gave 36 to 55%, by an author who knew the answer. It also fails if more than one of the nine still writes its own in-between code, or if the checks find as many faults as without it.

If it fails, keep change 2 and drop change 1. The arena stands without the helper.
