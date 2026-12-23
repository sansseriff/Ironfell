# 3D engine roadmap

22 December 2026 · `TD-1`…`TD-12`, for iron_engine on WebGPU. **The user approved
`TD-6a`, `TD-1` and `TD-2` on 23 December. `TD-6a` is built and reviewed on `t3/engine-3d-build`.
`TD-1` is built on `t3/engine-3d-placement` and awaits review.
`TD-10` is under way in its own thread. The other steps wait for the user.** Read [3D components](../../specs/component-3d.md) for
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

Keys are names, not positions. This is the order to build in.

| # | Key | Step | Needs | Budget |
|---:|---|---|---|---|
| 1 | `TD-6a` | The default look: light and colour | pool-4's open PRs merged | +100 |
| 2 | `TD-1` | 3D placement in the document and SDK | the same PRs, for named outputs | +700 |
| 3 | `TD-2` | A scene that keeps its parts | `TD-1` | +300 |
| 4 | `TD-6b` | Shadows and `light` nodes | `TD-2` | +450 |
| 5 | `TD-3` | Selecting and dragging parts | `TD-2` | +400 |
| 6 | `TD-4` | Materials and colour maps; **M4's first 3D check** | `TD-2` | +450 |
| 7 | `TD-5` | Sharing, instancing and culling | `TD-2` | +400 |
| 8 | `TD-11` | [Systems](../../specs/systems.md): simulation in packed tables | `TD-5` | +900 |
| 9 | `TD-7` | Reflections, exposure and Blender's AgX | `TD-6b` | +350 |
| 10 | `TD-8` | glTF import | `TD-4`, `TD-5` | +700 |
| 11 | `TD-9` | Ports, plugs and mates in 3D ([P1 of ports-3d](../../specs/ports-3d.md)) | `TD-3` | +700 |
| – | `TD-10` | The native app on iron_engine, beside the rest | nothing above | +1,500, then −34,000 with `engine-bevy` |
| later | `TD-12` | Bounced light | `TD-7`, and `TD-10` for the live version | set after a trial |

The look comes first because it is small, it needs none of the rest, and every later
picture is judged with it. `TD-3` to `TD-5` can swap places. `TD-10` touches the host, not
the scene; its agent and this one meet only in `web_ffi.rs` and `Panels::new`.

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

**TD-1 measurements · 23 December 2026.** iron_engine fast Wasm, WebGPU,
headless Chrome 159.0.8154.113 on Apple M5, macOS 27.3. The
[drag check](../../../.claude/skills/run-iron/placement-input.mjs) compares
schema 28 with 29 at 1680 × 1000, 2×. Each drag has 48 pointer samples spaced
32 ms apart. After warmup, alternate which build goes first. Times are median
graph milliseconds per panel draw.

| First six pairs per drag | Heatsink | Beam |
|---|---:|---:|
| Nine independent axes | 6.6492 → 6.6619 (+0.19%) | 10.5482 → 11.9916 (+13.68%) |
| Group direct axes from each repeated item | 6.5610 → 6.4195 (−2.16%) | 10.6823 → 10.3197 (−3.39%) |

The heatsink made 48–49 draws, 308 asks and 880–900 object rows per drag.
The beam made 44–45 draws, 264 asks and 7,788 rows. The first beam result
exceeded the 5% limit. When a repeated item publishes, the graph now evaluates
its direct numeric pose fields together, preserving each axis's readers and
change reports. Formulas and traced evaluations use the usual queue.

A six-pair run of the finished build was inconclusive. The unchanged beam
baseline ranged from 9.16 to 14.57 ms/draw (median 10.1886 vs 12.6502, +24.16%).
The heatsink measured 7.8973 vs 7.7908 (−1.35%). Another build and native tests
were active during follow-up. Stopped that run and excluded both runs.

**Finished build, guarded run.** Set the criteria before running. Require 12
clean pairs per drag and every vector sample within ±6% of its median. Discard
a whole pair if a compiler, Cargo, the native app or another test Chrome overlaps.
One beam pair overlapped Cargo and rustc and was repeated. The run took 4 min 41 s
including the wait. Both passed the +5% gate. The gate uses the median of the
12 candidate/baseline ratios, calculated before aggregating the two columns.

| Drag | Vector median | Numeric median | Median paired change | Max baseline deviation | Draws / asks / object rows / instances per drag |
|---|---:|---:|---:|---:|---|
| Heatsink | 6.3802 | 6.3416 | −0.63% | 3.54% | 48–49 / 308 / 880–900 / 960–1,000 |
| Beam | 10.2859 | 10.3426 | −0.25% | 4.58% | 44–45 / 264 / 7,788 / 8,319–8,496 |

**Correctness.** All seven [component tests](../../../core/iron_document/tests/component3d.rs)
passed, including rejection of schema 28 and dragging an input through a rotated
parent. The [placement check](../../../.claude/skills/run-iron/retained-placement.mjs)
opens two panels on the [fixture](../../../tests/fixtures/parts3d.json). Panels
belong to the workspace. At 1× and 2× both panels changed and matched fresh scenes
pixel for pixel after each edit. Each edit still processed 2,564 object rows and
drew 5,128 instances. Moving a rack, recolouring one part, changing one named
kernel shape and turning the rack wrote 40,960, 320, 3,168 and 40,960 bytes
respectively. TD-2 must share rows across cameras and narrow those updates.
The fast smoke, editor interactions, 3D editing, planes, lighting, edges, boxes
and demos passed. The Bun suite still fails the same 17 preview tests as the
baseline (357 passed, 9 skipped). Review reproduced an arrow cancelling its own input through a second axis.
The fix chooses one requested axis per input before previewing. All nine stage
tests passed, including coupled movement, rotation and scale. Fast smoke and
3D editing at both densities passed again on the same iron_engine setup.
Net +297 against +700.
The native host still depends on the frozen Bevy engine and cannot build with
schema 29. Merge TD-1 only after the native removal stack.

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

## TD-6 · The default look, lights and shadows

**The target**, set by the user: what an agent gets from a simple three.js scene with
little customising. The two web pages that beat Iron in vq-1
(`.agents/bench/vq-1/vq-three-*/arm-a/turn-2.html` in the main checkout) agree closely:

| | Those three.js pages | Iron before TD-6a |
|---|---|---|
| Fill | hemisphere light, white above and `#888888` below, strength 1.4–1.9 | a constant 8% of the base colour |
| Main light | one directional light, 1.5–2.0; one page adds a second at 0.6 | two point lights that fade with distance |
| Colour | no tone curve | `x/(1+x)`, which greys and darkens every colour |
| Shadow | soft, 1024²–2048², on a ground that shows only the shadow at 14% | none |
| Surface | roughness 0.35–0.9, metalness 0–0.3 | similar |

three.js divides diffuse light by π, so those strengths add up to about 1: **a white
surface facing the light comes out white, and colours look as authored.** That is the rule
to keep. No environment map is needed for it.

**`TD-6a`, first.** Replace the two point lights, the 8% and the curve in `forward.wgsl`
with a sky and ground fill, one directional key light and a weak second light from the
opposite side. Start from 0.55 (ground a quarter of the sky), 0.5 and 0.15, as fractions of
full white. They stand still in the page, so an orbit shows form. Default roughness 0.6,
metalness 0. **Deletes** the point lights, the constant and the curve.

*Check:* a white matte face square to the key light is 0.97–1.0 of white and no authored
colour is clipped; an unlit surface is unchanged. All demo 3D pages, light and dark, are
captured before and after for the user to look at, beside the two three.js pictures.

**TD-6a results · 23 December 2026.** iron_engine WebGPU, headless Chrome
159.0.8154.113 on Apple M5, macOS 27.3. Compared with `7347a461`, using the
unmerged demo and design stack together. The sky, ground, key and opposite
fill have strengths 0.55, 0.1375, 0.47 and 0.15. The lower key keeps diffuse
light below 1 even where the lights overlap. Reflections replace a fraction
of the diffuse colour, scaling all three channels together at a bright peak.
The camera uniform fell from 112 to 80 bytes. Matte roughness is 0.6,
metalness stays zero and glass retains its own finish.

* At 1× and 2×, `retained-light.mjs` (~3 s each) measured white facing the
  key at sRGB 253 on all channels, up from 155. Authored #fc8040 drew as
  [250,131,73] lit and [252,128,64] unlit. The unlit result was identical
  before and after. Each colour or look edit wrote one object row (160 B).
  White, tint, unlit and glass each matched a freshly opened scene pixel for
  pixel. Selection, picture planes and 3D editing passed at both densities.
* In the native iron_engine Metal pass on the same M5, linear white was
  250/255 (0.980). [1,0.5,0.25] gave [250,126,64] with no channel clipped.
  Moving the face and camera together by 256 units gave identical RGB.
  All six forward tests and 108 native engine tests passed.
* `retained-demo.mjs` (~25 s per theme) passed all seven pages. The four
  3D views were captured in both themes before interaction at 1680×1000,
  1×. No demo colours needed correction. The beam's discrete stress bands
  and the lack of ground shadows remain visible. Fast smoke passed six
  assertions. Bun still fails the same 17 preview tests as the baseline.
* Net −2 Rust, TypeScript and WGSL lines excluding tests. Next after review,
  measure the `TD-1` graph cost on the heatsink and beam against the 5% gate.

**`TD-6b`, after `TD-2`.** The `light` node, up to eight per page, each with a pose, so a
light in a component moves with it. A page with none keeps the default lights, whose key
light casts a shadow. One sun or spot may cast shadows, into one depth map of 2048² fitted
to the page's bounds and snapped to its texels, drawn from positions alone and softened in
the forward pass. Its key is the light, and the pose, shape, section and visibility of the
parts that cast. Glass casts none. `composition.ground` is `none` or `shadow`: a plane under
the page that shows only the shadow. The SDK's 3D starting example and the demo set
`shadow`; a plain page has `none`, since many 3D pages sit inside a figure.

*Check:* orbit and recolour: zero shadow passes. Moving one part: one. Two cameras: one
map. No crawling edges in an orbit (compare a fixed surface point across 60 frames). Thin
plates at grazing light show neither bands nor gaps. A page whose lights cast nothing
allocates no map. Moving a light is one uniform write plus the map. Then rerun vq-1's
`vq-three-beam` and `vq-three-heatsink` with blind judges: the 3D score was 3.0 against
the web's 4.0 to 4.5. **Ask before that paid run.**

## TD-7 · Reflections, exposure and Blender's AgX

Without something to reflect, metal looks dark; simple three.js scenes use a built-in room
for this. One built-in studio environment, computed once per device on first use: nine
diffuse coefficients and a small cube map blurred per roughness. `composition.environment`
(`studio` or `none`), `environment_turn` and `exposure`, in stops. Add `environment_image`
(an HDR asset) only if a trial needs it.

**View transform.** The user asked on 23 December for the curves recent Blender releases
use. `composition.view_transform` is `standard` (what `TD-6a` draws) or `agx`, Blender's
AgX. This replaces the earlier plan for Khronos PBR Neutral. Apply it to each lit colour in
the fragment shader, before blending, so it needs no extra pass and see-through parts blend
as now. `unlit`, image and `embed` surfaces and the page's background bypass light, exposure
and the transform. Start from the short formula in Filament's `ToneMapper.cpp`, which uses
Blender's matrices. If it misses the check below, use a lookup texture made from Blender's
own table, loaded only by a page that asks for it. Check the licence of whichever is used.

**Decided by the user, 23 December:** AgX is a setting in the JavaScript API, off by
default, and colour scales need their own setting. So:

* `composition.view_transform` starts as `standard`. Page and component code sets it through
  the SDK, like any other page setting, and it is one undoable edit. The agent's API
  description names it and says when to use it.
* A surface can choose for itself: `material.view_transform` is `page` (follow the page) or
  `standard`, and `ui.mesh3d` takes the same option. A surface coloured by a colour map
  (`TD-4`) starts as `standard`, so it matches its legend on an AgX page. Vertex colours
  from a kernel cannot be told apart from paint, so that kernel says so; the SDK's
  colour-scale example does.

AgX compresses and desaturates bright colours on purpose, which is why a lit colour scale
would stop matching its legend. Values from Blender 5.2.2's own configuration, sRGB out of 255, view AgX with no look:

| Lit colour | `standard` | AgX | AgX, one stop brighter |
|---|---|---|---|
| White | 255, 255, 255 | 197, 197, 197 | 217, 217, 217 |
| Mid grey (0.18 linear) | 118, 118, 118 | 118, 118, 118 | 154, 154, 154 |
| Orange | 252, 128, 64 | 208, 128, 85 | 230, 163, 131 |
| Blue | 43, 127, 212 | 63, 132, 188 | 116, 166, 212 |

**Check.** AgX matches Blender within 3/255 on a grid of colours from 10 stops below mid
grey to 6 above, generated by Blender's OpenColorIO and committed as a fixture. With
`standard`, exposure 0 and no environment, a page is pixel-equal to `TD-6b`. On one page,
switching to AgX changes a painted part and leaves a colour-mapped part's pixels alone. An unlit patch
is exact in every environment and transform. A roughness and
metallic grid matches a committed reference. A 2D-only page creates no environment.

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

## TD-11 · Systems

[Systems](../../specs/systems.md): a component's code owns packed tables and steps through
them at a fixed rate; the graph sees one node. Columns travel as
[kernel geometry](../../specs/kernel-geometry.md) does and are drawn as `TD-5` instances.
Build it in three PRs: tables, steps and drawing; then picking, keeping and freezing rows;
then rays and events. **Deletes** the clock-driven use of `state`, and the separate
`ui.points` packet if it is still there.

**Check.** 10,000 balls at 120 steps a second in two views: the same graph nodes and
transactions as one ball, no per-row JSON, one draw per view; report step, transfer and
frame time at 0, 160, 10,000 and 100,000 rows. The same seed gives the same column hashes
after 1,000 steps, at any frame rate and with one view or two. A hidden, unread model takes
no steps. The gauge and the picture always come from the same step. A gun and a target that
share no wiring work, in the order of systems.md §4; a ray for a removed ball finds nothing.
Undo of an input during a run undoes only that input. An agent new to it builds a
simulation from the SDK example, and its result is checked against a known answer.

## TD-12 · Bounced light (later)

Three levels, each a trial before a commitment. See the
[study](../research/engine-3d.md#bevy-and-solari).

1. **Contact shading** where parts meet, from the depth buffer. Cheap and works everywhere.
2. **A still picture that improves.** When nothing moves, trace light paths on the GPU over
   the triangle trees and blend the result in. Iron already refines a still camera. It
   works in the browser, and suits figures and exported pictures.
3. **Live bounced light in the native app,** along Solari's lines, on GPUs with ray tracing.

*Trial check:* level 2 matches a reference path tracer on a white box with one red wall,
and any edit returns to the ordinary picture in the same frame.

## Decided by the user, 22 December 2026

1. WebGL2 is not required for 3D.
2. Every existing 3D page may change its default look; the target is a simple three.js scene.
3. The native app starts now, with a second agent.
4. Blender's AgX is a setting in the JavaScript API, off by default; colour scales keep
   their own setting (23 December, `TD-7`).
