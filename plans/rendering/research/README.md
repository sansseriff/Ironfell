# Renderer investigation · December 2026

Start with the [decisions](../architecture/rendering-architecture.md) and
[implementation order](../implementation/production-roadmap.md). These
source notes explain the alternatives and their failure cases. They describe
Iron at d1cf6b9a. The owner decisions supersede individual recommendations,
including different proposed first steps.

| Question | Source study | Result |
|---|---|---|
| How should large SVGs stay editable? | [SVG residency](svg-residency.md) | Follow-up for iron_engine. Measure direct replay, damage and picking before adding raster tiles. |
| What made an evaluation run? | [Tracing computations](computation-tracing.md) | Follow-up on Salsa, FSharp.Data.Adaptive, Aardvark and React Compiler. An equal result can still be expensive. |
| Why does a marker drag touch every curve? | [Plot dataflow](plot-dataflow.md) | Follow-up on Vega, Observable, Solid and Svelte. Split reads before the JS call and distinguish fixed bounds from autoscale. |
| How should a camera catch up? | [Ordered edits and camera revisions](adaptive-updates.md) | Follow-up outside the original inventory. Keep reader identity through reorder, coalesce adjacent writes, reconcile skipped revisions. |
| What does Aardvark add? | [Reactive execution](reactive-execution.md) | Separate observer progress, membership, content and handle changes in existing consumers. |
| What should iron_engine's 3D take from both? | [3D engine study](engine-3d.md) | Follow-up, 22 December. Aardvark for what is in a scene, Filament for what a camera sees. Feeds the [3D roadmap](../implementation/engine-3d-roadmap.md). |
| When can we overwrite a resource? | [Resources](resource-management.md) | Test divergent revisions and delayed atlas users before changing ownership. |
| When is a curve reusable? | [Geometry](geometry.md) | Keep local geometry while source, semantics and device error permit it. |
| Where should AA be analytic? | [Coverage](antialiasing.md) | First test thin scientific lines. Keep 3D AA configurable. |
| When is an offscreen layer needed? | [Compositing](compositing.md) | Restore group correctness first. Test bounded intermediates and proven clip simplifications. |
| Why does pan cost CPU? | [Visibility and batching](batching-and-visibility.md) | Move the view transform outside the occurrence stream. Count replay separately. |
| Who should own advanced shading? | [3D](rendering-3d.md) | Test stable materials and demand gating in Bevy before expanding the forward experiment. |
| Can all targets run the prototype? | [Backends](backend-architecture.md) | Standalone WebGPU only. Replace storage bindings and isolate the surface and model host. |
| Can JS drive many moving objects? | [Simulation](simulation.md) | Test packed typed output through the existing code-model worker and one instance stream. |

[Scope](scope-and-priorities.md) · [Rejected ideas](rejected-techniques.md) ·
[Open questions and independent review](unresolved-questions.md) ·
[Qualification](../implementation/qualification.md)

## Source inventory

Eight specialist reports and the simulation investigation have individual
source ledgers. [Coverage index](source-coverage.json) pins seven reference
revisions, the Iron baseline and versioned Cargo sources. From this directory
run `python3 coverage.py` to verify paths. Use `--references DIR` for an
alternate clone location. `python3 coverage.py --expand > /tmp/iron-tree.jsonl`
emits the complete pinned Git file inventory plus the named Iron and Cargo
files, including files outside sparse checkouts. Run `--write` after
reviewing new ledger entries. Dependency sources require a populated Cargo cache.

* 140 unique named files, 78 deep and 62 reviewed. Of these, 79 are from
  reference clones, 54 from Iron and seven from dependencies. Deep means
  an implementation trace of the cited mechanism. Reviewed means narrower
  source inspection. Neither means every line in the file was read.
* The extension filter leaves 45,462 unreviewed entries, including tests
  and vendored code. 29,136 entries outside the filter are excluded from
  this pass by rule. Those exclusions are provisional. The inventory
  counts paths, including sparse entries, without claiming source access
  from a directory listing. Reference and redundant classifications
  require an explicit reason. Prioritize missing caller and lifecycle
  evidence for each roadmap step over volume.
* The checkout folder is `~/Documents/PROGRAM_LOCAL/iron-renderer-references`.
  Rive, ThorVG, Aardvark and FSharp.Data.Adaptive have full histories.
  Skia and Filament use shallow sparse checkouts. Vello is shallow.
  Consult each license before using code. Nothing from these clones
  enters Iron's dependency graph.

## Build evidence

On Apple Silicon, both main-app builds completed with SIMD128, the
wasm-bench profile and separate webgl2 and webgpu features. Native UI and
agent sidecar preparation followed by cargo check for iron-native passed.
This verifies compilation and native type checking only. No runtime parity
claim follows. The standalone crate has a wasm-only crate gate and a
WebGPU-only device path.

```sh
for backend in webgl2 webgpu; do
  RUSTFLAGS="-Ctarget-feature=+simd128" cargo build --locked --profile wasm-bench -p ironfell --target wasm32-unknown-unknown --no-default-features --features "$backend"
done
bun run native:ui
bun run agent:build
cargo check --locked -p iron-native --target aarch64-apple-darwin
```
