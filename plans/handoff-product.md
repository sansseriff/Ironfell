# Handoff: the product track (document, compositions, tools, signals)

> **Superseded product handoff · 2026-12-15.** The [Iron product plan](bitter-lesson/mission.md) supersedes this queue. Keep the evidence below for reference. Earlier status labels and instructions are historical.

**Written:** 2026-10-14 on branch `document-spine`, replacing the 2026-10-11 handoff
(now [`archive/handoff-2026-10-11.md`](archive/handoff-2026-10-11.md), whose tasks are all
done). **For:** an agent continuing roadmap work other than rendering performance.
Rendering performance (stage H) has its own handoff, [`handoff-render.md`](handoff-render.md).

## 1. Read, in this order

1. This file.
2. [`roadmap.md`](roadmap.md): the stages and the **Status** table, the record of what
   is done.
3. The spec for the task you pick (§4 below names it).
4. [`specs/document-spine.md`](specs/document-spine.md) §5.10–5.12 for the store's rules,
   if you will touch `iron_document`.
5. [`../AGENTS.md`](../AGENTS.md) for worktree rules, and
   [`.claude/skills/run-iron/SKILL.md`](../.claude/skills/run-iron/SKILL.md) for building,
   driving and the smoke script's expected output.
6. [`guide2/index.html`](guide2/index.html) if you want a readable tour first.

## 2. Where things stand

Done (details in the roadmap's Status table):

- **Frontend UI refresh, 2026-11-13:** one lower-left global Settings menu opening a
  modal with a section sidebar and controls on the right, white
  light-mode selector rail, hidden Inspector/Timeline headers by default, and
  a lighter timeline with object bars and property timing lines/key diamonds.
  Settings/navigation and light/dark screenshots pass at DPR 1/2; fast smoke,
  timeline gestures, 15 timeline Rust tests and frontend checking pass. Details:
  `specs/panel-primitives.md` and `specs/timeline.md`, “Frontend refresh”.

- **Shared Model/Lesson chat, 2026-11-03, `agent-runtimes` worktree:**
  [`narrative-panel.md` §9](specs/narrative-panel.md#9-shared-conversation-ui-t3-investigation-2026-11-03)
  records the substantial T3 Code source investigation, adopted boundaries,
  component contracts, tests and deliberate deferrals. One chat UI now serves
  Model and all three Lesson layouts; editor/cursor and per-block review remain.
  Worker/main UI tests and real Codex prose/visual/shape creation pass. Streaming,
  Stop, durable/provider sessions, adjustable Hybrid splits and native packaging
  remain follow-ups, not implied features. Integration validation 2026-11-04
  includes fresh wasm, both browser runtime modes and both smoke gates.

- **Local agent bootstrap, 2026-11-03, isolated worktree:**
  [`specs/agent-runtimes.md`](specs/agent-runtimes.md) owns the plan/bootstrap.
  Codex app-server and Claude CLI use the existing transaction edit pipeline
  through an authenticated loopback bridge. Live Codex shape create/edit/undo
  passes in worker/main browser modes. One-command `bun run dev:agent` starts
  app + bridge with automatic pairing. Fresh wasm, frontend builds and fast/broad
  smoke validation completed 2026-11-04; native packaging and live Claude remain pending. Persistent
  sessions and provider-native tool interoperability are follow-up phases.

- **Frontend agent conventions, 2026-11-03:** `AGENTS.md` now requires Bits UI/Melt
  UI patterns, Iron-styled controls (never browser-default buttons), and Lucide
  icons, with working examples. `CLAUDE.md` imports those shared instructions.
  This records guidance only; it does not restyle the existing Document panel.
- **A** groundwork; **B** values, units, records, definitions as data (schema 3);
- **C1** compositions, entities, figures, linking, cross-probing, one view per
  composition, embedded compositions;
- **C2** solver and constraints, and **D** the IK pendulum;
- **E** the select tool (Figma semantics) and the pen tool with path and point nodes;
- **F** phase 3: ports, connections, one-way signals, across/through pairs solved as
  equations (optics chain and thermal network demos);
- panels and session: dockview workspace, pan and zoom per view, the session tier with
  the selection as relations, a first HTML inspector;
- **H** in part: see [`handoff-render.md`](handoff-render.md).

Not started: ECM phases 4–7, stage G's semantic views and lessons, CS phases 4–7.

## 3. Where the code is

| Area | Files | Notes |
|---|---|---|
| The store | `src/iron_document/src/` | Bevy-free. `lib.rs` is `Store` (apply, undo/redo/replay, gestures, drags, clusters, physics, session); `op.rs` ops and applier; `document.rs` nodes/relations/indexes; `facet.rs` typed facets, called components until 2026-10-18 (`@dynamic` block for `params`); `registry.rs` node types; `expr.rs` expressions and the floor; `graph.rs` the reactive graph; `handle.rs` linear binding inversion; `geom.rs` world affines; `units.rs`/`value.rs` quantities and records; `definition.rs` definitions and instantiation; `composition.rs` compositions and figures; `port.rs` ports, connections, the physics network; `constraint.rs` + `solve.rs` constraints and the solver adapter; `view.rs` the model's views; `serial.rs` the file format (schema 10; only the current schema loads, and a format change bumps it without migrating); `time.rs` clips; `sym.rs` interning |
| The solver | `src/iron_solve/` | Pure. Projected Levenberg–Marquardt with required/strong/weak tiers |
| Spatial | `src/iron_spatial/` | Bounds and `understory_index` per composition; see `handoff-render.md` |
| The bridge | `src/document_bridge/` | `mod.rs` `sync_document` (twice a frame: PreUpdate, and after the tools so their edits land in their frame) and `report_late_work`, `DocumentChanges`, `GeometryRevision`; `materialize.rs` node → entity; `render.rs` the 2D walk per view; `spatial.rs` bounds preparation; `nest.rs` embeds; `panel_views.rs` views per panel; `planes.rs` 2D in 3D; `highlight.rs`; `demo.rs`, `stress.rs` |
| Interaction | `src/bevy_app/` | `select.rs` the select tool, selection cache, navigation; `pen.rs`; `interaction.rs` 3D, plane and slider drags; `picking.rs` |
| Rendering | `src/vector/` | Display lists and the `vello_gpu` (sparse strips) backend; see `rendering/architecture.md` |
| FFI | `src/web_ffi.rs` | Document, session, inspector, stress, timings, spatial toggles |
| Shell | `src-ui/` | Svelte. `views/` the dockview workspace and view registry; `model/` the model surface (manifest, `<edit>` parser, agent); `runtime/document_client.svelte.ts`; `__iron` on `window` for driving |
| Tests | `src/iron_document/tests/*.rs`, `src/iron_spatial`, `src/iron_solve/tests/` | Golden views in `tests/golden/` (pendulum, cartoon, model) |
| Driving | `.claude/skills/run-iron/` | `build.sh`, `serve.sh`, `drive.ts`, `smoke.txt`, and the regression scripts listed in `SKILL.md` |

How to verify anything:

```sh
cargo test -p iron_document -p iron_spatial -p iron_solve -p iron_svg --target aarch64-apple-darwin
.claude/skills/run-iron/build.sh && .claude/skills/run-iron/serve.sh start
cd .claude/skills/run-iron && SIZE=1680x1000@1 bun run ./drive.ts < smoke.txt; cd -   # compare with SKILL.md
.claude/skills/run-iron/serve.sh stop
```

`iron_solve`'s `three_link_chain_reaches_a_target` has failed since 2026-10-11 (a known
regression, CS §14 phase 1 note); every other test passes. The smoke script is the
browser-level regression suite: add each stage's exit checks to it and update the
expected output in `SKILL.md`. The build left served may be `wasm-bench` from render
work; rebuild `dev-opt` (`build.sh`) before the smoke script.

## 4. What to do next

Several independent tasks are open. **Ask the user which to take**; do not pick one
silently. Each line names the spec that owns its detail and exit criteria.

| Task | What | Spec |
|---|---|---|
| **Plot, types and machines (current order, 2026-11-08)** | Revised after the council review of 2026-11-08 (roadmap Status, "Council review"). In order: **3** the typed component interface with its widgets in one delivery (`choice` as a segmented control or select, `auto` with an Auto toggle replacing NaN, ranges whose dimension must match their data, one `easing` type for keys, transitions and tweens, bound inputs checked too), then pins; **4** a minimal Resizable workflow (a toggle on the main, Figma constraints per child; the facet named `constraints`, not `pin`); **5** theme tokens, small first (a token tab in the colour picker, per-series styles; the legend waits for series ownership); **6** machines on the timeline *with authoring*: Add state records a pose (channels made for changed leaves), transitions, tweens as progress fractions (timing values), the easing editor with curve previews and a cubic-bezier editor; timing and poses customisable in four layers (author default, author-exposed inputs, per-instance overrides, per-occurrence retime; machines.md §9 Q12); exit: a person makes a two-state draw-on by hand, scrubs it backwards, retimes one occurrence and undoes; **7** prompt topics. Later, each its own thread: per-view machines, axes + series layers, repeat, variants and imports, full frame constraints, the wire view, exact SVG export of trims, dragging the plot's cursor. | [`types-and-units.md`](specs/types-and-units.md), [`frame-constraints.md`](specs/frame-constraints.md), [`machines.md`](specs/machines.md), [`plot.md`](specs/plot.md) |
| Interaction consolidation | Direction agreed 2026-10-28. When implementing this track, proceed through shared removal planning and Delete/Cut/inspector/model parity first, then typed interaction offers and the common acquisition/update/commit/cancel lifecycle. Preserve existing gesture ownership, context locality and frame barriers. The full cross-context warning/callout system is deferred. No implementation performed in the planning pass. | [`specs/interaction-lifecycle.md`](specs/interaction-lifecycle.md) |
| Authoring workflows investigation | First shared point-control slice built 2026-11-03 in `fiber-authoring` (spec §10): pinned-main task, multi-path attachments, offsets, detach and existing-control port exposure. Next: review the actual workflow, then tangent/bend policies and the broader reusable presenter/source contracts. Original broader brief: requested 2026-10-28 as a separate agent's design task. Begin with turning ordinary paths into an endpoint-driven fiber plus a separate shadow, with shared empty/control attachments to points across both shapes; inventory actual UI/model capabilities, then trace cross-composition representations, 2D↔3D embedding and the gas producer loop. First deliver the fiber decision inventory and annotated proposed UI (§8), with unresolved choices marked for review; do not wait for a complete user-written fiber specification. Include occurrence-aware schematic/3D inspection of one entity and a reusable, discoverable workflow presenter that supports authored variants without a tab per workflow (§8.3–8.4). Then deliver the remaining journeys and a bounded implementation recommendation. This investigation can proceed independently of the interaction implementation; it does not authorize the whole workflow table or external Model integration. | [`specs/authoring-workflows.md`](specs/authoring-workflows.md) |
| Component model | Phases 0–4 done 2026-10-18, with plugging and mates (§4.3) and nested overrides (§5.3). Open: detaching nested components, connecting ports a component does not expose, 3D anchors and mate types, make component from plain shapes, the associativity law test, phase 5 (libraries, after the project container), the inspector listing overrides | [`specs/component-model.md`](specs/component-model.md) §14 |
| ECM phase 5 | Time-domain signals and the modulator: the four-representation demo (cartoon, schematic, 3D, scope trace from one signal) | [`specs/entity-composition-model.md`](specs/entity-composition-model.md) §12 phase 5 |
| ECM phase 4 | Obligations, ghost lines, the tray, `omits`, `Store::encapsulate`, drill-in and breadcrumbs, the law tests | ECM §8–9, §12 phase 4 |
| Phase 3 follow-ups | Pins on solved values (drag a heater's temperature, solve for power), electrical parts, adapters between port kinds | ECM §12 phase 3, "Next for this phase's area" |
| Panels and session | The layers panel ([`specs/layers-panel.md`](specs/layers-panel.md), phase 1 done 2026-11-06, phase 2 edits next; replaces "the outliner"); the workspace root (save each view's pan and zoom); Show in opening the right tab; selection in undo | [`specs/panels-and-session.md`](specs/panels-and-session.md) |
| SVG import and export | Phases 1–2 done 2026-10-15 (export, import by paste, drop, Load, `__iron.importSvg`, `<import-svg>`). Rects and ellipses in foreign SVG are recognised; Export SVG stays in the Document view until that view is remade. Phases 3–4 done too (paths with holes, schema 5; stroke style). Initial appearance pass now supports isolated opacity, two-stop linear/radial fills, and group clip frames (spec §8). Follow-ups: gradient strokes/more stops, arbitrary clip shapes and general foreign gradient/clip import | [`specs/svg-import-export.md`](specs/svg-import-export.md) |
| Select and pen gaps | Group/ungroup, reparent by drag, pen point insertion and conversion (duplicate is done). Snapping: moving, resizing, path points and the pen done 2026-10-20; next [`specs/snapping.md`](specs/snapping.md) the shape tools, then phase 4 (equal spacing, labels), 5 (settings). Port orientation (the port tool facing outward from its edge, a draggable facing arrow, an inspector field) proposed to the user 2026-10-20, not scheduled | [`specs/select-tool.md`](specs/select-tool.md) "Not yet" |
| Scopes (was: project container) | Approved 2026-11-02: scope ids and schema 9, durable OPFS storage (snapshot plus log segments), boot into the last scope, the scope menu, workspace and assets per scope. **Phases 1–2 done 2026-11-02** (scopes.md §10); next is phase 3, the scope menu (it also surfaces the read-only notice and "open here instead"), then 4–5, which unblock assets, drag and drop and component-model phase 5. Background: [`notes/narrative-layer-and-storage-primitives.md`](notes/narrative-layer-and-storage-primitives.md) §2.2 | [`specs/scopes.md`](specs/scopes.md) |
| Gizmo and manipulator follow-ups | Done 2026-10-15: store ownership, one pointer state machine (`manipulate.rs`), the 3D gizmo, Alt-drag. Open: gizmo mode keys, orientation and snapping; nested 3D transforms; a shared 3D overlay mesh pipeline when depth-aware feedback is needed | [`specs/infinite-canvas-architecture-patterns.md`](specs/infinite-canvas-architecture-patterns.md) §4 |
| Typed UI protocol | Done 2026-10-26: shared Rust input/control dispatch; generated named document commands and request/event types; attach/dispose and stale-result protection; scoped reads, resolved revisions and explicit history/acknowledgment state. Both wasm builds, browser contracts/lifecycle, full smoke, text/table/appearance checks, seven JS tests, six shared-engine/mailbox Rust tests and 22 packaged native checks pass. Refinements: finer leaf-level invalidation and per-operation result schemas | same, §5 |
| CS phase 4 | Degrees-of-freedom display, conflict highlighting, constraint glyphs, gesture-created constraints | [`specs/constraint-system.md`](specs/constraint-system.md) §14 phase 4 |
| Stage G | Semantic model-surface views and verbs, then lessons (ECM phase 6) | roadmap stage G, ECM §10–11 |
| Layout and tables | Phases 0–3 done 2026-10-26. Smaller open items: Tab between cells, a designed Table inspector, SVG export of table lines, row heights | [`specs/layout-and-tables.md`](specs/layout-and-tables.md) |
| Contexts (behaviour as data) | Steps 0–6 of [`contexts.md`](specs/contexts.md) §5 built (5 and 6 in part) 2026-10-26/27 (the foundation, selection by rules, document contexts, each view's focus with its palette and keymap, affordances A2, inspector sections ordered by context, and in step 5 ARIA keys, sequence reordering and declared transitions, and affordances C's core: inline facet, definition rules, controls driving bound leaves; checkpoint clean). Affordances B and C are finished (track along a path deferred); the app's Outline, Pitch, Dials and Data tabs show them. Step 7, chrome, done as context fields the overlay reads ([`chrome.md`](specs/chrome.md)'s revision; `chrome.txt`). Step 8, a schematic notation, done ([`schematic.md`](specs/schematic.md): parts as markup, wire tool, live DC values, the model's `<circuit>` and netlist; the Circuit tab). Follow-up direction agreed 2026-10-28: consolidate interaction and command semantics via the interaction plan above, and investigate authoring workflows separately; further schematic features and general lesson state machines remain unscheduled. The architecture guide is [guide 2 Part 14](guide2/14-contexts.html) | [`specs/contexts.md`](specs/contexts.md) |

Open questions to raise rather than decide: ECM §15, CS §18, and the panels plan's open
questions. Notably still undecided: what the model sees and may edit of
solver-maintained values (hide them, make them read-only unless the edit says
`drive="true"`, or both; CS §9.3).

### 4.1 Native-target feasibility (plan revised 2026-10-16)

The user intends a separate agent to test the native direction. The owning plan is
[`vision/08_native-target-via-tauri.md`](vision/08_native-target-via-tauri.md): read
its deviation boundary (§2), ownership/protocol (§3) and gates (§6) first. This is
a bounded macOS experiment, not a full port or a change to rendering-track order;
there is no raster-cache prerequisite. The standalone composition probe has now
passed dev/packaged checks; the packaged real workspace passes 15 checks and the
100,000-runtime-entity fixture passes 17, with measured parallel ECS/render overlap.
Both wasm builds and the complete smoke pass. The title-bar coordinate mismatch
has a content-area fix; AppKit motion now bypasses JS, with HTML retaining control
ownership. Next is human alignment/drag/focus/latency/display testing, then the open
winit comparison, identical command trace and cost/clipboard gates in vision 08.
Human follow-up fixed clear-window title-bar backing and measured drawable acquisition stalls. The next human retest is CADisplayLink + FIFO/2 (new provisional default); Immediate/2 remains diagnostic because callback jitter persists. See the four-run table in vision 08. Human follow-up now reports decent latency. Cursor image CSP/native raster handling is fixed and six packaged cursor checks pass; human cursor appearance is the next check. The full port is not complete.

1. Record a baseline, dependency revisions and a bounded experiment budget before
   implementation. Ask the user whether substantial work should use a worktree;
   small-scale work may use the main checkout without asking (see `AGENTS.md`).
   Preserve unrelated in-progress changes. Begin with the one-window composition
   probe on macOS, including supported event-loop ownership, input and a packaged
   build. Review the Bevy example, Wry example and camera demo listed in the plan.
2. Only after that gate passes, connect the smallest real Iron 2D/3D and document
   slice. Extract shared command/event behavior as needed, keeping platform code
   confined to the plan's adapters. Reuse the typed UI protocol work; do not require
   its entire subscription project first. Do not copy native handlers from FFI.
3. Exercise parity, lifecycle, idle/wake, coordinate and web regression gates.
   Record pass/fail/untested and the platform-code inventory in the owning plan.
   Stop at the recorded timebox or a failed architectural gate and report evidence
   before attempting stacked windows, a custom compositor, engine forks or image
   transfer through JS. A small successful probe does not mark the port complete.

Agent-harness integration, additional OS support and full-port scheduling remain
later work. Update this handoff and the roadmap with actual results as they land.

### 4.2 Computational Model interop (proposal; wait for approval)

The user requested a concrete tier/API plan and explicitly asked to approve it
before implementation. The proposal is
[`specs/model-interop.md`](specs/model-interop.md). This refers to external
scientific/computational Models, not the LLM client in `src-ui/model/`. The tiers
are jobs, live sessions and optional local acceleration. Large outputs enter the
engine directly; they do not traverse Svelte/Tauri IPC or become authored nodes.
**No implementation is authorized by this handoff until that approval arrives.**

Conditional sequence after approval:

1. **Protocol/runtime foundation.** Freeze the smallest versioned control/binary
   schema with cross-language fixtures. Build host-neutral request/session,
   input-revision, immutable buffer and bounded queue/credit logic. Prove stale
   rejection, atomic publication, cancellation and slow-consumer behavior in a
   native headless harness. Do not start with shared memory or a general SDK.
2. **Portable jobs.** One small Python WebSocket producer; a native Rust consumer
   and browser engine-worker adapter use the same fixtures. Connect the smallest
   real Iron invocation/input declaration and derived output port. Match the ECM
   runtime signal types rather than inventing serializable sample arrays. Verify
   that local projection changes reuse results and save/undo contain only intent.
3. **Portable live sessions.** Extend that producer with a synthetic stateful
   simulation, atomic parameter updates, ordered impulses and complete binary
   output frames. Exercise latest-state and lossless delivery, partial transfer,
   controls during bulk load and reconnect behavior. Drive two real compositions
   from one accepted revision. Record throughput, queue memory/copies and causal
   input-to-output/presentation latency against declared fixture budgets.
4. **Native execution evidence.** In coordination with §4.1, enable native Bevy
   `multi_threaded` and preserve its pipelined renderer. Prove a small authored
   declaration can drive a large runtime ECS population, and trace concurrency,
   rendering overlap and independence from a stalled webview. This does not wait
   for all Model transports; portable protocol work does not wait for Tauri.
5. **Choose later optimization from measurements.** Raw local sockets/named pipes,
   shared-memory leases, worker/Wasm providers and WIT/Wasmtime hosting retain the
   same behavior API. Identify the limiting cost and a concrete provider before
   expanding that scope. The initial approval does not claim these are built or
   require them before shipping the portable path.

Keep all gates and evidence in the owning spec; record completion in the roadmap.
The runtime-driver note's general authored-leaf overrides, full recording/scenario
design, collider engine and project container are not adopted by this proposal.

## 5. Decisions already taken (do not reopen)

| Decision | Choice | Where recorded |
|---|---|---|
| Units | SI magnitude plus dimension vector; display unit is presentation; geometry in pixels and radians | ECM §12 phase 1 |
| Model edits under constraints | Adjust and report `unmet`; `exact: true` (or `exact="true"`) rejects instead | CS §9.2 |
| Path handles | Leaves on the point node | roadmap §7 item 4 |
| Naming | `figure` / `figures` (was depiction); the definition's template child is `template` | roadmap §7 item 2 |
| Merge on link | Ask before doing anything; the model surface gets an `<edit-failed>` asking for `keep="#id"` | ECM §15 I5 |
| Template references | A template binds to its own `param_spec.default` leaves; instantiation rewrites them | ECM §12 phase 1 |
| Solved poses | Stored as constants, recorded as `derived_ops`; undo applies the inverse; nothing re-solves | CS §7 |
| Ports | One port interface with one-way and across/through variables | ECM §6.1 |
| Embedded compositions | Embeds draw their source in place, through their transform and clip | ECM §7.4 |
| Selection | Session relations under a `session` root, outside history and the file | panels-and-session |
| Rendering | No Vello fork; Iron owns the render plan; no new transform hierarchy | `rendering/architecture.md` §5 |

## 6. Conventions that are easy to break

- **Every mutation is an op in a transaction.** Tools, drags and the FFI never write
  Bevy state or the `Document` directly. Drags preview through `Store::preview*` /
  `begin_drag`/`drag_to`; release is one `commit_gesture`. Session state goes through
  `Store::apply_session`.
- **Authored versus derived.** The file holds authored intent plus solved poses. Cluster
  membership, resolved bindings, clip samples, previews, physics solutions and
  obligations are derived and never serialised.
- **Ids.** Mint with `doc.next_ids(n)` and create in ascending order within a
  transaction. The demo reserves a block in `demo.rs`: grow it when adding nodes, and
  keep the library block and `instantiate` call last. Ids print in base 62; the smoke's
  expected output names ids, so adding nodes shifts later ids and `SKILL.md` must follow.
- **`TransactionInput` has an `exact` field**; test files have a `tx()` helper.
- **Bindings validate at apply time**: referenced nodes must already be live.
- **Every transaction re-solves every cluster and the physics network.** A `Set` on a
  cluster variable is a driver; solved values are locked against direct edits.
- **Painter order is sibling order**, not creation order.
- **`params` is the one dynamic component**, with interned field names (`sym.rs`).
- **Quantities** are `Value::Quantity { si, dim }`, never dimensionless.
- **Views are what the model sees**; a change to their text is a behaviour change.
  Golden files guard them.
- **Plans are the record.** When something lands, add a dated "Done" note to the spec's
  phase and update the roadmap Status row. Record deviations with the reason. If a
  plan's status changes, update [`README.md`](README.md).
- **Don't push.** Commits end with the `Co-Authored-By` line the session gives you.

Things that have bitten earlier sessions:

- `cargo test` needs `--target aarch64-apple-darwin`; the workspace defaults to wasm.
- `drive.ts` runs as `bun run ./drive.ts` from `.claude/skills/run-iron/` with the Vite
  server up, or every `eval` fails with `__iron is not defined`.
- Don't rebuild the wasm while a driver run is navigating.
- Under SwiftShader a press where two nodes meet can resolve to the wrong one; grab
  off-centre. A second press soon after a first is a double-click; wait it out.
- Rust raw strings: a string containing `id="#…` needs `r##"…"##`.
- In zsh, quote globs such as `--include='*.rs'`.
- `bun run check` already reports about 5,000 errors in five files (`Github.svelte`,
  `utils.ts`, generated wasm glue); compare counts, don't expect zero.

## 7. How to report when you stop

What is done, with the evidence for each exit (test names, smoke lines, screenshots);
what is next; and every place a plan turned out wrong, with what you did instead and why.
Keep the specs' status notes, the roadmap and `README.md` in step with that report.
