# Iron editor and renderer

Run `bun install` and `bun run dev` at the repository root. Open
`http://localhost:5173/Ironfell/?demo=scene` in a WebGPU browser.
Use `bun run wasm` after Rust edits. Check `__iron.engine` in the console
for `retained`. The network panel should show one Iron binary, from
`src-ui/wasm/retained` in development. A missing adapter raises a warning.
There is no Bevy or Vello fallback.

## Fast and small builds

| Command | Builds | Use it for |
|---|---|---|
| `bun run dev` | fast, then serves it | everyday work; the build takes ~2 s when nothing changed |
| `bun run wasm` | fast | after a Rust edit, with the server already running; reload the page |
| `bun run dev:small` | small, then serves it | trying the small build |
| `bun run wasm:small` | small | after a Rust edit, with `dev:small` running |
| `bun run build` | small, then bundles `dist/` | deployment (`deploy.yml` runs this) |

`fast` goes to `src-ui/wasm/retained` and `small` to `src-ui/wasm/retained-small`, so
neither replaces the other. Vite reads `IRON_WASM` (`fast`, the default, or `small`) when
it starts: `bun run wasm:small` does not change what a running `bun run dev` serves.
Use the fast build unless the user asks for a small one or download size is the subject.

Measured 2026-12-22 on an M5. Frame CPU is the median of two rounds' p50 in
`fourier-input.mjs`, across its four drags:

| | fast (`wasm-bench`) | small (`wasm-small`) |
|---|---|---|
| Raw | 19.1 MB | 12.6 MB |
| Brotli 11 | 3.18 MB | 2.91 MB |
| Frame CPU | baseline | 7-12% less |
| Build | 6-12 s after an edit | ~2 min |

The small build uses `opt-level = 3`, fat LTO, a rebuilt std and no symbol names. Its
panics are bare `unreachable` traps with no message or location, so reproduce a crash in the
fast build. With std also built for size, `opt-level = "s"` reached 2.16 MB for 2-8% more
frame CPU than the fast build, and `"z"` 1.90 MB for 14-26% more. `wasm-opt` is left out
because it took 20-50 s and made the brotli size slightly larger.

## Follow a frame

1. The shared Svelte shell starts the worker. Vite resolves the engine at
   build time. Each canvas owns one [Editor](editor.rs). The [browser bindings](web_ffi/mod.rs) and [native host](native.rs) share its commands, input and frame loop.
2. [document.rs](document.rs) runs document commands and transactions against
   that editor's Store. The inspector, JS SDK, drag previews, clock and history
   see the same document. Model answers return through [the shared decoder](../core/answers.rs).
   [Control routing](interaction.rs) resolves the pressed occurrence through
   document contexts. [Timeline queries](timeline.rs) read the canvas plan.
3. The worker tracks panel rectangles and observes visible compositions and
   their embeds. It advances the Store, collects changes and publishes shell
   events. Closing a view removes its demand unless another view still needs it.
4. [projection.rs](projection.rs) records 2D drawing operations.
   [panels.rs](panels.rs) prepares panel and camera targets, reuses meshes,
   renders [forward 3D](render3d/forward.rs), and composites into one surface.
   The mesh renderer and buffer primitives are in [core/render](../core/render).
   The isolated Coax harness is compiled only with the coax-probe feature.

## Verification and limits

Run `bash engine/check-deps.sh` for the transitive dependency guard. With
the server running, install Bun dependencies once in
`.claude/skills/run-iron`, then run `bun run test:engine` from the root.
Set BASE for another port, DPR=2 for Retina and COAX_FIXTURE for a private
animated document. See the [roadmap](../plans/rendering/implementation/production-roadmap.md)
for measured costs and remaining qualification checks.

This is a working integration. The worker sleeps between explicit wakes.
Each visible page consumes the settled changes once and shares recordings
across panels. Eligible pans update a per-view translation and replay
ordered WebGPU bundles. Adjacent solid draws share upload blocks.
[Display evidence and limits](../benchmarks/render/coax3d/retained-pan.md). Structure changes can
still project and draw all visible panels. SDK spatial inspection constructs an index on demand. Picking
uses local bounds. [Demo qualification](../benchmarks/render/coax3d/retained-demo.md) covers
group opacity, raster cells, color text, gradients and camera composition.
Forward cameras page object storage at device limits and instance adjacent
compatible geometry. They still use fixed lights. `stage.rs` is the one camera that
drawing, pointing and the 3D handles (`gizmo.rs`) share. `space.rs` works in 3D pages and draws
the 2D pages that stand in them. See [native engine verification](../plans/rendering/implementation/native-engine.md) for the Metal tests and desktop host status.
