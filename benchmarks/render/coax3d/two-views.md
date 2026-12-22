# One live document and two camera consumers

20 December 2026 · Browser WebGPU integration experiment. The production
change covers camera invalidation and retained tile safety. The instance
producer, counters and forced raster mode compile only with coax-probe on Wasm.

## Reproduce

From the worktree root, set COAX_FIXTURE to a local private copy of the
animated Coax fixture used by [the lifecycle control](lifecycle.md).
Use a dedicated Vite port. Run the last two commands in another terminal
with the same environment.

```sh
export BASE=http://localhost:5379/Ironfell/
PROFILE=wasm-bench BACKENDS=webgpu EXTRA_FEATURES=coax-probe .claude/skills/run-iron/build.sh
bun run dev --port 5379 --strictPort --force
bun .claude/skills/run-iron/two-views.mjs
ZOOM=1 bun .claude/skills/run-iron/two-views.mjs
```

The driver opens a second real panel onto composition #1 and pans it
independently. The zoom variant also exercises fractional scaling and
forces the raster branch during the experiment so a fast machine cannot
silently skip tile validation. Sleep means covering the linked panel with
another document tab. Iron removes the unused camera and can create a new
target on return. This tests catch-up after release, not a warm GPU cache.

## Boundaries exercised

* **Recording.** Each per-panel embed recording remembers the camera keys
  it actually read, including misses. A changed version with the same
  binding marks its existing display list changed. Binding, size, structural,
  placement and content changes can still require rerecording. Nested 2D
  dependencies retain conservative handling. The independent version cursor
  lives outside immutable drawing commands.
* **Preparation.** A pixel wake reuses prepared drawing commands. The cached
  foreground path needs only its completed image. A textured draw sampling
  raster tiles validates slot allocations after damage and pins them against
  eviction for this frame. Missing or recycled slots force preparation.
* **Producer.** The live model publication flag advances the test clock once
  per publishing dispatch. A synchronous JS kernel in the engine worker
  evaluates closed-form box reflections into a reusable Float32Array. It
  writes one 80,000-byte XY buffer for 10,000 particles on the existing
  WebGPU device. Each camera receives one instanced triangle draw after its
  3D pass and before Iron samples its image. The probe uses two fixture
  occurrence keys and has no production API. No per-row JSON, new ECS
  entities, second editor, shared Wasm heap or image readback in the draw loop.
* **Evidence.** The harness checks camera independence, steady-state work,
  document identity, uploads, draw revisions, visible marker masks before,
  during and after the run, and a tab sleep across many publications. First
  wake is measured at draw encoding. The later screenshot independently
  verifies display. Neither signal alone proves first-scanout timing.
  Layer traversal, drawing, backdrop checks and presentation still cost work.

The probe clock is deliberately scoped to the Coax workload. A real code
model must publish its own typed output with generation, sequence, reset
and backpressure semantics before arbitrary documents can use this path.

## Evidence · 20 December 2026

[Browser records](../results/two-views.json). Chrome 158 on macOS, DPR 1.
Two initial one-panel windows each recorded 61 embed chunks for 61 camera
updates and zero plain chunks. The baseline already avoided layer rebuilds
in that layout. In the two-panel proof, before slot validation, one panel
could still rebuild a layer per frame.

* Normal two-panel window, 51 published steps, 51 shared uploads, 102 camera
  updates and 102 cached-foreground composites.
* Fractional zoom and forced tiles, 60 steps, 60 shared uploads, 120 camera
  updates, 60 cached-foreground composites and 60 general textured draws
  with 60 validated atlas reuses.
* Both windows had zero new plain or embed recordings, zero mirrored layer
  rebuilds, zero content preparations, and 54 layer visits per step. Both
  kept the same 406 document node IDs. In each two-second sleep window
  the visible camera drew 120 times and the covered camera drew zero times.
  The covered reader last drew revisions 216 and 254 respectively. Its first
  returning draws used the then-current revisions 375 and 414.

These are work counts. Timing was not isolated. The design still visits
layers and performs GPU work. Next test an unrelated 2D edit simultaneous
with camera animation against fresh-render pixels, then eliminate measured
residual scans where worthwhile.

## Second milestone · sparse camera updates and authored point batches

20 December 2026. The measurements below use two separate controls. The
Coax driver still exercises the experimental 3D stream. The new points
driver creates an ordinary 2D code model through the SDK in an empty file.
It requires no private fixture.

### Camera updates

The graph's existing dirty, reframe and repartition sets decide whether the
page can stay intact. Each panel recording remembers its layer entity.
Check every camera binding before consuming any version, then notify only
the layers whose sampled images changed. Nested pages, structural edits,
layout changes, new bindings and dirty geometry keep normal reconciliation.
Lifecycle hooks add new and removed chunks to the same pending set. The
extract schedule takes that set, also checking ordinary layers such as
editor overlays. Raster damage reconciliation runs when cache ownership
or a cacheable recording changes. Frame budgets still advance.

The measured steady windows start **after** pan or zoom. Chrome 158 on
WebGPU processed 57 revisions and 114 camera updates in the pan case,
51 revisions and 102 camera updates in the zoom case. The latter reused
the atlas 51 times. Both passed sleep, wake and removal checks. Extraction
visited eight layers per revision (456 and 408 visits), previously 54.
Both recorded zero full chunk reconciliations, raster list scans, plain
or embed recordings and content preparations. The driver checks the
counters directly. This leaves traversal of panel and camera dependencies,
ordinary layers, graph settlement and presentation. The counters do not
measure total CPU or the cost of panning itself.

### Authored producer

Run these from the root with BASE and Vite as above. Use PROBE only
with the instrumented WebGPU build.

```sh
PROBE=1 bun .claude/skills/run-iron/points.mjs
bun .claude/skills/run-iron/points.mjs
MAIN=1 bun .claude/skills/run-iron/points.mjs
GFX=webgl2 bun .claude/skills/run-iron/points.mjs
```

```js
function run({ t }, ui) {
  const xy = new Float32Array([t, 4, t + 10, 8])
  return {
    data: { pressure: t },
    scene: [ui.points({ key: 'gas', xy, diameter: 3, color: '#ff00ff' })]
  }
}
```

A batch has one identity and uniform paint. Overlaps share stroke coverage.
The worker validates up to 100,000 finite XY pairs per scene and snapshots
them in painter order. A shared answer contains JSON metadata and the
packed bytes. Structured clone carries the same reply when shared memory
is unavailable or full. The browser supplies the typed array to Wasm by
node and sequence. Scalar outputs and geometry resolve together in the
existing query. The native webview currently sends the coordinates as JSON.

In the probe, 10,000 points made one scene item. The whole document kept
36 node IDs through clearing and reload. The cloud and a separate gauge
reading its pressure output moved 80 pixels together. The initial 80,000
coordinate bytes produced 160,000 GPU instance bytes because each point
uses a zero-length segment. A pure translation uploaded no new instance
bytes after rebasing. Moving one interior point wrote 16 bytes. The CPU
still snapshots all coordinates, builds double precision columns and
compares edges. A changed origin or separated edits can expand the upload.
The test samples settled frames and does not establish continuous simulation
throughput or simultaneous presentation of dependent models.

Next compare concurrent camera and geometry edits to a fresh render and
measure the CPU cost of publishing sparse versus dense particle changes.

The stock Chrome WebGPU worker, WebGPU main thread and WebGL2 worker
passed the authored pixel and reload checks. Both browser APIs passed
all six smoke assertions without page errors. The native host suite
passed 96 tests with eight ignored. The document point-picking test
and 26 frontend tests passed. Native webview rendering remains unverified.
