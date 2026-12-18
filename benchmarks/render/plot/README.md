# Scientific plotting with a live 3D view · 18 December 2026

[Window data](../results/plot.json) · [preceding composition experiment](../frame/split.md)

## Workload

The driver edits a disposable copy of the private coax project through
Iron transactions. It adds a chart with labeled axes, tick marks, an
opaque background, three sampled oscillations and a pink time cursor.
A static reference line sits above the first trace and below the other
two. This makes a reordering error visible at crossings. The original
3D camera and model continue running. The chart uses synthetic data,
not the cable's physical output.

The driver generates each polyline once. Three different frequency
bindings translate the traces horizontally. A fourth moves the cursor.
All read the same clock through a signal port. The cursor-only scenario
holds the traces still. The pixel scenario uses the same rounded positions
for **all** implementations, including the reference. It does not replace
smooth motion with snapped motion in the comparison. A separate edit
replaces the second trace's actual path with six points. These timings
cover moving sampled paths, not sustained streaming, resampling, a
million-point dataset or the standard library's plot layout kernel.

## Experiment

Same M5, headless Chrome 158, WebGPU, optimized Wasm, DPR 1 and 960 × 714
viewer as the mixed profile. Two browser launches reverse scene and
implementation order. At 2,048 samples per trace each mode has four
1.7 s windows per scenario. Two more launches compare two modes at 16,384
samples per trace in ABBA and BAAB order. A separate stock build supplies an image
reference and a timing sanity check. Compare modes within the probe.
Elapsed worker time includes waits. Chrome CPU sums process CPU across
cores per rendered frame. The two metrics overlap. Each reported number
is a median of window means or of window p95s.

| Mode | What changes |
|---|---|
| base | Current recording, raster policy and camera surround. The dormant probe resources remain allocated. |
| shared | The ordered plot foreground renders into one cropped surface. A cursor change re-encodes every trace on that surface. |
| bands | Five independent surfaces in painter order. Each foreground recording has its own validity. |
| shift | Keep fractional coverage in Vello. Translate by the integer part in the compositor. Reuse equal normalized recordings. |
| resident | Same placement handling. Skip raster atlas references on the static parent so the existing camera surround can reuse pixels. |

The diagnostic build preallocates five RGBA8 surfaces per 2D panel.
For the measured panel they are 960 × 192 each, 3.52 MiB combined before
driver overhead. All modes pay this allocation. Editor feedback retains
its own target. Surface ownership uses the panel entity and slot. Each
changed band wakes its parent. For this fixed layout the probe recognizes
the five-command-group suffix by order and the x bindings' transitive
reads of a signal. It assumes unit scale, fixed chart bounds, a single
visible panel and a camera eligible for surround composition. It does
not implement general surface planning, lifecycle, arbitrary effects,
clipping or cross-panel sharing.

The first translation prototype could leave an old position on screen
after pausing the camera. All recordings compared equal and the main
world skipped redraw. The final probe compares desired and last-composed
offsets both at the outer redraw decision and inside target preparation.
The compositor receives five offsets via a small uniform. It blends in
Vello's premultiplied encoded color space before presentation.

## Results and decision

Keep the current general renderer. Preserve the dependency information for
placement and composition. Limit the next optimization to dense traces
that can reuse coverage across placements. Avoid assigning a surface to
every independently changing object by default.

Each pair below compares base with resident. Values are milliseconds per
frame. The two browser launches for each density are pooled by mode.

| Samples per trace | Motion | Chrome CPU | Worker | Worker p95 | Vector encoding |
|---:|---|---:|---:|---:|---:|
| 2,048 | Fractional | 8.39 → 8.12 | 4.24 → 4.16 | 4.92 → 4.80 | 1.13 → 1.04 |
| 2,048 | Cursor only | 7.34 → 7.65 | 3.38 → 3.36 | 4.13 → 4.75 | 0.13 → 0.01 |
| 2,048 | Whole pixels | 8.00 → 8.33 | 4.27 → 3.29 | 5.20 → 4.18 | 1.15 → 0 |
| 16,384 | Fractional | 11.30 → 11.49 | 7.62 → 7.68 | 8.15 → 8.24 | 4.90 → 4.69 |
| 16,384 | Cursor only | 7.60 → 8.15 | 3.40 → 3.65 | 4.20 → 4.37 | 0.12 → 0.01 |
| 16,384 | Whole pixels | 10.84 → 7.28 | 7.51 → 3.60 | 8.09 → 4.58 | 4.85 → 0 |

- **Whole pixels.** All five recordings remained reusable through the
  timing windows. For dense traces all four resident Chrome CPU windows
  (7.11–7.99) beat all base windows (10.37–11.38). Worker time fell 52%
  and total CPU 33%. The 50% total CPU goal remains open.
- **Fractional motion.** Phase changes rebuilt all three traces and the
  cursor. Five independent surfaces alone raised median Chrome CPU from
  8.39 to 10.09 at 2,048 samples. Extra passes and submissions are
  plausible contributors. This test does not isolate them.
- **Cursor only.** Separate surfaces isolated the cursor. The existing
  raster planner was already cheap for this case. Sharing one foreground
  with the traces raised vector encoding from 0.13 to 1.07 at 2,048
  samples. At 16,384, resident still rebuilt normalized recordings for
  comparison. Its display-list time was 0.45 vs 0.09 in base. A production
  placement path should avoid traversing unchanged geometry.

The stock sanity run at 2,048 samples used two windows per scenario.
Worker means were 4.35, 3.36 and 4.03 for fractional, cursor and pixel
motion. Launch noise makes small differences inconclusive. No M2 or
high-DPI measurement was made.

## Correctness

The [checker](check.py) validated 90 windows (9,212 timed frames),
15 pairs showing concurrent camera and chart motion, and 42 settled RGB
comparisons. At 2,048 samples the reference was stock. At 16,384 it was
the probe's base mode. The base matched stock exactly in all seven small
cases. A 6 × 6 region over the floating settings button's focus indicator
is excluded and counted separately. Elsewhere, up to 5,090 pixels differed
per comparison by at most two channel levels, consistent with extra
premultiplied RGBA8 rounding. The probe is not bit-exact.

The checks cover fractional poses, a cursor-only change with the camera
asleep, two whole-pixel poses, pointer selection of the cursor, and a
path replacement. Selection was verified through the editor. Automated
movement uses bindings and transactions. Pointer drag latency was not
measured. Replacing trace B rebuilt only its surface in the independent
modes. The final paused translation composited without rebuilding any
foreground surface. These checks do not establish correctness for arbitrary
documents or every transient frame.

**Next check.** Use the same chart to test a retained sample buffer and
GPU transform for smooth motion and incremental data updates. Preserve
the current Vello output as the quality reference, including fractional
coverage, clipping and line joins. Keep the ordinary path for cursor-only
changes unless end-to-end measurements improve.

## Reproduce

Use the [mixed profile prerequisites](../frame/README.md#reproduce), the
same private COAX_FIXTURE and a dedicated clean checkout serving the
stock wasm-bench WebGPU build on port 5379. Run from the project root.

```sh
bash benchmarks/render/plot/run.sh
PROFILE=wasm-bench BACKENDS=webgpu .claude/skills/run-iron/build.sh
```

The [patcher](patch.py) modifies a fresh archive. The runner temporarily
replaces served Wasm and restores it on exit. The final build restores
Cargo's shared output too. Keep raw images, fixture and logs local. The
JSON stores counters, hashes and comparison summaries. The six build
counts are trace A, reference, trace B, trace C, cursor and camera
composition, with the shared target in slot zero when applicable.
Capture names A and B are the two small sweeps. Dense and reverse are
the two larger sweeps. The reverse sweep was recorded after the stock
check during development. The script groups both instrumented sweeps
before restoring stock.
