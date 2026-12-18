# From settled changes to prepared Bevy draws · 18 December 2026

## Decision

Keep Bevy's main and render worlds. Prototype a **retained render phase**
as the unit of reuse, with explicit inputs and a defined lifetime. The
phase already brings together a view, draw order, pipelines, bindings and
geometry. Bevy can encode it again without running the systems that built
it. The experiment uses public Bevy 0.20 APIs and changes no engine source.

A changed slot can still require a complete redraw. For instance, moving
one item behind another affects occlusion. Separate how much data changes
from which draws must execute. This trial always redraws both objects
when present, including the unchanged control.

### Where the abstraction belongs

1. **Iron owns dependency discovery.** Consume the same settled changes
   as [ChangeInbox](../../../src/document_bridge/mod.rs#L220). Bind outputs
   to persistent resource slots and consuming views when the projection
   is created. Keep this index at the boundary. A second reactive graph
   in Bevy would duplicate the dependency information.
2. **Bevy owns validity of prepared work.** An opt-in phase should declare
   which buffer contents may change without affecting its preparation.
   For a fixed grid those are displacement and tint inside declared bounds.
   For arbitrary geometry, bounds can affect visibility, lights, shadows
   and sorting. Reuse requires unchanged draw membership and order, target
   format and samples, pipelines, asset readiness, binding identities and
   allocation generations. Reacquire transient output attachments per frame.
3. **Use one decision per affected view.** No demand means no submission.
   Stable dependencies allow updating contents and replaying prepared work.
   Invalid dependencies require normal preparation before replay becomes
   eligible. Unknown dependencies take the full path. Keep removals until
   all consumers have applied them. External events such as shader reload,
   target resize, texture upload and device loss can invalidate a phase
   without a document edit.
4. **Choose the transfer strategy separately.** The consumer knows the
   record layout. It can select contiguous writes, a full buffer, or a
   densely packed list of scattered edits. Selection must include call
   count as well as bytes. Measure thresholds for each backend.

This is a proposed contract. [The prototype](delta.rs#L38) implements
only a fixed set of output bindings, one active driver, precomputed view
membership and disjoint slot runs. It routes through the changed output
leaf, checks the resolved value at GPU precision, and classifies structural
or multiple matching outputs as requiring rebuild. The setup tests the
structural classification. The timed workloads have fixed topology.
The harness selects the schedule explicitly. It does not infer that
arbitrary Bevy systems, materials or views are safe to skip.

## What was measured

[Browser harness](../../../.claude/skills/run-iron/delta.mjs) on M5,
Chrome 158, 1280 × 720, 1× WebGPU. Each size starts a new headed browser.
Each nonzero update is an Iron transaction changing one input. A bound
formula doubles it. The resulting leaf in [Changes](../../../src/iron_document/src/changes.rs#L40)
selects one slot, 1% scattered, every slot or 1% contiguous. At 100 slots
both 1% cases are one slot. This measures fan-out from a single changed
output. It excludes the cost of resolving N independent formulas.

**A and B** use a separate Bevy world containing N entities with Iron's
actual DisplayList, a global transform and membership in one of 16 layers.
A compares scanning Bevy change ticks and copying changed recorded-list
handles with looking up only selected entities. B compares the current
[per-camera membership search](../../../src/bevy_app/scene3d.rs#L632) with
a precomputed mask of affected views. The former counts visits and stops
at the first changed match per camera. The mask depends on stable routing.
These isolate discovery and extraction. They exclude Vello rasterization,
Bevy frustum culling and downstream rendering. They are not changes to the
editor's extraction systems.

After two warmups, 16 alternating changes per cell compare every mirrored
list identity and view mask against the scan. Small queries repeat to
reduce clock quantization. Results below timer resolution are treated as
such. Graph and ECS application time are separate from discovery. Projection
construction, including computing masks, is outside the windows.

**C and D** use N quads in a single packed mesh, plus a separate lit
StandardMaterial cube. One 16-byte record drives displacement and RGB in
[a Bevy Material](delta.wesl). The packed mesh is always visible. Both
draws run through Bevy's own prepared Opaque3d phase. The reference starts
from [direct opaque output](cuts.md), including CPU mesh preprocessing,
single light cluster and no intermediate fullscreen pass. All paths share
the same camera, geometry, shader, device and canvas.

| Path | Work per tick |
|---|---|
| full | Apply graph change, upload ranges, run full configured App update |
| extract | Same but omit main schedules, run extraction and render update |
| render | Also omit extraction, run the render sub-app update |
| ranges | Upload affected runs, acquire window, encode the prepared Bevy phase and present |
| whole | Same replay but upload the entire table on change |

The two partial schedule controls are diagnostics. They can lose events
and removals in an editor. Replay uses one view, one SDR color attachment
and retained depth. It still runs Bevy draw functions. No cached GPU
command buffer, replacement PBR shader or general renderer was built.

Three 600 ms windows per path, 180 ms path warmup. Path order reverses on
odd modes. Report median window means. Synchronous elapsed time surrounds
the Wasm call, including transaction, upload and drawing. Total CPU sums
Chrome process CPU deltas per animation tick including GPU-process CPU.
Metrics overlap. One launch per size, successive windows, no vsync or
physical display claim. API wrappers and pinned captures run after timing.
Byte counts refer to the labeled table only. Each path also receives a
repeat of an equal value. The request must produce no table upload.

## A and B · discovery in microseconds

| Slots | Change | Scan lists | Select lists | Search views | Entities visited across views | Apply ECS changes |
|---:|---|---:|---:|---:|---:|---:|
| 100 | One | 0.100 | 0.007 | 2.720 | 1,501 | 0.00 |
| 1,000 | One | 0.650 | 0.007 | 25.400 | 15,001 | 0.00 |
| 10,000 | One | 9.000 | 0.007 | 250.250 | 150,001 | 0.00 |
| 100,000 | None | 130.000 | 0.002 | 4060.000 | 1,600,000 | 0.00 |
| 100,000 | One | 55.000 | 0.007 | 3425.000 | 1,500,001 | 0.00 |
| 100,000 | Scattered 1% | 100.000 | 13.000 | 45.000 | 12,136 | 45.00 |
| 100,000 | All | 115.000 | 512.500 | 0.000 | 136 | 1985.00 |
| 100,000 | Contiguous 1% | 65.000 | 6.000 | 0.000 | 136 | 20.00 |

## C and D · synchronous loop / Chrome CPU in ms per frame

| Slots | Change | Full | Extract + render | Render | Replay whole | Replay ranges |
|---:|---|---:|---:|---:|---:|---:|
| 100 | One | 1.99 / 5.88 | 2.38 / 6.70 | 1.96 / 6.77 | 0.52 / 4.15 | 0.62 / 4.70 |
| 1,000 | One | 2.76 / 7.46 | 2.44 / 6.82 | 1.62 / 4.68 | 0.69 / 4.53 | 0.63 / 5.25 |
| 10,000 | One | 1.70 / 5.74 | 1.61 / 5.31 | 1.63 / 5.76 | 0.65 / 4.75 | 0.57 / 4.92 |
| 100,000 | None | 2.03 / 5.65 | 2.06 / 6.49 | 1.48 / 5.82 | 0.39 / 3.36 | 0.36 / 3.33 |
| 100,000 | One | 2.75 / 7.47 | 2.05 / 6.26 | 1.79 / 6.65 | 1.34 / 5.12 | 0.58 / 5.31 |
| 100,000 | Scattered 1% | 2.57 / 7.50 | 1.83 / 6.38 | 2.48 / 8.22 | 2.04 / 5.54 | 1.15 / 6.45 |
| 100,000 | All | 4.15 / 7.83 | 3.33 / 6.61 | 3.29 / 6.71 | 1.50 / 4.12 | 2.14 / 5.54 |
| 100,000 | Contiguous 1% | 2.96 / 6.96 | 2.55 / 6.41 | 2.12 / 5.94 | 2.21 / 5.61 | 0.64 / 4.28 |

Across the 20 cells, median synchronous time was 2.458 ms for full,
2.200 with main skipped, 1.860 for render update alone and 0.566 for
range replay. Median Chrome CPU was 6.649, 6.260, 5.791 and 4.180 ms
respectively. This is a descriptive median across different workloads.
The live coax 50% goal and the 0.5 ms synchronous target remain open.

* A single edit at 100k required one list lookup. With all lists changed
  the scan was about 4.5× faster than individual entity lookups.
* The 16-view test is deliberately adverse to repeated discovery when
  few objects change. The precomputed mask read was below 0.01 µs in
  these cells, excluding construction. The scan stops after 136 visits
  when the first 16 slots all change. A zero means below clock resolution.
* A single edit wrote 16 bytes instead of 1.6 MB at 100k. Both 1% cases
  wrote 16 KB, in one call for adjacent records and 1,000 for scattered
  records. Scattered replay used more total CPU than a whole upload here.
  Avoid hardcoding a crossover. The all-changed paths both do one identical
  1.6 MB write yet differ by 0.64 ms in loop time, a useful noise warning.
  Repeat with interleaved launches before choosing a transfer policy.
* Reusing a prepared phase avoids more work than skipping only extraction.
  The remaining two indexed draws still require GPU execution. A static
  editor would normally skip the frame altogether.

## Correctness and next check

The checker verified 300 CPU windows, 320 discovery samples and 208
captures. Pinned changed images matched pixel for pixel across all five
paths. All four sizes passed a cube motion check and six further wake
events each. After replaying the grid, change the stock PBR material,
directional light, camera, visibility (hide then show) or remove the
cube. Each event runs one full update. Both the first frame and the
immediate replay matched the later settled full frame. The settled image
had to differ from the previous state and the draw count had to follow
visibility. These checks use warmed pipelines, a single view and explicit
wake signals. Shader compilation, shadows, reallocation, resize and
multi-view compositing remain unverified. The separate WebGPU editor
smoke passed. No production path changed.

**Next check.** Instrument one live coax embed before enabling replay.
Record the reason its prepared phase would expire on every tick, including
Bevy-side changes. Compare the proposed decisions with actual render
dependencies. If enough frames qualify, use the existing texture target,
check first-frame parity during simultaneous edits and compare total
Chrome CPU against the same playback. If most frames require preparation,
identify the changing inputs before investing in a Bevy fork.

## Reproduction

Run in the checkout on macOS with Bun, Chrome, wasm-bindgen and Pillow.
The optional wake pass writes separate captures into the same directory.

```sh
export DELTA_DIR="$(mktemp -d)"
RUSTFLAGS=' -Ctarget-feature=+simd128' cargo build --profile wasm-bench \
  --features webgpu,mesh-aa --example mesh_scale --target wasm32-unknown-unknown
wasm-bindgen --web --out-dir "$DELTA_DIR" \
  target/wasm32-unknown-unknown/wasm-bench/examples/mesh_scale.wasm
MS=600 RUNS=3 bun .claude/skills/run-iron/delta.mjs > "$DELTA_DIR/delta.jsonl"
WAKE=1 bun .claude/skills/run-iron/delta.mjs > "$DELTA_DIR/wake.jsonl"
python3 benchmarks/render/coax3d/check_delta.py "$DELTA_DIR" \
  "$DELTA_DIR/delta.jsonl" "$DELTA_DIR/wake.jsonl"
```

[Raw matrix](../results/delta.jsonl) · [Wake audits](../results/wake.jsonl)
· [Validation](check_delta.py). Modes 0–4 are unchanged, one, scattered
1%, all and contiguous 1%. The discovery array records microseconds in
the order list scan, list selection, per-view search and mask read.
