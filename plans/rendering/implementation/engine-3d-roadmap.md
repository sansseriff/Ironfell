# 3D engine roadmap

22 December 2026 · `TD-1`…`TD-10`, for iron_engine on WebGPU. **Waiting on the user's
approval; no step has started.** Read [3D components](../../specs/component-3d.md) for
what is being built and the [source study](../research/engine-3d.md) for why. Written so
another agent can build it without the conversation behind it.

## Rules for every step

* One step, one PR. Each deletes what it replaces in the same change, and has a net-line
  budget (Rust, TypeScript and WGSL; not tests, documents or fixtures). Check in with the
  user on going over.
* The document graph stays the only reactive system. The engine keeps derived data only.
* **The oracle for every step** is a fresh scene: after each edit, the retained picture
  must equal one from a newly built page of the same document, pixel for pixel, at 1× and
  2×. Counters say the work was small; this says it was right.
* Report work as counts (`frame_stats.work`) beside times. Name iron_engine, the browser
  and the machine.
* Add the scripts below to the run-iron skill with their times, and update its smoke.

**The fixture**, made once in `TD-1` as `tests/fixtures/parts3d.json`: a page with 1,024
loose meshes over 8 shapes; two instances of a 128-part component, one part of which holds
a nested component; one kernel with two named shapes; and two panels on the page.

## Order

| Key | Step | Needs | Budget |
|---|---|---|---|
| `TD-1` | 3D placement in the document and SDK | pool-4's geometry PR for named outputs | +700 |
| `TD-2` | A scene that keeps its parts | that PR merged; `TD-1` | +300 |
| `TD-3` | Selecting and dragging parts | `TD-2` | +400 |
| `TD-4` | Materials and colour maps; **M4's first 3D check** | `TD-2` | +450 |
| `TD-5` | Sharing, instancing and culling | `TD-2` | +400 |
| `TD-6` | Lights and shadows | `TD-4`, `TD-5` | +500 |
| `TD-7` | Environment and colour | `TD-6` | +350 |
| `TD-8` | glTF import | `TD-4`, `TD-5` | +700 |
| `TD-9` | Ports, plugs and mates in 3D ([P1 of ports-3d](../../specs/ports-3d.md)) | `TD-3` | +700 |
| `TD-10` | The native app on iron_engine | nothing above | +1,500, then −34,000 with `engine-bevy` |

`TD-3`, `TD-4` and `TD-5` can go in any order. `TD-10` touches host code, not the scene,
so another agent can run it beside the rest once `TD-2` has settled `panels.rs`. Culling
sits with instancing because both need the same per-camera list of visible parts.

## TD-1 · 3D placement

[component-3d §3, §6, §10](../../specs/component-3d.md#3-placement). In
`core/iron_document`: `facet.rs` (numeric `transform3d`, `template.dims`), `registry.rs`,
`geom.rs` (`local_affine3`), `definition.rs` (`template_of`, `use_ops`), `compose.rs`,
`make.rs`, `detach_ops`, validation, `serial::SCHEMA` 29. Then `gizmo.rs`, `space.rs`,
`handle.rs`'s scene drags, and `code-tools.ts` / `code-prompt.ts`. Rewrite `demo.json` and
the fixtures. **Deletes** `pos`/`rot`/`scale`, both "not in 3D yet" refusals and the 2D
transform that `createCodeModel` puts on 3D groups.

**Check.** `tests/component3d.rs`: one definition with a 2D and a 3D picture, placed in
both kinds of page in one transaction; the six rows of component-3d §2 as assertions, with
the two failures now passing; an override of one axis; save, load, detach, make and undo.
`retained-3d.mjs` passes. **Risk to measure first:** a kernel item now binds nine numbers
instead of three vectors. The graph time of the heatsink and beam drags in
`fourier-input.mjs`'s style must not grow by more than 5%; if it does, let the repeat
template bind a triple in one step before going on.

## TD-2 · A scene that keeps its parts

Replace `World`'s rebuild with a retained scene, in its own file, `engine/scene3d.rs`:

* **Placement nodes**: every node with a pose, opacity or section, with parent links, local
  and world pose. A changed node recomputes its subtree only, and stops where nothing
  changed.
* **Parts**: each drawn node has a slot that stays its own until it is deleted. Freed
  slots are reused after the frame.
* **Rows on the page, not the camera**: a pose buffer (3×4) and a material buffer, written
  once per change and read by every camera. The shader derives the normal from the pose,
  and mirrored parts use a flipped-winding pipeline.
* **Changes by facet**: `transform3d` → poses below it; `fill`, `material` → one material
  row; `mesh`, `line3` → that part's shape; create, delete, move → that subtree.

A page with no 3D view allocates nothing, as now. **Deletes** `World::build` as an update
path, `Revision`, the per-camera object pages and the scalar test buffer.

**Check** (`retained-parts3d.mjs`, on the fixture, two panels):

| Edit | Rebuilds | Pose rows | Material rows | Geometry bytes |
|---|---:|---:|---:|---:|
| Move one 128-part instance | 0 | 128 | 0 | 0 |
| Recolour one part | 0 | 0 | 1 | 0 |
| Change one kernel shape | 0 | 0 | 0 | that shape only |
| Insert, delete, undo one part | 0 | 1 | 1 | 0 |
| Orbit one panel | 0 | 0 | 0 | 0 |

A camera asleep through edits wakes correct. Coax CPU per frame does not regress.

## TD-3 · Selecting and dragging parts

[component-3d §7](../../specs/component-3d.md#7-pointing-selecting-and-dragging).
`space.rs`, `interaction.rs` (`target` tests only 2D leaves), `gizmo.rs`, `sight.rs`,
`contexts` for `std:3d`. **Deletes** `Slide` and `solid_drag`'s x-and-y special case.

**Check** (`retained-parts3d.mjs`): press selects the `use`, double click its part, Ctrl
the nested part; dragging a part bound through two components moves the outer input and
the other pictures of that entity; a ring drag turns one; Escape restores; one undo each;
the second instance never changes; a part under a cut is not picked.

## TD-4 · Materials and colour maps

[component-3d §4, §5](../../specs/component-3d.md#4-shape-material-and-motion): the
`material` facet, `raster` on a mesh, `uvs`, inherited opacity and `section`. Textures use
the existing raster colouring and upload. Coloured cells are blended in linear light and
minified with mipmaps, which also cures shimmering planes. Add
the SDK example and rebuild the demo's coax as a component on it. **Deletes** `mesh.look`,
`mesh.roughness`, `mesh.metallic`, `mesh.image*`, `mesh.crop*`, the texture coordinates
hidden in normals (`PICTURED`), and the coax demo's mesh-colouring kernel.

**Check · M4's first 3D check**, clock paused, on the same machine as a run of today's demo:

* Frequency: zero shape runs that reach the engine, zero geometry, pose, material or
  texture bytes in the cutaway.
* Length or temperature: a texture of about 201 cells (804 bytes) and about 15 arrow
  poses. Zero geometry bytes, and the jacket's shape is the same object before and after.
* Brass to copper: only the parts whose shape differs upload.
* A theme switch runs no `draw: false` kernel.
* A second cable with its own temperature recolours alone. A hidden view does no work.
* An agent that has not seen the design builds a similar part from the SDK example.

## TD-5 · Sharing, instancing and culling

* **Sharing by content**: the document-wide weak table of component-3d §5, and kernels
  remembered by source and inputs.
* **Batches**: opaque parts grouped by pipeline, texture and shape. Each camera keeps one
  list of slot numbers, batch by batch, and draws each batch as instances over it.
* **Culling**: a flat test of world boxes against the camera's planes fills that list.
  Boxes are the union with the section applied. Transparent parts stay sorted by depth.

**Deletes** neighbour-only merging and the opaque-reuse path that production never turns
on (`cache_opaque`), if `benchmarks/render` no longer needs it.

**Check.** 1,000 copies of one part interleaved with 24 others: one upload per shape, at
most 25 opaque draws. Ten equal instances: one kernel run. Zoomed to one instance, the
instance count falls to what is in view. Two cameras facing opposite ways each draw glass
in their own order. Report CPU at 1, 100 and 5,000 parts; the smallest page must not get
slower.

## TD-6 · Lights and shadows

The `light` node, up to eight per page, each with a pose, so a light in a component moves
with it. A page with none keeps a default key light. One sun or spot may cast shadows, into
one depth map of 2048² fitted to the page's bounds and snapped to its texels, drawn from
positions alone and filtered in the forward pass. Its key is the light, and the pose,
shape, section and visibility of the parts that cast. Glass casts none. Add an optional
`composition.ground`: `none` or `shadow`, a plane under the page that shows only shadow.

**Check.** Orbit and recolour: zero shadow passes. Moving one part: one. Two cameras: one
map. No crawling edges in an orbit (compare a fixed surface point across 60 frames). Thin
plates at grazing light show neither bands nor gaps. A page with no shadow light allocates
no map. Moving a light is one uniform write plus the map.

## TD-7 · Environment and colour

One built-in studio environment, computed once per device on first use: nine diffuse
coefficients and a small cube map blurred per roughness. `composition.environment`
(`studio` or `none`), `environment_turn` and `exposure`. Lit colours go through Khronos PBR
Neutral. `unlit`, image and `embed` surfaces bypass light, exposure and the tone curve. Add
`environment_image` (an HDR asset) only if a trial needs it.

**Check.** A white-lit matte patch returns its authored colour within 2/255 across the
range the curve preserves; an unlit one is exact in every environment. A roughness and
metallic grid matches a committed reference. A 2D-only page creates no environment. Then
rerun vq-1's `vq-three-beam` and `vq-three-heatsink` with blind judges: the 3D score was
3.0 against the web's 4.0 to 4.5. **Ask before that paid run.**

## TD-8 · glTF import

An importer in JavaScript turns a `.glb` into **a component definition**: groups and
meshes keep glTF's names and hierarchy, so its parts can be selected, overridden and
connected. Geometry and images become assets by content hash. The engine reads one plain
binary geometry format (the columns of [kernel geometry](../../specs/kernel-geometry.md)
after a short header) and knows nothing of glTF. `mesh.geometry` accepts such an asset.
The source file's hash is kept in `import.source`. STEP, STL and OBJ can later share the
same path. Refuse animation, skins and compressed meshes with a clear message.

**Check.** Import one part twice: one copy of geometry and textures, independent poses,
overrides and picks. Save, reopen offline and undo. Poses, winding, mirrored nodes and
textures match a reference viewer on five Khronos sample models. A bad or truncated file
changes nothing. A 50 MB file does not block the page for more than 100 ms at a time.

## TD-9 · Ports, plugs and mates

P1 of [ports-3d](../../specs/ports-3d.md): anchors in 3D, fastened and revolute mates,
plugging by drag. Frames are derived numbers computed once per anchor from its ancestors'
poses in Rust, not by expanding formulas as 2D does, which would grow with each level.

**Check.** ports-3d's P1 exit, plus: an anchor ten levels deep adds no formula nodes.

## TD-10 · The native app

Today `src-native` hosts `engine-bevy`, and `engine/lib.rs` compiles only for wasm. The
browser ties are few: 33 of about 45 uses are in `web_ffi.rs`; the rest are a clock, an
event call and the canvas in `Panels::new`.

1. **Build natively.** Split `web_ffi.rs` into the editor and a thin browser host. The
   editor takes a small host: time, events out, kernel answers in, a surface, fonts.
   *Check:* the engine's own tests drive a whole editor on Metal without a browser, and
   the wasm size and frame CPU do not change.
2. **Host it on macOS.** Give it the Tauri window's surface, the existing display-link
   pacing and the existing commands. *Check:* the 23 packaged workspace checks pass; a
   native picture of each demo page matches the web engine; latency is no worse than
   [the Bevy host's](../latency-view.md).
3. **Delete `engine-bevy`,** Bevy and the old probes, and re-home the benchmarks that use
   it as a control. *Check:* `cargo tree` has no Bevy in any shipped target.
4. **Windows and Linux.** First a one-day test per system of the one unknown: a
   transparent web view over a wgpu surface, with resizing, scaling and input. Nothing in
   Iron has run there. *Check:* installers built in CI; the workspace checks pass on real
   Windows 11 and Ubuntu machines. **If the overlay fails on Windows,** its web view is
   Chromium-based and may run the web engine as it is; test that before a second design.
   WebKitGTK is not known to offer WebGPU, so Linux has no such fallback.

## Decisions needed from the user

1. **Drop WebGL2 as a requirement for 3D.** The mission's M4 checks still name it.
   iron_engine has never supported it, and supporting it would mean a second path for every
   buffer above. *Recommended: drop it.*
2. **Change how every existing 3D page looks** (`TD-6`, `TD-7`): softer light, shadows and
   truer colours by default, no ground plane unless asked. *Recommended: yes, for all pages.*
3. **When the native app moves.** *Recommended: beside `TD-3` onward, by a second agent,*
   since Windows and Linux wait on it. The alternative is after `TD-5`, with one agent.
