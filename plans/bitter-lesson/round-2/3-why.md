# Round 2: why Iron lost the screens and Task 5 (2026-12-09)

[`README.md`](README.md) holds the numbers. This file asks why. It draws on four
sources:
- the blind written critiques, [`judging/critique-sol.md`](judging/critique-sol.md) and
  [`judging/critique-opus.md`](judging/critique-opus.md);
- the agents' transcripts (`.agents/bench/round-2/<task>/arm-*/turn-N.jsonl`), read with
  small scripts;
- the screens;
- the earlier decision for `tx.*`/`ui.*` over a React-style API (the "Value Prop" thread,
  2026-12-08; plan-1 §1.5).

## 1. What the critics saw

The critics were blind to which side was which. They describe two consistent house
styles: one setup made one side of every pair.

- **HTML: a dense card-based workbench.**
  - Panels sit in coordinated rows.
  - Colour is applied systematically by data role.
  - Numbers are monospaced, with units.
  - It shows secondary evidence an engineer can check: limiting pairs, DRC rules,
    evaluated ABCD matrices, through-focus.
- **Iron: an open white-figure layout.**
  - One generous figure, placed asymmetrically.
  - Leftover space, and edge overflow in pair 11.
  - Small grey ticks.
  - Warning colours on ordinary data.
- **3D.** Iron's 3D shows "a small object over a dense perspective-grid floor". The
  critics read it as "defaults of a common 3D viewport", which it is: the ruled ground
  `BL-9` added, with no fit-to-model framing.
- **Opus adds four points:**
  - Iron's BGA is "closer to a real fanout": every ball escapes through the layers.
    HTML's sparse one-in-four signal pattern "makes the problem easier than requested
    and never flags that".
  - HTML shows two to three times as many quantities. Its 31% larger canvas "explains
    some but not most of that". Iron's lower density "coexists with more dead space".
  - What looks imposed by Iron's toolkit rather than chosen:
    - the identical 3D scene;
    - the global clock widget, which duplicates the app's own play button;
    - the plot's sparse ticks and raw tick labels ("10000", "1e+6");
    - labels at fixed offsets with no collision avoidance;
    - focus outlines left on controls.
  - What HTML chose and won with: monospace numerals with fixed decimals, one meaning
    per colour, card grids, and extra analysis an engineer would ask for next.
- **Interpretation varies run to run.** On Task 1 the two builds differ in net
  assignment, layer model and how much they label (§4). That is n = 1 variance, not a
  toolkit effect.

## 2. Where Iron's agent spends its effort

| | HTML (A) | Iron (B) |
|---|---|---|
| Fixed context per call | ~2.7k tokens | ~9.7k tokens (a 20k-char prompt) |
| Model calls, Tasks 1–4 | 367 | 218 |
| Cached context read, Tasks 1–4 | 11.2M | 14.7M |
| Model calls, Task 5 | 24 | 55 |
| Cached context read, Task 5 | 0.43M | 2.75M |

- **Edit style.** HTML edits a file in large `Write`s and small `Edit`s. Iron runs many
  small scripts, each a model call that re-reads the whole context.
- **What Iron's extra calls are.** Most are not mistakes in its own code. They are
  probes of what Iron does, followed by workarounds.

**SDK gaps hit in most tasks:**

| Failure | Tasks |
|---|---|
| Setting a placed part's input after placing it: `setParam` → "a use has no let facet", `set('inputs.level')` → "no facet inputs", `set` on a plot → "nothing to set". The agent then finds the hidden entity and sets `args.level`, 4–6 calls each time. | 1, 2, 3, 5 |
| A sized `std:readout` refused: "template has no size" | 3, 5 |
| A stack in one transaction can't name a node created later in the same transaction | 1, 3 |
| Re-placing a plot creates a duplicate instead of updating it | 5 (twice) |
| `ui` is not a global inside a code model; it is `run`'s second argument | 5 |

**The library's fixed vocabulary.** Task 5 needed a translucent min–max band behind a
curve: one `<polygon>` in SVG. `std:plot` has no fill-between.
- The agent opened a scratch page and spent 14 calls and 10 captures probing it.
- It found that `area` fills to 0 dB, that alpha colours stack unevenly, and in the end
  faked the band with a heatmap.
- The bitter lesson in small: a part with a closed vocabulary blocks something trivial
  for an author with an open one, and the model has to learn the part by experiment,
  because it has never seen it.

## 3. Task 5: why it cost 5.3× the tokens

- **Turn 1 (22 calls):**
  - 2 probes of the library page's internals to learn the plot.
  - A refused sized readout.
  - `ui` not global.
  - A second plot instead of an update.
  - 6 calls to find how to set a placed slider.
- **Turn 2 (10 calls):** layout by hand. The agent nudged `y` values and re-stacked rows
  to clear overlaps, capturing after each attempt.
- **Turn 3 (23 calls):** the fill-between probe (14 calls), then a duplicate plot to
  delete.
- **Components.** The agent never looked for a way to define one. The prompt has none,
  and the SDK has none.
  - It made the cascade "reusable" as a JavaScript function inside its throwaway build
    script (`rcCascade(page, 'cascade B', R, C)`), which the document never sees.
  - The second cascade is four more hand-made code models.
- **What made HTML cheap.** One `Write` per turn of the whole page (21–34k characters),
  2–4 screenshots, and a few `Edit`s. Two JavaScript classes gave it components for
  free.

## 4. Task 1: the two builds diverged

|  | HTML | Iron |
|---|---|---|
| Net assignment | Ground and signal by ball, in a mixed pattern | Ground, signal or surface by row (rows 0, 1–3 and 4) |
| Routing | Top layer, traces jogging between balls | Signals escape on an inner layer (L2), drawn as parallel purple lines |
| Labels | Every ball (A1–E8); the limiting pair named ("GND ball D4 ↔ trace C4") | None |
| Extras | Two plots (clearance vs via ΔY, clearance vs pitch), via table | One explanatory plot |

- Neither prompt steers this (`code-prompt.ts` has no BGA example). It is ordinary run
  to run variance.
- HTML's reading is better labelled.

**The harness is uneven.** HTML gets a 1600×1000 window. Iron is told to keep within
1500×780, and its drawing toolbar sits over the bottom of that. Iron draws its study in
about 27% less area, then is judged on density. Round 3 should give both arms the same
area.

## 5. The hypothesis: models know HTML and guess with Iron

The transcripts support it, but the guessing is about **design, not syntax**.
- Iron's tool-error rate stays low (1–2 failed calls a task).
- What the agent guesses is everything a browser gives an HTML author for free:
  - where things go (`x: 440, y: 70`);
  - how big text will be (no measurement, so collisions);
  - that a readout can take a size;
  - what `std:plot` can draw;
  - what a good page looks like in this toolkit.
- An HTML author writes flow layout and lets the browser measure text, wrap and align.
  Iron's code models have no flow layout: `ui.stack` in `scene.ts` is a JavaScript
  stacker over sizes the agent declares.
- This is so even though Iron's engine already contains CSS flexbox and grid (Taffy, in
  `iron_layout`) and real text layout (Parley).

## 6. The React-style decision, re-examined

On 2026-12-08 the council chose `tx.*` (one-shot structure) and `ui.*` (live scenes) over
JSX (plan-1 §1.5, item 1). Its reasons fell into two groups:
- **Systems constraints**, which apply if an agent-written tree is the document itself.
- **Ergonomic reasons** against JSX inside code models ("Option A"), which the council
  called a trade-off, not a constraint.

Each reason is checked against round 2 below.

**Systems constraints (the tree as the document of record):**

| Reason | After round 2 |
|---|---|
| S1. Re-rendering a tree severs incoming links (timeline clips, callouts, figure links) unless every node carries a stable id | **Stands, but narrower than it read.** It bites only when a tree is *re-rendered and reconciled*. Markup that only *creates* nodes, as `tx.*` does, is as safe as `tx.*`. |
| S2. A person's drag can't be written back into arbitrary code (`cy={y0 + i*pitch}`) | **Stands.** Overrides solve it the same way for any syntax; the drag writes `overrides[key]`. |
| S3. A document stored as source text turns concurrent edits into text merges | **Stands.** Iron's per-property document is the boundary Iron owns. Don't store pages as source. |

**Ergonomic reasons (JSX inside code models):**

| Reason | After round 2 |
|---|---|
| E1. A small unfamiliar API beats a conflicting prior: "the model knows it doesn't know, reads the `.d.ts` carefully"; with JSX it "guesses instead of checking" | **Mostly overturned.** Its premise holds: syntax errors stayed low. But the guessing moved, not vanished. The agent guessed sizes, positions, text extents and what parts can draw, and lost 21 of 22 judgments on exactly those. An unfamiliar vocabulary costs the model its design priors, not its syntax. |
| E2. JSX doesn't remove learning Iron's own meanings (keys, `drag`, `drives`, overrides) | **Holds, but small.** That surface is a few attributes. Most of what the agent writes is presentation, and that is where the prior pays. |
| E3. `tx.*` versus `ui.*` keeps persistent nodes and derived scene items visibly apart | **Holds.** Keep the two tiers. They can share a markup syntax and stay distinct by where they're used: a kernel's return value is derived; a one-shot `tx.render(…)` creates document nodes. |
| E4. JSX needs a transpiler (sucrase, or a 9–12 MB TypeScript compiler) | **Overturned.** A tagged template (`htm`, about 1 KB, no build step) or plain SVG text parsed into scene items needs no transpiler. |
| E5. "Meet the prior or stay away": an 80%-compatible JSX sits in the uncanny valley | **Holds, and now argues for meeting it.** Iron already contains real CSS flexbox and grid (Taffy) and real text layout (Parley), and its 2D items are SVG's primitives. Iron can meet the prior exactly for a defined subset: SVG elements and attributes, and CSS `display: flex/grid`, `gap`, `padding`, `align-items`. It can refuse everything else with a precise error. `ui.circle({cx, cy, r})` is already SVG's names in a different shape. |

**Verdict:**
- The systems constraints still forbid making agent-written markup the document of
  record.
- They don't forbid markup as the *authoring syntax*, for kernel views (derived) or for
  one-shot creation.
- The ergonomic case against it rested on E1, and round 2 shows E1 measured the wrong
  cost.
- The "nesting friction" trigger plan-1 set for revisiting TSX was the wrong trigger. The
  cost that showed up is lost design priors, not brackets.

## 7. What would cut the guessing most

Ranked by expected effect on the losses above. Each is cheap to A/B on Tasks 1 and 5.

1. **Web vocabulary for kernel views, for real.**
   - A code model returns SVG/HTML markup (`` html`<g>…</g>` `` through `htm`, or an
     SVG string).
   - Iron parses it into scene items, lays out `display: flex/grid` boxes with Taffy, and
     measures and wraps text with Parley.
   - Iron's additions are attributes the model already knows the pattern of:
     `data-key`, `data-drag="y"`, `data-drives="ov.c1.y"`, `data-snap`.
   - Anything outside the subset is refused with a message naming the nearest supported
     form.
   - At the limit, the agent writes the SVG it would have written for Arm A, plus keys.
2. **Fix the SDK gaps that cost calls in four of five tasks.**
   - A placed part's inputs settable as `tx.set(part, { level: 47 })`.
   - Readouts that take a size.
   - Re-placing a part updates it rather than duplicating it.
   - Forward references within one transaction.

   These are cheap and certain.
3. **Open the library parts.** A part takes children drawn in its own coordinate space:
   a plot takes `<path>`/`<polygon>` in data coordinates. No closed vocabulary leaves the
   agent probing a scratch page (Task 5's 14 calls for a fill-between).
4. **Components in code mode** (Plan 2 item 12): a stage and a cascade defined once and
   placed twice, with typed ports and per-instance overrides. This is Task 5's 5.3×.
5. **Defaults that look like a good web page.** Cards, tabular numbers, a table part,
   3D framed to fit on a plain background with no ruled floor (Plan 2 items 13–15).
6. **Harness parity.** The same visible area for both arms, and the drawing toolbar
   hidden in Iron's screenshots.

**What stays Iron's whatever the syntax:**
- the document as per-property nodes;
- undo across agent and person;
- overrides that survive regeneration;
- typed ports and contexts;
- linked 2D/3D views;
- the library.

That is the boundary the crusade says Iron owns. The recommendation moves the
presentation language towards the model and leaves the boundary alone.
