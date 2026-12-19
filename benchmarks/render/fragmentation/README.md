# Draw fragmentation in retained scientific series · 18 December 2026

[Results](../results/fragmentation.json) · [Prior range experiment](../multiscale/README.md)

## Decision

Keep the single fine representation as the experimental baseline.
Use CPU packing as the simple bounded-draw control for wider tests.
Retain the GPU gather probe for high edit bandwidth. On this chart
neither approach showed a consistent total CPU or GPU time improvement
over fragmented drawing. The next scaling check is how many independently
edited series can share a view before CPU recording or uploads dominate.

## Matched layouts

The [archive patch](patch.py) reuses the three moving 65,536-point
traces and live 3D coax view. All layouts use the same 16× representation,
1/32 physical pixel tolerance, 256-segment source blocks, original XY
samples and visibility boundaries. Only B receives edits. A and C each
retain one draw. A centered view shows all blocks. The 128 edited
locations are sample 97 in every other block. The timed launches start
with their final positions and recreate the block layout before sampling.
The separate replay applies the edits one at a time and waits for each
coverage pass.

* **Repair** uses the previous packed base and fixed repair slots. Each
  changed block has a stable offset. Neighboring ranges merge into draws.
* **CPU** keeps a [packed array](pack.rs) of segment index pairs. It
  replaces the affected interval and adjusts downstream block offsets.
  If the length changes, it uploads the remaining suffix. Otherwise it
  uploads only the affected interval. Rendering uses one direct draw.
* **GPU** updates the repair slots and eight bytes of metadata per
  changed block. A [compute pass](pack.wgsl) uses one 256-thread
  workgroup and a prefix sum to gather visible blocks in source order.
  It writes indirect draw arguments without readback. It runs on
  geometry changes or when the visible block range changes. Other
  frames reuse the packed result. CPU counters calculate a logical
  segment count separately for diagnostics.

All three use the existing benchmark arena. The GPU layout uses a
spare 256 KiB range, a 2,056-byte table and 16-byte argument buffer.
The CPU layout keeps a host copy of B's packed pairs, up to 256 KiB
of payload. The shared diagnostic build allocates the GPU resources
for all layouts. These are buffer sizes, not process memory deltas.

## Results

M5, headless Chrome 158, WebGPU Metal, optimized Wasm SIMD, 960 × 714
CSS viewer at DPR 1. Medians per worker frame from four warmed 1.3 s
windows per primary condition in two launches with reversed order.
Continued editing rotates through the 128 positions, setting one Y
from the live cursor each frame. Chrome CPU sums process deltas and
overlaps worker elapsed. GPU spans come from separate WebGPU timestamp
windows from mesh preprocessing through final upscaling. They exclude
presentation. Timer steps are about 66 µs.

| Condition | Layout | Draws, plot | Chrome CPU ms | Worker ms | GPU span ms |
|---|---|---:|---:|---:|---:|
| Moving after edits | Repair | 258 | 8.77 | 3.51 | 1.11 |
| Moving after edits | CPU | 3 | 8.36 | 3.62 | 1.11 |
| Moving after edits | GPU | 3 | 8.97 | 3.58 | 1.11 |
| Continued edits | Repair | 258 | 8.84 | 3.76 | 1.11 |
| Continued edits | CPU | 3 | 8.75 | 4.00 | 1.11 |
| Continued edits | GPU | 3 | 9.20 | 3.59 | 1.11 |

CPU windows overlap. The WebGPU hook independently counted direct and
indirect calls in each coverage pass. During motion with a stable
visible block range GPU gathering ran zero times after setup. Continued
editing dispatched it once per pass.

Secondary controls used two windows per layout. Repair drew 3, 18,
66 and 258 times after 0, 8, 32 and 128 edits. Median Chrome CPU was
8.44, 8.59, 8.88 and 9.09 ms. More edits also added segments. The
matched layouts above isolate draw strategy at equal edit counts.
For 90 paced zoom commands from 1× through 16× and back, repair averaged
116 draws versus three for either compact approach. GPU gathering
dispatched on 76% of passes. For steep pulses under continued editing,
GPU spans were 3.28, 3.28 and 3.34 ms in the same layout order.

## Sequential replay

The [driver](poses.mjs) applied 128 individual edits per layout and
waited for each coverage pass. B grew from one draw to 256 under
repair. Both bounded strategies stayed at one. Index and block-table
writes totaled 8,072 B for repair, 632,804 B for CPU packing and
9,096 B for GPU gathering. Each also wrote 1,024 B of XY data. CPU
packing paid for shifts when the number of segments changed. Editing
already modified samples in the timed windows changed lengths less
often, averaging about 775 index bytes per update for CPU packing and
71 bytes including metadata for GPU gathering. These counts omit GPU
internal reads and writes. Gathering still copies visible indices.

[Checks](check.py) cover 44 CPU windows, nine GPU windows, 384
sequential edits and 26 exact same-launch image comparisons, including
shared endpoints, zoom, gaps, reconnection, panning and the final
sample. Each replay's plot also matched its prebuilt counterpart.
The two launches paused the camera at different times, so the three
cross-launch checks exclude only the 3D band. The suite checks motion
in both chart and camera bands. It does not measure presentation,
other devices, simultaneous edits to many traces or general documents.
The compute kernel handles the benchmark's 256 blocks with one
workgroup. Scaling beyond this requires another layout or scan.

## Reproduction

Follow the [retained levels prerequisites](../multiscale/README.md#reproduction)
with Vite on 5379 and the private fixture. From the root run

```sh
bash benchmarks/render/fragmentation/run.sh
PROFILE=wasm-bench BACKENDS=webgpu .claude/skills/run-iron/build.sh
```

Keep raw images private. The runner restores served Wasm and the
second command restores the shared Cargo build. The final two counters
record metadata bytes and compute dispatches. The earlier counters
retain their [multiscale meanings](../multiscale/README.md).
