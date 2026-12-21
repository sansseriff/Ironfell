# Component authoring

**Status:** foundation built 2026-10-18; 2D control redesign built 2026-11-13; slider refresh built 2026-11-16. **Builds on:**
[`component-model.md`](component-model.md) (definitions, linked instances, overrides,
ports, anchors, plugging and mates). **Goal:** every part of the Components tab's demo
(laser, fiber, dial meter, slider, their wiring) can be made from the UI, without code.

**Follow-up, 2026-10-28:** [`authoring-workflows.md`](authoring-workflows.md) owns a
new design investigation into the full journey from ordinary geometry to behavior,
ports, linked representations and computation. The mains/ports/links below remain the
existing foundation; packaging content alone does not establish that all demo behavior
can currently be authored from the UI. The fiber is the first workflow to audit. Its required multi-shape case (fiber plus
separate shadow, shared endpoint controls) also audits empties: geometric attachments
must preserve each point's contour ownership. See that plan's §3.1.

## 0. Decisions

| Question | Decision |
|---|---|
| Where a definition is edited | On the canvas, through its **main**: a placed picture of the definition whose edits change the definition itself (Figma's main component) |
| How a component is made from shapes | Select shapes, **Make component**: the shapes move into a new definition's template, and a main takes their place |
| How instances are made | Duplicate or copy a main (or an instance), or drag one in from the Library tab |
| Colours | Mains solid violet with a `◆◆ name` chip; instances a lighter violet with a `◇ name` chip; parts inside either keep the selection blue (fixing Figma's complaint that both look alike); ports teal |
| Physical ports and settings | A port with an anchor on a picture is physical (plugs, snaps, mates); one without is a setting (laser power, fiber length, meter range), reached by a connection line |
| Pivots | **Create control**, place its pivot (or use the selection centre), then link its rotation. **Place pivot** repositions a static origin while artwork stays in place (§8). |
| Port matching | Same kind; for `value` ports, the same dimension of their values; matching connector and genders when set |
| Fiber to fiber | Allowed: the dropped end follows the end it lands on, which holds |
| A joint's two parts | A split handle on hover: drag a half to pull that part off, the centre to move the joint |
| Standard components | A **Library** dock tab beside Model: a session-tier composition of previews, built at startup from the app's templates; dragging one onto a canvas places an instance |

## 1. Mains

A main is a `use` with an `instance` facet whose `mode` is `main` and whose `def` names the
definition. It figures no entity: it is the definition shown, not a placed thing in the
model. Expansion derives its template like a linked instance's; references to port_specs
stay on the port_specs (there is no entity to copy them to), so a main's ports are never
pluggable.

**Edits inside a main are edits to the definition** (`expand::translate`), so every
instance follows in the same transaction:

| Edit on `#main/part` | Becomes |
|---|---|
| Set a leaf, add or remove a facet | The same on the template node `part` |
| Create a node under `#main/part` or under the main | Created under `part`, or under the template |
| Delete, reparent, reorder | The same on the template node |
| Inside an instance nested in the main (`#main/inner/part`) | An override on the template's `inner` (a definition-level override) |

Deleting a main removes only its picture; the definition stays in the library.
Duplicating or copying a main makes a linked instance (an entity in the model and a
`use`), as Figma's copy of a main is an instance.

## 2. Making and editing

- **Make component** on plain shapes: one transaction that creates the definition and its
  template, moves the shapes into it (positions kept), and places a main where they were.
  On instances, phase 4's make component is unchanged.
- **The port tool** (`P` is the pen; the port tool is in the shape menu): inside a main,
  a click places a port there: a `port_spec` in the definition and an anchor empty in
  the template, named `port 1`, kind `value`, direction `in`. The inspector's Port section
  edits its name, kind, direction, loose end, connector and gender; the empty's rotation
  is its facing, drawn as a short arrow while it is hot or selected.
- **Settings**: the inspector's Component section on a main has **+ input**, which adds a
  `port_spec` with no anchor.
- **Controls**: the shape menu's **Control** places a standalone transform. Select
  sibling objects and **Create control** (Cmd+Alt+G or the inspector), then click its
  pivot, or choose **Use selection centre**. The objects become children; their full
  world transforms stay unchanged. The stored primitive remains `empty`.

## 3. Links: lines from ports

- When a main or an instance is selected, its ports are shown as **pins**: physical ones
  at their anchors, settings along the left (inputs) and right (outputs) edges of its box,
  labelled.
- **Dragging a pin** draws a line to the pointer.
  - Onto another instance's compatible pin: a **connection** (port to port, as plugging).
  - Inside a main, onto a part: a **link**. The drop asks which property (rotation,
    position, size, opacity…) and opens the **mapping popover**: "when `in` goes from
    *a* to *b*, `rotation` goes from *c* to *d*", defaults from the port's range and the
    property's current value. It writes one binding in the definition,
    `scale(#in.port.signal, a, b, c, d)`.
- Lines of existing connections and links are drawn while either end is selected.

## 4. Ports: units, connectors, gender

- `port.connector` (a free string, `""` matches any) and `port.gender` (`any`, `male`,
  `female`, `neutral`). Two ports snap when their connectors are equal or either is empty,
  and their genders pair: male with female, neutral with neutral, `any` with anything.
- A `value` port's dimension is its signal's (`10 mW` is a power); two `value` ports
  connect only when the dimensions agree. Physical kinds (`optical_power`, …) carry theirs.
- The standard slider's `value` output carries a unit (its `unit` setting, `1 mW` by
  default), so slider to laser is a plain connection.

## 5. Fiber joints and the joint handle

- Two loose ends may plug together. The connection's relation to the end that was landed on
  carries `held`; that end keeps its place and the other follows it. Dragging the held end
  moves the joint.
- **The joint handle**: hovering a connected port shows a pill along the way the port
  faces (`anchor.wrot`), a half on each part's side (the parts' centres decide which) and
  a circle in the middle. Until 2026-10-20 it lay along the line between the two parts'
  box centres, which tilted it when a part's box held more than its body (the dial
  meter's readout pulls its centre below the dial).
  A half drags that part off (a plug drag from its port); the circle moves the joint (the
  held end of a fiber joint, or the rigid part of a mate or a plugged end, whose partner
  follows). In 3D the axis is projected; when it points at the camera, the halves become two
  rings.

## 6. The Library tab

- A dock tab beside Model, a composition view like any other. Its composition lives in the
  **session tier** (never saved, never in undo), built at startup from the app's standard
  templates (`iron_document::standard`): each entry a baked preview (the template's shapes
  with resolved values) and a name.
- **Dragging** a preview onto a 2D canvas is one transaction: the definition is copied into
  the document's library on first use (an `import` facet records `std:<key>`; later drags
  reuse it), and a linked instance is placed at the drop point.
- Entries: slider (settings `min`, `max`, `unit`; output `value`), readout, laser, fiber,
  dial meter. A cloud library later adds sources; editing the standard definitions
  themselves is not in scope.

## 7. Built

- **Store, 2026-10-18.** Ports carry `connector` and `gender`; `value` ports match by
  dimension; two loose ends join, the one landed on `held` (`plug.rs`, `anchor.rs`).
  Mains: a `use` with `instance.mode = main` expands its definition's template with no
  entity, and `expand::translate` sends edits inside it (sets, facets, creates, deletes,
  reparents, bindings) to the definition; one level deeper they are definition-level
  overrides. Make component on plain shapes moves them into a new definition and places
  a main at their top-left (`make::make_main`, `Store::extent`). A pasted or duplicated
  main becomes a linked instance (`copy::mains_to_instances`). `author.rs`: `add_port`,
  `add_input`, `edit_port` (each rewriting every instance's `args` in the same
  transaction; `AddFacet` now replaces a dynamic facet whole for this), `wrap_in_empty`,
  `connect`. Tests: `tests/authoring.rs`, `tests/anchors.rs` (joints, gender).
- **Canvas, 2026-10-18.** Mains draw solid violet with a `◆◆ name` chip, instances
  lighter violet with `◇ name`; parts inside keep the blue. Make component works on
  shapes and selects what it made; rectangles and ellipses drawn on a main join its
  definition. The shape menu has Port (a click on a main) and Empty; Cmd+Alt+G and the
  inspector's Wrap in empty wrap the selection. The inspector's Main section (name,
  ports, + input) and Port section (name, kind, direction, loose end, connector,
  gender, value or default) go through one engine call, `document_author`. Selected
  and hot ports show a facing arrow.
- **Lines, 2026-10-18.** A selected component's settings are pins on its box (inputs
  left, outputs right; a main's placed ports at their anchors). A line from an
  instance's pin to another's connects (`author::connect`); from a main's pin onto one
  of its parts it raises `LinkDrop`, and the shell's link popover writes
  `scale(#port.port.signal, a, b, c, d)` on the chosen property through the
  inspector's bind. Existing connections and links are drawn while an end is
  selected. A generic engine event (`send_event_from_worker`) carries `LinkDrop`.
- **Joint handle, 2026-10-18.** Hovering connected ports shows the pill along the line
  between their parts' centres; a half is that part's plug drag, the centre moves a
  rigid part (what is plugged in follows) or a joint's held end. It replaces the
  topmost-wins rule for ports on one spot.
- **Library, 2026-10-18.** `iron_document::standard`: slider (settings `level`, `min`,
  `max`, `unit`; output `value` = level × unit), readout, laser, fiber, dial meter.
  `Store::place_standard` copies a definition in on first use (`import.source =
  std:<key>`) and places a linked instance, one history entry. The Library dock tab
  shows the session composition `library` the bridge builds at startup (baked
  previews, never saved). A drag out of it places the entry at the drop point. A press
  on a slider's knob inside an instance scrubs it, writing through the slider's
  binding to the instance's `level`. A plain-number input (the readout's) takes any
  unit; an input with a unit takes only that unit.
- **Not built:** pin hover cursor; links from an instance's pin to a main's part are
  refused by design (a link lives in a definition); the Library is not searchable; the
  standard definitions are not editable (no main); 3D.


## 8. 2D control redesign (built 2026-11-13)

**Create control** replaces Wrap in empty in the inspector, command registry, default
context menu and Cmd+Alt+G binding. It enters explicit **Place pivot** mode before
mutating the document. Click the canvas or choose **Use selection centre**. Cancel or
Escape leaves no transaction. Changing the selection, document, tool or closing the
placement view cancels it too; undo/redo cancel placement before handling history.
The author API is `create-control {ids, x?, y?}`; coordinates are in the common
parent's space. A single object's default name is `<object name> pivot`.

On an existing control, **Place pivot** changes its origin while compensating each
direct child's translation through the inverse of the control's linear transform.
Rotation, reflection, nonuniform scale and nested parent transforms are preserved;
zero scale is refused. Placement uses the existing `iron_spatial::snap::Targets`
mechanism for edges/centres/corners, path anchors and other controls' origins. Cmd/Ctrl
bypasses snapping. The API `place-pivot {node, x, y}` uses the same planner.

Move drags on the origin or its name tag move the contents. The separate rotation
handle, 34 CSS px from the origin, and box rotation both rotate about the actual origin.
The marker radius is 7 CSS px and its hit radius is 12 CSS px, independent of view zoom,
object scale and DPR; short axes follow the control's orientation. Controls appear only
where the current scope can reach them. **Show controls** in the inspector and
composition settings hides unselected controls; selected controls remain visible so
editing keeps its feedback. Names appear on proximity/selection and their tags can be
dragged over overlapping artwork. Port anchors retain the existing port rings, facing
arrows and plugging interaction, rather than receiving a competing control handle.

**Safe relocation policy:** no baking, rewriting or deleting animation/bindings.
Creation and relocation require static transform slots on every node whose coordinates
change. They refuse bindings reading those transforms (including attached path points),
clips on any affected node or its instances, instance transform overrides, constraints,
auto layout/resizing constraints and port anchors, with a visible reason. Edit a main
rather than an instance; open a nested component's own main for its controls. Edits in
a main translate through `iron_document`, preserving unmodified instance poses. These
restrictions deliberately preserve the document and current pose on rejection. Existing
bound/animated controls still move/rotate through their usual handles; only origin
relocation is restricted. Shape/colour/radius customization remains a later follow-up.

Verification: `tests/authoring.rs` covers rotated/scaled/reflected nested transforms,
full affine preservation, atomic undo/redo, mains and instances, overrides, bound
readers, singular transforms and clips. `transform-controls.ts` drives the real UI at
DPR 1 and 2: create/cancel/Escape, click and centre placement, pivot preservation and
undo, name-tag movement, rotation about the origin, snapping to centres/path anchors,
selection cancellation, visible binding refusal, visibility synchronization and light/
dark screenshots. Run-iron fast smoke and the broad gesture fixture remain gates.


## 9. Slider design and interaction (2026-11-16)

The built-in slider uses a 5 px rounded track and a 16 px rounded-square thumb at
its default 24 px height. `slider.color`, `slider.track_color` and
`slider.thumb_color` default to bindings to `@accent`, `@slider-track` and
`@slider-thumb`. The level takes the theme's accent (light `#2a78d6`, dark
`#3987e5`), the same as a primary button; the slider's own warm-tan
`@slider-accent` was deleted on 2026-12-16 (schema 28). All three fields accept
custom colours or token bindings. The standard component exposes typed
`color | auto` inputs `color`, `track` and `thumb`; Auto follows the theme token.
Its picture is a stack: a header (the label, which wraps, and the value) over the
track, all inside the slider's box. Schema 13 adds these fields; schema 14 adds
template contexts. Older schemas are refused.

One geometry module supplies rendering, SVG export and hit testing. The whole
visible thumb, including its overhang beyond either endpoint, plus a 3 px grab
margin, is interactive; spatial broad-phase bounds include that margin. In 2D,
normal presses anywhere on the control operate it without changing selection.
Track clicks set the target immediately and ease the drawn handle for 120 ms
(`out`); dragging follows directly. Cmd-click (Ctrl-click elsewhere), Layers or
right-click select it for authoring, retaining the ordinary move/resize grips.
Hover outlines only the handle in the slider accent colour, with no bounding box.
There is no extra usage mode.
The Library slider has a sized template whose child follows its width/height;
its instance's selection grips now resize the control rather than a fixed box.

Verification: `tests/slider.rs` covers endpoint geometry, palette defaults, theme
switching, custom colours and reload; `tests/standard.rs` covers Library previews
and typed placement. SVG export and its golden match the new geometry and colours.
`run-iron/slider.ts` checks endpoint grabs, hover pixels (no editor box, accent
feedback on plain and Library handles), track clicks/drags, animation pixels,
modifier selection and plain/Library width grips, with light/dark captures at DPR
1 and 2. Presentation tests cover immediate semantic output, completion,
interruption, undo, reload and no authored intermediate frames. Fast smoke passes
with unchanged expected output.


The input policy is context metadata: `affords.selection="modifier"`,
`chrome.hover_lit="none|control"` (independent of selection's `chrome.lit`), and
`motion.value="out 120"` (or `none`). The Library slider's template names
`std:input`; linked instances inherit that template context unless explicitly
assigned their own. This is reusable by authored controls, without subclasses.
The numeric presentation tween uses the existing frame clock and motion liveness;
it marks the drawn control dirty without publishing interpolated semantic values.
Undo, external changes, direct dragging and disabling motion bypass stale easing.
SVG export and saved files contain the target value.

## JavaScript component definitions and reactive rows

The SDK creates a component in one transaction. A builder runs once when
defining the component. Every placement receives typed inputs and its own
instance state. Changes to a placement settle inside Iron's graph.

```js
const tx = await iron.tx();
const key = tx.defineComponent("ColorKey", {
  width: 180, height: 90,
  inputs: { labels: { type: "any", default: "[]" } },
  build(c) {
    c.repeat(c.root, c.in("labels"), (row, item, index) => {
      c.node(row, "text", {
        content: item,
        x: 0,
        y: { bind: index.formula + " * 18" }
      });
    }, { name: "Labels", key: "label => label" });
  }
});
tx.place(key, page, { inputs: { labels: ["Apple", "Berry"] } });
await tx.commit("Place color key");
```

Here `page` is an existing composition ID. A repeat callback builds one
row template. The collection input and row item/index are graph bindings.
Choose unique keys independent of order. A key expression follows Iron
formula syntax. The standard repeat rules apply, including index fallback
on duplicate keys. A component can also use separate `c.kernel` calls
with explicit inputs and `draw: false` for data-only jobs. An algorithm
belongs in such a job. It need not run once per repeated primitive.

### Library build

The 19 standard definitions live in [src/std](../../core/iron_document/src/std).
They use the same [intent constructors](../../core/iron_document/src/std/component.ts)
as the SDK. The standard modules name local bindings explicitly so they
can refer forward to other parts. SDK builders allocate those aliases.
See [legend](../../core/iron_document/src/std/legend.component.js) and
[plot](../../core/iron_document/src/std/plot.component.js).

Cargo invokes Bun on the trusted repository modules at build time.
[The compiler](../../core/iron_document/compile-components.ts) emits a
catalogue and data in Cargo's output directory. Rust resolves typed intents,
aliases and facets when loading a definition. The authored document stores
the resulting nodes and kernel source. Loading and rendering do not evaluate
the authoring module again. Kernel execution remains sandboxed.
Do not feed untrusted document source to the build compiler.

Library inspection returns JS source and kernel text for standard parts.
Document definitions expose authored properties, binding formulas, stable
IDs and kernel text. This is inspection data, not a second document format.
Gallery fixtures, general XML editing and tree views still have other callers.
There is no standard XML fallback or schema change.

### Qualification

Before deletion, saved each standard::scratch_definition with Store::save
and compared it with the same operation after conversion. All 19 files were
byte-identical. The permanent library test covers save/load and kernel
inspection. The editor test builds a repeated component, verifies a single
callback, reverses overlapping rows, empties and refills the list and
compares pixels with a cold projection. The iron_engine wasm-bench binary
grew from 16,264,519 to 16,354,432 bytes uncompressed. Both source and
compiled data are included. Next measure the startup and download tradeoff
of serving inspection source separately before changing packaging.

The iron_engine smoke harness reported readiness in 376 ms before and
738 ms during parallel native tests after migration. Three isolated reruns
reported 380, 365 and 363 ms. Treat these as a startup sanity check only.
All 27 gallery tabs loaded without errors. The four final 5K Fourier
drag crops matched the incremental collections build exactly, and ten
playback windows had zero model requests and full projections. The final
harmonics drag measured 6.28 ms median and 9.32 ms p95 over 60 redraws.

### Picking and dragging in iron_engine

Keep contextual behavior in document data. The host supplies primitives
such as hit testing, moving a point and opening a projected subject. It must
not branch on page names or component names to choose between them.
The same properties work on `tx.createNode` and `c.node` in a builder.

```js
const wrapper = c.node(c.root, "group", { "affords.style": "select: through" });
c.node(wrapper, "rect", {
  width: 100, height: 80, fill: "#0066ff",
  "affords.style": "drag: none; edit: none"
});
```

The rectangle can be selected through the wrapper. Dragging it does not
move it and double-clicking does not convert it to a path. Use
`affords.scope: "children"` to apply an inline rule to children instead.
A named context attaches through `context.name`. View policies such as
`palette.tools` and `keys.tools` come from the view context. The schematic
maps R to resistor placement and a free 2D page maps it to rectangle.
The retained host can only execute tools it implements. A palette entry
for a wire or a part does not yet provide the schematic placement tool.

Use `await iron.contexts()` to discover the current definitions, field names,
valid states and registered tools. A field's `view` flag tells you which
kind of rule accepts it. The first option is its default. For example, to
give a 2D composition a small toolset with larger handles, use the
composition id as `page` in the following transaction.

```js
const tx = await iron.tx();
tx.defineContext("Workshop", {
  extends: "std:free-2d",
  rules: [
    { match: "view", "palette.tools": "select ellipse pen",
      "keys.tools": "v:select r:ellipse p:pen",
      "chrome.accent": "#00aa33", "chrome.grip": 10 },
    { match: "type:rect", "affords.edit": "none" },
    { match: "type:rect state:selected", "affords.drag": "none" }
  ]
});
tx.setViewContext(page, "Workshop");
const result = await tx.commit("Set workshop");
if (!result.ok) throw Error(JSON.stringify(result.errors));
```

`setViewContext` sets the composition's notation, which also affects
notation-dependent content. Context names are document-wide. Repeating a
definition replaces its document rules. A built-in name overrides that
built-in sparsely. A new name can extend one built-in. Later matching
declarations win. For containers, attach `"context.name": "Inside"` or
supply a `for` selector such as `"type:group layout.mode=stack_x"`.
The container's view rules apply when the selection is inside it. A view
rule can also match `view state:editing-points`. The catalog describes
the shared vocabulary, including capabilities still absent in iron_engine.
The document codec handles serialization internally.

A component builder declares the drag on a container. A painted child can
start the gesture. The nearest drag listener captures it until release,
even if the child disappears. Explicit row handles can still edit a
legend or label inside that container. To paint a decoration above another
control without intercepting its input, set its `affords.style` to
`select: inert`. The web picker skips such a subtree and continues looking
underneath. A non-selectable control (`select: none`) can still receive input. The
timeline ruler uses this distinction to scrub from a child tick or grip.
The iron_engine browser check reproduced a stationary clock before the fix
and reached 2.6 seconds afterwards, with retime, trim and undo passing.
Path bounds are an initial filter. Fills use their winding rule and round solid strokes
use distance to the recorded centerline. Other vector strokes use the
rendering stroker to account for dash gaps, joins and caps.

Inside `tx.defineComponent` the public builder supports the following pattern.

```js
build(c) {
  const offset = c.node(c.root, "let", { name: "offset", value: 0 });
  const pad = c.node(c.root, "group", { name: "pad" });
  c.node(pad, "rect", { width: 120, height: 80, fill: "#dddddd" });
  const drag = c.node(pad, "on", { event: "drag", name: "slide pad" });
  c.node(drag, "set", {
    target: String(offset),
    to: { bind: offset + " + " + drag + ".on.dx" }
  });
  c.node(pad, "rect", { x: { bind: String(offset) }, width: 10, height: 80, fill: "#0000ff" });
  c.node(c.root, "rect", {
    width: 120, height: 80, fill: "#ff0000", opacity: 0.3,
    "affords.style": "select: inert"
  });
}
```

The builder runs once. The document evaluates the set expression during
the gesture. Each move supplies incremental document-space dx and dy plus
listener-local x and y. Release commits one undo step. This test covers
ordinary unmodified drags. Modified selection, wheel routing and full
container selection semantics require separate checks.

See [the browser regression test](../../.claude/skills/run-iron/retained-plot.mjs).
