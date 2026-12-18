# One million triangles on four browser renderers

17 December 2026 · Apple M5 · windowed Chrome 158.0.8127.37 · 1600×1000 at 1× · 60 Hz

**Keep the direct pass experimental.** WebGL used the least total CPU on
one dense mesh. Splitting it into 1,024 objects increased CPU by 3.82 ms
on Three.js WebGL, 2.94 ms on Three.js WebGPU and 2.12 ms on direct wgpu.
Bevy stayed within 0.11 ms of its dense total. The two Rust totals for
tiles were indistinguishable given sample variation (5.69–6.42 direct,
6.35–6.83 Bevy). Their loop means differed by 2.62 ms. Chrome spent
more CPU in the GPU process with the direct pass. No isolated test here
establishes how much of the difference comes from scheduling or batching.

For plots and surfaces, preserve per-item identity in data and picking
indices while combining geometry that moves together. The direct pass
currently issues one 160-byte write per changed object, up to 1,024 writes
per tick here. Next compare coalesced updates and grouped draws separately
with the same geometry, including sparse changes and picking. Measure GPU
timestamps or higher-refresh presentation before claiming GPU headroom.
The original live coax CPU target remains open.

## What other people measured

I found no cross-machine dataset establishing a typical Chrome CPU cost per
presented Three.js cube. The earlier local cube's 3.48 ms WebGL and 4.76 ms
WebGPU are sums of process CPU time per animation tick. Those numbers would
use about 21% and 29% of one logical core at 60 ticks/s, shared across
threads. The synchronous animation and render calls took 0.23 and 0.57 ms.
A Chrome task-manager percentage without process scope and frame cadence
cannot verify either figure.

- [Chrome DevTools Protocol](https://chromedevtools.github.io/devtools-protocol/tot/SystemInfo/#type-ProcessInfo)
  defines cpuTime across all threads in a process. Chromium documents the
  [separate GPU process](https://www.chromium.org/developers/design-documents/gpu-accelerated-compositing-in-chrome/#architectural-interlude-the-gpu-process).
  CPU there includes graphics service work. [WebGPU Fundamentals](https://webgpufundamentals.org/webgpu/lessons/webgpu-timing.html)
  distinguishes JavaScript time, GPU timing and frame rate.
- [A two-draw scene](https://discourse.threejs.org/t/34510) produced high
  utilization on some machines and little activity on another. It also ran
  physics. [A single-draw character](https://discourse.threejs.org/t/19312)
  worked normally on most machines but stuttered on a few. Both are anecdotes.
- [Three.js issue 30560](https://github.com/mrdoob/three.js/issues/30560)
  reports 60 vs 15 FPS with 20,000 separate cubes on an M1 Pro using r173.
  [An M4 Pro test](https://discourse.threejs.org/t/87939) reports 350 vs
  140 uncapped FPS with 5,000 cubes on r181. A [4,000-mesh r183 test](https://discourse.threejs.org/t/91904)
  measured 4.5 vs 9.7 ms inside render(), with the newer renderer still
  taking 10.3 ms when forced onto WebGL. These compare renderer implementations.
  They do not establish a WebGPU API penalty or predict current r187 timings.

## Experiment

The [driver](../../../.claude/skills/run-iron/mesh-scale.mjs) generates one
indexed, rippled surface. Small has 1,024 triangles. Dense has 1,048,576
triangles in a single mesh. Tiles splits the dense grid into 32×32 unique
meshes of 1,024 triangles each. Boundaries duplicate vertices. Each mesh
gets the same changing rotation, with no instancing, shadows, textures,
antialiasing or lighting. Vertex colors and the camera are shared. The
test targets geometry and per-object CPU, not realistic PBR shading.
1,024 is the current forward pass object limit.

All four run in the main thread on a blank page with one canvas. Three.js
r187 uses WebGLRenderer or WebGPURenderer with the WebGPU backend verified.
The [Rust harness](scale.rs) calls the [existing direct pass](forward.rs)
or Bevy 0.20 with DefaultPlugins, manual canvas, forward StandardMaterial,
prepasses disabled and app.update(). Both Rust paths use WebGPU. Only Bevy
runs ECS schedules. The direct path pre-encodes vertex colors to sRGB at
setup for the unorm canvas. The others convert during rendering. There is
no Iron graph, UI, worker, Vello pass or coax capture in these tests.

Each cell is a fresh Chrome launch with default graphics flags. The dense
case reverses renderer order. The driver warms up, pins two poses for
screenshots, then animates for 1.2 s before three consecutive 3 s samples.
The [checker](check_scale.py) verifies coverage, movement, and RGB mean
absolute difference below 2/255 per channel against WebGL at each pose.
Tiles uses the one-mesh dense reference. This checks visible equivalence,
not shader parity.

## Measurements

Medians of three windows. Durations in milliseconds per animation callback.
Total sums all Chrome process CPU deltas divided by ticks. Renderer and GPU
are individual process CPU components. Loop mean and p95 measure elapsed
time inside animation plus rendering, including app.update() for Bevy.
The columns are independently aggregated. A 60 Hz callback rate cannot
establish peak FPS, GPU duration, presentation rate or input latency.

| Engine | Case | Total | Renderer | GPU process | Loop mean | Loop p95 | Ticks/s |
|---|---|---:|---:|---:|---:|---:|---:|
| webgl | small | 3.04 | 1.06 | 1.82 | 0.13 | 0.30 | 59.93 |
| webgpu | small | 3.94 | 1.57 | 2.24 | 0.41 | 0.70 | 59.91 |
| direct | small | 4.11 | 1.53 | 2.59 | 0.28 | 0.40 | 59.95 |
| bevy | small | 5.88 | 3.97 | 1.89 | 2.43 | 4.10 | 59.96 |
| webgl | dense | 3.33 | 1.22 | 2.14 | 0.16 | 0.30 | 59.93 |
| webgpu | dense | 4.41 | 1.74 | 2.73 | 0.47 | 0.70 | 59.94 |
| direct | dense | 4.28 | 1.48 | 2.70 | 0.28 | 0.40 | 59.95 |
| bevy | dense | 6.48 | 4.24 | 2.10 | 2.61 | 4.10 | 59.94 |
| webgl | tiles | 7.15 | 3.63 | 3.48 | 2.52 | 4.00 | 59.95 |
| webgpu | tiles | 7.35 | 3.89 | 3.44 | 3.43 | 4.20 | 59.95 |
| direct | tiles | 6.40 | 2.06 | 4.17 | 1.03 | 1.40 | 59.95 |
| bevy | tiles | 6.37 | 4.57 | 1.80 | 3.65 | 4.70 | 59.98 |

[Raw windows](../results/mesh-scale.jsonl)

## Reproduction

Run from the checkout root with the repository's wasm-bindgen CLI, Bun,
Playwright and Pillow. The temporary directory holds Three.js, the generated
Wasm module and screenshots. No editor build, private fixture or server is required.

```sh
export MESH_DIR="$(mktemp -d)"
(cd "$MESH_DIR" && echo '{}' >package.json && bun add --ignore-scripts three@0.187.0)
RUSTFLAGS='-Ctarget-feature=+simd128' cargo build --profile wasm-bench \
  --features coax-probe --example mesh_scale --target wasm32-unknown-unknown
wasm-bindgen --web --out-dir "$MESH_DIR" target/wasm32-unknown-unknown/wasm-bench/examples/mesh_scale.wasm
bun .claude/skills/run-iron/mesh-scale.mjs > "$MESH_DIR/out.jsonl"
python3 benchmarks/render/coax3d/check_scale.py "$MESH_DIR"
```
