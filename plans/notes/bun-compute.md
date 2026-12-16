# Bun compute: should native code models run in the Bun sidecar?

**Status:** Side note, written 2026-12-14. Not scheduled work. It answers one question.
On native, should JS/TS component code run in the Bun sidecar from
[`native-agents.md`](../specs/native-agents.md), or in a worker pool that the sidecar
manages, instead of the webview worker? The aim is to give components access to the
machine: files, processes, sockets, lab instruments, native libraries, more cores and
more memory. The latency figures below are estimates. None of them is measured yet.

**Short answer:** Keep pure kernels sandboxed and near the engine. Don't move them to
Bun. Give machine access to a separate thing: a **driver**. A driver is trusted and
installed on the machine, it runs in the sidecar, and components reach it only through
typed ports and contexts. Document code never runs with privileges.

## 1. How code models run today

- **Requests come from the store.** `iron_document/src/query.rs` decides each frame
  which `code:js` queries are due. A query asks only while something reads it.
  `debounce` defaults to 0, so a kernel that reads a drag is asked on every frame of
  the drag. Code models are on the per-frame path. `ask_queries` in
  `src/document_bridge/motion.rs` asks again after the tools run, so a drag is not
  answered a frame late.
- **Batches.** A frame's requests go as one batch, upstream first. `links` let a
  downstream model read the new `data` of an upstream model that ran in the same batch
  (`BL-4`). Actions (`BL-5`) run `actions[name](args, inputs, state)`. Their `set`
  comes back as `writes`, which `take_answer` applies as one undo step with
  `Actor::Human`.
- **Host.** `ModelLoader` and `CodeRunner` (`src-ui/runtime/model_loader.ts`) run one
  module worker (`code_model_worker.ts`).
  - The worker compiles each source once with `new Function`.
  - A model with no `state` is memoised on `JSON.stringify(inputs)`.
  - A model that declares `state` keeps that state in the worker. It is never saved
    in the document.
  - Each job has 250 ms. On overrun the worker is replaced: that job fails, by name,
    and the jobs still waiting go to the new worker. The start timeout is 10 s.
  - When the document is replaced, the worker is thrown away.
- **What is blocked.** The worker throws steering errors for `fetch`, XHR,
  `WebSocket`, `EventSource`, `importScripts`, `indexedDB`, `caches`,
  `BroadcastChannel`, `postMessage`, timers and rAF, and it proxies `window` and
  `document`. The real boundary is the browser's: a worker has no file system and no
  processes. Removing globals only keeps honest code honest. `Math.random`,
  `Date.now`, `crypto` and nested `Worker` are not blocked. "A function of its inputs"
  is a convention, not something enforced. Memoisation assumes it holds.
- **Answers.** Each answer is JSON: `{data, scene, rasters, lines, size, ms,
  warnings}`, with the scene normalised by `src-ui/model/scene.ts`. Query state is
  session state (`ProducerId::QUERIES`): never saved, never undone.
- **Web.** Answers go through a `SharedArrayBuffer` (`answer_buffer.ts`). The engine
  worker blocks for up to `KERNEL_WAIT_MS = 8` (`browser_runtime.ts`), so a fast
  kernel is drawn in the frame that asked. There is a second collect pass when a
  kernel's size changes layout (`BL-17`).
- **Native.** The engine runs in Rust, in-process. Requests go over the Tauri channel
  to the webview (`native_adapter.ts`, `ty === 'queries'`) and then to the worker.
  Answers come back through `invoke('query_result')` (`engine_api.rs`), which wakes
  the engine for two frames. `collect` does nothing on native ("Plan 2 item 4"), so
  every native answer lands at least one frame late. Plan 1's follow-up item 4
  already says what to do about that: measure the round trip with
  `kernel-latency.ts`, and if it misses the budget, embed JavaScriptCore in-process.
- **URL Models.** These already reach outside the sandbox: `ModelLoader.run` POSTs
  the input to a URL, with a 60 s timeout. This is tier 1 of
  [`model-interop.md`](../specs/model-interop.md).

## 2. Where the code could run on native

| Path | Round trip (estimate) | Same frame? | Machine access |
|---|---|---|---|
| (a) Webview worker (today) | ~0.5–3 ms, with jitter whenever the WKWebView main thread is busy | No: always at least +1 frame | None |
| (b1) Bun, relayed through the webview | (a) plus a loopback WS hop, ~0.2 ms | No | Full |
| (b2) Rust engine to Bun directly, over a Unix socket | ~0.05–0.3 ms for small JSON; ~2–10 ms to serialise a few MB of rasters or scenes | Possible: the engine thread waits on the socket with a deadline, like web `collect` | Full |
| (c) JS engine embedded in Rust | µs to call in; JSC/V8 run at JIT speed; QuickJS and Boa are 10–50× slower on hot loops | Yes | Only what we bind by hand |

- **(b1) is strictly worse** than (a). Reject it.
- **(b2) is faster than today's native path.** It skips the webview's main thread.
  Speed, though, is not the problem. The problem is trust. Bun has no permission
  system. A kernel from a shared document that runs in Bun could read `~/.ssh`,
  spawn processes, or load libraries with `bun:ffi`. Removing `Bun.file`, `require`
  and `process` inside the same realm does not make a sandbox: `import()`,
  constructors and native modules all leak.
- **(c)** answers the latency question without granting access. rquickjs is small
  but slow. Boa is slower. deno_core is V8: fast, and about 30 MB more binary.
  JavaScriptCore is macOS only and needs the `allow-jit` entitlement under the
  hardened runtime. Machine access would mean binding Node's APIs again by hand.
  Don't.
- **Which uses care about latency.** A drag kernel must answer in a few ms, or it
  lags. An on-settle job (debounced queries, actions, a fit, a solve) can take
  10–1,000 ms with no harm. Instrument data is a stream. It is a tier 2 session
  (`open`/`subscribe` in model-interop §4), not a per-frame query. Machine access and
  per-frame latency almost never meet in one component, so they can be split.

## 3. The capability model

- **A component declares what it needs as a typed port or context, never as code.**
  Examples: an in port of kind `device:visa` with a resource match, a context
  `@instrument` bound to a lab instance (`notes/projects-labs-and-server.md` makes
  instruments instances of the facility), or an in port of kind `file` limited to the
  project folder. The interface stays ports, contexts and slots.
- **Drivers satisfy those ports.** A driver is a TS module that runs in the sidecar
  with full Bun access: serial, VISA, a time-tagger's C library through `bun:ffi` or
  N-API, sockets, child processes. It offers a typed model-interop session:
  `describe`, `open`, `subscribe`, `send_events`, `close`, plus declared effects.
  Drivers are installed per machine, like extensions. A document names a driver by
  id and version. It never carries one that runs by itself.
- **Kernels stay pure.** A kernel reads a driver's output as an ordinary input. A
  kernel can call a driver only through a handle that the host brokers (for example
  `inputs.scope.query('*IDN?')`), carried over messages. It never gets the raw
  resource.
- **Grants.** The first time a document's port binds to a driver on this machine,
  Iron asks the person. The grant is keyed by machine, document scope, driver and
  resource. It is stored in app settings, never in the document, so a document cannot
  grant itself anything. A general "trust this folder" switch can come later, like
  VS Code's workspace trust.
- **Default.** Everything else stays in the browser-enforced worker, exactly as today.
- **Honest isolation options:**
  - Bun Workers share the process and offer no isolation.
  - Bun has no `--allow-*` flags.
  - Real isolation for untrusted heavy compute means a separate process with OS
    limits: a macOS sandbox profile, rlimits, a kill on timeout.
  - Deno has real permission flags (`--allow-read=<dir>`, `--allow-net=<host>`), but
    `--allow-ffi` and `--allow-run` amount to full access. Shipping Deno as a second
    runtime only to get flags is not worth it while drivers are trusted anyway.

## 4. Web parity, determinism and collaboration

- **Documents still open on the web.** A port bound to a driver shows a typed
  status, `unavailable: needs driver X on a machine with Y`, instead of failing.
- **Recorded runs, not cached answers.** Query results are not saved today, and
  that should stay true. What a driver produced is saved only as an explicit
  recorded run: data plus provenance (driver id and version, device serial, time,
  inputs). This matches runs in `notes/setups-lines-and-runs.md`. Pure kernels
  downstream recompute from the recording on any machine, the web included.
- **Determinism.** A driver session is effectful and stateful. It must not be
  memoised the way `runJob` memoises a stateless model. It declares its effects in
  `describe`. Pure kernels keep the memo.
- **Collaboration.** Only the machine that holds the grant drives the instrument.
  Others see its recorded or streamed data through the room. Later, a lab PC's
  sidecar could serve its drivers to collaborators as a remote model-interop
  endpoint, behind room auth. The cloud runner can wait.

## 5. Fit with the bitter lesson and with agents

- **Iron owns the boundary:** the typed capability port, the grant, the recorded run,
  undo for what an action writes, and provenance. Code owns the drivers and the
  algorithms. This is the crusade's split. No floor function is added.
- **Agents fit well with this.** The agent already runs in the sidecar with the
  person's permission mode. It can write a driver, try it against the real instrument
  from its shell, and then propose installing it through an `iron` MCP tool such as
  `iron_install_driver`, which asks the person for approval. A document component
  then binds to the driver's typed ports. The agent writes the code, and Iron keeps
  the install step as the trust boundary.
- **The trap:** "the agent has full access, so the components it writes should too".
  That turns every shared document into a program with full access. The agent's
  power belongs to the person at this moment. A document is data that other people
  will open.

## 6. Recommendation

Each stage below gives its exit check.

1. **Measure first.** Run `kernel-latency.ts` on native (Plan 1 follow-up item 4).
   *Exit:* p50 and p99 of frames from input change to drawn answer, for a drag kernel.
   If native misses the budget, the fix is in-process JavaScriptCore or V8 with a
   blocking `collect` in `motion.rs`, not Bun.
2. **Driver pilot in the sidecar,** after NA-2. Use a simulated time-tagger stream,
   then one real serial device. Extend the URL Model path in `ModelLoader.run` into a
   tier 2 session on the sidecar's loopback socket. Don't add a second model runner.
   *Exit:* a plot bound to the driver updates live. A recorded run is saved. The same
   document opens on the web and shows the recording, with an `unavailable` status.
3. **Grants and the typed `device` port or context,** with a Bits UI prompt. *Exit:*
   a fresh document cannot reach the driver until the person approves it, and
   revoking the grant stops it.
4. **Agent writes a driver.** *Exit:* an agent writes a working driver for a device
   it has not seen before, and installs it only after the person approves.
5. **Heavy compute, only when a real task needs it.** Solve jobs over 250 ms go to a
   sandboxed subprocess pool (Bun or native Python) under OS limits. Delete the
   250 ms limit only for jobs declared as long.

**Risks.**
- `bun:ffi` is marked experimental.
- Serial support in Bun relies on N-API addons.
- NI-VISA support on macOS is thin; pyvisa-py-style pure drivers may serve better.
- Vendor dylibs inside a hardened, signed sidecar need
  `disable-library-validation`.
- A sidecar crash takes every driver down, so the sidecar must be supervised and
  restarted.
- Streams must stay out of document storage (see
  `postmortem-universal-patch-algebra.md`).

**What not to do.**
- Don't run document kernels in Bun, and don't call stripped globals a sandbox.
- Don't relay kernels from the webview to Bun.
- Don't save device state or streams into the document. Record runs instead.
- Don't memoise effectful models.
- Don't build a second scene normaliser. `scene.ts` is plain TS and runs anywhere.
- Don't let documents carry code that runs with privileges.
