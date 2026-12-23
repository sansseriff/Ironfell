# What to take from Aardvark and Filament for 3D

22 December 2026 · Source study at Iron `d100ad80`. No engine code changed and no
new timings. It extends [rendering-3d](rendering-3d.md), [adaptive updates](adaptive-updates.md),
[resources](resource-management.md) and [batching](batching-and-visibility.md), which
already cover resource ownership, sparse uploads, material parameters and command
replay. The design built on it is [3D components](../../specs/component-3d.md) and the
[3D engine roadmap](../implementation/engine-3d-roadmap.md) (`TD-1`…`TD-12`).

## The short answer

Aardvark is powerful because **every input of a draw is separately adaptive**: the
geometry, each uniform, the transform, the surface, whether it is active. A change
reaches one buffer range and nothing else. Iron's document graph already does the
hard half of that. It settles values, reports exactly which leaves changed, and stops
at equal values. What Iron lacks is the renderer half for structure and hierarchy:
`World::update` throws the page's scene away whenever a parent moves or a mesh leaf
changes. That is the first engine step.

Filament's lesson is the opposite one. It rebuilds its draw list every frame and is
fast because the list is flat and cheap. Iron should be adaptive for what is *in* the
scene and simple for what one camera *sees*.

## Where Iron is now

Read from `engine/panels.rs`, `engine/render3d/forward.rs`, `forward.wgsl` and
`engine/solids.rs`.

| Change | What happens today |
|---|---|
| A leaf mesh's pose, `fill.color`, `fill.opacity` | One 160-byte object row per camera. Good. |
| A pose with children: `group`, and any future `use` | `World::update` sets `rebuild`. `World::build` walks the page, reads every model and pose, and issues a new revision token, so every camera compares every row. Geometry buffers survive. |
| Any `mesh.*` leaf, even `mesh.roughness` | The same full rebuild. |
| Create, delete, reorder | The same full rebuild of that page. |
| Two cameras on one page | Each owns and uploads its own copy of all object rows. |
| Off-screen parts | Drawn. There is no culling. |
| Equal geometry on different nodes | Shared only for the built-in primitives. Two instances of one component upload twice. |
| Materials and light | Colour, opacity, roughness, metallic, three looks, no texture coordinates. Two fixed lights, no shadows, no environment, and a tone curve that darkens and flattens base colours. |

## Aardvark, idea by idea

| Idea and source | Iron has | Take | Reject, and why |
|---|---|---|---|
| **Adaptive scene graph.** `Semantics/RenderObject.fs` turns a tree into a set of draws whose inputs are looked up through the scope. | The document tree, component expansion and the change report. | Nothing new at this level. The document *is* the adaptive scene graph. | A second scene graph in the engine. It would compete over edits, preview and time ([rejected](rejected-techniques.md)). |
| **Inherited attributes.** `Core.fs`, `UniformProvider.TryGetUniform`: a uniform a draw lacks is found by name in any enclosing scope. | Contexts inherit behaviour. Tokens inherit colours. | Three inherited drawing facts, and only three: pose, opacity and section plane. Each multiplies or cuts everything below a `group` or `use`. | Inheriting any material value by name. Ports and overrides already say who set a value; name lookup hides it. |
| **Transform stacks.** `Semantics/Trafo.fs`, `flattenStack`: every leaf multiplies its own whole stack, folding neighbouring constants. A `TODO` there admits it. | `world_affine3` does the same walk, for each leaf. | The constant-folding goal. | The per-leaf product. A 100-part assembly repeats the same ancestors 100 times. Filament's version is better, below. |
| **Incremental resources.** `ManagedPool.fs` packs vertex, index and instance data for one attribute layout into shared buffers. Equal inputs share one range, freed by reference count. Each instance value writes only its own slot. | `Rc` geometry, weak buffer cache, coalesced row writes. | Sharing decided by *content*, for all geometry. Instance values in slots that never move while the part lives. | One giant vertex buffer. WebGPU cannot grow a buffer in place, so growth copies everything, and Iron pages have tens of meshes, not thousands. |
| **Compiled command streams.** `CommandTask.fs`: each object keeps a compiled fragment, a dirty set updates only changed fragments, and additions run before removals so shared resources survive. Any command, resource *or output* change re-runs the whole stream into the command buffer. | 2D pages replay render bundles. 3D encodes each time. | Add before remove (Iron's `Slot` reorder already does). Record a bundle for the opaque batches only if a page exceeds about 500 batches and encoding shows up in a trace. | Per-object fragments. A browser has no native code to patch, and earlier measurements show the draw loop is not Iron's cost. Note its ordered passes: this backend logs "renderpass order not implemented", so it does not solve transparency. |
| **Adaptive results.** `RenderToExtensions.fs` wraps a rendered image as a value. | A camera whose inputs are unchanged returns its old picture. | The same rule for the shadow map: a cached value with a key, owned by the page. | – |
| **Shader system.** `Effects/Interop/FShade.fs`: effects are functions composed in order and linked to one input layout. `effectPool` switches between them by an adaptive index without rebinding. | One WGSL module, eight pipelines, and special cases smuggled through `finish.z`. | One input layout for every surface, so changing the look never changes bindings. Named looks as branches or WGSL override constants. | Composing shader source at run time. It adds a compiler, compile stalls and unbounded variants. Revisit when a creative task (trials B or E) fails for lack of it. |
| **Bounds.** `Semantics/BoundingBoxes.fs`, `trySubtract`: removing a box from a union is free when it was strictly inside, otherwise recompute. | `extent = None`, then a rescan. | This exact rule for page and camera framing. | – |
| **Picking.** `HighLevelSceneGraph/Picking.fs` attaches a pick shape to a node. | Triangle trees over the drawn geometry, shared by all users of a shape. | Nothing. Iron's cannot disagree with what is drawn. | Separate pick shapes. |

## Filament, idea by idea

| Idea and source | Iron has | Take | Reject, and why |
|---|---|---|---|
| **Transform hierarchy.** `components/TransformManager.cpp`: parent and sibling links, an early return for an identical matrix, a dirty list, and one top-down pass over what changed. | Nothing kept between frames. | This, for a page's placement nodes: world pose per node, recomputed for the changed subtree only. | Its lazy defragmenting order. Iron pages change structure rarely. |
| **Visibility.** `Culler.cpp`: boxes as separate columns against six planes, no tree. | Boxes in one array, unused for drawing. | A flat loop per camera. At a thousand parts it is a few microseconds and has no structure to maintain. | A spatial tree or GPU culling, until a page has tens of thousands of parts. |
| **Batching.** `RenderPass.h`: a sort key per draw, then `instanceify` merges equal neighbours. | Merges neighbours in document order only. | Group opaque parts by pipeline, texture and geometry, whatever their document order. | Sorting transparent parts by anything but depth. |
| **Material split.** Parameters are data; only fixed state makes a new program. | Mostly true already. | Keep four pipeline axes: triangles or lines, one- or two-sided, opaque or blended, mirrored or not. | A material compiler and package format. |
| **Directional shadows.** `ShadowMap.cpp` fits the map to the camera's view. Its stable mode uses a fixed sphere and snaps to texels so edges do not crawl. | None. | Fit the map to **the page's own bounds**. Iron's scenes are objects, not landscapes. Then orbiting never touches the shadow map, two cameras share it, and it needs no cascades. Take its normal-offset bias. | Cascades, light-space warping, blurred maps. |
| **Environment light.** `IndirectLight.h`: nine diffuse coefficients plus a cube map blurred per roughness. | A constant 8% of base colour. | Both. Compute one built-in studio environment at start-up. No download. | Local probes. |
| **Tone mapping.** `ToneMapper.h` offers Khronos PBR Neutral; `ColorGrading.cpp` applies it from a lookup texture in a later pass. | `x/(1+x)` in the fragment shader. | [PBR Neutral](https://github.com/KhronosGroup/ToneMapping/blob/main/PBR_Neutral/README.md), in the fragment shader. It is about ten lines and is designed to return the authored base colour under even white light. | The extra full-screen pass and grading controls. |
| **Many lights.** `Froxelizer.cpp` assigns lights to view cells. | Two. | A plain list of up to eight. | Light grids, until a page needs more. |
| **Frame graph.** `fg/FrameGraph.cpp` drops passes nobody reads and shares temporary textures. | A fixed order, written by hand. | One rule: a pass runs only if its key changed and something reads its result. | The graph itself. Iron 3D will have three passes: shadow, opaque, blended. |

## What neither gives us

* **A stable identity from picture to document.** Both identify a draw by an engine
  handle. Iron's `#use/part` id must reach the slot, the pick and the selection.
* **Reversible values.** Neither can turn a drag back into the input that placed a part.
  Iron can, for numbers. Its 3D transform stores vectors, which a drag cannot invert.
  See [component-3d §3](../../specs/component-3d.md#3-placement).
* **Unlit truth.** Scientific colours must survive lighting changes. Keep `unlit`
  outside the tone curve and every light.

## Events: a shot in Aardvark, Bevy and Iron

**Aardvark.Rendering has no event system.** A scene can offer a set of pickable shapes, and
`PickTree` keeps them in a tree of boxes that follows the scene. The application asks that
tree for the nearest hit and decides what it means. It then changes ordinary model values
inside one transaction, and everything that depends on them updates. So a shot is a query,
a decision in application code, and one change to shared state. The target needs no link to
the gun; both read the same model. Nothing runs "on the hit object". (Aardvark's separate
application layer adds messages and an `update` function in the Elm style.)

**Bevy** runs the hit as an event on the entity. Observers attached to it or to its parents
run, and an event can climb until someone stops it (`bevy_picking/src/events.rs`).

**Take** Aardvark's shared ray query and single transaction for edits by a person, which
Iron already has. For simulation, take Bevy's rule that an event climbs to the nearest
owner that declares it. [Systems §4](../../specs/systems.md#4-events-between-things-that-were-never-connected)
combines them.

## Bevy and Solari

Bevy 0.20's source is already on disk through Iron's frozen host, so it needs no clone. Its
renderer keeps a second world and scheduler that Iron does not need. These parts are worth
reading at the step that needs them: `bevy_light` for shadow bias defaults and its fit of
the shadow map (`TD-6b`), `bevy_pbr`'s environment map filtering (`TD-7`) and its contact
shadows and ambient occlusion (`TD-12`), and `bevy_picking` for hover and drag events
(`TD-3`). No other Rust engine offers something these steps lack.

**Solari** (`bevy_solari` 0.20, called experimental by its authors) lights a scene live with
bounced light. It samples many lights cleverly per pixel, keeps a cache of light in world
space, and cleans up the noise with NVIDIA's DLSS where that exists. It needs hardware ray
queries and large tables of bound textures. `wgpu` 30 marks ray queries as experimental and
native only, so **this cannot run in the browser version of Iron.** Its own reference path
tracer is the more useful lesson now: the same idea with a software triangle tree works in
a browser when the picture is still. That is `TD-12`.

## Kept as deferred

Screen-space occlusion, reflections, temporal smoothing, volumetrics, mesh LOD, GPU
culling, skinning and morph targets. Each needs a named scene that fails without it.

## Sources read for this study

Aardvark.Rendering `6b3a2eba`: `Aardvark.SceneGraph/Core/Core.fs`,
`Semantics/{RenderObject,Trafo,Surface,BoundingBoxes}.fs`, `Pools/ManagedPool.fs`,
`HighLevelSceneGraph/Picking.fs`, `Aardvark.Rendering/Pipeline/RenderPass.fs`,
`Effects/Interop/FShade.fs`, `Effects/Default/Impl/{InstanceTrafo,DiffuseTexture}.fs`,
`Aardvark.Rendering.Vulkan/Runtime/CommandTask.fs` (`UnorderedRenderObjectCommand`,
`CommandTask.Perform`). Filament `3cd45c52`: `src/components/TransformManager.cpp`,
`src/Culler.cpp`, `src/ShadowMap.cpp`, `src/RenderPass.h`, `src/fg/FrameGraph.cpp`,
`include/filament/{IndirectLight,ToneMapper,LightManager}.h`. Both are Apache 2.0; they
were read, not copied. Also `bevy_picking`, `bevy_light`, `bevy_pbr` and `bevy_solari`
0.20.0 (MIT or Apache 2.0) and Aardvark's `HighLevelSceneGraph/Picking.fs`. PBR Neutral has its own notice to check before its code is used.
