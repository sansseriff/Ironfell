# TD-10 · One editor for web and desktop

**Status · 23 December 2026.** TD-10.1–3 verified on Apple M5. The user
accepted the two small median latency increases below. Web and macOS now
share iron_engine without the Bevy control. TD-10.4 verified standalone Windows and
Wayland overlays. Packaging and app integration remain open. No change to the 3D scene.

## TD-10.1 · Build natively

[Editor](../../../engine/editor.rs) owns the document, input, commands,
model requests, views and frame loop. Both hosts supply physical size, scale,
a wgpu surface, time, identity and outbound events. Each host registers font
bytes with iron_text and invalidates layout. The browser bindings live in
[web_ffi](../../../engine/web_ffi/mod.rs). Only the browser worker can also
collect model replies during a tick. The [native host](../../../engine/native.rs)
accepts replies asynchronously through the same query_result command. The
existing webview ModelLoader already packages point arrays as JSON.
Measure the round trip before deciding whether it needs a different transport.

The macOS dev-opt iron_engine test drives a real Editor on Metal without
a window. It loads a transaction-built document, sends a pointer drag and
one undo, and reads the final BGRA compositor output. At 1× and 2× the moved
image matched a fresh editor loaded from the saved edit byte for byte, and
undo restored every original pixel. Each run recorded one full projection,
one recording, four placements and seven presents. The first test attempt
polled too fast to reach the 120 ms refinement deadline. The test now
waits for the editor to settle with a bounded timeout.

```sh
cargo test --target aarch64-apple-darwin --profile dev-opt -p iron_engine --lib
bash engine/check-deps.sh
```

The dependency guard covers shipped dependencies on both the host and wasm.
The separate Vello CPU reference stays test-only. Removing the wasm gate
also exposed a forward-pass test coupled to benchmark globals. Its benchmark
now supplies GPU setup and readback. Unit tests for controls, damage and
pictures now run in the real library instead of three source-import wrappers.

### Web comparison with d100ad80

Apple M5, macOS 27.3, Chrome 159.0.8154.113, iron_engine WebGPU worker,
fast wasm-bench. Raw wasm was 19,607,891 → 19,598,985 bytes (−0.05%).
Run `fourier-input.mjs` from the run-iron skill on the gallery at 2560×1440
CSS px and 2×. Four launches per binary, two each followed by a before /
after / after / before sequence. Discarded an initial launch that reported
an App.svelte dynamic import error during Vite startup.

| Drag | Median of frame p50s before, ms | After, ms | Model requests | Full projections |
|---|---:|---:|---:|---:|
| Time | 1.90 | 2.21 | 0 | 0 |
| Harmonics | 7.40 | 7.00 | 118 | 0 |
| Time at 24 | 2.47 | 2.53 | 0 | 0 |
| Sandbox | 2.42 | 2.56 | 0 | 0 |

The mean across these four medians was 3.55 → 3.57 ms. The first drag
was slower by 0.31 ms. This does not establish unchanged CPU for every
gesture. Time varied from 1.87–2.06 before and 2.01–2.34 after. The work
counts matched. Smoke passed six assertions, including the shadow at
[[620,340],[720,340]], with no page errors. Both test:engine scripts passed.
The native dev-opt library passed 45 tests. The separate iron-render-bench forward_pages_rebind_patch_and_retire test passed on Metal.

## TD-10.2 · macOS acceptance

The [Tauri host](../../../src-native/src/main.rs) passes its CAMetalLayer
directly to wgpu 30. The NSView display link keeps adaptive scheduling,
GPU completion feedback and AppKit motion sampling. The editor skips idle
ticks and applies pending motion before button release. Webview replacement
cancels gestures, pending pictures and their observers. It keeps the authored
document, undo and completed model results. Unanswered model reads get fresh
sequence numbers. The old host's replies cannot publish and actions never
replay. Native polling completes agent readbacks while the window is idle.
Resizing clips old panel rectangles to the drawable until the new bounds arrive.

Apple M5, macOS 27.3, iron_engine dev-opt Metal, packaged unsigned app,
60 Hz, 2×. The ordinary application dependency tree has neither Bevy nor
Vello. At this stage only the separate comparison probe opted into Bevy. The workspace
actually has 23 checks. The first launch with a persisted layout failed at
undo. The test now opens an unsaved demo with the default layout. Two later
runs failed to return a final report, one after showing the surface again.
Added progress markers around readiness, resize and navigation. A subsequent failure showed the test sampling the pending reads
at the timeline's own 100 ms polling interval. It now checks for ten
actual drains over at least one second within the same timeout. Three
consecutive packaged launches passed 23/23 in about 15 s each, including
reload, undo, JS stall and zero idle presentations. Surface lifetime passed 6/6 including ordinary
`?demo` and back. A 90-step sweep saw 172 viewports and 82 surface size
changes in 1.52 s. Cursor/CSP passed 6/6 after sending synthetic motion
inside the active composition over the webview input path.

### Demo pixels and JavaScript replies

The [shared driver](../../../src-native/test/demo.js) pauses both clocks in
an unsaved transaction before reloading. A running Ising model never reached
a steady state for the initial comparison. Compare identical simulation time
and seed on the two hosts. The [checker](../../../.claude/skills/run-iron/native-demo.mjs)
runs Chrome 159.0.8154.113 with iron_engine fast WebGPU worker on the same M5.
Dark theme, 1440×900 composition PNGs, including embedded 3D. This tests the
engine's picture command, excluding the surrounding window and chrome.

Six images were byte-identical. On heatsink, three pixels differed by one
8-bit level in one channel each, at (425,424), (487,478) and (488,478).
This repeated in a second comparison. The cross-host check allows one level
and reports the differing count. Exact equality remains the requirement in
the fresh-editor test on the same host.

| Host | Requests | Full projections | Placements | Presents |
|---|---:|---:|---:|---:|
| Native | 75 | 8 | 8,105 | 37 |
| Web | 75 | 8 | 11,140 | 39 |

The native model worker returns through WKWebView and the bounded Tauri
mailbox. No synchronous wait on the AppKit thread (since `OG-4` live models run in the app and are waited for). On reload all 39 latest
model requests landed. Of 75 requests, 28 were superseded in JS. The 47
accepted replies took 199/266 ms p50/p95 from request to acknowledgment,
including 104/265 ms from JS delivery to acknowledgment. An earlier run
took 97/165 and 48/162 ms respectively, with 46 replies accepted out of
79 requests and 28 superseded at the editor.
After resuming the coax clock for 1.5 s there were 90 requests, 89 replies
acknowledged and 88 accepted at cutoff. Accepted replies took 16/17 ms
and 15/16 ms respectively. Reload has much larger bursts than this live
model. This measures the full queueing path, including frame scheduling.

### Regression checks

Apple M5, macOS 27.3. Native dev-opt iron_engine 45 tests, iron-native 12
and iron_document suite code_model 19 passed. Fast wasm-bench iron_engine
19,607,962 bytes, Chrome 159 WebGPU smoke six assertions without page errors,
both test:engine scripts and retained-agent.mjs passed. Latency view tests passed all eight checks
at 2× in Chrome, covering worker/main, solo/panels/full and both developer menu
states. Both engine dependency checks and the native app tree passed.

### Demo integration at 21b0e87e

Apple M5, macOS 27.3. The shared editor passed 45 iron_engine dev-opt
library tests including Metal drag and undo, the binary column test and
eight sight tests. Both Chrome 159 fast wasm-bench WebGPU builds (shared
editor and macOS host branches) passed six smoke assertions and ten
demo interactions at 2×. The lens and solar previews changed before
release and reverted on Escape. The ray hit followed the filled heatsink
section. The browser worker still sends typed columns. The native webview
still sends numeric arrays through its JSON mailbox.

The packaged iron_engine dev-opt Metal host passed 23 workspace checks,
six cursor checks and six surface checks. Keep the account-server check
in the host change so the packaged app skips /api/me. Chrome and native
both issued 44 reload requests. All 44 native replies were accepted
(193/304 ms p50/p95 request to acknowledgment). Of 90 live requests,
one was dropped and 88 of 89 acknowledgments were accepted (16/16 ms).
Six dark demo pictures were identical. One heatsink pixel differed by
one level. The web gallery test timed out once locating Interference and
passed on retry without changes. Svelte reported zero errors and 11
warnings. No new pointer latency trial.

### Input to screen capture

Apple M5, macOS 27.3, internal 1710×1107 pt display at 2× and 60 Hz,
iron_engine dev-opt packaged Metal, adaptive FIFO. Other displays attached.
The [earlier Bevy host](../latency-view.md#5-results-2026-11-05) used macOS 27.2 and
only the internal display. This compares screen capture lag, excluding
physical panel response. Discarded two sweeps with probe interference.
A clean run measured 36.8/36.5/52.0 ms for the square and 39.2/39.1/53.2 ms
for the ring (solo/panels/full). Full captured only every other refresh.

A separate full trace measured 13.4 ms median CPU per input frame and 33.17 ms
between starts. A four-second process sample put 1,177 of 1,198 samples in
Editor::message under narrative_values. Session-only movement advanced the
resolved document revision every draw, so the tour repeatedly asked for
values across the hidden demo pages. The engine now advances the resolved
revision on a document delta, authored version or reset. The session version
and explicit node events still reach subscribers. Chrome worker and main
at 2× passed solo, panels, full and the menu checks. Dragging the session
square leaves the resolved revision unchanged. Editing the Ising temperature
in a full-layout demo changed the rendered tour value from 2.27 to 3.12.

After the change, the adaptive run (`td10c`) had 16.7 ms median capture
interval and zero interference in every layout. Values are p50/p90 ms.

| Layout | Square | Engine ring | DOM canvas |
|---|---:|---:|---:|
| Solo | 37.0/38.7 | 39.5/41.2 | 53.3/55.8 |
| Panels | 36.2/38.0 | 38.8/40.5 | 52.7/54.6 |
| Full | 35.9/37.2 | 38.0/39.7 | 52.5/54.2 |

The earlier Bevy adaptive range was 35.2–35.9 ms square, 37.4–38.3 ring.
Full is back in range. Solo and panels retain a roughly one-frame lead
over the DOM but exceed the earlier upper end by 0.3–1.2 ms. A trial with
`IRON_NATIVE_PACING_MARGIN_MS=3` yielded 35.8/38.3 ms p50 in full. Discarded
solo (missing rest trackers) and panels (pointer interference). Kept the
existing adaptive default.

### Same-machine comparison, 22 December

Apple M5, macOS 27.3, same internal 60 Hz screen at 2× with other displays
attached. Both packaged dev-opt Metal apps ran with adaptive pacing. Used
iron_engine at 920bc650 and the main checkout's existing engine-bevy package
from 13:41 local time. Its build dependencies confirm Bevy. The exact source
revision of that package is unknown. Used the d100ad80 driver and its
adaptive environment for Bevy. The comparison covers solo and panels only.
No builds ran concurrently.

Each default run had zero interference, a 16.67 ms median capture interval
and all eight trackers centred on the pointer at rest. Times below are
p50 / p90 in ms. N counts usable samples per tracker after excluding turns.
Raw files are local under `.agents/latency/measure/native-adaptive-*`.

| Engine and tag | Layout | N | Square | Ring | DOM canvas |
|---|---|---:|---:|---:|---:|
| iron_engine td10e | Solo | 192 | 35.99 / 36.84 | 38.09 / 39.36 | 52.16 / 53.88 |
| engine-bevy td10Bevy | Solo | 193 | 35.85 / 50.66 | 38.17 / 50.66 | 51.90 / 54.35 |
| iron_engine td10e | Panels | 192 | 35.89 / 36.77 | 38.00 / 39.28 | 51.83 / 53.85 |
| engine-bevy td10Bevy | Panels | 192 | 35.98 / 40.81 | 37.35 / 41.47 | 52.71 / 57.73 |

The iron_engine square p90 improved by 13.82 ms in solo and 4.04 ms in
panels. Mean lag also fell for both engine trackers in both layouts.
Medians were mixed. The solo square was 0.14 ms slower and the panels
ring 0.65 ms slower. The solo square rounded to 36.0 ms, at the top of
the historical first round and 0.1 ms above the all-tracker second round.
One pair per layout cannot resolve such small differences reliably.

A second 3 ms initial margin trial (td10f) gave square / ring p50s of
35.92 / 38.32 ms in panels and 35.65 / 37.75 ms in full. Discarded solo
after three interference flags. There is no consistent reason to change
the 4 ms default. The user accepted these results for removal.
This closes the decision without claiming that every median improved.
No further pointer sweeps were run.

## TD-10.3 · Remove Bevy

Removed engine-bevy, the comparison builds, inspector, standalone latency
crate, native composition and ECS probes, old Coax adapters and Bevy variants
in the separate latency lab. The lab keeps winit and raw wgpu controls.
The shared [Latency view](../latency-view.md) covers pointer comparisons
through the ordinary editor. The old full-page filming test timed out before
readiness and its marker required Bevy. Removed that scene and its drivers.
Historical results stay available. Use d100ad80 for the retired code.

The [protocol generator](../../../scripts/generate-ui-protocol.py) now uses
iron_engine's wire signatures, events, reply records and geometry limits.
The generated TypeScript is unchanged. The first drag test exposed missing
direct undo and redo signatures, which are now checked too. The benchmark
uses [the shared mesh implementation](../../../engine/qualification.rs)
with the mesh-bench feature. Vello remains only in independent controls.

### Removal checks · Apple M5, macOS 27.3

- Locked normal and build dependencies passed the guard for iron_engine
  on wasm32 and the host, and iron-native on Apple Silicon. No Bevy or
  Vello in any shipped tree. No Bevy across the workspace with all targets.
- Native dev-opt iron_engine on Metal passed 46 library tests including
  drag and undo at both densities. iron-native passed 12 tests. The
  unsigned package passed 23 workspace, six surface and six cursor checks.
  A cursor check caught a blocked request to /api/me after integrating
  the account menu. The native webview now skips that web-only call.
  A regression test covers both hosts, including execution without a window.
- Chrome 159.0.8154.113 iron_engine WebGPU, fast wasm-bench (19,694,372
  bytes), passed six smoke assertions, both test:engine scripts, the agent
  checks and eight Latency view checks at 2×. An early full-layout run
  sampled a revision during startup. The test waits for the demo to settle
  before starting that drag. The fast Vite bundle built. 76 Bun tests
  passed. Type checks reported zero errors and 11 Svelte warnings.
- Same-code comparison of the seven dark demo pictures again found six
  exact matches and three one-level heatsink pixels. Native and Chrome
  each made 75 requests and eight full projections. Native made 8,105
  placements and 39 presents, Chrome 11,140 and 40. On native the 47
  accepted reload answers took 134/168 ms request to acknowledgment
  (p50/p95), the 89 live answers 16/17 ms. Every final reload request
  landed. The previous build measured 146/362 ms for 46 accepted reload
  answers and the same live p50/p95.
- iron-render-bench dev-opt on Metal passed the shared ramp and opacity
  test and eight analytic probes. Of 66 iron_engine frames, 65 matched a
  fresh draw exactly. Returning from zoom had mean absolute error 0.151
  levels, maximum 60 and zero bad interior pixels, within the existing
  limits. All 66 passed the independent 4× Skia check. Other independent
  reference suites were not rerun. The standalone Coax wasm-bench viewer
  initially failed to compile against the projection and pipeline APIs.
  It builds with coax-probe after updating both calls. No viewer timing run.

```sh
bash engine/check-deps.sh
cargo tree --workspace --locked --target all -e normal,build --prefix none | grep -E '^bevy(_| )' # expect no matches
cargo test --target aarch64-apple-darwin --profile dev-opt -p iron-render-bench --features qualification --bin qualify -- --include-ignored
```

### Integration recheck after rebasing on 21b0e87e

Apple M5, macOS 27.3, iron_engine dev-opt Metal. All 46 library tests,
22 code_model-filtered document tests, 23 packaged workspace checks,
six cursor and six surface checks passed. Chrome 159 WebGPU fast wasm-bench
(19,654,673 bytes) passed the six smoke assertions and both test:engine
scripts. Svelte reported zero errors and 11 warnings. Shipped dependency
checks passed. Six dark demos matched exactly. One heatsink pixel differed
by one level. Each host issued 44 requests and made eight full projections.
All 44 native reload requests were acknowledged (209/282 ms p50/p95).
Of 90 live requests, 89 had acknowledgments by capture end (16/17 ms).
No new pointer latency run.

## TD-10.4 · Windows and Linux

[Trial and commands](../../../src-native/trials/overlay/README.md), 23 December
2026. Standalone debug build with Rust nightly-2026-07-15, wgpu 30.0.1,
Tao 0.38.0 and Wry 0.58.2. These trials isolate desktop composition. The
packaged iron_engine host still runs only on macOS.

### Windows 11

Windows 11 Home 26H2, RTX 4080, DX12, WebView2 159. A transparent
webview over the window swap chain worked. The signed-in desktop passed
all three stages, including targeted pointer and keyboard messages. At
1.35417× native scale the client grew from 650×433 to 867×542 physical
pixels. Zooming the webview to 125% changed DPR to 1.69271. Pointer
coordinates mapped back to within one physical pixel in every stage.

The clear, half-red and opaque regions measured #00FF00, #807F00 and
#0000FF. After a press they measured #FF00FF, #FF007F and #0000FF.
At 640×400 logical pixels WebView2 reported 642×402 CSS pixels and a
641.72×401.72 visual viewport, about two extra physical pixels on
each axis. Check edges when positioning real panels. The overlay worked
so there was no need to try the browser engine as a fallback.

### Ubuntu

Ubuntu 26.04.1 LTS, GTX 1650, Vulkan, GTK 3.24.52, WebKitGTK 2.52.6.
Presenting to GTK's own XID under Xvfb hid all webview colours even
though input worked. On Wayland a separate subsurface behind the GTK
window lets each layer present independently. Nested Weston passed with
software rendering. A private headless Sway compositor then passed on
the GTX 1650, including all six pointer, key and colour checks at 1×
and 2×. The window grew from 480×320 to 640×400 logical pixels. Web
zoom gave DPR 1.25 and 2.5. The middle strip went from #BCBB00 to
#FF00BB, consistent with linear blending. The outer colours matched
Windows.

On the same GTX 1650 through GNOME Remote Login, the user saw all three
bands. The initial client settled at 480×357, then reached 640×400
and 512×320 CSS pixels at 125% zoom. No input or pixel sampling on
the user's desktop. The earlier locked local desktop run established
adapter selection only.

Next integrate native surfaces and input in the Tauri host, check fractional
edges and live monitor transitions, then build installers in CI and run
the packaged workspace on both systems. X11 remains unresolved.
