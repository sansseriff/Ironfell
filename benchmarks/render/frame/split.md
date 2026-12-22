# Where to retain mixed playback · 18 December 2026

Use the existing vector recordings, raster atlas and camera surround. The
missing decision is which *rendered outputs* can remain valid independently.
A graph dependency can establish that a transform changed while a path did
not. It cannot tell us the cost of allocating, drawing and compositing a
new surface.

[Window data](../results/split.json) · [original flame profile](README.md).
Same M5, Chrome 158, WebGPU, private coax scene and 28 × 14 animated mark.
All numbers are ms per frame, median of window means or median of window
p95s. Total CPU sums Chrome process counters across cores. Worker measures
elapsed time. These overlap. Compare within a block, since launches and
timing order matter. All changes are in disposable builds of e9941507.

## What the existing caches did

The [chunker](../../../src/document_bridge/chunks.rs#L224) already receives
changed nodes and tracks hot content. It intentionally keeps small chunks
together to avoid regrouping tiles. The [raster planner](../../../src/vector/raster.rs#L690)
found animated content, two eligible cold runs and 100 candidate commands.
It estimated 0.20 ms at the initial 2 µs per command, below the 0.50 ms
animated threshold. The [rate update](../../../src/vector/raster.rs#L831)
requires at least 100 live commands. Only 78 were emitted after culling
and camera knockout. One 17-command recording alone had complexity weight
1,745. The eligibility check uses that weight but the time estimate counts
commands. They measure different things.

Each threshold run started with two normal windows and then four changed
windows. Both activated 22 tiles on a 16 MiB page. Both changed 29 pixels
by at most one channel level at each of four poses.

| Minimum live commands | Worker before → after | Encoding before → after | Chrome CPU before → after |
|---|---:|---:|---:|
| 100 → 32 | 4.89 → 3.79 | 1.25 → 0.14 | 9.80 → 7.82 |
| 100 → 1 | 4.91 → 3.83 | 1.32 → 0.15 | 9.69 → 7.92 |

The two settings performed similarly. This test cannot show that a
one-command estimate is reliable. The initial sample here had 78 commands.
After baking, the remaining live commands are a different population.
Dividing a view's elapsed time by that count also includes fixed setup.
Measure reuse costs on the candidate runs themselves and include actual
bake, upload, memory and composition costs. Use the graph for correctness
and the measurements for the choice of representation.

## Separate recording from rendering

The probe checks the last sibling's x transform for a transitive read of a
signal port. In this fixture that identifies the moving rectangle. It cuts
a separate chunk using the existing partitioner. The split variant also
routes the final single-command layer into the existing empty editor
foreground target. No new atlas page is allocated. The graph test knows
nothing about the marker name. A signal dependency describes a possible
change. It does not establish that the signal is playing.

Two launches reverse the order of three modes, with six windows each.

| Mode | Worker | Worker p95 | Main encode | Foreground encode | Chrome CPU |
|---|---:|---:|---:|---:|---:|
| Normal | 4.52 | 5.14 | 1.25 | 0 | 8.47 |
| Partition only | 4.26 | 4.89 | 1.28 | 0 | 7.83 |
| Separate foreground | 3.15 | 3.84 | 0 | 0.036 | 7.66 |

Separate recordings alone still fed the same vector target. The separate
foreground avoided rebuilding the static scene. Presenting the foreground
through the editor quad changed 28 antialiased edge pixels by up to 68 levels.
Reject that route. The existing camera composition shader instead combined
premultiplied encoded colors before linear conversion. Four pinned poses
matched the original exactly, including two placements in the camera band.
The fused binary suppresses the standalone foreground quad for both arms.
It samples the existing foreground texture in both arms.

## The missing dependency

With a moving camera, the first fused test passed. With the camera asleep,
three subsequent marker edits left the first pose on screen. The overlay
had been encoded, but the camera compositor still considered its result
valid. A change to either input must invalidate the composition. Adding
that edge in the probe yielded exact RGB matches against the unsplit
viewer at all four animated poses and four edits with fixed camera input.

| Fused comparison | Worker | Worker p95 | Chrome CPU | GPU service CPU |
|---|---:|---:|---:|---:|
| Main target, 8 windows | 4.72 | 5.49 | 8.60 | 1.83 |
| Separate, missing wake, 8 | 3.31 | 4.05 | 7.41 | 1.87 |
| Main target, final build, 4 | 4.67 | 5.40 | 8.78 | 1.93 |
| Separate, explicit wake, 4 | 3.33 | 4.09 | 7.44 | 1.91 |

The final comparison saved 29% worker elapsed and 15% total CPU. Its
normal and split CPU ranges were 8.11–9.79 and 6.98–8.00. Timing windows
use continuous playback. Image comparisons use settled poses. The dormant
control holds the query time at 0.15, changes marker position through the
editor and verifies inactive camera decisions. The earlier failure is kept
as a negative control. The two launches with an incomplete wake rule
support the playback result but cannot substitute for the corrected test.

**Design decision.** Keep the existing caches. Make composition a consumer
of separately versioned inputs. Carry a stable chunk ID, recording revision
and placement to the target. A placement or paint change invalidates only
the affected output and its consumers. A camera texture revision should
wake composition even when its rectangular coverage is unchanged. Allow
independent surfaces only where painter order, clipping, blending and
filter dependencies permit. Use measured work avoided over actual reuse,
less bake, transfer and composite costs, to choose among direct encoding,
retained strips and tiles within a memory budget. Accumulate timings over
reuses for cheap runs. A noisy estimate must never decide validity.

Do not ship this particular split. It assumes a single foreground mark on
a single panel, finds the camera consumer by origin and bucket, and borrows
the empty selection surface. It still encodes the mark on every movement.
A production experiment should use explicit view identity and collected
reads, retain editor feedback independently, and compare an interleaved
plot with many changing traces. Require tests for clips, overlap, selection,
resize, view reuse, stopped clocks, reorder and effects before expanding
eligibility. No 5K, M2, general memory or 50% CPU claim follows here.

## Bevy preparation and browser controls

On camera-only coax with the existing CPU batch builder, compare the
[prepared replay](../coax3d/retained.md) key against the same fields
without material handles. All 128 full preparations in 460 replay
decisions coincided with a material-only key change. The other 332
replayed. Holding material assignment fixed gave 460 hits in 460
decisions. It changes the pulse appearance and omits the cost of the
replacement parameter path. The graph and transform updates continued.

| Mode, four windows each | Worker | Worker p95 | Chrome CPU |
|---|---:|---:|---:|
| Full preparation | 3.04 | 3.91 | 6.69 |
| Prepared replay | 2.73 | 4.44 | 6.73 |
| Hold material assignment | 2.57 | 3.52 | 6.87 |

Material changes explain these misses. Even eliminating them in this
control produced no clear total CPU gain. Defer changes to Bevy internals.

In a separate JS WebGPU replay on the same worker, pin frame zero of the
captured 60 poses. Keep the draw list and all pixels identical. Four
windows each gave 3.45 ms total Chrome CPU without writes, 3.67 for one
1,760-byte write, 3.48 for eleven 160-byte writes, 3.83 for an additional
empty command-buffer submission and 3.85 for nine extra empty compute
passes. All ranges overlap. Coalescing small writes showed no clear win.
Empty passes can be optimized away and cannot price real Vello passes.

## Reproduction

Use the [profile prerequisites](README.md#reproduce), the same private
COAX_FIXTURE and a dedicated checkout serving stock WebGPU on port 5379.
Run from the repository root.

```sh
bash benchmarks/render/frame/run-split.sh
PROFILE=wasm-bench BACKENDS=webgpu .claude/skills/run-iron/build.sh
```

The script restores served files on exit. The last build also restores
Cargo's shared target. The patcher only touches private archives. The
driver records 1.9 s windows, 1.7 s for pinned JS and 1.15 s for the
paused-test warmup. The checker keeps per-window counters, SHA-256 hashes
and RGB differences. No raw project, trace or screenshots are published.
The material and queue measurements were made during development before
the final partition selector was added. The script consolidates those
unchanged controls into the first build. Hashes differ across builds.
