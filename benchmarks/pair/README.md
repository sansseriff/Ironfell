# The pair: one program, in Iron and on a plain page

`programs.js` holds the programs. The same text runs in Iron and on `plain.ts`, a page with SVG for what is flat and three.js for what is solid, where each live property is an effect that sets one attribute, as Svelte and Solid compile to. Same size, light, 2048 px shadow, handle and mouse. On both a shape can be pressed: the browser finds it in SVG, a ray in 3D.

```sh
(cd benchmarks/pair && bun install)            # three.js, here only
BASE=http://localhost:5185/Ironfell/ bun benchmarks/pair/run.mjs [pages] [--rounds 2] [--shots DIR] [--threads] [--floor]
BASE=…                                  bun benchmarks/pair/run.mjs [pages] --look DIR    # only the pictures
```

**28 pages,** each a line of `PAGES`:

- **Tuned on:** `still`, `bars`, `flat`, `solid`, `both`, `group`.
- **Written without looking at the engine:** `network`, `heat`, `curves`, `words`, `readouts`, `list`, `faded`, `sparse`, `scatter`, `spin`. Look here first for what is general.
- **Scenes** (`scenes/`), several programs that read each other, flat and solid: `optics` (rays through a lens, its bench in 3D), `paths` (a walkthrough of Dijkstra's shortest path, with its queue), `board` (a circuit board's pads and holes, with a table and in 3D), `arm` (a robot arm that reaches), `day` (a house's day: sun, use, a battery and what it costs), `quicksort` and `mergesort` (walkthroughs that the handle scrubs). On their own clocks, without the handle: `replay` (quicksort played), `ising`, `orbits` (planets and a transfer), `drum` (a skin that waves), `swings` (a row of pendulums).

It prints a line a page, Iron over plain, and their geometric mean. About 30 s a page. `still` moves the handle alone: what a frame costs before anything else changes. Run it alone. It counts what macOS counts for all of Chrome's processes; `--threads` says it by thread. **Compare instructions, not milliseconds:** the processor runs slower when it has less to do, so a page can do less and take longer. `--shots` saves both pictures: look at them after any change to either side.

**Chrome compiles the engine while it runs.** For some half a minute after a page opens its helper threads optimise our 20 MB of WebAssembly: 5 million instructions a frame at first, 1 after twelve seconds of dragging. It has nothing to do with what a frame needs, and every number here from before 26 December has it in it, some 3 to 5 million too many. Now the page is warmed up first (`--warm ms`), and what those threads still do is told apart.

**Now,** after the first parts of `OG-12` ([the plan](../../plans/specs/one-graph.md)), million instructions a frame, one round:

| | Iron | plain | Iron / plain | the least |
|---|---:|---:|---:|---:|
| `bars`: 120 bars alone | 21.9 | 26.5 | 0.83 | 13.0 |
| `flat` | 26.2 to 28.3 | 23.5 to 25.6 | 1.1 | 13.3 |
| `both` | 34.8 | 33.8 | 1.03 | |
| `solid` | 26.7 | 18.9 to 20.3 | 1.32 to 1.41 | |
| `group`: 120 still bars in a group that moves | 20.7 | 8.7 | 2.4 | |
| `still` | 16.2 | 6.6 | 2.5 | 12.7 |

**Its plain page was slower than it need be until 26 December.** The drag selected its texts, which a page would not let happen (`user-select: none`). `flat` and `both` looked level or better for Iron, 26.3 to 29.7 and 35.4 to 47.6 on the plain side, and are not.

**It has a blind spot.** Each page has one box that changes, and the demos have up to eight, which cost the demos up to 60 passes a frame that no page here has. Look at the demos too (`Iron retained 2D` passes in a frame).

The plain page is not steady: Chrome draws its SVG with more or fewer tiles from one run to the next.

**The wider set,** 26 December, before anything was done for it, Iron over plain:

| | |
|---|---|
| Written without looking | `spin` 0.71, `sparse` 1.02, `scatter` 1.17, `words` 1.18, `curves` 1.25, `heat` 1.50, `network` 1.98, `list` 2.06, `readouts` 2.73, `faded` 3.94. Mean 1.55 |
| Scenes | `swings` 0.95, `board` 1.16, `paths` 1.27, `optics` 1.51, `day` 1.93, `drum` and `mergesort` 1.94, `arm` 2.03, `quicksort` 2.21, `orbits` 2.26, `ising` 2.29, `replay` 3.04. Mean 1.79 |

**Again,** 26 December, with text shaped once and the drawing work on both (fewer passes, writes and draws). A page that plays by itself is now counted by the sixtieth of a second and not by Iron's own frames: Iron draws nothing when nothing changed, which had made `replay` look dearer than it is. One round:

| | |
|---|---|
| Written without looking | `sparse` 1.08, `spin` 1.13, `words` 1.19, `curves` 1.24, `scatter` 1.29, `heat` 1.57, `faded` 1.96, `list` 2.04, `network` 2.16, `readouts` 2.69. Mean 1.56 |
| Scenes | `swings` 0.95, `board` 1.18, `paths` 1.34, `optics` 1.52, `arm` 1.89, `mergesort` 1.96, `day` 2.05, `drum` 2.10, `replay` 2.15, `quicksort` 2.22, `orbits` 2.45, `ising` 2.55. Mean 1.79 |

**The means did not move,** though Iron does less: `faded` 107 to 53 million a frame, `readouts` 55 to 53. The plain side of `spin` alone went from 45 to 27 between the two days. On the pages with little on them Iron costs 17 to 26 million a frame and the plain page 6 to 13, and about 7 of Iron's are what Chrome asks to show a canvas of this size at all, however little is drawn on it.

**At the start,** 25 December 2026, `t3/one-graph`, fast build, Chrome 159, M5, 1600 × 1000 at 2×, a frame while dragging, nothing taken off, two rounds:

| | Iron, million instructions | plain | Iron, ms | plain |
|---|---:|---:|---:|---:|
| `flat`: 120 bars, 60 dots, a curve, 12 numbers | 77, 74 | 25, 35 | 9.6, 10.5 | 6.6, 7.2 |
| `solid`: 169 boxes with shadows | 52, 51 | 21, 21 | 8.7, 8.2 | 9.1, 9.8 |
| `both` | 120, 114 | 36, 43 | 11.8, 10.4 | 8.0, 8.1 |

Known differences: Iron frames its 3D picture with a thin line. The plain page draws each box by itself, as a simple three.js page does. It has no undo, selection or saved document.

**`--floor`** adds `straight.ts` on the flat pages: the least the same design can cost, on one thread and on Iron's three. A property gets its place in the GPU's buffer when the shape is made, and a change is a number and that place. It has no document, zoom, themes or undo, and knows only the shapes of these programs. What Iron costs above it is what to explain.
