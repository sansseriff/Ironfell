# Iron product plan

**15 December 2026 · One product queue for humans and agents.** Extend an
unfamiliar project more easily than rebuilding it, while matching the creative
freedom of the open web. Start here after every handoff. The
[roadmap](../roadmap.md#status) logs shipped changes. Specs describe mechanisms.
This document decides what remains, in what order, and what counts as success.

## Checkpoint and next action

**Next — M2, trial A.** Give a fresh agent the optical project on the updated
SDK. Ask it to correct the alignment without moving the detector and add a
synchronized side view. Keep the original brief for comparison. Save the
before/after images, hit, source key, input, proposed edit, preview and
preservation checks. Establish whether the agent diagnosed the error visually
or inferred it from readouts. Ask before spending on a run. If blocked, prepare
the fixture and check the account integration baseline independently.

The first run preserved 11/11 ledger entries and passed the edit, but the trace
and readouts explained the diagnosis. Nine scripted controls passed. The pre-recovery run recorded 13 calls, two errors, four image responses and 170 seconds to the last call. Neither
proves independent visual diagnosis. Test reference documents separately so
they do not change the baseline.

| Work | Verified or reported so far | Next decision or check |
|---|---|---|
| M1 · Connected workspaces | Local multiplayer and recovery verified. Account server reported separately. | Check server PR and deployment, then open the same document from two signed-in devices. |
| **M2 · Agent perception and authoring** | Capture, spatial queries, ownership, guarded edits and previews work individually. | **Run A end to end**, then close demonstrated gaps. |
| M3 · Assets and scale | Typed image references, portable archives and lazy image demand work. | Measure partial loading, memory and eviction against full loading. |
| M4 · Creative freedom | Generated scenes, indexed meshes, basic materials and image planes work. | Build hierarchy and shared geometry, then compare visual quality in B and scale in D. |
| M5 · Interaction and simulation | Reversible 2D gestures, clocks and code models work. | Drive one assembly from three interfaces and run E. |
| M6 · Long-lived projects | Stable identities, undo, libraries and change inspection exist. | Measure real handoffs and preservation over twenty turns in C. |
| Parallel · Native agents | Active separate worktree. Progress there is provisional until integrated. | Let its owner finish. Verify document targeting, captures and undo at merge. |

**Order.** Start M2 now. M1 account integration and native agents can advance
independently. After the visual trial, exercise reference-driven authoring,
then M3 → M4 → M5. Collect M6 handoff evidence throughout. Release approval
is separate. Do not wait for deployment to test the SDK.

## Execution queue and acceptance checks

### M1 — Connected workspaces and collaboration

Two WebGL2 clients at 1× and 2× verified guest cursors, selections, follow,
Escape and departure without authored edits. Replay, lost acknowledgements,
reload and writer handoff have local evidence. Signing in and discovering
the same live document across devices remains a separate product check.

1. Establish the current state of [iron-platform PR 2](https://github.com/sansseriff/iron-platform/pull/2)
   and the matching editor/server versions. The account handoff reported
   38 tests, personal and shared organizations, roles, invitations and sessions.
   Google used a test endpoint. Verify real configuration before claiming rollout.
2. Give web and native clients an account library. Open the authoritative
   document by persistent ID by default, with local cache, offline outbox and
   explicit local-only documents. Reserve invitations for granting others access.
3. Verify permissions, account identity, smooth remote highlights, optional 3D
   follow and immediate escape. Keep presence ephemeral and hidden pages idle.

**Pass when** two signed-in devices discover and co-edit one document without
copying keys, disconnect and reconcile without loss. Check role changes, guest
expiry and undo. Opening an independent copy does not satisfy this check.
Use [scope checks](../specs/scopes.md#106-live-rooms-integration-order).

### M2 — Agent perception and authoring

Keep scoped, read-only observation and TypeScript `tx.*` writes. The syntax
experiments are closed. Use guarded source replacements and isolated previews.
Only narrow conflict guards further if real concurrent edits justify it.

1. Follow a screenshot pixel through an evaluated hit, stable generated key,
   generating code and controlling input. Preview alternatives without changing
   the original, commit one guarded edit, then recapture and verify it.
2. Test actual visible pixels versus bounds, occlusion and blank frames.
   Extend existing 1×/2× region and density checks to 3D sizing, animated
   cameras, look-at, multiple times and views, and preview clock advancement.
3. Once the native attachment interface settles, give an agent a technical PDF
   and ask it to build an editable explanation using a named figure and table.
   Retain page citations and check dimensions against the original. Let agents
   use page images and searchable text as needed. Avoid a temporary upload path
   in the retiring chat. M3 owns references that must survive the conversation.

**Pass when** a fresh agent completes A and demonstrates independent visual
diagnosis. Record the separate reference exercise and missing E3 task 5 repeat.

### M3 — scale assets and partial loading

Extend verified image references to geometry and persistent source files (PDFs,
datasets and drawings). Keep transient attachments private unless explicitly
added to a project. Verify reopening and sharing by reference, including
permissions and source provenance. Preserve crop, undo, save, duplicate, export,
offline and sharing. Demand-fetch, deduplicate decoded resources, release GPU
memory. Load requested regions and dependency closure; distinguish absent from
unloaded. Hidden edits invalidate but do not eagerly evaluate. Check cold bytes,
incremental work, eviction/reopen and crossed remote edits against a full-load
oracle; retain both axes of the sleeping scaling test.

### M4 — remove the creative ceiling

Nested transforms/groups and reusable 3D components → shared geometry,
instancing and dynamic buffers → UVs and textures → authored materials, lights,
shadows and environments → glTF/GLB import → programmable effects where B/E show
need. Improve typography and combined 2D/3D presentation. Verify rendered
pixels, transformed picking, bounds and resource reuse on WebGL2, WebGPU and
native. Run B/D.

### M5 — programmable interaction

Ray-based 3D pointer actions, JS constraints, custom handles, tools and
inspectors, shared simulation time and scrubbing. One mechanical assembly must
work from a 3D drag, linked schematic and generated inspector on the same
parameters. Preview live, cancel cleanly on Escape/view closure/replacement,
undo once. Run E.

### M6 — prove persistence

Close remaining provenance, reusable libraries, alternatives and long-project
gaps from C. Rerun A–E with independent agents and real workflows. Publish
negative results and costs too. A pass requires comparative evidence, not merely
a harness or a scripted oracle.

### Parallel track — Native agent ecosystem

The [native spec](../specs/native-agents.md#5-work-order) and its existing
worktree own implementation. No duplicate host, chat rewrite or MCP server
on the main track. As of 2026-12-15, NA-1–NA-7 are built on `t3/native-agents`
(PR #20, not merged); the spec's "Still open" lists what is unverified. Live checks pass on Claude, Codex and Antigravity. The native app
assumes one open document. Undo by actor (a small task) and research questions on very
large and interrelated documents (one engine for several documents, agents working
across them) are in [`../notes/agent-concurrency-and-multi-document.md`](../notes/agent-concurrency-and-multi-document.md).
Reconcile at integration.

- NA-1–3 cover the native host, Claude, Iron MCP tools and Codex.
- NA-4–5 cover provider setup, sign-in and retirement of the enclosed agent
  once its replacement works. Preserve benchmark access to the same tools.
- NA-6–7 cover ACP, registries and multiple provider instances. Web provider
  hosting and unattended job recovery remain separate future decisions.

**Merge checks.** Keep Iron account access, provider login, agent session,
persistent document ID and replaceable runtime distinct. Start a delayed edit
on A, switch the editor to B and verify B stays untouched. Test replacement,
approval, cancellation, ready pixels, one-step undo and reference access.
Reuse SDK transactions and capture readiness across providers. Keep live
kernels isolated from agent privileges. Review the branch before an authorized
merge. Native provider availability alone does not prove unattended execution.

## Completed foundations and remaining limits

Earlier evidence by revision includes WebGL2 crop, undo and reload
(`07b4df67`), collaboration convergence and hidden-page replay (`378e3455`),
and protocol 2 durable retry (`462f2735`). Reconnect resets local undo.
Native 1×/2× camera checks and WebGL2 pixel mapping at two densities passed.
Rooms still load a snapshot and log. Sleeping pages save computation without
establishing memory or download savings.

[Plan 1](plan-1.md) established components, typed reads and writes, kernels and
the plot pilot. The historical HTML baseline won 21/22 visual judgments.
[Plan 2](plan-2.md) and the syntax experiments informed M2. Preserve their
benchmarks, including the BL-23 cost gate. Do not restart the editable markup
experiment. Route instancing and colour rasters to M4, kernel timing, event
ports and custom interaction to M5, reusable parts and history to M6.
External [computational model interop](../specs/model-interop.md) remains
a proposal requiring approval, separate from M5's built-in simulation work.

The [integration recovery log](../integration-recovery.md) closes phases 1–5
at `6b8d862d`. It covers durability and collaboration, asset portability,
crop and picking, independent document execution, capture and worker recovery,
typed replies and scene provenance. The bounded review is complete. Reported
checks include 351 Bun, 836 document and 82 native engine tests, both WASM
builds and Chrome WebGL2 smoke runs. WebGPU pixels remain unverified (M4).
35 other operations still return `unknown`. Type them as affected callers
need them. The [audit](../notes/integration-audit.md) records original findings.
No further general cleanup round is scheduled.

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

## Original §12 scorecard

**Baseline from 12 December — 14 working / 19 partial / 4 not started.**
These historical counts predate recovery. The table tracks capability IDs,
not M1–M6 progress. No comparative exit has been proven. Each numbered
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
| 3.5 | P | Image references, planes and crop verified. Mesh UVs, textures and import remain. |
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
