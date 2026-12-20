# Retained 3D for linked scientific views

**Decision · 19 December 2026.** Keep Bevy's ordinary forward renderer as the control. First separate the coax jacket's geometry, sampled colour and placement at the producer. Then test persistent material parameters through the ordinary renderer. A second scene database, a command replay engine and a shader compiler would each add substantial work before we know which cost matters. This is source research and a proposed experiment. No new timings.

[Mission M4](../../bitter-lesson/mission.md#first-3d-check--fine-grained-reactivity-on-the-coax-cutaway) needs two independently editable placements, transformed picks and shared geometry. The [prepared replay experiment](../../../benchmarks/render/coax3d/retained.md) explains the caution. Replay handled 71.7% of decisions and matched 36 live image pairs. Coax Chrome CPU fell 6.8% and 6.7% against the same build with full preparation. Worker p95 **rose on both grids in both sweeps**. Sorting changed even on 32 hits. A stable draw list alone cannot establish either correct order or a faster interaction.

## What survives a frame

**Iron.** In `src/document_bridge/materialize.rs`, `mesh_rebuilds` selects geometry, asset and image-related leaves from values, slots and marks. `reconcile` can therefore keep an indexed mesh through a move or recolour. This saving disappears if the upstream kernel emits a whole new mesh for a colour edit. `assign_mesh_materials` interns exact RGBA bits, look and quantized finish. A new key at 1,024 entries clears the lookup while live handles survive. This works for repeated static finishes. A continuous opacity ramp can instead create handles repeatedly. Editing a shared asset in place would recolour its other users.

In `src/bevy_app/scene3d.rs`, `sync_view_images` retains a bucketed target, updates the viewport and publishes an embed version on active frames. A dirty frame resets the awake counter to three. After it settles, the content check can still scan layer intersections per camera, and any `Doc3d` removal dirties all cameras. The query checks transform and active state. A write solely to a texture or uniform needs an explicit wake route verified on a sleeping camera. `compute_liveness` in `src/document_bridge/liveness.rs` follows open composition paths for running producers. A paused one-off edit cannot rely on continuous liveness. Keep the parent 2D composite independently wakeable.

**Filament.** `libs/utils/include/utils/SingleInstanceComponentManager.h` packs component fields and entity in a structure of arrays with an entity-to-instance map. A second, derived structure in `filament/src/details/Scene.h`, `SoaCache::acquire/remove`, stores translations separately and moves the last row, selected columns, extra data and reverse mapping together on deletion. In `Scene.cpp`, `FScene::processDeferredUpdates` can return early, intersect scene membership with dirty entities, or dirty the whole scene on world rotation or shadow policy changes. It explicitly evicts lost components. Yet `FScene::prepare` still copies selected columns across the renderable range and computes translated centres and light positions for the frame. **Adopt** the deletion invariant and the separation of persistent inputs from visibility scratch. **Reject** automatic full-range copies for each quiet Iron view. Count rows visited separately from rows changed.

**Bevy 0.20.0.** `bevy_ecs/src/storage/table/mod.rs` already moves columns together and returns the displaced entity from `swap_remove_unchecked`. A table row is transient. `bevy_pbr/src/render/mesh.rs` shows why packed ECS storage alone predicts little about frame cost. `extract_meshes_for_cpu_building` iterates the query, filters visibility, clears the map and reinserts queued instances. `extract_meshes_for_gpu_building` has changed-component filters, removal streams and retries for unprepared materials. A change filter still has a traversal cost. In `bevy_pbr/src/material.rs`, `queue_material_meshes` removes stale phase entries per retained view, queues newly visible, dirty and pending entities, bins opaque draws by pipeline, draw function, material binding group and slabs, then by mesh asset. Transparent entries retain sorting inputs. **Adopt** these queues and measure the actual extraction mode before adding any packing. One mesh asset can still need multiple bins and two cameras can require opposite transparent orders.

**Aardvark.** In `Aardvark.Rendering/Pipeline/RenderObject.fs`, an identified draw carries separate vertex, instance and uniform providers, pass, surface and adaptive activity. `Resources/Adaptive/AdaptiveResource.fs` creates on first acquire, computes on an outdated read and destroys and resets on last release. `RenderTasks/AdaptiveRenderTask.fs` disposes a replaced inner task and connects the caller to the new one. Performing the selected task still calls `Run`. In `Aardvark.SceneGraph/HighLevelSceneGraph/Instancing.fs`, `inlineTrafo` specializes an effect by selected uniform names, including inverse-transpose normal handling. `applyTrafos` clones a draw, replaces attributes and count, and rejects indirect or already instanced direct calls. **Adapt** this explicit distinction between per-draw and per-instance data. It does not guarantee sparse writes. Keep Iron's existing dependency graph and Bevy asset ownership. A second adaptive evaluator or shader expression rewriter would duplicate responsibilities.

## What to retain and what can change

Use document transactions for authored changes. Derive render data from settled outputs. Keep preview and clock samples transient. Give each visible part a stable placement path plus local part key, with a generation for asynchronous work. Resolve that identity through the bridge for picking, undo and selection. A GPU offset, table row or asset handle cannot identify a particular copy.

| Change | Shared work | Work confined to affected views |
|---|---|---|
| New placement or topology | Acquire immutable mesh by geometry identity and revision, including indices, normals, UVs and local bounds. Reuse across placements. | Register layer membership and bounds, queue visible draws, refresh pick mapping. |
| Parent or part motion | Update affected world transforms, normal transforms and world bounds. Keep vertex data. | Reconsider culling and transparent depth. Handle reflections and singular transforms explicitly in picking. |
| Colour, finish or signal samples | Share immutable defaults. Give independent animated sources their own parameter or texture allocation. Update once per changed source. | Wake consumers, including captures. Reclassify if alpha mode, culling or layout changes. |
| Camera, crop or scale | No mesh or material edits. | Recompute projection, visibility, order and target size only where needed. A crop of a retained image may only need composition. |
| Removal or last consumer closes | Remove old membership before slot reuse. Release handles after pending GPU use. Discard late completions for old generations. | Invalidate the old footprint even if the final object vanished. Drop stale bins and pick IDs. |

If profiling justifies packed instance buffers, group compatible opaque draws and keep a reverse lookup for each occupied slot. On swap removal repair the moved slot, its pick mapping and upload range before drawing. Coalesce adjacent edits, then compare against one dense write at equal payload and visibility. Measure the crossover per backend. Keep small scenes on ordinary draws. Avoid one giant batch that defeats per-view culling or forces transparent instances into a single order.

## Material and lighting decisions

- **Adopt a small typed surface interface.** Keep matte, unlit and double-sided blended glass semantics from `assign_mesh_materials`. Glass currently uses 0.28 alpha for opaque tint input. It is a visual convention, with no requirement for physical transmission. Add UV sampling with explicit colour space, sampler, alpha policy and data range. Preserve unlit scientific colours under lighting changes. Keep numeric values out of pipeline keys unless they actually change fixed state or shader layout.
- **Adapt Filament's material split.** `libs/filamat/src/MaterialBuilder.cpp` separates vertex and material code, typed parameters and shading. `build` selects domain-specific variants before shader generation. `FMaterial::compile` resolves variants and specialization keys against supported programs. `FMaterialInstance::commit` checks texture bindings and updates dirty uniforms via a batch slot or buffer, then commits descriptors. A stable program need not mean a stable descriptor or zero writes. Track all three. Skip a general offline material package toolchain.
- **Extend only on demonstrated need.** Try a standard base-colour texture first. For a missing effect, `bevy_pbr/src/extended_material.rs` lets `ExtendedMaterial` inherit default shader stages, override selected stages and run base specialization before the extension. Expose named inputs via typed ports, contexts and slots. Validate required attributes and bindings on each backend. A vertex displacement must also address bounds, picks and any depth or shadow pass. A fragment discard must agree with depth and selection policy. Require a visible diagnostic for unsupported effects. Defer arbitrary shader graphs and runtime code generation until a concrete creative task needs them.
- **Keep a cheap lighting baseline.** Iron's `setup_3d_scene` uses two unshadowed point lights and disables GPU clustering. Panel and embed cameras select `ClusterConfig::Single` and MSAA off. Aardvark's `Effects/Default/Impl/Lighting.fs` shows a compact selectable two-sided diffuse term and optional specular texture. Use it as an example of composable inputs, not a calibration model. Prioritize authored light placement, intensity, environment and optional contact or directional shadows for depth cues. Compare silhouettes, highlights, thin traces and legibility with fixed exposure. Moving a light changes shading, while only shadow-relevant changes should refresh a shadow map.
- **Gate expensive paths by content and device.** Filament's `FView::prepare` waits for visible lights before scheduling dynamic light assignment to view-space cells. Bevy's `assign_objects_to_clusters` gathers visible lights on CPU when GPU clustering is off and gates probe gathering on storage support. Compare a grid only for many local lights with limited overlap. Two lights covering the apparatus provide little rejection. Budget shadow resolution and caster count separately. Defer cascades, many probes, deferred shading, volumetrics, screen-space reflections, meshlets, GPU occlusion and temporal histories. Each adds passes, resources, variants or invalidation rules. Revisit only with a named scene, measured benefit and a portable path.

## Next unmet check and measurement protocol

First replay identical paused coax edits on the same machine. Keep the normal renderer. Trace producer calls, output revisions, bridge changes, asset events, prepared bindings, phase changes, writes and view wakes. Compare static interning against an independently owned persistent parameter for animated pulse opacity, holding the blend phase constant. Separately cross opaque ↔ blended to force correct requeueing. Stable handles can still trigger asset preparation. Compare frozen submissions with zero, separate and coalesced writes. These controls separate material churn from submission overhead.

Run every row on **native wgpu, browser WebGPU and forced WebGL2**. Record adapter, actual backend, extraction mode, limits, target area, DPR, AA, scene seed and camera sequence. Use one view, then two linked cameras looking from opposite sides plus an independent panel. Hide and reopen one, then close the last. Include a 2D foreground-only edit over a sleeping embed.

| Case | Exercise | Acceptance evidence |
|---|---|---|
| Empty | No 3D panel, empty open panel, delete final part, idle after warm-up. | No stale pixels or hits. After settling, no unnecessary 3D passes or uploads. Report idle scans and retained bytes separately. |
| Tiny | One cable and two placements with independent overrides. Orbit one camera, resize through a bucket at 1× and 2×, undo and redo. | Same geometry allocation, correct selection and glass order in both views, unchanged independent panel, first awake frame correct. No repeatable tiny-scene regression. |
| Sparse | Pause clock. Edit frequency, length, temperature and brass/copper separately. Move one of 1,024 parts, remove a middle slot, reuse it while a texture loads. | Frequency causes zero cutaway work. Length targets 201 RGBA8 samples (804 payload bytes) and about 15 arrow transforms, low KB traffic and no mesh rebuild. Temperature preserves mesh identity. Only affected parts rebuild for metal changes. No stale picks or late texture on replacement. |
| Dense | Animate all 1,024 placements, then thousands. Compare shared vs distinct finishes, scattered vs contiguous writes, deforming fixed topology vs topology changes, two vs many lights. Repeat with plots and pulses. | Compare full uploads and ordinary draws. Bound memory and draw growth, preserve normals, clipping, transparency, picks and synchronization. Report when packing or extra lighting loses. |

Use direct indexed draws, vertex/instance attributes, bounded uniforms and ordinary textures as the WebGL2 control. Check attribute and uniform limits and split batches where necessary. Require no storage buffers, compute, bindless textures or indirect draws there. On native and WebGPU run the portable control first, then enable supported features singly. Compare each path against fresh reconstruction on that backend with identical inputs. Check pixels, object IDs, transformed bounds and ray hits. Record tolerances for cross-backend colour and AA differences before comparison.

Separate cold compilation, steady motion, idle and first wake. Report changed and visited rows, upload calls and bytes including padding, draws per pass, pipeline and binding creations, resident bytes after repeated open/close, CPU per update, GPU timestamps where available and input-to-visible p50/p95. Include browser GPU-process CPU in total browser CPU. Keep elapsed and GPU timings separate. Require repeated end-to-end gains without a tail-latency or correctness regression before replacing any ordinary path.

## Source ledger

Iron `d1cf6b9a`, Filament `3cd45c525741`, Aardvark `6b3a2eba8a8b`, local Cargo sources below. Filament library files outside the sparse checkout were read from Git objects. Paths are relative to the corresponding reference root.

```
deep|iron/src/document_bridge/materialize.rs|mesh_rebuilds, reconcile, assign_mesh_materials and MeshMaterials lifetime
deep|iron/src/bevy_app/scene3d.rs|setup_3d_scene, sync_embed_cameras, sync_view_images and target wake
reviewed|iron/src/document_bridge/liveness.rs|compute_liveness and open composition reach
reviewed|iron/benchmarks/render/coax3d/retained.md|paired replay CPU, p95 and image controls
reviewed|iron/plans/README.md|plan ownership and rendering references
reviewed|iron/plans/bitter-lesson/mission.md|M4 coax acceptance and Trial D evidence
reviewed|filament/libs/utils/include/utils/SingleInstanceComponentManager.h|SoA, getInstance and removal contract
deep|filament/filament/src/details/Scene.h|SoaCache acquire and remove, reverse mapping and side data
deep|filament/filament/src/details/Scene.cpp|processDeferredUpdates and prepare, dirty intersection and full copies
reviewed|filament/filament/src/details/View.cpp|visible light synchronization and froxelization
reviewed|filament/libs/filamat/src/MaterialBuilder.cpp|parameter, materialVertex and build domain variants
reviewed|filament/filament/src/details/Material.cpp|compile and resolved program validation
deep|filament/filament/src/details/MaterialInstance.cpp|commit, texture validation, dirty uniforms and descriptors
reviewed|aardvark.rendering/src/Aardvark.Rendering/Pipeline/RenderObject.fs|IRenderObject and separate providers
deep|aardvark.rendering/src/Aardvark.Rendering/Resources/Adaptive/AdaptiveResource.fs|Acquire, Release, Reset and GetValue
deep|aardvark.rendering/src/Aardvark.Rendering/RenderTasks/AdaptiveRenderTask.fs|updateInner, Perform and Release
deep|aardvark.rendering/src/Aardvark.SceneGraph/HighLevelSceneGraph/Instancing.fs|inlineTrafo, applyTrafos and direct draw restrictions
reviewed|aardvark.rendering/src/Aardvark.Rendering/Effects/Default/Impl/Lighting.fs|lighting, two-sided diffuse and specular input
reviewed|cargo/bevy_ecs-0.20.0/src/storage/table/mod.rs|swap_remove_unchecked and displaced entity
deep|cargo/bevy_pbr-0.20.0/src/render/mesh.rs|extract_meshes_for_cpu_building and extract_meshes_for_gpu_building
deep|cargo/bevy_pbr-0.20.0/src/material.rs|queue_material_meshes, pending retries and phase keys
deep|cargo/bevy_pbr-0.20.0/src/extended_material.rs|MaterialExtension, shader defaults and specialize order
reviewed|cargo/bevy_light-0.20.0/src/cluster/mod.rs|ClusterConfig and storage limits
reviewed|cargo/bevy_light-0.20.0/src/cluster/assign.rs|assign_objects_to_clusters and probe gating
```
