# Coax 3D renderer probe

**Historical probe.** TD-10.3 retired the Bevy adapter and scale matrix.
The raw results remain here. Use `d100ad80` for the removed source or
`b79ae720` for the earlier runners. The maintained controls are the
[standalone viewer](standalone/viewer.rs), [Metal forward test](metal_test.rs),
[shared workloads](workloads.rs) and [retained editor runs](retained-pan.md).

This opt-in experiment uses the browser's WebGPU device and the app's existing
sRGB camera texture. The [forward pass](forward.rs) depends only on wgpu,
bytemuck and std. The [adapter](probe.rs) gets resolved geometry, camera,
two lights, object transforms and materials from Iron's Bevy world, before
extraction. It disables the embed camera for direct draws. There is no second
document, animation model or production backend switch.

## Five measurements in one worker

| Mode | Input | Camera | Window |
|---|---|---|---|
| bevy | Live graph and main schedules | Bevy PBR | Bevy |
| live | Live graph and main schedules | Direct | Bevy |
| hosted | Loop 60 captured frames | Direct | Bevy extract and render |
| bare | Same 60 frames | Direct | Direct |
| direct | Live graph and main schedules | Direct | Direct |

Compare **bevy → live** for replacing the camera pass, **hosted → bare**
for bypassing extraction, render schedules and final window rendering with
identical inputs, and **bevy → direct** for the tested live path. Both replay
modes skip model evaluation and the main schedules. Bare runs no Bevy schedule.
It retains the device, textures and worker initialized by Iron. It measures
steady-state drawing only. No separate download, startup or memory estimate
follows from this. The standalone Metal test below runs without Bevy.

Both direct window modes use the existing retained 2D surround, Iron's
conversion shader and the actual view texture. A simple scissored pass
presents the viewer to the worker canvas. It omits unrelated panels and
editor overlays and assumes stable size and position. It cannot replace the
editor compositor. The window switches ownership once per launch. Results
therefore have fixed-order and thermal bias. The live model advances in real
time, while the frozen replay repeats an identical input sequence.

## Reproduction

Use the private fixture and server setup from [coax](../coax.md). From the
checkout root, build before starting Vite on port 5379.

```sh
PROFILE=wasm-bench BACKENDS=webgpu EXTRA_FEATURES=coax-probe .claude/skills/run-iron/build.sh
bun run dev --port 5379 --strictPort --force
# In another shell with COAX_FIXTURE set
for d in 1 2; do
  BASE=http://localhost:5379/Ironfell/ PROBE3D=1 DPR=$d SHOTS=/tmp/coax3-$d- \
    bun .claude/skills/run-iron/coax-cpu.mjs > /tmp/coax3-$d.json
  python3 benchmarks/render/coax3d/check.py /tmp/coax3-$d-
done
# Standalone GPU test
cargo test -p iron-render-bench --release --target aarch64-apple-darwin forward_reuses -- --ignored
```

The checker uses Pillow. It checks motion, compares the Bevy and direct
camera on a held scene, then checks exact viewer pixels at replay index zero.
Keep screenshots local. Single-sample matches the original camera. Optional
`MSAA=1` selects 4× in the prototype and skips the frozen reference check.
The Metal test verifies reverse depth, 1× and 4×, zero uploads for unchanged
inputs and isolated camera, transform and colour changes.

## Reactive pass experiment

[Plan and interpretation](../../../plans/rendering/reactive-rendering.md) ·
[Five independent launches](../results/reactive.jsonl)

Use the same probe build and server above. Run on an otherwise idle machine.
The output file contains timers and hashes. Keep the source fixture private.

```sh
out=$(mktemp)
for i in 1 2 3 4 5; do
  BASE=http://localhost:5379/Ironfell/ PROBE3D=1 REACTIVE=1 MS=1100 RUNS=1 REVERSE=$((i%2)) \
    bun .claude/skills/run-iron/coax-cpu.mjs >> "$out" || exit 1
done
python3 benchmarks/render/coax3d/check_reactive.py "$out"
cargo test -p iron-render-bench --release --target aarch64-apple-darwin forward_ -- --ignored
```

Each launch reverses the order of controls inside a host relative to the
previous launch. Host order stays fixed for canvas ownership. The checker
prints host, workload, cache, cut, windows, median/min/max aggregate CPU
and median worker p95 in ms per tick. Replay worker timing encloses the
probe callback. Live timings use the frame phase. For direct and hosted
replay the driver compares PNG bytes at indices 0 and 17 for each scene
with restoration both on and off. It rejects identical poses across the
six reference images. Only the coax live modes run the document graph.
The assembly and field are synthetic resolved frames of 768 shared boxes.
The assembly folds parent translation into the camera and moves eight
parts independently. The field changes one continuous scalar per cell.
On these two workloads cache-on deliberately measures a forced miss.

## Scope

The shader supports indexed positions, normals and linear vertex colours,
opaque and blended materials, unlit meshes, roughness and metalness. It uses
a GGX approximation and a simple exposure curve tuned against this scene.
It does not implement Blender Filmic, shadows, textures, generic transparency
sorting or lighting parity. The fixture uses 11 triangle draws, including four
translucent draws and one unlit mesh, 66,504 indices, no line draws. Assets
are immutable by handle here. Geometry buffers persist per draw slot and
are updated on mesh replacement. A production implementation would need
asset revisions for in-place edits. The fixed replay stores CPU inputs and
does the same GPU updates on every loop. The capture runs only in memory.

## Results · M5, Chrome 158, WebGPU, 17 December 2026

**Keep Bevy in production for now.** With the graph running, replacing
the camera alone saved 12.7% at 1× and 4.6% at 2×. Bypassing Bevy rendering
entirely saved 13.7% and 11.6% including the camera change. These are paired
with the trimmed build in this experiment. Do not add them to the earlier
vector gains. The original 50% total browser CPU goal remains open.

[1× samples](../results/m5-coax3-1.json) · [2× samples](../results/m5-coax3-2.json)
· [1× pixels](../results/m5-coax3-1-check.json) · [2× pixels](../results/m5-coax3-2-check.json)

Medians of three successive 5 s windows per mode, ms per update. Same
[process CPU accounting](../coax.md) and viewer. All 30 windows recorded
300–301 submissions. Worker times are wall time, not process CPU.
The two process columns are independent medians. Neither measures GPU time.

| DPR | Mode | CPU/update | Renderer process | GPU process CPU | Worker p50 / p95 |
|---|---|---:|---:|---:|---:|
| 1× | bevy | 7.92 | 5.97 | 1.92 | 3.61 / 4.72 |
| 1× | live | 6.92 | 5.05 | 1.89 | 3.23 / 4.30 |
| 1× | hosted | 7.93 | 4.66 | 3.31 | 2.84 / 3.53 |
| 1× | bare | 5.13 | 2.08 | 3.03 | 0.31 / 0.42 |
| 1× | direct | 6.84 | 4.49 | 2.24 | 2.58 / 3.52 |
| 2× | bevy | 7.88 | 5.78 | 2.11 | 3.83 / 4.59 |
| 2× | live | 7.52 | 5.42 | 2.08 | 3.77 / 4.64 |
| 2× | hosted | 7.64 | 4.58 | 2.79 | 2.60 / 3.64 |
| 2× | bare | 5.77 | 1.94 | 3.83 | 0.30 / 0.41 |
| 2× | direct | 6.97 | 4.65 | 2.31 | 3.13 / 3.96 |

The frozen host comparison saved 2.81 / 1.88 ms. It includes changes in
window composition and submission, so it cannot isolate ECS overhead. At
2× the bare worker took 0.30 ms but GPU-process CPU alone took 3.83 ms.
The much smaller savings in live operation are the relevant product result.
The [browser CPU follow-up](cpu.md) isolates replay presentation. Live
model and editor work still need separate attribution. Windows overlap
in cost across modes, especially the two live camera variants. Repeat across
launches before relying on small differences. No M2 or physical 120 Hz test.

Both densities passed motion, coverage and exact pinned replay checks.
Frozen RGB mean absolute error was 1.93/255 over the stated crop including
background. Shader tuning used this scene. The GPU uploads in the prototype
were 640 bytes per steady update (four object records, no mesh uploads).
This is an appearance/pose workload, not a test of rebuilding the cable.
The 4× browser smoke also matched pinned frames. All three standalone Metal
suite tests passed. The fixture produced pre-existing document warnings
during load. Only the visible animated cutaway was evaluated.
