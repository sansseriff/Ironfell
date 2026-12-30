# Iron product plan

**17 December 2026 · One product queue for humans and agents.** Extend an
unfamiliar project more easily than rebuilding it, while matching the creative
freedom of the open web. Start here after every handoff. The
[roadmap](../roadmap.md#status) logs shipped changes. Specs describe mechanisms.
This document decides what remains, in what order, and what counts as success.

## Checkpoint and next action

25 December 2026 · **Performance goal: as fast as plain JavaScript and HTML, or faster.** The [tiny engine](../../benchmarks/pair/straight.ts) is the north star: the same programs, on Iron's threads and with overrides, in half a plain page's instructions and a sixth of Iron's. [One graph](../specs/one-graph.md) §6 is approved whole and being built on `t3/one-graph`: a changed value keeps its place from the program to the screen.

22 December 2026 · [Live demo drags](../specs/demo.md#5-live-model-drags) in iron_engine. The doublet now redraws before release. Linked consumers skip the repeated request when the graph publishes the same data. [Binary geometry](../specs/kernel-geometry.md#binary-columns-in-iron_engine) cut iron_engine collection to 2.7 ms and isolated vertex color uploads. The [GPU section](../specs/kernel-geometry.md#sections-in-iron_engine) now keeps the heatsink body. The [shape helpers](../specs/kernel-geometry.md#shape-helpers-in-iron_engine) isolate the coax jacket and heatsink fields. [Fixed plot panels](../specs/plot.md#fixed-panels-and-annotated-plots) now share axes and marks across the seven demos. The [seven-page audit](../specs/demo-library.md) recommends testing a draggable readout on the existing slider. Next check snapping, Escape and undo on Ising and compare cutoff draws with identical pointer samples.

Rendering checkpoint, 21 December 2026. [A–C web evidence](../rendering/implementation/production-roadmap.md).
Use engine/ for web work. The normal editor now sleeps and patches four
objects per warm Coax draw. [Core residency and effective cycle rates](../../benchmarks/render/coax3d/retained-rates.md)
explain why CPU time varied despite lower work. [High-refresh checks](../../benchmarks/render/coax3d/retained-pan.md)
passed on the 144 Hz ARZOPA with iron_engine. [5K canvas measurements](../../benchmarks/render/coax3d/retained-5k.md)
verified ~144 redraws/s with downscaled output. [Pass controls and demo tests](../../benchmarks/render/coax3d/retained-demo.md)
verified the 32 vq-1 reference views, including the original narrow crop.
[Engine maturation](../rendering/implementation/production-roadmap.md#engine-maturation)
added real input checks, bounded mask and filter work, and sparse 3D camera updates.
[Frame inspection](../rendering/implementation/qualification.md#iron_engine-frame-inspector) traced Refraction marker edits through an equal series result and full page projection.
[Retained Fourier](../../benchmarks/render/frame/fourier.md#retained-follow-up-21-december-2026) verified zero requests and full projections for warm cursor movement. [Collection membership](../../benchmarks/render/frame/fourier.md#incremental-collections) now updates without page projection in Fourier. Next measure index scaling and correlate discrete inputs with presentation.
iron_engine restored ruler scrubbing. Nested selection, drawing and JS policy overrides passed at both pixel densities. [View contexts](../rendering/implementation/qualification.md#view-contexts-and-chrome-in-iron_engine) verified nested tool overrides, selected-state policy, hover and move guides. [Independent layers](../rendering/implementation/qualification.md#independent-interaction-layers-in-iron_engine) verified zero document placements on plain hover and selection, retained 3D on 2D edits, radius handles, Alt-drag and clipboard shortcuts. Next measure large-scene picking and verify clipped drawing destinations.
[Image placement and crop](../rendering/implementation/qualification.md#image-placement-and-crop-in-iron_engine) verified iron_engine hash-only snapshots and portable binary reload. [Large SVG import](../rendering/implementation/qualification.md#large-svg-import-in-iron_engine) no longer crashes. [Text editing on the canvas and moving groups](../rendering/implementation/qualification.md#one-answer-per-group) are done; 3D spatial queries are next. Agent pictures, narrative and Layers are back in iron_engine. Large pages now pan, zoom and drag from kept drawings. Follow the [implementation order](../rendering/implementation/qualification.md#frame-delivery-and-implementation-order), now at text editing on the canvas. It includes the remaining [missing operations](../rendering/implementation/test-cleanup.md#operations-iron_engine-does-not-implement), then revisit [SVG residency](../rendering/research/svg-residency.md) and nested asset demand.
[Component drag routing](../specs/component-authoring.md#picking-and-dragging-in-iron_engine) verified matching iron_engine phase portrait pans and single-step undo from four starting points. See [nested selection and drawing tools](../rendering/implementation/qualification.md#picking-and-creation-parity-in-iron_engine). Wheel routing remains open.
[Reactive plots](../specs/plot.md#reactive-plot-components) in iron_engine verified local overlay edits and independent open-layer requests. Next quantify single-curve edits in a many-series batch and correlate harmonics redraw gaps with presentation.
[Slow tick archive](../rendering/implementation/qualification.md#iron_engine-frame-inspector) verified background Refraction capture and persistent export. Next correlate user recordings with presentation.
Next isolate why Pulses still repacks about 601 KB per draw after sparse projection.
Next verify localized fidelity, device loss and clip-heavy scaling. The ordinary whole-CPU goal stays open.

🟢 **Completed** at the stated scope · 🟡 **In progress** or partly verified · 🔴 **Outstanding** (including deferred work)

**Next action · M2.** Trace the exact physics result read by the coax cutaway
before changing scheduling. Verify unchanged named outputs skip their consumers.
AF-48 source editing passed its transaction and retry checks. Investigate
the token preview rejection, then compare authoring effort on matched vq-1
tasks when a paid rerun is approved.

| Work | 🟢 Completed | Next check |
|---|---|---|
| 🟡 M1 · Connected workspaces | Local multiplayer, recovery and server contract review | 🔴 Accounts merge deferred. Resolve migrations and data disposition before deployment, then verify two devices. |
| 🟡 **M2 · Agent authoring** | Trial A edit, presentation checks and independent diagnosis on one fault and one control, AF-48 guarded source workspace and native coax baseline | 🟡 Trace duplicate cutaway work and hidden-view demand. 🔴 Matched AF-48 cost comparison. 🔴 Four more faults, reference PDF and E3 repeat. |
| 🟡 M3 · Assets and scale | Image references, archives and lazy image demand | 🔴 Round-trip a nested component offline and measure partial loading. |
| 🟡 M4 · Creative freedom | Six design fixes, first blind comparison (web won 8/8) and shared 3D placement and rendering | 🟡 TD-6b lights and shadows await review. TD-2 passed with coax timing undecided. 🔴 Change jacket colour without rebuilding the cable in TD-4. In parallel test 900 px reflow. |
| 🟡 M5 · Interaction | Reversible 2D gestures, clocks and code models | 🔴 Drive one assembly three ways and run E. |
| 🟡 M6 · Long-lived projects | Local libraries, history and scripted baseline | 🔴 Real handoffs in C and pinned publishing after M3 and M1. |
| 🟢 Native agents · NA-1–7 | PR 20 merged and packaged workspace verified | 🔴 Real registry installation and live provider reruns on master. |

The M4 responsive experiment can proceed independently. Collect
M6 handoff evidence throughout. Keep account deployment and paid trials
subject to separate approval. Update the row and its evidence together.

### M2 evidence

🟢 **Hidden-view demand · 23 December.** [iron_engine scaling](../../benchmarks/render/hidden-pages.md)
covers the panel audit, CPU guards and memory census. A hidden code model
can sleep before its first request. Scoped SDK reads, SVG and pictures
wait for the requested outputs and leave unrelated pages asleep. Next
separate the cost of occasional full snapshots from steady editing.

🟢 **M2 controls verified 15 December.** Empty paths and empty auto-width
labels no longer expand template bounds to the origin. A fresh schema 27
WebGL2 seed gave L1 bounds [476, 155, 484, 305] centered at x=480 in all nine
controls. All nine matched expectations with the original ledger and real
layout reports. Six smoke assertions, 12 spatial tests and both native
placement tests passed. Local artifacts are in `.agents/bench/a-bounds-verified/`.
Use the seed and ledger together. The scripted run establishes grader behavior
only.

🟢 **Trial A · 15 December · unaided edit passed.**
Fresh Opus 5.5 through Claude Proxy, WebGL2 on `cb2089e1`, original brief and
schema 27 seed. One startup read failed on document replacement before the
participant started. Retrying that read passed the seed equality check.
11 successful calls, three image responses, 102 s from host start to last
response. Cost unavailable. Local evidence under
`.agents/bench/optical-2af89d12-f91b-4abc-9f77-b11998d4a2f1/` includes
calls.jsonl, reply.txt, final.json, report.md, scored images and side.png.

- Call 2 exposed the offset and ray trace before capture 6. The answer relied
  on numerical evidence. Call 7 corrected L2 and added a side view. Call 9
  tested a temporary L1 edit and undo. Call 11 revised the scale label without
  another capture. No isolated preview or pixel-to-hit trace was demonstrated.
- Spot y went from +1200 to 0 µm, detector fixed, 11/11 preserved. Both probes
  changed the generated scene (18/31 and 8/31 items). The blind reviewer
  identified all three states but relied on labels and colour. The diagram
  extends to y=1304 on the 1600×1000 page. The full region shows the correct
  dashed original path and explanation. The standard frame clips both.
  The baffle is in model output but absent from drawn items as intended.

🟢 **M2 presentation check.** The SDK now exposes `iron.verify()` for the standard
1600×1000 2D frame. Reopening the saved trial flagged 20 items, 303.6 px
bottom overflow and model #22 with example keys. A corrected scene passed
at 1× and 2×. Crops, stale reads and empty page lists cannot certify a pass.
This checks the standard frame, independent of live panel zoom.

🟢 **M2 visual diagnosis · 16 December · two trials, both passed.**
`code-bench/bench-visual/` gates a fresh participant to four number-free
pictures (top, side, P1 face, DET face) until it locks a diagnosis with pixel
citations; only then does the SDK open. Five held-out faults and an aligned
control, none of them A's fault. 28 offline tests and 11/11 dry scenarios
matched, including a false alarm, an ungrounded answer and a wrong answer
later corrected (scored as not independent). The pictures show each fault
without readouts.

Trials on `7bfd7a21` (WebGL2), each a fresh Opus 5.5 high through the
`claude` CLI in an empty `/tmp` directory with only Bash (curl) and Read; no
repo context, no SDK before the lock (hash chains intact).

- **`vd-0n`, aligned control (random draw):** locked "aligned" from pixel
  measurements of all four views (7/10 citations grounded), then confirmed
  through the SDK in 5 calls and made no edit. 69 s, $0.34.
  `.agents/bench/visual-trial-b359e437-a904-467a-b785-50648636101f/`.
- **`vd-3q`, L1 y −0.2 mm (fault drawn at random after the control):** locked
  L1 / y / − before any SDK call (6/7 grounded), reasoning from L1's tick 4 px
  low in the side view, the focus below the P1 crosshair with the pinhole
  centred, and the DET spot above centre through the inverting relay. Then set
  L1 `dy_mm` to 0 in one commit: spot (0, 0) µm, 100 % through P1, ledger kept,
  `iron.verify` passed. 7 SDK calls, 65 s, $0.28.
  `.agents/bench/visual-trial-dccce4e5-c071-4d3b-b7ab-026fcb1e09c3/`.
- A blind reviewer who saw only the four pictures and the locked answer reached
  the same diagnosis from the pixels and rated every citation **supported**.

This meets the README's bar for **independent visual diagnosis** on one fault
and one control: M2 exit 2 is met at n = 1. Still open: the other four faults
(three include blocked light), and repeat runs to measure the rate rather than
one success. The participant noted the gate keeps serving the pre-fix
pictures after the lock, which is by design.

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
   **22 December:** merged with the newer sync branch and run against `iron_engine`; not deployed.
2. Give web and native clients an account library. Open the authoritative
   document by persistent ID by default, with local cache, offline outbox and
   explicit local-only documents. Reserve invitations for granting others access.
   **Web done 22 December** ([scopes §10.8](../specs/scopes.md#108-rooms-in-iron_engine-and-accounts-2026-12-22)). Native is open.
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
3. Use the native attachment interface to give an agent a technical PDF
   and ask it to build an editable explanation using a named figure and table.
   Retain page citations and check dimensions against the original. Let agents
   use page images and searchable text as needed. M3 owns references
   that must survive the conversation.

**Pass when** a fresh agent completes A and demonstrates independent visual
diagnosis. Record the separate reference exercise and missing E3 task 5 repeat.

#### M2 · Patchable source and batched edits (AF-48 proposal)

🟡 **Priority.** Run alongside the M4 responsive-page experiment. Keep the two
measurements separate. One targets authoring effort, the other visual quality.
The earlier [virtual file experiment](../../.claude/skills/run-iron/code-bench/vfs/prompts.ts)
tested file tools and editable markup. Keep document structure in Iron and
extend the existing JavaScript authoring environment with access to source.

**Evidence.** In the vq-1 beam and filter builds, Iron ended around 119–120k
context tokens versus 59–62k for web. The beam build took 27 model requests
versus 7. A rejected stack option led to resending about 21,000 characters.
These two traces motivate a trial. Cached reads accumulate across requests
and do not count unique context or establish a compaction frequency.

1. 🟡 **Recover failed builds first.** Retain the submitted source as a draft
   scoped to the agent thread and document, even when parsing or validation
   fails. Return its handle, revision and a small error excerpt with location.
   Allow a small guarded patch and an explicit retry without resending the
   script. Never silently replay a script that may already have committed.
   Keep failed transactions atomic and distinguish earlier successful commits.
2. 🟢 **Expose a small source workspace in one SDK call.** Offer familiar list,
   bounded line reads, search with context, and guarded edits. Let JavaScript
   filter, map, use regular expressions and assemble multiple edits locally.
   Return compact matches, diffs and diagnostics by default. Show one working
   example in discovery. Reuse the native provider's existing file tools for
   real files. Avoid a shell parser or another language runtime in the browser.
3. 🟢 **Keep one owner per edit.** Draft changes affect only the draft. Live
   code-model sources are projections addressed by stable document and node
   identity. Route edits to several models and ordinary property changes through
   one existing transaction, preview it, then commit once. Reject ambiguous or
   stale replacements as a batch. A retained creation script cannot overwrite
   subsequent human edits by regeneration. Keep shared modules and persistent
   project files as separate M3/M6 design decisions.

🟢 **17 December · Native draft repair and SDK batch test.** The native MCP
host keeps failed scripts up to 512 KiB in memory per provider session and
document. `iron_draft` supports numbered reads, guarded edits and explicit
retry. Possible earlier writes require confirmation. Parse failures include
locations. Runtime locations remain open. A first parse failure never reaches
the editor, so it has no version or installation to check against. The benchmark MCP server does not have this tool.

Replaying the vq-1 beam scripts against WebGL2 reproduced the stack error
and a separate token preview rejection. Both kept the document unchanged.
In a controlled replay with the same invalid stack option inserted once into
the successful build, the patch took 173 bytes of JSON arguments vs 20,945
for resending the corrected script. Six models built and one undo removed
them. This measures payload only. Investigate the token preview failure
separately (`token "surface": no node #12`).

[Batch smoke](../../.claude/skills/run-iron/code-bench/batch-edit-smoke.ts)
exercises the native handler in process with the real editor. A rejected
second edit leaves the first model and parameter untouched. After a guarded
repair and isolated preview, both widths change from 5/10 to 21/28. Undo
now waits for affected models and restores sources, parameter and widths
before the next read. A timeout or replacement does not invite another undo.

🟢 **17 December · Source workspace.** `iron.source.list` pages through models
and kernels (50 by default, up to 200). `read` returns up to 200 numbered lines.
`search` accepts text or a regular expression. Use the returned `rev` with
`tx.editModel` or `tx.setCodeModel` for an atomic source check. SDK checks
direct edits of imported kernels and recommends a fork. The Rust revision
guard checks source content only. Use a document version for property edits.

The [workspace smoke](../../.claude/skills/run-iron/code-bench/source-workspace-smoke.ts)
verified stale batch refusal, a fresh two-model edit with a parameter and diffs,
and one undo preserving the peer edit. Native retries after a version change
require a reread and explicit acceptance. Even then a stale source fails, and
a same-version reload requires a fresh run. The Rust suite also covers nested
record overrides after a revision guard.

**Acceptance.** Replay a failed large build with a one-line correction, then
change two models and a property in one call. Verify failure leaves the
document untouched, one undo restores the whole successful edit, and a peer
edit or document switch cannot redirect or overwrite work. Compare with the
existing SDK on matched vq-1 tasks before changing the default. Record repeated
source bytes, output tokens, requests, peak context, actual compactions, time,
cost, correctness and final screenshots. In M6 trial C, replace the agent and
verify the project remains editable without the original draft or chat.

For component sources, expose the owning definition, pinned revision, part
and placement. Distinguish editing a local definition from overriding an
instance. Offer a local fork before editing an imported definition.

#### M2 · See what recomputed during a drag

🟢 **17 December · Native baseline.** The coax benchmark (`benchmarks/coax-drag`, deleted by `OG-5`)
uses the original cable in an unsaved page. Each run crosses cutaway shown
or hidden with clock playing or paused. It measures eight plot kernels,
physics, signal and cutaway, including worker queues, port hashes, payload
estimates, acknowledgements and presentation timing. See the benchmark for
all runs, sample counts and limitations. The cutaway still computes and
sends large answers when the embed is removed. No scheduling change yet.

🟡 **Scheduling before transport.** Physics batches include linked downstream
jobs. Publication requests more cutaway work. The cutaway missed its memo
throughout the baseline. Different key order in worker and Rust records can
change the JSON memo key. Trace both representations of one update through
`chain_code_models` and publication to establish when they are equivalent.
Record the input actually consumed, avoid duplicate requests,
coalesce pending work per model in dependency order and bound in-flight work.
During a continuous drag show progress without allowing old responses to
overwrite newer ones. Check convergence at release, cancellation, document
replacement and explicit errors for oversized results. Test that an unchanged
named output skips its consumer even when another field changes.

🔴 Repeat with native input in a release build. Give agents a compact
per-model cost summary and an example wiring named outputs instead of the
entire physics record.

### M3 — portable components, assets and partial loading

Extend verified image references to geometry and persistent source files (PDFs,
datasets and drawings). Keep transient attachments private unless explicitly
added to a project. Verify reopening and sharing by reference, including
permissions and source provenance. Preserve crop, undo, save, duplicate, export,
offline and sharing. Demand-fetch, deduplicate decoded resources, release GPU
memory. Load requested regions and dependency closure; distinguish absent from
unloaded. Hidden edits invalidate but do not eagerly evaluate. Check cold bytes,
incremental work, eviction/reopen and crossed remote edits against a full-load
oracle; retain both axes of the sleeping scaling test.

#### M2 follow-up · Standard component source before M3

[JavaScript component definitions and reactive rows](../specs/component-authoring.md#javascript-component-definitions-and-reactive-rows)
replaced all 19 standard XML definitions. The SDK and library share intent
constructors. Saved documents matched byte for byte. Keep the editable
Svelte experiment closed. Next compare packaging and startup costs of
bundled source versus separate inspection assets, and measure lookup
maintenance during large keyed edits. General XML edit and view callers
remain separate from the standard component build.

#### M3 · Portable component packages (planned, capability 5.3)

🔴 Start with one local export and import alongside the asset work. Follow
[component-model §10](../specs/component-model.md#10-libraries). A package is a
small Iron document with named exports. Use the canonical document schema and
loader. SDK calls and markup create the same authored data. M2's editable
files expose that source, so deleting a draft cannot break a component.

1. **Define the boundary.** Export the authored definition, templates, nested
   entities and placements, bindings, overrides and optional JS kernel source.
   Typed ports, contexts and slots remain the public interface. Rebuild expanded
   instances and evaluated geometry on demand. Exclude session state, agent
   history and credentials. Imported kernels retain ordinary kernel permissions
   regardless of which agent installed them.
2. **Resolve dependencies.** Walk all authored references, including inactive
   branches, shared children, theme resources and binary assets. Require explicit
   inputs for outside dependencies. Diagnose unresolved references and recursive
   definitions before writing anything. Reuse the ID rewriting in
   [copy.rs](../../src/iron_document/src/copy.rs). Clipboard semantics would
   omit definitions and freeze external values, losing the live links.
3. **Preserve identity.** A manifest records a stable package ID, exports,
   origin, version and exact dependency hashes. Pin immutable revisions by content hash. Map
   stable part IDs within each package to document IDs on import, keeping
   instance identities separate. Share identical dependencies, allow two
   revisions to coexist and preserve override targets across remapping.
4. **Use one representation online and offline.** Fetch verified objects by hash
   or bundle the entire closure for offline use. Extend the verified asset
   transport in [scope_archive.ts](../../src-ui/runtime/scope_archive.ts).
   Keep imported definitions available offline. Loading a project never
   advances a pin.

**First acceptance test.** Export a parent with two nested parts sharing a
child, a kernel, an image and an override. Import into a fresh project with
colliding IDs, place it twice with different inputs, save and reopen offline
from a clean cache. Compare output, live edits, part references, override
isolation and deduplication. Missing or corrupt content must leave the project
unchanged. Import in one `iron_document` transaction and verify one undo
restores the original project.

### M4 — remove the creative ceiling

#### First 3D check · Fine-grained reactivity on the coax cutaway

**Designed 22 December 2026.** [3D components](../specs/component-3d.md)
and the [3D engine roadmap](../rendering/implementation/engine-3d-roadmap.md) (`TD-1`–`TD-12`)
cover this check (`TD-4`) and the rendering work below it. The user dropped
WebGL2 for 3D, chose a simple three.js look and started the native app (`TD-10`). On
23 December the user approved `TD-6a`, `TD-1` and `TD-2`, in that order.
[TD-6a results](../rendering/implementation/engine-3d-roadmap.md#td-6--the-default-look-lights-and-shadows)
on iron_engine WebGPU, Chrome 159 and Apple M5 show sRGB 253 for a lit white
face and exact unlit colour at both densities. [TD-1](../rendering/implementation/engine-3d-roadmap.md#td-1--3d-placement)
adds numeric placement, nested templates, slots, independent overrides and reversible
input drags. On the same iron_engine setup both 3D panels matched a fresh scene at
1× and 2× after each of four edits. The heatsink and beam passed the 5% graph
time limit over 12 clean pairs each. [TD-2](../rendering/implementation/engine-3d-roadmap.md#td-2--a-scene-that-keeps-its-parts)
shares the scene across cameras. On the same iron_engine setup the two panels
matched fresh scenes after each edit at both densities. A rack move went from
2,564 object rows visited to 128 pose rows written. A recolour writes one
48-byte row. The TD-1 coupled drag fix passed review. The reviewer accepted
TD-2 with coax timing undecided by the preset rule. The user then approved
TD-6b. In iron_engine WebGPU on Chrome 159 and Apple M5, two panels shared
one shadow map. Moving a rack drew it once and orbit or recolour drew it
zero times. In iron_engine Metal on Apple M5 a fixed shadow edge stayed at
182 over 60 frames. Next review the dark ground shadow and seek separate
approval for the paid visual comparison. Transformed picking (TD-3) and
the cable check (TD-4) await approval.

🔴 Build on [3D components](../specs/component-3d.md) and the M2 trace.
Use M3's authored definitions and asset references. Local placement can precede
online publishing.

Separate shape, material and motion. Give cable, jacket, shield, dielectric
and core stable identities. Pass immutable geometry through typed ports and
reuse its buffers. Bind jacket colour independently through UVs and a small
kernel-produced texture (try 201 RGBA samples, 804 bytes). Wire arrows,
stages and pulses only to the values they consume. Teach this structure with
one SDK example. Avoid rebuilding entire meshes and diffing attributes
afterward. Confirm an independent author can use the pattern.

**Pass on the same device and workload as the baseline.**

- With the clock paused, frequency changes cause zero cutaway geometry,
  material or transform work. Measure any intended signal change separately.
- Length changes update the jacket texture and about 15 arrow transforms
  with low kilobytes of cutaway traffic and zero geometry rebuilds. Verify
  temperature changes also preserve mesh identity.
- A brass/copper change rebuilds only the affected cable parts. Compare
  pixels, picks and latency before and after. Verify hidden views stay idle.
- In M5/D, repeat under continuous input with pulses and plots running.
  Measure dropped frames and final state after release, cancel and undo.

🔴 **Separate scale experiment for D.** Profile remaining transfers before
adding binary transport. Keep web kernel buffers isolated from the engine
heap. Measure a single copy into WASM and raw native messages. Consider a
separate least-privilege Bun process only after proving sandboxing, resource
limits, restart and signed builds. Keep agent credentials out of kernels.

#### Remaining rendering work

The [retained mesh renderer](../rendering/retained-mesh.md) replaces the
application's Vello path. All 27 composition demos ran in two themes at two
densities on both browser APIs. Both interaction checks and the series edit
and pan checks passed. The [earlier investigation](../rendering/investigation-report.md)
records the baseline. The 50% aggregate Chrome CPU goal remains unmet.
The follow-up retained placement buffers and camera-border geometry.
A warm 60-step pan wrote 7,200 bytes of placement data with zero placement
allocations. Requested 5K multisample storage fell to 225–281.25 MiB.
[Emoji qualification](../rendering/renderer-qualification.md) verified
isolated source-in and soft light on both browser APIs. The previous
renderer failed the new flag check. The [qualification suite](../../benchmarks/render/qualification/README.md)
passed 57 Iron frames and both browser gesture checks at 1× and 2×.
Next isolate CPU time rebuilding 192 paths and submitting 1,536 independent
draws. Bound filter regions, measure memory and preserve SVG gradients.

Nested transforms/groups and reusable 3D components → shared geometry,
instancing and dynamic buffers → UVs and textures → authored materials, lights,
shadows and environments → glTF/GLB import → programmable effects where B/E show
need. Improve typography and combined 2D/3D presentation. Verify rendered
pixels, transformed picking, bounds and resource reuse on WebGPU and
native (the user dropped WebGL2 for 3D on 22 December 2026). Import the same M3 part twice and verify shared geometry and materials
with independent transforms and picks. Run B/D.

#### B · Visual quality and refinement

Start measuring now, alongside M2. The [historical comparison](round-2/2-visual.md)
favoured web in 21 of 22 judgments on 11 pairs. Repeated judgments on a pair
are correlated. Keep those results separate from the new benchmark.

1. Match each Iron task to a specified web stack (plain HTML, React or Three.js).
   Hold the model, brief, references, data, interaction requirements, time and
   tool budgets constant. Use fresh participants. Include a linked 2D/3D view
   and a control-heavy design. Keep the first attempt before giving either
   author a chance to inspect screenshots and refine the same design.
2. Compare the same document in light and dark at wide and narrow sizes.
   Exercise a longer label and a changed draggable value. Preserve functionality
   and data. Catch improvements obtained by hiding controls or dropping content.
3. Blind judges to platform and author. Record ties, concrete visible defects
   and per-axis preferences for hierarchy, spacing, typography, contrast, palette,
   control affordances and visual explanation. Compare final quality and the
   change from first draft separately. Keep correctness, effort and cost visible.
4. Investigate recurring losses with small SDK probes. Check authorable theme
   tokens, draggable accent colours, nested flex sizing and component resizing.
   Score appearance without rewarding any particular implementation technique.
   If a probe works but agents miss it, repeat with a concise worked example.
   If the API is missing or the rendered result breaks, add the smallest general
   capability or regression fix. Recheck on a held-out design before claiming a win.

Record the first failing example and the next experiment here. Synthetic judging
and scripted controls validate the harness only. Ask before paid comparisons.

🟢 **State · 16 December.** The harness is built and checked offline
(`creative/vq*.ts`: four cases, `vq-html-filter`, `vq-react-battery`,
`vq-three-beam`, `vq-three-heatsink`; first draft and one screenshot-guided
revision per arm; light/dark, wide/narrow, long label and dragged value per
capture; `vq-check.ts` 166 assertions on synthetic fixtures). The brief leaves
palette to the designer, so it no longer rewards orange controls. The first paid round followed the fixes below. There is no matched pre-fix baseline.

The design probes (`code-bench/design-probes/`, item 4) ran in Chrome at 1×:
26 ok, 9 gap-api, 7 gap-docs, 8 bug-layout, 7 bug-component, 1 bug-render,
11 unmeasured, 0 probe errors (`.agents/bench/design-probes/2026-12-16T06-52-31-051Z@1/`).
Pre-fix findings (resolved below):

- **Dark mode is unreadable.** Tokens switch (`@surface` #fcfcfb → #1a1a19) but
  the captured page background stays #ffffff, so `@ink` text drops to 1.1–2.4:1.
- **Orange inputs.** `std:slider` defaults to `@slider-accent` (#ae743e / #d5a06a).
  Its `color` input accepts `'@accent'` and works, but no example passes it. Button,
  field and clock have no colour input; track and thumb only via `tx.override`.
- **Tokens.** `'@name'` works in props and place inputs but is undocumented; there is
  no token list or create call, no capture in the other theme, and code-model scenes
  reject `@tokens` (a param bound to a token works, undocumented).
- **Components ignore their boxes.** The slider draws its label 15 px above and its
  readout 78 px right of its box, overlapping the side column at 560 px. A 172 px
  button label in a 120 px button and a 203 px field label in a 90 px slot overflow.
- **Stretch does nothing.** In a stretched column, slider and a `defineComponent`
  kernel with `alignSelf: 'stretch'` keep 200 px at both 900 and 560 px roots
  (expected Δ 340). Code models cannot take `flexGrow` or learn their width.
- **Idioms teach coordinates.** 8 literal x/y, 2 stacks, 0 `flexGrow`, 16 literal
  hex colours (5 orange), 0 tokens.

🟢 **Fixed · 16 December.** All six as general capabilities, the old defaults
deleted (schema 28). The probes read 82 ok, 0 gap, 0 bug, 5 observed,
0 unmeasured at both 1× and 2× and pass `--strict`
(`.agents/bench/design-probes/2026-12-16T08-32-36-317Z@1/`, `…08-32-45-375Z@2/`);
the static survey reads 16/16 ok.

- **Dark mode.** Captures flatten onto the page colour, not white. A capture
  observes its page, so a page no panel shows takes a theme switch that
  happened while it rested. Shared instance drawings key on the token values
  they read, so a light drawing is never reused on a dark page. Uncoloured
  SDK text is `@ink`. Dark contrast measured on every page: title 16.2:1,
  slider label 10.1–10.4:1, readout 16.2:1, legend 14.5–16.2:1.
- **Inputs.** `slider-accent` is deleted. `std:slider` defaults to `@accent`
  and takes `color`, `track` and `thumb`. Button, field and clock take `color`.
- **Tokens.** `iron.tokens()`, `tx.token(name, { light, dark })`, `theme` on
  `iron.capture` and `tx.preview`, `'@name'` in code-model scenes and records,
  and the syntax and built-in names in `iron.d.ts`.
- **Boxes.** A component whose picture is one stack lays out in its parent's
  pass. The slider's label (wrapping) and value sit in its box. The button
  hugs its label and wraps it inside a given width. A component placed
  without a width is CSS `width: auto`, with its template width as minimum.
- **Stretch.** `tx.stack` defaults `alignItems` to `'stretch'`. Placed parts,
  sized kernels and code models (`flexGrow`, `alignSelf`, `ui.size`) take
  the width they are given (Δ 340 between the 900 and 560 roots).
- **Idioms.** IDIOM 1 is a nested flex page with tokens, an accent slider,
  a code model that reads `ui.size`, and a dark capture. The idioms and
  catalogue use 0 literal hex colours and 22 tokens.

🟢 **Round vq-1 · 16 December · web 8/8 with both judges.** Four cases on
`59537be8` (after the design fixes), Opus 5.5 high both arms, two turns each,
$17.63 for agents. Blind judges Opus 5.5 and Sol 6.2 (high) agreed on all 8
pairs, every one for the web arm, margin 2–3. Report:
`.agents/bench/vq-1/vq-report.md`; a first attempt that hit account rate
limits is kept aside in `.agents/bench/vq-1-ratelimited-2026-12-16/`.

- **Narrow windows decide it.** Responsive layout scored 1.0 for Iron and
  4.0 for web with both judges, on every case. All 12 of Iron's blocking
  defects are the 900 px view being a crop of the 1600 px page, and the
  harness's reflow check failed for Iron on every capture. Iron pages have a
  fixed size and nothing lets a layout follow the view's width, so two agents
  built "switch to compact layout" buttons instead. This is a missing
  capability, not unfamiliarity.
- **Elsewhere the gap is small.** Opus judge, post-refinement: design quality
  3.75 vs 4.00, theme 4.00 vs 4.00, colour consistency 4.00 vs 4.00,
  draggable affordance 3.50 vs 4.25. Sol is harsher (layout 2.0 vs 4.0), its
  layout axis also counting the narrow crop. The design fixes closed the
  theme and token gaps the probes found.
- **3D looks plainer.** Three-d 3.0 vs 4.0–4.5: flat lighting, no ground or
  shadow, stepped colour bands, weak colour-map range (M4 materials and lights).
- **Refinement did little for either arm.** Composite gain ±0.03; revision turns
  ran 1–2 min. The revision prompt, not Iron, is the likely limit.
- **Functional:** Iron's heatsink exposed no draggable canvas handle the harness
  could find. Effort: Iron 1.37× the cost and wall clock of web.

🔴 **Next experiment · responsive pages.** Let a page's root size follow the view
showing it (an Iron-owned boundary: views), so flex layout, wrapping and
min/max sizes reflow at 900 px. Let `iron.capture`/`iron.verify` take a width
so an agent can check both, and add a probe like the design probes. Then rerun
vq-1's cases unchanged, comparing against this round.

### M5 — programmable interaction

Ray-based 3D pointer actions, JS constraints, custom handles, tools and
inspectors, shared simulation time and scrubbing. One mechanical assembly must
work from a 3D drag, linked schematic and generated inspector on the same
parameters. Preview live, cancel cleanly on Escape/view closure/replacement,
undo once. Reuse the assembly as an M3 package in another project. Check that
controls and time bind through its declared interface. Run E.

### M6 — prove persistence

Close remaining provenance, reusable libraries, alternatives and long-project
gaps from C. Rerun A–E with independent agents and real workflows. Publish
negative results and costs too. A pass requires comparative evidence, not merely
a harness or a scripted oracle.

#### M6 · Publish, pin and update components (planned)

🔴 Build the online component library on the M3 package and M1 access model.
Publish immutable revisions, discover exports and inspect their interfaces,
origin and dependencies before importing. Verify access to all dependencies
at publication and fetch. Use the same import path as an offline bundle.

**Acceptance.** A fresh agent with no authoring history finds and uses the
component in another project. Publish a revision that renames a port and
removes an overridden part. Existing projects must reopen unchanged. Preview
the affected placements and stale overrides, require explicit resolution,
then update the pin, cached definitions and references in one transaction.
Undo restores the previous revision and overrides offline. Demonstrate both
**make local** (fork the definition and keep its instances linked) and
**detach** (flatten just one placement). Repeat the handoff in C.

### Asked for or found, and not finished

From two days of the user's own requests on the engine, 27 December 2026. Strike a
line when it is done or has a plan.

1. **As fast as a plain page on a wide range of pages** (within 20%, then parity:
   [one-graph.md](../specs/one-graph.md)). The tuned pages are at 1.07×, twelve
   unseen scenes at 1.8×. Being worked on in `t3/light-pages`.
2. **Real groups:** moving a group is one write. Approved 27 December. Overlapping
   see-through shapes then fade as one picture: show the user before keeping it.
3. **What Svelte and Solid found** for lists, maps and sets that react (was
   `OG-14`): wants a plan of its own.
4. **Which CSS-like layout Iron offers,** said clearly
   ([layout-and-tables.md](../specs/layout-and-tables.md)): an investigation.
5. **Feeds from elsewhere:** the native app, wasm, another process
   ([shared-memory.md](../specs/shared-memory.md) §4).
6. **Memory over hours** in the native app, in rooms and with images; undo has no limit.
7. **The 3D engine's own passes,** a quarter of its time on a 3D page.
8. **Tests:** the native drag test was not run since the edge was rewritten; the
   random test runs in the native app and not in Chrome; `retained-images` fails now
   and then; three `code-bench` checks miss their files; `iron_solve`'s
   `three_link_chain_reaches_a_target` has failed since before the Bevy split.
9. **What a commit does not say:** a program whose input reads an HTTP query's answer is not waited for
   when an edit changes that query (as before feeds); `iron.index` has it.
10. **What `iron.get` of a program's shape does not say:** its words and colours. It has its place, kind and key;
    the rest `iron.trial` has.
11. **The end of a drag works everything beneath it out twice:** the preview is taken off, then the same value is written
    (`StoreCore::commit_gesture`, `clear_gesture_preview` before `apply`). Found by the review of the diagram; the narrative "the slider is let go" shows it.
12. **Steps have no time yet** ([steps-and-time.md](../notes/steps-and-time.md)): giving a step time and taking it off, what drives and what rides along, ties between lines, the solver.
13. **"Seven working models" still only turns pages.** Its paragraphs can now change things on their pages, and none do.
14. **A step is made by writing it.** Change something on the page, press a button, and it is the step of the words that are selected.
15. **Quiet while one works:** a button that holds still what goes on by itself.

### Native agents · integrated

🟢 [PR 20](https://github.com/sansseriff/Ironfell/pull/20) merged NA-1–NA-7.
The [native spec](../specs/native-agents.md#5-work-order) records earlier live
Claude, Codex and Antigravity trials. The host, provider setup, chat, Iron MCP
and ACP adapters now share the editor's SDK. Native agents can target hidden
pages in the one open document. A second saved document is browser-only.
[Undo by actor and multi-document research](../notes/agent-concurrency-and-multi-document.md)
remain separate.

🔴 **Next verification.** Test an actual third-party registry installation beyond
the loopback fixture. Explain that supervised Codex honors the user's existing
trust settings for external tools. With approval for live calls, repeat delayed
edit, replacement, stop, capture and undo on the integrated build. Switching
from A to B must leave B untouched. Keep provider login, Iron account, agent
session and document identity independent. Web provider hosting and unattended
job recovery remain open.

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
ports and custom interaction to M5, packaging to M3 and publication and history to M6.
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

## Assigning work to Opus 5.5

Give each Opus agent a complete outcome, including investigation, implementation,
regressions and verification. Start with the active row in the checkpoint. Advance
each column of work as its dependencies clear. Keep a fresh trial participant
separate from anyone who saw the fixture, grader or intended solution.

| Start condition | Opus assignment | Evidence the lead independently checks |
|---|---|---|
| 🔴 M2 · Trials | Run the four remaining held-out faults and measure final verification after fresh edits. | Inspect before/after pixels and the diagnosis trace, rerun preservation and verify undo. Obtain approval for paid trials. |
| 🟡 M2 · AF-48 | Source workspace and concurrent editing verified. Investigate token preview and compare with vq-1. | Replay failed builds, inspect the diff, test stale writes and one undo, compare context and cost. |
| 🔴 M1 · Deferred | Reconcile account and sync changes in the server design, then deliver the signed-in library and reconnect flow once the combined service contract is verified. | Two devices, same persistent ID, offline replay, revoked access and no silent data deletion. |
| 🔴 Native follow-up | Recheck live providers on master, including provider setup, stop, undo and document replacement. Follow with PDF and table authoring on the settled attachment API. | Reproduce a live capture and undo. A native request for an unsupported second document must fail clearly. Check source citations. |
| 🔴 M3 · Packages | Export and import one nested component with its complete dependencies using the document schema. | Reopen offline, verify shared children and independent overrides, then undo. |
| 🔴 M3 after M2 | Deliver portable reference and geometry assets, then demand loading and eviction across save, export and remote edits. | Compare cold bytes, memory, hidden work and reopened content with a full load. |
| 🟢 M2 · Coax baseline | Native dev-opt trace on the original cable, all four conditions. | Repeat in release with native input. |
| 🟡 M2 → M4 · Coax follow-up | Verify scheduler behaviour against the baseline, then build the nested cable with narrow ports. | Confirm unchanged geometry is reused on a temperature change. |
| 🔴 M4 · Responsive pages | Test view-sized root layout and width-aware capture and verification. | Compare 900 and 1600 px without changing authored data. |
| 🔴 M4 after asset contracts | Deliver nested placement and shared geometry first. Then assign materials, lighting and import as a second complete rendering task. | Compare rendered pixels, transformed picks and resource reuse across backends, then B and D. |
| 🔴 M5 after placement | Build the linked assembly with reversible 3D controls, inspector and shared time. Run a separate frozen-engine interaction challenge. | Exercise cancellation, one undo and synchronized state, then E. |
| 🔴 M6 after M3 and M1 | Publish and discover pinned revisions. Preview updates, make local and detach. | Reuse in a second project, resolve broken overrides and undo offline. |
| 🔴 M6 throughout | Maintain handoff fixtures and preservation measurements. Use observed failures to implement reuse, provenance and alternatives. | Replace the agent without history and compare early and late turns in C. |

The lead owns shared contracts, scope decisions, trial independence, integration
and release decisions. Give concurrent writers disjoint files. Serialize changes
to the same protocol, generated files or shared runtime. In a shared checkout,
the lead stages only reviewed files and owns plan updates, commits and pushes.
Each handoff should include changed paths, reproducible commands, actual results,
unverified cases and the next unmet check. Inspect the diff, reproduce the main
user outcome and one failure case, and run the affected integrated checks before
accepting work. Fix small issues directly. Return substantial gaps in a focused
assignment with a failing example.

### Integration dependencies checked 16 December 2026

- [Native PR 20](https://github.com/sansseriff/Ironfell/pull/20) merged at
  `7e2977fa`. Integration checks passed on `f2d9bfbd` with 316 Bun tests,
  84 native Rust tests, six WebGL2 smoke assertions, 1×/2× presentation checks,
  nine optical controls and three consecutive 23/23 packaged workspace runs.
  The harness now waits for document readiness and settled reads. The grader
  keeps raw reads outside agent scripts. The embedded side view still shifted
  three pixels as in the pre-merge run, so it needs visual review. No paid rerun.
- [Accounts PR 2](https://github.com/sansseriff/iron-platform/pull/2) at
  `170ab34` conflicts with `sync-replicas` at `f722732` in API, assets, room
  and sync. Migration 0004 deletes scopes without organizations. Resolve the
  combined branch, confirm data disposition and verify on disposable data
  before any authorized merge that deploys to dev.

**M1 implementation order after source review**

1. Combine the server changes away from master. Both branches use migration
   0004. Check applied versions before numbering the combined migrations.
   Stop before deleting unassigned scopes unless their disposition is approved.
   Verify deployment configuration and bootstrap on disposable data.
2. Preserve schema 27 atomic publication. Authorize staging against the target
   organization before a scope exists. Include organization, user, scope and
   hash in staged identity. Verify membership again at creation. Test incomplete
   publication and isolation across users and across one user's organizations.
3. Coordinate server and editor role delivery before enabling the library.
   Install viewers read-only. Distinguish changed roles, expired sign-in,
   removed access and transport loss even if the socket never opens. Preserve
   pending edits for their original account. Test switching users on one device,
   role downgrade during editing and reconnect with unsent work.
4. Prove automatic discovery and convergence on two devices with disposable
   accounts. Verify native sign-in separately. These checks are pending.


## How to resume and when to stop

1. Read this file, roadmap Status and the relevant implementation spec. Check
   both checkout and upstream state. Use the **next action** at the top unless a
   newer user request takes priority. Read it again after compaction or a handoff.
2. Pick the first unmet acceptance check. Delegate most independent work to
   Opus 5.5 using the assignments above. Keep cross-cutting decisions,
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
not M1–M6 progress. Trial A passed the edit check. Separate gated trials passed on one fault and one control. Each numbered
item is counted once. W = implemented at the stated scope, P = incomplete or
missing evidence, N = absent. Update totals and cite tests when moving an item.
The December 12 [audit](plan-2.md#original-12-audit-2026-12-12) is historical.

| ID | State | Capability and remaining check |
|---|---|---|
| 1.1 | 🟢 W | Keep tx.* authoritative for document mutations. M2 native drafts verified. E3 24.5 vs 30.5 calls; missing repetition makes this provisional. |
| 1.2 | 🟢 W | Bounded declarative view, stable references and overrides. |
| 1.3 | 🟢 W | Guarded source edits, planning and stale-version rejection. |
| 1.4 | 🟢 W | Searchable typed discovery and executable examples. |
| 1.5 | 🟢 W | Actionable intent and layout errors; visual failures tracked under 2.8. |
| 1.6 | 🟡 P | Trial A passed the unaided edit on 15 December. E3 task 5 repetition remains. |
| 2.1 | 🟢 W | Evaluated scene inspection. |
| 2.2 | 🟢 W | Stable generated-object queries and keys. |
| 2.3 | 🟡 P | Pixel ↔ composition, bounds, 3D picks and generated-source trace verified. Raster identity remains. |
| 2.4 | 🟡 P | Authored cameras, look-at, presets and 2D viewport control. Verify animated cameras. |
| 2.5 | 🟡 P | 2D panel and arbitrary region/density captures verified. 3D sizing and time still fixed. |
| 2.6 | 🟢 W | Spatial queries, bounds and rays. |
| 2.7 | 🟢 W | Screen/world and text measurements; strengthen round-trip tests. |
| 2.8 | 🟡 P | Layout checks, near-clipped screen bounds and sampled 3D occluders verified. Blank renders and actual raster coverage remain. |
| 2.9 | 🟢 W | Disposable previews; verify clock advancement and alternative comparisons. |
| 3.1 | 🟢 W | Indexed meshes, normals and vertex colors. |
| 3.2 | 🟡 P | Authored transforms; nested generated scenes and component placement remain. |
| 3.3 | 🔴 N | Shared 3D geometry and instancing. |
| 3.4 | 🟡 P | Basic materials; authored lighting, shadows and environments remain. |
| 3.5 | 🟡 P | Image references, planes and crop verified. Mesh UVs, textures and import remain. |
| 3.6 | 🟡 P | Text measurement, fonts and themes; typography parity unmeasured. |
| 3.7 | 🟡 P | Mixed 2D/3D embeds; judge richer presentation. |
| 3.8 | 🔴 N | Programmable visual effects. |
| 4.1 | 🟡 P | Item actions; arbitrary agent-defined tools remain. |
| 4.2 | 🔴 N | Custom inspectors. |
| 4.3 | 🟢 W | Procedural clock-driven animation. |
| 4.4 | 🟢 W | 2D gestures; extend to direct 3D handling. |
| 4.5 | 🟢 W | Reversible previews, cancellation and single-step undo. |
| 4.6 | 🟡 P | Clocks and timeline; verify shared time across kernels and views. |
| 4.7 | 🟡 P | Simulation and rendering paths; measure sustained high-load interaction. |
| 5.1 | 🟡 P | Twenty-turn editing; scripted baseline only. |
| 5.2 | 🟡 P | Handoff context and human deltas; measure real agent replacement. |
| 5.3 | 🟡 P | Local libraries work. M3 owns portable packages and M6 owns publishing, pinned updates and independent reuse. |
| 5.4 | 🟡 P | History and undo; semantic provenance remains. |
| 5.5 | 🔴 N | Persistent alternatives, takes and comparison. |
| 5.6 | 🟡 P | Hidden-page and 2D scaling checked; large code-model and 3D workloads remain. |
| 5.7 | 🟡 P | Engineering examples exist; observe real workflows. |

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
  [Native renderer control](../../benchmarks/render/README.md) · 17 December.
  Two 120-frame M5 runs and a 100k capacity check cover fixed-topology
  polygons offscreen. Sparse updates match fresh uploads pixel for pixel.
  [Animated coax and plotting controls](../../benchmarks/render/coax.md)
  measured 11.4–17.6% lower WebGPU CPU/update on M5 after retaining the
  camera surround and trimming Bevy. The [direct camera probe](../../benchmarks/render/coax3d/README.md)
  verified frozen replay and saved 11.6–13.7% on live coax versus the trimmed
  baseline. [Chrome CPU controls](../../benchmarks/render/coax3d/cpu.md)
  identified presentation as the largest replay cost. [Matched JS and fused composition](../../benchmarks/render/coax3d/comparison.md)
  reproduced two frames without consistent CPU savings. [Mesh scaling](../../benchmarks/render/coax3d/scale.md)
  found similar total CPU for both Rust paths at 1,024 meshes despite a
  shorter direct loop. [Packed tiles](../../benchmarks/render/coax3d/updates.md)
  cut direct CPU 35% in isolation. [Bevy audit](../../benchmarks/render/coax3d/bevy.md)
  led to a [packed Bevy test and live trace](../../benchmarks/render/coax3d/inside.md).
  One draw increased Chrome CPU in all three full-motion comparisons. Keep the
  ordinary path. Both syncs touch nodes, but 1,084 timeline calls returned unchanged.
  [Follow-up controls](../../benchmarks/render/coax3d/controls.md) found no clear
  total CPU win from a dedicated pass or timeline reuse. At 5K, 4× MSAA restored
  thin trace coverage but cost about 4.4 ms extra GPU time on the solid surface.
  [5K follow-up](../../benchmarks/render/coax3d/post.md) favors Bevy WebGPU.
  [Littlest Tokyo controls](../../benchmarks/render/coax3d/stack.md) found
  similar bare WebGPU submission loops across languages and a large GL
  cost from full-size transfers. The [Bevy cuts](../../benchmarks/render/coax3d/cuts.md)
  reached 0.38–0.42 ms per synchronous loop on a rigid unlit batch with
  MSAA off. Waking the full renderer every eighth tick raised p95 to 4.4 ms.
  [Reactive rendering](../../benchmarks/render/coax3d/delta.md) replayed
  Bevy's prepared opaque phase and verified first-frame wake on a single
  warmed view. [Live coax](../../benchmarks/render/coax3d/validity.md)
  showed stable opaque inputs but changing bindings on every transition.
  [Prepared replay in the editor](../../benchmarks/render/coax3d/retained.md)
  bypassed extraction and preparation on about 72% of frames. Retain the
  production path pending better p95 and total CPU. Next isolate the cost
  of material changes and GPU process submissions.
  [Mixed frame profile](../../benchmarks/render/frame/README.md) measured
  2.77 ms in Iron systems including Vello and 1.43 ms in Bevy systems.
  One moving 2D mark invalidated the vector view during 3D playback.
  [Retained composition](../../benchmarks/render/frame/split.md) saved
  15% Chrome CPU on this mixed case. Keep the vector and raster caches.
  A separate foreground must wake composition even with the camera asleep.
  All measured replay misses coincided with material handle changes.
  [Scientific plot](../../benchmarks/render/plot/README.md) tested
  interleaved traces with a separate editor overlay. Retaining whole-pixel
  translations at 16,384 samples per trace saved 33% Chrome CPU. No
  general win for fractional motion or cursor-only updates.
  [WebGPU traces](../../benchmarks/render/gpu_plot/README.md) inside
  Bevy saved 34% Chrome CPU on dense fractional motion and 33% with
  incremental updates. GPU span grew 0.39 ms and edges differed from
  Vello. [Retained series](../../benchmarks/render/series/README.md)
  read placement directly and kept display-list time near 0.09 ms at
  16,384 and 65,536 samples per trace. At the larger size, total CPU
  fell 68% from Vello and 5% from the previous GPU median, with
  overlapping GPU-mode windows. The small streaming case regressed
  in total CPU. [Resolution-aware drawing](../../benchmarks/render/resolution/README.md)
  cut the 65,536-point GPU span from 7.01 to 1.38 ms with half-pixel
  intervals. No consistent CPU savings. Spikes and picks survived, but
  rapid reversals differed and continuous zoom rebuilt all three levels.
  [Retained levels](../../benchmarks/render/multiscale/README.md)
  removed zoom uploads and kept peak errors within eight RGB levels.
  One fine level matched five on zoom worker time. Five cut the steep
  pulse GPU span by 35%. [Draw fragmentation](../../benchmarks/render/fragmentation/README.md)
  fell from 258 to three plot draws with CPU packing or GPU gathering.
  No consistent CPU or GPU time win on three traces. GPU gathering
  moved 9,096 B of indices and metadata across 128 sequential edits
  versus 632,804 B for CPU packing. [Many series](../../benchmarks/render/many/README.md)
  exposed draw costs at 100 edited traces. Going from 25,600 draws to
  100 cut the plot GPU pass from 8.78 to 4.65–4.98 ms. Keep bounded
  draws. [Coverage controls](../../benchmarks/render/coverage/README.md)
  showed substantial segment cost even when clipped. One changed series
  took 9–12 µs of preparation. No consistent CPU win from dirty gathers.
  [Per-view levels](../../benchmarks/render/view_lod/README.md)
  cut submitted segments by 18% for smooth traces and 70% for pulses at
  1×. All 600 picks passed. Repairing all five levels cost 1.40 ms versus
  0.37 ms for 100 edits. [On-demand levels](../../benchmarks/render/demand/README.md)
  reduced that preparation to 0.56 ms but added 0.82 ms during continuous
  zoom. The [retained series integration](../rendering/retained-series.md)
  now shares one upload across two `std:plot_line` occurrences. Browser
  edit, undo and redo checks passed. Warm mixed pans had no series work
  but no consistent whole-frame gain. Next isolate camera-only composition
  and verify independent panels. Optional zoom refinements remain deferred.
  For M2/M4, projecting five
  fields avoided a 3.6 MB answer for frequency. Test named outputs through
  normal chaining and keep geometry resident for length edits next.
  Preserve Vello analytic AA. Measure
  render-target area and FXAA on 3D embeds. The 50% goal,
  scattered edits, picking and scientific handoff remain open.
- **E · invent an unsupported interaction (exit 4).** Freeze the engine. Build,
  for example, a moving 4D section with linked diagrams or a constrained sculpting
  tool using only the public SDK. Verify it works, diagnose missing primitives,
  then repeat with a new task. No one-off engine feature counts as a pass.
