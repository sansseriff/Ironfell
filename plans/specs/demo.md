# The demo

**Status:** Rebuilt 2026-12-22 for iron_engine. It replaces the scene and gallery of 2026-11-13.

What a first visit (`?demo`, or a new scope from the demo) shows. It is an ordinary Iron
document, `src-ui/demo/demo.json`, loaded only when a page wants it (`src-ui/demo/index.ts`).
No engine code knows about it.

See the [library audit and final drag comparison](demo-library.md) for the seven pages after the geometry and plot work.

## 1. Pages

| Page | Shows | Drag |
|---|---|---|
| Heatsink | Fins solved for heat and pressure, cut open in 3D, a clip that walks around it | airflow, pins, the cut (its slider or the ball in 3D), the operating point |
| Cantilever beam | Deflection and stress in 3D, shear and moment diagrams, a safety factor | the load along the beam, in 3D or in the diagram |
| Achromatic doublet | Exact refraction at four surfaces, spot diagram, focal shift by colour, the same rays in 3D | a surface's rim, a lens, the detector; buttons find the best focus |
| Ising model | 128 × 128 spins, live, against Onsager's exact solution | temperature and field; paint on the lattice; scan through the transition |
| Low-pass filter | Bode plot, schematic with E24 parts, step response | the cutoff on the plot, Q |
| Solar + battery | A house's day in 15-minute steps | the solar peak on the chart, the battery |
| Cryogenic coax | Heat in against signal out along a radiating cable, cut open in 3D | length, temperatures, the dot on the trade-off curve |

A narrative, `tour`, stands beside them with live values and a view block for each page.

The heatsink, beam, filter and battery pages came from the last Iron-against-HTML
benchmark round's Iron documents. The other three were rewritten from the earlier rounds'
physics. All seven share one palette, whose tokens follow the theme.

## 2. Changing it

Open `?demo`, edit, and write `await __iron.save()` over `demo.json`. Then run
`retained-demo.mjs` (run-iron skill): it fails when a page does not fit its view, a model
errors, a drag stops doing its job, or one undo does not take it back. A file format change
that bumps `serial::SCHEMA` has to rewrite `demo.json` and the two fixtures too.

## 3. What the engine does for it

- **A page opens whole.** A view shrinks what its page draws to fit until the person
  pans, zooms or presses in it, and a hidden tab keeps its camera (`Fit`, `Editor.left`).
- **A framed 3D scene that takes a drag.** `affords.style: 'select: open'` on an embed: a
  drag inside turns the view, or pulls a solid that has a `drag`; the frame stays put. The
  wheel stays the page's until the person has gone in. Without it a drag moves the
  frame and a double-click goes in, as before.
- **A 3D handle** (`mesh3d` with `drag`) follows the pointer along the scene's x or y axis;
  `scale` is the input's units per unit of the scene.
- **A press on a label** over a draggable shape reaches the shape.
- **What an action sets is kept** though later requests of the same model have passed it:
  a model on a clock, or a release in the same frame as the last move.
- **No tab for a 3D scene that a page frames.**

## 4. The old scenes

`tests/fixtures/scene.json` and `gallery.json` are the 2026-11-13 demo, for the scripts and
tests written against it (`?demo=scene`, `?demo=gallery`, dev server only). The gallery's
markup is `core/iron_document/tests/gallery/`.

## 5. Live model drags

22 December 2026 · iron_engine WebGPU. The worker draws a stroke's proposed
`set` on a local copy of its inputs. A move changes no document leaf. The proposed inputs stay active between moves, including on a clock tick. Cancel ignores the proposed set and redraws the authored
inputs. Release draws the proposed values and uses the existing handle transaction. A failed write requests a fresh evaluation. The lens drops its held geometry on both release and cancel. The web host includes
linked models in a preview batch and records the exact upstream request
for each substituted field. When that answer reaches the graph, a consumer
that already ran on it stays current. Other changed fields still wake it.
A worker restart keeps the inputs it received before the interruption.

Run `bun .claude/skills/run-iron/fps.mjs` with BASE set to a dedicated
server, after the fast build and with no builds running. M5, headed Chrome
at 1680 × 1000 CSS px, 2×. Each column is a single 1.5 s out-and-back drag.
Counts are presentations requested by iron_engine per second, including
any unrelated motion on the page. They do not measure display refresh.
Short runs vary. The baseline, first linked run and final reviewed build
used the original script unchanged. Two other post-review cut attempts
gave 16.7/s (last mesh 972 KiB) and 2.7/s (no model requests). The checked-in
driver now allows undo to settle before another press on the same page.
Verify cut engagement from the model trace. The final run ended at 1,846 KiB.

| Drag | d100ad80 | Linked previews | Repeat | After review |
| --- | ---: | ---: | ---: | ---: |
| Heatsink airflow | 30 | 28 | 26.7 | 27.3 |
| Heatsink cut | 48.7 | 46.7 | 46 | 46 |
| Beam load | 37.3 | 42.7 | 42.7 | 43.3 |
| Doublet rim | 0 | 50.7 | 54.7 | 54 |
| Filter cutoff | 46 | 43.3 | 43.3 | 42.7 |
| Solar peak | 19.3 | 19.3 | 19.3 | 19.3 |
| Coax length | 60.7 | 60 | 60.7 | 60.7 |
| Ising temperature | 52 | 50.7 | 59.3 | 60 |

The old beam answered 73 times/s for 37 physics runs/s. Both now answered
42 times/s. Ising simulation and plots went from 52 and 104 to 51 and 51.
The rim went from only prescription answering to all six models answering
50 times/s. Solar had 88 planner results but exactly 29 visible states in
a separate trace of the returned peak. It starts at 5 kW, steps by 0.1 to
6.4 and returns to 5. All 29 were drawn. Keep the authored precision.

Airflow delivered 14 heatsink answers/s and dropped 61 answers in the
original window. The first linked run delivered 24/s and dropped none.
This increased upload work. In a separate instrumented cut drag, 68 runs
of the 1,842 KiB model took a median 1.2 ms in the kernel, 0.9 ms to
normalize, 1.86 ms for the remaining worker evaluation including JSON,
and 2.12 ms to write the shared answer including another JSON encoding.
Asynchronous delivery into Wasm took 8.05 ms median. It runs outside the
mid-frame collection timer. Do not sum these medians. Next apply the
[kernel geometry contract](kernel-geometry.md) and remeasure.

The expanded retained-demo check reads ray RMS and solar peak before
release, checks Escape and verifies a subsequent commit and one undo.
At 2× the ten edits and orbits passed, as did retained-parts and
retained-boxes (one text pixel differed by 7, within its sample tolerance).
The six smoke assertions, 19 code_model tests and 17 focused Bun tests passed.
