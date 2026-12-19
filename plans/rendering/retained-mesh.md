# Iron retained 2D renderer

18 December 2026 · Trial D · [investigation record](investigation-report.md)

## Decision and acceptance

Replace the general 2D backend, including tile bakes, layer composition and
embedded camera playback. Keep Bevy's device, render graph, 3D renderer and
the existing UI. Use Iron's existing demo compositions as the initial visual
contract. The [plot-line work](retained-series.md) remains the path for dense
linear traces. This decision supersedes the earlier proposal to compare Rive.

Three checks have different meanings.

1. The same 27 composition tabs must draw in both themes at 1× and 2×.
   Compare pixels against the reference and inspect outliers, including text,
   plots and embedded views. Run interaction smoke on both browser APIs.
2. A pan with raster caching disabled must reuse geometry. Check actual
   buffer allocations, edits, pixel displacement, undo and idle work.
3. Playing coax must ultimately cost at most half its original total Chrome CPU
   per render update, 4.495 ms at 1× and 4.97 ms at 2× WebGPU. Record worker
   elapsed time separately. Browser CPU, frame intervals and GPU completion
   answer different questions. No M2 or 120 Hz result follows from these runs.

## What lives where

- The document graph evaluates ports and produces the existing immutable
  recordings. A placement can change without changing the recording. The
  render world mirrors dirty layers, target size and sampled texture versions.
- [Geometry](../../src/vector/mesh.rs) uses the address of the shared recording
  plus the first command index. A weak reference protects the key from address
  reuse and lets expired recordings be collected. Adjacent solid commands
  share vertex and index buffers in painter order. Clips, textures, gradients,
  series and isolated layers interrupt a run. Different views and atlas slots
  share the same buffers. A larger projected scale can refine a curve mesh.
  A lower scale reuses the finer version. Stroke expansion uses Kurbo and
  triangulation uses Lyon with the original winding rule.
- [Frame preparation](../../src/vector/retained.rs) binds each occurrence's
  transform and textures. [The shader](../../src/vector/mesh.wgsl) applies
  placement and samples premultiplied sRGB paints. Cached pixels move with
  textured quads. Uncached vector geometry moves with the same placement
  input. The atlas remains an optional way to reduce repeated shading.
- Live geometry uses 4× multisampling and nested stencil clips. Pixel-aligned
  texture-only passes render directly. Isolated opacity and filter groups
  resolve into images first. Blur uses two separable passes. Effects that
  read outside a tile stay live. The atlas copies and ordinary targets share
  one submission. Embedded images render after the 3D cameras. An aligned
  opaque camera can keep its static surround.
- There is no Vello renderer or drawing fallback in the application. The
  independent historical benchmarks still depend on it. Cargo also resolves
  vello_cpu through transform-gizmo → epaint for epaint's own font rasterizer.
  Iron asks that library for gizmo triangles. Its text comes from iron_text
  through Iron's display lists. Dropping to transform-gizmo 0.9 would lose
  the reverse-Z orthographic handedness fix and still pull in vello_cpu.

## Verified on Apple M5 in headless Chrome

Compared 27 tabs in each of four conditions against the WebGPU reference
at 75a8063a. Both backends completed all 108 captures with no reported
validation, tessellation or page errors. The script compares the whole dock
group, including the tab strip. It gives each capture equal weight.

| Candidate | Mean absolute RGB error, 0–255 | Worst image mean | Largest share of pixels with weighted absolute error ≥32 |
|---|---:|---:|---:|
| [WebGPU](../../benchmarks/render/results/mesh/demo-webgpu.csv) | 0.175 | 0.557, Enzyme | 0.465%, Pulses |
| [WebGL2](../../benchmarks/render/results/mesh/demo-webgl2.csv) | 0.181 | 0.552, Enzyme | 0.400%, Lorenz |

Visual review of the difference images showed moving features in Pulses
and Lorenz and edge coverage differences on labels and curves in Enzyme.
The animations were sampled after a delay. Their simulation times were
not locked. An averaged error can hide a missing small mark.

- Both APIs passed the six startup, drag, binding, undo/redo, rejection and
  reload assertions. The original smoke driver missed a black canvas because
  Bevy caught a depth/stencil validation error. The descriptor now sets
  depth state explicitly. Both the smoke and screenshot drivers fail on
  reported rendering errors.
- The host library suite passed 89 tests with eight ignored. Its six vector
  tests include winding, concatenated indices,
  local paint coordinates and eligibility for direct composition. The UI
  type check passed with eleven warnings.
- Two plots used one 262,128-byte buffer for 16,384 points. Moving the view
  by 120 × 60 px preserved all 4,826 counted pink pixels. On the return pan
  with tiles disabled, WebGPU recorded no series writes or coverage passes.
  Across the whole app, 62 placement buffers used 106,000 bytes and ten
  triangle buffers used 18,580 bytes. The tile-enabled run had the same
  allocation counts. Those draws include other views and overlays. These
  counts do not prove zero general mesh churn. The small edit wrote 32 bytes
  to the series buffer, and undo and redo restored the expected pixel sets
  by count and centroid on both APIs.

## Playing coax after the replacement

18 December, M5, Chrome 158.0.8127.37, WebGPU, 1600 × 1000 CSS px.
[Raw runs](../../benchmarks/render/results/mesh/) include the fixture,
camera and binary hashes. The control and earlier optimized binaries match
the [original study](../../benchmarks/render/coax.md). The same shell loaded
each JS and wasm pair in a fresh browser. Order at 1× was control, optimized,
mesh and at 2× the reverse. Each cell is the median of three consecutive
five-second windows, 300–301 render updates per window. CPU sums Chrome
process deltas including the GPU process and divides by render updates.
Worker columns show elapsed milliseconds. They overlap the CPU column.

| Build | Density | CPU ms/update | Worker p50 | Worker p95 |
|---|---:|---:|---:|---:|
| Original, c668f9f3 | 1× | 8.75 | 4.46 | 5.66 |
| Optimized Vello, 0b769cf2 study | 1× | 7.63 | 3.38 | 4.54 |
| Retained meshes | 1× | 7.22 | 3.13 | 4.17 |
| Original, c668f9f3 | 2× | 9.83 | 5.50 | 6.35 |
| Optimized Vello, 0b769cf2 study | 2× | 8.02 | 3.65 | 4.91 |
| Retained meshes | 2× | 7.71 | 3.56 | 4.97 |

Total CPU fell 17.5% and 21.6% from the matched originals. Relative to
the earlier optimized build the differences were 5.5% and 3.9%. The
latter comparison includes intervening changes, and one launch per cell
cannot establish a repeatable backend-only improvement. The 2× worker
p95 slightly increased relative to that build. Neither density met 50%.
The camera surround already avoids most general 2D drawing in this scene.
At 2× the renderer process consumed 5.84 ms and the GPU process 1.89 ms
of CPU per update. This scene needs savings outside vector rasterization.

In the paused, fractional-camera and undo controls the mean absolute RGB
difference from optimized Vello stayed below 0.46 out of 255 for the
paused and fractional views. Undo restored the aligned image within one
channel level at 1×. At 2× one pixel exceeded that tolerance, by up to
58 levels. Keep this discrepancy open when checking tile transitions.

## Reproduction

Build the reference at 75a8063a and the candidate separately using the same
wasm-bench profile. Keep private fixtures and screenshots local. Use the
candidate's capture script for both when available. The original script
writes to .agents/demo-shots by default.

```sh
PROFILE=wasm-bench BACKENDS="webgpu webgl2" .claude/skills/run-iron/build.sh
bun run dev --port 5379 --strictPort --force
# In another shell, set GFX to webgpu or webgl2.
URL="http://localhost:5379/Ironfell/?gfx=$GFX&demo" SHOT_ROOT="$PWD/.agents/final-$GFX" \
  bun .claude/skills/run-iron/demo-shots.ts
python3 .claude/skills/run-iron/compare-demos.py .agents/reference-75a8063a ".agents/final-$GFX"
DENSE=1 LIVE_MESH=1 bun .claude/skills/run-iron/retained-line.mjs
bun .claude/skills/run-iron/retained-line.mjs
BASE=http://localhost:5379/Ironfell/ COAX_FIXTURE=/absolute/path/to/fixture.json \
 GFX=webgpu DPR=2 bun .claude/skills/run-iron/coax-cpu.mjs
```

For the matched run, copy each build’s ironfell.js and ironfell_bg.wasm
into `.agents/coax-pair/<name>/webgpu/` and set `WASM_PAIR=<name>` on
the coax command. Set `SHOTS` to a private absolute path prefix to include
the same warmup captures and the untimed pause, fractional shift and undo.
Leave probe flags unset.

## Limits and next checks

The recording is the general reuse boundary. A recolor or a single changing
path inside a solid run can currently invalidate the run. The series path
retains finer-grained sample updates. Separate geometry from frequently
changing paint where this shows up in live animations. Avoid a second
document graph.

The demo set is finite. Non-normal color glyph mixing and Porter-Duff modes
other than source-over, destination-in and destination-out currently use
source-over. Gradient ramps approximate interpolation with 1,024 samples.
Very large blurs use a wider sampling interval. Intermediate effect textures
span a target, and 4× color plus stencil costs about 32 bytes per pixel
before resolve. At 5K this alone can approach 450 MiB. A bounded effect
region and edge-only coverage are priorities for dense high-DPI scenes.
The screenshots do not establish parity for arbitrary SVG, color fonts,
all zoom factors, transient gesture frames or native presentation.
