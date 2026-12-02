//! Authoring components from the UI (component-authoring.md §2–§4): ports
//! placed on a main, inputs added to a definition, a port's spec edited,
//! shapes wrapped in an empty, and two ports connected by a line.
//!
//! A definition's inputs and its instances' arguments must agree
//! (`definition::validate_entity`), so every edit that changes the inputs
//! also rewrites the arguments of every instance of the definition, in the
//! same transaction: a new input gets its default, a renamed one keeps its
//! value, a removed one is dropped.

use crate::Tree;
use crate::definition;
use crate::expand;
use crate::expr::Leaf;
use crate::facet::{Anchor, Args, Facet, FacetKind, LeafPath, LeafStruct, Name, Port, Transform2d};
use crate::id::NodeId;
use crate::op::{self, Op};
use crate::order::OrderKey;
use crate::registry::TypeId;
use crate::value::{Slot, Value};

fn ty(name: &str) -> TypeId {
    TypeId::lookup(name).expect("registered type")
}

fn named(text: &str) -> Facet {
    let mut n = Name::default();
    n.text = Slot::Const(Value::Str(text.to_owned()));
    n.wrap()
}

fn name_of(doc: Tree<'_>, id: NodeId) -> Option<String> {
    doc.get::<Name>(id)?.text.constant()?.as_str().map(str::to_owned)
}

/// A name usable as an argument: letters, digits and `_`.
fn ident(name: &str) -> String {
    let s: String = name.trim().chars().map(|c| if c.is_alphanumeric() || c == '_' { c } else { '_' }).collect();
    if s.is_empty() || s.starts_with(|c: char| c.is_ascii_digit()) { format!("p_{s}") } else { s }
}

/// `base`, or `base2`, `base3`…: the first name no port_spec of `def` has.
fn fresh_name(doc: Tree<'_>, def: NodeId, base: &str) -> String {
    let taken = |n: &str| doc.children(def).iter().any(|&c| doc.live(c).is_some_and(|x| x.ty.name() == "port_spec") && name_of(doc, c).as_deref() == Some(n));
    if !taken(base) {
        return base.to_owned();
    }
    (2..).map(|i| format!("{base}{i}")).find(|n| !taken(n)).expect("a free name")
}

/// The authored entities that instantiate `def`.
pub fn entities_of(doc: Tree<'_>, def: NodeId) -> Vec<NodeId> {
    crate::expand::holders_of(doc, def).into_iter().filter(|&e| doc.live(e).is_some_and(|n| n.ty == ty("entity"))).collect()
}

/// The ops `ops` need so every instance of `def` keeps valid arguments
/// after them: each entity's `args` rebuilt from the inputs `ops` leave,
/// keeping values by name (`renamed` maps old names to new).
fn resync_args(doc: &crate::Document, def: NodeId, ops: &[Op], renamed: &[(String, String)]) -> Result<Vec<Op>, String> {
    let mut after = doc.clone();
    let stamp = after.version().next();
    for (i, op) in ops.iter().enumerate() {
        op::apply_op_to(&mut after, i, op, stamp).map_err(|e| e.message)?;
    }
    let inputs = definition::inputs_of(Tree::authored_only(&after), def)?;
    let mut out = Vec::new();
    for e in entities_of(Tree::authored_only(doc), def) {
        let old = doc.get::<Args>(e).cloned().unwrap_or_default();
        let mut new = Args::default();
        for input in &inputs {
            let was = renamed.iter().find(|(_, n)| n == input.name).map(|(o, _)| o.as_str()).unwrap_or(input.name);
            let slot = old.slots.get(was).cloned().filter(|s| s.constant().is_none_or(|v| v.kind() == input.default.kind())).unwrap_or(Slot::Const(input.default.clone()));
            new.insert(input.name, slot);
        }
        if new.slots != old.slots {
            out.push(Op::AddFacet { id: e, facet: new.wrap() });
        }
    }
    Ok(out)
}

/// What a port is by default for its kind: zero in the kind's unit.
fn zero_of(kind: &str) -> Value {
    match crate::port::kind(kind).and_then(|k| k.unit) {
        Some(unit) => Value::parse_quantity(&format!("0 {unit}")).unwrap_or(Value::Number(0.0)),
        None => Value::Number(0.0),
    }
}

/// Place a port on main `main` at `at` (the main's own space): a
/// `port_spec` in its definition and an anchor empty in the template there
/// (component-authoring.md §2). Returns the ops, the spec and the anchor.
pub fn add_port(doc: &crate::Document, main: NodeId, at: [f64; 2], dir: &str, follow: bool) -> Result<(Vec<Op>, NodeId, NodeId), String> {
    let def = expand::main_definition(Tree::authored_only(doc), main).ok_or_else(|| format!("{main} is not a main: ports are placed on a component's main"))?;
    let template = expand::main_template(Tree::authored_only(doc), main).ok_or_else(|| format!("{main} shows no template"))?;
    let ids = doc.next_ids(2);
    let (spec, anchor) = (ids[0], ids[1]);
    let name = fresh_name(Tree::authored_only(doc), def, if dir == "out" { "out" } else { "in" });
    let last_spec = doc.children(def).iter().filter(|&&c| doc.live(c).is_some_and(|n| n.ty.name() == "port_spec")).filter_map(|&c| doc.live(c)).map(|n| n.order.clone()).max();
    let spec_order = last_spec.map_or_else(|| doc.children(def).iter().filter_map(|&c| doc.live(c)).map(|n| n.order.clone()).min().map_or_else(OrderKey::first, |k| OrderKey::before(&k)), |k| OrderKey::after(&k));
    let mut p = Port::default();
    p.kind = Slot::Const(Value::Str("value".into()));
    p.dir = Slot::Const(Value::Enum(dir.into()));
    p.signal = Slot::Const(Value::Number(0.0));
    let mut t = Transform2d::default();
    t.x = Slot::Const(Value::Number(at[0]));
    t.y = Slot::Const(Value::Number(at[1]));
    let mut a = Anchor::default();
    a.port = Slot::Const(Value::Ref(spec));
    a.follow = Slot::Const(Value::Bool(follow));
    let last = doc.children(template).iter().filter(|c| !c.is_expanded()).filter_map(|&c| doc.live(c)).map(|n| n.order.clone()).max();
    let mut ops = vec![
        Op::Create { id: spec, ty: ty("port_spec"), parent: Some(def), order: spec_order, facets: vec![named(&name), p.wrap()] },
        Op::Create { id: anchor, ty: ty("empty"), parent: Some(template), order: last.map_or_else(OrderKey::first, |k| OrderKey::after(&k)), facets: vec![t.wrap(), a.wrap(), named(&name)] },
    ];
    let args = resync_args(doc, def, &ops, &[])?;
    ops.extend(args);
    Ok((ops, spec, anchor))
}

/// Add a setting to `def`: an `in` port with no anchor (component-authoring.md
/// §2), named `name` (made unique), defaulting to `default`.
pub fn add_input(doc: &crate::Document, def: NodeId, name: &str, default: Value) -> Result<(Vec<Op>, NodeId), String> {
    if doc.live(def).map(|n| n.ty.name()) != Some("definition") {
        return Err(format!("{def} is not a definition"));
    }
    let spec = doc.next_id();
    let name = fresh_name(Tree::authored_only(doc), def, &ident(name));
    let mut p = Port::default();
    p.kind = Slot::Const(Value::Str("value".into()));
    p.dir = Slot::Const(Value::Enum("in".into()));
    p.signal = Slot::Const(default);
    let first = doc.children(def).iter().filter_map(|&c| doc.live(c)).map(|n| n.order.clone()).min();
    let last_spec = doc.children(def).iter().filter(|&&c| doc.live(c).is_some_and(|n| n.ty.name() == "port_spec")).filter_map(|&c| doc.live(c)).map(|n| n.order.clone()).max();
    let order = match (last_spec, first) {
        (Some(k), _) => OrderKey::after(&k),
        (None, Some(k)) => OrderKey::before(&k),
        (None, None) => OrderKey::first(),
    };
    let mut ops = vec![Op::Create { id: spec, ty: ty("port_spec"), parent: Some(def), order, facets: vec![named(&name), p.wrap()] }];
    ops.extend(resync_args(doc, def, &ops, &[])?);
    Ok((ops, spec))
}

/// Changes to a port's spec from the inspector's Port section.
#[derive(Clone, Debug, Default, PartialEq, serde::Deserialize)]
pub struct PortPatch {
    pub name: Option<String>,
    pub kind: Option<String>,
    pub dir: Option<String>,
    pub follow: Option<bool>,
    pub connector: Option<String>,
    pub gender: Option<String>,
    /// The default (an input's) or the value (an output's), as markup:
    /// `10 mW`, or `{= #power.port.signal}` for an expression.
    pub signal: Option<String>,
    /// Its declared type (types-and-units.md): grammar text, `""` loose.
    #[serde(default)]
    pub datatype: Option<String>,
    /// `auto`, `pin` or `settings`, and its group (§6).
    #[serde(default)]
    pub show: Option<String>,
    #[serde(default)]
    pub group: Option<String>,
}

/// The ops for `patch` on port_spec `spec`, and on its anchors and its
/// definition's instances.
pub fn edit_port(doc: &crate::Document, spec: NodeId, patch: &PortPatch) -> Result<Vec<Op>, String> {
    if doc.live(spec).map(|n| n.ty.name()) != Some("port_spec") {
        return Err(format!("{spec} is not a port_spec"));
    }
    let def = doc.live(spec).and_then(|n| n.parent).ok_or("a port_spec belongs to a definition")?;
    let path = |f: &str| LeafPath::new(FacetKind::Port, f).expect("declared");
    let mut ops = Vec::new();
    let mut renamed = Vec::new();
    if let Some(name) = &patch.name {
        let old = name_of(Tree::authored_only(doc), spec).unwrap_or_default();
        let new = ident(name);
        if new != old {
            if doc.children(def).iter().any(|&c| c != spec && doc.live(c).is_some_and(|n| n.ty.name() == "port_spec") && name_of(Tree::authored_only(doc), c).as_deref() == Some(new.as_str())) {
                return Err(format!("{def} already has a port {new:?}"));
            }
            ops.push(Op::Set { id: spec, path: LeafPath::new(FacetKind::Name, "text").expect("declared"), slot: Slot::Const(Value::Str(new.clone())) });
            renamed.push((old, new));
        }
    }
    if let Some(kind) = &patch.kind {
        crate::port::kind(kind).ok_or_else(|| {
            let names: Vec<&str> = crate::port::KINDS.iter().map(|k| k.name).collect();
            format!("unknown port kind {kind:?}; kinds: {}", names.join(", "))
        })?;
        ops.push(Op::Set { id: spec, path: path("kind"), slot: Slot::Const(Value::Str(kind.clone())) });
        // A new kind's values are in its unit.
        if patch.signal.is_none() && doc.leaf(spec, path("signal")).is_some_and(|s| s.constant().is_some()) {
            ops.push(Op::Set { id: spec, path: path("signal"), slot: Slot::Const(zero_of(kind)) });
        }
    }
    if let Some(dir) = &patch.dir {
        if !matches!(dir.as_str(), "in" | "out" | "pair") {
            return Err(format!("a port's direction is in, out or pair, not {dir:?}"));
        }
        ops.push(Op::Set { id: spec, path: path("dir"), slot: Slot::Const(Value::Enum(dir.clone())) });
    }
    if let Some(c) = &patch.connector {
        ops.push(Op::Set { id: spec, path: path("connector"), slot: Slot::Const(Value::Str(c.trim().to_owned())) });
    }
    if let Some(g) = &patch.gender {
        if !matches!(g.as_str(), "any" | "male" | "female" | "neutral") {
            return Err(format!("a gender is any, male, female or neutral, not {g:?}"));
        }
        ops.push(Op::Set { id: spec, path: path("gender"), slot: Slot::Const(Value::Enum(g.clone())) });
    }
    if let Some(t) = &patch.datatype {
        let t = t.trim();
        crate::types::Type::parse(t).map_err(|e| format!("data type: {e}"))?;
        ops.push(Op::Set { id: spec, path: path("datatype"), slot: Slot::Const(Value::Str(t.to_owned())) });
    }
    if let Some(sh) = &patch.show {
        if !matches!(sh.as_str(), "auto" | "pin" | "settings") {
            return Err(format!("show as pin is auto, pin or settings, not {sh:?}"));
        }
        ops.push(Op::Set { id: spec, path: path("show"), slot: Slot::Const(Value::Enum(sh.clone())) });
    }
    if let Some(g) = &patch.group {
        ops.push(Op::Set { id: spec, path: path("group"), slot: Slot::Const(Value::Str(g.trim().to_owned())) });
    }
    if let Some(text) = &patch.signal {
        let text = text.trim();
        let slot = match text.strip_prefix("{=").and_then(|t| t.strip_suffix('}')) {
            Some(e) => Slot::bound(crate::expr::Expr::parse(e.trim()).map_err(|e| format!("signal: {e}"))?),
            None => Slot::Const(text.parse::<f64>().map(Value::Number).or_else(|_| Value::parse_quantity(text)).map_err(|_| format!("signal: {text:?} is not a number or quantity"))?),
        };
        ops.push(Op::Set { id: spec, path: path("signal"), slot });
    }
    // The spec's anchors are in its definition's template.
    let anchors: Vec<NodeId> = doc.live(spec).and_then(|n| n.parent).map(|d| doc.descendants(d)).unwrap_or_default().into_iter().filter(|a| !a.is_expanded() && doc.get::<Anchor>(*a).is_some()).collect();
    if let Some(follow) = patch.follow {
        for a in anchors.iter().copied() {
            if doc.get::<Anchor>(a).and_then(|x| x.port.constant()).and_then(|v| v.as_ref()) == Some(spec) {
                ops.push(Op::Set { id: a, path: LeafPath::new(FacetKind::Anchor, "follow").expect("declared"), slot: Slot::Const(Value::Bool(follow)) });
                if let Some(name) = renamed.last().map(|(_, n)| n.clone()) {
                    ops.push(Op::Set { id: a, path: LeafPath::new(FacetKind::Name, "text").expect("declared"), slot: Slot::Const(Value::Str(name)) });
                }
            }
        }
    } else if let Some(name) = renamed.last().map(|(_, n)| n.clone()) {
        for a in anchors.iter().copied() {
            if doc.get::<Anchor>(a).and_then(|x| x.port.constant()).and_then(|v| v.as_ref()) == Some(spec) {
                ops.push(Op::Set { id: a, path: LeafPath::new(FacetKind::Name, "text").expect("declared"), slot: Slot::Const(Value::Str(name.clone())) });
            }
        }
    }
    let args = resync_args(doc, def, &ops, &renamed)?;
    ops.extend(args);
    Ok(ops)
}

/// Refuse coordinate changes whose meaning is observed or driven elsewhere.
/// No binding or clip is baked, redirected or silently removed.
fn static_coordinates(store: &crate::StoreCore, nodes: &[NodeId]) -> Result<(), String> {
    let doc = store.tree();
    for &id in nodes {
        let n = doc.live(id).ok_or("The selection no longer exists")?;
        if id.path().len() > 2 {
            return Err("Open the nested component's own main to edit its controls".into());
        }
        if id.is_expanded() && id.path().first().is_none_or(|&m| crate::expand::main_definition(doc, m).is_none()) {
            return Err("Edit the main component to change its controls; instance pivots cannot be relocated".into());
        }
        if doc.get::<crate::facet::Anchor>(id).is_some() {
            return Err("Port anchors keep their interface origin; use the port tool to edit them".into());
        }
        if n.parent.is_some_and(|p| doc.facet(p, FacetKind::Layout).is_some()) || doc.facet(id, FacetKind::Layout).is_some() || doc.facet(id, FacetKind::Constraints).is_some() {
            return Err("Remove auto layout before changing this control's coordinates".into());
        }
        for field in ["x", "y", "rot", "sx", "sy"] {
            let path = LeafPath::new(FacetKind::Transform2d, field).expect("declared");
            if doc.leaf(id, path).is_none_or(|s| s.constant().is_none()) {
                return Err("Control coordinates must be static: remove transform bindings before placing the pivot".into());
            }
        }
        // Include the authored source when editing a main's expanded picture.
        let source = id.path().last().copied().unwrap_or(id);
        let same = |n: NodeId| n == id || n == source || n.path().last() == Some(&source);
        if doc.nodes_of_type(ty("override")).any(|n| {
            doc.get::<crate::facet::Override>(n).is_some_and(|o| {
                o.target.constant().and_then(|v| v.as_ref()).is_some_and(same)
                    && o.leaf.constant().and_then(|v| v.as_str()).is_some_and(|p| p.starts_with("transform2d."))
            })
        }) {
            return Err("An instance overrides these coordinates; remove its transform overrides before changing the main's pivot".into());
        }
        if crate::constraint::all(doc, &|l| store.resolved(l.node, l.path)).0.iter().any(|c| c.enabled && c.nodes().any(same)) {
            return Err("Remove constraints on these coordinates before changing the pivot".into());
        }
        if doc.bound_slots().any(|(_, e)| e.deps().iter().any(|d| same(d.node) && d.path.facet == FacetKind::Transform2d)) {
            return Err("A binding reads these coordinates (including attached path points); detach it before placing the pivot".into());
        }
        if doc.nodes_of_type(n.ty).filter(|&n| same(n)).any(|n| doc.relations_to(n).any(|r| r.rel == crate::RelKind::Animates)) {
            return Err("Animated controls cannot change pivot: remove their clips first. No animation has been changed".into());
        }
    }
    Ok(())
}

/// Create a control around siblings. `pivot` is in their parent's space;
/// None uses the selection centre. Child linear transforms stay unchanged.
pub fn create_control(store: &crate::StoreCore, selection: &[NodeId], pivot: Option<[f64; 2]>) -> Result<(Vec<Op>, NodeId), String> {
    let doc = store.tree();
    let mut roots = selection.to_vec();
    if roots.is_empty() { return Err("Select objects to create a control".into()); }
    roots.sort();
    roots.dedup();
    let parent = doc.live(roots[0]).and_then(|n| n.parent).ok_or("Select objects inside a composition")?;
    if roots.iter().any(|&n| doc.live(n).and_then(|n| n.parent) != Some(parent)) {
        return Err("Select siblings in the same editing scope".into());
    }
    static_coordinates(store, &roots)?;
    roots.sort_by_key(|&n| doc.live(n).expect("checked").order.clone());
    let c = match pivot {
        Some(c) => c,
        None => {
            let r = roots.iter().filter_map(|&n| store.extent(n)).reduce(|a, b| a.union(b)).ok_or("The selection has no extent")?;
            [r.center().x, r.center().y]
        }
    };
    if !c.iter().all(|n| n.is_finite()) { return Err("Pivot must be finite".into()); }
    let id = doc.next_id();
    let mut t = Transform2d::default();
    t.x = Slot::Const(Value::Number(c[0]));
    t.y = Slot::Const(Value::Number(c[1]));
    let mut ops = vec![Op::Create { id, ty: ty("empty"), parent: Some(parent), order: OrderKey::before(&doc.live(roots[0]).expect("live").order), facets: vec![t.wrap(), named(&if roots.len() == 1 { format!("{} pivot", name_of(doc, roots[0]).unwrap_or_else(|| "Object".into())) } else { "Control".into() })] }];
    let mut key = OrderKey::first();
    for n in roots {
        ops.push(Op::Reparent { id: n, parent: Some(id), order: key.clone() });
        key = OrderKey::after(&key);
        for (field, d) in [("x", c[0]), ("y", c[1])] {
            let path = LeafPath::new(FacetKind::Transform2d, field).expect("declared");
            let v = store.resolved(n, path).and_then(|v| v.as_f64()).ok_or("Invalid position")?;
            ops.push(Op::Set { id: n, path, slot: Slot::Const(Value::Number(v - d)) });
        }
    }
    Ok((ops, id))
}

/// Move a control's origin in parent coordinates, compensating every direct
/// child's translation by the inverse linear transform. One atomic undo.
pub fn relocate_pivot(store: &crate::StoreCore, control: NodeId, pivot: [f64; 2]) -> Result<Vec<Op>, String> {
    let doc = store.tree();
    if doc.live(control).map(|n| n.ty.name()) != Some("empty") { return Err("Select one control to place its pivot".into()); }
    let mut nodes = vec![control];
    nodes.extend(doc.children(control).iter());
    static_coordinates(store, &nodes)?;
    if !pivot.iter().all(|v| v.is_finite()) { return Err("Pivot must be finite".into()); }
    let inv = store.local_affine(control).inverse().ok_or("A zero-scale control has no relocatable pivot")?;
    let d = inv.apply(pivot);
    let mut ops = Vec::new();
    for (id, xy) in std::iter::once((control, pivot)).chain(doc.children(control).iter().map(|&n| {
        let p = store.local_affine(n).translation();
        (n, [p[0] - d[0], p[1] - d[1]])
    })) {
        for (field, v) in [("x", xy[0]), ("y", xy[1])] {
            ops.push(Op::Set { id, path: LeafPath::new(FacetKind::Transform2d, field).expect("declared"), slot: Slot::Const(Value::Number(v)) });
        }
    }
    Ok(ops)
}

/// Connect two ports by a line (component-authoring.md §3): settings and
/// outputs with no anchor, or any two compatible ports. `a` and `b` are
/// ports (an instance's, `#entity/spec`); the kinds must agree, a one-way
/// pair must run out to in, and `value` ports must carry one dimension.
pub fn connect(doc: Tree<'_>, read: &dyn Fn(Leaf) -> Option<Value>, a: NodeId, b: NodeId) -> Result<Vec<Op>, String> {
    let port = |p: NodeId| doc.get::<Port>(p).ok_or_else(|| format!("{p} is not a port"));
    let text = |p: &Port, f: &str| match f {
        "kind" => p.kind.constant(),
        _ => p.dir.constant(),
    }
    .and_then(|v| v.as_str())
    .unwrap_or("")
    .to_owned();
    let (pa, pb) = (port(a)?, port(b)?);
    let (ka, kb) = (text(pa, "kind"), text(pb, "kind"));
    if ka != kb {
        return Err(format!("{a} carries {ka}, {b} carries {kb}"));
    }
    // A one-way pair runs out to in: two outs (or two ins) are refused.
    let (da, db) = (text(pa, "dir"), text(pb, "dir"));
    if da == db && matches!(da.as_str(), "in" | "out") {
        return Err(format!("{a} and {b} are both {da}puts; connect an output to an input"));
    }
    // A plain-number input (a readout's) takes any unit; one with a unit,
    // only that unit.
    let signal = |p: NodeId| read(Leaf { node: p, path: LeafPath::new(FacetKind::Port, "signal").expect("declared") }).and_then(|v| v.as_quantity()).map(|(_, d)| d);
    let (src, dst) = if text(pa, "dir") == "in" { (b, a) } else { (a, b) };
    if let (Some(ds), Some(dd)) = (signal(src), signal(dst))
        && !dd.is_none()
        && ds != dd
    {
        return Err(format!("{src} is in {}, {dst} in {}", ds.canonical_unit(), dd.canonical_unit()));
    }
    for p in [a, b] {
        if crate::plug::connection_of(doc, p).is_some() && text(port(p)?, "dir") == "in" {
            return Err(format!("{p} already has a connection feeding it"));
        }
    }
    let id = doc.next_id();
    let rels = doc.next_relation_ids(2);
    crate::plug::plug_ops(doc, a, b, None, id, [rels[0], rels[1]])
}

/// Delete an entity with its pictures and the wires to its ports, as one
/// transaction (`EN-21`): what deleting the entity alone would leave
/// pointing at nothing.
pub fn delete_entity_ops(doc: Tree<'_>, entity: NodeId) -> Result<Vec<Op>, String> {
    if doc.live(entity).is_none_or(|n| n.ty.name() != "entity") {
        return Err(format!("{entity} is not an entity"));
    }
    if entity.is_expanded() {
        return Err("A part of an instance is its definition's; delete the instance".into());
    }
    let mut ops = Vec::new();
    let mut wires: Vec<NodeId> = Vec::new();
    for p in doc.children(entity).iter().copied().filter(|&p| doc.live(p).is_some_and(|n| n.ty.name() == "port")) {
        for r in doc.relations_to(p).filter(|r| r.rel == crate::document::RelKind::Connects && doc.is_live(r.from)) {
            if !wires.contains(&r.from) && !r.from.is_expanded() {
                wires.push(r.from);
            }
        }
    }
    ops.extend(wires.into_iter().map(|id| Op::Delete { id }));
    ops.extend(crate::composition::figures_of(doc, entity).into_iter().filter(|f| !f.is_expanded()).map(|id| Op::Delete { id }));
    ops.push(Op::Delete { id: entity });
    Ok(ops)
}

/// The ports of other entities `port` could be connected to now (`EN-21`,
/// the Inspector's Connect): each one [`connect`] would accept, with its
/// entity. Asked when the menu opens.
pub fn port_candidates(doc: Tree<'_>, read: &dyn Fn(Leaf) -> Option<Value>, port: NodeId) -> Vec<(NodeId, NodeId)> {
    let owner = doc.live(port).and_then(|n| n.parent);
    let Some(model) = owner.and_then(|e| doc.live(e)).and_then(|n| n.parent) else { return Vec::new() };
    let mut out = Vec::new();
    for e in doc.children(model).iter().copied().filter(|&e| Some(e) != owner && doc.live(e).is_some_and(|n| n.ty.name() == "entity")) {
        for q in doc.children(e).iter().copied().filter(|&q| doc.live(q).is_some_and(|n| n.ty.name() == "port")) {
            if connect(doc, read, port, q).is_ok() {
                out.push((q, e));
            }
        }
    }
    out
}

/// The port_specs of `def`, for an inspector: name, direction and whether
/// it is placed on a picture.
pub fn ports_of(doc: Tree<'_>, def: NodeId) -> Vec<(NodeId, String, String, bool)> {
    // A spec's anchor is in its definition's template (§4.4, kind 3).
    let placed: Vec<NodeId> = doc.descendants(def).into_iter().filter(|a| !a.is_expanded() && doc.has(*a, FacetKind::Anchor)).filter_map(|a| doc.get::<Anchor>(a).and_then(|x| x.port.constant()).and_then(|v| v.as_ref())).collect();
    doc.children(def)
        .iter()
        .copied()
        .filter(|&c| doc.live(c).is_some_and(|n| n.ty.name() == "port_spec"))
        .map(|c| {
            let dir = doc.get::<Port>(c).and_then(|p| p.dir.constant()).and_then(|v| v.as_str()).unwrap_or("in").to_owned();
            (c, name_of(doc, c).unwrap_or_default(), dir, placed.contains(&c))
        })
        .collect()
}

/// Give an existing geometric control a port without moving it or creating
/// another empty. Geometry bindings keep referring to the same control.
/// `tree` answers for `shown`, a derived node of a main's picture; `doc` is
/// the authored document the new port is planned in.
pub fn expose_control(tree: Tree<'_>, doc: &crate::Document, shown: NodeId, dir: &str, follow: bool) -> Result<Vec<Op>, String> {
    let steps = shown.path();
    if steps.len() != 2 || expand::main_definition(tree, steps[0]).is_none() {
        return Err("Select an empty inside the component's main".into());
    }
    let control = crate::attachment::authored(tree, shown)?;
    if doc.live(control).map(|n| n.ty.name()) != Some("empty") { return Err("Select an empty control".into()); }
    if doc.get::<Anchor>(control).is_some() { return Err("This control already exposes a port".into()); }
    if !matches!(dir, "in" | "out" | "pair") { return Err("Choose in, out or pair".into()); }
    let (mut ops, spec, new_anchor) = add_port(doc, steps[0], [0.0, 0.0], dir, follow)?;
    ops.retain(|op| !matches!(op, Op::Create { id, .. } if *id == new_anchor));
    let mut a = Anchor::default();
    a.port = Slot::Const(Value::Ref(spec));
    a.follow = Slot::Const(Value::Bool(follow));
    ops.push(Op::AddFacet { id: control, facet: a.wrap() });
    Ok(ops)
}

/// Types a loose port could adopt (types-and-units.md §3.5): what its
/// value suggests, then the declared types of ports its instances are
/// connected to. Each once, as grammar text.
pub fn type_suggestions(doc: Tree<'_>, spec: NodeId) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |t: String| {
        if t != "any" && !out.contains(&t) {
            out.push(t);
        }
    };
    if let Some(v) = doc.get::<crate::facet::Port>(spec).and_then(|p| p.signal.constant()) {
        add(crate::types::Type::of_value(v).to_string());
    }
    for e in entities_of(doc, doc.live(spec).and_then(|n| n.parent).unwrap_or(spec)) {
        let Some(port) = NodeId::expanded(e, spec) else { continue };
        if let Some((_, partner)) = crate::plug::connection_of(doc, port)
            && let Some(t) = doc.get::<crate::facet::Port>(partner).and_then(|p| p.datatype.constant()).and_then(|v| v.as_str()).filter(|t| !t.is_empty())
        {
            add(t.to_owned());
        }
    }
    out
}

/// Every picture of `def`: its main and its linked instances' uses.
pub fn pictures_of(doc: Tree<'_>, def: NodeId) -> Vec<NodeId> {
    // Its main, and the uses figuring the entities linked to it.
    let use_ty = crate::registry::TypeId::lookup("use").expect("registered");
    let holders = crate::expand::holders_of(doc, def);
    let main = holders.iter().copied().filter(|&u| crate::expand::main_definition(doc, u) == Some(def));
    let linked = holders.iter().copied().filter(|&e| crate::expand::linked_definition(doc, e) == Some(def)).flat_map(|e| doc.relations_to(e).filter(|r| r.rel == crate::RelKind::Figures).map(|r| r.from).collect::<Vec<_>>());
    let mut out: Vec<NodeId> = main.chain(linked).filter(|&u| !u.is_expanded() && doc.live(u).is_some_and(|n| n.ty == use_ty)).collect();
    out.sort();
    out.dedup();
    out
}

/// The main's **Resizable** toggle (frame-constraints.md §4): on gives the
/// template a size equal to its parts' bounds, moving the parts so that box
/// starts at 0, 0 (and each picture by as much the other way, so nothing
/// moves on screen), and gives every picture that size; each part then
/// takes `constraints`. Off removes the sizes. `extent` is a node's bounds
/// in its parent's space.
pub fn resizable(doc: Tree<'_>, def: NodeId, on: bool, extent: &dyn Fn(NodeId) -> Option<kurbo::Rect>) -> Result<Vec<Op>, String> {
    let template = doc.children(def).iter().copied().find(|&c| doc.live(c).is_some_and(|n| n.ty.name() == "template")).ok_or("the component has no picture to resize")?;
    let pictures = pictures_of(doc, def);
    let mut ops = Vec::new();
    if !on {
        if doc.facet(template, FacetKind::Size).is_none() {
            return Err("the component is not resizable".into());
        }
        ops.push(Op::RemoveFacet { id: template, kind: FacetKind::Size });
        for u in pictures {
            if doc.facet(u, FacetKind::Size).is_some() {
                ops.push(Op::RemoveFacet { id: u, kind: FacetKind::Size });
            }
        }
        return Ok(ops);
    }
    if doc.facet(template, FacetKind::Size).is_some() {
        return Err("the component is already resizable".into());
    }
    let parts: Vec<NodeId> = doc.children(template).iter().copied().filter(|c| !c.is_expanded() && doc.is_live(*c)).collect();
    let bounds = parts.iter().filter_map(|&p| extent(p)).reduce(|a, b| a.union(b)).unwrap_or(kurbo::Rect::new(0.0, 0.0, 100.0, 100.0));
    let (x0, y0) = (bounds.x0, bounds.y0);
    let num = |id: NodeId, f: &str| doc.leaf(id, LeafPath::new(FacetKind::Transform2d, f).expect("declared")).and_then(|s| s.constant()).and_then(|v| v.as_f64());
    let set = |id: NodeId, f: &str, v: f64| Op::Set { id, path: LeafPath::new(FacetKind::Transform2d, f).expect("declared"), slot: Slot::Const(Value::Number(v)) };
    if x0.abs() > 1e-9 || y0.abs() > 1e-9 {
        for &p in &parts {
            if let (Some(x), Some(y)) = (num(p, "x"), num(p, "y")) {
                ops.push(set(p, "x", x - x0));
                ops.push(set(p, "y", y - y0));
            }
        }
        for &u in &pictures {
            if let (Some(x), Some(y)) = (num(u, "x"), num(u, "y")) {
                ops.push(set(u, "x", x + x0));
                ops.push(set(u, "y", y + y0));
            }
        }
    }
    let size = || {
        let mut s = crate::facet::Size::default();
        s.w = Slot::Const(Value::Number((bounds.width() * 1e6).round() / 1e6));
        s.h = Slot::Const(Value::Number((bounds.height() * 1e6).round() / 1e6));
        s.wrap()
    };
    ops.push(Op::AddFacet { id: template, facet: size() });
    for u in pictures {
        if doc.facet(u, FacetKind::Size).is_none() {
            ops.push(Op::AddFacet { id: u, facet: size() });
        }
    }
    Ok(ops)
}
