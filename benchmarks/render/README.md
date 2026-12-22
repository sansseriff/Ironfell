# Native retained rendering experiment

For the current production meshes and five-engine comparison, run the
[renderer qualification suite](qualification/README.md). The experiment
below uses a specialized star fan.

Run from the Iron checkout with a native GPU. Cargo defaults to wasm in this
repository, so select the host explicitly. No Bevy, window or Iron engine runs.

```sh
host=$(rustc -vV | sed -n 's/^host: //p')
cargo test --release --target "$host" -p iron-render-bench -- --include-ignored
cargo run --release --target "$host" -p iron-render-bench -- 10000 120 > run.json
```

Arguments are objects (1–100000) and measured frames per case (1–1024).
Progress goes to stderr. Repeat on an idle machine and keep all runs. Each
pair uses the same deterministic grid of opaque 16-sided stars at 2048 × 1536.
A fixed shuffle spreads the edited prefix over the image. The zero-edit
control redraws the scene, including Vello's cached strips. Every other case
changes rotations, solid colors or local vertex positions. The silhouettes
are star-shaped with fixed topology, so the fan stays valid under deformation.

- Retained uses one indexed instanced draw, a shared index buffer, per-object
  points, pose and color buffers, 4× MSAA and a resolve. Each update is one
  contiguous write of 136, 16 or 4 bytes per edited object respectively.
- Vello GPU 0.3 reuses paths and rebuilds one live scene on any change.
  This isolates strip preparation without Iron's chunk, tile and visibility
  policies. It does not measure Iron's sparse-edit performance.

## Reading the JSON

Each backend gets ten warm-up frames. Setup and the first completed frame
are separate, with a shared device and possibly warm driver caches. The
timed loop submits a frame then waits for the previous submission, at most
two outstanding. **mean_drained_ms** includes the final queue drain. This
measures offscreen throughput, not frame latency or presentation cadence.

Phase distributions use host wall time. Mutation generates the shared inputs,
prepare writes changed buffers or generates strips, encode records commands,
submit hands them to wgpu. Host spans all four. Interval adds the previous
submission wait. GPU timestamps bracket commands where encoder writes are
supported, excluding implicit queue uploads. Null means unavailable. Vello's
internal upload size is unknown. Final RGBA readback is outside timing.
Mean absolute byte error catches gross divergence, not antialiasing parity.
The opt-in GPU test checks each single-object change against a fresh upload
pixel for pixel.

This favors retention. There is no general tessellator, scattered upload,
overlap, blending, clipping, text, curve flattening or texture handoff.

## 17 December 2026 · Apple M5, Metal, release

Two 120-frame runs ([A](results/m5-10k-a.json), [B](results/m5-10k-b.json)).
Mean milliseconds per completed frame across 10,000 objects, A / B.

| Changes | Retained | Vello GPU |
|---|---:|---:|
| Rotate one | 0.23 / 0.24 | 5.33 / 6.05 |
| Rotate all | 0.30 / 0.36 | 6.24 / 6.67 |
| Recolor all | 0.28 / 0.37 | 5.36 / 5.69 |
| Deform all | 0.40 / 0.42 | 5.98 / 6.19 |

In A, median Vello preparation took 4.63 ms to rotate one and 5.49 ms
to rotate all. This fixture rewards avoiding repeated path processing.
GPU-only time was unavailable on this adapter. Mean absolute RGBA error
was 2.95–3.15 out of 255. A preliminary run overlapping compilation
had much higher variance, so avoid concurrent builds.

A [10-frame capacity check](results/m5-100k.json) with 100,000 smaller
stars rotating measured 1.49 vs 37.16 ms. RGBA error rose to 8.74. Inspect
small-feature AA before treating the images as interchangeable. Next, replay
an actual Iron scene on M2 with scattered edits and changing curve topology,
then measure presentation and input latency separately.
