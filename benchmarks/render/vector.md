# Track C · Vello on Apple M5 Metal · 17 December 2026

**Reconsider Classic for dense native views.** Vello Classic 0.12.1 (Area)
completed the five 10k scenes 4.25–13.21× faster than vello_gpu 0.3.0. Classic
brought dense strokes and overlap below 8.33 ms in both runs. GPU 0.3 won
the small Iron export and used far less memory. Keep production unchanged
pending a representative capture, a memory budget and a compositor check.

[Measurements](results/m5-vector.json) in milliseconds. Mean per completed
frame A / B, then run A median CPU scene preparation and Metal execution,
each GPU 0.3 / Classic. MAE is final premultiplied RGBA byte error.

| Scene | GPU 0.3 A / B | Classic A / B | Prep G / C | Metal G / C | MAE |
|---|---:|---:|---:|---:|---:|
| Rotate | 6.88 / 6.51 | 1.25 / 1.53 | 5.87 / 0.76 | 1.79 / 0.49 | 0.001 |
| Deform quadratics | 7.02 / 7.09 | 1.25 / 1.22 | 6.11 / 0.69 | 1.94 / 0.56 | 1.325 |
| Stroke | 31.78 / 32.22 | 2.44 / 2.44 | 30.78 / 1.16 | 1.69 / 1.41 | 0.596 |
| Overlap | 14.65 / 15.39 | 2.35 / 1.63 | 12.06 / 0.90 | 4.16 / 1.53 | 0.290 |
| Clip | 6.71 / 6.54 | 1.26 / 1.50 | 5.79 / 0.70 | 0.31 / 0.58 | 0.035 |
| Iron export | 0.27 / 0.25 | 0.57 / 0.57 | 0.11 / 0.02 | 0.10 / 0.11 | 0.013 |

- Shared wgpu 30.0.2 device and 2048×1536 RGBA8Unorm texture, release.
  A runs GPU first per pair, B Classic first. Ten warmups, 60 frames,
  wait for previous submission, drain at end. Earlier probes under concurrent
  builds varied widely. These repeats followed compilation. No M2, browser,
  presentation, input latency, sparse edits or Iron tile reuse measured.
- Same [field](src/field.rs), all rotate except deformation (eight quadratic
  segments per shape). Stroke width 1.5, overlap 3× scale and alpha 96/255,
  clip radius 700 and group opacity 0.75. Pan the [Iron SVG](../../src/iron_svg/tests/golden/fixture.svg)
  at 3.25× with 17 fill/stroke calls, omitting shadow and badge clip.
  GPU 0.3 lacks mask layers. A live Iron capture and masks remain open.
- Samples contain preparation, host through submit, interval including wait,
  and last Metal command buffer GPUStartTime to GPUEndTime (excludes separate
  uploads). Phases overlap. Stroke interval p95 was 32.72 / 34.01 ms for
  GPU and 2.63 / 2.68 for Classic. Device currentAllocatedSize after drain
  was 15–40 MiB for GPU and 180–184 MiB for Classic including the target.
  These are snapshots across the device, excluding CPU memory and peak usage.
- Premultiply Classic's straight output on CPU outside timing for comparison.
  Alpha differed by >16 on 4.53% of curve pixels and 2.32% of stroke pixels.
  Verify edges and include alpha conversion in the next embedding test.

## Local reproduction and Rive blocker

In an empty directory outside the workspace on macOS, extract the
[standalone source archive](metal-control.tgz) with its own Cargo.lock,
then run `sh unpack.sh`. The temporary harness exposes Classic's submission
index and retains wgpu-hal's Metal command buffer for timing. Run
`target/release/iron-render-bench 60` and repeat with `60 reverse`.
See the included README for raw JSONL collection and image comparison.
The patch applies only to the downloaded sources in that directory.

Upstream rive-app/rive-runtime at `84489f7662fe8bd52ccc40720386e0778c095887`,
from `renderer/src/shaders` with Python ply installed, failed
`make OUT=/tmp/iron-track-c/metal rive_pls_macosx_metallib` after shader
generation. Command Line Tools could not find `xcrun -sdk macosx metal`
(error 72). No Rive timing or port verdict. Retry on a Mac with the Metal
toolchain before evaluating Rive against the same scenes.
