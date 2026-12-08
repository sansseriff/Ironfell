# Blind visual judging of the code-model benchmark (2026-12-08)

## Method

- **Judges.** Two independent judges, Claude Opus 5.5 and GPT-6.2 Sol, both at high
  effort, each started with the same brief and no knowledge of which setup made which
  side.
- **Pairs.** Nine pairs: each task's final turn plus a middle turn (Task 3 also its 3D
  turn).
- **Images.**
  - Arm A: its page screenshot.
  - Arm B: its viewer screenshot, with Iron's floating toolbar and settings icon
    masked grey.
  - Sides were randomised with a fixed seed. Arm B fell on the left in 7 of 9 pairs.
- **Scoring.** 1–5 per side on legibility, colour semantics, explanatory value,
  finish, 3D and requests visible. Each pair also got a preference with a margin.
- **Files.** The brief and requests are in [`judging-pairs.md`](judging-pairs.md), the
  key in [`judging-key.json`](judging-key.json), and the raw scores in
  `scores-opus.json` and `scores-sol.json`.

## Results (A = standalone HTML, B = Iron code mode)

| Pair | Task, turn | Opus prefers | Sol prefers |
|---|---|---|---|
| 06 | 1 BGA, t3 | B (1) | B (2) |
| 03 | 1 BGA, t5 | B (2) | A (1) |
| 08 | 2 PCB 2D+3D, t1 | A (3) | A (3) |
| 01 | 2 PCB 2D+3D, t3 | A (2) | A (3) |
| 05 | 3 Optics, t2 | A (2) | A (2) |
| 07 | 3 Optics, t4 (3D) | A (3) | A (3) |
| 02 | 3 Optics, t5 | A (3) | A (3) |
| 04 | 4 Ising, t1 | A (2) | A (1) |
| 09 | 4 Ising, t3 | B (1)* | B (1)* |

\* Pair 09 is about the screenshot's state, not its finish. Arm B's agent had run the
sweep before its screenshot, and Arm A's had not, so A's sweep plots were empty. Both
judges said A was the better-finished screen.

Mean scores per arm:

| Axis | A (Opus) | B (Opus) | A (Sol) | B (Sol) |
|---|---|---|---|---|
| Legibility | 3.78 | 3.33 | 4.33 | 4.11 |
| Colour semantics | 4.11 | 3.22 | 4.44 | 4.33 |
| Explanatory value | 4.78 | 3.78 | 5.00 | 4.11 |
| Finish | 4.00 | 2.78 | 4.33 | 3.78 |
| 3D | 4.00 | 2.50 | 4.50 | 2.50 |
| Requests visible | 4.56 | 4.56 | 4.56 | 4.56 |

## Reading

- **Same content, weaker presentation.** Both arms show the same share of what was
  asked (4.56 each). Iron loses on how well it explains, how finished it looks and its
  3D. A won 6/9 (Opus) and 7/9 (Sol), and 5 of 9 pairs if pair 09 is discounted.
- **Iron won the BGA tasks.** On Task 1, both judges preferred B's restrained figures
  and compact table at least once. A over-labelled every via and flooded the
  highlights.
- **What A had that B lacked:**
  - derived readouts and reference envelopes (DRC bands, exact curves, F−C spans);
  - dimension lines;
  - large 3D views placed as peers of the 2D views, with depth cues, translucency and
    camera presets.
- **B's own faults:**
  - dead space;
  - overlapping axis text and label/line collisions in its hand-drawn plots;
  - small, flat-grey 3D thumbnails;
  - a clipped legend.
- **Toolkit or author?** Both judges read the 3D gap as mostly the author's choices
  (panel size, lighting, framing), since both sides render solids. Sol said the
  screenshots can't separate toolkit limits from authoring. In practice the defaults
  steer the author: Iron's 3D embed starts small and flat, and plots and annotation
  are hand-drawn.
