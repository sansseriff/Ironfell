# Browser graphics stack comparison · 18 December 2026

## What is shared

The source is [Littlest Tokyo by Glen Fox](https://sketchfab.com/models/94b24a60dc1b48248de50bf087c0f042)
([CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)), downloaded
from the [Three.js demo](https://threejs.org/examples/#webgl_animation_keyframes).
The GLB and screenshots are local test inputs and outputs. No asset is
bundled with Iron. The comparison uses these reductions.

1. **Live reference, Three WebGLRenderer only.** The original GLB, skeletal
   animation, materials, ACES filmic tone mapping, sky, environment generated
   by PMREM and camera at (5, 2, 8) looking at (0, 0.7, 0). The harness
   samples animation time at fixed 1/60 s steps and omits the overlay,
   controls and iframe. It uses the full 5120 × 2880 buffer.
2. **Posed city.** Three decodes the GLB and samples the pose at one
   second outside all timed sections. Each path gets 193,125 positions,
   base colors sampled at vertices, 141,802 triangles and 71 indexed
   draws. Camera orientation is baked into the positions. We keep the
   40° field of view, remove sky, environment, lighting, texture lookups,
   alpha and animation during playback, and rotate the whole pose in
   camera space. Back-face culling preserves the inverted outline shell.
   This is a deliberately simplified material comparison. There is no
   claim of PBR or animation feature parity between engines.
3. **Merged city.** Same index order, coordinates, colors and motion,
   one indexed draw. Bevy goes from 71 distinct mesh entities to one.
   Three uses geometry groups on a single mesh. The bare renderers vary
   only the draw ranges in the same buffer layout.
4. **Triangle.** One moving indexed triangle with interpolated color and
   depth. Same projection, pixel dimensions, frame scheduling and AA.
   This removes most geometry and changes pixel coverage too.

The two raw WebGPU implementations use the [same WGSL](stack.wgsl),
24-byte position/color stream, u32 indices, reverse-Z depth24plus, one
64-byte matrix write and one pass. [Rust](stack.rs) uses wgpu 30 through
wasm-bindgen. The test binary also contains Bevy, but this path never
constructs an App. [JavaScript](../../../.claude/skills/run-iron/stack-bare.mjs)
uses browser APIs directly. WebGL2 uses equivalent GLSL with depth
remapping. The GL copy control enables offscreen RGBA8 rendering, an
explicit resolve at 4× and a vertically flipped canvas blit. It approximates
the wgpu GL presentation work. It uses renderbuffers, different state
management and no explicit per-frame flush. The engine paths have their
own shaders, depth formats and color management.

## Measurement

Chrome on Apple M5. Each engine and sample count opens a new headed
browser. Run 4× first, then single sample in reverse engine order.
Within a launch the scenes run from most to least complex. Startup,
loading, compilation warmup and screenshots precede each timing window.
Three consecutive one-second windows per scene report median process CPU
per animation tick across Chrome, including its GPU process. See [CPU
accounting](post.md). The synchronous loop timer encloses the camera
calculation, draw calls and engine update. Neither is GPU execution time.

Separately, measure 60 serialized frames after five warmups, from draw
start through a GL fence or WebGPU queue completion. Time includes CPU
submission and notification delay. GL polls asynchronously. The browser
can resolve the default canvas or present it after the fence. This is a
latency check, not throughput or scanout. Finally record selected API
calls in one more frame with instrumentation outside the timing windows.
These counts do not expose driver or browser-internal commands. Each
configuration has one launch, so small differences should be repeated
before making decisions. No M2 or physical 5K presentation test.

## Reproduction

Follow [the backend build](post.md#reproduction) through both wasm-bindgen
commands with Three r187. Run from the checkout root.

```sh
curl -fsSL https://threejs.org/examples/models/gltf/LittlestTokyo.glb -o "$MESH_DIR/LittlestTokyo.glb"
echo "8375c2aa6808e28ad1cb9c0d43e1513f57ffd7865244bf66bbbd5bb0e907e06d  $MESH_DIR/LittlestTokyo.glb" | shasum -a 256 -c -
export STACK_DIR="$(mktemp -d)"
MS=1000 RUNS=3 bun .claude/skills/run-iron/stack.mjs > "$STACK_DIR/stack.jsonl"
python3 benchmarks/render/coax3d/check_stack.py "$STACK_DIR" "$STACK_DIR/stack.jsonl"
```

## Which calls survive the abstractions?

The [page harness](../../../.claude/skills/run-iron/stack-page.mjs) wraps selected
browser API functions for the audit. Here is one 4× frame with a merged
city. All paths issue one indexed scene draw.

| Path | Other observed work on the same frame |
|---|---|
| Three classic GL | Clear, one matrix uniform. No explicit blit. |
| JS direct GL | Same selected calls as Three classic. |
| JS copy GL | Four framebuffer binds and two blits. |
| Rust/wgpu GL | Thirteen framebuffer binds, seven program uses, one buffer update, two blits and two flushes. |
| Bevy GL | Nineteen framebuffer binds, ten buffer updates, one blit, two additional draws and three flushes. |
| JS WebGPU | One write, one render pass, one submit. |
| Rust/wgpu WebGPU | Same selected calls as JS WebGPU. |
| Three WebGPU | One write, two render passes, two submits and one additional draw. |
| Bevy WebGPU | Fifteen writes, three compute pass beginnings, two render passes, two submits and one additional draw. |

A pass beginning is not evidence of a dispatch. These are observations
from one frame, not invariants. In particular, the engine may prepare
different per-view resources on different frames. The GL audit is a
subset of state changes. The WebGPU audit does not compare every field
of every descriptor.

**WebGPU.** In [wgpu's browser backend](https://docs.rs/crate/wgpu/30.0.1/source/src/backend/webgpu.rs)
write_buffer and draw_indexed forward to browser methods. submit collects
the buffers into an array. present is empty because browser presentation
is automatic. The Rust test also crosses wasm-bindgen for its camera
input. The timers include that boundary and any wrapper cost, without
isolating each one. Equal call counts do not imply equal browser timing.

**WebGL2.** [wgpu-hal's GL queue](https://docs.rs/crate/wgpu-hal/30.0.1/source/src/gles/queue.rs)
replays encoded commands, resolves multisampling with a blit, signals
a fence and flushes. Its [web surface](https://docs.rs/crate/wgpu-hal/30.0.1/source/src/gles/web.rs)
presents a non-sRGB target with another Y-flipping blit. An sRGB target
uses a fullscreen shader instead. This explains how the same underlying
WebGL2 context type can receive substantially different commands. The
classic WebGLRenderer gives the browser control of canvas MSAA. The
default framebuffer may still incur a resolve outside our timed interval.

## 4× MSAA observations

[Raw timing windows, completion samples and commands](../results/stack.jsonl).
Each cell is **aggregate Chrome CPU / draw-to-completion**, in ms. The
live Three GL reference took 6.82 / 9.65, with 79 indexed draws and
60, 60, 61 ticks in the three roughly one-second windows. Its animated
content is distinct from the matched controls.

| Path | Posed city, 71 draws | Merged city | Triangle |
|---|---:|---:|---:|
| Three classic GL | 3.79 / 5.80 | 3.26 / 5.45 | 3.16 / 5.30 |
| Bevy GL | 7.43 / 10.30 | 7.08 / 10.40 | 7.14 / 10.65 |
| Rust/wgpu GL | 4.91 / 8.90 | 4.73 / 9.20 | 4.83 / 9.25 |
| JS copy GL | 3.46 / 9.55 | 3.11 / 9.70 | 1.66 / 9.20 |
| JS direct GL | 3.11 / 4.90 | 3.09 / 6.15 | 2.61 / 5.70 |
| Three WebGPU | 6.45 / 9.00 | 5.25 / 7.40 | 5.00 / 5.90 |
| Bevy WebGPU | 7.13 / 10.60 | 6.74 / 9.00 | 8.47 / 10.40 |
| Rust/wgpu WebGPU | 5.37 / 4.90 | 5.39 / 5.15 | 4.81 / 4.40 |
| JS WebGPU | 5.22 / 5.80 | 4.61 / 4.10 | 4.60 / 3.10 |

A triangle preserves much of the cost. Reducing the GL city to one draw
does little for the gap between Bevy and Three. Removing Bevy lowers
CPU, but Rust/wgpu GL still performs two full-size blits and takes
about 9 ms through the fence. Reproducing the blits in JS reaches
similar latency. Conversely, the JS copy and direct GL paths can have
similar CPU consumption despite very different latency. These observations
argue for measuring submission cost and full-size GPU work separately.

On WebGPU the synchronous Rust loop took 0.25–0.26 ms versus 0.13–0.15
for JS with MSAA. With AA off the corresponding ranges were 0.23–0.25
and 0.12–0.15. This is the observed difference for these controls,
including how they pass data, without separately timing the Wasm bridge.
A language change alone is unlikely to close the engine-level gap.

## Single-sample control and explicit resolve

With AA off the merged city took 3.90 ms to completion for Three GL,
4.35 for JS direct GL, 4.80 for JS copy GL, 4.75 for Rust/wgpu GL and
9.10 for Bevy GL. With 4× MSAA, the same JS copy and Rust GL paths
took 9.70 and 9.20 ms. Bevy's cost remains substantial even without the
explicit multisample resolve. On WebGPU, bare JS and Rust took 3.55 and
3.70 ms with AA off, compared with 5.90 for Three and 7.60 for Bevy.

[Additional GL controls](../results/stack-resolve.jsonl) use a single
opaque output with an alpha-capable canvas for all three variants.
The primary JS direct and copy tests requested alpha false. These runs
change one step at a time within the additional series. The first resolves
the multisampled renderbuffer directly to the default single-sample canvas.
The second resolves to another renderbuffer and adds a vertically flipped
blit. The third adds a fence, flush and sync deletion at both boundaries
to test submission overhead. This does not reproduce wgpu's full fence
lifetime or resource management. Each variant runs twice in mirrored order.
The second launch overwrites the first pinned image for each variant.

```sh
for engine in js-resolve js-flip js-sync js-sync js-flip js-resolve; do
  ENGINES=$engine SAMPLES=4 STAGES=merged MS=1000 RUNS=3 bun .claude/skills/run-iron/stack.mjs
done > "$STACK_DIR/extra.jsonl"
python3 benchmarks/render/coax3d/check_stack.py "$STACK_DIR" "$STACK_DIR/stack.jsonl" "$STACK_DIR/extra.jsonl"
```

| Additional JS control | CPU, first / second | Completion, first / second |
|---|---:|---:|
| One explicit resolve | 3.08 / 3.05 | 9.30 / 9.00 |
| Resolve and flipped copy | 2.63 / 3.24 | 9.00 / 9.25 |
| Same plus two fence/flush pairs | 3.73 / 3.84 | 9.60 / 9.30 |

The second blit did not consistently increase completion time. The
single explicit resolve was already slow. The two synchronization
points increased process CPU in both orders. This narrows the search
to the offscreen multisampled path and synchronization. It does not
prove a particular driver mechanism or justify removing required fences.

**Decision.** Keep Bevy and WebGPU in the editor for now. On a real
Iron view, first inventory actual texture dimensions, sample counts,
intermediate draws and submissions. Compare saving one fullscreen
pass with reducing the 3D target to its visible extent. Separately
profile Bevy CPU with rendering held constant. The standalone results
cannot establish the cause of 30 fps on another machine or a 50% live
CPU reduction.
