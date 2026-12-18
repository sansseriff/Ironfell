# Live prepared rendering in Bevy

**Keep the normal renderer.** Replaying Bevy's own prepared work while the
editor runs is feasible. Neither sweep approached the goal of halving Chrome
CPU per render. Replay reduced typical worker time. The slowest 5% of
frames still matter for interaction.

## Results

All values are milliseconds per render, sweep A / sweep B. Compare Replay
with Full to isolate skipping preparation, and with Stock for the cost of
adopting the entire change. GPU timestamps and worker elapsed time overlap
process activity and must not be added to Chrome CPU.

| Scene | Path | Chrome CPU | Worker mean | Worker p50 | Worker p95 | GPU passes | Extract + update |
|---|---|---:|---:|---:|---:|---:|---:|
| Coax | Stock | 7.65 / 7.51 | 3.15 / 3.26 | 3.12 / 3.21 | 3.95 / 4.11 | 2.29 / 2.36 | 1.48 / 1.57 |
| Coax | Full | 7.41 / 6.73 | 3.16 / 2.92 | 3.00 / 2.88 | 4.29 / 3.72 | 2.36 / 2.33 | 1.37 / 1.25 |
| Coax | Replay | 6.91 / 6.28 | 2.78 / 2.44 | 2.74 / 2.33 | 4.58 / 3.68 | 2.36 / 2.29 | 0.87 / 0.76 |
| Static grid | Stock | 7.20 / 7.67 | 3.25 / 3.52 | 3.25 / 3.52 | 3.87 / 4.38 | 2.82 / 2.75 | 1.45 / 1.62 |
| Static grid | Full | 7.41 / 7.42 | 3.59 / 3.62 | 3.59 / 3.49 | 4.30 / 4.56 | 2.62 / 2.82 | 1.82 / 1.85 |
| Static grid | Replay | 7.31 / 7.05 | 3.02 / 2.88 | 2.62 / 2.54 | 5.28 / 5.05 | 2.62 / 2.82 | 1.02 / 1.01 |
| Moving grid | Stock | 7.26 / 7.77 | 3.40 / 3.71 | 3.37 / 3.54 | 4.10 / 4.70 | 2.49 / 2.49 | 1.65 / 1.89 |
| Moving grid | Full | 7.48 / 7.59 | 3.78 / 3.87 | 3.76 / 3.70 | 4.56 / 4.74 | 2.42 / 2.42 | 2.05 / 2.10 |
| Moving grid | Replay | 7.05 / 6.83 | 2.90 / 2.92 | 2.53 / 2.58 | 4.91 / 5.12 | 2.36 / 2.49 | 1.10 / 1.11 |

Across 72 timing windows, replay handled 2,391 of 3,335 observed decisions
in replay windows (71.7%). Sorting changed order on 32 hits. All 36 live
image pairs were pixel identical. The two fixed poses below also matched.

* Coax saved 6.8% / 6.7% total CPU against Full and 9.7% / 16.4% against
  Stock. The within-browser comparison is more informative. One of the
  four adjacent Full/Replay pairs regressed in each sweep.
* Static grid CPU rose 1.4% against Stock in A and fell 8.2% in B.
  Moving grid CPU fell 2.9% / 12.1%. These are noisy launch comparisons.
* On the moving grid, Replay cut mean worker time by 23–24% versus Full.
  Worker p95 increased on both grids in both sweeps. The mixed path can
  improve the common case while making slow frames costlier. These
  measurements do not identify the cause of the tail.

### Where the savings went

In the first moving-grid sweep, median CPU in Chrome's renderer process
went from 5.67 ms with Full to 4.72 ms with Replay. CPU in Chrome's GPU
process increased from 1.80 to 2.20 ms. The second sweep gave 5.77 to
4.64 ms and 1.74 to 2.10 ms respectively. GPU timestamp medians moved
by less than 0.07 ms in both directions. The CPU increase is in the
process that serves GPU commands. These counters cannot attribute it to
a particular call. Independent medians need not sum to the total.

The [earlier trace](validity.md) saw material handles change on 51 of
179 transitions. This is consistent with the fallback rate, but these
timings do not isolate each invalidation reason. The next useful control
would hold pulse material identity stable while animating opacity through a
persistent parameter. Check the effect on fallback frequency and p95.
Separately, compare identical frozen draw lists with zero, separate and
coalesced buffer writes to isolate GPU process CPU. Require image parity
and repeatable end-to-end savings before expanding the renderer interface.

## What runs

The real document, signal worker, Iron graph, main schedules, Bevy PBR,
render graph, Vello surround conversion and window compositor keep running.
This test never turns off the embed camera. Unlike the [standalone
experiment](delta.md), it includes normal editor work, transparent objects,
fallback frames and presentation. The probe uses public Bevy 0.20 APIs.

* **Stock** uses Iron's usual GPU preprocessing and full preparation.
* **Full** disables GPU preprocessing at plugin initialization and render
  startup. Bevy builds the mesh instance buffer on the CPU. All schedules run.
* **Replay** uses the same CPU builder as Full. The probe checks the embed
  identity, viewport, target, camera and light poses, intensity, visible coax
  entities, mesh and material handles, opaque transforms and asset events.
  Changes or an incompatible phase take the full path. On a hit it skips
  extraction and normal render preparation, writes the transform and normal
  fields of existing Bevy mesh uniforms, recalculates transparent depth and
  sorts the phase. It reacquires window, colour and depth attachments and
  calls Bevy's render system. Opaque draws still execute.

The grid adds 2,048 separate Bevy entities sharing one cube and one unlit
material, with different poses. The static grid uses the opaque phase.
The moving grid uses the blend phase so each sorted item exposes its
instance index. Its centres stay fixed. A rotating set of 32 entities
changes scale per frame, cycling through the grid every 64 frames.
A hit writes 528 bytes for four pulses plus 4,224 bytes on the moving
grid. These are direct mesh writes, excluding compositor traffic.
The grid driver runs after the main schedule on every path. It models
sparse updates and does not measure 2,048 authored formulas. The two grids
also use different phase types, so compare paths within each scene.

## Measurement and checks

Headless Chrome 158 on M5, WebGPU, 1600 × 1000 CSS, 1×, single sample.
One fresh browser per scene and builder in each sweep. After warmup,
four 2.3 s stock windows in one browser and full, replay, replay, full
twice in the CPU browser. Sweep A ran stock first and coax first. Sweep B
reversed builder and scene order after adding the paused camera guard.
Active timing never forces the camera on. The separate pinned comparison
was run once on the final probe. Both captures reference that check and
give its Wasm hash separately.
Each change settles for 400 ms. Total CPU sums CDP process CPU deltas across
Chrome and divides by renders. Worker time is elapsed time inside Iron's
frame call. Report the median of the four window means and separately the
median of their p50s and p95s. Extract + update uses the same window
aggregation, weighting extraction by how often it ran. On a hit the update
timer includes patching, sorting and rendering. The validity scan and
synthetic scale updates are included only in the worker and CPU totals. Control RPCs and timing resets can straddle a frame.
These runs sample a roughly 60 Hz browser. They cannot establish M2 120 Hz
throughput. Run order, thermal state and other machine activity can affect
small differences, especially across separate browser launches.

GPU samples come from separate 1.5 s intervals after CPU collection.
WebGPU timestamps sum pass durations per measured submission, excluding
presentation, copies outside passes and queue waits. The collector skips
samples while readback is pending. Stock recorded nine passes on coax and ten with a grid, including seven
render passes. The CPU builder recorded seven render passes.

For each scene, freeze immediately after a replay hit. Capture the viewer,
then force a full extraction and render on that same main world without
advancing the clock. Compare all RGB pixels. Repeat at a second moving
frame, after a probe camera rotation and restoration, then after real
document transactions changing length and cable. Check both full and
replayed frames occurred after each edit. This checks settled output,
not every transient frame of a drag. The camera perturbation occurs at
extraction, so it does not exercise the editor's camera controller.

The separate cross-builder test pauses the clock and fixes the signal
query time at 0.15 and 0.73. Three forced ticks with the camera asleep
must skip replay. The first probe assumed that an extracted view always
existed and panicked on this control. The final probe declines replay
when inactive or missing a prepared view. For the image comparison only,
wake the embed before Bevy computes visibility. Waking during extraction
was too late to prepare the phase. Both fixed poses matched across stock,
full and replay. The two poses differed at 24,644 luminance pixels.

## Scope

This single-view benchmark knows which objects can move. Its change
checks cover this fixture only. It assumes fixed visibility of the
moving objects, stable grid batch membership and no unrelated UI changes.
It depends on Bevy 0.20's MeshUniform prefix and CPU batch indexing.
Previous transforms equal current ones because the fixture has no
velocity pass. It does not handle general material mutations, changing
shadows, negative scale transitions, streaming, device loss or multiple
views. Do not turn it into a production renderer by extending the scan.

## Reproduce

Use the private schema 28 fixture from [the original run](../coax.md).
Keep all documents and screenshots local. All edits use Iron transactions on disposable copies. Build the probe and serve it.

```sh
PROFILE=wasm-bench BACKENDS=webgpu EXTRA_FEATURES=coax-probe .claude/skills/run-iron/build.sh
bun run dev --port 5379 --strictPort --force
```

In another shell with COAX_FIXTURE set, run the following from the root.

```sh
export BASE=http://localhost:5379/Ironfell/ PROBE3D=1 GRAPH_TRACE=1 MS=2300
out=$(mktemp -d)
driver=.claude/skills/run-iron/coax-cpu.mjs
for scene in coax static dynamic; do
  export GRID=$scene
  if [ "$scene" = coax ]; then unset GRID; fi
  RUNS=4 RETAINED=stock bun "$driver" > "$out/$scene-stock.json"
  RUNS=8 RETAINED=cpu bun "$driver" > "$out/$scene-cpu.json"
  RUNS=0 RETAINED=cpu CHECK="$out/$scene-check-" bun "$driver" > "$out/$scene-check.json"
done
unset GRID
for mode in stock cpu; do
  RUNS=0 RETAINED=$mode PIN_SIGNAL=1 CHECK="$out/pin-$mode-" bun "$driver" > "$out/pin-$mode.json"
done
python3 benchmarks/render/coax3d/check_retained.py "$out" > "$out/retained.json"
PROFILE=wasm-bench BACKENDS=webgpu .claude/skills/run-iron/build.sh
```

[Probe](retained.rs) · [GPU timestamps](retained.js) ·
[Harness](../../../.claude/skills/run-iron/coax-cpu.mjs) ·
[Checks](check_retained.py) · [Sweep A](../results/retained-first.json) · [Sweep B](../results/retained.json).
To reverse launch order, run the scenes in reverse and the CPU launch before
stock in each scene. Pass the saved JSON to the checker to recheck aggregates without screenshots.
