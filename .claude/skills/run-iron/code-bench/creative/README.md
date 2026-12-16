# Opt-in Creative Benchmark Suite (`code-bench/creative/`)

Opt-in **visual competition** and **novel-interaction invention** benchmark cases built directly on the existing `run-iron/code-bench` harness types (`Step` from `../tasks.ts`, `Check` from `../human.ts`, `PageHost` / `MouseStep` from `../page-host.ts`, `RunState` / `report` from `../report.ts`, and `../images.py`).

**Strictly opt-in:** these cases are NOT registered in `../tasks.ts` (`TASKS`) and are NOT executed by default in `../run-round.sh`. They are intended to be opted into deliberately when evaluating visual craft or bespoke direct-manipulation invention head-to-head.

## Why this suite exists

In the bitter-lesson crusade (`plans/bitter-lesson/README.md` and `round-2/README.md`), two open questions sit beyond baseline engineering correctness:

1. **Visual competition (`visual-competition`):** Can Iron's post-Phase-A layout, typography, open plots, and 3D framing match or beat raw HTML/SVG/JS on publication-grade editorial finish while preserving live manipulation and undo?
2. **Novel-interaction invention (`novel-interaction`):** When a prompt explicitly forbids solving the problem with a wall of stock sliders and asks the agent to *invent* direct-manipulation gestures on the canvas, how do both arms compare on originality, discoverability, live frame pacing, undo, and multi-turn durability?

## Case catalog

| Case ID | Track | Turns | Human steps | Focus |
|---|---|---|---|---|
| `vis-orbital-atlas` | `visual-competition` | 2 | `vis1h1`, `vis1h2` | Publication-grade Earth–Mars transfer atlas: 2D ecliptic diagram + draggable phase handle, launch-window trade plot, linked 3D inclined view, fast-transit vs Hohmann band. |
| `vis-acoustic-chamber` | `visual-competition` | 2 | `vis2h1`, `vis2h2` | Architectural acoustics studio: diverging 2D standing-wave pressure field, draggable listener/speaker markers, log-frequency modal plot, bass-trap attenuation band + mode table. |
| `ix-caustic-sculptor` | `novel-interaction` | 2 | `ix1h1`, `ix1h2` | Freeform optical reflector & caustic sculptor: invented direct canvas sculpting + second complementary focal-window/probe gesture + undoable auto-focus. |
| `ix-linkage-choreographer` | `novel-interaction` | 2 | `ix2h1`, `ix2h2` | Planar four-bar linkage lab: direct 2D joint/crank/coupler-curve sculpting & scrubbing + draggable synthesis waypoints (`W1`–`W3`) + undoable link optimization. |

## Files

- `tasks.ts` — `CREATIVE_CASES`, `CREATIVE_TASKS` (`Record<string, Step[]>`), and lookup helpers.
- `human.ts` — `creativeHumanStep` returning `Check[]` (from `../human.ts`), testing sliders, direct 2D/arc handle drags, mid-drag live reactivity, frame pacing, `Cmd+Z` undo, and paired `human-<step>-before.png` / `human-<step>-after.png` captures.
- `judge-brief.md` — Blind judging prompt template (`{{DIR}}`, `{{COUNT}}`, `{{JUDGE}}`) extending `../judge-brief.md`'s 6 baseline axes with 3 creative axes (`visual_craft`, `interaction_invention`, `interaction_clarity`) and `invented_mechanisms`, with strict blindness and anti-bias calibration rules.
- `judge.ts` — Zero-spend blind judging pipeline (`prepare`, `validate`, `unblind`) reusing `../images.py` for seeded left/right shuffling and Iron chrome masking, enforcing key-outside-judge-dir isolation and leak scanning, and emitting `2-visual-creative.md` with per-track breakdowns.
- `check-local.ts` — Offline, zero-spend local verification script (<2 s, no browser or LLM calls).
- `vq-cases.ts`, `vq-human.ts`, `vq-metrics.py`, `vq-brief.md`, `vq.ts`, `vq-check.ts` — the visual-quality benchmark (below): cases and briefs, the capture and measurement steps, the judge brief, `status`/`prepare`/`validate`/`unblind`, and the offline regression.

## Runnable local checks (zero spend)

Run the full offline verification suite (case schema, opt-in isolation, Arm A JS syntax, mock Arm A & Arm B execution of all 8 human steps, `../report.ts` compatibility, and end-to-end `judge.ts` + `../images.py` blind judging round-trip):

```sh
bun .claude/skills/run-iron/code-bench/creative/check-local.ts
```

## Blind judging workflow (for completed opt-in runs)

Do **not** run paid agent turns or paid judge calls without checking in with the user first (`AGENTS.md`). Once an opt-in round's `arm-a/` and `arm-b/` artifacts exist on disk and a `round.json` points to them:

1. **Prepare blind pairs and briefs** (reuses `../images.py`, keeps `key.json` outside `.agents/judge/<round>/`):
   ```sh
   bun .claude/skills/run-iron/code-bench/creative/judge.ts prepare <round.json>
   ```
2. **Run blind judges** following `AGENTS.md` ("Council review"): latest Claude Opus and latest GPT Sol at high effort via `delegate_task`, passing each judge only its generated `.agents/judge/<round>/brief-<judge>.md`.
3. **Validate judge JSON scores** before unblinding:
   ```sh
   bun .claude/skills/run-iron/code-bench/creative/judge.ts validate .agents/judge/<round>/scores-opus.json .agents/judge-keys/<round>.json
   bun .claude/skills/run-iron/code-bench/creative/judge.ts validate .agents/judge/<round>/scores-sol.json  .agents/judge-keys/<round>.json
   ```
4. **Unblind into `2-visual-creative.md` and `judging/`:**
   ```sh
   bun .claude/skills/run-iron/code-bench/creative/judge.ts unblind <round.json>
   ```

## Visual-quality benchmark (`vq-*`, mission M4 / evidence B)

Iron (arm B) against a named web stack (arm A) on matched briefs, judged blind on
design quality rather than on content. It reuses this suite's driver path, human-step
helpers, leak scan and `../images.py` masking; `judge.ts` and the four cases above are
unchanged.

| Case | Web stack (arm A) | Dim | Dragged in the functional step |
|---|---|---|---|
| `vq-html-filter` | plain HTML/CSS/SVG, no libraries | 2D | cutoff marker on the Bode plot |
| `vq-react-battery` | React 18 + htm from esm.sh | 2D | peak-solar handle |
| `vq-three-beam` | Three.js 0.160 + HTML/SVG | 3D | load arrow |
| `vq-three-heatsink` | Three.js 0.160 + HTML/SVG | 3D | cut-plane handle |

**What is fair and how.** Both arms get the same model, effort, turn budget
(`TURN_MINUTES`) and the identical prompt. Each brief ends with the shared design
contract (`DESIGN_CONTRACT`: wide/narrow reflow, system light/dark, one token set,
recognizable draggable controls in the chosen palette) and a stack line addressed to "a web page" build
(`STACK_LINES`), which is recorded per case and never shown to judges. Steps per case:
build → `<id>-before` (capture light/dark × 1600/900 px, measure with `vq-metrics.py`,
append the measured problems to that arm's next prompt) → the identical refinement
prompt (`VQ_REVISION_PROMPT`, no new content) → `<id>-after` (capture again) →
`<id>-use` (live drag and Cmd+Z through `handleGestureCheck`).

**Judging.** `vq.ts prepare` makes 2 pairs per case (pre- and post-refinement; the
judge can't tell which, since both carry the same request), each side in four views,
with seeded random order and sides, symmetric masking (`judge.mask`: `"none"` by
default, or `"both"`), the key outside the judge dir, and a scan for arm, stack, stage
and file-name leaks. Ten axes (`vq-brief.md`): design quality, layout, light/dark,
colour choices, colour consistency (tokens), draggable affordance, responsive
layout (flex), finish, 3D (null for 2D cases), requests visible. Each defect a judge
reports must name a view, axis, severity and a concrete fix. `unblind` writes
`vq-report.md` and `vq-summary.json` with: preferences with ties (overall, per
stack, per 2D/3D, pre and post), per-axis means and per-pair wins/losses/ties,
refinement gains (post − pre, per axis and composite, cases improved/unchanged/worse),
judge agreement, unblinded actionable defects, and, kept apart from quality, the
harness's functional checks and effort (cost, minutes, tokens, tools, lines).

### Commands

Offline regression (zero spend, ~10 s, no browser or server; synthetic Pillow
screenshots, mocked pages and generated scores; also re-runs `check-local.ts`):

```sh
bun .claude/skills/run-iron/code-bench/creative/vq-check.ts [--keep-tmp]
```

Collect real artifacts. **These turns are paid: check in with the user first.** A turn
that fails with an API error (rate limit, overload) aborts its case with exit 3 rather
than grading a half-built page; move that case's directory aside and rerun it from scratch. It
needs Vite on :5173 for the Iron arm; each case takes roughly two agent turns per arm:

```sh
bash .claude/skills/run-iron/serve.sh start
for t in vq-html-filter vq-react-battery vq-three-beam vq-three-heatsink; do
  TURN_MINUTES=20 bun .claude/skills/run-iron/benchmark-code-model.ts --task $t \
    --model claude-opus-5-5 --effort high --resume .agents/bench/vq-1/$t || break
done
```

Write `.agents/bench/vq-1/round.json`:

```json
{ "round": "vq-1", "date": "YYYY-MM-DD", "model": "claude-opus-5-5", "effort": "high",
  "budget": { "turnMinutes": 20, "turns": 2 },
  "runs": { "vq-html-filter": ".agents/bench/vq-1/vq-html-filter",
            "vq-react-battery": ".agents/bench/vq-1/vq-react-battery",
            "vq-three-beam": ".agents/bench/vq-1/vq-three-beam",
            "vq-three-heatsink": ".agents/bench/vq-1/vq-three-heatsink" },
  "judge": { "seed": 1, "judges": ["opus", "sol"], "mask": "none" } }
```

Then (run paths resolve from the repo root):

```sh
V=.claude/skills/run-iron/code-bench/creative/vq.ts
bun $V status  .agents/bench/vq-1/round.json      # exit 1 lists every missing capture, failed turn, unmatched prompt
bun $V prepare .agents/bench/vq-1/round.json      # .agents/judge/vq-1/ + .agents/judge-keys/vq-1.json
# Judges (paid; ask first): the council pair from AGENTS.md, each given only its brief-<judge>.md
bun $V validate .agents/judge/vq-1/scores-opus.json .agents/judge-keys/vq-1.json
bun $V validate .agents/judge/vq-1/scores-sol.json  .agents/judge-keys/vq-1.json
bun $V unblind .agents/bench/vq-1/round.json      # vq-report.md, vq-summary.json, judging/
```

### Limits

- The offline regression shows that the pipeline runs and rejects malformed input.
  It is not evidence about anyone's visual quality, and the synthetic report says so.
- Judges see static captures; motion, hover and drag feel are covered only by the
  functional `use` step.
- Light/dark relies on Playwright colour-scheme emulation: the web page reloads under
  it, and Iron follows it live only while its appearance setting is "system" (the
  default). Narrow uses `PageHost.ironStudy(900, 1000)` for Iron, so how Iron's
  composition responds to a narrower viewer is part of what is measured.
- `vq-metrics.py` thresholds (`THRESHOLDS` in `vq-human.ts`) are heuristics: a failure
  is a reason to look at the capture, not a verdict.
- The agents' own visual tools are unchanged: arm A's `screenshot` and arm B's
  `iron_capture` show one light, wide view, so they see dark and narrow problems only
  through the harness's measured notes.
- The web arm's handle finder (`CREATIVE_A_LIB`) sees SVG and `data-*` elements only,
  so a canvas or WebGL handle (likely in the Three.js cases) reads as missing.
- `images.py pairs`, used by `judge.ts`, masks arm B only. When an Iron overlay is
  visible, the grey box can show which side is Iron. `vq.ts` masks both sides alike.
