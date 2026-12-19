# Retained scientific series · 18 December 2026

[Measurements](../results/series.json) · [Previous GPU probe](../gpu_plot/README.md)

## Question

How much does Iron save by retaining samples before it records vector
paths? The previous GPU path still read recorded commands, compared
geometry and rediscovered the chart by inspecting dependencies. This
experiment changes the input boundary while holding GPU drawing constant.

## Design

The [producer](../../../.claude/skills/run-iron/plot.mjs) publishes three
ordered XY arrays and five document identities once. The identities
correspond to A, the zero line, B, C and the cursor. The Rust
[series](series.rs) owns full-precision samples, a revision and a pending
index range. Newer revisions replace an array or overwrite a range.
Several pending writes would upload their enclosing interval. On the
render side, the bridge reads four resolved translations directly.
It skips recording those five nodes. A moving trace invalidates coverage.
A cursor, color, visibility or horizontal clip change updates composition.
The test uses one 48-byte uniform for all these parameters. Changed
samples upload as XY float32 pairs. Picking uses binary search on source
X after undoing translation, preserving original sample indices.

The [archive patch](patch.py) extends the same Bevy and wgpu harness.
Both GPU modes draw three batches of segment quads into the same kind
of coverage texture and composite in painter order. Each supports up
to 65,536 points per series. The allocation limit does not choose a
backend. A graph-driven synthetic input modifies 128 contiguous samples
in B for the streaming comparison. All measurements keep the 3D camera
and model running.

This is a benchmark contract. A test command supplies arrays and IDs
over JSON before timing. Iron handles real document edits and reactive
placement. There is no new serialized facet, production code-model
transport or modification to std:plot. The matched runs retain dense
paths for switching to Vello. A separate control creates only tiny
two-point placeholders for node identity. It never generates dense path
strings. The experiment prices steady-state rendering, excluding initial
publication, parsing, allocation, ingestion and first upload.

## Results

Apple M5, Chrome 158 headless, WebGPU on Metal, SIMD Wasm, 960 × 714 CSS
viewer. Medians in ms per frame. Four warmed 1.5 s windows per main
condition from two browser launches with reversed order. Two windows
each for the placeholder and 2× controls, 1 s for 2×. Chrome CPU sums
all process deltas including GPU service CPU. The worker and display
list are overlapping elapsed times. The worker p95 column is the median
of per-window percentiles.

| Points per trace | Rendering | Chrome CPU | Worker | Display list | Worker p95 |
|---:|---|---:|---:|---:|---:|
| 16,384 | Vello | 10.86 | 7.33 | 0.289 | 7.77 |
| 16,384 | GPU via paths | 7.63 | 3.42 | 0.562 | 4.01 |
| 16,384 | Retained series | 7.35 | 3.16 | 0.088 | 3.91 |
| 16,384 | Streaming via paths | 7.13 | 3.44 | 0.512 | 4.29 |
| 16,384 | Retained streaming | 7.90 | 3.30 | 0.098 | 4.36 |
| 65,536 | Vello | 23.57 | 20.16 | 0.834 | 20.74 |
| 65,536 | GPU via paths | 8.03 | 4.39 | 1.469 | 4.97 |
| 65,536 | Retained series | 7.61 | 3.28 | 0.085 | 4.11 |
| 65,536 | Retained without dense paths | 7.64 | 3.25 | 0.083 | 3.94 |
| 16,384 at 2× | Vello | 11.13 | 7.63 | 0.279 | 7.89 |
| 16,384 at 2× | GPU via paths | 8.25 | 3.85 | 0.478 | 4.25 |
| 16,384 at 2× | Retained series | 7.87 | 3.40 | 0.080 | 3.92 |

At 65,536 samples, Chrome CPU fell 68% from Vello. The previous GPU
path already saved 66%. The incremental change to retained input cut
worker elapsed 25% and display-list time 94%. All four large series
windows beat all four previous GPU windows on display-list time.
Total CPU windows overlap, so the 5% median difference is uncertain.
At 16,384 samples, the retained streaming median was 11% higher on
total CPU despite lower display-list cost. These are short captures on
one machine. Only the largest chart cleared 50% on total CPU. None
establish that improvement on the original coax document alone.

## GPU and correctness

Separate WebGPU timestamp windows measured the enclosing span from mesh
preprocessing through final upscaling. These overlapping passes cannot be
summed. At 2× with 16,384 points the medians were 6.36 ms for Vello
and 3.08 ms for both GPU modes. At 1× with 65,536 points the medians
were 1.90, 5.14 and 5.77 ms respectively. One diagnostic window per
mode cannot distinguish the two identical draw strategies reliably.
The dense GPU cost is substantial. These spans exclude presentation
and cannot be added to CPU times.

[Checks](check.py) cover 46 CPU windows and six GPU windows. During
motion the previous GPU path recorded roughly four chart chunks per
frame. Retained mode recorded zero and wrote zero sample bytes. Every
128-point update wrote 1,024 bytes. A cursor move alone skipped coverage.
Separate settled tests verified five source indices per density setting,
a rejected stale revision, a visible gap, a clipped recolor, hiding and
revealing B, cursor selection and a six-point replacement (48 bytes).
The two GPU inputs agreed pixel for pixel in 14 settled pairs outside
the settings indicator. At 2×, 22–28 pixels per pose differed from
Vello by over 16 RGB levels in the plot region, peaking at 53/255.
The same distance ramp still approximates analytic coverage.

## Decision

Keep the retained input contract for further experiments. Before
integrating it with the standard plot kernel, bound the number of
segments submitted per visible pixel. Compare against every original
sample on sharp spikes, reversals, gaps, log axes and zoom. Retain raw
indices for inspection. Require both GPU and total CPU measurements.

Limitations include one chart, three ordered traces, translation only,
one horizontal clip, a test-only large Y sentinel for gaps, and one
shared coverage pass that redraws even hidden data on a sample edit.
Picking tests nearest X on sorted data, without pointer routing or
gap-aware hit testing. The fixture bypasses normal atlas references as
in the preceding experiment. No 5K or M2 validation.

## Reproduction

Follow the [GPU probe prerequisites](../gpu_plot/README.md#reproduce).
From the root with the private fixture and Vite on port 5379, run

```sh
bash benchmarks/render/series/run.sh
PROFILE=wasm-bench BACKENDS=webgpu .claude/skills/run-iron/build.sh
```

The runner patches a fresh archive and restores served Wasm on exit.
The second command restores shared Cargo output. Keep captures private.
The eighth build counter counts recordings of chart chunks. The first
seven retain the previous probe's meanings. Only the final corrected
2× run is included. The initial picking check used a fractional position
after snapped motion and was rerun with snapping explicitly disabled.
