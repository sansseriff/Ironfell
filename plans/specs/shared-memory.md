# Shared memory between Rust and JavaScript, and a base for plugins

**Status:** an exploration (Opus 5.6, 26 December 2026), asked for by the user while the edge was designed (`OG-13`, [crossing.md](crossing.md)). Nothing of it is built. Its probes imitate the steps of iron_engine and did not run in it. They are not kept.

**What was taken from it:** three sentences in `crossing.md` (§6), and the first step (27 December, `t3/f32-to-gpu`): points go to the GPU as the program gave them, up to a million, and a field looks its colours up in a table (§3). **Next, each by itself:** one feed in the page, with the particle example; then a process beside the native app.

## The answer

**For the graph: no.** It is possible, but it would fix almost none of the faults found so far, and it would save about 5 µs a crossing.

**For large arrays and plugins: yes, but hand over whole frames.** One side fills a buffer, gives it away, and does not touch it again. Shared memory is one way to carry a frame, and it is never where the graph's values live.

**The biggest gain needs no sharing.** A million points take 14.2 ms from a program to the GPU call. Only 1.1 ms of that is copying. Most of the rest is converting numbers back and forth. Left as 32-bit floats on today's route, the same points take 1.7 ms.

I measured this with small probes that imitate the engine's steps, not in the engine itself.

## 1. What is possible

**A separate shared buffer** works in Chrome and in Playwright's WebKit build. The GPU accepts data straight from it in both. Iron already uses one for answers.

**It needs two response headers** (cross-origin isolation). Iron's dev server sends them. GitHub Pages, where `deploy.yml` publishes, cannot. Without them, Chrome had no `SharedArrayBuffer` at all in my test, so the published site needs a route that does without.

**Making the engine's own memory shared** also works. I found no consistent slowdown. I would still not do it:

- Rust's standard library must be rebuilt with a nightly compiler, and strings need an extra copy in Chrome.
- JavaScript writing where Rust reads is a data race, which Rust does not allow.
- A faulty program could overwrite the document.

**Signals and cells can share only part.** Numbers, marks and versions can live in shared memory. JavaScript's strings, records, functions and signals cannot.

**Native:** JavaScriptCore can write into memory Rust gives it, at full speed and without a copy.

## 2. What it would do for the one graph

The faults were about who decides. Memory does not decide anything.

| | Four-step chain, waiting only | Faults it would have prevented (of 36) | What it adds |
|---|---|---|---|
| **a. Packets, as designed** | about 40 µs | – | – |
| **b. Packets, shared both ways** | about 20 µs | about 1 | A worker asleep on memory hears no messages |
| **c. Numbers in shared cells** | about 20 µs | about 2 | Mixed old and new values; two routes for one value |
| **d. The whole graph shared** | less | perhaps 8 | Locks, and half-written state after a crash |

The fault counts are my judgement from reading the council reports. I did not replay the faults.

**The reason against (c) and (d) is lateness.** Iron waits 8 ms for a program, then shows the frame and goes on. From then on both sides run at once. If a drag then changes a shared cell, the program reads the new `a` with the old `b`. The cure is a snapshot for each run, and a snapshot is a packet.

Undo and "a failed step does not count" are similar. With packets, a failed step was never sent. With shared cells, someone must put the old values back, also after a crash.

**So keep the second design's packets.** Moving requests into shared memory too can wait: it saves about 20 µs of an 8 ms budget.

## 3. Large data

Today a cloud of points is copied or converted seven times before the GPU call.

| From program to GPU call | 10,000 | 100,000 | 1,000,000 |
|---|---:|---:|---:|
| Today | 0.16 ms | 1.7 ms | 14.2 ms |
| Today's route, kept as 32-bit floats | 0.04 ms | 0.3 ms | 1.7 ms |
| One copy into a shared frame | 0.02 ms | 0.2 ms | 0.35 ms |

**Built** (iron_engine web, Chrome 159, Apple M5, 27 December), the engine's work in a frame in which every number changes. The program's own time is in it, since the engine waits for that:

| | Before | Now |
|---|---:|---:|
| 10,000 points | 0.70 ms | 0.49 ms |
| 100,000 points | 2.8 ms | 1.5 ms |
| 1,000,000 points | refused | 10.4 ms |
| A field of 10,000 cells | 0.6 ms | 0.5 ms |
| 100,000 cells | 2.5 ms | 1.2 ms |
| 1,000,000 cells | every other frame | 9.8 ms, each frame |

The pictures of points are the same to the byte. In a field three of a thousand channels differ by one level of 255. The shared buffer for answers is 16 MB, from 4, so that a million points fit.

- The last row leaves out finding the bounds, about 0.5 ms for a million points.
- Iron refused more than 100,000 points then.
- A field has a similar problem. Colouring a million cells in Rust takes 12.5 ms, and the GPU could do it.

## 4. Plugins

Yes, handing over frames is a good base. I call the source a **feed**: it is outside the graph and has named inputs and outputs.

**The contract**

1. **Description, sent once.** Each input and output has a name, number type, shape and unit. If one changes, the feed starts a new *epoch*, and frames from the old one are dropped.
2. **Three buffers.** The producer fills one and hands it over with a small message: buffer, epoch, sequence number, time, and the input revision it used. Iron hands it back when done.
3. **Whole or nothing.** A frame exists once its message arrives. Iron checks every size against its own copy of the description.
4. **Newest wins.** Iron picks one frame at the start of its tick and every reader sees that one. A recording needs a queue instead.
5. **Inputs go the other way** as one numbered set, never one by one.
6. **In the document:** the feed, its ports, its settings and its links. Frames are never saved and never undone.
7. **If it dies,** the last frame stays, marked stale. Restarting is a new epoch.
8. **Trust.** Opening a document never starts a process. The user allows each one.

**What carries the frame**

| Producer | Carrier |
|---|---|
| Wasm or JavaScript in the page | A transferred buffer, in its own worker |
| Process beside the native app | A mapped file for the numbers, a local socket for the messages |
| Process beside the browser, or remote | WebSocket, with the numbers behind the message |

In the page I would transfer rather than share. The producer loses access when it sends, so a torn frame is impossible. It needs no special headers, and in my test it was no slower.

**Example 1: particles.** A wasm module runs in its own worker. The document has its `gravity` input, and a points shape reads its `xy` output. Dragging gravity sends revision 41, and the next frame says "used revision 41". Undo restores gravity, not the particles. With 100,000 particles, a changed value showed up in a frame after 0.3 ms.

**Example 2: a field from Python.** Iron creates a file with room for three frames. Python writes one, then sends "buffer 2, frame 318". Moving a million cells took 0.48 ms a frame. When I killed a C producer in mid-stream, no frame was torn.

**Built, for JavaScript in the page** (27 December, `query.rs`, `feeds.ts`, `feed_worker.ts`)

- **In the document** a feed is a `query` with `model="feed:js"`: its code in `source`, its inputs in `input`. An agent writes `tx.createFeed(page, { name, inputs, source })`, and `tx.createPoints(page, { xy: feed.out('xy') })` draws it with no program in between.
- **The code** is `defineFeed((inputs) => { …; return (dt) => ({ xy }); })`. The setup keeps the state, inputs are signals, and the inner function gives the next frame, or nothing: then it rests until an input changes.
- **It never waits and is never waited for.** Each has a sandboxed worker of its own. It is asked for one frame at a time and gives one answer to each question: the next question goes once the engine has taken the last frame, with whatever inputs changed meanwhile. So it cannot run ahead, nothing piles up, no answer comes out of turn, and one that nobody sees stops by itself. The engine takes at most one frame of each at the start of a tick, before all else.
- **Copies:** the frame is packed in the worker and cut out of the packer's buffer, two copies, then handed over without one. So the author may go on using their own arrays.
- **A frame carries the number of the inputs it used.** One of older inputs is shown and marked `stale`, so a drag never stops the picture. One of another source is dropped (that is the epoch).
- **If it throws,** the last frame stays, `stale`, with why in `error`; it goes on when an input changes, and is set up again if that is what failed. A loop without end holds up only itself, and is stopped after a minute; it begins again when an input changes. Deleting the feed, or making it a feed no more, ends its worker, and undoing that starts it from the beginning.
- **Inputs go to it as bytes,** written as a program's are (`tell_value`), so a typed array in one stays what it is.
- **It runs for who sees it.** It begins once every program its inputs read has answered for the first time, so its setup never sees a placeholder. On a hidden page it is not begun, and one that is hidden later stops. **An agent's commit or picture waits for the first frame of a source,** wherever it is, or why there is none, and for nothing after that: a feed is never at rest, so no later frame is the one that an edit made. That is one question, `query_busy`: has the source it has now said anything yet? Only a feed of which it is not so is waited for, or told of by an edit. How it stands is there to be read (`iron.get`, `iron.index`). Its source is listed, read and edited as a code model's. What a definition holds is a blueprint and never runs; each part that is placed has its own.
- **A point that is nowhere** (NaN, or not finite) is a gap. The others are drawn.
- **In a shared document** everyone runs their own: the inputs are shared, the frames are not, and two people do not see the same particles.
- **Measured** in Chrome on an Apple M5, 60 frames a second: with 100,000 particles the engine's thread is busy for 1.4 ms a frame, a program that reads all of them included; with 1,000,000 for 7.9 ms.

Not there: the description of the outputs (1.) with units and shapes, which wants typed outputs; a recording that repeats; feeds in the native app, which says so in `error`; wasm, processes and the network as producers. Each of those is another way to fill the same `take_frame`.

**What to borrow**

- **Arrow:** describe once, send many; data given away no longer changes.
- **DLPack:** a version number, checked first.
- **CLAP** (audio plugins): permanent parameter ids; a drag has a beginning and an end.
- **Triple buffering:** the newest whole frame wins. A seqlock (read again if it changed) suits small inputs only.

WebAssembly components cannot share memory, so they do not help here yet.

## 5. What it means now

**The second design can stay.** I would settle three sentences before building it:

1. **A handle names its holder:** a program in the worker, or a feed.
2. **Drawing is its own kind of reader.** Now a value that Rust reads is sent and unpacked whole. Drawing often needs only the bytes.
3. **A feed is never in a batch.** Its frame arrives as an outside change, once a tick. If a program reads it, the frame is held until that program has answered.

**First step, useful by itself:** keep numeric arrays as 32-bit floats from the program to the GPU, for points and fields. It changes nothing about who decides. **Then** one feed in the page, with the particle example. **Then** the native process.

**Not to do:** share the engine's memory or the graph's cells. Load native plugins into Iron's own process, where a crash takes the document along. Build every carrier before one feed is in use.

## What would change my mind

- **On the graph:** real documents where waiting for crossings takes over 1 ms a frame. Then I would do (b), not (c).
- **On transferring:** a feed that must arrive while the engine is blocked waiting for programs. Only a shared buffer can.
- **On the first step:** the real engine not showing most of the gain my imitation did.
- **On sharing the engine's memory:** Iron needing several Rust threads on the web.

---

# Appendix

## A. Measurements

Apple M5, macOS 27.3, 26 December 2026. The machine was busy (load 10 to 22). Medians. Chrome 159 headless with the real GPU unless noted. 

**Points, from a program's array to the GPU call (ms).** Steps ran one after another on one thread. Packing, the shared buffer and (up to 100,000 points) splitting are Iron's own files. The Rust steps are copied in shape from `query/live.rs`, `retained.rs` and `mesh.rs`. The GPU process's own work afterwards is not included.

| Step | 100,000 | 1,000,000 | |
|---|---:|---:|---|
| Check, and split x from y | 1.02 | 9.2 | conversion |
| Pack | 0.02 | 0.18 | copy |
| Into shared memory | 0.02 | 0.17 | copy |
| Out of it | 0.06 | 0.55 | copy |
| Into the engine's memory | 0.02 | 0.17 | copy |
| To 64-bit, bounds, back to 32-bit, compare | 0.39 | 3.9 | two conversions |
| `writeBuffer` call | 0.19 | 0.24 | copy |

- This table is from one run. The totals in §3 are from a later run. A million points took 14.2 to 17.6 ms over all runs.
- An answer of a million points does not fit today's 4 MB shared buffer, so the engine would send it as a message instead. That costs about 1.6 ms, against 0.7 ms through shared memory.
- WebKit (Playwright build 26.6): 25.7 ms in all for a million points.

**Crossing, there and back:** 10 µs with a message out and shared memory back (today's way), 5 µs with shared memory both ways. The brief has 15 and 5 µs.

**Is a frame ever torn?** The writer ran freely and its worker was stopped at a random moment.

| | Frames read | Torn | Broken after a stop |
|---|---:|---:|---:|
| One shared buffer, no rule | 1,200 | 900 to 962 | 14 or 15 of 20 |
| Three buffers handed over | 4,000 | 0 | 0 of 40 |

**A wasm simulation beside the engine, 100,000 particles:**

| | Changed input to frame, median | 95th percentile |
|---|---:|---:|
| Transferred buffers, no isolation headers | 0.30 ms | 0.40 ms |
| Three shared buffers | 0.5 to 0.8 ms | 7 to 13 ms |

The shared case looks worse because my reader waited in a busy loop, so this does not show that sharing is slower. The transferred version also ran in WebKit without the headers, where the clock was too coarse to time it.

**The engine's memory shared or not:** arithmetic was equal. Work with maps and small objects differed by −3% to +27% between runs in Chrome, and by +15% in one WebKit run. Rebuilding the standard library for the tiny probe took 9 s.

**JavaScriptCore, native:** a loop over 2 million floats took 0.50 ms in its own array and 0.48 ms in memory given by C. A context has no `SharedArrayBuffer` by name. `Atomics.store` worked on the given memory.

**Another process to a native reader, a million cells:**

| | Reader's part | Whole frame |
|---|---:|---:|
| Numbers through the socket (C) | 2.54 ms | 2.87 ms |
| Numbers in a mapped file (C) | 0.11 ms | 0.40 ms |
| Numbers in a mapped file (plain Python) | 0.12 ms | 0.48 ms |

The producers did no real simulation: C filled each frame with one number, and Python copied ready-made frames.

**Not measured:** Firefox (my probe never loaded its page), Safari itself, Windows, a WebSocket feed, a program reading a feed, and any change inside the real engine.

## B. The four ways compared

| | a. Packets | b. Packets, shared both ways | c. Numbers in shared cells | d. All shared |
|---|---|---|---|---|
| **What crosses** | What changed, as a snapshot | The same | Numbers in place, the rest in packets | Only "look again" |
| **Torn reads** | None | None, if handed over whole | Yes, once a program is late | Everywhere, without locks |
| **Who may write** | Each its own packet | The same | One owner for each cell, and only between runs | Whoever holds the lock |
| **A crash leaves** | Nothing | Perhaps a half-written packet, to be ignored | Some cells new, some old | A held lock, half-changed state |
| **An endless loop** | Worker replaced | The same | The same, and cells must be checked | The graph may stay locked |
| **Undo, failed step** | Not sent, so did not happen | The same | Old values must be put back | A log or a second copy |
| **Code (my guess)** | As planned | About 100 lines more | Several hundred more | A new graph on both sides |
| **Without the headers** | Works | Needs (a) as well | Needs (a) as well | Does not work |

**Faults behind the counts in §2**

- **(b)** The native pointer that was kept too long, if Rust owned the memory.
- **(c)** That one, and a program's old size surviving its replacement.
- **(d)** Also those where something had been told once and was then lost, such as outputs after a restart.
- **None of them** would prevent an action writing to the wrong place, links that mean something else than their formula, or odd names and records that packed wrongly.

## C. A frame's message

```
describe  { version, epoch, inputs:  [{ id, name, type, unit, default, min?, max? }],
                            outputs: [{ id, name, type, shape, unit, at }], bytes, buffers: 3 }
set       { epoch, revision, values }                      Iron → feed
frame     { epoch, buffer, seq, applied, time, count }     feed → Iron, then the bytes if the carrier needs them
back      { epoch, buffer }                                Iron → feed
failed    { epoch, why }      close { epoch }
```

- `applied` is the input revision the frame was worked out with.
- `count` allows fewer rows than the shape has room for. Iron reads it once and limits it.
- Shared memory holds only the numbers. Messages carry the order, so Python needs no atomic operations.
- This is a smaller form of `model-interop.md`. I would leave out its credits, leases and negotiation until a feed needs them.

## D. Sources

**Read**

- [Arrow C data interface](https://arrow.apache.org/docs/format/CDataInterface.html): same process only; exported data should be treated as immutable
- [DLPack C API](https://dmlc.github.io/dlpack/latest/c_api.html): version and read-only flag
- [CLAP parameters](https://github.com/free-audio/clap/blob/main/include/clap/ext/params.h) and [process](https://github.com/free-audio/clap/blob/main/include/clap/process.h)
- [WebAssembly components](https://component-model.bytecodealliance.org/design/why-component-model.html): "a component may not export a memory"
- [WebAssembly threads](https://github.com/WebAssembly/threads/blob/main/proposals/threads/Overview.md): shared memory needs a fixed maximum
- [JavaScriptCore typed arrays](https://github.com/WebKit/webkit/blob/main/Source/JavaScriptCore/API/JSTypedArray.h): no-copy arrays and pointer lifetime
- The source of `wasm-bindgen-cli-support` 0.2.130 and `wgpu` 30.0.2 on this machine

**Seen only as search summaries**

- [WebGPU specification](https://www.w3.org/TR/webgpu/): `writeBuffer` accepts shared memory (I tested this in Chrome and WebKit)
- [wasm-bindgen's threading example](https://wasm-bindgen.github.io/wasm-bindgen/examples/raytrace.html): nightly compiler and rebuilt standard library
- [Document-Isolation-Policy](https://developer.chrome.com/blog/document-isolation-policy): one header instead of two, in Chromium only
- [Isolation on GitHub Pages through a service worker](https://github.com/pappadf/granny-smith/pull/290): a workaround, with Safari needing `require-corp`
- [Chrome's local network prompt](https://github.com/GoogleChrome/modern-web-guidance-src/issues/1127): since Chrome 147 a public page needs the user's consent to open a WebSocket to this machine
- [Rerun's architecture](https://github.com/rerun-io/rerun/blob/main/ARCHITECTURE.md): columns sent between processes
- [Unity's `LockBufferForWrite`](https://docs.unity3d.com/6000.0/Documentation/ScriptReference/GraphicsBuffer.LockBufferForWrite.html): writing towards the GPU without a promise of no copy
- [Rust triple buffer](https://github.com/HadrienG2/triple-buffer) and [Boehm on seqlocks](https://www.hpl.hp.com/techreports/2012/HPL-2012-68.html)
- [Unsafe code guidelines discussion](https://github.com/rust-lang/unsafe-code-guidelines/pull/212): memory that others write to
