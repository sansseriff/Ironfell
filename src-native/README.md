# Iron on macOS

Tauri owns one window with a transparent WKWebView over a Metal surface.
The same `iron_engine` editor and retained renderer power the web app. Native
uses wgpu 30 directly. The NSView display link drives the editor on the main
thread. The webview runs Svelte and the older models (`code:js`, URLs), which
answer over the bounded command queue. Live models (`code:live`) run in the
app itself, in JavaScriptCore on a thread of their own
([models.rs](src/models.rs)), and answer within the frame that asked. The
editor itself runs without wasm.
See [TD-10 verification](../plans/rendering/implementation/native-engine.md).

From the repository root, on Apple Silicon macOS 14 or newer:

```sh
bun install
bun run native:build
```

The local app is
`target/aarch64-apple-darwin/dev-opt/bundle/macos/Iron Native.app`.
`bun run native:run` runs the latest static frontend without packaging (first
run `bun run native:ui`). The build uses the repository's dev-opt profile; do not
use its timings as an optimized production performance claim.

The build scripts sign the app for this machine alone, with one entitlement
(`entitlements.plist`). Without it macOS interprets the live models' JavaScript
instead of compiling it, about 20 times slower and without a warning. So after a
bare `cargo build`, sign the binary as `native:run` does. A release signed with
a Developer ID needs the same entitlement.

`bun run native:dmg` builds the optimised app and a drag-to-Applications installer
with the `native-release` profile (opt-level 3, fat LTO, one codegen unit,
`panic = "abort"`, stripped):
`target/aarch64-apple-darwin/native-release/bundle/dmg/Iron Native_0.0.1_aarch64.dmg`
(the `.app` is beside it in `bundle/macos/`). It is not signed by a
registered developer, so the first launch needs right-click > Open. It runs the default frame mode (adaptive pacing, below).
Fat LTO relinks the whole graph on every build, so iterate with `dev-opt`.

Automated workspace checks (run sequentially, with other builds/tests stopped):

```sh
IRON_NATIVE_SELF_TEST=1 'target/aarch64-apple-darwin/dev-opt/bundle/macos/Iron Native.app/Contents/MacOS/iron-native'
```

The app prints `IRON_NATIVE_TEST` with 23 checks and closes. It opens a disposable
demo in the default layout. Checks include keyboard undo and redo, Metal
presentation, idle rendering, resize, minimize, restore and webview reload
with authored state and undo history intact. Add one of `IRON_NATIVE_SURFACE_TEST=1`,
`IRON_NATIVE_RESIZE_TEST=1` or `IRON_NATIVE_DEMO_TEST=1` for a separate probe.
The [run-iron skill](../.claude/skills/run-iron/SKILL.md) gives the comparison
commands and output path for demo images. Self-test controls require
`IRON_NATIVE_SELF_TEST=1`.

Mailbox lifecycle/backpressure tests:

```sh
MACOSX_DEPLOYMENT_TARGET=14.0 cargo test -p iron-native --bin iron-native --target aarch64-apple-darwin --profile dev-opt
```

Packaged cursor/CSP checks (six checks, then closes):

```sh
IRON_NATIVE_SELF_TEST=1 IRON_NATIVE_CURSOR_TEST=1 'target/aarch64-apple-darwin/dev-opt/bundle/macos/Iron Native.app/Contents/MacOS/iron-native'
```

Live models in the app (29 checks, ~40 s; it stops and says so if the window is
covered or pressed, so leave it in front):

```sh
IRON_NATIVE_SELF_TEST=1 IRON_NATIVE_SCRIPT=src-native/test/live.js IRON_NATIVE_JS_POINTER=1 IRON_NATIVE_DRAG_TRACE=1 'target/aarch64-apple-darwin/dev-opt/bundle/macos/Iron Native.app/Contents/MacOS/iron-native'
```

`IRON_NATIVE_SCRIPT` runs any script in the page once it has loaded, without a rebuild.

Native cursor images use 64px/2x rasters with keyword fallbacks. The CSP permits
PNG data URLs used by rotated/generated cursors; image permission is independent
of the script policy. The probe checks engine → CSS delivery and image loading;
actual cursor appearance still needs a person at the native window.

## Session and input

Each page has its own channel and ordered control batches. A batch carries at
most 256 messages or 6 MiB. The queue holds at most 1,024 messages or 24 MiB.
Request IDs correlate replies. Replacing a webview invalidates its session,
cancels gestures and captures, detaches view observers, and retries outstanding
model reads. The editor retains its document and undo history. A page without
an editor session hides the surface. The first presented view reveals it.

A local NSEvent monitor samples motion in AppKit. WKWebView keeps hit testing,
buttons, text and keyboard shortcuts. The host delivers the latest position
before a release, including when a press and release share a frame.
`IRON_NATIVE_JS_POINTER=1` switches to webview motion.
`IRON_NATIVE_INPUT_TRACE=1` logs event coordinates.

## Display pacing

The CAMetalLayer uses FIFO and three drawables. `IRON_NATIVE_PRESENTATION`
reports the window, layer and display settings. The editor submits on the
display callback thread and skips idle ticks. `IRON_NATIVE_PACING` selects
a schedule.

| Setting | When to start |
|---|---|
| `adaptive` (default) | Use late-fifo while dragging, display otherwise |
| `display` | At the display callback |
| `late` | Reserve CPU time before the callback target |
| `late-fifo` | Budget through GPU completion before vsync and drain presentation backlogs |

The late schedules return control to AppKit while a one-shot timer waits.
`IRON_NATIVE_PACING_MARGIN_MS` controls the initial margin. For late-fifo it
starts at 4 ms and adapts with presentation feedback. `IRON_NATIVE_GPU_BUDGET=0`
selects CPU budgeting. `IRON_NATIVE_FRAME_CLOCK=wall` disables advancing the
frame clock to the planned vsync. `IRON_NATIVE_PRESENT_TRACE=1` logs presentation
feedback. `IRON_NATIVE_PACING_TRACE` names a JSON file for the last 24,000 CPU
ticks. `IRON_NATIVE_PACING_SECONDS` bounds that run.

For the visible pointer check, keep the display unlocked and use the
[Latency view probe](../plans/rendering/latency-view.md) with
`BROWSER=native MODES=adaptive`. The probe moves the mouse. Its on-screen
measurements exclude physical panel response time.

The [previous host and experiments](../plans/vision/08_native-target-via-tauri.md)
are historical. TD-10.3 retired the standalone composition probe.
