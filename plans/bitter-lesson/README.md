# The bitter-lesson crusade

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

1. **Red-team.** Pick tasks where Iron's value is in doubt. Run
   `.claude/skills/run-iron/benchmark-code-model.ts` (Arm A: HTML; Arm B: Iron code
   mode), with the same model and effort, scripted human steps and blind visual
   judging. The run-iron skill has the commands.
2. **Record.** Write what failed and why, in the plan, with the run directories.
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

## Plans

| Plan | Keys | State |
|---|---|---|
| [`plan-1.md`](plan-1.md): the component boundary, kernels and the plot pilot | `BL-1`–`BL-9` | Drafted 2026-12-08 |
