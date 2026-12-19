# Rendering decisions for trial D

[Investigation report through 18 December](investigation-report.md) reconciles the results below with the integrated plot line, warm pan measurements and unanswered renderer choices. The 50% live CPU goal remains unverified.

**Status:** In progress, 17 December 2026. Five working days maximum for the
initial decisions. [Mission](../bitter-lesson/mission.md) M2–5. Keep Bevy PBR
and Vello GPU in production. Use the existing wgpu device, Iron transforms,
view textures and compositor. No new scene graph, port of Rive or path tracer.
Leave advanced native lighting open. Iron owns identity, demand and revisions.
An uploaded buffer is disposable. Kernels own scales, reduction and colormaps.

## Release criterion · browser CPU

Cut **total CPU per rendered frame by at least 50%** on the playing coax
document, cutaway visible, versus the pre-change app. The original 80 FPS
observation was in a browser. Use available hardware (M5 here). M2 access
is optional. Keep browser, backing size, refresh settings, scene, animation,
build and observation period matched. Sum process CPU deltas in an isolated
Chrome including UI, engine and model workers, browser and GPU-process CPU.
Divide by render updates, report ticks and changed frames separately. Check
throughput and freshness so skipping updates cannot count as a win. Collect
at least three windows, report medians, show schedule and phase timing
separately from CPU. Distinguish command submission from physical display.
Prioritize unnecessary Bevy schedules and recurring work over peak FPS.

## Day 1 · Attribute the slowdown

Replay the same input in Chrome at its measured backing size and
refresh rate in an optimized build. Compare full app, frozen model outputs
with animation, evaluated geometry replay, resident geometry and composition
alone. Check pixels and work counts at each cut. Record host phases, queue
wait, GPU completion where available, presented intervals, p95 input delay
and age of displayed data. Separate throughput from latency. Do not subtract
unmatched trials or infer an M2 result from the M5.

## Days 1–4 · Independent decisions

- **A · Ship the smallest useful GPU path.** Start with resident marker quads,
  thick connected segments with antialiased joins and caps, and scalar textures
  with a separate palette. Keep placement, appearance and data independent.
  Exercise 100k moving markers, 1M static points panning, 1M samples with
  explicit extrema-preserving reduction, 10k rotating polygons and a 2048²
  field recolour with zero field uploads. Treat 120 Hz as a secondary aspiration. Record actual
  density, memory, changed bytes, cold and steady costs, drops and p95.
  Test adjacent vector annotations, ordering, clipping, translucent edges,
  sample picking and 1×/2× on Metal, WebGPU and WebGL2. Adopt only proven paths.
- **B · Keep, trim or remove Bevy.** Compare matched empty and active work
  in current, trimmed and direct hosts. Exercise a mesh, vector texture,
  composition, input and sleep. Measure compressed WASM, startup, idle and
  active CPU, memory, latency and build cost. Trim first. Investigate removal
  above 1 ms avoidable active CPU or 30% avoidable application download or
  startup. A tiny unmatched binary cannot establish savings. Check whether
  Bevy rendering can run without the unwanted schedules before extracting it.
- **C · Keep or replace Vello.** Compare GPU 0.3, Classic and upstream C++ Rive
  on Metal with shared inputs. Rotate paths, deform curves, stroke densely,
  overlap transparent fills, clip/mask groups and replay an Iron capture.
  Check images, preparation, completed throughput, GPU time and memory.
  Below 1.5× drop the port, at 1.5–3× try local improvements, above 3× across
  representative scenes check embedding, texture sharing and web portability.
  Crossing 120 Hz may justify a smaller gain. Reconsider Classic if it wins.

## Day 5 · Scientific handoff and decision

Compare recorded, live and measured traces beside the coax apparatus. Keep
original inputs, units, revision, evidence and annotations fixed as a colleague
changes an assumption. Recover the original sample and reasoning after reload.
Label synthetic controls explicitly. Check hidden work, synchronized picking,
cancel and undo. Compare the team's ability to explain the discrepancy and
update a decision. Browser demos are performance controls only.

Publish commands, raw runs, limitations, decision and next unmet check for
each track. Stop inconclusive experiments at the timebox. Separate changes
to the product from diagnostic code. Respect the repository's line budget.

## Evidence

- [Initial M5 probe](../../benchmarks/render/README.md) isolates fixed-topology
  polygons. Next check is a mixed view with real data and scattered changes.
- [Browser coax](../../benchmarks/render/coax.md) · Keep Bevy PBR, remove
  dormant features, use a single light cluster, retain vectors around the
  moving camera. The browser CPU target remains open. [Direct wgpu prototype](../../benchmarks/render/coax3d/README.md)
  replayed 60 identical frames with and without Bevy rendering. Its full
  live bypass saved 13.7% at 1× and 11.6% at 2× against trimmed Bevy.
  Keep the experiment opt-in. [Replay CPU attribution](../../benchmarks/render/coax3d/cpu.md)
  measured 4.86 ms full, 4.50 ms cached presentation and 2.40 ms offscreen
  in headless Chrome. [Matched JavaScript and fused composition](../../benchmarks/render/coax3d/comparison.md)
  showed no reliable CPU win. A standalone JS cube used 3.03 ms headless.
  Live schedules without drawing used 4.73 ms. Next trace PostUpdate query
  inputs and document reconciliation before skipping any work.
  [Mesh scaling](../../benchmarks/render/coax3d/scale.md) compared one
  million triangles in one mesh and 1,024 meshes. Direct and Bevy used
  6.40 and 6.37 ms total CPU on tiles. [Grouping draws](../../benchmarks/render/coax3d/updates.md)
  cut full-update CPU by 35% versus the individual direct draws. Grouping
  writes alone had little effect on total CPU. Verify a mixed view with
  scattered changes and picking before adopting the packed layout.
  [Bevy audit](../../benchmarks/render/coax3d/bevy.md) found most of the
  standalone loop in the render world. [Packed material and graph trace](../../benchmarks/render/coax3d/inside.md)
  reduced indexed draws to one but increased total CPU even without stage
  timing. Keep the host and ordinary meshes. [Rigid, AA and live controls](../../benchmarks/render/coax3d/controls.md)
  showed increased GPU process CPU even with standard merged geometry. Slot
  indexing made little difference. A custom pass and timeline reuse both
  remain experiments. [5K AA and process checks](../../benchmarks/render/coax3d/post.md)
  found that WebGL2 reduced Three CPU on the common renderer, with most
  savings in the GPU process. Bevy GL lost on completion time and CPU.
  [Matched geometry](../../benchmarks/render/coax3d/stack.md) reduced
  Littlest Tokyo to one triangle. Raw Rust and JS WebGPU used the same
  selected calls, while GL presentation included extra full-size copies
  in wgpu. Keep WebGPU and Vello analytic coverage. Next record target
  extents, passes and buffer writes on live coax, then test AA on the
  actual 3D embed. [Bevy cuts](../../benchmarks/render/coax3d/cuts.md)
  verified CPU-only mesh preparation and direct opaque output. Neither
  reached the 0.5 ms loop target. A retained unlit draw on the same device
  did at one sample. [Reactive rendering A–D](../../benchmarks/render/coax3d/delta.md)
  reused the existing Bevy opaque phase. The standalone 20-cell median
  loop fell from 2.46 to 0.57 ms and process CPU from 6.65 to 4.18 ms.
  Prefer one phase validity contract over individual schedule switches.
  [Live coax](../../benchmarks/render/coax3d/validity.md) kept all seven
  opaque draws stable, but view and mesh bindings changed every frame.
  Freezing the embed only moved median Chrome CPU by 1.9–4.1%.
  [Live prepared replay](../../benchmarks/render/coax3d/retained.md)
  reused Bevy PBR and the compositor on coax and two 2,048-mesh grids.
  Keep the normal path. The worker saves time on typical frames but
  tail latency and total Chrome CPU remain limiting. Next isolate full
  preparation after a material change and GPU process submission cost.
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
  zoom. Proceed to the [retained series integration](../rendering/retained-series.md)
  in a real `std:plot_line` with shared data and separate views. Keep
  the fine representation current and defer optional zoom refinements.
  For edits, test narrow component outputs and retained geometry.
  [Host control](../../benchmarks/render/host.md) uses a separate canvas.
  It cannot price the ECS work of the real scene.
- [M5 vector comparison](../../benchmarks/render/vector.md) · Keep Vello
  GPU for general content. Classic won five dense synthetic tests by 4.25–13.21×
  with much higher allocation and visible coverage differences. Require a
  dense live capture through the compositor before switching. No Rust Rive
  port. Upstream shader build blocked on Apple's Metal compiler.
- [WebGPU controls](../../benchmarks/render/coax.md#scientific-controls) ·
  Evaluate opaque traces in a real mixed view next. Carry original indices
  into picking, preserve raw data and units, test annotation alignment after
  reload. No production plotting API or scientific handoff validated yet.
