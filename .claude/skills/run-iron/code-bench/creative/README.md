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
