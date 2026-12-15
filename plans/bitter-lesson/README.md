# The bitter-lesson crusade

> **Historical thesis and method · 2026-12-15.** The [Iron product plan](mission.md) supersedes this queue. Keep the evidence below for reference. Earlier status labels and instructions are historical.

**Started:** 2026-12-08, after the code-model benchmark
([`specs/code-model-experiment.md`](../specs/code-model-experiment.md) §7).

A series of plans that rework Iron so it stops competing with the model on what the
model does well, and puts its weight where the model on its own keeps failing. This
covers the engine, the floor, components and the agent's SDK. Every plan is set by
red-teaming Iron against an agent with a plain browser, and every plan is judged by
running that red team again.

## What we learned (the thesis each plan tests)

A capable model with raw HTML, SVG and JS matches or beats Iron on numerics, rendering
and new interactions, because it can use the whole platform. Iron won where the model
otherwise rebuilds, badly, the same things every time:

- undo across agent edits and human drags;
- manual overrides that survive regeneration;
- redlines and selection;
- state that lasts across turns;
- views that stay linked.

So Iron owns the **boundary**: identity, history, overrides, reversible drags, typed
ports, contexts, sync between views, and a library that grows. The model owns the
**algorithms**, written in JS (later Python) inside that boundary. Anything Iron built
so that it would never need code, and that code now does better, is a candidate for
deletion.

## The rule for formula versus code

Use a **formula** (the reactive floor) only when one of these holds:
- a person's drag must reverse through it (handle inversion);
- it must follow the cursor in the same frame;
- it is wiring (`= #m.value.minClearance`), a theme token, an animation curve or a
  machine pose.

Use **code** (a code model, or a component kernel) for anything that is an algorithm:
- loops, searches, fits, layout;
- scales, ticks, path generation, statistics, colormaps, solvers.

Don't add a floor function, or XML machinery, whose job is to avoid code.

## Method (every plan)

1. **Red-team.** Run a round: tasks where Iron's value is in doubt, on both arms (Arm A:
   plain HTML; Arm B: Iron code mode), with the same model and effort, and scripted
   human steps between turns. Steps and commands are in the run-iron skill, under
   "Red-team rounds".
2. **Record, in three parts.** Each round gets a folder, `round-N/`:
   - **Cost and checks:** `1-cost.md`, per-task reports, screenshots, and every
     re-verified or judged check. Generated.
   - **Visual quality:** `2-visual.md`, blind, from two judges. Generated.
   - **Findings and caveats:** `README.md`, written by hand.

   The plan that follows opens with a table of what the round showed: each loss, its
   cause, and the item that fixes it.
3. **Fix by deletion first.** Each item says what it deletes and deletes it in the same
   change. Breaking changes are welcome (AGENTS.md): no shims, no migrations.
4. **Exit by re-running** the same tasks, plus one new red-team task for the next plan.

## Budget

The +1,500 net-line circuit breaker in AGENTS.md stays for ordinary work. Crusade plans
replace it with this:

- Each plan states a net-line budget per item.
- Each item deletes the mechanism it replaces in the same change.
- Stop and check in with the user when an item exceeds its budget, or adds a parallel
  mechanism without deleting the old one.

Large gross churn is expected. Large net growth is not.

## Rounds

| Round | What | Feeds |
|---|---|---|
| [`round-1/`](round-1/) | The code-model benchmark: Tasks 1–2 from the brief, Tasks 3–4 red-team; Opus 5.5 at high effort | `plan-1.md` |

## Plans

| Plan | Keys | State |
|---|---|---|
| [`plan-1.md`](plan-1.md): the TS DOM/intent RPC, component boundary, kernels and the plot pilot | `BL-1`–`BL-10` | Drafted 2026-12-08; revised 2026-12-08 (`BL-10` first, council boundaries, Plan 2 staged) |
| [`plan-2.md`](plan-2.md): show the agent what it draws (measured text, layout reports, content-sized kernels, components, forkable parts), then test a Svelte-syntax dialect | `BL-12`–`BL-23` | Drafted 2026-12-09 from round 2 and two syntax councils |

## Architectural direction (council-reviewed 2026-12-08)

- **Rust stays the authoritative document/render/spatial/layout core; the agent surface
  moves to TypeScript.** One-shot `iron_run` scripts observe and edit `iron_document` via
  scoped async DTOs (`iron.tree()`, `iron.find()`, `iron.connections()`, `iron.inRect()`)
  and typed JSON intents (`tx_apply`)—never `<edit>` XML strings, never full-doc
  `host.save()` dumps, and never live remote proxies or JS state mirrors.
- **Strict capability split:** `iron.*` DOM/spatial/provenance APIs are available only in
  agent scripts and modal tools, never inside live reactive `CodeModel` / kernel
  `run(inputs, ui)` functions. No JSX/TSX or browser-DOM layer in Plan 1.
- **Plan 2 ([`plan-2.md`](plan-2.md), drafted 2026-12-09, after round 2):**
  - **Phase A** fixes what round 2 measured: the agent can't see how what it draws will
    look (measured text, layout problem reports, content-sized kernels, defaults), can't
    extend parts (components, readable and forkable parts) and can't edit predictably.
  - **Phase B** tests a Svelte-syntax dialect cheaply.
  - **Round 3** decides whether to adopt the dialect.

  The legacy XML deletion, codegen, the MCP server and native transport from plan 1 §5
  are deferred there.
