# WebGL2, WebGPU and browser AA · 18 December 2026

Apple M5, macOS, Chrome 158.0.8127.37, Three.js r187 and Bevy 0.20.
One unlit moving 1,024-triangle surface in a 5120 × 2880 canvas, default
display pacing. This is a 5K drawing buffer on the test Mac. No physical
5K display or M2 timing was measured. The benchmark runs on the page's
main thread. It excludes Iron's worker, Vello and editor composition.

## Decision and completion check

Keep Bevy WebGPU as the preferred 3D path and global MSAA off. Try FXAA
only on the actual 3D embed next, including the full compositor. Retain
Vello's existing analytic AA on the 2D path. Classic Three WebGL performance
does not transfer to Bevy by switching backends.

[Completion samples](../results/fence.jsonl) use separate launches. Wait
for prior work, start a frame on requestAnimationFrame, draw and wait for
a WebGL fence or WebGPU onSubmittedWorkDone. Discard five warmup frames
and report medians from 60. These are serialized elapsed times including
CPU encoding and notification latency. They exclude later presentation
and potentially the browser's default-framebuffer resolve. Polling and
waiting change the workload. Compare directions with the timer results
below, never subtract one experiment from another.

| Draw to completion, ms | Off | 4× MSAA | Increase |
|---|---:|---:|---:|
| Bevy WebGL2 | 8.00 | 12.05 | 4.05 |
| Bevy WebGPU | 6.20 | 8.15 | 1.95 |
| Three classic WebGL2 | 4.00 | 5.00 | 1.00 |
| Three common renderer on WebGL2 | 5.70 | 12.05 | 6.35 |
| Three common renderer on WebGPU | 6.75 | 7.15 | 0.40 |

The common WebGL2 path also issued an explicit full-size blit at 4×.
Both experiments indicate higher absolute MSAA overhead on Bevy WebGL2
than on Bevy WebGPU. The exact differences vary substantially between
methods, especially on Three WebGPU. Single launches cannot establish
small wins or isolate the cost of a blit.

## What the counters include

Chrome's [process query](https://github.com/chromium/chromium/blob/158.0.8127.37/content/browser/devtools/protocol/system_info_handler.cc#L326-L392)
enumerates browser, renderer and child processes. On Apple platforms
[GetCumulativeCPUUsage](https://github.com/chromium/chromium/blob/158.0.8127.37/base/process/process_metrics_apple.mm#L160-L207)
adds user and system time from live threads and terminated threads.
This includes work done on other threads within the GPU process. A
DevTools main-thread flame chart alone misses that work. Multiple CPU
cores can run simultaneously. CPU ms/frame represents aggregate CPU
consumption, not elapsed latency or GPU utilization.

The harness queries macOS ps for the same process IDs at both ends of
each window. This checks the accounting independently of CDP, subject
to time rounding and slightly different boundaries. Both sources rely
on the OS. Neither proves the cost of all kernel activity, other services,
GPU execution, memory traffic or power. WindowServer is reported separately
because it composites the entire desktop. It cannot be assigned to one tab.

Both APIs cross process boundaries. Chromium's
[GL decoder](https://github.com/chromium/chromium/blob/158.0.8127.37/gpu/command_buffer/service/gles2_cmd_decoder_passthrough.cc)
executes GLES calls via ANGLE here. WebGPU uses a
[Dawn wire client](https://github.com/chromium/chromium/blob/158.0.8127.37/gpu/command_buffer/client/webgpu_implementation.cc)
and [service](https://github.com/chromium/chromium/blob/158.0.8127.37/gpu/command_buffer/service/webgpu_decoder_impl.cc).
The renderer, target formats and presentation passes differ too.
[Three's common renderer](https://github.com/mrdoob/three.js/blob/r187/src/renderers/common/Renderer.js)
normally allocates a half-float intermediate for output color conversion.
The forced WebGL backend keeps this renderer architecture. The classic
WebGLRenderer draws this scene directly to the canvas with AA off or MSAA.

## Timer limits

We time three consecutive 1.6 s CPU windows per fresh browser and take
the median. GPU medians use a separate 60-frame sample. WebGPU timestamps
sum measured render and compute passes. WebGL2 elapsed queries enclose
render calls, can span synchronization gaps, and may exclude the default
framebuffer resolve done later by Chrome. Neither includes the complete
desktop compositor. Treat these as path-specific intervals. Do not turn
them into FPS or add them to CPU. A WebGL timer above a 60 Hz interval
while the paced loop sustains 60 ticks/s is a particular reason for caution.

One frame after timing records GL commands. With AA off Bevy already issues
one indexed draw, two additional draws and three flushes. At 4× MSAA it
adds a full-size color blit. See wgpu's [explicit resolve](https://docs.rs/crate/wgpu-hal/30.0.1/source/src/gles/queue.rs)
and [sRGB presentation draw](https://docs.rs/crate/wgpu-hal/30.0.1/source/src/gles/web.rs).
Classic Three.js issues one indexed draw and no explicit blit in both cases.
The WebGL default framebuffer requests antialiasing from the browser.
These paths do different work within the measured interval.

## Results

[5K sweep](../results/post.jsonl). Values in ms per animation tick. Columns
are AA off, 4× MSAA, FXAA and SMAA in that order. GL time here is elapsed
query time. WebGPU time sums pass timestamps.

| Renderer | CPU off | MSAA | FXAA | SMAA | GPU off | MSAA | FXAA | SMAA |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Bevy GL | 6.41 | 6.48 | 6.75 | 6.83 | 9.75 | 16.28 | 11.74 | 12.43 |
| Bevy WebGPU | 6.01 | 5.61 | 6.22 | 5.98 | 2.88 | 7.73 | 6.36 | 11.01 |
| Three WebGLRenderer | 3.54 | 3.66 | 4.11 | 4.32 | 2.70 | 3.98 | 5.52 | 8.23 |
| Three WebGPURenderer | 6.50 | 5.92 | 5.85 | 7.18 | 3.93 | 7.47 | 7.86 | 13.43 |

Both Bevy builds use the default High FXAA thresholds and High SMAA.
Three uses its stock [passes or TSL nodes](../../../.claude/skills/run-iron/mesh-post.mjs)
including Medium SMAA. FXAA receives sRGB input and SMAA linear input
on Three. These are practical configurations with different algorithms,
intermediates and presets. We verified the sample counts, scene colors,
image dimensions and presence of partial edges on the pinned pose.
A larger number of softened pixels can indicate blur. These checks do
not rank perceived quality or establish thin-line or motion fidelity.
Vello already provides analytic coverage for its vector paths. The earlier
[trace fixture](controls.md#thin-scientific-traces-at-5k) drew triangle
ribbons directly in 3D and never invoked Vello.

## Reproduction

Follow [scale](scale.md#reproduction) to create MESH_DIR with Three.js r187.
Use an otherwise quiet macOS desktop. Separate builds keep WebGL2 and
WebGPU mutually exclusive. No editor rebuild is required.

```sh
for b in webgl2 webgpu; do
  RUSTFLAGS=' -Ctarget-feature=+simd128' cargo build --profile wasm-bench \
    --features "$b,mesh-aa" --example mesh_scale --target wasm32-unknown-unknown
  wasm-bindgen --web --out-dir "$MESH_DIR/$b" \
    target/wasm32-unknown-unknown/wasm-bench/examples/mesh_scale.wasm
done
export POST_BUILD=1 OS_CPU=1 WIDTH=5120 MS=1600 RUNS=3
runner=.claude/skills/run-iron/mesh-scale.mjs
for a in off msaa fxaa smaa; do
  AA=$a ENGINES=bevy-gl,webgl,webgpu,bevy-iron bun "$runner"
done > "$MESH_DIR/post.jsonl"
python3 benchmarks/render/coax3d/check_post.py "$MESH_DIR" "$MESH_DIR/post.jsonl"
for a in msaa off; do
  OS_IDLE=1 AA=$a ENGINES=webgpu,three-gl,webgl bun "$runner"
done > "$MESH_DIR/forced.jsonl"
python3 benchmarks/render/coax3d/check_post.py "$MESH_DIR" "$MESH_DIR/forced.jsonl"
for a in off msaa; do
  FENCE=1 AA=$a ENGINES=webgl,three-gl,bevy-iron,webgpu,bevy-gl bun "$runner"
done > "$MESH_DIR/fence.jsonl"
python3 benchmarks/render/coax3d/check_post.py "$MESH_DIR" "$MESH_DIR/fence.jsonl"
```

## Where CPU time went

[Three backend control](../results/forced.jsonl). Three's WebGPURenderer
can run on WebGL2 via forceWebGL. We verified the backend, kept output
conversion and compared it against classic WebGLRenderer in a new launch
order. Values below are independent medians, in CPU ms per animation tick.

| Three path | AA | Renderer | GPU process | Chrome total | macOS same PIDs | WindowServer |
|---|---|---:|---:|---:|---:|---:|
| Classic GL | off | 1.23 | 2.10 | 3.40 | 3.51 | 6.70 |
| Common GL | off | 1.64 | 2.60 | 4.27 | 4.29 | 6.63 |
| Common WebGPU | off | 1.65 | 3.91 | 5.73 | 5.67 | 6.63 |
| Classic GL | 4× | 1.34 | 2.20 | 3.74 | 3.71 | 6.60 |
| Common GL | 4× | 1.52 | 2.02 | 3.68 | 3.61 | 6.91 |
| Common WebGPU | 4× | 1.34 | 3.77 | 5.29 | 5.31 | 6.60 |

Across 66 windows the median absolute difference between CDP and ps
was 0.052 ms per tick. With the common renderer and no AA the renderer
process was nearly tied. GPU-process CPU accounted for about 1.31 ms
of the 1.46 ms total gap. With MSAA the GL backend still won on CPU even
though its explicit resolve lengthened GPU work. This does not generalize
to Bevy. Its WebGL renderer process cost more than its WebGPU counterpart.

WindowServer used roughly 396–415 CPU ms/s during these six runs and
124–223 CPU ms/s during brief static controls after animation stopped.
That is substantial work outside Chrome. There was no consistent increase
large enough to offset the WebGL CPU savings. Desktop activity and
sampling order limit the sensitivity of this test.
