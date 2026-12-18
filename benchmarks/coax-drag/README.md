# Cryogenic coax drag baseline (M2)

The native baseline for [the mission's](../../plans/bitter-lesson/mission.md)
"See what recomputed during a drag": the original coax document, with the cutaway
shown or hidden and the clock playing or paused, while the "Cable length" slider is
dragged. Keep the screen unlocked and the native window visible. The runner
checks for a locked display at launch and stops the application after 180 s.

```sh
bun run native:ui
MACOSX_DEPLOYMENT_TARGET=14.0 cargo build -p iron-native --bin iron-native --profile dev-opt --target aarch64-apple-darwin
zsh benchmarks/coax-drag/run.sh            # ~1.5 min; opens and closes a window
```

- The input is a private fixture at `.agents/bench/coax/fixture.json`. Set
  `COAX_FIXTURE` to its path in another checkout. It is excluded from Git.
  The December 17 fixture is a disposable copy of snapshot 109 plus edits
  110–130, saved with schema 28. Its SHA-256 is
  `3a6fa5da36918efdb466db9344773bed0714dcb8f7e5122b68ba80debbb61ce2`.
  The harness never accesses the live scope. Run from the repository root.
- `src-native/test/coax-drag.js` is the driver. It loads the fixture into an unsaved
  `?demo` page, pans the Main view to the slider, and for each condition resets the
  slider, records 1 s idle, drags with 120 webview pointer moves (one per frame),
  releases, and waits until no physics-driven model has asked or answered for 2 s.
  "Hidden" deletes the page's only embed of the cutaway composition.
- Instrumentation is opt-in. The webview model trace (`src-ui/runtime/model_trace.ts`,
  hooks in `model_loader.ts`, `code_model_worker.ts`, `native_adapter.ts`) records
  requests, batches, worker evaluations (memo hit, time, answer bytes, a hash per input
  port), delivered or superseded answers and the engine's `taken` reply. The native
  tick trace (`src-native/src/drag_trace.rs`, `IRON_NATIVE_DRAG_TRACE=1`) records the
  answers each tick applied, their apply time, whether it rendered and its
  `presentedTime`. The engine's `query_lags` and `timings` are read too.
- `analyze.ts` turns a dump into the summary.

## Definitions and proxies

- **Input → glass** for a move: the first physics request asked after the move covers it
  (proxy: the engine applies a move on its next tick). A downstream answer covers it if
  it rode in the same batch, linked to physics, or was asked after a covering physics
  answer was taken. The time is to the `presentedTime` of the first rendered tick at or
  after the tick that took the answer.
- **Release → final glass**: release to the glass of the last taken answer of a
  physics-driven model (`#Q signal` is clock-driven and excluded).
- **All plots** includes every requested kernel under both plot uses, including
  series and legends. Check `latency.plotKernels` and the sample count. A hidden
  model's timing refers to the next presented frame, even though it draws nothing.
- **Port costs** in `dragCostByPorts` group worker jobs completed during the drag by
  changed input hashes since the preceding job, excluding the first observation.
  Bytes count answers from those jobs delivered even after release. Hashes include
  JSON key order. These groups describe correlations and include trace overhead.
- **Queue depth**: batches posted to the worker and not fully answered (webview side).
- **Bytes**: the worker's answer JSON length (UTF-16 units, about bytes for this ASCII).
- The two clocks (webview `timeOrigin + now`, native wall clock − media time) are
  compared at each condition's start through `native_test`; their offset was 0.5–1.3 ms
  with sub-millisecond round trips.

## Not measured

- Tauri's IPC deserialisation of each `send_batch` before the host sees it.
- The time from a webview pointer event to the engine tick that consumes it (only the
  covering request is timed).
- Worker `performance.now()` is coarsened to whole milliseconds in this webview.
- `dev-opt`, not the installed `native-release` build. Synthetic webview pointer events
  (`IRON_NATIVE_JS_POINTER`), not native NSEvents.

## December 17 baseline

Three full runs before scheduler changes, 120 moves per condition. Run 2
overlapped other build work. The table retains that run. Each row aggregates
events by their own timestamp during the drag, so a late acknowledgement can
fall outside it. MB is decimal and estimated from answer JSON. Latencies are
in milliseconds. Each plot sample covers all eight requested kernels.

| Run | Cutaway / clock | Drag ms | Plot p50 / p95 ms | Plot samples | Cutaway requests / delivered / accepted | MB sent | Release ms |
|---|---|---:|---:|---:|---:|---:|---:|
| 1 | shown-playing | 2239 | 158.2 / 237.9 | 120 | 77 / 22 / 5 | 78.2 | 183.9 |
| 1 | shown-paused | 2370 | 173.3 / 269.7 | 120 | 78 / 27 / 4 | 96.1 | 186.7 |
| 1 | hidden-paused | 2276 | 171.3 / 252.6 | 120 | 74 / 29 / 4 | 103.0 | 180.6 |
| 1 | hidden-playing | 2454 | 190.8 / 273.4 | 120 | 68 / 26 / 2 | 92.5 | 218.8 |
| 2 | shown-playing | 3062 | 271.7 / 388.1 | 120 | 60 / 31 / 6 | 110.3 | 179.1 |
| 2 | shown-paused | 3364 | 274.3 / 425 | 120 | 66 / 29 / 8 | 103.2 | 208.7 |
| 2 | hidden-paused | 2238 | 160.6 / 224.3 | 117 | 74 / 23 / 0 | 81.7 | 102 |
| 2 | hidden-playing | 3393 | 286.4 / 468.4 | 120 | 68 / 22 / 8 | 78.3 | 197.7 |
| 3 | shown-playing | 2481 | 208.7 / 307.3 | 120 | 65 / 28 / 2 | 99.6 | 206 |
| 3 | shown-paused | 2221 | 160.9 / 223.3 | 120 | 79 / 22 / 1 | 78.3 | 184.6 |
| 3 | hidden-paused | 2183 | 156.1 / 225.5 | 120 | 79 / 22 / 1 | 78.2 | 137.8 |
| 3 | hidden-playing | 2198 | 156.4 / 223.4 | 120 | 79 / 22 / 3 | 78.2 | 175 |

Every physics batch in these runs included the cutaway. Another 20–35
cutaway jobs per drag ran without a fresh in-batch link. None of the
delivered cutaway answers came from memo hits. In runs 2 and 3, which
recorded per-port hashes, only the whole physics input `d` changed between
successive cutaway jobs. Identify the consumed physics revision and compare
actual values before attributing misses to record ordering. Removing the
embed did not eliminate computation. Hidden timings cannot establish that
cutaway pixels reached the display.

Two later verification attempts on the rebuilt app produced no dump. The
macOS session was locked on inspection. Both attempts were stopped and
excluded. The native logs also showed startup binding warnings while the
physics record was unavailable. Verify a fresh run on an unlocked display
before comparing changes to these measurements.
