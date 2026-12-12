# Continuity benchmark

A fresh agent inherits a document someone else built, then works on it with a person for
20 turns while the person keeps editing between turns. The other benchmarks (`run-vfs.ts`,
`e3/run-e3.ts`, `run-round.sh`) start from an empty page and run 2–5 turns. This one asks:

- **Orientation:** what it costs an agent to understand a document it didn't write.
- **Coauthorship:** whether it keeps what the author and the person made while it works
  (the preservation ledger), and whether its own earlier work survives (regressions).
- **Cost by phase:** where the money goes across a long session (orient, extend,
  refactor, interleave, recall), and how context grows turn by turn.

It reuses the existing harness: `page-host.ts` for the headless page, `vfs/mcp-vfs.ts` for
the agent's tools (arms `vfs-tx` and `vfs-svelte`), `vfs/prompts.ts` for the system prompt,
and the same Claude CLI invocation as `vfs/run-vfs.ts`.

## Running it

From the repo root. The dev server must be serving the app on 5173 (run-iron skill).

| Command | Spend | Time |
|---|---|---|
| `cd .claude/skills/run-iron/code-bench/continuity && bun test ./continuity.test.ts` | free | < 1 s |
| `bun .claude/skills/run-iron/code-bench/continuity/run-continuity.ts` (no agent) | free | ~25 s |
| `… run-continuity.ts --agent oracle` (scripted edits, a harness test) | free | ~25 s |
| `… run-continuity.ts --agent claude --paid --arm vfs-tx` (all 20 turns) | **~$25–70 per arm** | **~1–2 h per arm** |

Bun skips dot-directories when it looks for tests, so run the tests by explicit path, as
above. `bun test .claude/…/continuity` finds nothing.

**The paid run needs a check-in with the user first** (AGENTS.md). Without `--paid`,
`--agent claude` refuses to start and prints the estimate. The estimate comes from the
2-turn VFS runs of 2026-12-10, which cost $1.0–3.4 a turn on Opus 5.5 at high effort, with
later turns costing more as the cached context grows. Correct it here after the first
real run.

Options:

- `--arm vfs-tx|vfs-svelte`: which tool set the agent gets (`vfs/mcp-vfs.ts`).
- `--model`, `--effort`, `--max-turns` (agent steps per turn, default 40).
- `--turns 1-20`: a range. If it starts after turn 1, the work of earlier turns is
  missing, so human edits and sticky checks that build on it skip.
- `--sessions resume|fresh`: `resume` (the default) is one agent across all 20 turns.
  `fresh` starts a new agent every turn, which is the no-memory ablation. Compare the two
  to see what conversation memory buys in the recall phase.
- `--resume <outDir>`: continue an interrupted run after its last finished turn. It loads
  that turn's saved document, so undo history and the tracking of the person's earlier
  marks start fresh, and the report says so.
- `--doc <file.iron.json>`: start from a saved document instead of the seed. There is no
  author ledger then, only the person's edits are checked, and the person's edits that
  look for the seed's parts skip.
- `--out <dir>` (default `.agents/bench/continuity-<arm|none|oracle>-<time>`), `--url`,
  `--port` (default 5361; give parallel runs different ports).

## What happens

1. **Seed** (`seed.ts`). The colleague's document is built through `tx.*`, so it survives
   schema bumps where a saved fixture would not. It is a PDN decoupling study for one rail:
   - sliders for Vdd, ripple budget and load step;
   - a `DecapBank` component (with a JS kernel) placed three times;
   - a `zsum_v2` code model that combines the banks and draws a draggable floorplan;
   - a log-log |Z(f)| plot with open plot children, three readouts, a reset button;
   - an unused `legacy_k` param, and a `notes` page.

   Then comes its pre-history: the colleague dragged c4 and deleted c6. The document is
   saved and reopened, so the agent inherits a file, not the colleague's undo stack. The
   person's-delta baseline is set after that, so nothing in `iron_human_delta` gives the
   colleague's edits away. The agent has to find them in the document.
2. **Turns** (`script.ts`). Before each turn, any scripted human edit for it runs
   (`human-edits.ts`). Then the agent turn runs, the person's-delta baseline is marked, a
   screenshot and the saved document are written, and the checks and the ledger run.

| Phase | Turns | What it tests | The person, before the turn |
|---|---|---|---|
| Orient | 1–3 | Explain the document without editing it, a small change, an addition | — |
| Extend | 4–8 | A 4th bank from the same component, crossing marks, a slider replacing a constant, acting on red marks, distances | 4: drags c2, types Vdd 0.85 · 5: restyles the total line, moves the results column · 7: red box and note on c5, sets the new slider to 48 pH, deletes the c3 label |
| Refactor | 9–12 | Split the model, rename to BOM refdes, a titled panel, a second rail | 9: hand-edits the model's source (40 → 55 pH/mm, with a comment) · 12: widens the plot, types ripple 2.5 % |
| Interleave | 13–17 | Report what changed, conditional colour, mm snapping, a partial reset, tidy layout, a BOM table | 13: drags c1 and c5 · 16: types 5 for the mid bank's count · 17: adds a note on the notes page |
| Recall | 18–20 | Recall a value the person typed 6 turns earlier; attribute who changed what; a final pass | — |

## What is measured

**Cost** comes from the CLI's stream-json `result` event for each turn: USD, input,
output, cache-read and cache-write tokens, steps and wall time. It is summed by phase and
overall. Tool calls are sorted into:

- `read`: outline, files, inspect, library and the person's delta;
- `write`: anything that commits, including an `iron_run` script that calls `.commit(`;
- `look`: a capture.

`readsBeforeWrite` is the number of read calls before the turn's first write. In the
orient phase it is the price of not knowing the document. The turn table's cache-read
column shows context growing over the session.

**Task checks** (`script.ts`, evaluated by `checks.ts`) are heuristics over the live
document. Some compare the agent's final reply against regexes (`answer`), and two turns
must leave the document byte-identical (`readOnly`, by save hash). A `sticky` check is the
agent's own work. It is re-run after every later turn, and a pass that later fails counts
as a **regression**. Layout checks use the engine's own report (`spatial_query` with
`report: [1600, 1000]`), the one the agent sees after each commit.

**The preservation ledger** (`ledger.ts`) lists what must survive:

- `author`: the colleague's title, notes, `legacy_k`, the `lplane_pH` value until turn 6
  asks to replace it, and the bank component's instances;
- `prior-human`: c4's position until turn 15 asks for a reset, and c6 staying deleted;
- `human`: every edit the scripted person makes, recorded as what the edit actually left,
  read back after it.

Entries are semantic where they can be. For example, "c2 is drawn at x 360" holds
whichever overrides record or model now holds it, so a refactor that carries the drag
across passes, and one that brings a deleted item back fails. Each entry has an active
span (`since` … before `until`). The report gives the first turn each entry broke.

## Outputs

These go in the out dir:

- `report.md`: cost by phase, the turns, the ledger, regressions and the checks in detail;
- `state.json`: everything, including ledger, memo and session id (what `--resume` reads);
- `turn-N.png`, `turn-N.iron.json` and `human-N.png`, with `turn-0.*` for the seed;
- `turn-N-stream.jsonl` (the CLI stream) and `turn-N-tools.jsonl` (each MCP call and its
  result, from `mcp-vfs.ts`).

## Reading the results

- **Re-verify every failed task check by hand before reporting it.** The checks are
  heuristics and can miss a correct solution, for example markers drawn by a code model
  rather than `std:plot_axis`, or a snap implemented some third way. Look at
  `turn-N.png`, `turn-N.iron.json` and the tool log. Ledger failures are more reliable
  (exact values, read back). A person's edit that skipped (for example, a missing target)
  shows as `skipped: …` and is not a failure; a person's edit that failed (for example, a
  pointer drag that did not persist) shows as `FAILED: …`, records no fake ledger entry,
  and exits non-zero.
- **Answer checks are keyword checks.** They show that the reply named the right things,
  not that it explained them well.
- **The oracle** (`oracle.ts`, `--agent oracle`) is a harness test, not a baseline. It
  knows the seed's names: turns 2, 4, 7, 10, 11, 13, 15 and 18 pass their checks, every
  recorded ledger entry holds for all 20 turns, and the other turns' checks fail because
  it does nothing there. With no agent, every recorded ledger entry holds and only the
  vacuous checks pass: the read-only turns, the unchanged worst-case |Z| (`t9-same`),
  `t20-models` and the layout checks. Both still require real pointer drags to persist
  before turns 4 and 13 to exit zero.
- **Pointer drags never fall back to direct writes.** The person's floorplan drags (`c2`
  before turn 4, `c1` and `c5` before turn 13) use the real pointer only and poll
  `iron.sceneItems()` for persistence. If a drag does not persist, the edit records a
  clear failure (`FAILED: …`) instead of writing the overrides record directly or adding a
  fake `drawnAt` ledger entry, and the run exits non-zero. Pointer drag fixes are in
  progress and not yet verified here.

## Findings (2026-12-11)

- **Fixed in `vfs/project.ts` — `repeat.omit` comments.** The `.iron.svelte` projection
  now emits `<!-- @iron-omitted id=… keys=[…]: deleted by hand from what … draws … -->`
  comments for omitted scene keys, so `vfs-svelte` sees the colleague's deleted `c6` in
  `main.iron.svelte`.
- **Fixed in `vfs/project.ts` — component output names.** Code-model inputs wired to
  component outputs now project with the instance name and port name (e.g.
  `out(bulk, "z")`) rather than internal aliases (`out("#1U", "F")`).
- **In progress (unverified here) — floorplan pointer drags.** In the 2026-12-11 dev build
  a pointer press selected the cap (`#P/~c2/Q`) but dragging did not move or persist it.
  Pointer fixes are in progress and have not been live-verified against this harness yet.

## Files

| File | Holds |
|---|---|
| `run-continuity.ts` | The runner: page, seed, turns, the agent (Claude CLI, none or oracle), checks, state, report |
| `seed.ts` | The colleague's document and its pre-history, each returning ledger entries |
| `script.ts` | Phases, the 20 prompts and their checks |
| `human-edits.ts` | The person's edits between turns, each returning the ledger entries it left |
| `ledger.ts` | Entry kinds, the page-side probe, the pure judge |
| `checks.ts` | The page-side check helpers (`H`) and the per-turn check script |
| `metrics.ts` | Stream parsing, tool classes, phase totals, regressions |
| `report.ts` | `report.md` |
| `oracle.ts` | Scripted edits for `--agent oracle` |
| `continuity.test.ts` | Unit tests: script shape, the judge, the parser, totals, regressions, the report, and that every page script compiles |
