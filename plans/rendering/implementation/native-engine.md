# TD-10 · One editor for web and desktop

**Status:** TD-10.1 verified on Apple M5, macOS 27.3. Next attach the
editor to Tauri and check the packaged app. No change to the 3D scene.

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

Use the existing NSView, display link, AppKit pointer monitor and Tauri
mailbox. Check packaged workspace reload, model replies, all seven demo
pictures against Chrome at the same revision, and the [latency probe](../latency-view.md)
against the adaptive host at 60 Hz. An offscreen test cannot establish
presentation time or window composition.

## TD-10.3 and TD-10.4 · Gates

Keep the comparison engine and probes until TD-10.2 passes. Then list and
remove the old engine and its dependencies separately, preserving benchmark
coverage. Windows 11 and Ubuntu each need a real overlay, resize, scale and
input trial before packaging and workspace verification.
