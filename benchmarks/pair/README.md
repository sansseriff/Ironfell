# The pair: one program, in Iron and on a plain page

`programs.js` holds three programs. The same text runs in Iron and on `plain.ts`, a page with SVG for what is flat and three.js for what is solid, where each live property is an effect that sets one attribute, as Svelte and Solid compile to. Same size, light, 2048 px shadow, handle and mouse. On both a shape can be pressed: the browser finds it in SVG, a ray in 3D.

```sh
(cd benchmarks/pair && bun install)            # three.js, here only
BASE=http://localhost:5185/Ironfell/ bun benchmarks/pair/run.mjs [still flat solid both] [--rounds 2] [--shots DIR] [--threads] [--floor]
```

About 65 s for all. `still` moves the handle alone: what a frame costs before anything else changes. Run it alone. It counts what macOS counts for all of Chrome's processes. **Compare instructions, not milliseconds:** the processor runs slower when it has less to do, so a page can do less and take longer (`solid` below). `--shots` saves both pictures: look at them after any change to either side.

**Now,** after `OG-11b` ([the plan](../../plans/specs/one-graph.md)), million instructions a frame, one round; the least from an earlier one:

| | Iron | plain | the least |
|---|---:|---:|---:|
| `still` | 21.3 | 7.2 | 13.5 |
| `bars`: 120 bars alone | 27.2 | 27.6 | 13.9 |
| `flat` | 40.4 | 28.4 | |
| `both` | 51.9 | 47.2 | |

**At the start,** 25 December 2026, `t3/one-graph`, fast build, Chrome 159, M5, 1600 × 1000 at 2×, a frame while dragging, nothing taken off, two rounds:

| | Iron, million instructions | plain | Iron, ms | plain |
|---|---:|---:|---:|---:|
| `flat`: 120 bars, 60 dots, a curve, 12 numbers | 77, 74 | 25, 35 | 9.6, 10.5 | 6.6, 7.2 |
| `solid`: 169 boxes with shadows | 52, 51 | 21, 21 | 8.7, 8.2 | 9.1, 9.8 |
| `both` | 120, 114 | 36, 43 | 11.8, 10.4 | 8.0, 8.1 |

Known differences: Iron frames its 3D picture with a thin line. The plain page draws each box by itself, as a simple three.js page does. It has no undo, selection or saved document.

**`--floor`** adds `straight.ts` on the flat pages: the least the same design can cost, on one thread and on Iron's three. A property gets its place in the GPU's buffer when the shape is made, and a change is a number and that place. It has no document, zoom, themes or undo, and knows only the shapes of these programs. What Iron costs above it is what to explain.
