# Where the replay gain went

## Findings · 19 December 2026

Keep Bevy. The bridge is a useful correctness control. Removing mesh
maintenance alone did not reliably reduce CPU on this document.

| Path | Worker elapsed ms | Summed Chrome CPU ms | GPU process CPU ms |
|---|---:|---:|---:|
| Stock | 2.96 | 7.97 | 2.05 |
| Live forward inside Bevy | 3.63 | 9.23 | 2.40 |
| Live forward direct | 2.91 | 7.27 | 2.45 |
| Live direct from graph | 2.99 | 7.37 | 2.59 |
| Hosted replay | 2.88 | 8.02 | 3.34 |
| Bare replay | 0.22 | 5.28 | 2.76 |

**Worker accounting.** The paired median saving was 2.65 ms replaying
and 0.69 ms live. For an additive breakdown, take means over the four
launches. The 1.970 ms gap splits into 1.344 ms less extraction and
render time available to remove live, 0.572 ms more PreUpdate and
PostUpdate on the direct path, and 0.054 ms elsewhere. These first two
terms had the same sign in every launch. Forward encoding and submission
contributed under 0.01 ms to the mean gap.

**Execution speed matters.** In separate windows the same arithmetic loop
took 0.150 ms live, 0.285 hosted replay and 0.255 direct live. In units
of that loop, extraction plus render cost about nine iterations both live
and replay. This supports a change in effective execution speed. We did
not measure core residency or clock rate. Even alternating the sub-app
on successive live frames gave 2.90 vs 2.35 ms *before* the current
decision. Timing a stage in isolation cannot predict the net saving.
There was one answer publication, three early nodes and eleven late nodes
per animated tick on both paths. The executor trace shows the increases
spread across advance, ask_queries and both sync_document calls.

**Process CPU.** This run did recover a paired median 1.78 ms live versus
2.70 ms in replay, unlike the earlier near-zero live result. The hosted
forward baseline itself was expensive. Against stock, direct saved
between −0.77 and +1.43 ms CPU across launches. Host order, different
presentation coverage and variable execution speed limit causal inference.
The 50% target remains unmet. Bare idle, empty submit, camera, composite
offscreen, cached present and full took 0.88, 1.35, 1.72, 1.86, 4.12
and 5.28 ms CPU. Presentation carries substantial work outside the worker.
Direct with active graph and no GPU took 3.61 ms CPU.

**Live controls.** Recorded direct cost 2.95 ms worker vs 2.91 live.
Advance plus ask_queries cost 0.98 ms, both syncs 0.47 ms including
0.066 ms late materialization. Capture cost 0.055 ms. Removing those
mesh components produced four updates and 640 bytes per tick with zero
recaptures. The paired CPU saving was −0.175 ms, positive in one launch.
Three distinct pinned viewer PNGs matched the direct ECS reference exactly
in two launches. An initial comparison without forcing and settling both
paths failed. These comparisons cover the forward shader only.

**Invalidation trap.** Paused direct took 4.09 ms worker, including
3.12 ms recording 2D display lists. With motion advance suppressed, the
embed remains live. sync_view_images increments its version. With no
document changes, render_document_layer takes the embedded-view branch
and loses document-based home filtering. Suppressing display-list work
in the frozen control reduced worker time to 1.34 ms but total CPU stayed
near 7.2 ms. Ordinary animation took 0.13 ms in display lists, so this
control artifact cannot explain the ordinary live gap. Next check whether
a real texture-only update can invalidate just the composite while keeping
every panel, picking and the stock shader intact.

[Window data](../results/lifecycle.jsonl) · [Trace](../results/lifecycle-flame.json) ·
[Pixel controls](../results/lifecycle-pixels.jsonl)

## Scope and controls

M5, Chrome headless with Metal WebGPU, DPR 1, 1600 × 1000, 1000 × 330
embedded target, about 60 ticks/s. The same private animated coax document
and wasm hash are checked across four independent browser launches. Each
launch takes 28 windows of 1.2 s. The intermediate controls reverse on
launches two and four. The surface changes ownership only once, so host
order is fixed. Aggregate duplicate windows within a launch first. Report
the median of the four paired differences for savings.

* Stock uses Bevy throughout. Live uses the experimental forward pass and
  Bevy extraction, render scheduling and composition. Direct uses the
  same forward shader but presents only the viewer. Hosted and bare are
  their replay equivalents, cycling 60 frames before editor schedules.
* Recorded keeps normal editor and document work but reads the prerecorded
  scene. Paused additionally skips motion advance. Frozen also skips
  recording 2D display lists. Both leave the previous liveness marks in
  place and force drawing. These isolate work on a fixed scene. Neither
  represents normal idle behavior. No GPU keeps the editor running
  without the forward submission or presentation.
* Alternate omits the render sub-app every other tick after submitting
  the offscreen pass. This halves presentation cadence. The skip and keep
  timers end **before** the decision and expose carryover between ticks.
  Render-stage means use only calls where the sub-app ran.
* Calibrate runs the same 60,000 dependent xorshift iterations before
  each worker frame in separate windows. Its elapsed time is outside the
  frame timer and inside browser process CPU. It measures sensitivity to
  execution conditions. It cannot identify physical cores, frequency,
  descheduling or cache behavior individually.
* Bridge captures geometry and fixed camera, light and material properties
  once. It removes mesh, material, color and transform components while
  retaining the document identity entities. Reconciliation patches the
  four pulse matrices and colors by expanded node ID. Topology, finish,
  camera and visibility edits are outside the test. No picking guarantee.
* Process CPU sums Chrome process counters from CDP. It includes renderer
  threads, the GPU process and browser work. Worker timings are elapsed
  time. Neither measures GPU execution. Nested stage timings overlap.

## Reproduce

Use a spare Vite port and the run-iron build script from the repo root.
Set COAX_FIXTURE to a local copy of the same coax fixture. Keep it private.

```sh
export BASE=http://localhost:5379/Ironfell/ PROBE3D=1 MS=1200
PROFILE=wasm-bench BACKENDS=webgpu EXTRA_FEATURES=coax-probe .claude/skills/run-iron/build.sh
# In a separate terminal run bun run dev --port 5379 --strictPort
for reverse in '' 1 '' 1; do
  LIFECYCLE=time REVERSE="$reverse" bun .claude/skills/run-iron/coax-cpu.mjs
done > /tmp/lifecycle.jsonl
python3 benchmarks/render/coax3d/check_lifecycle.py /tmp/lifecycle.jsonl
LIFECYCLE=pixels bun .claude/skills/run-iron/coax-cpu.mjs
python3 benchmarks/render/coax3d/differential.py benchmarks/render/results/lifecycle-flame.json > /tmp/differential.html
```

The flame trace is a separate diagnostic build from the pre-control
revision 84587da8 using the lifecycle instrumenter. It includes executor
timing overhead. To recapture from a committed checkout use a fresh
disposable archive and restore the ordinary build afterwards.

```sh
out=$(mktemp -d)
python3 benchmarks/render/frame/instrument.py "$out" --lifecycle
(
  export CARGO_TARGET_DIR="$PWD/target" RUSTFLAGS="-Ctarget-feature=+simd128"
  cd "$out/app"
  cargo build --offline --profile wasm-bench --no-default-features --features webgpu,coax-probe --target wasm32-unknown-unknown
  wasm-bindgen --out-dir "$out/bind" --web "$CARGO_TARGET_DIR/wasm32-unknown-unknown/wasm-bench/ironfell.wasm"
)
cp -R "$out/bind/" src-ui/wasm/webgpu/
LIFECYCLE=flame MS=2200 bun .claude/skills/run-iron/coax-cpu.mjs > /tmp/flame.json
PROFILE=wasm-bench BACKENDS=webgpu .claude/skills/run-iron/build.sh
```
