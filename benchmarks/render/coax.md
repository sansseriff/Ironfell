# Animated coax on Apple M5 · 17 December 2026

Reproduce from the checkout root on macOS with Chrome. Build at
`c668f9f3` and again with this change, restart Vite between builds, and
use the same private schema 28 fixture on both. The JSON records hashes.
The document and screenshots stay private.

```sh
PROFILE=wasm-bench BACKENDS="webgpu webgl2" .claude/skills/run-iron/build.sh
bun run dev --port 5379 --strictPort --force
# In another shell, repeat for GFX=webgl2 and DPR=2
BASE=http://localhost:5379/Ironfell/ COAX_FIXTURE=/absolute/path/to/fixture.json \
  GFX=webgpu DPR=1 SHOTS=/tmp/check- bun .claude/skills/run-iron/coax-cpu.mjs > run.json
```

Chrome headless, ANGLE Metal requested, 1600×1000 CSS px, 960×714 viewer,
playing Main with cutaway visible. Each run uses a fresh browser. After
warmup and screenshots, take three consecutive 5 s windows. For each,
sum CPU seconds across all Chrome processes from CDP, including workers
and GPU-process CPU, then divide by render sub-app updates. Browser and
engine reads are consecutive, not atomic. Use the median of the three
ratios. Worker frame percentiles are medians of per-window wall times.
They include work inside schedules and can overlap other processes.
No measurement of GPU execution, physical presentation or input latency.

## What changed

Bevy still renders the lit camera. Remove unused glTF, scene and picking
features, prepass and deferred lighting setup. Use one light cluster for
the two scene lights. Vello keeps its encoding when only texture versions
change and no atlas pages are involved. For a single pixel-aligned opaque
camera, draw the static vectors with a transparent opening and composite
the camera through it. This preserves later labels and borders. Budget up
to 16 MiB extra RGBA8 per eligible view. Multiple images, scaled cameras,
scoped cameras, blend effects and larger targets use normal texture replay.
A zero `changed_frame` count means no vector re-encode, not a stopped clock.

| Browser API | DPR | CPU ms/update | Reduction | Worker p50 | Worker p95 | GPU process CPU |
|---|---:|---:|---:|---:|---:|---:|
| webgpu | 1× | 8.99 → 7.97 | 11.4% | 4.72 → 3.53 | 5.63 → 4.39 | 2.19 → 1.88 |
| webgpu | 2× | 9.94 → 8.19 | 17.6% | 5.46 → 3.68 | 6.26 → 4.55 | 2.50 → 2.05 |
| webgl2 | 1× | 8.44 → 8.01 | 5.0% | 4.68 → 3.63 | 5.53 → 5.30 | 1.85 → 2.11 |
| webgl2 | 2× | 9.03 → 8.08 | 10.5% | 5.32 → 3.41 | 6.38 → 4.97 | 1.98 → 2.14 |

Run order within each build and density was WebGPU then WebGL2.
At 1× run control first, at 2× candidate first. [Raw runs](results/)
use the prefix `coax-`, browser API, control/final and DPR. Three windows
from one process are not three independent launches. The earlier 1.5 s
WebGL2 spot check under concurrent load was much faster and did not
reproduce in the matched test. Keep browser selection unchanged.

At 1× WebGPU, render update p50 fell from 2.72 to 1.31 ms. Inside that,
the render pass schedule fell from 1.81 to 0.30 ms. PreUpdate, PostUpdate
and extraction still took 0.51, 1.08 and 0.36 ms respectively.
These include Iron's document and scene work. Calling their sum Bevy
overhead would overstate the savings available from removing ECS.
The 50% threshold here is 4.49 ms CPU per render. The next comparison
should freeze model outputs and replay the same sequence of camera
changes through Iron and a direct wgpu host. Match the final compositor,
worker messaging and camera draw before attributing the difference.

## Checks

For each run, compare two live viewer captures and, after sampling,
pause via a document edit, move the embed from x=40 to 47.5, then undo.
This exercises the fallback and restoration. A paused signal can be at
different phases between launches. Compare the static region separately.
No proof of freshness on every display refresh or equivalence for arbitrary
documents. Private inputs preclude independent replay without fixture access.

Native library tests (dev-opt) passed 85 with 8 ignored. Both browser
backends passed smoke. WebGPU gestures passed. Regression passed on a
clean repeat after a page exception during a Vite rebuild. WebGL2
`picking.txt` and `spatial.txt` fail the same assertions on the original
dev-opt build and the updated wasm-bench build. The scripts still read
`components.transform2d` and set ambiguous `rot` on an embed. Other
hover and plane assertions also failed. Picking coverage remains incomplete.

All eight launches showed motion. Every undo restored the paused viewer
pixel for pixel. Between builds, paused and moved captures differed only
inside the signal area. All windows had 300–301 updates and matching ticks.
Re-encodes dropped from one per update to zero in steady state.

## Scientific controls

Run `bun .claude/skills/run-iron/science.mjs` at the checkout root.
[Samples](results/m5-science.json) are host time through submission and
wall time through queue completion, in ms. One frame in flight, 2048×1536
offscreen WebGPU, 10 warmups then 60 frames. Sub-clock values round to zero.

| Synthetic workload | Upload bytes/update | Completed p50 / p95 ms |
|---|---:|---:|
| 100k moving discs, rewritten endpoints | 1,600,016 | 2.0 / 4.2 |
| Pan 1M resident discs | 16 | 10.8 / 14.6 |
| Translate reduced 1M-sample trace | 16 | 0.3 / 0.5 |
| Recolour 2048² R8 texture | 16 | 0.3 / 0.4 |

The trace first spends 2.5 ms finding ordered min/max indices per column.
The test checks index order, a planted single-sample spike and changing
output hashes. Recompute bins when the visible sample range changes.
Opaque white round segments use maximum coverage. This does not test
translucency, arbitrary joins, hit testing or integration. At 1M points
even a 16-byte pan misses 8.33 ms. Test density aggregation next.
