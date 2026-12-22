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
  Bevy caught a depth/stencil validation error. The initial fix set
  depth state explicitly. The follow-up drops depth entirely. Both the smoke and screenshot drivers fail on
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

## Follow-up to 88ef4d5d · pan and attachment storage

A live camera changes its pixels every tick. As long as the image handle,
placement within the list, size, kind and all other commands match, extraction
keeps the old recording. This preserves the GPU meshes around that image
even if a simultaneous pan changes the placement of the whole list. A
different image or layout still invalidates the affected target.

Each scene owns separate placement buffers for its render passes. This is
important for tile bakes and nested effects because all queued writes happen
before command submission. Reusing one buffer for two passes would let
the last write change both. Translations are packed ahead of transforms
and paint parameters. Consecutive identical entries share offsets. Each
pass compares the packed input with its previous values and uploads the
changed span. Resizing the layout rewrites the active prefix. A rectangular
clip takes the shared unit quad. Empty clip scopes disappear during recording.

The [browser check](../../.claude/skills/run-iron/retained-line.mjs) counts
WebGPU API calls across all views during the 60-step return drag and
settling period. The same totals appeared with the atlas enabled and disabled.

| Warm return drag | 88ef4d5d | Follow-up |
|---|---:|---:|
| Placement buffer allocations | 62 | 0 |
| Initial placement bytes or subsequent writes | 106,000 | 7,200 |
| Vertex and index buffer allocations | 10 | 2 |
| Vertex and index bytes allocated | 18,580 | 15,884 |
| Series uploads and coverage passes | 0 | 0 |

The remaining two allocations match the editor hover outline. The 60
placement writes were 120 bytes each. The counts measure application
payload, excluding driver staging. Both plots moved by 120 × 60 pixels
and returned with all 4,826 counted pixels intact. The small edit wrote
32 bytes. Both browser APIs passed edit, undo, redo and the six smoke
assertions. One parallel launch rejected the first edit during document
replacement. The isolated rerun passed. Host tests passed 91 with eight
ignored.

The renderer uses a single-sample target for aligned prefiltered quads,
4× color for ordinary source-over geometry and 4× color plus Stencil8 for
clips and destination operations. Stencil is allocated on first use and
kept with the cached color target. The live dense check from startup through
return counted six direct, four color-only and 129 stencil passes.
At 5120 × 2880, requested 4× attachment storage falls from a nominal
450 MiB to 225 MiB for color alone or 281.25 MiB including Stencil8.
Drivers can widen stencil. Native multisample attachments also request
transient storage because the renderer clears and discards them. These
are descriptor sizes, excluding resolves, filters and atlases. Physical
memory and native presentation remain unmeasured.

The [follow-up captures and timings](../../benchmarks/render/results/mesh/placements/)
include 108 captures per API. Compared with 75a8063a the mean absolute
RGB error was 0.175 on WebGPU and 0.178 on WebGL2. Against 88ef4d5d,
94 of 108 captures on each API had zero reported mean error. The largest
difference on both was the moving Lorenz trace at dark 2×. The capture
times were still unpinned.

For warm-pan CPU, WebGPU ran the 60 reverse mouse moves in fresh launches
ordered mesh, coverage, coverage, mesh. Here mesh denotes 88ef4d5d and
coverage denotes this follow-up. Both used a 1680 × 1000 viewport with
the atlas disabled. The [four samples](../../benchmarks/render/results/mesh/placements/pan.jsonl)
include browser input processing and exclude the screenshot and settle
delay. API logging was off. A worker frame and a Chrome process CPU sum
measure different things.

| Build | Chrome CPU ms/update | Worker p50 ms | Worker p95 ms |
|---|---:|---:|---:|
| mesh | 8.10, 8.19 | 2.65, 2.54 | 3.34, 3.11 |
| coverage | 8.21, 7.71 | 2.54, 2.41 | 3.48, 3.47 |

The CPU ranges overlap and both p95s rose. The smaller uploads do not
establish a repeatable CPU saving. Reuse still requires packing placement
data, recording commands and shading the visible output on every pan.

### Coax rerun

The same M5 WebGPU shell, camera, fixture and procedure as above ran mesh
1×, coverage 1×, coverage 2×, mesh 2×, then the original c668f9f3 control
at 2× and 1×. The three five-second windows per cell contained 300 or
301 updates each. All values below are milliseconds.

| Build | Density | Chrome CPU/update | Worker p50 | Worker p95 |
|---|---:|---:|---:|---:|
| control | 1× | 8.67 | 4.39 | 5.37 |
| mesh | 1× | 7.70 | 3.41 | 4.51 |
| coverage | 1× | 7.19 | 2.88 | 4.36 |
| control | 2× | 9.38 | 5.34 | 5.85 |
| mesh | 2× | 8.14 | 3.66 | 5.18 |
| coverage | 2× | 7.48 | 3.44 | 4.86 |

The measured aggregate reduction from the original was 17.0% and 20.3%.
The corresponding halves of these controls are 4.33 and 4.69 ms. Both
remain out of reach in these measurements. Relative to mesh the reduction
was 6.6% and 8.1% in this run. The prior mesh run was already at 7.22
and 7.71 ms. One launch per cell and startup variability limit attribution.

Paused and fractional captures compared with mesh differed by less than
0.001 mean RGB levels at 1× and 0.095 at 2×. At 2× undo reproduced the
one-pixel outlier at (1381, 1008), up to 58 channel levels. All other
pixels and the entire 1× image differed by at most one level.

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
Leave probe flags unset. For uninstrumented warm-pan timing use the same
archived pairs with `DENSE=1 LIVE_MESH=1 PAN_CPU=coverage bun .claude/skills/run-iron/retained-line.mjs`.
Omit PAN_CPU to re-enable the WebGPU allocation and write assertions.

## Limits and next checks

The recording is the general reuse boundary. A recolor or a single changing
path inside a solid run can currently invalidate the run. The series path
retains finer-grained sample updates. Separate geometry from frequently
changing paint where this shows up in live animations. Avoid a second
document graph.

The [emoji qualification check](renderer-qualification.md) verifies source-in
and soft light inside the isolated groups emitted by the bundled Noto font.
Other than these pairs, source-over, destination-in and destination-out,
unsupported blend operations still use source-over. Gradient ramps approximate interpolation with 1,024 samples.
Very large blurs use a wider sampling interval. Intermediate effect textures
span a target, and 4× color plus Stencil8 requests 20 bytes
per pixel before resolve. A bounded effect
region and edge-only coverage are priorities for dense high-DPI scenes.
The screenshots do not establish parity for arbitrary SVG, color fonts,
all zoom factors, transient gesture frames or native presentation.
