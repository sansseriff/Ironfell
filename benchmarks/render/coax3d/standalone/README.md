# An isolated live coax viewer

The previous direct path still ran the Bevy main world. This experiment
replaces the worker, then starts from a blank page as an independent check.
The implementation is intentionally specific to the animated cutaway.

## Interactive view · 19 December 2026

The worker now starts with an Iron document, Inter and a viewport. No pixels,
camera matrix, shader source or mesh IDs come from the editor. The old GPU
readback and its setup API have been removed. The shared recording, geometry
cache, coverage shader and GPU mesh renderer live in src/vector. Bevy owns
the ECS adapter in display_list.rs. The isolated crate still rejects any
Bevy dependency in its build tree. It uses the document camera aspect
(1000 × 330 for Coax), pose, FOV and near plane. The fitted target caps
its longer side at 4096 texels. The two lights are fixed.

### Try it in the development editor

Build the viewer from the repository root before opening the normal WebGPU editor.

```sh
RUSTFLAGS="-Ctarget-feature=+simd128" cargo build --locked --profile wasm-bench -p coax_viewer --target wasm32-unknown-unknown
wasm-bindgen --web --out-dir .agents/coax-viewer target/wasm32-unknown-unknown/wasm-bench/coax_viewer.wasm
```

With the Coax document open, run `window.view = await __iron.retained()`
in the browser console. The canvas takes over the window and the host's
frame loop stops. Drag a title to move it, drag the cutaway to orbit,
shift-drag to pan and wheel to zoom at the cursor. Cmd/Ctrl-Z undoes,
Shift adds redo. Escape cancels a drag or leaves the session without
applying changes. Cmd/Ctrl-Enter returns edits as one undoable Iron
transaction guarded by the original instance and version. The console
also exposes `view.inspect()`, `view.edit(xml)`, `view.save()`,
`view.apply()` and `view.close()`.

This is a development editing session on a snapshot. The paused Iron
worker and Svelte shell remain resident. Inspector and panel subscriptions
do not follow the draft. The standalone measurements use an isolated page
with no Iron app loaded. Bounds picking, direct 2D movement, a single
axis-aligned 3D embed, Inter outlines, vector plots and simple nested 2D
embeds cover this fixture. Missing features include precise path picking,
3D object picking, rotated or multiple camera embeds, raster assets,
color glyphs and isolated group opacity. The forward path supports indexed
meshes and cylinders with a 1024 draw limit. Use only trusted Coax-style
documents with synchronous code models. This is not a default editor mode.

### Measurements

Two Chrome launches with opposite window order, 18 windows, 1960 ticks,
1.8 seconds each. Mean per-window results on M5 WebGPU, 60 Hz. Every
window includes live Coax animation. Actions are injected once per worker
tick to exclude input transport. Counts include all Chrome processes.
The bytes field covers the forward renderer alone. Worker time includes
the input operation and synchronous waits, summed CPU may exceed elapsed time.

| Mode | Work during animation | Million instructions | Worker ms | Chrome CPU ms |
|---|---|---:|---:|---:|
| 4 | Animation alone | 7.38 | 1.34 | 3.68 |
| 5 | Fractional pan | 12.41 | 1.70 | 4.68 |
| 6 | Camera orbit | 7.30 | 1.36 | 3.88 |
| 7 | Cursor zoom | 13.15 | 1.97 | 5.53 |
| 8 | Drag title | 12.68 | 1.82 | 4.64 |
| 9 | Pick title and cancel | 7.32 | 1.08 | 2.97 |
| 10 | Resize surface | 16.25 | 2.01 | 7.28 |
| 11 | Parse and commit a title position edit | 26.23 | 3.97 | 6.79 |

The first drag pilot projected 145 leaves every tick, taking 39.31 million
instructions and 6.08 ms CPU. The graph now supplies root leaf transform
changes directly. Both final drag windows repainted every tick with zero
full projections. Clip, group and shape changes still use full projection
and retain unchanged recordings by occurrence. Panning still submits all
the 2D draws. The selection control repeatedly picks the same title,
so its highlight is warm. Timing variability exceeds some differences.
Use the counts to locate work, especially the document transaction and
surface allocation. Treat the pilot comparison as directional.

### Editor and shading checks

The [raw results](../../results/interactive.jsonl) contain the pilot,
forward and reverse runs, three editor launches and pinned comparisons
in that order. The pilot predates the transform optimization and resize
and XML controls. Each editor launch measured the stock app first and
then the fullscreen view at 1500 × 900, with six seconds of warm-up
before each 1.8 s window. The original host recorded zero frames in all
three retained windows, with 328 presentations by the replacement.
Median instructions were 25.93 M stock and 9.66 M fullscreen. Median
Chrome CPU was 8.31 and 5.33 ms. Paired reductions were 63.1% and 36.8%.
Fullscreen covers a larger area and loses panel interaction. Execution
order, active services and shading differ. No causal attribution to Bevy
alone or 50% editor CPU win follows from this result.

The isolated build is 11,553,876 bytes before compression. At each of
three pinned times the maximum absolute channel error against the old
direct-forward crop was one 8-bit step. Compare stock separately. For
the 0.15 pose, the camera interior from (41,135) up to (960,463) exclusive measured mean
absolute RGB errors 2.97, 3.02 and 2.75 in 8-bit units. 16,924 of 301,432
pixels exceeded 12 in at least one channel. The shader has two direct
lights, an approximate shoulder and constant ambient. It lacks the stock
filmic LUT, texture materials, shadow and indirect lighting paths. Keep
Bevy as the reference for those capabilities. Evaluate lights, roughness,
normal maps and exposure independently with fixed cameras before choosing
a production 3D stack.

For the short checks run the following after the viewer build. Set BASE,
COAX_FIXTURE and CHECK as in run.sh. CHECK points to the private directory
with the three pinned documents and reference PNGs, including a trailing
slash. Omit CHECK for the editor test to skip its additional image pair.

```sh
cc -O2 benchmarks/render/coax3d/standalone/counters.c -o /tmp/coax-counter
export COUNTERS=/tmp/coax-counter
driver=.claude/skills/run-iron
PIXELS=1 bun "$driver/coax-viewer.mjs"
INTERACTIVE=1 bun "$driver/coax-viewer.mjs"
REVERSE=1 INTERACTIVE=1 bun "$driver/coax-viewer.mjs"
bun "$driver/coax-edit.mjs"
```

## Historical frozen-surround results · 19 December 2026

52 windows, 5,674 ticks on an M5, headless Chrome 158.0.8127.37, Metal
WebGPU. The standalone Wasm was 9,163,307 bytes. The instrumented app was
101,769,525 bytes. These are uncompressed benchmark builds with very
different feature sets. Their size difference is not an estimate of
Bevy's binary size.

| Path | Million instructions | Million cycles | Worker ms | Chrome CPU ms |
|---|---:|---:|---:|---:|
| Stock | 26.50 | 18.41 | 3.17 | 7.89 |
| Live forward in Bevy | 28.25 | 20.70 | 3.32 | 8.91 |
| Direct with main schedules | 14.96 | 13.27 | 2.98 | 7.61 |
| Bridge, fixed position in sequence | 22.16 | 17.27 | 2.88 | 9.35 |
| Worker replaced on editor page | 9.01 | 5.93 | 1.51 | 5.28 |
| Clean viewer | 7.84 | 4.67 | 1.34 | 3.96 |
| Graph only | 3.67 | 1.70 | 0.98 | 1.55 |
| Graph and offscreen | 4.95 | 2.67 | 1.05 | 2.26 |
| Static draw and present | 4.77 | 2.86 | 0.16 | 2.63 |
| Empty tick | 0.49 | 0.35 | 0.006 | 0.30 |

Stock to direct removed 43.6% of instructions at the paired median
while Chrome CPU improved only 0.3%. Similar time concealed a very
different amount of work. The closest comparison for the remaining
host cost is **direct to replacement**. Both animate and present only the
forward viewer on the editor page. Retired instructions fell another
39.7%, worker elapsed 49.6% and aggregate CPU 30.7%. That includes
eliminating editor synchronization and services along with Bevy.

Stock to replacement saved 66.0% of instructions, 52.6% of worker time
and 33.0% of CPU (13.8–38.5%). Stock to clean viewer saved 70.5% of
instructions and 50.04% of CPU (36.3–54.5%). Two of four pairs crossed
50%. Neither comparison demonstrates the goal for the full editor.
A substantial residual cost lies in presenting. Even with a static scene,
the clean page used 2.63 ms CPU. The clean viewer's GPU process alone
used 1.79 ms CPU. These include browser overhead outside Rust.

All three pinned viewer images matched exactly. The animated windows
verify one model request and answer, three early changed nodes, eleven
late changed nodes, four patched pulse objects in the new worker and 640
bytes of changed GPU object data per tick, within sampling boundaries.

[Windows](../../results/standalone.jsonl) · [Image checks](../../results/standalone-pixels.json) ·
[Shifted control](../../results/standalone-shift.json)

### Timing confound

In the four main launches, the first bridge window consistently showed
more instructions than direct. In a fifth launch we held direct for six
more seconds by adding three 1.8 s windows and one 0.6 s gap. The very
first hold window rose from 14.90 to 22.85 million instructions with
**no path change**. The browser process alone rose from 0.01 to 2.73
million, and patched objects remained zero. Direct fell to 13.56 million
in the third hold. Bridge then measured 17.26 and 13.22 million in
successive windows, each with 436 patches in 109 ticks. Replacement
measured 9.11 million. This exposes an order effect. It does not identify
the browser task. Do not attribute the original spike or the full
bridge-to-replacement difference to ECS work. Even the direct comparison
includes the loss of editor services. The four main launches remain in
the aggregate. The shifted run is separate.

## What runs

* **Stock** is Iron with the ordinary Bevy render path and probe counters.
* **Live** replaces the embedded 3D pass with the forward shader but keeps
  Bevy extraction, render schedules and the editor compositor.
* **Hosted** and **bare** cycle the same 60 prerecorded frames. Both skip
  the main world. Only hosted runs the render sub-app.
* **Direct** resumes the real clock, query worker and editor schedules.
  It walks Bevy mesh entities and presents the viewer only. **Bridge**
  detaches the 11 mesh representations after initialization and patches
  the four moving objects from settled document changes. It retains the
  main schedules, document synchronization and editor services.
* **Replacement** terminates the original engine worker and waits for its
  close event. It replaces the canvas and starts the small viewer on the
  same page. The original Svelte shell stays visible but no longer has a
  working editor backend. The test checks for a restarted engine worker.
* **Viewer** launches a fresh Chrome instance with an isolated canvas.
  Cargo's locked normal and build dependency tree must have no Bevy crate.
  The harness checks the Wasm for Bevy ECS/render markers and requires
  exactly one Wasm response, the viewer module. No original editor runtime
  or Bevy device initialization takes place in this process.

The last two paths instantiate a new wgpu device and run the real
iron_document store, clock, model requests, JavaScript code worker and
answer publication. They resolve seven indexed meshes from mesh.geometry
and construct the four 24-sided pulse cylinders. The WebGPU renderer uses
the shared forward Rust source and WGSL, retained buffers, reverse depth,
an explicit composite pass and a presentation pass. The 1600 × 1000
canvas presents the same 960 × 714 crop and 1000 × 330 3D image at DPR 1.

**Historical inputs at 5102a06b.** A private setup run supplied the 11 stable IDs in draw
order, light and camera constants, viewport, conversion shader and cached
2D surround. There are no captured mesh buffers, instance values or model
answers in the seed. That build did not handle arbitrary topology changes,
editing, selection, panel rendering, dynamic 2D, shader changes, shadows,
full PBR or asset loading. This is a steady-state viewer test. It does not
establish that a full editor with all these features can be equally cheap.

## Verification

Run from the repository root with the run-iron dependencies and Chrome on
Apple Silicon. Start Vite separately with `bun run dev --port 5379 --strictPort`.
Set COAX_FIXTURE to the private animated coax JSON and run

```sh
BASE=http://localhost:5379/Ironfell/ benchmarks/render/coax3d/standalone/run.sh
```

Only aggregate data should leave the private directory. The image check
pins the signal query to 0.15, 0.73 and 0.31 through document edits,
saves each pinned document and compares screenshots of the entire viewer
crop. Hide the Svelte controls on the reference for this comparison.
The three images must be distinct and each must match the corresponding
direct-forward reference within one 8-bit step per channel. This test covers the experimental
shader. Stock Bevy PBR is a separate baseline.

For a local audit of the archived data without the fixture run

```sh
python3 benchmarks/render/coax3d/standalone/audit.py
python3 benchmarks/render/coax3d/standalone/check.py benchmarks/render/results/standalone.jsonl
cargo tree --locked -p coax_viewer -e normal,build --target wasm32-unknown-unknown
```

The earlier [instrumented trace](../../results/lifecycle-flame.json)
contains 540.81 dispatched system bodies per stock tick and 203.82 per
direct tick. Count children of schedule spans, excluding condition checks
and deferred commands. Direct retained 70 Iron calls plus 133.82 Bevy
calls including 34.68 gizmo, 21 asset, 14 light and 11 PBR calls. These
are calls, including quick exits and nested drivers. They do not imply a
proportional CPU cost. The new worker has no Bevy scheduler to dispatch.

## Measurement boundaries

Four pairs of Chrome launches, 1.8 s per window. Alternate the clean page
and editor launch order, and reverse the middle controls on even passes.
Within Iron the surface handoff and worker termination are one-way, so
order remains fixed. Allow eight seconds after installing the standalone
viewer before recording performance. An earlier pilot with shorter warmup
showed higher instruction counts in the first standalone window. Average
the two viewer windows per launch before computing medians. Report the
median of paired percentage reductions independently of the medians of
raw time. Include all launches.

Chrome process CPU comes from CDP SystemInfo. The macOS helper reads
ri_instructions and ri_cycles for those same PIDs at both ends. Subtract
by PID then divide by worker ticks. Check process identities, counter
monotonicity, 55–65 ticks/s, model activity, draw submissions and changed
bytes. Endpoint calls are sequential and can straddle a tick. Counts
include browser, renderer, GPU-process CPU threads, utility processes
and any concurrent JIT or garbage collection. They are not GPU shader
instructions. Worker elapsed time includes waiting for the model worker.
The original worker measures WorkerApp::frame while the viewer wraps its
Wasm tick. Use process CPU and instruction counts for the broader comparison.

The clean-page controls keep the same worker alive. Idle only ticks.
Graph resolves the model and patches CPU records. Offscreen adds the 3D
pass. Static draws and presents the same scene without model updates.
Viewer combines live updates, drawing, composition and presentation.
These are separate windows. The costs need not add linearly.
