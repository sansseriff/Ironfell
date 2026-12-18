# Retained WebGPU scientific traces inside Bevy · 18 December 2026

[Window data and image metrics](../results/gpu_plot.json) · [Previous surface comparison](../plot/README.md)

## What ran

The [same driver](../../../.claude/skills/run-iron/plot.mjs) opens the private
coax project, leaves the 3D view running and adds the chart with document
transactions. All three 1.5 px traces translate independently by fractional
amounts. A cursor crosses the plot. Tick labels, grid, background and editor
overlay stay in Vello. The stock path in the instrumented build is `base`.

[Probe](plot.rs) · [Shader](lines.wgsl) · [Archive patch](patch.py)

* **gpu** takes the ordered chart suffix out of Vello. Three XY arrays
  stay in one storage buffer. Each frame writes 16 bytes of translations.
  A single render pass draws three batches of instanced segment quads
  into a 960 × 192 RGBA8 texture. Each trace has a channel. Maximum
  coverage prevents repeated blending where neighboring segments meet.
  The existing camera composition pass blends A, the zero line, B, C
  and the cursor in order in encoded premultiplied space. Both passes
  share Bevy's command encoder. A cursor move alone reuses coverage.
* **stream** modifies 128 consecutive Y values in B using a sine bump
  driven by cursor position. Vello receives an updated path. **delta**
  uses the same formula and writes just those XY pairs. **upload**
  repacks and writes all of B. Both redraw all segments. The synthetic
  input arrives after document evaluation, so this measures rendering
  from known changes. There is no live ingestion or per-tick parsing.
  The six-point replacement is a separate real document edit.
* This one-view probe recognizes the fixture by signal dependencies and
  painter order. It assumes fixed colors, unit scale, translations in
  the recorded commands, at most 16,384 points per series and a static
  surround. It bypasses its atlas references like the previous resident
  experiment. The timing difference includes that reuse. The capacity
  is a buffer allocation limit. No sample count selects a renderer.
  Path equality can scan samples. The measured display-list cost still
  includes Iron's existing path work and checking graph dependencies.

## Measurements

Apple M5, headless Chrome 158, Metal WebGPU, optimized SIMD Wasm, DPR 1,
960 × 714 viewer. Each density has two fresh launches with reversed
orders and four warmed 1.5 s windows per mode. The cursor control has
two windows per mode. Medians are per worker frame. Chrome CPU sums
process CPU deltas, including the GPU service. Worker elapsed and worker
p95 overlap those costs. Neither measures display refresh rate.

| Samples per trace | Input and rendering | Chrome CPU ms | GPU service CPU ms | Worker ms | Worker p95 ms | Vector encode ms |
|---:|---|---:|---:|---:|---:|---:|
| 2,048 | Motion, Vello | 9.28 | 1.97 | 4.26 | 5.13 | 1.12 |
| 2,048 | Motion, GPU | 7.61 | 1.72 | 3.18 | 4.00 | 0 |
| 2,048 | Stream, Vello | 7.93 | 1.83 | 4.18 | 4.89 | 1.17 |
| 2,048 | Stream, GPU delta | 7.29 | 1.79 | 3.26 | 4.09 | 0 |
| 2,048 | Stream, GPU upload | 7.66 | 1.77 | 3.27 | 4.08 | 0 |
| 16,384 | Motion, Vello | 10.87 | 1.56 | 7.32 | 7.63 | 4.81 |
| 16,384 | Motion, GPU | 7.15 | 1.76 | 3.56 | 4.22 | 0 |
| 16,384 | Stream, Vello | 10.47 | 1.60 | 7.39 | 7.75 | 4.79 |
| 16,384 | Stream, GPU delta | 7.03 | 1.63 | 3.55 | 4.14 | 0 |
| 16,384 | Stream, GPU upload | 7.31 | 1.64 | 3.58 | 4.24 | 0 |
| 16,384 | Cursor, Vello | 8.12 | 2.04 | 3.60 | 4.36 | 0.12 |
| 16,384 | Cursor, GPU | 7.88 | 1.65 | 3.46 | 4.32 | 0 |

**Dense motion saved 34% total CPU and 51% worker elapsed.** All four
dense motion and all four delta windows beat their respective Vello
windows on both measures. The 50% total CPU target remains open. Small
cases and cursor-only windows overlap. CPU varies enough that even
the small Vello streaming control timed faster than simple motion.
Do not infer a crossover point from these two sizes.

Steady motion wrote zero sample bytes. An update of B wrote 1,024
bytes instead of 131,072 at high density. The worker difference between
these upload strategies was only 0.03 ms. Skipping repeated vector
encoding dominated. Display-list work actually rose from 0.29 to
0.51 ms on dense motion. The cursor-only control wrote the uniform
and skipped the coverage pass.

**GPU cost rose.** In separate dense timestamp windows the median view
span grew from 1.97 to 2.36 ms for both motion and streaming (2.29 ms
with full uploads). Coverage alone spanned about 1.77 ms, overlapping
other passes. The span encloses mesh preprocessing through final
upscaling in submissions containing camera composition. Empty bin
unpacking had missing or stale timestamps and is excluded. Pass times
overlap on Metal and timestamps have about 66 µs granularity. These
measurements exclude browser presentation. M2, high DPR and 5K remain
untested.

## Quality and decision

Across two densities and seven poses each, the two GPU upload strategies
produced identical plot pixels. Compared to Vello, the 28 motion and
stream comparisons had 42–81 pixels per image differing by more than
16 levels in any RGB channel. Peak error reached 93/255. Up to 21 of
the >16 pixels were near crossings, estimated by finding two trace
colors within a 5 × 5 neighborhood in the reference. Outside the plot,
differences were at most one level, excluding the floating settings
indicator. The checks include a paused cursor change, pointer selection
and a six-point path replacement (one 48-byte upload). A separate path
crossed both horizontal viewport boundaries. The colored rows matched
at x=1 and x=959. Arbitrary nested clip paths remain untested.

Keep Vello for general content and as the quality reference. The
distance ramp and round segment ends approximate analytic stroke
coverage. They do not give pixel parity. Keep exploring a specialized
series primitive inside Bevy. Next, drive a stable sample resource
directly from a typed component output with a data revision, changed
ranges and independent transform. Verify the producer can avoid
building a path on motion. Compare coverage and GPU cost on steep
joins, discontinuities and high-DPR views before adopting it. Require
original sample indices for picking. Keep the fixture recognizer,
fixed palette and global state confined to this experiment.

## Reproduce

Use the [previous prerequisites](../plot/README.md#reproduce) and private
fixture. With Vite serving the stock WebGPU build on port 5379, run

```sh
bash benchmarks/render/gpu_plot/run.sh
PROFILE=wasm-bench BACKENDS=webgpu .claude/skills/run-iron/build.sh
```

The runner patches a disposable archive, temporarily replaces served
Wasm, restores it on exit and prints the private output directory.
The second command restores Cargo's output. Keep screenshots local.
[Validation](check.py) produces the shareable JSON. The seven counters
in builds are geometry replacements, sample writes, sample bytes,
coverage passes, uniform writes, composites and stream ticks.
