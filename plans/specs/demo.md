# The demo

**Status:** Rebuilt 2026-12-22 for iron_engine. It replaces the scene and gallery of 2026-11-13.

What a first visit (`?demo`, or a new scope from the demo) shows. It is an ordinary Iron
document, `src-ui/demo/demo.json`, loaded only when a page wants it (`src-ui/demo/index.ts`).
No engine code knows about it.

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
