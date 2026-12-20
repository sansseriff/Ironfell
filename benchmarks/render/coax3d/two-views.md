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
