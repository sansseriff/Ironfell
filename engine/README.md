# Active Iron web engine

Run `bun install` and `bun run dev` at the repository root. Open
`http://localhost:5173/Ironfell/?demo&showcase=0` in a WebGPU browser.
Use `bun run wasm` after Rust edits. Check `__iron.engine` in the console
for `retained`. The network panel should show one Iron binary, from
`src-ui/wasm/retained` in development. A missing adapter raises a warning.
There is no Bevy or Vello fallback.

## Follow a frame

1. The shared Svelte shell starts the worker. Vite resolves the engine at
   build time. Each canvas owns one Editor in [web_ffi.rs](web_ffi.rs).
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
the 2D pages that stand in them. Rooms, WebGL2 and native hosting are outside this milestone.
