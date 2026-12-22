# Iron rendering investigation — what the evidence supports

18 December 2026 · Experiments of 17–18 December · Code through `75eef6e9`

**The original renderer choice remains open.** Iron now has a working example of a component keeping geometry on the GPU, a way to reuse static artwork around an animated 3D camera, and measurements of what happens when much of Bevy's renderer is bypassed. None of these establishes which general vector renderer Iron should use, which parts of Bevy it should own, or how to halve the live editor's total CPU consumption.

The clearest product result was on **playing coax at 2× WebGPU**. The first integrated changes reduced aggregate Chrome CPU from 9.94 to 8.19 ms per render update, a **17.6% reduction**. The goal at that density was 4.97 ms. Subsequent experiments changed the workload, the baseline, the measurement or all three. We have no matched start-to-finish result for the final branch against the original build.

This report supersedes provisional conclusions in the [decision sprint](decision-sprint.md) where later tests changed the interpretation. The individual experiment reports linked below contain the methods, raw data links and limitations. The [product plan](../bitter-lesson/mission.md) owns the wider project queue.

**Reading guide** · [Questions](#1-the-questions-we-set-out-to-answer) · [CPU target](#2-how-to-read-the-numbers) · [Vello and Rive](#3-the-general-2d-renderer-question) · [Browser and AA](#4-where-the-browser-time-went) · [Bevy](#5-how-much-of-bevy-is-useful-to-iron) · [Frame profile](#6-the-mixed-frame-from-the-graph-to-the-screen) · [3D components](#7-what-the-reactive-graph-can-do-for-3d-components) · [Scientific plots](#8-scientific-visualization--what-earned-a-place-in-the-product) · [App changes and pan](#9-what-actually-changed-in-iron) · [Open decisions](#10-architectural-conclusions-and-decisions-still-owed)

## 1. The questions we set out to answer

The starting observation was a browser scene reaching about 80 FPS on a 120 Hz M2 MacBook after Iron moved from Vello Classic to Vello GPU, previously called Vello Hybrid. The original scene and machine were unavailable for matched testing. An apparent 80 FPS corresponds to about 12.5 ms between frames. It does not establish 12.5 ms of CPU work or identify the renderer as the cause.

The broader goal was to let Iron's reactive graph determine what changes in a high-quality visual application. A cable should keep its geometry when its jacket changes color. A plot should keep its samples when the camera moves. A colleague should be able to trace a plotted discrepancy to the original measurement, change a parameter and undo the edit. The design must leave room for advanced native lighting and possibly path tracing, while keeping web startup and recurring costs low. Reproducing a visually impressive browser demo by itself would answer little about those requirements.

| Question | What the evidence supports | Still unresolved |
|---|---|---|
| Did switching Vello cause the M2 slowdown? | The current CPU strip preparation can dominate dense dynamic vector work. | No reproduction or matched before/after on that scene. |
| Should Iron adopt or port Rive? | It has a different rasterization strategy and some transform-independent caches. | No completed Rive timing, integration, portability or port-cost study. |
| Should Classic return? | It was the strongest measured general vector backend on dense native controls. | Quality, memory, live captures, browser support and compositor cost. |
| Should Iron remove Bevy? | Bypassing substantial parts of it helped. The live gain was much smaller than standalone results suggested. | No feature-equivalent replacement, release size comparison or decisive test of an independently hosted Bevy renderer. |
| Can the graph eliminate rendering work? | Yes for specific outputs, resource updates, preparation and static surfaces. | A complete validity contract across arbitrary documents, views, materials and edits. |
| Does the new line path solve panning? | It removed all line uploads and coverage passes on the measured warm return pans. | No consistent improvement in whole-worker time. General navigation is still open. |
| Did we reach the CPU goal? | No demonstrated 50% reduction on live playing coax. | A matched rerun of the integrated branch and attribution of the remaining gap. |

**Current engineering judgment.** Keep the working backends available while deciding. There is evidence for specialized scientific primitives and for comparing Classic again. There is insufficient evidence to start a wholesale Rust port, discard Bevy's rendering features, or declare Vello GPU plus caching the permanent solution. These are decisions about how much risk to take today. They are not findings that the incumbents are optimal.

## 2. How to read the numbers

The agreed release criterion was at least **50% less total CPU per rendered frame** for complex animated content like coax. The operational measure was the sum of process CPU deltas in an isolated Chrome instance divided by render sub-app updates. It includes browser, renderer, workers and GPU-service CPU. It is possible to consume 8 ms of CPU across cores in a 4 ms elapsed interval.

| Measurement | What it answers | Common misinterpretation |
|---|---|---|
| Chrome CPU per update | How much CPU the browser processes consumed per unit of output | The elapsed frame time, battery use or GPU execution time |
| Worker frame elapsed | How long the worker spent inside a frame, including waits | CPU saved across the whole machine |
| Synchronous loop time | Cost inside the benchmark's update and submission boundary | The cost of completing or displaying the frame |
| GPU timestamps | Time inside the measured passes or their enclosing span | All uploads, browser composition and display work |
| Serialized completion | Draw start through a fence or queue notification | Sustained throughput, input latency or physical scanout |
| Native drained throughput | Completed offscreen work over the measured interval | Interactive performance inside Iron |

The main browser work used Apple M5, Chrome 158 and optimized Wasm. The original [live baseline](../../benchmarks/render/coax.md) used headless Chrome with ANGLE Metal requested, 1600 × 1000 CSS pixels, a 960 × 714 viewer and three consecutive five-second windows after warmup. Most windows saw about 60 updates per second. A 120 Hz display gives 8.33 ms of elapsed time between presentations. Neither three sub-8.33 ms worker medians nor a 5K drawing buffer proves delivery to that display.

The 5K studies used 5120 × 2880 drawing buffers. The pan study used a different viewport. Some experiments used a headed browser or a main-thread harness. Compare within matched experiments. In particular, **never add the percentages below**. They often remove the same work, start from different builds, or replace different features.

### The original live comparison

[Measurements and reproduction](../../benchmarks/render/coax.md) · [raw results directory](../../benchmarks/render/results/)

| API and density | Baseline → changed Chrome CPU, ms | Reduction | Half-baseline goal, ms | Worker p50, ms |
|---|---:|---:|---:|---:|
| WebGPU 1× | 8.99 → 7.97 | 11.4% | 4.49 | 4.72 → 3.53 |
| WebGPU 2× | 9.94 → 8.19 | 17.6% | 4.97 | 5.46 → 3.68 |
| WebGL2 1× | 8.44 → 8.01 | 5.0% | 4.22 | 4.68 → 3.63 |
| WebGL2 2× | 9.03 → 8.08 | 10.5% | 4.51 | 5.32 → 3.41 |

Goals and percentages use unrounded medians from the raw windows.

The change at `0b769cf2` removed dormant Bevy features and prepass/deferred setup, used one light cluster for the two lights, and retained vector work around the moving camera. The eligible case has one pixel-aligned opaque camera. Static vectors are drawn with an opening, preserving foreground labels and borders. The extra RGBA surface is capped at 16 MiB per eligible view. More complex cases use ordinary texture replay. The comparison measured the bundle of changes, so it cannot price each one.

All eight launches showed motion and restored the paused viewer exactly after undo. Steady vector re-encodes fell to zero while the clock and camera continued. That is a strong example of valid reuse. Earlier WebGL2 picking and spatial scripts also failed on the baseline. Smoke and these image checks do not establish complete picking coverage.

At 1× the remaining gap from 7.97 to half of 8.99 is about **3.47 ms of aggregate CPU per update**. At 2× it is **3.22 ms**. These describe the first integrated build. The final branch has no equivalent four-cell rerun.

## 3. The general 2D renderer question

### What is actually retained?

[Architecture notes](architecture.md) · [earlier strip investigation](../archive/vello-hybrid-migration-scope.md) · [current tile compositor](../../src/vector/raster.rs)

Iron already retains document objects, dependencies, spatial information, recorded drawing commands and selected raster tiles. These eliminate different kinds of work. A cached path may avoid rebuilding an outline while still requiring fresh device-space coverage. A cached image may avoid both and still need compositing. A resident vertex buffer may accept a camera matrix change with almost no CPU work while the GPU redraws millions of pixels.

Vello GPU transforms and flattens paths, calculates winding and antialiasing coverage in device space, and generates sparse strips for GPU execution. Its four-pixel restriction matters specifically for **reusing prepared strips**. Whole-pixel horizontal movement and vertical movement by a multiple of four pixels are possible in principle. A one-pixel vertical shift can change which rows contain edges and which gaps can be filled. Fractional movement changes coverage. Zoom changes flattening tolerances. The old recording API was removed. There is no general public operation in the tested version for freely transforming those strips.

An atlas holds finished pixels. Iron can position those tiles at individual pixels, resample them in motion and bake again at the settled scale and phase. This costs memory and can temporarily soften edges. Iron currently emits textured rectangles through Vello for composition. A separate compositor could move a surface independently of that scene rebuild, but its integration and benefit remain unmeasured. We have no evidence about Figma's internal implementation or a matched Figma comparison.

### Classic was a serious contender on native Metal

[Native backend comparison](../../benchmarks/render/vector.md) · [raw two-order results](../../benchmarks/render/results/m5-vector.json) · [standalone reproduction archive](../../benchmarks/render/metal-control.tgz)

One shared wgpu device, 2048 × 1536 offscreen target, ten warmups and 60 measured frames. The first five workloads used 10,000 objects. These are run A mean completed milliseconds and median preparation times. Run B reversed backend order.

| Scene | Vello GPU 0.3 completed | Classic 0.12.1 completed | CPU preparation GPU / Classic |
|---|---:|---:|---:|
| Rotate | 6.88 | 1.25 | 5.87 / 0.76 |
| Deform quadratic curves | 7.02 | 1.25 | 6.11 / 0.69 |
| Stroke | 31.78 | 2.44 | 30.78 / 1.16 |
| Transparent overlap | 14.65 | 2.35 | 12.06 / 0.90 |
| Clip | 6.71 | 1.26 | 5.79 / 0.70 |
| Small Iron SVG export | 0.27 | 0.57 | 0.11 / 0.02 |

Across both orders Classic was **4.25–13.21× faster** on the dense cases. Stroke preparation alone consumed 30.78 ms in Vello GPU while its measured Metal execution took 1.69 ms. That is a concrete workload where optimizing presentation alone would miss the dominant cost.

The small export had just 17 calls and omitted a shadow and clip. Vello GPU won there. Device allocation snapshots including the target were 15–40 MiB versus Classic's 180–184 MiB. These were neither peaks nor total process memory. The alpha difference exceeded 16 byte levels on 4.53% of curve pixels and 2.32% of stroke pixels. Classic's conversion to premultiplied output for comparison occurred outside timing. Live Iron tiling, masks, mixing with camera textures and browser behavior remain unpriced.

**Implication.** Classic is the existing general renderer to beat on dense native content. A new renderer should be compared with both Vello variants. Automatically choosing a backend by path count would ignore memory, changed area, path complexity, motion and cache reuse.

### Rive was the most consequential missing comparison

We began with a testable claim that Rive might keep more useful geometry resident across transforms. The source review establishes some mechanisms, with different answers at different layers.

- [RiveRenderPath](https://github.com/rive-app/rive-runtime/blob/84489f7662fe8bd52ccc40720386e0778c095887/renderer/src/rive_render_path.cpp) keeps local path information and can cache a triangulator across draws for eligible unchanged paths. This could benefit repeated transformations.
- [RiveRenderer::drawPath](https://github.com/rive-app/rive-runtime/blob/84489f7662fe8bd52ccc40720386e0778c095887/renderer/src/rive_renderer.cpp#L254) and [PathDraw::Make](https://github.com/rive-app/rive-runtime/blob/84489f7662fe8bd52ccc40720386e0778c095887/renderer/src/draw.cpp#L991) still construct draw work, consider scale and coverage mode, and use supplied or computed pixel bounds. The renderer has CPU work for tessellation planning alongside GPU algorithms.
- [RenderContext](https://github.com/rive-app/rive-runtime/blob/84489f7662fe8bd52ccc40720386e0778c095887/renderer/src/render_context.cpp#L407) rewinds draw lists and transient allocation state. Retaining the artboard or triangulation does not establish that a whole camera pan becomes one uniform write.

The upstream shader build failed after generation because the installed Apple tools could not find the Metal compiler, error 72. [Exact blocker and command](../../benchmarks/render/vector.md#local-reproduction-and-rive-blocker). **There was no Rive timing.** No browser alternative completed either. The failed build says nothing about rendering speed. The original sprint excluded doing a port while explicitly requiring a comparison. We let that comparison go unfinished.

Four distinct investment choices remain. Embedding upstream C++ would preserve the most upstream behavior but entails build, Wasm, texture sharing and submission integration. A Rust port adds ownership of shaders, backend-specific synchronization, blending, tests and future upstream changes. Adopting selected algorithms makes sense only if a measured win can be attributed to something portable. Building a general renderer also means owning arbitrary fills, self-intersections, joins, clips, masks, opacity, gradients, text integration and edge quality. No source inventory, licensing review of all dependencies, staffing estimate or feature-equivalent prototype supports a reliable port estimate yet.

The decisive comparison is the **same recorded Iron artwork** under unchanged replay, camera pan, zoom, sparse transforms, paint-only edits and real deformation. Count per-path CPU visits, generated geometry, uploads, GPU passes, memory and image differences. Establish whether Iron can deliver the same target texture on the web. A fast Metal-only result cannot settle the original browser problem.

## 4. Where the browser time went

### Why a cube can cost milliseconds

[Replay attribution](../../benchmarks/render/coax3d/cpu.md) · [matched JavaScript and Rust controls](../../benchmarks/render/coax3d/comparison.md) · [external reports and their limits](../../benchmarks/render/coax3d/scale.md)

A replay of 60 captured coax inputs let us remove live model work and vary what reached the canvas. The following are **aggregate Chrome CPU ms per update**.

| Work performed | Headless | Windowed |
|---|---:|---:|
| Worker ticks without GPU commands | 1.17 | 1.75 |
| Empty encoder and queue submission | 1.88 | 2.26 |
| Camera offscreen | 2.19 | 2.45 |
| Camera and composition offscreen | 2.40 | 2.81 |
| Present a previously composed texture | 4.50 | 4.75 |
| Full replay to canvas | 4.86 | 4.25 |

Presenting a cached image kept much of the cost. In the windowed run full replay even came in below cached presentation. This makes a fixed “presentation tax” inferred by subtraction unreliable. The result establishes that eliminating scene work can leave significant browser work.

In a separate standalone JS worker, idle ticks cost 0.35 ms headless, a changing clear 3.19 ms and a lit rotating cube 3.03 ms. In a window they cost 0.42, 3.62 and 3.71 ms. A clear and a cube can be close because they both update a visible canvas. The evidence does **not** support a universal 5 ms cost for Three.js. Public reports vary by Chrome version, power state, platform, renderer and scene. Reports of FPS cannot independently verify process CPU.

A separate Three.js cube comparison measured 3.48 ms GL and 4.76 ms WebGPU across processes while the synchronous calls took only 0.23 and 0.57 ms respectively. This helps explain why the workload could look inexpensive in a JavaScript profile.

The matched coax replay took 4.61 ms in Rust/wgpu and 4.46 ms in JS WebGPU headless, 4.78 and 4.70 ms windowed. Fusing composition into the canvas took 4.51 and 5.08 ms. Neither rewrite yielded a reliable large gain. Separately, keeping live main schedules while suppressing camera capture and drawing still consumed 4.73 and 5.70 ms. Those live and replay controls overlap in browser work. Adding them would double-count it.

### Was WebGL2 hiding work on another thread?

[Process cross-check and implementation references](../../benchmarks/render/coax3d/post.md)

Chromium routes WebGL through its GL command decoder and ANGLE on this Mac. WebGPU uses Dawn's client and service. Both can do work outside the caller. The benchmark sampled cumulative user and system CPU across Chrome processes and checked macOS process times for the same PIDs. Across 66 windows the median absolute discrepancy was 0.052 ms per tick.

With Three's common renderer and AA off, the renderer processes consumed 1.64 ms on GL and 1.65 ms on WebGPU. GPU-process CPU was 2.60 versus 3.91 ms. That accounts for about 1.31 ms of the 1.46 ms total difference. The GL advantage in this comparison survived the wider accounting. It did not generalize to Bevy GL. WindowServer activity was substantial and shared by the desktop. Its measurements did not reveal a consistent offsetting increase. No conclusion about total energy, all kernel work or GPU utilization follows.

### Why the Three.js 5K example looked so different

[Matched Littlest Tokyo reductions and API audit](../../benchmarks/render/coax3d/stack.md) · [AA sweeps](../../benchmarks/render/coax3d/post.md) · [thin line controls](../../benchmarks/render/coax3d/controls.md)

The reference used Three's classic WebGLRenderer and browser canvas antialiasing. The harness reproduced the animated scene at a 5120 × 2880 backing size with 79 indexed draws, about 60 ticks/s and 9.65 ms serialized completion. The matched experiments then froze a pose, sampled colors at vertices, removed animation, environment and shading, and reduced 141,802 triangles from 71 draws to one, then to a single triangle. Only the Three reference ran the complete animated model.

| 4× MSAA path | Merged city completion, ms | Triangle completion, ms |
|---|---:|---:|
| Three classic GL | 5.45 | 5.30 |
| JS direct GL | 6.15 | 5.70 |
| Rust/wgpu GL | 9.20 | 9.25 |
| Bevy GL | 10.40 | 10.65 |
| JS WebGPU | 4.10 | 3.10 |
| Rust/wgpu WebGPU | 5.15 | 4.40 |
| Three WebGPU | 7.40 | 5.90 |
| Bevy WebGPU | 9.00 | 10.40 |

Reducing geometry left much of the difference intact. Three classic drew to the antialiased default GL framebuffer. The measured wgpu GL path resolved a multisampled offscreen framebuffer, copied with a vertical flip for presentation, and used fences and flushes. A JS control performing just an explicit resolve took 9.00–9.30 ms. Adding the flipped copy gave 9.00–9.25 ms. Added synchronization gave 9.30–9.60 ms. The expensive change was already present at the first resolve. Browser work on the default framebuffer may occur after the fence. These results neither isolate a driver mechanism nor justify dropping required synchronization.

On WebGPU the raw JS and Rust controls each used one matrix write, one pass and one submit. The synchronous Rust loop was 0.25–0.26 ms versus 0.13–0.15 ms for JS with MSAA. The gap includes input handling and bindings. Bevy WebGPU showed fifteen writes, three compute pass beginnings, two render passes, two submits and an additional draw. Three WebGPU also added a pass, submit and draw. Calling the same API does not imply the same sequence of operations, format conversions or attachment sizes.

### Anti-aliasing is a target-specific decision

Separate 5K test, one moving unlit 1,024-triangle surface. Values are milliseconds. The first two columns measure serialized completion. The last two use GPU pass timers within each renderer. GL elapsed queries and WebGPU timestamp spans cover different boundaries.

| Renderer | Completion off | Completion 4× MSAA | FXAA GPU | SMAA GPU |
|---|---:|---:|---:|---:|
| Bevy WebGL2 | 8.00 | 12.05 | 11.74 | 12.43 |
| Bevy WebGPU | 6.20 | 8.15 | 6.36 | 11.01 |
| Three classic GL | 4.00 | 5.00 | 5.52 | 8.23 |
| Three WebGPU | 6.75 | 7.15 | 7.86 | 13.43 |

Three's common renderer on GL went from 5.70 to 12.05 ms with 4×. Even within Three, the framebuffer path mattered. Bevy GL scaled worse than Bevy WebGPU. A 1.5× supersampling experiment drew 2.25× the pixels and relied on browser filtering. It cannot establish equivalent reconstruction quality. On thin 3D ribbons the coverage check rose from 62.25% with AA off to roughly 100% with 4×, and 97.39% with supersampling. The check counted surviving marks. Blur, motion stability and perceived quality need separate evaluation. FXAA and SMAA presets also differed across engines.

Vello already applies analytic coverage to vector paths. The thin-ribbon fixture bypassed it. The defensible editor decision is to leave global MSAA off for now, measure the **actual visible 3D embed dimensions** and test AA there. No study reproduced the user's physical display, power conditions or 30 versus 60 FPS result.

## 5. How much of Bevy is useful to Iron?

### Why there are two worlds

[Bevy responsibilities and source references](../../benchmarks/render/coax3d/bevy.md) · [empty host control](../../benchmarks/render/host.md)

The main world holds simulation and application state. Extraction makes selected state available to a render world with GPU-specific resources, material bindings, views, visibility, sorted phases and prepared draws. This separation supports different resource lifetimes and can support pipelining. Iron's own graph already determines much of the application's demand and data dependency structure. It does not by itself know which GPU pipeline is compiled, which transparent object is in front, or whether an attachment is still usable.

The empty WebGL2 host measured 0.107 ms active thread CPU on demand, 0.461 ms forced and 0.002 ms direct JS. Logging removal showed no consistent gain. The matched draw used a separate canvas and a minimum-plugin control failed. The study could not price real PBR extraction, startup savings or the download cost of a smaller engine. The proposed 30% release download or startup criterion remains untested.

### Three different ways of removing work

**1. Replace the camera or host.** The [direct Rust/wgpu prototype](../../benchmarks/render/coax3d/README.md) drew 11 triangle draws including four translucent ones, 66,504 indices, updating four object records totaling 640 bytes during steady playback. It retained geometry, approximated GGX shading and exposure, and reproduced the selected camera closely. It lacked general texture, shadow, transparency sorting and lighting parity. Pinned replay repeatability and a mean RGB error of 1.93/255 against the reference are different checks.

| Live path | Chrome CPU at 1× | Chrome CPU at 2× |
|---|---:|---:|
| Trimmed Bevy | 7.92 | 7.88 |
| Direct camera, Bevy host | 6.92 | 7.52 |
| Direct camera and window, live main schedules | 6.84 | 6.97 |

Bypassing rendering saved 13.7% and 11.6% versus this trimmed baseline. The last row retains live main schedules. It is not a Bevy-free editor. On frozen replay, the corresponding hosted versus bare difference was 2.81 and 1.88 ms. That also changed composition and submission. At 2× the bare worker took 0.30 ms while GPU-process CPU took 3.83 ms.

**2. Remove stages incrementally.** The [pipeline cuts](../../benchmarks/render/coax3d/cuts.md) held the Bevy device and surface constant. In the single-sample merged scene, synchronous time was 2.08 ms by default, 1.89 after plugin and fixed-loop trimming, 1.94 with CPU mesh preparation, and 2.07 rendering the opaque phase directly. Removing an intermediate pass could help completion without reducing synchronous work. Main schedules with the reference draw took 0.87 ms. The warmed unlit draw skipping both schedule groups took 0.42 ms. Bare Rust was 0.23 ms.

The narrow path crossed the 0.5 ms loop target by skipping behavior. CPU preparation trades away GPU preprocessing and associated culling. Direct opaque output skips transparency and postprocessing. Bypassing extraction means changes must still be preserved until consumed. A periodic full update can leave a stale frame. Startup plugin selection, switching active views and validating previously prepared work are three distinct decisions. A plugin that installs pipelines and resources cannot generally be toggled per tick like a draw.

**3. Reuse Bevy's prepared phase.** The [graph-driven prototype](../../benchmarks/render/coax3d/delta.md) used public Bevy APIs. One Iron transaction changed a driver, a formula produced the bound value, and known destinations identified affected slots and views. A phase is the ordered set of draws for a view and stage, including the pipelines and bindings needed to issue them. The test retained that work and still executed the draws.

| Across 20 standalone workloads | Synchronous loop, ms | Chrome CPU, ms |
|---|---:|---:|
| Full update | 2.458 | 6.649 |
| Skip main schedules | 2.200 | 6.260 |
| Render update alone | 1.860 | 5.791 |
| Replay prepared phase with changed ranges | 0.566 | 4.180 |

This is where the striking **77% loop reduction** came from. Aggregate CPU fell about 37%. These are descriptive medians across different workloads. The test used fixed topology, precomputed membership, a single driver and explicit mode selection. It checked 300 CPU windows, 320 discovery samples and 208 captures. Material, light, camera, visibility and removal tests exercised returning to full preparation. The exercise showed where a reusable abstraction could live. It did not determine which arbitrary editor frames can safely use it.

### Sparse changes, dense changes and draw calls

[Mesh scaling](../../benchmarks/render/coax3d/scale.md) · [packed writes and draws](../../benchmarks/render/coax3d/updates.md) · [packed material in Bevy](../../benchmarks/render/coax3d/inside.md) · [rigid controls](../../benchmarks/render/coax3d/controls.md)

- With one dense mesh, Three GL, Three WebGPU, direct Rust and Bevy used 3.33, 4.41, 4.28 and 6.48 ms aggregate CPU. With the million triangles divided among 1,024 tiles, these became 7.15, 7.35, 6.40 and 6.37 ms. Direct Rust's shorter loop coexisted with higher GPU-process CPU. The engine ranking changed with object count.
- Grouping the direct implementation's writes alone helped little. Grouping draws as well saved about 35% at full update. In Bevy the packed material reduced 1,024 indexed draws to one but increased total CPU. One unprofiled comparison went from 6.473 to 6.907 ms while the loop shortened from 3.424 to 2.971 ms. Standard merged geometry also raised GPU-process cost. Fixed versus indexed slots differed little. No single shader operation explained the result.
- At 100,000 slots a single change could upload 16 bytes instead of 1.6 MB. Adjacent and scattered 1% updates each moved 16 KB, respectively in one and 1,000 calls. Scattered updates could be slower than a full upload. With all lists changed, scanning was about 4.5× faster than individual lookups. The graph should identify exact changes. The renderer should decide how to batch them.
- Merging can remove individual culling, identity and picking. Fixed topology, a common material and all-visible geometry favored the probes. A scientific editor still needs stable selection and independent changes even if it combines draws.

### Why replay helped much less in the editor

[Live phase audit](../../benchmarks/render/coax3d/validity.md) · [prepared replay and two 2,048-mesh grids](../../benchmarks/render/coax3d/retained.md)

Across 179 transitions at each density, seven opaque cutaway draws kept their tracked inputs. Four transparent pulses moved every frame. Material handles changed on 51 transitions. Sort distances changed on 93 or 94, actual order once per run. View and mesh binding objects changed on every transition. Stable draw membership was insufficient evidence for replaying yesterday's GPU bindings. The editor audit saw 19 bind-group creations, 13 writes totaling 13,860 bytes, seven render passes, two compute passes and two submissions per frame. Object identity alone cannot prove a new backing allocation.

Freezing the camera reduced median Chrome CPU by only 1.9–4.1%. Live replay instead validated inputs, updated mesh uniforms, recomputed transparent depth and ordering, reacquired attachments and executed Bevy's renderer. The matched full path used the same CPU mesh builder. It is the appropriate control for isolating preparation.

| Scene | Full → replay Chrome CPU, sweep A | Full → replay, sweep B | Worker p95 full → replay, sweep A |
|---|---:|---:|---:|
| Coax | 7.41 → 6.91 | 6.73 → 6.28 | 4.29 → 4.58 |
| Static grid | 7.41 → 7.31 | 7.42 → 7.05 | 4.30 → 5.28 |
| Moving grid | 7.48 → 7.05 | 7.59 → 6.83 | 4.56 → 4.91 |

Replay handled 2,391 of 3,335 decisions in replay windows, **71.7%**. All 36 live image pairs matched. Coax CPU fell **6.8% and 6.7%** against matched full preparation. One of four adjacent pairs regressed in each sweep. Typical worker frames improved, tail latency did not reliably improve. The moving grid changed 32 transforms per frame and did not evaluate 2,048 independent formulas.

The graph was already informative enough to skip preparation in many cases. Missing 3D components cannot explain all remaining time. Replay retained the rest of the editor, actual draws and presentation. A high hit rate matters only in proportion to the work each hit avoids.

## 6. The mixed frame, from the graph to the screen

[Interactive flame profile](../../benchmarks/render/results/frame.html) · [instrumentation and caveats](../../benchmarks/render/frame/README.md) · [controlled omissions and composition tests](../../benchmarks/render/frame/split.md)

The profile at `c8fb5a5b` animated a 28 × 14 rectangle above playing coax. Motion checks confirmed changes in both the camera and marker bands. There were 278 measured worker entries and 603 named scope paths. The instrumented binary showed about 3.6% apparent timing overhead including drift. The profile groups siblings by cost. Horizontal placement within a group does not show execution order.

### What “Bevy time” included

Exclusive ownership of a **4.822 ms mean worker entry** in this particular instrumented run follows. Libraries are charged to their calling system.

| Owner | Mean ms | Interpretation |
|---|---:|---|
| Iron systems, including Vello | 2.771 | Document, interaction, preparation and drawing work initiated by Iron |
| Bevy systems | 1.428 | Includes 0.444 in PBR, with other rendering and app services |
| Conditions and dispatch bookkeeping | 0.082 | Directly attributed executor overhead |
| Applying deferred work | 0.117 | Includes actual mutations |
| Unassigned schedule time | 0.350 | Setup, instrumentation and work between measured scopes |
| Other wrapper time | 0.074 | Remaining worker boundary |

The render-world subtree was 2.623 ms and overlaps these rows. Calling it all Bevy overhead would count Iron's own systems. Calling the 0.082 ms the entire cost of using Bevy would miss unnecessary work performed by real systems. The opportunity is to avoid invoking systems whose outputs are still valid, with evidence that all their responsibilities are covered.

### Which bars can go away?

| Profile location | Observation | Defensible treatment |
|---|---|---|
| Vector preparation, 1.244 ms | Fills 0.721, strokes 0.457. In the audit, 78 of 79 post-cull visits repeated the previous transform and encoding inputs. | Strong reuse candidate. Separate changing content where ordering and blend semantics allow. A changing camera texture still needs fresh pixels. |
| Display list, 0.360 ms | A tiny moving mark could trigger work across the view. | Give independent outputs their own placement and validity. A separate recording only solves part of this. |
| Two timeline sites, 0.112 ms | All 556 calls returned unchanged. | Redundant in these entries. A versioned plan must still handle focus, scrub, edits, overrides and theme. |
| Selection overlay and tilemap index, 0.028 and 0.002 ms | Omission alongside timeline checks matched two settled poses. | Small under these conditions. No evidence that arbitrary interactions can skip them. |
| Advance and queries, 0.211 and 0.280 ms | Clock and signal outputs drove visible pulses. A separate post-tool scan issued nothing. | Preserve the visible result. Avoid dead scans only if same-frame edits still reach consumers. |
| Extraction, 0.336 ms | Some inputs remained stable while pulse transforms changed. | Reuse selected preparation with fresh resources. Full omission needs a trustworthy change contract. |
| Core3d, 0.153 ms | Records a pass for visible 3D content. | This measures a subset of the CPU work. The GPU still executes the pass. |
| Transparent drawing and composition | Pulses moved and could exchange depth order. | The current image must reflect their new positions and order. No particular implementation cost is unavoidable. |

Holding the marker still reduced worker elapsed from 4.783 to 3.462 ms and encoding from 1.365 to zero. Chrome CPU moved from 8.771 to 8.339 ms with overlapping ranges. In separate timestamp windows the pass count fell from 18 to nine and the measured span from 1.573 to 0.852 ms. A frozen marker is a diagnostic change to the output. It cannot serve as a correct optimization.

### Why lowering the sampling threshold appeared to work

The raster planner found 100 candidate commands in two cold runs and initially estimated 0.20 ms, below the animated threshold of 0.50 ms. Its rate estimate required 100 **live** commands. Culling and the camera opening left just 78. One recording had 17 commands but a complexity weight of 1,745. Eligibility considered complexity while the timing estimate counted commands. The estimator could remain wrong indefinitely.

Lowering the minimum to 32 or to one activated 22 tiles on one 16 MiB page. Worker time fell from 4.89 to 3.79 ms and 4.91 to 3.83 ms respectively. Both settings observed the same 78-command population. Neither demonstrated that a one-command sample is reliable. Once the expensive work is cached, the remaining live work is also a biased sample of its cost.

There are two decisions here. **Validity** asks whether the output still represents its inputs. The graph, camera, clip, paint, ordering and resource revisions can answer that. **Profitability** asks whether another surface, upload, bake and composite cost less than repeating the work. Actual reuse, measured cost and memory pressure matter. A guessed threshold must never decide whether old pixels are correct.

### The most instructive correctness failure

A partition-only probe reduced worker time modestly but left main encoding at 1.28 ms versus 1.25 ms. A separately rendered foreground brought main encoding to zero. Compositing it through an editor quad changed 28 edge pixels by up to 68 channel levels. A fused shader combining premultiplied encoded colors before linear conversion fixed that difference.

Then the camera was paused. Three edits updated the foreground texture while the screen continued showing the first pose. The camera had been the only input waking composition. Connecting both inputs restored exact RGB at four moving poses and four fixed-camera edits. In the corrected comparison worker time fell from 4.67 to 3.33 ms, p95 from 5.40 to 4.09 ms and Chrome CPU from 8.78 to 7.44 ms, about **15%**.

The implementation borrowed an empty selection surface and assumed a particular final layer and camera. It remains a diagnostic build. The reusable result is the dependency rule. **Every input capable of changing visible output must invalidate its consumer, even when the consumer's other inputs are asleep.**

### Other attractive explanations that failed controls

- A [live graph trace](../../benchmarks/render/coax3d/inside.md) saw 542 ticks, one signal answer per tick, no physics or cutaway answers and zero mesh rebuilds. Early and late sync covered different nodes. Combined materialization was about 0.05 ms. Blindly removing either scan risks missing real changes.
- [Timeline reuse](../../benchmarks/render/coax3d/controls.md#live-timeline-reuse) skipped 1,208 checks and cut combined sync elapsed from 0.254 to 0.111 ms. Chrome CPU moved from 6.982 to 6.955 ms with overlap.
- All 128 full preparations in a separate 460-decision playback audit coincided with a material-only key change. Freezing material assignment produced 460 hits, changed appearance and gave no clear CPU gain. This identifies a reason for misses without proving that removing them will pay.
- With one pinned JS replay pose, no writes, a single 1,760-byte write, eleven small writes, an extra empty submission and nine empty compute passes all gave overlapping CPU ranges. Empty commands cannot price real passes.

## 7. What the reactive graph can do for 3D components

[Paused-edit experiment](../../benchmarks/render/coax3d/validity.md#paused-document-edits) · [component design](../specs/component-3d.md) · [first product check](../bitter-lesson/mission.md#first-3d-check--fine-grained-reactivity-on-the-coax-cutaway)

Steady animation and editing the model exposed **different problems**. Motion already reused cable meshes. A paused parameter edit could still send megabytes of output from the cutaway kernel.

| Paused edit | Original answer | Nested full record | Five consumed fields | Rebuild requests in each variant |
|---|---:|---:|---:|---:|
| Frequency | 3.60 MB | 3.60 MB | 0 | 0 |
| Length | 3.60 MB | 3.60 MB | 3.60 MB | 4 |
| Cable | 3.78 MB | 3.78 MB | 3.78 MB | 8 |

Sizes are reserialized incoming answers, possibly including memo hits. They are not GPU upload bytes. Requests can count one node twice. Passing just T, Th, Tc, eps and cable eliminated the frequency answer while preserving the scene hash. A wrapper changing query chaining alone did not. Both nested variants also doubled signal answers on edits, so the wrapper should stay experimental.

The next component check has a concrete user-visible outcome. Place two cables, change one jacket color, and verify that the other instance, both geometries and existing selections survive. Cable, jacket, shield, dielectric and core need stable identities. Geometry, material parameters, textures and transforms should have independent dependencies. Frequency should update pulses without requesting a cutaway. Length should reuse geometry wherever valid. A proposed 201-sample RGBA texture is 804 bytes. That is a design example, not a measured production update.

Iron has named outputs and 3D scenes. [Composition code](../../src/iron_document/src/compose.rs) still rejects general component placement in a 3D page at the studied revision. Nested groups, slots, kernel-backed templates, picking, overrides, undo and independent instances are still product work. Retaining these identities would also let a future native quality renderer consume the same scene. No GI or path-tracing implementation was evaluated, and keeping Bevy does not guarantee either capability.

## 8. Scientific visualization — what earned a place in the product

### First principles tested on the GPU

The [native polygon control](../../benchmarks/render/README.md) used 10,000 fixed-topology 16-sided stars, a shared index buffer and one instanced draw with 4× MSAA. In run A, rotating one took 0.23 ms retained versus 5.33 ms rebuilding the Vello scene. Rotating all took 0.30 versus 6.24 ms. Recoloring all took 0.28 versus 5.36 ms. Deforming all took 0.40 versus 5.98 ms. The 100,000-object capacity check was 1.49 versus 37.16 ms, with increased image error. Star-shaped geometry guaranteed a valid triangle fan. Vello did not get Iron's normal sparse chunk reuse. These numbers do not generalize to compound paths or text.

The [browser scientific controls](../../benchmarks/render/coax.md#scientific-controls) showed why retention alone is insufficient. Rewriting 100,000 moving discs took 2.0 ms median completion. Panning one million resident discs uploaded only 16 bytes and took 10.8 ms. Translating a reduced million-sample trace and recoloring a 2048² scalar texture each took 0.3 ms. The trace first spent 2.5 ms finding ordered extrema. Density aggregation and resolution-aware representation matter when the GPU must still draw far more than the display can distinguish.

### What each successive experiment established

The following studies used diagnostic code. Most involved an animated 3D neighbor, synthetic signals and constrained trace layouts. Their results explain design choices. They do not describe all capabilities of the new component.

| Study | Finding | Consequence |
|---|---|---|
| [Interleaved plot surfaces](../../benchmarks/render/plot/README.md) | At 16,384 points per trace whole-pixel translation saved about 33% Chrome CPU. Fractional motion and cursor-only cases had no general win. | Separating placement from coverage is valuable. Surface allocation and painter order matter. |
| [Specialized WebGPU drawing](../../benchmarks/render/gpu_plot/README.md) | Dense fractional motion saved 34% CPU, incremental updates 33%. GPU span grew about 0.39 ms and edges differed. | Offloading work can trade CPU for GPU and image differences. |
| [Retain the producer's samples](../../benchmarks/render/series/README.md) | At 65,536 points per trace Chrome CPU was 23.57 ms Vello, 8.03 GPU via paths and 7.61 retained. The last step cut display-list time from 1.469 to 0.085 ms. | Most of the 68% total saving came from specialized drawing. The extra 5% CPU difference had overlapping windows. Smaller streaming regressed 11%. |
| [Resolution-aware geometry](../../benchmarks/render/resolution/README.md) | Half-pixel intervals cut a large GPU span from 7.01 to 1.38 ms. Spikes and picks survived, rapid reversals differed. | Keep source samples exact. Evaluate visual error as well as throughput. |
| [Retained multiscale levels](../../benchmarks/render/multiscale/README.md) | Zoom uploads disappeared. Five levels cut the steep-pulse span from 2.59 to 1.67 ms. One fine level was competitive on zoom worker time. | Extra levels pay for some shapes and views. |
| [Fragmentation](../../benchmarks/render/fragmentation/README.md) | 258 plot draws became three with no consistent time win on three traces. GPU gathering moved 9,096 bytes versus 632,804 for CPU packing across 128 edits. | Bandwidth and time are distinct. |
| [Many independent series](../../benchmarks/render/many/README.md) | At 100 edited traces, 25,600 draws became 100. Plot GPU time fell from 8.78 to 4.98 ms with CPU packing or 4.65 with GPU gathering. Chrome CPU was 9.56, 6.82 and 7.85 ms respectively. | Bound draw count at scale. The fastest GPU variant did not minimize CPU. |
| [Coverage and dirty gathers](../../benchmarks/render/coverage/README.md) | Clipped segments still cost work. One edited series took 9–12 µs of preparation. Dirty gathering did not reliably cut total CPU. | Avoid submitting unnecessary segments when possible. |
| [Per-view resolution](../../benchmarks/render/view_lod/README.md) | At 1× the selected level removed 18% of smooth and 70% of pulse segments. All 600 picks passed. Eager maintenance raised 100-edit preparation from 368 to 1,403 µs. | Resolution belongs to the view. Samples and identity belong to the producer. |
| [On-demand refinement](../../benchmarks/render/demand/README.md) | In a separate comparison 100 edits took 365 µs fixed, 1,310 eager and 560 on demand. Pulse GPU time was 15.09, 9.50 and 9.47 ms. Building intermediate levels during zoom introduced extra work. | Keep the fine data current. Build reusable overviews on demand and defer intermediate levels while navigating. |

The scientific requirement goes beyond throughput. An envelope can preserve an extremum while changing the apparent path between samples. A credible scientific view must keep original indices, gaps, units, provenance, revision and annotation alignment, and permit inspection after save and reload. The benchmark pick checks cover only part of that contract. The planned colleague-to-colleague comparison of measured, recorded and simulated traces is still open.

## 9. What actually changed in Iron

The branch contains many more experiments than app changes. Two commits made the main production-path changes discussed in this report. “Production path” means ordinary application code on this branch. It does not imply release or merge.

| Revision or location | Status | Boundary |
|---|---|---|
| `0b769cf2` | Ordinary app | Trimmed Bevy configuration, retained eligible vector scenes and static artwork around a moving camera. |
| `9d059508` through `c8fb5a5b`, selected probes | Optional or benchmark-only | Direct camera, command audits, alternate schedules, prepared replay, graph and grid studies. Standard Bevy PBR still renders the ordinary editor. |
| [Frame and plotting probes](../../benchmarks/render/) | Diagnostic builds and harnesses | Detailed timers, foreground split, synthetic packed traces, level selection and refinement. Several patch disposable source archives. |
| `75eef6e9` | Ordinary app | Resolved series primitive, typed display-list shape, device-local edge buffers, coverage pass, tile bindings and linear solid `std:plot_line` integration. |
| [3D component specification](../specs/component-3d.md) and proposed `ui.series` helper | Design | No general 3D component placement or public JS series helper implemented by these commits. |

### How the line travels from a component to the screen

1. [The standard definition](../../src/iron_document/src/std/plot_line.xml) reads the parent frame and the named X and Y columns. For an eligible solid, unsmoothed linear line it binds a series record directly to the path. The fallback kernel receives a constant empty input in that case. Dashed, smoothed and nonlinear lines keep the existing kernel. The parent plot still computes axes and labels, and its automatic series use a separate path.
2. [Graph resolution](../../src/iron_document/src/graph.rs) produces a [typed series](../../src/iron_document/src/retained.rs) with immutable shared columns, source bounds, ordering and a separate placement. Unchanged allocations let a new placement reuse source analysis. Gaps split runs. Ordered X narrows nearest-segment search to a candidate interval. Unordered X uses a scan. The primitive can return an original sample index. The ordinary shape hit test consumes a Boolean. A full scientific inspection UI remains separate work.
3. [Geometry](../../src/iron_document/src/geometry.rs) can lazily create an ordinary outline for other consumers. [Materialization](../../src/document_bridge/materialize.rs) and the [display list](../../src/vector/display_list.rs) carry the reference through the normal stroke command. This preserves where it occurs among other paint operations.
4. [The GPU cache](../../src/vector/series.rs) keys geometry by the two column allocations. Each edge carries two XY endpoints, rebased before conversion from f64 to f32. A changed snapshot is scanned on the CPU. Matching edge counts permit uploading only the changed span. If another view needs the old buffer, unchanged prefix and suffix can be copied on the GPU. This is **snapshot comparison**, not an end-to-end range publication protocol. An early origin change, new length or changed gap pattern can affect many edges.
5. [The shader](../../src/vector/series.wgsl) draws two triangles per edge and evaluates distance to the round stroke. Maximum blending avoids accumulating alpha at self-overlap within a stroke. Distinct strokes get separate cropped premultiplied surfaces. [Vello integration](../../src/vector/hybrid.rs) uses them at the recorded position, including in [tile bakes](../../src/vector/raster.rs). Unsupported transforms, styles or excess coverage beyond the 64 MiB per-target budget use the outline fallback.

The production path has one resolution level. Its full edge payload, per-stroke surfaces and CPU comparison can still be expensive. The 100-series studies used different packing, shared channels and restricted ordering. Their performance cannot be assigned to this implementation. Stable producer identity across replacement allocations, explicit revisions, independent view lifetimes and device recovery still need work. Existing documents embed definitions. New placements in a document containing an earlier imported definition can keep using that copy.

### What the final pan test proved

[Browser harness](../../.claude/skills/run-iron/retained-line.mjs) · [eight timing windows](../../benchmarks/render/retained-pan.csv) · [integration notes](retained-series.md)

Two different-size plots in **one panel** shared one five-point source. A 64-byte initial geometry write served both. Editing the interior sample changed its two incident edges, requiring a 32-byte write. Undo and redo restored the expected counts and centroids of colored pixels. WebGPU instrumentation observed the writes. WebGL2 exercised the pixel checks. The native suite passed 689 tests with nine ignored. Both browser smoke runs passed six assertions. This does not prove first-frame freshness, arbitrary selection, cross-panel lifetime or pixel equivalence between renderers.

For dense navigation, two plots shared 16,384 samples beside coax. One 262,128-byte edge upload served both. The reference used the fixture's embedded definition. The candidate detached the line import tag in a disposable session and placed the new definition. The saved file was unchanged. Camera motion was 120 × 60 physical pixels over 60 input steps at DPR 1, then back. Plot-internal domain changes and canvas navigation are distinct. A document test verified that an internal pan changed placement while retaining both source allocations.

An initial regression mattered. Excluding the entire chunk containing a series from atlas caching raised mixed median encode from 0.14 to 0.52 ms. Passing the appropriate texture bindings to each tile bake restored 0.14–0.16 ms. The first movement can require fresh coverage for new tiles. Both warm returns showed **zero observed series geometry writes, uniform writes or coverage passes**.

| Warm return, Chrome WebGPU on M5 | Worker p50 | Worker p95 | Pick p50 | Encode p50 | Render update p50 |
|---|---:|---:|---:|---:|---:|
| Pair 1, original | 3.47 | 4.05 | 0.22 | 0.14 | 1.435 |
| Pair 1, retained | 3.72 | 4.49 | 0.10 | 0.16 | 1.685 |
| Pair 2, original | 3.44 | 4.49 | 0.22 | 0.14 | 1.420 |
| Pair 2, retained | 3.42 | 4.49 | 0.10 | 0.14 | 1.390 |

All times are worker elapsed ms. The order reversed between pairs. Each window covered 60–61 worker entries. The first pair favored the original by 0.25 ms and the second favored retained by 0.02 ms. Picking improved. The overall gain did not reproduce. Counts stayed stable within each pan, but the two renderers produced different edge pixels. AA quality deserves review. This was a mixed scene, so part of its recurring cost may be legitimate independent animation. There is no measurement here of total Chrome CPU or a pure static pan in an otherwise sleeping editor.

**Answer to the navigation question.** Raster retention is already doing useful work. The line can be completely idle while the rest of Iron still runs. A compositor that moves already-rendered layers might help, but a new compositor would inherit clip, blend, damage, color, ordering and input-freshness obligations. First establish the remaining cost of pure navigation separately from independent animation. There is no basis for attributing the entire 3.4–3.7 ms to Vello, Bevy, or panning itself.

## 10. Architectural conclusions and decisions still owed

### What survived testing

**Put the reuse decision at the output that can stay valid.** The scientific series, camera opening, phase replay and asleep-camera bug all support this principle. A renderer needs different answers for source data, prepared geometry, draw membership, bindings, rendered coverage and the final composite. One global dirty bit is too coarse. A list of special-case schedule switches cannot express all those dependencies.

| Change | Usually reusable | What still needs validation or work |
|---|---|---|
| Canvas pans by whole pixels | Source values, geometry, many raster tiles | Visibility, exposed areas, placement, overlay alignment, final composition |
| Fractional pan or zoom | Source values, some geometry and temporary images | Edge coverage, resolution, text quality, newly visible content |
| Plot sample changes | Unaffected data and independent layers | Neighboring edges, gaps, affected levels, bounds, picking and every consuming view |
| Camera texture changes inside a fixed opening | Surrounding vector pixels | Texture revision, composition, foreground order |
| Material changes | Geometry if independent | Bindings, pipeline variants, alpha classification, possible re-sorting |
| 3D transform changes | Mesh assets, sometimes phase membership | Bounds, visibility, normals, depth, shadows and transparent order |
| Selection changes | Underlying document content where feedback is independent | Overlay and its composite, even with all cameras asleep |
| Topology, target or device changes | Authoritative document and source snapshots | Rebuild invalid dependent resources before displaying the next result |

Iron can own the mapping from settled named outputs to consumers. The backend knows whether the cached GPU state and current view remain compatible. A renderer should be able to decline reuse and rebuild when uncertain. This is a proposed division of responsibility. The tests cover parts of it. It does not require creating another application scene graph or committing to a Bevy fork.

### Why the investigation drifted

The initial [five-day decision plan](decision-sprint.md) separated host, general vector and scientific work. When the Rive shader build failed, the general vector comparison lost one of its main candidates. The successful line probes generated a sequence of narrower questions about levels, packing and updates. Each was relevant to plotting. None could establish whether Rive, Classic or Vello GPU should draw general artwork. Likewise, an inexpensive prepared draw could not establish the benefit of replacing Bevy in the full editor.

There was also a change of denominator. At various points, the most impressive number described a draw loop, a GPU span, a particular control or a chart deliberately made expensive. The original goal was total CPU on the playing document. Future decisions should carry the baseline, exact output, excluded capabilities and metric next to every claimed saving. A blocked comparison must remain visible as missing evidence.

### The shortest route to a decision

These are recommendations for closing the original questions. They are not additional results or a commitment to build all candidate architectures.

1. **Restore a common reference.** Compare `c668f9f3` with the integrated branch on the same unmodified playing coax fixture. Repeat 1× and 2×, preserve the original CPU denominator, reverse launch order and verify motion, update counts, input freshness and image differences. Keep a second, explicitly separate dense 2D case. Publish the remaining CPU gap even if the result is negative. A workload without a new plot cannot credit the line implementation with any benefit.
2. **Finish the existing vector comparison before more custom primitive work.** Run upstream Rive on the same captured artwork as both Vello variants. If the Metal compiler remains unavailable, use a supported browser build to test the browser hypothesis separately. Record the backend and unsupported capabilities. Require evidence about camera-only motion and changing geometry separately. A blocked backend is an open result. The sprint's provisional thresholds were under 1.5× to drop a port, 1.5–3× to examine local techniques, and above 3× to investigate embedding. They are screening criteria, not authorization to port. Target quality, memory and actual bottleneck share can override a ratio.
3. **Price pure camera motion.** Hold all document outputs fixed, compare a still view, a warm whole-pixel pan, fractional motion and newly exposed tiles, then repeat with only the embed animated. Preserve picking and overlays. Measure how much work disappears when the same cached output is placed directly while the normal content path sleeps. If the gain is small, stop before owning a general compositor.
4. **Make the 3D decision with features held constant.** Compare the current host with one prepared Bevy phase behind explicit validity and an equivalent direct pass. Require the same lit content, transparent ordering, material changes, picking, resize and presentation. Measure release download, cold start and memory separately. A narrower host is justified only by savings that survive the required functionality. The original 1 ms avoidable-active-CPU and 30% application startup/download thresholds remain useful screening criteria. Neither has been established for a feature-equivalent replacement.
5. **Treat the 3D component check as independent product work.** Stable identities and typed geometry/material/transform outputs help whichever renderer wins. Verify the two-cable edit and a real scientific handoff. Do not use component improvements as evidence that a renderer decision has been settled.

### What would change the recommendation?

- **Choose an existing renderer** if it wins representative workloads with acceptable edges, memory, web support, texture sharing and maintenance. Evaluate upstream integration before budgeting a rewrite.
- **Consider a selective port** if a specific reusable algorithm explains the benefit, works on the required GPU APIs, and integration of the original implementation is demonstrably unsuitable. A full renderer port needs a separate cost and ownership decision.
- **Keep Bevy's full renderer available** while a thinner path lacks equivalent behavior. Favor one explicit preparation boundary if it produces repeatable end-to-end savings on live scenes. Reject a fork justified only by the standalone 0.566 ms result.
- **Keep specialized scientific drawing** where its semantics and benchmarks justify it. Require the component's actual production path to demonstrate each claimed scaling benefit before extending it to another component family.

The main unanswered question is how much recurring work Iron can eliminate **while preserving the same editable, high-quality scene**. The evidence gives us examples of reusable outputs and a way to test them. It does not yet select a permanent general renderer or establish the 50% target.

## Evidence and reproduction index

- [Decision criteria and original scope](decision-sprint.md) · [product priorities](../bitter-lesson/mission.md) · [renderer architecture](architecture.md) · [render cache](../specs/render-cache.md)
- [Original live comparison and commands](../../benchmarks/render/coax.md) · [host controls](../../benchmarks/render/host.md) · [native vector comparison](../../benchmarks/render/vector.md) · [native retained polygons](../../benchmarks/render/README.md)
- [Direct camera modes](../../benchmarks/render/coax3d/README.md) · [Bevy capability audit](../../benchmarks/render/coax3d/bevy.md) · [stage removals](../../benchmarks/render/coax3d/cuts.md) · [prepared phase prototype](../../benchmarks/render/coax3d/delta.md) · [live replay](../../benchmarks/render/coax3d/retained.md)
- [Interactive mixed-frame profile](../../benchmarks/render/results/frame.html) · [profile interpretation](../../benchmarks/render/frame/README.md) · [composition controls](../../benchmarks/render/frame/split.md)
- [Series implementation and test instructions](retained-series.md) · [browser driver](../../.claude/skills/run-iron/retained-line.mjs) · [pan windows](../../benchmarks/render/retained-pan.csv) · [collected benchmark results](../../benchmarks/render/results/)

The private coax document and screenshots are excluded. Raw measurements and fixture hashes support auditing. Independent live reproduction requires access to the same input. Benchmark reports refer to their own revisions, build flags and local dependencies. Scripts that temporarily replace served Wasm should run in a disposable environment. This retrospective collected existing measurements and introduced no new timing runs.
