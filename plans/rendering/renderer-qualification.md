# Qualifying the retained renderer

## Implementation checkpoint

The [runnable suite](../../benchmarks/render/qualification/README.md) covers
66 native frames, five renderers, per-step replay against fresh Iron and
the live browser gesture controls. The six ThorVG fractional rectangle
failures remain in the report. CPU references provide pixel checks only.
Next trace full geometry replacement and independent draws. GPU Skia and
ThorVG runs, broader effects, fuzz minimization, memory pressure, device
loss and real high-refresh presentation remain open.

## Decision

Keep the renderer experimental. Establish a small correctness and timing
suite immediately, then require a failing example or a measured hot path
for each change. Grow the suite alongside fixes. The shipped browser demos
are the first acceptance set. Engine-wide parity and 120 Hz at 5K are
separate claims and remain unverified.

## First regression case • vector emoji

Iron's bundled Noto Color Emoji contains COLR v1 outlines. A traversal of
the bundled chunks with fontTools found 326 source-in and 272 soft-light
paint occurrences, including repeats. Skrifa wraps each pair in an isolated
source-over group. The previous renderer substituted source-over, leaving
rectangular gray shading around flags. The new shader combines premultiplied
source and backdrop in a region rounded out to whole device pixels. It
handles the two operations in that isolated structure. It still lacks
general blend support.

[The check](../../.claude/skills/run-iron/emoji.mjs) places twelve glyphs,
including tone and ZWJ sequences, and imports six separate editable SVGs
from [Noto Emoji v2.042](https://github.com/googlefonts/noto-emoji/tree/v2.042/svg).
It disables the raster atlas, rejects import losses in the main case, checks
color coverage per cell and checks four flag pixels against Vello with a
five-level channel tolerance. A fresh ephemeral document is used each time.

With the usual wasm-bench builds and Vite running on port 5379, run from
the root. Set SVG_DIR for a local copy of the upstream svg directory.
WASM_PAIR uses the archived pairs described in [retained mesh](retained-mesh.md).

```sh
DPR=2 GFX=webgpu bun .claude/skills/run-iron/emoji.mjs
DPR=2 GFX=webgl2 bun .claude/skills/run-iron/emoji.mjs
DPR=2 WASM_PAIR=final bun .claude/skills/run-iron/emoji.mjs
DPR=2 WASM_PAIR=coverage bun .claude/skills/run-iron/emoji.mjs
GRADIENTS=1 bun .claude/skills/run-iron/emoji.mjs
```

The fourth run is a negative control at 26e78f15. It failed on the yellow
flag sample with RGB (212,196,85) versus (254,226,0). The first three
passed at 2×. The current WebGPU build also passed at 1×. Both browser
smokes passed, with 93 host tests passing and eight ignored.

Mean absolute RGB channel differences on an M5, Chrome, 1920 × 1096
capture against the archived optimized WebGPU Vello build. Flags cover
x = 1260…1889 and y = 360…719 in device pixels, SVG covers y ≥ 762. Each
channel ranges from 0 to 255.

| Build | Entire sheet | Two flags | Six SVGs |
|---|---:|---:|---:|
| Previous retained WebGPU | 3.192 | 27.387 | 0.264 |
| Retained WebGPU | 0.270 | 0.270 | 0.264 |
| Retained WebGL2 | 0.270 | 0.270 | 0.264 |

The optional gradient case exercises a known importer failure. Ordinary
external SVG gradients can become their first stop before rendering. Both
engines receive the same approximation, so agreement between them cannot
verify fidelity to the original SVG. Compare each SVG against an independent
render of the source as well. COLR gradients use a separate path.

## Source size at this change

Physical source lines including comments, blanks and in-source tests.
Count Rust, C++, headers, WGSL, WESL and GLSL. Exclude external dependencies,
examples, standalone tests and benchmarks. These totals describe maintained
source scope. They do not estimate shipped bytes or executed instructions.

| Scope | Lines |
|---|---:|
| Iron mesh module and shader | 1,235 |
| Iron plot series module and shader | 434 |
| Iron whole src/vector including both, atlas and Bevy integration | 5,391 |
| Iron src/vector at 75a8063a | 4,485 |
| Vello GPU 0.3.0 | 37,756 |
| Vello Classic 0.12.1 | 20,311 |
| ThorVG v1.1.4 rendering core | 40,441 |
| ThorVG core excluding GL and CPU engine directories | 21,310 |
| ThorVG WebGPU subdirectory alone | 7,924 |

Vello counts use published crates, including src, shader or shaders and
build.rs. GPU comprises vello_gpu (18,206), vello_common (15,763) and
vello_gpu_shaders (3,787). Classic uses vello, vello_encoding and
vello_shaders. [ThorVG](https://github.com/thorvg/thorvg/tree/47658a80842f3b3182aded036190edf459beabe7)
includes inc, src/common and src/renderer. Exclude modules such as SVG,
Lottie, fonts and image codecs, C bindings and tools. The WebGPU-only
directory omits shared GPU code and cannot function independently.

Iron added 1,425 and removed 519 lines under src/vector relative to
75a8063a with rename detection. The earlier plotting work predates that
base. Iron uses Lyon for triangulation, Kurbo for stroke outlines, wgpu
for device and API translation, Bevy for hosting and separate Iron crates
for text and SVG. Vello also uses libraries including wgpu and Kurbo.
Its sparse strip algorithms, CPU and SIMD preparation, scheduling, filters
and separate WebGL implementation account for work Iron handles differently
or lacks. ThorVG maintains multiple engines and a public graphics API.
Iron relies on fixed-function 4× MSAA for live vector edges. Its cost on
dense high-DPI scenes and small text quality need explicit comparison.

## Work order and acceptance criteria

1. **Run on each renderer change.** Require both API smokes, emoji, retained
   line edits and undo, warm pan with atlas on and off, and host geometry
   tests. A forced pre-fix build must fail the relevant check. Reject
   unexpected fallbacks, missing draws, validation errors and stale pixels.
   Next automate cached versus fresh renders for a pinned mixed scene through
   fractional pan, zoom, a single edit, undo and return. Compare every frame
   during the gesture. A final screenshot misses transient seams.
2. **Measure before optimizing.** Fix motion by sample index, independent of
   elapsed time. Replay the same camera path on a dense vector page, a
   text/emoji page, scientific plots and mixed coax. Split cold first paint,
   steady animation, pan, zoom, isolated recolor, local path edits, complete
   rebuild and idle. Count graph evaluations, tessellations, uploads, buffer
   allocations, draw calls, render passes, shaded area and target bytes.
   Attribute CPU across worker, browser and GPU process. Measure GPU
   completion separately. A priority is eliminating repeated group passes
   during translation without introducing stale compositing.
3. **Compare identical input.** Record resolved path geometry, winding,
   transforms, clip stack, stops, effect parameters and paint order once.
   Feed it to Iron, Vello GPU, Vello Classic, Skia and ThorVG. Compare
   offscreen GPU paths at identical pixel dimensions, color space, alpha
   conventions and equivalent edge quality. Pin revision, build flags,
   backend and AA strategy. Include an explicit support matrix and report
   unsupported cases separately. Measure each engine's preferred retained
   API and a rebuild control. Record translation cost separately. Compare
   end-to-end application paths independently, including parsing, shaping,
   graph evaluation and presentation. CanvasKit, browser Canvas 2D and
   native Skia require separate labels.
4. **Test fidelity beyond agreement.** Use analytic coverage or supersampled
   references on small scenes. Include winding holes, self-intersection,
   cusps, degenerate and huge coordinates, reflections, anisotropic scale,
   close zoom, hairlines, acute joins, cap styles, dashes, fractional text,
   complex scripts, gradient stops, alpha and color spaces, nested clips,
   overlapping opacity groups, blur halos, shadows, images and camera
   cutouts. Report per-object errors on edges and interiors separately,
   worst connected error regions and frame-to-frame flicker. Differential
   fuzz with reproducible seeds and minimize failures into fixtures.
5. **Stress lifetime and portability.** Loop open, edit, resize, pan, zoom,
   hide, show and close. Exercise atlas budget pressure, eviction, resource
   churn, shader cold start, device loss and recovery. Require memory to
   stabilize after warmup and idle work to quiesce. Include real Apple
   Silicon browsers at 1× and 2× through 5K, native Metal, integrated and
   discrete GPUs, WebGL2 and WebGPU. Record power and thermal throttling.
6. **Report performance claims per workload.** Start with five independent
   launches in alternating order. Report p50, p95 and p99, missed presents,
   input-to-display latency, GPU time, memory and paired uncertainty. Increase
   repetitions if intervals overlap the decision boundary. At 120 Hz the
   presentation interval is 8.33 ms. Verify on an actual 120 Hz display.
   Retain the 50% aggregate Chrome CPU reduction goal against the original
   coax binary. Do not infer either result from a faster worker median.
   Agree acceptable quality and speed margins per scene before ranking
   engines. Publish unsuccessful cases alongside wins.
