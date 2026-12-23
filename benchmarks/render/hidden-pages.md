# Hidden pages in iron_engine

23 December 2026, Apple M5, headed Chrome 159.0.8154.113, iron_engine WebGPU,
1680 × 1000 CSS pixels at 2×, fast wasm build. Run one timing script at a
time with a quiet machine. The original build was `ccc39148` (schema 30).

## What is measured

Run `bun .claude/skills/run-iron/scaling.mjs` against the Vite server
(`BASE` defaults to `http://localhost:5385/Ironfell/`). Set `OUT` to a JSON
file for CPU per window, per draw, stacks, worker calls and frame deltas.
The script visits all seven demo tabs, then operates on the same new square
as the empty control. Inspector and Timeline stay visible. Layers, Tour,
Entities, Model and Library take turns in the left dock. Synthetic documents
add 64, 1,024 and 4,096 lights and the same number of bound rectangles on
hidden pages. One mark reads a sleeping formula. One extra mark per 16
rectangles sits below the viewport.

Each panel gets a discarded drag and undo, idle, 36 drag moves, release,
undo, 36 middle-button pan moves and a round trip to another blank page.
The check reads the square's position after release and undo outside the
timing windows, checks the camera during pan and requires both pages to draw.
Commit and undo include 350 ms for deferred reads and a settling check.
Use the draw count and the shape of the stacks to interpret outliers.
Worker CPU is sampled busy time at a requested 200 µs interval, excluding
idle, program and root samples. Main CPU is the delta in CDP ThreadTime.
Noise limits compare both threads with the empty control and larger synthetic
sizes with the smallest. One run is a regression screen, not an estimate of a
small speedup. A missing subscription, an unrelated expression read, model
request, idle tick or missed gesture fails independently of timing.

## Scope

- Only a visible expression has a subscription. Equal expressions share a
  read. Reconciliation tracks the narrative's own blocks and mention labels.
  The expression records its actual leaf reads, including absent leaves.
  On change the store checks sleeping inputs through layout, repeat and
  constraint watchers. A stale input pulls its own graph path. The engine
  invalidates the expression only if a recorded value differs. This does
  not start a hidden clock. A shared variable or a shown page reading a
  hidden page still keeps that page awake.
- Layers seeks failures displayed on the open rows. Binding errors are
  indexed by their authored row. Other problem lists sort by row. Light
  limits use the page's scoped light index. Inspector reports the selected
  cause and its reason. Only the full Problems list counts other failing
  readers. No schema or stored document changes.
- `cargo test -p iron_engine --lib --features work` checks the same work at
  0, 8 and 128 unrelated pages and on a healthy repeat with 1 and 2,048
  copies. The old global read in the control visits every hidden light.
  `visible-marks.mjs` checks duplicate marks, changes and cancellation,
  undo, scroll, hiding the tab and reading a sleeping formula on return.

## Matched CPU runs

The supplied `hidden-pages.mjs` sampled both threads during two seconds of
dragging and eight short drags with release. CPU below is busy ms/s.
The worker profile originally attributed 648 ms/s of the Tour drag to
`narrative_values`, including 642 in `pull_owners`. The frame graph counter
missed this work because document calls happen outside the tick.

| Window | Worker before | Worker after | Main before | Main after | Draws/s before → after |
|---|---:|---:|---:|---:|---:|
| Empty drag | 53 | 48 | 80 | 67 | 60 → 60 |
| Demo Tour drag | 715 | 46 | 127 | 67 | 59 → 60 |
| Demo Tour short drags | 392 | 26 | 50 | 28 | 27 → 27 |
| Ising running before hiding, Layers open, drag | 43 | 47 | 50 | 70 | 50 → 60 |

All idle windows had zero ticks, draws and asks. Dragging made no model
requests. The Ising control had a different draw rate before the change.

The fixed-input check uses **ms per window**. In the demo Tour drag,
36 calls to read the original narrative cost 384 ms. The new run had
zero calls. For 1,024 hidden lamps the original Layers drag spent 31 ms in
`problem_notes` and 25 ms in Inspector's `problem_causes`.

| Demo Tour | Worker before | Worker after | Main before | Main after |
|---|---:|---:|---:|---:|
| Idle | 1.2 | 1.2 | 5.7 | 6.5 |
| Drag | 425.7 | 31.9 | 63.6 | 84.2 |
| Release | 24.0 | 1.8 | 4.2 | 4.5 |
| Undo | 29.1 | 2.2 | 5.6 | 4.5 |
| Pan | 18.4 | 16.3 | 13.8 | 13.4 |
| Switch | 8.3 | 6.7 | 14.6 | 11.6 |

Main CPU rose on that fixed-count Tour drag, within the empty-control
limit. The two-second run used less main CPU. These runs support the worker
improvement, with no consistent conclusion about main CPU.

| Hidden size | Layers worker drag before → after | Tour worker drag before → after |
|---|---:|---:|
| 0 | 33.3 → 33.9 | 37.4 → 29.8 |
| 64 | 38.0 → 35.1 | 46.1 → 31.9 |
| 1,024 | 92.2 → 35.5 | 607.0 → 28.6 |
| 4,096 | 236.0 → 37.8 | 695.1 → 28.5 |

The old Tour managed only 22 and 2 draws for 36 input moves at the last
two sizes. At 4,096 the subsequent release and undo took 974 and 976 ms
of worker time. The new Tour drew all 36 at each size and used 1.8 and
1.5 ms for release and undo at 4,096. The old build needed an explicit
wait for the probe camera at 4,096, so that row uses a separate run with
sizes reversed. A reversed-order rerun of the patched build measured
30.5 and 29.7 ms for the same two drags at 4,096. All 96 windows passed on
the patched build, including 36 moves in every drag and pan.

The original build failed the worker, duplicate read and input checks. It
did not reliably exceed the main-thread budget. To test that guard in
isolation, a temporary listener spent 4 ms on each demo pointer move.
The guard failed for drag (197.7 ms, limit 120.3) and pan (153.8 ms,
limit 32.2). The listener is absent from the shipping code and the probe.
