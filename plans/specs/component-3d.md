# Components in 3D

**23 December 2026.** Placement (TD-1) and the retained scene (TD-2) are built for iron_engine. Replaces the proposal of 2026-11-06. The build order and checks are the
[3D engine roadmap](../rendering/implementation/engine-3d-roadmap.md) (`TD-1`…`TD-12`);
the reasons behind the renderer are in the [source study](../rendering/research/engine-3d.md).
Geometry transport, sections and shape helpers belong to
[kernel geometry](kernel-geometry.md), which this design builds on.

## 1. The goal

A 3D component should be what a 2D one is: defined once, placed many times, with typed
ports, slots, contexts, per-copy overrides, parts you can point at, and drags that set
its inputs. Its shape, its material and its motion must update separately, so that
recolouring a cable's jacket never rebuilds the cable.

Code computes shapes. The document owns what they are called, where they stand and
what they are connected to.

## 2. What already works, and what does not

The [document tests](../../core/iron_document/tests/component3d.rs) repeat the
22 December probe with schema 29. TD-1 fixed the last two rows.

| Checked | Result |
|---|---|
| Two instances of a definition whose template has a group, meshes and a slot | Expand with correct world poses |
| A component inside a component, turned 90° | Correct world poses and nested ids |
| Moving and recolouring one copy's part | Becomes overrides. The other copy is unchanged |
| A part's colour bound to an input | An edit writes the input |
| A part's position bound to an input | An axis drag writes the input even under a turned parent |
| A mesh placed in a slot | Inherits the slot frame, including after detach and undo |

In [TD-2](../rendering/implementation/engine-3d-roadmap.md#td-2--a-scene-that-keeps-its-parts),
moving a parent updates the world poses below it until a pose is unchanged.
Every camera on the page reads the same pose and material rows.
The existing restriction on detaching definitions with nested entities remains.

## 3. Placement

**`transform3d` stores nine numbers** in schema 29. Position is `x y z`, rotation
is `rx ry rz` in radians (intrinsic XYZ, matrix Rx · Ry · Rz), and scale is
`sx sy sz`. Each axis can be bound, dragged back to an input, overridden or keyed
independently. Older snapshots are rejected.

Use bare axes on nodes, as in `<mesh x="2" ry="0.5" sz="3"/>`. For a placement
write `<place def="$d" in="$room" position="1,2,3" rotation="0,0.5,0" scale="1,1,1"/>`.
`tx.place` accepts those triples as arrays. Kernel drawing calls such as `ui.mesh3d`
keep `pos`, `rot` and `scale` triples. The repeat template binds individual numeric axes.

**A node's space** is 2D or 3D, taken from its nearest `composition` or `template`:

* `composition.dims`, as now, and a new **`template.dims`** (`2d` by default).
* `use`, `group`, `empty` and `embed` may carry either transform. Validation refuses the
  one that does not match the space, and refuses a `use` or `embed` with neither.
* `mesh`, `line3` and `camera` are refused in a 2D space. 2D shapes are refused
  in a 3D space; put them on a page and embed it.
* A bare `x` in markup or SDK props means the transform of the node's space.

**A template is found by notation and dims.** A definition can hold a 2D `free` picture
and a 3D `free` picture. Placing it in a page picks the one that fits, so no one has to
invent a `3d` notation. If there is none, the error names what the definition has.

**A 3D `use` takes the full transform,** including uneven and negative scale. A negative
world determinant flips the draw winding. The vertex shader derives normals from
the signed cofactor of the linear transform, including under uneven scale.

**Making a component from 3D parts** works as in 2D: the parts move into a new 3D
template and a main takes their place. The main stands at the mean of the parts'
origins, where the move handles already stand, so nothing moves on screen.

## 4. Shape, material and motion

[The retained scene](../../engine/scene3d.rs) keeps a slot for each surface and
a separate slot for its optional cap under the same node id. Draw order can
change without moving those slots. A deleted slot becomes available next frame.
Each pose and each material takes 48 bytes. A local section plane belongs to the
surface material, so moving a cut leaves the pose and body geometry alone.

TD-2 routes changes by facet and by field within `mesh`. The separate
`material` facet and colour maps below are planned for TD-4.

| Concern | Facet | A change costs |
|---|---|---|
| Shape | `mesh.asset` or `mesh.geometry` | New buffers for that shape only |
| Material | `fill` (colour, opacity) and a new **`material`** | One material row |
| Surface data | `raster` on a mesh | One small texture |
| Motion | `transform3d` | One pose row per part below |

**`material`** holds `look` (`lit`, `glass`, `unlit`), `roughness`, `metallic` and
`emissive`. These leave `mesh`, where they shared a facet with the geometry. `matte` is
renamed `lit`, since a metallic matte surface makes no sense.

**`raster` on a mesh is its colour map.** The facet exists: values, columns and rows, a
palette or colormap, and a range. On a mesh it is sampled at the geometry's `uvs` and
multiplies `fill.color`. The document then holds the *temperatures* along the jacket, not
baked colours, so they can be read, linked to a plot and recoloured. It gains `image` (an
asset) and `smooth` (blend between cells; on by default for a mesh). Image planes become
a `plane` mesh with an image raster, and the `mesh.image*` and `mesh.crop*` leaves go.

**Opacity and section inherit; nothing else does.** `appearance.opacity` on a `group` or
`use` multiplies the parts below it. At zero they are neither drawn nor picked, which is
how a part is hidden per copy.

**`section`** on a `group`, `use` or `mesh` cuts everything below it: `axis` (`x y z`),
`at` (a number, so a drag can move it), `flip`. The plane is in that node's own frame;
turn a group to tilt it. The engine resolves it to world space once per part, and picks
use the same plane. The nearest section wins. A second enclosing one is reported as a
problem on the node, not ignored silently.

## 5. Kernel-backed templates

A kernel belongs to the definition. It **returns named geometry and values as data**, and
the template's authored meshes bind to them. Authored parts keep stable ids that can be
selected, overridden and connected. Use a kernel's keyed scene (`ui.mesh3d`) for parts
whose *number* depends on the data, such as arrows.

```js
const cable = tx.defineComponent('coax', {
  dims: '3d',
  inputs: { metal: 'brass', cut: 0.4, temperature: [], hot: 80 },
  slots: ['cold end'],
  build(c) {
    // Reads only what changes the shape. Temperature is not an input here.
    const shape = c.kernel({ name: 'shape', draw: false, inputs: { metal: c.in('metal') }, source: `
      function run({ metal }, ui) {
        const r = metal === 'brass' ? 1 : 0.865;
        return { data: {
          jacket: ui.tube({ inner: r * 0.86, outer: r, from: -7, to: 7 }),  // with uvs: u along x
          core:   ui.tube({ inner: 0, outer: r * 0.2, from: -7, to: 7 }) } };
      }` });
    const body = c.group(c.root, { name: 'body', section: { axis: 'z', at: c.in('cut') } });
    c.mesh(body, { name: 'jacket', geometry: shape.out('jacket'),
      raster: { values: c.in('temperature'), palette: ['#fdeee3', '#f47230', '#6e2205'], lo: 4, hi: 80 } });
    c.mesh(body, { name: 'core', geometry: shape.out('core'), color: '@copper', metallic: 0.4 });
    c.mesh(c.root, { name: 'handle', asset: 'sphere', z: c.in('cut'), scale: 0.3, drag: true });
    c.slot(c.root, 'cold end');
  },
});
tx.place(cable, page, { position: [0, 2, 0], inputs: { temperature: thermal.out('T') } });
```

Rules this relies on:

* **Typed arrays travel from any named output,** not only from scene items, and an
  output equal to the last one keeps its identity ([kernel geometry](kernel-geometry.md),
  agreed 2026-12-22). A kernel that re-runs and returns the same shape then costs nothing
  downstream.
* **Equal geometry is stored once per document,** across nodes and instances. New columns
  are looked up by a 128-bit hash, then compared, in a weak table. Two cables with the
  same metal share buffers and pick trees.
* **A stateless kernel is remembered by source and inputs, not by node,** so ten equal
  instances run it once.
* **A `draw: false` kernel gets no theme colours.** Today every kernel's input holds all
  the tokens, so switching the theme re-runs geometry.

## 6. Ports, slots and contexts

* **Ports** are unchanged. They belong to the entity, so a schematic, a chart and a 3D
  picture of one entity already share them.
* **Slots** work as in 2D. A child of a `use` names a slot and stands in that slot
  group's frame. `mesh`, `line3`, `light` and `camera` gain the `slot` facet.
* **Contexts** use `std:3d` and the document's own rules. The same four node types gain
  `affords`, `interaction` and `context`, so a part can declare what a press does and
  can light up while hovered.
* **A 2D page inside a component** is an `embed` in the 3D template, as on a page.
* **Anchors, plugs and mates in 3D** are [ports in 3D](ports-3d.md), built as `TD-9`. This
  design only fixes what they stand on: numeric transforms, and frames as derived numbers.

## 7. Pointing, selecting and dragging

A part's identity is its expanded id, `#use/part` or `#use/scene~key/solid`, from the
document to the draw slot and back. It survives a re-run of the kernel, because nothing
uses positions in a list.

**Selecting** follows the context rules already used on 3D pages: a press selects the
outermost `use`, a double click goes into it, and Ctrl or Command reaches the part.
A selected `use` shows one box around its parts, in its own frame.

**Dragging** a pressed part:

1. Find the nearest node, from the part up to its `use`, whose context or `affords` gives
   it a `drag`.
2. With `drag: point`, its bound `x`, `y` and `z` are the directions it can go. One makes
   a rail, two a plane, three the view's plane. The pointer's place becomes numbers, and
   each number is inverted onto the input it reads, through as many components as it
   takes. With `drag: ring; drives: transform3d.rz` it turns instead.
3. With no `drag`, the press moves the whole `use`, as in 2D.

This generalises `space.rs`'s `Slide`, which does the same for kernel items along x and y,
and replaces it. Kernel items gain a `z` axis. Every drag previews live, Escape cancels
it, and it is one undo.

**Coupled axes.** Measure motion from the grab, in the part's parent frame.
An arrow requests only the local axes its direction changes. When a body drag
requests two axes that write the same input, the larger absolute local movement
wins (X, then Y, then Z on a tie). The other axis follows its binding. Moving back
to the grab restores the starting value, even after the leading axis changes.
Scale and turn handles use the same rule within their respective axes.

**The handles** (`gizmo.rs`) work on a `use` unchanged. On a part, an unlocked number gets
its handle and writes the input or an override. A locked one gets none.

## 8. Overrides

As in 2D: any constant leaf of a part, keyed by the definition's own ids, strongest from
the outermost copy. Numeric transforms make them per axis, so moving a part along x in
one copy leaves its y and z following the definition. Geometry can be overridden with
another constant or asset. Bindings cannot reach into an instance; add an input instead.

## 9. Lights inside components

Schema 30 adds `light` with the same transform and slot as a camera. In a lamp
component, bind `visible` to its switch. iron_engine takes up to eight visible
lights in document order. Switching every light off leaves only sky and
ground fill, with no shadow map or ground shadow. The default key and fill
return only when the page contains no light nodes outside `repeat` and `when` templates.
A `when` group that removes the last lamp therefore restores the defaults.
The problems list names omitted lights,
extra shadow requests and requests for point shadows.

* `kind` defaults to `sun`. Sun and spot shine along local −Z. Use
  `iron.lookAt(position,target)` for rotation. The sun has constant strength.
  Point and spot fall off with squared distance and fade to zero by `range`
  (default 10 page units). A spot's `cone` is its half-angle in radians (0.6).
* `color` defaults to white, `intensity` to 1 and `visible` to true. The first
  sun or spot with `shadow` true casts shadows. Authored lights default to false.
* `mesh.cast_shadow` defaults to true. Use false for arrows, labels and ghosts
  that should still receive light, shadows and pointer input. Glass never casts.
  An unlit surface can cast, as with the heatsink temperature field.
* `composition.ground` defaults to `none`. With `shadow`, only the shadow
  appears on a horizontal plane at the lowest visible mesh bound. Glass
  contributes to this height. Lines, lights, cameras and meshes with
  `cast_shadow` false do not. The plane has no node, pick target or camera bounds.

The page environment is planned in `TD-7`. See [systems](systems.md) for
large numbers of moving copies.

## 10. The agent and the SDK

* TD-1 supports 3D placement in `<place>`, `tx.place` and Show on this page.
  `defineComponent` takes `dims`, and its builder supports `mesh`, `line3`, `group`
  and nested placement. A 3D code model creates its group without a 2D transform.
* TD-3 will identify the instance and part in `iron.scene3d`, `pick` and `raycast`.
* TD-4 will replace the monolithic coax kernel with a worked SDK example.
* TD-6b adds `c.light(parent,props)`. Use `tx.createNode(page,'light',props)`
  on a page. The SDK spelling of `mesh.cast_shadow` is `castShadow`, including
  in `ui.mesh3d` and each item of `ui.copies`.

## 11. The earlier open questions, settled

| Question | Answer |
|---|---|
| Uniform scale only, or the full transform? | The full transform (§3) |
| Does make-component from meshes make a 3D template and a main? | Yes, at the mean of their origins (§3) |
| Should a template declare its dims? | Yes, `template.dims` (§3) |
| Can a `use` in 3D have ports drawn on it? | Later, with anchors (`TD-9`) |

## 12. Not in this design

Skinning, morph targets, solid booleans, CAD mates found from geometry, variants, and
constraints between 3D parts before `TD-9`. Publishing and pinned updates are M3 and M6.
