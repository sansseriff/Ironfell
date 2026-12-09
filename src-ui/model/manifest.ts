/**
 * The system prompt: generated from the registry schema so the vocabulary
 * the model is told about and the vocabulary the validator enforces cannot
 * drift (doc 04 §9.7).
 *
 * In topics (the prompt-topics step, 2026-11-09): a core every edit needs
 * (the view, types, facets, verbs, values, expressions, colours, how to fix
 * a rejected edit), and topics a request may need (components, data and
 * plots, state machines, ports, schematics, contexts, constraints, layout,
 * tables, time, narratives). `topicsFor` picks the topics the document and
 * the request make relevant; the core lists the rest, and the model may ask
 * for any with <topic name="…"/>, answered before it edits (agent.ts).
 */
import type { Schema } from './schema';

/** Everything the prompt draws on from the schema. */
function parts(schema: Schema) {
  const types = Object.entries(schema.types)
    .map(([name, t]) => {
      const comps = t.facets.map((c) => (c.required ? c.kind : `${c.kind}?`)).join(' ');
      const kids = t.children === 'none' ? '' : t.children === 'any' ? '  children: any' : `  children: ${t.children.join(', ')}`;
      return `  ${name.padEnd(9)} ${comps}${kids}`;
    })
    .join('\n');
  const comps = Object.entries(schema.facets)
    .map(([name, fields]) => `  ${name.padEnd(12)} ${Object.entries(fields).map(([f, k]) => { const o = schema.options?.[`${name}.${f}`]; return o ? `${f}:${o.join('|')}` : `${f}:${k}`; }).join(' ')}`)
    .join('\n');
  const contextFields = (schema.contexts ?? []).map((f) => `  ${f.field}: ${f.options.join('|')}\n      ${f.doc} (default ${f.options[0]})`).join('\n');
  const standard = (schema.standard ?? [])
    .map((e) => `    std:${e.key.padEnd(8)} ${e.ports.map((p) => `${p.dir} ${p.name} ${p.kind}${p.default ? ` ${p.default}` : ''}`).join('; ')}`)
    .join('\n');
  return { types, comps, contextFields, standard };
}

export type TopicName = 'components' | 'data' | 'math' | 'machines' | 'ports' | 'schematic' | 'contexts' | 'constraints' | 'layout' | 'repeats' | 'state' | 'tables' | 'time' | 'narratives';

/** A topic: what it covers (listed in the core), its text, and when it is
 *  relevant without being asked for: the document holding what it is about
 *  (`doc`, against the view), or the request naming it (`request`). */
interface Topic {
  summary: string;
  doc?: RegExp;
  request?: RegExp;
  text: (p: ReturnType<typeof parts>) => string;
}

export const TOPICS: Record<TopicName, Topic> = {
  components: {
    summary: 'definitions (components), instances, ports of a component, make-component and place, the standard components',
    doc: /<(?:entity|definition|use) /,
    request: /\b(?:component|instance|place|definition|std:|laser|fiber|meter|slider)/i,
    text: (p) => `DEFINITIONS
  A library root holds definition nodes (components). A definition's interface is
  its port_spec children: an in port (port.dir="in", port.kind="value" or a typed
  kind) is an input whose port.signal is its default; out ports and across/through
  pairs as below. A template child's subtree is the picture for one notation, and
  may bind to a port_spec's port.signal. A port_spec may declare what it carries,
  datatype="…": nm (a length shown in nm; a bare 1550 means 1550 nm), length, number,
  text, bool, color, series, choice(a|b|c), fn(1), like(xs) (in the unit of input xs),
  any; add "| auto" for an automatic default (datatype="like(xs) | auto"). Declared
  inputs refuse misfits when set ("vis is one of hidden, shown") and get the right
  control in the inspector; leave datatype off while exploring: an undeclared port
  connects to anything. show="pin"|"auto"|"settings" and group="Axes" say how an
  input appears on the component's edge and in the inspector. A template with a size (size.w, size.h) is
  resizable: its parts bind to the template's own size ({= #T.size.w - 20}), each
  picture of it holds its own size, and dragging a picture's corner (or setting its
  size.w/size.h) reflows its parts; give text a fixed font size and bind only its
  position, so it moves but never stretches. Simpler than bindings, as in Figma: give
  a sized template's parts constants and constraints.horizontal="left|right|left_right|
  center|scale" constraints.vertical="top|bottom|top_bottom|center|scale" (a corner
  button: right + bottom; a title bar: left_right + top); a resized picture places them. An entity instantiates a definition:
  instance.def names it and args.<name> holds one value per in port, each bindable
  (args.level="{= #O.slider.value}"). Instantiation gives the entity one port per
  port_spec; an in port reads its argument unless a connection feeds it. Its
  picture is a use node (type use, use.notation) with a figures relation to the
  entity. A linked instance (instance.mode="linked") stores only the entity, its
  args and its uses: its ports and each use's picture are derived from the
  definition, with ids like #3B/1A (instance/definition node); the views show its
  ports, not its picture. To see a picture, reply with only <look expand="#use"/>
  (several ids allowed; a use shows its picture, an entity its ports): the view
  comes back with what they derive marked derived, and you answer then. Setting a
  value inside one sets what it
  is derived from when it can (an argument, a slider), else makes an override child
  of the instance; a binding may not reach inside an instance (read its ports), and
  a definition's bindings read only its own nodes. Setting an unknown or wrongly
  typed argument is rejected.

COMPONENT VERBS  (place instances and pictures)
    <edit>
      <make-component of="#rect #dot" name="pump" id="$pump"/>
      <place def="$pump" in="#bench" x="300" y="80" name="P1" id="$p1"/>
      <place entity="$p1" in="#overview" x="40" y="40"/>
      <place def="std:laser" in="#bench" x="40" y="200" power="5 mW"/>
    </edit>
  New nodes are made first, then the component verbs in the order written, so a
  <place def="$d"> may place a definition the same edit writes. A component verb's
  id="$p" names what it made for the whole edit: $p is its picture (a use), and a
  binding reads $p.facet.field (its picture's leaf, $p.transform2d.x) and $p.port (its
  instance's port, $p.x_lo), in a node, a later place's arguments, a circuit or a
  table cell; #use.port does the same for an instance you saw. A <place> may sit
  inside a new group, among its siblings; it goes in that group (no in=).
  place def= puts a new linked instance of a definition (an id, std:<key>, or a $name
  this edit gave) under the model root, named name=, and its picture (a use)
  in= a 2D composition (id or name) or a group in one, at x, y (rot in degrees).
  place entity= adds another picture of an entity a linked instance already is, in
  another composition: one thing, drawn in each. The use's notation is the
  composition's unless notation= picks another of the definition's templates.
  w= and h= give a sized template's picture its box (default: the template's).
  Other attributes (k= or args.k=) are arguments: a value of the input's kind or
  {= expr}. make-component of= turns shapes side by side into a definition shown by
  its main (edit the main to edit the definition; place instances of it), or uses
  of linked instances into one instance of a new definition nesting them. The answer lists each <placed>
  entity, use and definition, and each <made> definition. A component cannot be
  pictured in a 3D composition yet: draw a mesh there and <link-figures> it.
  Standard components (std:<key>, copied in once; each port: name, its kind, an
  input's default):
${p.standard}
  std:plot draws data in a box you size and the person can resize; use it for any
  curve, scatter or bar chart instead of drawing points or rects:
    <edit><place def="std:plot" in="#C" x="40" y="300" w="480" h="280" title="Screen"
      xs="{= range(-15, 15, 241)}" ys="{= pow(cos(pi * $self.xs / #F.port.signal), 2)}"
      style="area" x_label="y (mm)"/></edit>
  xs/ys are series, or f="{= x => …}" with x_min/x_max (sampled at the plot's width).
  $self.k reads this entity's argument k. More series on the same xs:
  series="{= list(record(ys: …, color: @muted, style: 'dashed', label: 'target'))}"
  (color and style default to the next theme series and the first's style).
  style line|smooth|dashed|scatter|area|bars|line+markers; color defaults to @series-1;
  x_min x_max y_min y_max cursor are in the data's unit (y_min="0 mW" for mW data) or
  auto; cursor marks an x and outputs y_at_cursor; reveal 0..1 draws the series on;
  axis titles default to the data's units; outputs x_lo x_hi y_lo y_hi are the ranges in use.
  x_scale linear|log|symlog|time|category, y_scale linear|log|symlog: log shows positive
  values only; time reads x as seconds since 1970 (UTC); category puts xs (or, with xs
  empty, one slot per name) at 0, 1, 2… labelled by categories="{= list('a', 'b')}".
  Mark points and levels in the data's own coordinates, never by computing pixels:
  marks="{= list(record(x: 2, y: 4, label: 'peak', color: @series-2))}" draws ringed,
  labelled points; lines="{= list(record(axis: 'y', at: 20, label: 'V_max'))}" draws
  reference lines across the plot (axis 'x' or 'y'; style 'dashed' or 'solid'). They
  pan, zoom and clip with the curve, and count in the automatic y range.
  vis="hidden" or "shown" plays its disappear or appear (axes, ticks, then the curve).`,
  },
  data: {
    summary: 'series and data functions, drawing curves from numbers, std:plot for any chart',
    doc: /std:plot|series\(/,
    request: /\b(?:plot|graph|chart|curve|data|series|scatter|bar chart|histogram|spectrum|sample|function of|along|signal fiber|offset)/i,
    text: () => `EXPRESSIONS FOR DATA\n  Series (never type out sample values; generate them): range(a, b, n) n values a..b,
  step(a, b, d), fill(val, n), series(a, b, …). Arithmetic and every function above apply per
  element (NumPy-style), a number meeting every element: pow(cos(pi * xs / d), 2).
  len at(s, i) first last sum mean, min(s) max(s) argmin(s) argmax(s), slice(s, a[, b])
  reverse(s) cumsum(s) diff(s) dot(a, b) integrate(xs, ys), interp(xs, ys, x), where(cond, a, b)
  (comparisons give 1/0 per element),
  ease(curve, t) shapes progress t (0–1) by an easing curve: linear ease_in ease_out
  ease_in_out ease easy_ease hold, or "cubic-bezier(x1, y1, x2, y2)"; window(t, a, b)
  maps the slice a–b of t to 0–1 (a delay or stagger): a staggered draw-on is
  trim.end="{= ease('easy_ease', window(#p, 0.3, 0.6))}". Clip keys take the same
  names in easing.
  log10 ln exp, sinc(x) = sin(x)/x, sig(x, n) n significant
  figures, isnan(x), kind(v), concat(s1, s2, …), unit_of(x), in_unit(x, 'nm'),
  iferror(value, fallback) (fallback when value fails, a failed input included).
  Functions & 1D solvers: x => body or (x, y) => body is a function value; map(s, f),
  sample(f, a, b, n), minimize(f, lo, hi[, n]) and maximize(f, lo, hi[, n]) (n-point coarse
  scan, default 17, then local golden-section refinement; return record(x, value)),
  solve_root(f, lo, hi) (continuous f; returns root or NaN), and f(x) calls one. Its
  references are read when it is made (so a function bound to a slider is remade when the
  slider moves); deref is top-level only, never inside a lambda.
  Paths & geometry (plain-number coordinates, pixels) for a bound path.d:
  points(xs, ys) a polyline, polygon(xs, ys) the same closed, bezier(x0, y0, c1x, c1y,
  c2x, c2y, x1, y1) one cubic; a non-finite sample breaks the line. SVG path text
  works too: 'M ' + str(x0) + ' ' + str(y0) + ' L ' + str(x1) + ' ' + str(y1). Charts
  are std:plot; anything drawn by an algorithm (ticks, curves through points, dots,
  bars) is a code model. Along a route (any
  path, curved too): along(route, hs) a line each height (px) off the route along its
  normal (the side up for a route running right), evenly spaced from its start;
  along_band(route, lo, hi) the region between two such lines, for a fill.
  blur(xs, r) smooths a series over about r samples (square pulses become bells). Each gives a path, not text: join paths with +, and '' is the empty path.
  Geometry queries: dist_seg(px, py, x0, y0, x1, y1) (shortest distance to a segment;
  supports units and series), path_len(geo), path_at(geo, t) (record(x, y), or a list
  when t is a series), path_tangent(geo, t) (radians, or a series when t is a series). Map data to pixels with scale(xs,
  lo, hi, 0, w). Colours: rgb(r, g, b[, a]) 0–255, hsl(h, s, l[, a]) degrees and 0–100,
  mix(c1, c2, t), spectrum(λ) visible light's colour for a wavelength.`,
  },
  math: {
    summary: 'editable LaTeX in 2D compositions, named equation parts, coloring and write-on/off',
    doc: /LaTeX source|<typeset-math\b/,
    request: /\b(?:latex|tex|mathjax|fira math|equations?|formula|formulas|fractions?|integrals?|typeset|write-on|write-off)\b/i,
    text: () => String.raw`LATEX IN 2D COMPOSITIONS
  Use <typeset-math> at the top level of an <edit>. Give source as TeX math
  without dollar delimiters. Use a single backslash in an XML attribute and
  escape ampersands (including alignment tabs), less-than signs and quotes as
  XML entities. size is the em size in composition pixels (default 48).
  x and y place the top-left. The default fill is @ink. Use font="fira"
  for MathJax's sans-serif Fira Math variant, or font="tex" for the default.

  Wrap balanced terms with \ironpart{key}{term}, using a unique key made
  of ASCII letters, digits, underscores or hyphens. Marked terms may be
  adjacent or inside fractions, but cannot enclose another marked term.
  A <part> names and styles its matching term. fill.color applies to that
  term's paths. Each named group can move and fade independently. draw is
  progress 0..1, from invisible through a traced outline to a solid fill.
  It can live on the whole equation or on any part. Animate an ordinary let
  with a clip, and bind draw to that let. A falling key range writes off.

    <edit>
      <let in="#C" id="$write" value="0"/>
      <typeset-math in="#C" id="$eq" x="80" y="120" size="48"
        source="\frac{\ironpart{num}{x+1}}{\ironpart{den}{x-1}}">
        <part key="num" id="$num" fill.color="@series-1" draw.bind="$write"/>
        <part key="den" id="$den" fill.color="@series-2"/>
      </typeset-math>
      <clip in="#C" id="$clip" start="0" prop="let.value">
        <key t="0" value="0"/><key t="1" value="1"/>
        <key t="2" value="1"/><key t="3" value="0"/>
      </clip>
      <link from="$clip" to="$write" rel="animates"/>
    </edit>

  Replace #C with the composition id from LOOK (the clip goes in its timeline). Equation
  and part aliases are available to subsequent verbs in the edit. To replace
  the TeX, use <typeset-math id="#group" source="…"/> with the equation's
  existing group id. To change only the font, use <typeset-math id="#group"
  font="fira"/>. Keep the same part keys to retain their colors, controls
  and animation targets. Use <set> to change an existing group's transforms
  or opacity. Use the color/draw attributes on a re-typeset to update those
  settings. The saved composition contains the source and standard paths.`,
  },
  machines: {
    summary: "a component's states and animated transitions (channels, machines, states, transitions, tweens)",
    doc: /<machine /,
    request: /\b(?:state|transition|appear|disappear|hover|pressed|toggle|tween)/i,
    text: () => `STATE MACHINES  (a component's states and animated transitions)
  A definition holds channels (numbers its template binds to) and a machine named for
  an in port whose value is the state:
    <definition in="#library" id="$d" name="badge">
      <port_spec name="vis" kind="value" dir="in" signal="shown" datatype="choice(hidden|shown)"/>
      <channel id="$f" name="fade" value="1"/>
      <machine name="vis">
        <state name="hidden"/>
        <state name="shown"/>
        <patch states="hidden" args.fade="0"/>
        <transition name="appear" from="hidden" to="shown" ms="900" ease="ease_in_out">
          <tween channel="fade" start="0.2" end="1" ease="easy_ease"/>
        </transition>
      </machine>
      <template notation="free"> … parts … </template>
    </definition>
  A state is a name. Patches give the states their values: <patch states="ice water"
  args.colour="#8ac"/> sets channels in the states it names (* is every state), so
  two states share a value and a third does not. In a state a channel takes the value
  of the narrowest patch naming that state; between two patches that are not one
  inside the other, the later one wins. No patch: the channel's own value. A
  part reads a channel: opacity="{= $f}", trim.end="{= $f}" (bare $f is its value).
  Setting the instance's state, <set id="#entity" args.vis="hidden"/>, plays the
  transition from that state to the new one (from/to may be *), each channel easing
  over the whole transition or its tween's slice (start, end: fractions of the
  transition, so retiming keeps proportions; shape="{= p => …}" for any curve); no
  transition snaps. Channel values are not saved. A transition's ms may read an input
  ({= $len.port.signal}), so each instance times its own; setting ms on an instance's
  copy of the transition overrides it there only.
  FROM CLIPS TO BEHAVIOUR: clips on a page that animate one instance's parts can become
  its component's machine, so any page can trigger the motion by setting one input:
    <promote entity="#lamp" clips="#c1 #c2" machine="power" states="off on"/>
  (optional at="1 2 3": the stops' times on the page, one state each; default the first
  and last keys; inputs="#c2": that clip's final value becomes an input). The clips are
  replaced by one clip keying args.power, so the page plays the same. Refused, with the
  reason: a key inside a leg (add a stop there), a clip elsewhere on the same parts.
  A PARENT OVER ITS PARTS: do not write one machine for every combination. Each part
  that appears on its own is a component with its own vis machine; the parent forwards
  an input to it (the inner instance's args.vis bound to the parent's port, e.g.
  {= #legend_on.port.signal ? #vis.port.signal : 'hidden'}), so toggling that input
  plays only that part's transition. To make the parent's transition bring the parts
  in one after another, give the part's definition a number input and bind its
  machine to it (<machine name="vis" machine.at="{= #vis_at.port.signal}">): at 0 or
  more is a position along the machine's states in order (0.5 is half way through the
  first transition), below 0 means "follow my state". The parent has a channel per
  part, tweens each over its own slice of the parent's transition, and gives the part
  args.vis_at="{= #M.machine.running ? #part_p.channel.value : -1}" (#M is the parent's
  machine, which needs a machine facet: machine.at="-1"). While the parent moves it
  drives each part through the part's own transition; at rest each follows its state.`,
  },
  ports: {
    summary: 'ports and signals between entities, connections, across/through pairs',
    doc: /<connection /,
    request: /\b(?:connect|port|signal|wire up|feed)/i,
    text: () => `PORTS AND SIGNALS
  An entity has port children (name; port.kind, port.dir in|out, port.signal), one per
  port_spec of its definition. Kinds: optical_power (W), rf_voltage (V), value carry a
  one-way signal; electrical and heat_flow carry an across/through pair. An out port's
  signal is the definition's behaviour (a binding over in ports); an in port's
  signal is its argument, or whatever its connection's out port carries. To connect, make a
  connection under the model root with two links, ends a and b:
    <connection in="#model" id="$c">
      <link from="$c" to="#laser_out" rel="connects" end="a"/>
      <link from="$c" to="#fiber_in" rel="connects" end="b"/>
    </connection>
  A component this edit places with id="$l" has its ports as $l.out, $l.in (by port
  name), so an edit can place and wire in one go: to="$l.out".
  A connection joins two ports of one kind, an out to an in, and an in port takes
  one connection; anything else is rejected as bad_connection. Readers bind to a
  port's signal ({= #port.port.signal / 1 mW}). The model view lists every port with
  its live signal and every connection as entity.port names.`,
  },
  schematic: {
    summary: 'schematic sheets: electrical parts, wires, the live netlist, the <circuit> verb',
    doc: /notation="schematic"/,
    request: /\b(?:circuit|schematic|resistor|capacitor|inductor|voltage|current|ground|netlist)/i,
    text: () => `SCHEMATICS  (a composition with notation="schematic")
  Parts are components from a parts library: resistor (R, pins a b), capacitor (C, a b),
  inductor (L, a b), vsource (V, pins p n), isource (I, p n; I flows out of p), ground
  (pin g, 0 V), probe (pin t, shows its net's voltage), junction (pin j, a T in a wire).
  Pins are electrical ports; a connection between two is a wire, and every pin joined
  by wires is one net, solved live (DC: capacitors open, inductors short). The netlist
  of each sheet comes with the view. Draw or extend one with a <circuit> (a new sheet
  is <composition id="$s" name="rc" notation="schematic"/> in the same edit, sheet="$s"):
    <edit><circuit sheet="circuit">
      <place part="vsource" name="V1" x="120" y="220" V="9 V"/>
      <place part="resistor" name="R1" x="220" y="160" R="1 kΩ"/>
      <place part="resistor" name="R2" x="300" y="220" rot="90" R="2 kΩ"/>
      <place part="ground" x="120" y="300"/>
      <wire from="V1.p" to="R1.a" via="120,160"/>
      <wire from="R1.b" to="R2.a"/>
    </circuit></edit>
  x, y is a part's origin, on the 10 px grid; a resistor's pins sit 30 px left and right of
  it (a source's 30 px above and below), turned with rot (90, 180, 270). name is the
  designator (R1; next free if left out); other attributes set inputs, a value or a
  binding (R="{= #s.slider.value * 1 kΩ}"). A wire joins designator.pin to
  designator.pin through via corners, then one elbow (horizontal first, or
  elbow="vertical"); every leg must be horizontal or vertical. Parts placed before may
  be wired by name.
  The answer carries the sheet's netlist. Change a value with <set id="#entity"
  args.R="4.7 kΩ"/>. To remove a part, <delete> its use, its entity, and each
  connection on its pins with that connection's wire path, in one <edit>.`,
  },
  contexts: {
    summary: 'how things behave as data: context rules, the affords facet, gestures driving leaves',
    doc: /<context /,
    request: /\b(?:behav|drag|gesture|double-click|click|afford|context|interact|draggable|knob|dial)/i,
    text: (p) => `CONTEXTS  (how things behave: data, not code)
  Behaviour comes from contexts: rules matching nodes and declaring fields. Built-in
  ones (std:free-2d, std:3d, and std:table for a table's rows and cells) are never
  saved. A node's values come from its world's context (by type), its own context,
  and its direct container's; a node with affords.select="through" (a table's row) is
  passed over, so its container's rules reach its children. Write rules with
      <context name="std:table">
        <rule match="type:text" affords.enter="edit"/>
      </context>
  in an <edit>: rules after the built-in's, so they win, in this document only.
  match is all, self or children, with type:a|b and state:s. Writing a name again
  replaces its rules; <delete> its id removes them. Views print a document's contexts
  in this markup. One node's exception is its affords facet, CSS's style attribute:
      <set id="#n" affords.style="drag: ring; drives: transform2d.rot"/>
  (a bare field is affords.*; affords.scope="children" applies it to its children).
  On a definition's template part it holds for every instance. A gesture drives the
  node's own leaf through its binding, so a needle bound to a slider moves the slider.
  Fields:
${p.contextFields}`,
  },
  constraints: {
    summary: 'geometric constraints and the solver (x.by="#cluster", exact edits)',
    doc: /<constraint |\.by="#/,
    request: /\b(?:constrain|coincident|pendulum|linkage|distance between|keep .* apart)/i,
    text: () => `CONSTRAINTS
  A constraint node (kind: coincident distance pin fix angle horizontal vertical;
  value; enabled) names its operands with constrains relations
  (<link from="#c" to="#node" rel="constrains" role="a" anchor="80,20"/>). The solver
  keeps every constraint holding after each edit. An attribute marked x.by="#cluster"
  is maintained by the solver: setting it drives the cluster and the rest follows, as
  far as the constraints allow; the reply then carries a <solver> summary with any
  <unmet> request. Put exact="true" on <edit> to have such an edit rejected instead.
  Constraints that cannot all hold, a malformed or duplicate constraint, and a value
  bound to one of its cluster's own variables (a cycle) are applied and shown as
  problem= on the constraints; the cluster keeps its pose until they are fixed. A
  value may be bound to anything outside its cluster (a driving dimension).`,
  },
  layout: {
    summary: 'stacks and grids that place their children (layout, layout_item)',
    doc: /layout\.mode=/,
    request: /\b(?:stack|grid|layout|column|row|align|distribute|evenly)/i,
    text: () => `LAYOUT
  A group with layout.mode stack_x, stack_y or grid places its children: gap,
  row_gap (grids), pad_t pad_r pad_b pad_l, align (start center end stretch),
  justify (start center end between), columns and rows (grids: "auto 120 1fr"),
  sizing_w / sizing_h (hug: fits its children; fixed: its own size.w / size.h),
  contain="both" (its size is never its children's: a hugging one is sized as
  if empty; a repeat inside it may count by its size.w / size.h).
  A child's x and y, and any size the layout decides, show as x.by="#group": they
  are the layout's and cannot be set. A child's layout_item says how it sits:
  w / h (auto or fill), align, absolute="true" (leaves the flow, keeps its own x, y),
  and in a grid column / row (1-based) with span_x / span_y. Order children with
  after= or <reparent>; the stack follows sibling order.`,
  },
  repeats: {
    summary: 'repeats (one copy of a group\'s children per element), when (children that exist only while a condition holds), lists and records, lets (named values)',
    doc: /repeat\.(?:each|count)=|<let |when(?:\.is)?=/,
    request: /\b(?:repeat|copies|for each|one per|each of|array|lists?\b|legend|labels for|ticks|conditional|only (?:when|if|while)|show(?:s|n)? (?:when|if)|many (?:dots|cells|bars|rings|lines|labels|copies))/i,
    text: () => `REPEATS, WHEN, LISTS AND LETS
  A group with repeat.each (a series or a list) or repeat.count (a number) draws its
  children once per element, never more than repeat.max (1000). Its children are the
  template for one item: inside it, #group.repeat.item is the element and
  #group.repeat.index its index, and each copy reads its own. Write ONE template,
  never the copies:
    <group in="#C" id="$g" name="dots" repeat.each="{= range(0, 300, 13)}">
      <ellipse x="{= $g.repeat.item}" y="{= 40 + 10 * sin($g.repeat.index)}" rx="4" ry="4"/>
    </group>
  The items are derived, never saved: #4/~3 is the item with key 3 (a group), #4/~3/7
  its copy of template node #7. The view shows the repeat with copies="N";
  <look expand="#4"/> shows the items. Their number follows each and count as they
  change. Setting a value on a copy (<set id="#4/~3/7" …/>) changes that item only (it
  is kept as an override on the repeat); anything else about a copy is the template's.
  Keys: an item's key is its place in ids, so its overrides, state and selection follow
  it when the list is reordered. A list of words is keyed by word (#4/~beta), of node
  references by node, of records by their id field; numbers by index unless
  repeat.key="{= t => t}" (a function of the item) says otherwise. Two items with one
  key is a problem on the repeat.
  when: a group with when.is="{= cond}" has its children only while cond is true
  (the reactive if; one derived copy, #group/~on/…). Unlike opacity 0, a false one has
  no nodes: nothing to hit, nothing drawn. A group may have both repeat and when.
  Lists hold any values: list('a', 'b'), list(#3, #4) (node references),
  list(record(id: 1, label: 'a'), …), grid(cols, rows, dx, dy[, stagger]) (list of
  record(id, col, row, x, y); stagger shifts odd rows by stagger*dx). r.label,
  get(r, 'label', fallback) and merge(r, record(…)) read and update records.
  len at first last slice(xs, a[, b]) reverse(xs) min max min_by(xs, f) max_by(xs, f)
  argmin(xs[, f]) argmax(xs[, f]) map(xs, f) filter(xs, f) flat_map(xs, f) flatten(xs)
  fold(xs, init, (acc, x) => …) any(xs, f) all(xs, f) find(xs, f[, fallback])
  sort_by(xs, f) zip(a, b) enumerate(xs) unique(xs) concat(a, b) take lists and series
  alike. Prefer min_by/max_by/maximize/minimize over brute-force sort_by sweeps, and
  slice/cumsum/dot over per-element index maps; a formula reruns whole when its inputs change.
  The template may hold a component: an entity bound to the item
  (args.in="{= $g.repeat.item * 1 mW}") and a use with a figures link to it give every
  item its own instance. A path drawn by a path function (segments, circles, bars) is
  lighter for marks that need no node each; use a repeat when each copy is its own
  node: a label, a cell with its own colour, a component.
  A let names a value for bindings to read, computed once: a series, a number, a
  function. <let in="#C" id="$aw" name="area w" value="{= #F.size.w - 70}"/>, then
  {= $aw / 2} in the same edit ($aw alone is its value; #id.let.value once you saw its id).
  Name what a formula repeats: a let for n₁·sin θ₁/n₂ read ten times is clearer than
  ten copies, and so is with(r = expr, …) inside one formula (EXPRESSIONS).
  A let in a repeat's template is each item's own: compute a per-item value once and
  read it from each child, rather than writing its formula in every child:
    <group in="#C" id="$g" repeat.count="6">
      <let id="$r" name="r" value="{= 10 + $g.repeat.index * 20}"/>
      <ellipse x="{= $r}" rx="{= $r}" ry="2"/>
      <ellipse x="{= -$r}" rx="{= $r}" ry="2"/>
    </group>
  In a definition's template each picture has its own copy,
  so it may read the picture's box; in a definition's body each instance has one.
  ENTER AND EXIT: repeat.enter_ms and repeat.exit_ms (when.enter_ms, when.exit_ms on a
  conditional) make items arrive and leave over time. An item that joins has
  $g.repeat.presence rise 0 to 1; one that leaves is kept, with $g.repeat.leaving true,
  while presence falls to 0, then it is removed. Bind how that looks in the template:
  appearance.opacity="{= $g.repeat.presence}", or a slide
  y="{= $g.repeat.index * 26 + (1 - ease('ease_out', $g.repeat.presence)) * 8}".
  Without them items appear and go at once. Give repeat.key (or a list of words) so an
  item is the same node as the list changes.`,
  },
  state: {
    summary: 'state and actions: a let that clicks change (toggle, counter, current tab), on click/enter/leave, session state, reading the selected node',
    doc: /<on |keep="session"|deref\(|selection\.|<trace |<accumulate |<query |provide="/,
    request: /\b(?:click\w*|toggl\w*|buttons?|accordions?|tabs?|expand\w*|collaps\w*|hover\w*|state|counters?|interactive|press\w*|selected node|inspector|delay\w*|pulses?|travel\w*|accumulat\w*|integrat\w*|running|smooth\w*|context|provide\w*|quer\w*|fetch\w*|api|server|simulat\w*|slow|loading|spinner|drag\w*|swing\w*|pivot\w*|follow\w*|link the|anchor\w*)\b/i,
    text: () => `STATE AND ACTIONS
  State is a let holding a constant: <let in="#C" id="$open" name="open"
  value="false"/>. Where it is declared says whose it is: in a
  definition's template, one per picture (each instance has its own); in a repeat's
  template, one per item; in a composition, one for the document. let.keep="session"
  makes it session state: never saved, not in undo (hover, a menu that is open).
  An action writes state when something happens on a node. An on node listens on its
  parent (or on.node="#n"), and an event on anything inside that node reaches it:
    <group in="#C" name="header"> … its shapes …
      <on name="toggle" event="click" write.target="$open" write.to="{= !$open}"/>
    </group>
  event: click, press, release, enter, leave. One write is the on's own write facet:
  target (the let, or any node), prop (default let.value), to (an expression), or
  verb="toggle", or verb="step" with by. For several, give the on children of type set,
  each with a write facet. All of an action's writes read the values from before it
  ran (to="{= $b.let.value}" and to="{= $a.let.value}" swap), and one firing is one
  undo step, named by the on's name. A click on a node with an action runs it instead
  of selecting the node (Cmd-click selects).
  Show by state with when (repeats topic): a group with when.is="{= $open.let.value}".
  A tracked read follows a reference held in a value:
  deref(ref, 'facet.field', fallback) reads that leaf of whichever node ref names now,
  and follows both. With a let holding a node (value="{= #7}", or set by an action), or
  with the viewer's selection: a let or group given selection.count="0" has
  selection.node (the first selected node), selection.nodes (a list) and
  selection.count published on it:
    content="{= $sel.selection.count == 0 ? '' : fmt(deref($sel.selection.node, 'size.w', 0))}"
  DRAG AND WHEEL: an on with event="drag" or event="wheel" runs as the pointer moves
  or the wheel turns over its node. Its formulas read what the event carries on the
  on itself: $o.on.dx and $o.on.dy (how far the pointer moved since the last event, in
  document px), $o.on.x and $o.on.y (where it is, in the listening node's own space)
  and $o.on.delta (the wheel, px; negative is away from you). Each event reads what
  the last one wrote, and the whole drag (or burst of wheel) is one undo step:
    <on in="#pad" id="$o" name="pan view" event="drag"
      write.target="#pan" write.to="{= #pan.let.value - $o.on.dx}"/>
  To make a part follow the pointer, use where it is, not how far it moved: set the
  angle from the pivot to the pointer, so the part stays under it (dx-based
  scrubbing lags and curves). Listen in a group that does not itself move, beside
  the pivot, so on.x/on.y and the pivot's x/y share one space:
    <on in="#handle" id="$o" name="swing" event="drag" write.target="#pivot"
      write.prop="transform2d.rot" write.to="{= clamp(atan2($o.on.y - #pivot.transform2d.y, $o.on.x - #pivot.transform2d.x), -0.4, 0.4)}"/>
  A shape is no place for an on (it is refused): <wrap ids="#path" id="$g"/> puts the
  path in a group, then <on in="$g" …/> fires for presses on anything inside.
  A POINT SHARED ACROSS GROUPS: an empty with an anchor publishes where it is on the
  page as anchor.wx, anchor.wy (and anchor.wrot, its facing), through every group
  that holds it. Put it inside the moving group and bind other layers to it, instead
  of repeating the group's trigonometry:
    <empty in="#pivot" id="$via" name="via" x="37" anchor.follow="false"/>
    <ellipse in="#rims" x="{= $via.anchor.wx}" y="{= $via.anchor.wy}" rx="3" ry="3"/>
  They are page coordinates: the reader's own groups should not move or turn.
  std:plot does this itself: drag its plot area to pan, wheel to zoom about the
  pointer (state lets zoom, centre x, centre y on the instance; its margins still
  move it).
  CONTEXT: @name reads the nearest value of that name provided above the reader, with
  no port in between, so one component reads different values where it is placed. A
  let provides: <let in="#group" name="gap" let.provide="yes" value="40"/> serves
  everything under #group as {= @gap}. let.provide="default" in a
  definition's template serves only where nothing above provides the name. Colour
  tokens (@ink) are the document's providers; a group's own let named ink shadows the
  token for what is under it. A name nothing provides is a problem on the leaf.
  Inside a definition, @name (other than a colour token) may be read only in the
  template, and the template must declare it with its own <let name="gap"
  provide="default" value="8"/> above the reader; anything else is refused. Context is
  for how a component looks where it is placed; what changes its behaviour or its
  outputs is an input port.
  TIME (never saved, runs as the picture plays, not on the timeline):
  a trace remembers a value: <trace in="#C" id="$tr" name="tr"
  trace.of="{= #lit.let.value}" trace.delay="2"/> gives $tr.trace.out, the value as it
  was 2 seconds ago, and $tr.trace.dash, where it was on along a path of length 1: put
  stroke.path_length="1" stroke.cap="butt" stroke.dash="{= $tr.trace.dash}" on a path
  and a pulse travels it, start to end. std:fiber's delay_s input does this.
  $tr.trace.profile is that history as a series (96 samples, newest first, each the
  average over its slice of time): draw it along a route with
  along(route, $tr.trace.profile / 10 mW * 60). std:signal_fiber does so, as it is,
  on any curve. Shape a signal at its source, not in the drawing: std:laser's rise_s
  and fall_s ease each pulse's edges, and every reader sees that shape.
  an accumulate steps a formula of its own value once a frame:
  <accumulate in="#C" id="$q" name="q" accumulate.initial="0"
  accumulate.next="{= $q.accumulate.value + #rate.let.value * $q.accumulate.dt}"/>
  (dt is the seconds of the last step; accumulate.reset="true" restarts it). A smoothed
  value: next="{= v + (target - v) * min(1, dt / 0.3)}". A count of clicks that should
  undo is an on with verb step on a let instead.
  A QUERY asks a Model (a URL that takes the input as JSON by POST and answers JSON)
  for a value that may take seconds, without blocking:
    <query in="#C" id="$q" name="wave" query.model="https://…/wave"
      query.input="{= record(k: #k.let.value, n: 41)}"
      query.initial="{= record(xs: series(0, 1), ys: series(0, 0))}"/>
  $q.query.value is the answer (initial until the first; an array of numbers is a
  series, an object a record: get($q.query.value, 'ys')); $q.query.status is idle,
  pending, ready or error; $q.query.stale is true while the value answers older
  input; $q.query.error says why it failed. It asks only while something reads it,
  again once its input has rested query.debounce seconds, and keeps the last good
  value meanwhile. Show waiting by binding to status: appearance.opacity="{=
  $q.query.status == 'pending' ? 0.4 : 1}". Never saved, never an edit.`,
  },
  tables: {
    summary: 'tables: rows of words, merged cells, presets, the <table> verb',
    doc: /<table /,
    request: /\btable/i,
    text: () => `TABLES
  A table reads as its rows of words, one line per row, cells split by |:
    <table id="#T" x="80" y="400" w="464" h="200" preset="light" header="1" columns="auto auto auto" label-col="true" emphasis="2">
      Param  | A    | B
      S (µm) | 85   | {= fmt(#m.port.signal, "mW", 2)}
      Gap    | wide | <
      <cells>#c1 #c2 #c3 / #c4 #c5 #c6 / #c7 #c8</cells>
      <style cell="#c5" color="#cc1a1aff"/>
    </table>
  < marks a position merged into the cell on its left, ^ into the one above; {= expr}
  is a bound cell; \| \< \^ \n are a bar, <, ^ and a line break in a cell. <cells>
  lists each row's cell ids (merged positions have none): <set id="#c5" content="90"/>
  changes one cell. <style> lines are cells styled unlike the preset. Attributes:
  preset (light: hairlines between rows, a muted monospace label column; boxed:
  every line, a filled header), header (header rows), columns (one size per column:
  auto, a length, 1fr), label-col, emphasis (1-based column: bold, accent header),
  align (per column: left center right). Make one:
    <edit><table in="#comp" x="80" y="400" preset="light" header="1" label-col="true" emphasis="3" caption="Same cable, other thickness">
    PI per side (µm) | 75 | 100 | 125
    S (µm)           | 85 | 113 | 140
    </table></edit>
  Rewrite one's words with <table id="#T">rows</table> (same rows and merges keep every
  cell's id); preset= or header= there restyle it.`,
  },
  time: {
    summary: 'clips and keys on the timeline (animation over the clock)',
    doc: /<clip |<timeline /,
    request: /\b(?:animat|keyframe|key frame|clip|timeline|over time|seconds|second|loop)/i,
    text: () => `TIME
  Each page has its own playhead (the index shows each composition's time=) and its
  own timeline of clips; a hidden page's playhead holds, and its clips resume where
  they left off. A clip animates one property: timing.start (where its keys are
  measured from, seconds on its page's playhead) and clip.prop (the leaf, e.g.
  transform2d.x), with key children, and reaches its target through an animates
  link. Put it in= the page it plays on (it goes in that page's timeline, made if
  missing): usually the target's page; for an entity's input, the page that shows it.
    <clip in="#page" id="$clip" name="slide" start="0" prop="transform2d.x">
      <key t="0" value="500" easing="ease_in_out"/>
      <key t="2" value="800"/>
    </clip>
    <link from="$clip" to="#target" rel="animates"/>
  t is seconds after the start, value the leaf's kind, easing into the next key
  (linear, ease_in, ease_out, ease_in_out, hold). A clip needs two keys to move
  anything; before its first key the authored value shows, after its last it holds
  that value. A leaf may be bound or animated, not both. An entity (or anything
  outside the pages) is animated from one page only: clips on two pages keying it
  are refused, since it has one value wherever it is shown.`,
  },
  narratives: {
    summary: 'narratives: lesson text with mentions and live values, the <write> and <rewrite> verbs',
    doc: /<narrative /,
    request: /\b(?:narrative|lesson|paragraph|write|explain|section|heading|caption|text block|cursor)/i,
    text: () => `NARRATIVES
  A <narrative id="#N" name="…"> in the view is flowing text: each block's first line
  starts [#B] (its id), then markdown. Inline: **strong**, *em*, \`code\`, [words](url),
  :e[words]{#id} (a mention: words that point at a node), :val{#id.facet.field unit=mm
  digits=1} (a live value, shown formatted). Blocks: paragraphs, # headings, - items,
  1. items, > quotes, \`\`\` code, ::view[caption]{show=composition focus=#node} (shows a
  composition when read). Write with narrative verbs:
    <edit><write narrative="#N" after="#B">New paragraph with :e[the laser]{#4}.</write></edit>
    <edit><rewrite block="#B">The block's new text.</rewrite></edit>
  after="end" appends; after="" puts it first. Rewriting with nothing deletes the block.
  Escape <, > and & in the markdown as XML text. If REQUEST says where the cursor is,
  write there unless it names another place.`,
  },
};

const ALL = Object.keys(TOPICS) as TopicName[];

/** The topics the document (its view) and the request make relevant. */
export function topicsFor(view: string, request: string): TopicName[] {
  return ALL.filter((t) => TOPICS[t].doc?.test(view) || TOPICS[t].request?.test(request));
}

/** A topic's text, for a <topic> request; null for an unknown name. */
export function topicText(schema: Schema, name: string): string | null {
  const t = TOPICS[name as TopicName];
  return t ? t.text(parts(schema)) : null;
}

/** The prompt: the core, the topics given (all of them when `topics` is
 *  omitted), and an index of the rest. */
export function manifest(schema: Schema, conversation = false, topics: readonly TopicName[] = ALL): string {
  const p = parts(schema);
  const { types, comps } = p;
  const response = conversation
    ? `You are a companion for a scientific-visualisation document. You are given the current document as an XML-ish VIEW, recent conversation, and a request. Answer questions in readable Markdown. When the request needs a document change, include ONE executable <edit> block outside Markdown code fences, with any explanation in prose. Code examples inside Markdown are display-only, not document edits. Never claim to have changed the document without an edit. `
    : `You edit a scene document for a scientific-visualisation tool. You are given the
document as an XML-ish VIEW and a request. Reply with ONE <edit> block that makes
the change, and at most one short sentence before it. `;
  const included = ALL.filter((t) => topics.includes(t));
  const rest = ALL.filter((t) => !topics.includes(t));
  const index = rest.length
    ? `\n\nMORE TOPICS  (not shown; ask before you edit with <topic name="tables"/>, several names allowed, and the text comes back)\n${rest.map((t) => `  ${t.padEnd(12)} ${TOPICS[t].summary}`).join('\n')}`
    : '';
  const shown = included.map((t) => TOPICS[t].text(p)).join('\n\n');
  return `${response}Read markup, write ops:
never rewrite the document; name each node by the id you saw and change only
what the request needs.

HOW TO WORK
  Send your best attempt early: a rejected edit changes nothing and says what to fix.
  For behaviour (an action, a drag, a binding that moves things), build it on one
  node, check it (a picture with the value moved off its rest), then apply it to the
  rest; say "applied" for what applied and "works" only for what you checked.
  A request with several independent features: build the first one or two, say what
  is next, and ask before the rest.
COMMON MISTAKES
  A bare field shared by facets means one of them (EDITS): opacity is the whole
  node's (appearance.opacity); write fill.opacity or stroke.color to mean those.
  Check an <applied> reply: <facet-added> means a set added a facet you may not
  have meant. Never write one subexpression twice: with(…) or a let names it.

VIEW
  You are shown the document's <index version="N">: one line per root (its type,
  id, name and children="N"; shown="yes" on the pages on screen), with the library's
  definitions and the theme's tokens by name. The pages on screen, and the selection's
  page, follow in full. To read or edit anything else, open it first: reply with only
  <look scope="#id" depth="2"/> (several ids allowed; depth is how many levels below
  it, all when left out), then answer. Never edit a node you have not seen.
  time="…s" on a composition in the index is that page's playhead (playing="yes" while
  it plays). The most recent view of a node is the
  current one: earlier views and change notes are history.
  A <document version="N"> holds nodes: the element is the node's type, its children
  its children. Every node has an opaque id like #3F; copy ids exactly, never invent
  one. Attributes are the node's leaves; one at its
  default is left out (no rot="0", sx="1", opacity="1"). attr.bind="expr"
  means the attr is bound to an expression and its shown value is derived; write
  a binding as attr="{= expr}" (attr.bind="expr" is accepted too).
  Numbers show to 6 significant digits; the stored value is exact. A path shows
  bounds="left top right bottom" and ends="x,y x,y" (each open contour's start and
  end), in its own space; both are read only.
  <driven-by ref="#clip" prop="…"/> means a clip animates that leaf. A node with
  elided has children you were not shown; children="N" is the real count.
  problem="…" on a node says what is wrong with it or with what it derives: a binding
  that failed (whatever reads it fails too, "depends on #x…": mend the one named), a
  repeat cut at its max or with two items of one key, nesting deeper than 16. A failed
  leaf shows its last good value. A view with any opens with <problems>: each cause
  once, with the nodes that fail with it; mend the cause.
  To ask why a node looks or moves as it does, reply with only
  <look connections="#id"/> (several ids allowed): each comes back as
  <connections> with its parent path, what it derives from (<derives>), for each
  leaf not at its default the layers it is read through, weakest first, the last
  winning (<why leaf value>: default, template, override, authored, solved,
  producer, binding, live solve, preview), what drives it (<driven-by kind node leaf>) and what
  it drives (<drives …>). Edit the layer that wins, or the node that drives it.

NODE TYPES  (facet? = optional)
${types}

FACETS AND FIELDS  (field:kind, or field:a|b|c for an enum's values)
${comps}

EDITS, inside <edit expect-version="N">  (N = the version you read)
  An edit is one change, undone as one. Write a new node the way the view prints one,
  with its children inside it:
    <group in="#1" id="$key" name="legend" x="40" y="300">
      <rect w="12" h="12" fill.color="@series-1"/>
      <text x="18" content="{= 'λ = ' + fmt(#L.port.signal, 'nm', 0)}"/>
    </group>
  A new node at the top of the edit goes in= a node you saw (or one this edit makes,
  written earlier, or a composition by name); after="#id" or first="true" places it,
  default last. Every shape lives in a page: with no in= a node is a root, and only
  a composition, model, library, palette, narrative or let may be one;
  a shape without in= is refused. id="$a" names a
  new node for the whole edit: any verb or binding may use $a where an id goes
  (h="{= $a.size.w * 2}"), before or after it is written. Leave id off a node
  nothing names. A bare $a in a binding is the value a let, port_spec, channel,
  trace, accumulate or query holds; $a.facet.field is any leaf. Outside a binding or
  an id a $ is just text. Every value is an attribute: text between a node's tags is
  refused (write <text content="Hello"/>, not <text>Hello</text>).
  Verbs change what exists. New nodes and component verbs are made first, then the
  verbs in the order written, each seeing what came before it:
  <set id="#P" x="12" size.h="{= #O.slider.value * 200}"/>
      attributes are leaves: facet.field, or a bare field name when only one facet
      has it. Shared names mean one thing: color is fill.color, w/h are size.w/h,
      opacity is appearance.opacity (the whole node), count is repeat.count, align
      on text is font.align. Any other shared name (start, end, mode on shapes) is
      refused until written with its facet: stroke.color, fill.opacity, trim.end.
      The view prints names the same way, so a name read back writes the same leaf.
      {= expr} binds the leaf to an expression instead of a value.
  <add id="#N" stroke.width="2"/>            add an optional facet with fields
  <delete id="#3"/>                          deletes the subtree
  <reparent id="#4" in="#1" after="#2"/>
  <wrap ids="#4 #5" id="$g" name="pair"/>     a new group in their place, holding them
                                             (siblings; nothing moves); $g for verbs after it
  <link from="$clip" to="#node" rel="animates" offset="0.5"/>   a relation; inside a new node too
  <unlink id="r1"/>
  <link-figures a="#box" b="#torus"/>          make two pictures pictures of one entity.
      If both already picture different entities you get a <question>; resend with
      keep="#entity" naming the one to keep.
  <import-svg in="#comp" x="100" y="50"><svg …>…</svg></import-svg>
      SVG's shapes as new nodes under #comp (or a group), the SVG's origin at x, y.
      Paths stay paths; what SVG cannot carry (text, images, gradients beyond their
      first colour, filters) is listed as <cut> lines.
  <typeset-math in="#comp" source="E=mc^2" x="100" y="50"/>
      Editable LaTeX rendered as vector paths. See the math topic for named
      terms, coloring, write-on and write-off.
  Inside a new node every element is a node, except <place>, <make-component> and
  <link>; at the top of the edit set, table and context are verbs, and <place>,
  <circuit>, <table>, <write> (topics) may share an edit with anything.

STEPS
  Build in one <edit> when you can; never split one only to learn ids (use $aliases).
  Split where seeing the result changes what you build next: a new component you will
  repeat many times, or a layout you are unsure of. Then end the edit with a look at
  it (VISION, if offered) and build the rest after you see it. To send another edit
  without a picture, put <continue/> after the edit: the answer names what it made
  (each alias's id) and you send the next. An edit with neither ends the request.

VALUES
  numbers 12 or 1.5; bool true/false; colours #rrggbb or #rrggbbaa; vectors 1,2 or
  0,1.5,0; enums by name (easing: linear ease_in ease_out ease_in_out; host: canvas dom;
  path.fill_rule: nonzero evenodd; stroke.join: round miter bevel; stroke.cap: round butt
  square); stroke.dash is dash and gap lengths, "6 3", empty for a solid line;
  quantities as a magnitude and unit, 9.58 mW or 1550 nm (SI units with prefixes;
  compound like kg*m2/s3). Plain numbers are dimensionless: 2 mW * 3 works,
  2 mW + 3 is an error, and so is adding mW to nm. Angles are plain radians.
  appearance.opacity (0..1) composites a whole shape or group once, including overlaps.
  gradient is an optional two-stop fill: kind linear|radial, start/end colours (with
  alpha), x0/y0/x1/y1 as fractions of local shape bounds. It replaces the solid fill;
  fill.opacity still multiplies its stops. Radial uses the first point as centre and
  the distance to the second as radius. Remove gradient to reveal the solid fill.
  group_clip is an optional local group frame: enabled, shape rect|ellipse, w/h and
  radius (rounded rect). It clips all descendants and their shadows, including embeds.
  blur is an optional layer blur: blur.radius (the Gaussian's standard deviation, in
  the node's space) blurs the node and everything inside it, drawn as one layer. Put
  it on a group to melt stacked translucent bands into one gradient.
  mask is "use as mask": a node with mask.enabled="true" is not drawn, and the
  siblings after it in its group show only where it is opaque (by its alpha, opacity
  and blur). A blurred mask fades what it masks, e.g. a stroke that fades out where
  the mask is thin. Keep the mask and what it masks together in one group.
  Document 2D space is y-down with the origin at the viewer's top-left, one unit per
  pixel; rect origin is its top-left corner; an ellipse is centred on its origin
  with radii rx, ry (a circle is an ellipse with rx = ry). A path holds contours, each an
  outline holding its points in order (x, y in the path's space; handles ix iy ox oy
  relative to the point) and closed or not; a second contour inside the first is a hole
  when it runs the other way, or always under fill_rule evenodd. Write a path's shape
  as SVG path data instead: <path in="#C" d="M 0 0 C 20 0 20 40 40 40"/>, and
  bind d to a path function to draw a curve from numbers (EXPRESSIONS); such a path has no
  contour children. trim (rect, ellipse, path) is Trim Paths: trim.start..trim.end of
  the outline is stroked (fractions; trim.offset shifts it), the fill stays whole, so
  trim.end="{= …}" from 0 to 1 draws a shape on. stroke.path_length is SVG's
  pathLength, scaling dash and dash_offset.
  A series is numbers with one unit, written "0 0.4 0.9 1.6" or "400 450 500 nm"
  (two or more); a long one shows as series(121 · nm, 400…700).

COLOURS  (theme tokens: light and dark, like CSS variables)
  Prefer a token to a literal colour so drawings read in light and dark mode:
  fill.color="@series-2", stroke.color="@ink", or inside formulas {= mix(@surface,
  @accent, 0.2)}. Built in: surface ink ink-2 muted grid axis accent series-1 …
  series-8 (series in this order for categories; text in ink, ink-2 or muted, never a
  series colour). The first use adds the theme to the document: a palette root of
  token nodes (token.light, token.dark), which you may edit with <set> or extend:
  <token in="#P" name="brand" light="#1d3557" dark="#a8dadc"/>.

EXPRESSIONS (for {= …} bindings)
  #id.facet.field references a leaf; + - * / % < <= > >= == != && || !;
  cond ? a : b; functions abs floor ceil round min(a,b) max(a,b) clamp(x,lo,hi)
  lerp(a,b,t) scale(x,d0,d1,r0,r1) sin cos tan asin acos atan atan2(y,x) sqrt pow(x,y)
  hypot(x,y);
  the constant pi; angles in radians; quantity literals 9.58 mW. A binding may not
  depend on itself. with(a = expr, b = expr, result) names values inside one formula,
  each readable after it: {= with(s = #n1.slider.value * sin(#t.slider.value) /
  #n2.slider.value, s > 1 ? 0 : asin(s))}: never write one subexpression twice.
  Paths for a bound path.d (pixels) are SVG path text built with +: a line is
  'M ' + str(x0) + ' ' + str(y0) + ' L ' + str(x1) + ' ' + str(y1), an arc
  ' A r r 0 large sweep x y'; more in the data topic. Inside an attribute write < as &lt; (or flip the comparison).
  Text: '…' strings (single quotes inside an attribute), + joins them; fmt(x) a
  number or quantity as text, fmt(x, d) with d decimals, fmt(q, 'nm', d) converted
  to that unit with it appended, sci(x, d) scientific, str(v) anything. So a text
  node shows a live value: content="{= 'λ = ' + fmt(#L.port.signal, 'nm', 0)}".

MODEL AND COMPOSITIONS
  Two views come first. <model-view> lists entities: what things are, each with its
  definition, its arguments, and a <figure> for every picture of it with the composition
  it is drawn in. The <document> tree follows: a composition root (notation, dims 2d
  or 3d) is one diagram, shown in its own panel; its children are its layout. A node
  with a figures relation pictures an entity; pictures in different compositions of
  one entity are the same thing drawn differently. Local geometry (brackets, posts,
  decoration) has no figures relation. The model root holds entities.
  An embed node shows one composition inside another by reference (embed.source):
  2D in 2D or 3D in 3D places and clips it like a group; a 3D composition in a 2D
  one is a camera view (embed_camera.camera names a camera node of the 3D
  composition; without it, a default view frames everything); a 2D composition in a
  3D one is a plane. frame gives a manual bounding box. Editing the embedded
  composition changes every embed of it. An embed may not loop back to itself.${index}${shown ? `\n\n${shown}` : ''}

If an <edit-failed> block comes back, nothing was applied. Its op="N" counts your
edit's verbs from 0 (ops="…" lists several with the same error). Fix exactly what it
names with a <revise> of that edit, which changes only the verbs you name and keeps
the rest as you wrote it; send a whole new <edit> only when most of it must change:
  <revise>
    <change op="$a" h="{= $b.size.h}"/>     set or add attributes on one verb
    <replace op="14"><rect …/></replace>    swap one verb for any number
    <drop op="$c"/>
    <insert after="$a"><rect …/></insert>   (or before="…")
    <text old="0.5 mw" new="0.5 mW" all="true"/>   exact text, once unless all
  </revise>
op names a verb by its id="$name" or its number in the rejected edit as sent;
<text> runs last. <revise expect-version="N"> updates the version.
The person may edit while you work; your edit is merged with their changes. An error
kind="conflict" means they changed what that op changes, and says to what: <drop op>
keeps their change; an empty <revise/> resends your edit as is, overriding them, which
you do only when the request needs that op.`;
}
