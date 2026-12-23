# 3D engine roadmap

23 December 2026 · `TD-1`…`TD-12`, for iron_engine on WebGPU. **`TD-6a`,
`TD-1` and `TD-2` have merged with the coax result below still undecided.
The user approved building `TD-6b`, now on `t3/engine-3d-shadows` for review.
The web and macOS hosts now share iron_engine (TD-10). The other steps wait for the user.** Read [3D components](../../specs/component-3d.md) for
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
picture is judged with it. `TD-3` to `TD-5` can swap places. The hosts share
[the editor](../../../engine/editor.rs) and `Panels::new`.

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
parent. The [placement check](../../../.claude/skills/run-iron/retained-parts3d.mjs)
opens two panels on the [fixture](../../../tests/fixtures/parts3d.json). Panels
belong to the workspace. At 1× and 2× both panels changed and matched fresh scenes
pixel for pixel after each edit. Each edit still processed 2,564 object rows and
drew 5,128 instances. Moving a rack, recolouring one part, changing one named
kernel shape and turning the rack wrote 40,960, 320, 3,168 and 40,960 bytes
respectively. These are the starting counts for TD-2.
The fast smoke, editor interactions, 3D editing, planes, lighting, edges, boxes
and demos passed. Before TD-10 the Bun suite failed the same 17 preview tests as the
baseline (357 passed, 9 skipped). Review reproduced an arrow cancelling its own input through a second axis.
The fix chooses one requested axis per input before previewing. All nine stage
tests passed, including coupled movement, rotation and scale. Fast smoke and
3D editing at both densities passed again on the same iron_engine setup.
Net +297 against +700.
The macOS host now shares the schema 29 editor. With master `9f244365`
on Apple M5, iron_engine passed 997 Rust tests with 12 ignored across
engine and document, plus six Metal checks. Chrome 159 WebGPU passed
smoke and 2× placement. The dependency check, fast Wasm and UI check
passed (11 warnings). Bun passed 375 tests with nine skipped.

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

**TD-2 measurements · 23 December 2026.** iron_engine fast Wasm, Chrome
159.0.8154.113 headless WebGPU, Apple M5 on macOS 27.3. The
[two-panel check](../../../.claude/skills/run-iron/retained-parts3d.mjs) ran
first on `a4f922da` at 1×. The columns below show the allowed work and
actual `frame_stats.work` deltas across both panels. The old counters
measured object rows visited and total bytes written. The new columns
count uploaded rows and geometry bytes separately.

| Edit | Before · rebuilds / object rows / bytes | Allowed · rebuilds / poses / materials / geometry B | Measured at 1× and 2× | Total bytes |
|---|---:|---:|---:|---:|
| Move or rotate one 128-part instance | 1 / 2,564 / 40,960 | 0 / 128 / 0 / 0 | 0 / 128 / 0 / 0 | 6,144 |
| Recolour one part | 1 / 2,564 / 320 | 0 / 0 / 1 / 0 | 0 / 0 / 1 / 0 | 48 |
| Change one kernel shape | 1 / 2,564 / 3,168 | 0 / 0 / 0 / changed shape | 0 / 0 / 0 / 3,168 | 3,168 |
| Insert or undo deletion | 1 / 2,566 / 410,560 | 0 / 1 / 1 / 0 | 0 / 1 / 1 / 0 | 96 |
| Delete | 1 / 2,564 / 410,240 | 0 / 1 / 1 / 0 | 0 / 0 / 0 / 0 | 0 |
| Reorder | 1 / 2,568 / 410,880 | — | 0 / 0 / 0 / 0 | 0 |
| Move a section | 1 / 2,566 / 320 | — | 0 / 0 / 1 / 0 | 48 |
| Add a cap | 1 / 2,568 / 410,692 | — | 0 / 1 / 1 / 132 | 228 |
| Unmatched surface or clip | 1 / 2,566–2,568 / 0 | — | 0 / 0 / 0 / 0 | 0 |
| Wake after edits | 0 / 1,284 / 205,520 | — | 0 / 0 / 0 / 0 | 80 |
| Orbit one panel | unmeasured | 0 / 0 / 0 / 0 | 0 / 0 / 0 / 0 | 380 |

Every visible panel matched a fresh scene pixel for pixel after each edit
(49 s at 1× and 57 s at 2×). This includes reparenting, a mirrored cube
matching its original, switching themes, sleeping through two edits and
opening a second panel after edits. For out-of-order revisions in either
direction the reference loads the last complete pair. The matching revision
adds or drops the cap. A capped solid owns two slots under one node id.
Moving it writes two poses, recolouring it writes two materials. The local
plane now travels with the material. The shader computes normals from the
pose. Mirrored objects select a pipeline with flipped winding. Only camera data changes on orbit.

The old `World::build`, `Revision`, per-camera object pages and scalar test
buffer are gone. Editor and benchmark draws use the same uploader.
`panels.rs` shrank by 401 lines. Net −9 against +300 at review, −7 after the Bevy probes were removed.

**CPU per draw.** The [guarded test](../../../.claude/skills/run-iron/placement-input.mjs)
compares `a4f922da` and TD-2 on the same iron_engine setup at 1680 × 1000
and 2×. It divides Chrome renderer process CPU time (including worker threads)
by panel draws. GPU and browser process time are excluded. After warmup,
alternate 12 pairs per drag and repeat a whole pair only on overlap with a Rust
build, native app or another test Chrome. A baseline sample beyond ±6% of
its own median invalidates that measurement. The median paired change must
be at most +5% on each of heatsink, beam and coax. Repeat an invalid drag
in full and keep its first valid set.

The first pass took 4 min 34 s. Each repeat took 91–92 s. No pairs
overlapped other test processes. Each row is a separate set of 12 pairs.

| Drag and attempt | Before ms | TD-2 ms | Paired change | Max baseline deviation | Result |
|---|---:|---:|---:|---:|---|
| Heatsink 1 | 27.5420 | 27.4226 | −1.81% | 6.54% | Invalid |
| Heatsink 2 | 27.7018 | 27.7024 | −1.24% | 7.80% | Invalid |
| Heatsink 3 | 27.8285 | 27.4611 | −1.88% | 5.49% | Pass |
| Beam 1 | 30.5583 | 29.5988 | −3.76% | 5.26% | Pass |
| Coax 1 | 5.5712 | 5.7165 | +3.00% | 6.96% | Invalid |
| Coax 2 | 5.4209 | 5.6951 | +6.16% | 10.32% | Invalid |
| Coax 3 | 5.2814 | 5.3145 | +0.79% | 7.16% | Invalid |

On the passing heatsink set the two builds drew 48–49 frames per drag
with 308 requests and 960–980 instances. Object rows fell from 880 to 616.
On beam both drew 44 frames per drag with 264 requests and 8,319–8,496
instances. Object rows fell from 7,788 to 7,480.

**Coax work.** In the third set the old build drew 153–161 frames per drag
and TD-2 drew 154–161. Both recorded 47 updates per drag. Per draw both
had 42 instances, four object patches, one camera render, one composition,
one present and zero rebuilds. Four pulse cylinders move and scale as
their power falls. TD-2 wrote four poses, an average of about 0.32
material rows and no geometry per draw. Median bytes fell from 640 to
207.35. Median spatial time rose from 0.0857 to 0.1230 ms per draw.
The scene retains draw order across frames and changes it on structural
edits. Both versions walk visible slots and sort transparent draws for
the camera. The split layout adds one bind group selection per pass
and a separate write when pulse opacity changes. A separate instrumented
worker run on the same builds counted 153 panel draws per build after
warmup. WebGPU calls per 3D pass went from 23.40 to 23.19 indexed
draws, two to three bind group selections and 1.00 to 1.28 storage writes.
Both made 5.57 total render passes per 3D pass including 2D work. There
is no evidence of extra scene rebuilds or extra draws. The timings do
not isolate the cost of the extra binding and occasional material write.

**Instruction check.** After three invalid coax sets, the reviewer set a
second measure before any instruction samples. Use the same iron_engine
setup and 12-pair process guard. A Chrome trace marker identifies each
tab's renderer before warmup. Read macOS instructions and cycles at both
ends in that process. Require all baseline instruction counts per draw
within ±3% of the median and median paired growth at most +5%.
The run took 4 min 34 s with no pairs discarded. All three baselines
missed the limit. Values below are medians per draw, before → TD-2.
CPU here covers the identified tab's renderer. The earlier CPU runs
summed all renderer processes in the test browser.

| Drag | Million instructions | Paired change | Max baseline deviation | CPU ms | Million cycles |
|---|---:|---:|---:|---:|---:|
| Heatsink | 365.707 → 365.562 | +0.66% | 7.33% | 26.029 → 26.238 | 93.836 → 94.961 |
| Beam | 383.575 → 382.265 | −0.98% | 14.63% | 28.188 → 27.350 | 100.446 → 99.732 |
| Coax | 30.156 → 30.481 | +0.48% | 3.68% | 3.605 → 3.482 | 10.169 → 9.928 |

**Coax was undecided by the preset rule, accepted by the reviewer.**
The CPU passes on heatsink and beam stand. The first two coax sets
showed +3.00% and +6.16%. The last showed +0.79%. In the instruction
run the paired change was +0.48%, with a baseline deviation of 3.68%
against 3%. CPU time and cycles both fell in that run. The reviewer
accepted TD-2 because the call counts also showed no extra passes,
draws or rebuilds, just one more bind group selection and about 0.3 more
small storage writes per draw. The reviewer chose ±3% as an estimate
and judged it too tight for this workload with varying frame counts.
The limit stayed fixed. No instruction set was repeated or pooled.

The reviewer also ran seven seeds of random edits on this iron_engine
WebGPU build at 1×. All 125 comparisons matched a fresh scene with
one initial build per run. The [seeded test](../../../.claude/skills/run-iron/retained-random3d.mjs)
now skips tombstoned nodes and checks every edit. On the same iron_engine
Chrome 159 WebGPU setup on Apple M5, seed 1 at 1× (69 s) and seed 11 at
2× (76 s) passed all 60 comparisons each with one initial build and no
refused edits. Early test captures sometimes caught refinement after
undo or redo. Both tabs now use the two-panel check's capture sequence
before comparing pixels.

**Other checks.** On that machine iron_engine and iron_document passed 975
Rust tests with 12 ignored. All six targeted Metal tests passed separately.
Fast Wasm, the Wasm coax probe, Vite and Svelte checks passed (11 warnings).
On the same iron_engine Chrome setup all six smoke assertions and editor
interactions passed. 3D editing, planes, lighting, edges, boxes and demos
passed at both densities. A separate WebGPU triangle readback on that browser
verified the JS replay (0, 48, 96 bytes) and its five queue controls
(0, 96, 96, 0, 0 bytes). Before TD-10, Bun failed the same 17 preview tests as
the baseline, with 357 passed and nine skipped.

**Native integration · 23 December 2026.** With master `9f244365` on Apple M5,
macOS 27.3, iron_engine dev-opt Metal and Chrome 159.0.8154.113 fast WebGPU
passed the packaged light-theme comparison. Six of the seven 1440 × 900
pictures matched exactly, including all four 3D pages. The low-pass filter
differed at 14 pixels by at most one channel level. Both hosts made 44
model requests and eight projections during reload. The native host accepted
all 44 replies. The comparison took 13 s in the app and 10 s in Chrome.

On that same setup 997 document and engine Rust tests passed with 12 ignored.
All six targeted Metal checks and 12 native app tests passed. Fast Wasm,
the standalone coax probe build, the dependency check, agent build, native UI,
packaging and Svelte checks passed (11 Svelte warnings). Bun passed 375
with nine skipped and no failures. Web smoke passed all six assertions.
Chrome at 2× passed demos, editor, interactions, 3D editing, boxes, parts,
planes, agent, lighting, both-panel comparisons and all 60 random edits
with seed 1. These checks did not repeat the CPU timing trials.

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

Two performance limits carried over from TD-2 leave the pixels correct.

* `Copies` lives for one update. A copy inserted later cannot share geometry
  through that table with the copies already on the page.
* Reusing freed slots can split adjacent instances into several draw calls
  until their slot order matches draw order again.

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
  assertions. Before TD-10 the baseline and TD-6a both failed 17 preview tests.
* With master `9f244365` on Apple M5, iron_engine WebGPU in Chrome 159
  passed smoke and the 2× lighting check. All six Metal checks passed.
  Rust passed 987 tests with 12 ignored. Bun passed 375 with nine skipped.
  Fast Wasm, the dependency check and the UI check passed (11 warnings).
* Net −2 Rust, TypeScript and WGSL lines excluding tests at review, +5
  against master after the Bevy probes were removed. The TD-1 section
  records the heatsink and beam measurements.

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

**TD-6b results · 23 December 2026.** Schema 30 adds [light nodes,
ground and caster controls](../../specs/component-3d.md#9-lights-inside-components).
The page uniform replaces the two hard-coded lights in the forward shader.
The shadow pass reads positions, poses and local section planes. Adjacent
copies share a draw. One 2048² depth texture serves all cameras. Without
a casting light or any caster, only a 1×1 binding placeholder remains.
A ground plane generated by the shader contributes only a shadow.

On Apple M5, macOS 27.3, iron_engine WebGPU in headless Chrome
159.0.8154.113 at 1× and 2×, the two panels of `retained-parts3d` matched
fresh scenes after each edit. A rack move rendered the map once with 262
draws for 1,282 parts. Orbit and recolour rendered it zero times. A new
section or a move with a cap rendered it once. The separate mirror
symmetry comparison changed one red channel by one level in one pixel
per panel at 1×, none at 2×. Reversing triangle diagonals can round a
filtered edge differently. That comparison allows one level in up to
16 pixels. Every retained versus fresh comparison remains exact.

On that same iron_engine setup `retained-shadows` checks 31 states at
each density. With the ground enabled, hiding the only lamp matched zero
intensity pixel for pixel. Both left only sky and ground fill, with no
shadow pass or map. Undo restored the lit scene and its ground shadow.
Deleting the last lamp restored the default key and fill. The document
test also checked that an empty repeat or inactive `when` restores them.
Moving the lamp wrote one 480-byte uniform and drew one
shadow pass. Dragging the lowest part did both once per pointer sample.
Undo restored the prior height. Turning casting off for a part and undoing
it each redrew the map once. Moving an annotation or glass within the page
bounds drew zero passes. Lowering glass below the other meshes changed
only the floor uniform. The point-only page had zero maps.

On iron_engine Metal, Apple M5, a zero-thickness plate at a 1:6 light
slope gave 140 in shadow, 224 in light and 182 at a fixed edge for all
60 orbit frames on the linear test target. Contact darkened immediately
and monotonically. The lit strip had no bands. A vertex colour edit
uploaded 64 bytes, drew no shadow pass and matched fresh pixels.

In the demo, hiding the flow and load arrows removed false shadows on
the cable, beam and ground. The arrows, signal bands, cut handle and
heatsink ghost now set `castShadow` false. The bands are translucent
matte meshes. Opacity alone does not identify glass. At 14% the contact
shadow on a nearly black background is faint (about two sRGB levels).
The four 3D pages were captured at both densities and themes. The paid
vq-1 rerun still needs separate user approval.

On the same Apple M5, iron_engine WebGPU in Chrome 159 and the packaged
iron_engine Metal host matched all four 3D pages pixel for pixel at
1440 × 900 in light mode. Of the other three pages only the low-pass
filter differed, by one level in 14 pixels as in TD-2. Both hosts made
44 model requests and eight projections on reload. Chrome also passed
all 60 random edits with seed 1 at each density against a fresh scene,
the four lighting comparisons and all six smoke assertions.

The document and engine suites passed 999 Rust tests with 12 ignored,
seven targeted Metal tests passed separately and the app passed 12 tests.
Bun passed 375 with nine skipped. Fast Wasm, the coax probe, JS WebGPU
replay, dependency check, agent and native builds and Svelte checks
passed with 11 Svelte warnings. Production Rust, TypeScript and WGSL
grew by 379 lines against a budget of 450.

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

[TD-10.1–3](native-engine.md) landed on 23 December. The shared editor
runs on WebGPU in [the browser](../../../engine/web_ffi/mod.rs) and on
Metal in [the macOS host](../../../engine/native.rs). The Bevy control and
its dependent probes were removed. The [Windows and Linux overlay trials](native-engine.md#td-104--windows-and-linux)
passed. App integration and packaging on those platforms remain open.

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
