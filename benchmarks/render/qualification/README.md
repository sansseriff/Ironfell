# Renderer qualification

This suite calls [iron_engine replay](../../../engine/qualification.rs) with
the same recordings and mesh code used by the editor. It runs Iron meshes, Vello GPU 0.3 and Vello Classic
0.12.1 on a native wgpu adapter. Skia 144.1 and ThorVG 1.1.4 are independent
CPU pixel references. The browser driver checks live Iron views separately.
The [qualification plan](../../../plans/rendering/renderer-qualification.md)
tracks the remaining work.

## Reproduce

From the repository root, use the project Rust toolchain, a native C++
compiler, uv and Git. The setup script installs the reference tools into
ignored storage, builds ThorVG's C API and builds the feature-gated native
benchmark. The example uses macOS. Select the corresponding shared library
on other systems. Use a new output directory each time.

```sh
q=benchmarks/render/qualification
bash "$q/setup.sh"
py=.agents/render-tools/env/bin/python
host=$(rustc -vV | sed -n 's/^host: //p')
"$py" -m unittest discover -s "$q"
"$py" "$q/run.py" .agents/native-run \
  --binary "target/$host/release/qualify" \
  --thorvg .agents/render-tools/build/src/libthorvg-1.1.dylib
```

A quick check uses `--samples 8 --launches 1`. Vary the crossing paths
with `--seed N`. A missing engine, failed process, nondeterministic
premultiplied output between launches or failed Iron check exits nonzero.
Other engines' reference differences are failures in summary.json.
Use `--strict` to also fail the command for those. On the recorded M5,
strict mode exits 1 because of six ThorVG frames in the expanded suite. Inspect frames.json
and the amplified error PNGs. Each full run keeps approximately 300 MiB
including input paths, per-launch samples and RGBA8 readbacks.

Run timings on an idle machine. To check an explicit regression budget,
choose the percentage before testing. For example, to flag a 10% increase
in any Iron submission or completion p50 or p95, run

```sh
"$py" "$q/compare.py" .agents/baseline/summary.json .agents/native-run/summary.json --max-increase-percent 10
```

This checks platform, adapter, reference versions, workload hash and sample
counts. Recheck flagged cases with interleaved builds before attributing
a regression. No universal threshold or statistical equivalence is assumed.

For browser checks build both APIs with the run-iron script and serve Vite
at port 5379. Set BASE for a different server. The emoji driver downloads
pinned Noto SVG files unless SVG_DIR points to a local copy.

```sh
PROFILE=wasm-bench BACKENDS="webgpu webgl2" .claude/skills/run-iron/build.sh
bun run dev --port 5379 --strictPort --force
# In another shell
.agents/render-tools/env/bin/python benchmarks/render/qualification/browser.py .agents/browser-1
.agents/render-tools/env/bin/python benchmarks/render/qualification/browser.py .agents/browser-2 --dpr 2
```

Both APIs must pass smoke, sparse plot edits, undo/redo, dense pan,
the flag and SVG regression, and a separate tiled scene. DPR selects
emoji and gesture density. Smoke and plot controls remain at 1×. The
gesture scene replaces flags because blend groups stay live. A dense
strip spans tile boundaries. Two independent launches sample six drag
positions, release, fractional edit, undo, resize and restore, with the
atlas disabled and enabled. Camera coordinates must match. The harness
checks displayed tiles during pan, reports counts across views, requires
the live image to return exactly, and allows at most 16 pixels over five
RGB levels and mean error ≤0.01 per comparison. These are settled samples
during the gesture. They cannot detect every transient presentation error.

## Measurement contract

- The native fixture contains 66 frames across 14 cases at 512 × 384.
  Paths, transforms, clipping, fill rules, straight sRGB paints, ordering
  and round stroke joins and caps are shared. Each item has an independent
  recording in Iron. This stresses draw fragmentation. The app may combine
  many such paths into one recording. No atlas, reactive evaluation, Bevy
  scheduling, swapchain, text layout or SVG parsing is in the native timing.
- Iron reuses unchanged recordings by slot. A second Iron replay recreates
  the renderer for each correctness frame. Require exact equality except
  on the last zoom frame where a finer tessellation can survive returning
  to the starting scale. Allow mean error ≤1, peak ≤64 and no interior
  errors there. Both Vello adapters retain an identical scene, re-encoding
  it after a change. Native AA is 4× MSAA in Iron and area coverage in
  Vello. Quality differences remain part of the result.
- Compare premultiplied RGBA8 including alpha. Convert Classic's straight
  readback first. Eight analytic probes allow two byte levels. Additionally
  box-average Skia at four times each dimension. Use its 3 × 3 transition
  neighborhoods to identify edges. Fail if any interior channel differs
  by more than five, mean edge error exceeds 18, or global mean exceeds
  two. Also report peak and pixel count at ≥64. The provisional limits and
  zoom exception were calibrated during development. Supersampled Skia
  shares code with the Skia control and is an approximation.
- Five independent launches per timed engine rotate order. Each case
  reads back one correctness cycle and then warms for at least 12 more
  frames. Timed frames include input comparison, recording, upload, draw
  encoding and submission. The completion clock also waits for the queue
  to drain each frame. It measures serialized latency. The host clock is
  elapsed time through submission. Neither measures GPU-only time or total
  process CPU. Each reported percentile is the median of five per-launch
  percentiles over 120 frames. Setup and first draw are separate. One
  adapter and shader caches can stay warm across cases.

## Independent animation controls

The original dense rectangles share one translation delta. Rebuilt curves in
each frame share a local shape. Preserve those tests and add independent
rectangle trajectories and distinct curve deformations with exact return
frames. The [expanded M5 run](../results/qualification/reactive-m5.json)
used two launches and 16 timing samples as a correctness check. Its workload
hash differs from the initial one. All 66 Iron frames passed. The four
independent rectangle frames also exceeded tolerance on ThorVG CPU.
Run the separate Metal test for shared ramps, stop counts and overlapping
children composited at group opacity.

```sh
cargo test -p iron-render-bench --features qualification --release --target aarch64-apple-darwin --bin qualify -- --ignored
```

## Initial Apple M5 findings

[Native results](../results/qualification/m5.json) · [1× browser](../results/qualification/browser-1.json) · [2× browser](../results/qualification/browser-2.json)

Iron passed all 57 frames. The largest absolute difference on return from
zoom was 60 levels at an edge. The mean was 0.187. On reflected crossing
paths Iron's mean error was 0.484 versus 0.029 for Vello GPU. ThorVG CPU
snapped fractional rectangles in dense frames 1 and 2, consistent with its
[rectangle fast path](https://github.com/thorvg/thorvg/blob/47658a80842f3b3182aded036190edf459beabe7/src/renderer/cpu_engine/tvgSwShape.cpp#L299).
This observation covers the tested build and settings.

Median completed milliseconds per frame on Metal follow.

| Case | Iron | Vello GPU | Vello Classic |
|---|---:|---:|---:|
| Pan 192 paths | 0.327 | 0.394 | 0.733 |
| Sparse edit | 0.355 | 0.396 | 0.728 |
| Rotate 192 paths | 0.326 | 0.402 | 0.742 |
| Move 1,536 rectangles | 1.062 | 0.451 | 0.781 |
| Rebuild 192 curves | 2.632 | 0.399 | 0.730 |

Start with the rebuild case. Iron spent 1.87 ms through submission alone.
Separate triangulation, buffer allocation and encoding before changing
the cache. Test batching against the dense case with matched painter order.
Keep the sparse and pan cases as controls. The mixed coax CPU and actual
120 Hz presentation targets require separate measurements.
