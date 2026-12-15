# Iron rework: an unfamiliar project should be easier to extend than to rebuild

**Standing brief and execution order · 2026-12-12.** Start here on every continuation.
[Roadmap status](../roadmap.md#status) records what shipped. This document owns
the goals, evidence, remaining work and order for the rework. [Plan 2](plan-2.md)
and [scopes §10.6](../specs/scopes.md#106-live-rooms-integration-order) give implementation detail.

## Integration checkpoint, 2026-12-15

[Recovery 4A and 4B](../integration-recovery.md) passed local and shared
document execution, delayed chat, same-version reinstall and picture
readiness checks. Chrome compared chat and SDK pixels in worker and main
modes. 4C passed all five worker recovery checks and the Chrome idle test.
5A–5C and one bounded review are complete. Chrome verified transformed
scene hits, Unicode keys, deletion and undo, model inspection and guarded edits.
The [verification log](../integration-recovery.md) records the tests and limits.
Resume the product queue below. The next independent check is the M2
end-to-end authoring trial with the updated SDK. Matched dev deployment
remains separate and requires authorization.

## Integration checkpoint, 2026-12-13

The [recovery plan](../integration-recovery.md) owns the current queue.
The [integration register](../notes/integration-audit.md) records earlier decisions.
Shared inspection, geometric visibility, asset-backed planes and reversible
crop replace parallel implementations. A fresh browser opened a shared URL
and recovered the same edit as the reloaded writer. WebGL2 checks cover
rendered pixels. WebGPU compilation does not establish pixel parity.
The optical trial establishes a correct edit and responsive diagram.
It does not establish that the agent needed vision to diagnose the error.

## Why we are doing this

The original question was how Iron stays useful as AI gets extremely capable.
Give an agent with **no history** control of an unfamiliar 3D environment. Can it
make something as beautiful, dynamic, flexible and scalable as unrestricted
HTML, React, SVG or Three.js? Can the person then edit it, and a different
agent extend it, without destroying earlier decisions? We have not proven this.

Iron owns stable identity, persistence, typed ports, contexts, slots, undo,
overrides, linked views, selection, inspection, collaboration, dependency and
resource management. Code owns algorithms, simulations, custom geometry,
tools and presentation. Keep formulas for reversible, same-frame and wiring
needs. When a task fails, expose the smallest missing general capability.
Do not build a special-purpose component for the test or rewrite the whole
engine. See [the thesis](README.md) and [the original experiments](../specs/code-model-experiment.md).

## How to resume and when to stop

1. Read this file, roadmap Status and the relevant implementation spec. Check
   both checkout and upstream state. Use the **next action** below unless a
   newer user request takes priority. Read it again after compaction or a handoff.
2. Pick the first unmet acceptance check. Delegate most independent work to
   Opus 5.5; try Gemini Neon when available. Keep cross-cutting decisions,
   integration and verification with the lead. Give each agent one file boundary,
   an acceptance test and the relevant goal IDs. Do not wait to start independent work.
3. Verify in the real editor as well as focused tests; follow AGENTS.md for smoke,
   costs, scope limits and safety. Record evidence, failures and limitations here,
   in the owning spec and roadmap. Keep implementation, pushed revision, deployment
   and measured outcomes distinct. Push each verified commit immediately.
4. **A passing subtask is not a stopping point.** Re-read the next action, advance
   it and begin the next unblocked check in the same run. If blocked on permission,
   quota, external dependency or a decision, state exactly what is missing, document
   a reproducible restart point, and advance independent work. Never infer permission
   for paid runs, a merge or production release. Keep the checklist current, not
   a new competing plan per iteration. Change order only with a recorded reason.

## Reconciled priorities

- The first §12 answer specified five capability phases and five comparative
  tests. They remain the scorecard, not a rigid waterfall.
- The first “what’s next?” favored direct manipulation, assets and a Three.js
  challenge. The §12 review then recommended parallel visual feedback, 3D
  expressiveness, programmable interaction and evidence. Keep the mechanical
  assembly as the integration test and start unfamiliar-agent evaluation early.
- The subsequent storage request and approved multiplayer sequence put
  save/load, authoritative ordering, conflict-safe undo, durable retry and
  presence ahead of asset streaming. The image-import review put lazy assets
  before hierarchy, instancing and advanced rendering. Keep these dependencies;
  do not let infrastructure indefinitely postpone visual work.
- The latest review moved visual awareness immediately after presence. This
  resolves the tension: collect baseline evidence alongside presence, close the
  visual loop before the heavy rendering work, and only then scale content.
  The final milestone judges outcomes, not the first time we run a benchmark.

## Checkpoint and next action

**2026-12-13 · Integration takes priority over new trials.** The SDK now reads
the same scoped document view as the editor. Use `fidelity`, `depth`, `expand`
and `connections` to control it, `tree` for structured leaves and bounds, and
`sceneItems` for generated output. The removed outline's independent reference
list and presentation options no longer exist. Model and scene links come
from the document's expression tree. The inspection smoke exercises the
view, model edit, undo guard and generated mesh provenance.


**Active override from Andrew, 2026-12-12.** Simplify, coalesce and integrate.
Suspend feature expansion and further trials until Andrew changes direction.
Use the integration audit in plans/notes. Prefer the engine's rendering,
gestures, typed protocol, subscriptions and document model. Check scope
changes against scopes §8. Separate evidence, behavior and deployment.

The first optical trial on the pre-cleanup build corrected L2 and preserved
11/11 ledger entries. The agent diagnosed from readouts and the trace. The
run had 13 calls, two errors and four image responses in 170 seconds to the
last call. Both perturbations visibly moved the new diagram. This supports
unaided editing. Independent visual diagnosis remains unproven. The grader
walks normalized lines and rasters and distinguishes geometry from visible
motion. Nine scripted controls matched, including a synchronized embed with
little visible displacement. No further benchmark expansion is scheduled.

- `07b4df67`: model isolation, preview settlement, startup theme guard, image
  import and reversible crop. WebGL2 pixels, undo, redo and reload passed.
  A separate intermittent freeze was not reproduced. PNG is still inline.
- `378e3455`: publish/join, optimistic reconciliation, local undo, two-browser
  convergence. The dev workflow passed for this revision; external access
  required authentication. Hidden-page remote replay scaling passed.
- `462f2735`: protocol 2, locked per-room OPFS outbox, fenced writers, durable
  server decisions, automatic reconnect. Verified 31 sync, 38 native engine,
  239 Bun and 20 server tests. Two-browser lost-ack and pre-send reload smokes
  passed. Rejoin the same room after restart; reconnect resets local undo.
  Matching server changes pushed separately, not verified deployed. Keep
  private deployment details outside this repo. Do not deploy mismatched halves.
- Content-addressed OPFS and HTTP byte stores exist. No implication that
  documents are lazy: opening a room still transfers a whole snapshot and log.
  Sleeping hides computation, not memory or download cost.
- M1/2.4: 2D panel camera reads and composition-guarded writes use CSS zoom
  and a document-space centre. Native 1×/2× and stale-view tests and the
  standard WebGL2 smoke passed.
- M1: two WebGL2 browsers at 1× and 2× verified 2D cursors, selection boxes,
  guest identities, opt-in same-composition follow, Escape, departure and no
  authored/undo changes. Loss and reload smokes still pass. No account identity
  or 3D orbit following yet. Run the three room smokes in scopes §10.6.
  Selection overlays read the visible panel's cached bounds only; the live
  check excludes a second, hidden composition even when its id is requested.
- M2 / 2.3 and 2.5: `iron.capture`, `fromPixel`, `toPixel` and `atPoint`
  found an offset rectangle from actual PNG pixels at 1× and 2×, both at
  full density and downsampled. This proves bounds hits, not raster visibility.

## Execution queue and acceptance checks

1. **M1 — finish collaboration.** Ephemeral identities, cursors, remote
   selections, departure/expiry, opt-in follow and immediate escape. Bound
   traffic; never log, undo, persist, replay or wake hidden pages for presence.
   Verify two clients, differing view transforms, disconnect/rejoin, no stale
   peers, unchanged authored versions and ordinary edits under loss. Verify
   matched editor/server on dev when authorized; do not block M2 on release.
2. **M2 — give the agent eyes.** Screenshot pixel → evaluated hit → stable
   generated key → generating source → controlling inputs → guarded edit →
   isolated preview → verified result. Return exact capture bounds, density,
   camera and pixel mapping; test round trips at 1×/2×. Add arbitrary region,
   resolution, current viewport, look-at, multiple views/times, screen bounds,
   visibility versus geometric hits, occlusion and blank-frame diagnostics.
   Compare alternatives without mutating the original. Run A now and repeat.
3. **M3 — scale assets and partial loading.** Replace inline bytes with verified
   references for images and geometry; preserve crop, undo, save, duplicate,
   export, offline and sharing. Demand-fetch, deduplicate decoded resources,
   release GPU memory. Load requested regions and dependency closure; distinguish
   absent from unloaded. Hidden edits invalidate but do not eagerly evaluate.
   Check cold bytes, incremental work, eviction/reopen and crossed remote edits
   against a full-load oracle; retain both axes of the sleeping scaling test.
4. **M4 — remove the creative ceiling.** Nested transforms/groups and reusable
   3D components → shared geometry, instancing and dynamic buffers → UVs and
   textures → authored materials, lights, shadows and environments → glTF/GLB
   import → programmable effects where B/E show need. Improve typography and
   combined 2D/3D presentation. Verify rendered pixels, transformed picking,
   bounds and resource reuse on WebGL2, WebGPU and native. Run B/D.
5. **M5 — programmable interaction.** Ray-based 3D pointer actions, JS
   constraints, custom handles, tools and inspectors, shared simulation time
   and scrubbing. One mechanical assembly must work from a 3D drag, linked
   schematic and generated inspector on the same parameters. Preview live,
   cancel cleanly on Escape/view closure/replacement, undo once. Run E.
6. **M6 — prove persistence.** Close remaining provenance, reusable libraries,
   alternatives and long-project gaps from C. Rerun A–E with independent
   agents and real workflows. Publish negative results and costs too. A pass
   requires comparative evidence, not merely a harness or a scripted oracle.

## Original §12 scorecard

**14 working / 19 partial / 4 not started. No phase exit proven.** Each numbered
item is counted once. W = implemented at the stated scope, P = incomplete or
missing evidence, N = absent. Update totals and cite tests when moving an item.
The December 12 [audit](plan-2.md#original-12-audit-2026-12-12) is historical.

| ID | State | Capability and remaining check |
|---|---|---|
| 1.1 | W | Keep tx.* over virtual files. E3 24.5 vs 30.5 calls; missing repetition makes this provisional. |
| 1.2 | W | Bounded declarative view, stable references and overrides. |
| 1.3 | W | Guarded source edits, planning and stale-version rejection. |
| 1.4 | W | Searchable typed discovery and executable examples. |
| 1.5 | W | Actionable intent and layout errors; visual failures tracked under 2.8. |
| 1.6 | P | Fresh-agent benchmark: run A, not merely the scripted fixture. |
| 2.1 | W | Evaluated scene inspection. |
| 2.2 | W | Stable generated-object queries and keys. |
| 2.3 | P | Pixel ↔ composition, bounds, 3D picks and generated-source trace verified. Raster identity remains. |
| 2.4 | P | Authored cameras, look-at, presets and 2D viewport control. Verify animated cameras. |
| 2.5 | P | 2D panel and arbitrary region/density captures verified. 3D sizing and time still fixed. |
| 2.6 | W | Spatial queries, bounds and rays. |
| 2.7 | W | Screen/world and text measurements; strengthen round-trip tests. |
| 2.8 | P | Layout checks, near-clipped screen bounds and sampled 3D occluders verified. Blank renders and actual raster coverage remain. |
| 2.9 | W | Disposable previews; verify clock advancement and alternative comparisons. |
| 3.1 | W | Indexed meshes, normals and vertex colors. |
| 3.2 | P | Authored transforms; nested generated scenes and component placement remain. |
| 3.3 | N | Shared 3D geometry and instancing. |
| 3.4 | P | Basic materials; authored lighting, shadows and environments remain. |
| 3.5 | P | Image planes and crop; asset references, UVs, mesh textures and import remain. |
| 3.6 | P | Text measurement, fonts and themes; typography parity unmeasured. |
| 3.7 | P | Mixed 2D/3D embeds; judge richer presentation. |
| 3.8 | N | Programmable visual effects. |
| 4.1 | P | Item actions; arbitrary agent-defined tools remain. |
| 4.2 | N | Custom inspectors. |
| 4.3 | W | Procedural clock-driven animation. |
| 4.4 | W | 2D gestures; extend to direct 3D handling. |
| 4.5 | W | Reversible previews, cancellation and single-step undo. |
| 4.6 | P | Clocks and timeline; verify shared time across kernels and views. |
| 4.7 | P | Simulation and rendering paths; measure sustained high-load interaction. |
| 5.1 | P | Twenty-turn editing; scripted baseline only. |
| 5.2 | P | Handoff context and human deltas; measure real agent replacement. |
| 5.3 | P | Document libraries; cross-document reuse remains. |
| 5.4 | P | History and undo; semantic provenance remains. |
| 5.5 | N | Persistent alternatives, takes and comparison. |
| 5.6 | P | Hidden-page and 2D scaling checked; large code-model and 3D workloads remain. |
| 5.7 | P | Engineering examples exist; observe real workflows. |

## Evidence required for the five exits

Save task, revision, backend, prompt, model, attempts, timing, cost, artifacts,
checks and failures. Use identical briefs and fair tools; keep missing trials
visible. Ask before spending. Start with existing harnesses under
`.claude/skills/run-iron/code-bench/`; do not mistake preparation for results.

- **A · unfamiliar project (exits 1 and 2).** Fresh agent, no chat history.
  Correct a misaligned optical element without moving the detector; add a
  synchronized side view explaining the error. Measure exploration, incorrect
  assumptions, time, unintended edits, explanation and verified visual accuracy.
  Exit 1: unaided comprehension and edit. Exit 2: independent visual diagnosis
  and correction. Complete the missing E3 task 5 repetition separately.
- **B · unrestricted creative competition (exit 3).** Same reference and brief,
  Iron vs unrestricted web libraries. Blindly judge beauty, composition, motion,
  legibility, interaction, explanation and fidelity. Include creative work and
  BL-23 engineering tasks. Require no systematic web preference, functional
  parity and report relative cost; apply the stricter BL-23 cost gate too.
- **C · twenty-turn co-authorship (exit 5).** Interleave human moves, deletions,
  overrides, restyling and new requirements. Replace agents without chat history.
  Compare preservation, task completion and cost of turns 16–20 vs 1–5 against
  web projects with normal tooling. Existing projects must become materially
  easier to extend, not merely possible to save.
- **D · scale and continuous time (M3–5).** Exercise 100k animated particles,
  1M samples, thousands of instances, synchronized views, deforming surfaces and
  scrubbing with edits. Record cold load, memory, file size, incremental work,
  frame time, input latency and agent effort. No hidden-page work regression.
- **E · invent an unsupported interaction (exit 4).** Freeze the engine. Build,
  for example, a moving 4D section with linked diagrams or a constrained sculpting
  tool using only the public SDK. Verify it works, diagnose missing primitives,
  then repeat with a new task. No one-off engine feature counts as a pass.
