# Round 1: the code-model benchmark (2026-12-08)

The first red-team round of the crusade ([`../README.md`](../README.md)). It feeds
[`../plan-1.md`](../plan-1.md).

**Set-up:**
- **Arms.** Arm A is standalone HTML/SVG/JS; Arm B is Iron code mode
  ([`specs/code-model-experiment.md`](../../specs/code-model-experiment.md)).
- **Model.** `claude-opus-5-5` at high effort on both arms, through `claude -p` with a
  resumed session.
- **Human steps.** Scripted between turns.
- **Tasks.**
  - Task 1 (BGA fanout, 5 turns) and Task 2 (linked 2D + 3D + plot, 3 turns) come
    from the experiment's brief.
  - Task 3 (optical bench, 5 turns) and Task 4 (Ising model, 3 turns) are red-team
    tasks, chosen because Iron's value was in doubt.

The prompts are at the top of each task report.

| Part | File | Made by |
|---|---|---|
| 1. Cost and checks | [`1-cost.md`](1-cost.md), [`tasks/`](tasks/), [`shots/`](shots/) | `round.ts report` |
| 2. Visual quality (blind) | [`2-visual.md`](2-visual.md), [`judging/`](judging/) | `round.ts judge`, two judges, `round.ts unblind` |
| 3. Fixes and rework | [`../plan-1.md`](../plan-1.md) | by hand, from the findings below |

The runs (`round.json`) are in the gitignored `.agents/bench/`. The procedure is in the
run-iron skill, under "Red-team rounds".

## Findings: cost and checks

- **Iron won the brief's tasks.**
  - Cost: 0.72× on Task 1 and 0.67× on Task 2.
  - Wall clock: 0.69× and 0.60×.
  - Code written: 0.75× and 0.70×.
  - Undo, overrides and durability came free. Arm A hand-built its own undo and
    storage, lost a manual override in a self-made storage migration (Task 2), and
    reset pitch on reload (Task 1).
- **Iron lost the red-team tasks.**
  - Task 3: 1.28× cost and 1.47× tokens.
  - Task 4: 1.01× cost and 1.40× tokens, though half the code.
  - Its failed checks were the typed table (no text field), the paint stroke (no
    modifiers or strokes) and the red X marks left behind (Task 1).
- **Across all four:** 0.92× cost and 0.92× wall clock, but 1.19× tokens. Checks
  passed: 37/40 for Iron, 37/38 for HTML.
- **Plots were hand-drawn.** The code-mode SDK had no plot (the brief's
  `tx.createPlot` was never built), so Arm B drew every plot by hand. That was a
  quarter to a third of its code on Tasks 2–4, and a confound against Iron on Tasks 3
  and 4.

## Findings: visual quality

- **Same content, weaker presentation.** Both arms show the same share of what was
  asked (4.56 each). Iron loses on how well it explains, how finished it looks and its
  3D. HTML won 6/9 pairs (Opus) and 7/9 (Sol). Without pair 09 (see caveats), that is
  6/8 and 7/8.
- **Iron won the BGA figures.** On Task 1, both judges preferred Iron's restrained
  figures and compact table at least once. HTML over-labelled every via and flooded
  the highlights. Task 1 is the one task where Iron's mean quality was higher with both
  judges.
- **What HTML had that Iron lacked:**
  - derived readouts and reference envelopes (DRC bands, exact curves, F−C spans);
  - dimension lines;
  - large 3D views placed as peers of the 2D views, with depth cues, translucency and
    camera presets.
- **Iron's own faults:**
  - dead space;
  - overlapping axis text and label/line collisions in its hand-drawn plots;
  - small, flat-grey 3D thumbnails;
  - a clipped legend.
- **Toolkit or author?** Both judges read the 3D gap as mostly the author's choices
  (panel size, lighting, framing), since both sides render solids. Sol said the
  screenshots can't separate the two. In practice Iron's defaults steered the author:
  the 3D embed starts small and flat, and plots and annotation are hand-drawn.

## Caveats

- **Sample size.** n = 1 per task and arm, with one model. The same turn varied up to
  2× in cost between attempts, so treat ratios within about ±20% as ties.
- **Harness errors.** Several checks were wrong in the run's harness and were
  re-verified offline, and some need eyes and were judged. All are listed in
  `1-cost.md`.
- **Interrupted turns.** Task 3's turns 4–5 hit a rate limit and were re-run. Task 4's
  turn 3 was interrupted and resumed, and both agents rebuilt their lost work.
- **Pair 09 (Task 4, turn 3)** is about the screenshot's state. Iron's agent had run
  its sweep before the screenshot and HTML's had not. The judges' brief now says to
  judge presentation, not whether a long-running process has been started (the
  template in `code-bench/judge-brief.md`). Round 1's judges got the earlier brief,
  archived in `judging/`.
- **Side balance.** The seeded shuffle put Iron on the left in 7 of 9 pairs.
