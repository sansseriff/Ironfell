# Round 2: the plan-1 exit re-run (2026-12-09)

The second red-team round of the crusade ([`../README.md`](../README.md)), run as
`BL-8`, the exit of [`../plan-1.md`](../plan-1.md). It feeds Plan 2.

**Set-up:** the same as [round 1](../round-1/README.md):
- Arms: A is standalone HTML, B is Iron code mode.
- Model: `claude-opus-5-5` at high effort.
- Human steps are scripted between turns.

This round adds **Task 5**, the composition task:
- A reusable RC filter-stage component computes its own ABCD matrix and its unloaded
  response.
- A reusable cascade of three stages computes its response from the stages' computed
  outputs.
- A second copy of the cascade overrides one stage's capacitor.
- A Monte Carlo tolerance study reads the second cascade's stages.

The prompts are at the top of each task report. The procedure is the run-iron skill's
"Red-team rounds".

| Part | File |
|---|---|
| 1. Cost and checks | [`1-cost.md`](1-cost.md), [`tasks/`](tasks/), [`shots/`](shots/) |
| 2. Visual quality (blind) | [`2-visual.md`](2-visual.md), [`judging/`](judging/) |
| 3. What it feeds | [`../plan-1.md`](../plan-1.md) `BL-8`, Plan 2 (§5) |

## Exit criteria (plan 1)

| Criterion | Result |
|---|---|
| Iron ≤ 1.0× Arm A's cost on Tasks 3 and 4 | **Task 4 met (0.90×). Task 3 missed (1.09×)**, a tie within the ±20% noise (round 1: 1.28× and 1.01×) |
| Functional checks at parity or better | **Met.** Iron 44/46, HTML 37/41 (round 1: 37/40 and 37/38) |
| Blind visual judging at parity on finish and on explanatory value | **Missed, by more than in round 1.** HTML won 21 of 22 judgments (round 1: 13 of 18) |
| No floor function that exists only so the plot can stay pure XML | **Met** (`BL-3`; `BL-7`'s audit stages the rest) |
| Code mode on typed RPCs: no `host.save()` dumps, no `<edit>` strings | **Met** (`BL-10`) |

## Findings: cost and checks

- **Overall:**
  - Cost 0.93×, wall clock 0.80×, code written 0.76×.
  - Tokens 1.44×, up from 1.19× in round 1.
- **The brief's tasks still favour Iron, though by less on Task 1:**
  - Task 1: 0.83× (round 1: 0.72×).
  - Task 2: 0.65× (round 1: 0.67×).
- **The red-team tasks moved towards Iron:**
  - Task 3: 1.28× → 1.09×.
  - Task 4: 1.01× → 0.90×, with 0.41× the code.
  - Plots are now placed (`std:plot`), not hand-drawn, which removes round 1's main
    confound.
- **Checks: Iron passed every check on Tasks 2, 3 and 4. HTML's failures were:**
  - The manual override lost on reload (Task 2, as in round 1).
  - No Cmd+Z for Optimize, and a lens drag the harness couldn't find (Task 3).
  - On Task 5, Cmd+Z after Resample failed on both arms; the prompt did not ask for it.
- **Iron's one real functional failure was a product bug, now fixed:** the Reset
  Overrides button could not clear the overrides (Task 1).
  - The cause: a drag stores overrides as a formula, `record(G1: …)`. A button press
    went through drag inversion, found no free leaf and refused.
  - `Store::fire_at` now writes over a formula that reads nothing, and
    `library::a_button_writes_its_target…` covers it.
- **Task 5 is the expensive one for Iron:** 1.44× cost and 5.3× tokens.
  - Code mode has no way to define a component, so the agent couldn't make the stage or
    the cascade reusable. It built four code models per cascade (`Cascade A / stage
    1…3`, `total`) and wrote them all again for the second cascade.
  - Kernels reading kernels did work: `total` reads `s1`–`s3`, and the tolerance model
    reads cascade B's stages.
  - The per-copy override was just a different input value on a hand-copied model, not
    an override of a component instance.
  - HTML wrote two classes in 0.40× the tokens and fewer turns of reading.

## Findings: visual quality

- **HTML won 21 of 22 judgments** (Opus 11/11, Sol 10/11), on every task. The only Iron
  win was Sol's on Task 1 turn 5, by a margin of 1.
- **Same content, weaker finish, as in round 1.**
  - Both arms show what was asked: requests visible 4.45–4.91 on both sides.
  - Iron's mean quality was 2.5–3.75 (Opus) and 3.5–4.0 (Sol), against 4.2–4.9 for HTML.
- **`BL-9`'s 3D defaults backfired.** Both judges named the ground grid and the grey
  falloff in nearly every 3D pair, calling them "viewport defaults" that compete with
  the model. The object also sits small in its frame. 3D scores were 2.0 (Opus) and 2.5
  (Sol), against 4.0 and 4.75 for HTML.
- **Plots look under-ticked.** Opus noted "almost no axis ticks" on Task 2's plot, which
  has one y label. The kernel's tick count follows the plot's height, and these plots
  are short.
- **Text collides.** Every Iron task had overlapping captions, clipped readouts, labels
  stacked on vias or runoff past a panel's edge. Nothing in Iron measures text or keeps
  labels apart, so the author can't see the collisions.
- **What HTML had that Iron lacked:**
  - structured readout tables (DRC, ABCD, limiting pairs);
  - exact reference curves;
  - labels placed at the feature they name;
  - formatted log axes;
  - large, restrained 3D views.

## Caveats

- **Sample size.** n = 1 per task and arm. Treat ratios within about ±20% as ties, so
  Task 3's 1.09× is a tie.
- **Interruptions.** Two sets of turns had to be re-run:
  - Task 3's turns 4–5 hit API 500s and the 20-minute turn limit.
  - Task 4's turn 3 hit the account's rate limit.

  Both arms of each were rewound to the turn before: the agent's session was cut before
  that turn's prompt and the page restored, then the turns were re-run. The failed
  attempts are kept as `ratelimited-turn-*`, and their cost is not in the totals.
  `1-cost.md` lists all of this.
- **Harness errors, re-verified with `replay.ts`:**
  - Three HTML-arm checks ran on a blank page, because a resumed run that starts at a
    human step never opened the page.
  - One label read "RkΩ" because the harness joined text without spaces.
- **Iron's red-X check.** The harness's focus click becomes a point of the pen stroke, so
  each X gains a long tail. The check was judged from the screenshot: the agent removed
  exactly the marked vias. The harness fix is still open.
- **Cost accounting.** The CLI's `total_cost_usd` is the session's running total. The
  report has always taken each turn's difference, and the harness now stores the total
  as `sessionCostUsd`, keeping round 1 unchanged.
