//! Drag handles: how a gesture on a leaf is realised (roadmap stage A,
//! "linear binding inversion").
//!
//! An authored constant is previewed directly. A bound leaf has no value of
//! its own, but when its expression is linear in exactly one constant leaf
//! (`x = 2·v + 10`, `y = 640 − #slider.value · 300`) the drag can set that
//! leaf exactly by inverting the expression: the gesture previews the source,
//! the binding re-evaluates to the dragged value, and the commit writes the
//! source. Anything non-linear, or depending on several free leaves, is
//! locked until it belongs to a constraint cluster (constraint-system.md).
//! This is doc 02 §8.2's "edit the underlying source if the binding is a
//! direct reference", generalised to linear references.

use crate::Tree;
use std::collections::{BTreeMap, BTreeSet};
use crate::expr::{BinOp, Expr, Leaf};
use crate::graph::{ProducerId, Reactive};
use crate::id::NodeId;
use crate::value::{Value, ValueKind};

#[derive(Clone, Debug, PartialEq)]
pub enum Handle {
    /// An authored constant: preview it directly.
    Direct,
    /// Bound to `a·source + b` with `source` a constant leaf. A target value
    /// `y` previews `(y − b) / a` on the source.
    Linear { source: Leaf, a: f64, b: f64 },
    /// Bound to exactly another constant leaf, of any kind (a part's colour
    /// or words bound to a state machine's channel): a value is written to
    /// the source as it is.
    Alias { source: Leaf },
    /// An item a code model's scene draws, whose `drag` names a field of
    /// an entry in a record (`source`, a `let`'s value): the drag previews
    /// the record with that entry's field moved, and the code model draws
    /// the item where the record says (code-model-experiment.md §2.3).
    Entry(Box<Entry>),
    /// No handle. The reason is for logs and the inspector.
    Locked(String),
}

/// A scene item's drag onto one field of one entry of a record, or onto a
/// number leaf itself when `key` is empty.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// The leaf the drag writes: the code model's input, or the leaf that
    /// input edits through its binding (a placed slider's level).
    pub source: Leaf,
    /// The input, when it is bound linearly to `source`: the drag's value
    /// is for it, and is inverted onto `source` (`resolve_target`).
    pub through: Option<Leaf>,
    pub key: String,
    pub field: String,
    /// The dragged leaf's value and the field's, as the item was drawn.
    pub at: f64,
    pub value: f64,
    /// Field units per document px.
    pub scale: f64,
    pub lo: f64,
    pub hi: f64,
    /// Values the field snaps to within `near`, in the drag's own units.
    pub snap: Vec<f64>,
    pub near: f64,
}

/// How near, in document px, a dragged item snaps to one of its detents.
const SNAP_PX: f64 = 6.0;

impl Entry {
    /// The record (or number) `source` holds once the item is dragged to `y`.
    fn write(&self, now: Option<Value>, y: f64) -> Value {
        let mut v = self.value + (y - self.at) * self.scale;
        if let Some(s) = self.snap.iter().copied().filter(|s| s.is_finite()).min_by(|a, b| (a - v).abs().total_cmp(&(b - v).abs()))
            && ((s - v) / self.scale).abs() <= self.near
        {
            v = s;
        }
        let v = Value::Number(v.clamp(self.lo, self.hi));
        if self.key.is_empty() {
            return v;
        }
        let fields = |r: Option<&Value>| -> Vec<(&'static str, Value)> {
            match r {
                Some(Value::Record { shape, vals }) => shape.keys().iter().copied().zip(vals.iter().cloned()).collect(),
                _ => Vec::new(),
            }
        };
        let mut entry: Vec<(&str, Value)> = fields(now.as_ref().and_then(|r| r.field(&self.key)));
        entry.retain(|(k, _)| *k != self.field);
        entry.push((&self.field, v));
        let mut all: Vec<(&str, Value)> = fields(now.as_ref());
        all.retain(|(k, _)| *k != self.key);
        all.push((&self.key, Value::record("record", entry)));
        Value::record("record", all)
    }
}

/// A code model's scene item's drag (code-model-experiment.md §2.3): the
/// dragged node's item (its nearest ancestor holding one, `#scene/~key`)
/// carries `drag`, a record naming the leaf it writes (`node`, a let, and
/// `key` in its record) and the field for each axis (`fx`, `fy`).
fn scene_drag(doc: Tree<'_>, reactive: &Reactive, leaf: Leaf, depth: usize) -> Option<Handle> {
    if !matches!(leaf.path.facet, crate::facet::FacetKind::Transform2d | crate::facet::FacetKind::Transform3d) || !leaf.node.is_expanded() {
        return None;
    }
    let axis = leaf.path.field;
    let at = reactive.read(doc, leaf).and_then(|v| v.as_f64());
    Some(match scene_entry(doc, reactive, leaf.node, axis, depth)? {
        // Measured from the dragged part itself, which need not stand at the
        // item's own x (a legend's label, right of its swatch).
        Ok(e) => Handle::Entry(Box::new(Entry { at: at.unwrap_or(e.at), ..e })),
        Err(why) => Handle::Locked(format!("{leaf}: {why}")),
    })
}

/// What dragging the scene item that `node` draws would write, along `axis`
/// (`x` or `y`). `None` when the item has no drag.
fn scene_entry(doc: Tree<'_>, reactive: &Reactive, node: NodeId, axis: &str, depth: usize) -> Option<Result<Entry, String>> {
    let mut n = node;
    let item = loop {
        n = doc.live(n)?.parent?;
        if doc.has(n, crate::facet::FacetKind::Item) {
            break reactive.read(doc, Leaf { node: n, path: crate::facet::LeafPath::new(crate::facet::FacetKind::Item, "value").ok()? })?;
        }
    };
    let scene = doc.live(n)?.parent?;
    let drag = item.field("drag")?;
    if !matches!(axis, "x" | "y") {
        return None;
    }
    let num = |k: &str, d: f64| drag.field(k).and_then(Value::as_f64).filter(|v| !v.is_nan()).unwrap_or(d);
    let field = drag.field(&format!("f{axis}")).and_then(Value::as_str).unwrap_or("");
    if field.is_empty() {
        return Some(Err("this item is dragged along the other axis only".into()));
    }
    // A graph-authored row can bind a local let directly. Require the row
    // formula to read that exact leaf. A model reply cannot grant write access
    // by naming an arbitrary document node. Both routes use handle_in below.
    let input = match drag.field("target") {
        Some(Value::Ref(node)) => {
            let each = Leaf { node: scene, path: crate::facet::LeafPath::new(crate::facet::FacetKind::Repeat, "each").ok()? };
            let target = Leaf { node: *node, path: crate::facet::LeafPath::new(crate::facet::FacetKind::Let, "value").ok()? };
            reactive.expr_of(each).or_else(|| doc.leaf(scene, each.path)?.expr())
                .filter(|expr| {
                    let mut declared = false;
                    expr.walk(&mut |e| declared |= matches!(e, Expr::Lit(Value::Ref(n)) if n == node));
                    declared && expr.deps().contains(&target)
                })
                .map(|_| target)
        }
        None => drag.field("input").and_then(Value::as_str).and_then(|name| input_leaf(doc, reactive, scene, name)),
        _ => None,
    };
    let Some(input) = input else {
        return Some(Err("its drag names no input of its code model".into()));
    };
    let key = drag.field("key").and_then(Value::as_str).unwrap_or("").to_owned();
    // The input's own handle says what the drag can write: the input itself,
    // the constant it aliases, or (a number only) the leaf its binding
    // inverts onto. Anything else would preview and then snap back at the
    // commit, which writes only constants, so it is locked at the grab.
    let (source, through) = match handle_in(doc, reactive, input, depth + 1) {
        Handle::Direct => (input, None),
        Handle::Alias { source } => (source, None),
        Handle::Linear { source, .. } if key.is_empty() => (source, Some(input)),
        Handle::Locked(why) => return Some(Err(format!("its drag writes {input}: {why}"))),
        _ => return Some(Err(format!("its drag writes {input}, which no drag can set"))),
    };
    let snap = match drag.field(&format!("snap{axis}")) {
        Some(v @ (Value::Series { .. } | Value::Array(_))) => v.numbers().expect("numbers").to_vec(),
        Some(Value::List(items)) => items.iter().filter_map(Value::as_f64).collect(),
        Some(Value::Number(x)) => vec![*x],
        _ => Vec::new(),
    };
    Some(Ok(Entry {
        source,
        through,
        key,
        field: field.to_owned(),
        at: item.field(axis).and_then(Value::as_f64).unwrap_or(0.0),
        value: num(&format!("v{axis}"), 0.0),
        scale: num("scale", 1.0),
        lo: num(&format!("min{axis}"), f64::NEG_INFINITY),
        hi: num(&format!("max{axis}"), f64::INFINITY),
        snap,
        near: SNAP_PX,
    }))
}

/// What dragging the solid `node`, a code model's scene item, along `axis` of
/// its scene writes: its place then counts from where it was taken.
pub fn solid_drag(doc: Tree<'_>, reactive: &Reactive, node: NodeId, axis: &str) -> Option<Entry> {
    let e = scene_entry(doc, reactive, node, axis, 0)?.ok()?;
    Some(Entry { at: 0.0, ..e })
}

/// The leaf and the value `e` writes once what it drags is at `y`.
pub fn resolve_entry(doc: Tree<'_>, reactive: &Reactive, e: &Entry, y: f64) -> Result<(Leaf, Value), String> {
    let Some(input) = e.through else {
        return Ok((e.source, e.write(reactive.read(doc, e.source), y)));
    };
    // The drag's value is the input's: inverted onto its source.
    match handle(doc, reactive, input) {
        Handle::Linear { source, a, b } if source == e.source => invert(doc, reactive, input, source, a, b, &e.write(None, y)),
        _ => Err(format!("a drag's input {input} no longer inverts onto {}", e.source)),
    }
}

/// The leaf a code model's input `name` reads, for the scene group `scene`
/// that draws it.
fn input_leaf(doc: Tree<'_>, reactive: &Reactive, scene: crate::id::NodeId, name: &str) -> Option<Leaf> {
    input_source(doc, reactive, model_of_scene(doc, reactive, scene)?, name)
}

/// The code model a scene group draws: what its `repeat.each` reads,
/// directly or through lets (a component's kernel: `std:plot`'s legend
/// repeats `get($kd, 'legend', …)`, `$kd` the kernel's data).
pub fn model_of_scene(doc: Tree<'_>, reactive: &Reactive, scene: crate::id::NodeId) -> Option<crate::id::NodeId> {
    let expr = |l: Leaf| reactive.expr_of(l).or_else(|| doc.leaf(l.node, l.path).and_then(|s| s.expr()));
    let mut todo = vec![Leaf { node: scene, path: crate::facet::LeafPath::new(crate::facet::FacetKind::Repeat, "each").ok()? }];
    // A computed list may read several models. It cannot identify a unique
    // owner for a drag or an SDK edit, regardless of dependency order.
    let mut seen = std::collections::BTreeSet::new();
    let mut owner = None;
    while let Some(leaf) = todo.pop() {
        if !seen.insert(leaf) {
            continue;
        }
        let Some(expression) = expr(leaf) else { continue };
        for d in expression.deps() {
            match d.path.facet {
                crate::facet::FacetKind::Query => {
                    if owner.is_some_and(|id| id != d.node) {
                        return None;
                    }
                    owner = Some(d.node);
                }
                crate::facet::FacetKind::Let => todo.push(d),
                _ => {}
            }
        }
    }
    owner
}

/// The code model whose `'scene'` list `group` repeats (`get(#m, 'scene', …)`
/// or `#m.query.value.scene`, directly or through lets): [`model_of_scene`],
/// excluding sibling `rasters`/`lines` or component sub-list repeats.
pub fn scene_model_of(doc: Tree<'_>, reactive: &Reactive, group: NodeId) -> Option<NodeId> {
    crate::scenes::scene_sources(doc, reactive, group)?;
    model_of_scene(doc, reactive, group)
}

/// Provenance of a code model's named input (5B-4):
/// - `Source`: directly editable authored leaf (direct, alias, or linear inversion).
/// - `Computed`: computed by a formula, constants, or other code models' outputs.
/// - `Instance`: owned by an expanded component instance or repeat copy (not edited directly).
/// - `Time`: driven by a clock, trace, clip, or presence transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum InputKind {
    Source,
    Computed,
    Instance,
    Time,
}

/// An editable authored leaf that a code model input resolves to, with its
/// linear conversion `input = scale * source + offset` when not identity.
#[derive(Clone, Debug, PartialEq)]
pub struct InputSource {
    pub leaf: Leaf,
    /// `(scale, offset)` in `input = scale * source + offset` when non-identity.
    pub linear: Option<(f64, f64)>,
}

/// One named input of a code model: what an entry of its `query.input`
/// record (`record(name: expr, …)`) reads, its provenance, and what to write
/// to change it.
#[derive(Clone, Debug, PartialEq)]
pub struct ModelInput {
    pub name: String,
    pub kind: InputKind,
    /// The authored leaf an edit writes to change this input (`kind == Source`):
    /// the entry is a plain reference whose handle is direct, an alias, or
    /// linear in one constant (a placed slider's `value` is its entity's
    /// `args.level` times its unit). None for computed, instance-owned, or
    /// time-driven inputs.
    pub source: Option<InputSource>,
    /// The expanded leaf owned by an instance when `kind == Instance`.
    pub instance: Option<Leaf>,
    /// Every leaf the entry's formula directly reads, once each.
    pub reads: Vec<Leaf>,
    /// Terminal dependencies through intermediate bindings (e.g.
    /// upstream code models' `query.value` or clocks read through lets/ports).
    pub depends: Vec<Leaf>,
}

fn is_time_leaf(leaf: Leaf) -> bool {
    (leaf.path.facet == crate::facet::FacetKind::Accumulate && matches!(leaf.path.field, "value" | "dt"))
        || (leaf.path.facet == crate::facet::FacetKind::Trace && matches!(leaf.path.field, "out" | "ages" | "values" | "profile"))
}

fn is_time_driven(reactive: &Reactive, leaf: Leaf) -> bool {
    is_time_leaf(leaf)
        || reactive
            .signal(leaf)
            .is_some_and(|s| matches!(s.producer, ProducerId::STEPS | ProducerId::CLIPS | ProducerId::PRESENCE))
}

/// A code model's named inputs from its `query.input` binding, in
/// declaration order (see [`ModelInput`]).
pub fn model_inputs(doc: Tree<'_>, reactive: &Reactive, model: NodeId) -> Vec<ModelInput> {
    let Ok(path) = crate::facet::LeafPath::new(crate::facet::FacetKind::Query, "input") else { return Vec::new() };
    let leaf = Leaf { node: model, path };
    let Some(Expr::Call(f, args)) = reactive.expr_of(leaf).or_else(|| doc.leaf(model, path).and_then(|s| s.expr())) else {
        return Vec::new();
    };
    if f.as_str() != "record" {
        return Vec::new();
    }
    args.chunks(2)
        .filter_map(|p| match p {
            [Expr::Lit(Value::Str(k) | Value::Enum(k)), expr] => {
                let reads: Vec<Leaf> = expr.deps().into_iter().collect();
                let depends: Vec<Leaf> = bindings(doc, reactive, expr).0.into_iter().collect();
                let time = depends.iter().any(|&d| is_time_driven(reactive, d))
                    || reads.iter().any(|&d| is_time_driven(reactive, d));
                let (kind, source, instance) = if time {
                    (InputKind::Time, None, None)
                } else if let Expr::Ref(l) = expr {
                    let resolved = match handle(doc, reactive, *l) {
                        Handle::Direct => Some((*l, None)),
                        Handle::Alias { source } => Some((source, None)),
                        Handle::Linear { source, a, b } => {
                            let linear = (a != 1.0 || b != 0.0).then_some((a, b));
                            Some((source, linear))
                        }
                        _ => None,
                    };
                    match resolved {
                        Some((s, _)) if s.node.is_session() => (InputKind::Computed, None, None),
                        Some((s, _)) if s.node.is_expanded() => (InputKind::Instance, None, Some(s)),
                        Some((s, linear)) => (InputKind::Source, Some(InputSource { leaf: s, linear }), None),
                        None if l.node.is_expanded()
                            && !depends.iter().any(|d| d.path.facet == crate::facet::FacetKind::Query)
                            && depends.iter().all(|d| d.node.is_expanded()) =>
                        {
                            (InputKind::Instance, None, Some(*l))
                        }
                        None => (InputKind::Computed, None, None),
                    }
                } else {
                    (InputKind::Computed, None, None)
                };
                Some(ModelInput { name: k.clone(), kind, source, instance, reads, depends })
            }
            _ => None,
        })
        .collect()
}

/// The leaf a code model's input `name` reads: its `query.input` is
/// `record(name: #leaf, …)`. None for an input computed from others (a code
/// model's data), which no write can reach.
pub fn input_source(doc: Tree<'_>, reactive: &Reactive, model: crate::id::NodeId, name: &str) -> Option<Leaf> {
    let input = Leaf { node: model, path: crate::facet::LeafPath::new(crate::facet::FacetKind::Query, "input").ok()? };
    let input = reactive.expr_of(input).or_else(|| doc.leaf(input.node, input.path).and_then(|s| s.expr()))?;
    let Expr::Call(f, args) = input else { return None };
    if f.as_str() != "record" {
        return None;
    }
    args.chunks(2).find_map(|p| match p {
        [Expr::Lit(Value::Str(k) | Value::Enum(k)), Expr::Ref(l)] if k == name => Some(*l),
        _ => None,
    })
}

impl Handle {
    pub fn is_locked(&self) -> bool {
        matches!(self, Handle::Locked(_))
    }
}

/// The handle for `leaf` now: roles are read at the moment of the grab. A
/// constant a clip drives is direct: the gesture previews it, and its commit
/// writes keys by the visible mode (timeline.md §12.2, `Store::commit_gesture`).
pub fn handle(doc: Tree<'_>, reactive: &Reactive, leaf: Leaf) -> Handle {
    handle_in(doc, reactive, leaf, 0)
}

/// `handle`, `depth` scene drags in: a drag whose input is another drawn
/// item's leaf is followed, but not round a cycle.
fn handle_in(doc: Tree<'_>, reactive: &Reactive, leaf: Leaf, depth: usize) -> Handle {
    if depth > 8 {
        return Handle::Locked(format!("{leaf}: its drag writes through a cycle of drags"));
    }
    if let Some(h) = scene_drag(doc, reactive, leaf, depth) {
        return h;
    }
    let Some(slot) = doc.leaf(leaf.node, leaf.path) else {
        // A leaf of a facet the node may have but lacks (a rect's
        // `corners`): a gesture drives it directly and its commit adds the
        // facet (`Store::commit_gesture`).
        if doc.live(leaf.node).is_some_and(|n| n.ty.spec().allows(leaf.path.facet)) && doc.facet(leaf.node, leaf.path.facet).is_none() {
            return Handle::Direct;
        }
        return Handle::Locked(format!("{leaf} does not exist"));
    };
    if is_time_leaf(leaf) {
        return Handle::Locked(format!("{leaf} is driven by time"));
    }
    if let Some(signal) = reactive.signal(leaf) {
        if signal.producer == ProducerId::CLIPS && slot.expr().is_none() {
            return Handle::Direct;
        }
        return Handle::Locked(match signal.producer {
            ProducerId::CLIPS => format!("{leaf} is driven by a clip at the current time"),
            ProducerId::NETWORK => format!("{leaf} is solved by its across/through network; change a source or a parameter instead"),
            ProducerId::LAYOUT => format!("{leaf} is placed by its group's layout; change the layout, or make it absolute"),
            ProducerId::PROGRAMS => format!("{leaf} is drawn by a code model; change its inputs or its program"),
            p => format!("{leaf} is published by producer {} at runtime; freeze it to edit", p.0),
        });
    }
    // The graph's binding is the one in effect: a connected in-port resolves
    // through its partner (`port::derived_signals`) in place of its stored
    // binding to its argument, so it inverts through the connection.
    let Some(expr) = reactive.expr_of(leaf).or_else(|| slot.expr()) else {
        return Handle::Direct;
    };
    // A plain reference to a constant leaf: whatever its kind (a colour,
    // words), editing the one edits the other.
    // A state's value on a part, while that state is edited: the machine
    // player publishes it, but an edit to it is the state's (machine.rs
    // `record`), so it is free like an authored one.
    let posed = |l: Leaf| reactive.signal(l).is_some_and(|s| s.producer == ProducerId::MACHINES);
    // Through a chain of plain references too (a component's part bound to
    // its input, bound to the entity's argument). Words that show words
    // (`fmt(name)`, a `std:field` of text) are the words themselves.
    let referenced = match expr {
        Expr::Ref(first) => Some(first),
        Expr::Call(f, args) if matches!(f.as_str(), "fmt" | "str") && args.len() == 1 && leaf.path.kind() == ValueKind::Str => match &args[0] {
            Expr::Ref(first) => Some(first),
            _ => None,
        },
        _ => None,
    };
    if let Some(first) = referenced {
        let mut source = *first;
        for _ in 0..8 {
            match reactive.expr_of(source).or_else(|| doc.leaf(source.node, source.path).and_then(|s| s.expr())) {
                Some(Expr::Ref(next)) => source = *next,
                _ => break,
            }
        }
        if (!reactive.is_driven(source) || posed(source))
            && reactive.expr_of(source).is_none()
            && doc.leaf(source.node, source.path).and_then(|s| s.constant()).is_some_and(|v| !matches!(v.kind(), ValueKind::Number | ValueKind::Quantity))
        {
            return Handle::Alias { source };
        }
    }
    // A formatted number inverts through its first argument. Follow aliases
    // without expanding a formula shared by several other bindings.
    let expr = match (unalias(doc, reactive, expr), leaf.path.kind()) {
        (Expr::Call(f, args), ValueKind::Str) if matches!(f.as_str(), "fmt" | "str" | "sci") && !args.is_empty() => &args[0],
        _ => expr,
    };
    let (terminals, order) = bindings(doc, reactive, expr);
    let read = |l: Leaf| reactive.read(doc, l);
    // Propagate affine coefficients once per dependent binding. Unrelated
    // subexpressions keep their actual values, including units and booleans.
    let solve = |var: Leaf| {
        let mut forms = BTreeMap::from([(var, Some((1.0, 0.0)))]);
        for &(key, binding) in &order {
            if binding.deps().iter().any(|d| forms.contains_key(d)) {
                let form = linear_in(binding, &forms, &read);
                forms.insert(key, form);
            }
        }
        linear_in(expr, &forms, &read)
    };
    // Candidates: constant number leaves the expression reads.
    // Clip-driven and non-number leaves are knowns for the drag, and so is
    // how the view is looked at: an `axis` facet's pan and zoom
    // (timeline.md §4.2).
    let free: Vec<Leaf> = terminals
        .into_iter()
        .filter(|d| {
            !is_time_leaf(*d)
                && (!reactive.is_driven(*d) || posed(*d))
                && (d.path.facet != crate::facet::FacetKind::Axis || d.path.field == "cursor")
                && doc.leaf(d.node, d.path).and_then(|s| s.constant()).is_some_and(|v| matches!(v.kind(), ValueKind::Number | ValueKind::Quantity))
        })
        .collect();
    match free.as_slice() {
        [] => Handle::Locked(format!("{leaf} is bound and reads no free leaf")),
        [source] => match solve(*source) {
            Some((a, b)) if a != 0.0 && a.is_finite() && b.is_finite() => Handle::Linear { source: *source, a, b },
            _ => Handle::Locked(format!("{leaf} is bound non-linearly to {source}")),
        },
        many => {
            // Several free leaves, but if the value is linear in exactly one
            // of them (a laser's power, where a fiber's length and loss sit
            // in an exponent), that one is the handle: the others are held.
            let linear_in: Vec<(Leaf, f64, f64)> = many
                .iter()
                .filter_map(|&s| solve(s).filter(|(a, b)| *a != 0.0 && a.is_finite() && b.is_finite()).map(|(a, b)| (s, a, b)))
                .collect();
            if let [(source, a, b)] = linear_in.as_slice() {
                return Handle::Linear { source: *source, a: *a, b: *b };
            }
            // A view of something edits that thing: a node that `projects`
            // its subject (a timeline key's diamond, a clip's bar) moves the
            // subject's leaf (timeline.md §12.3).
            let projected: Vec<&(Leaf, f64, f64)> = doc.relations_from(leaf.node).filter(|r| r.rel == crate::document::RelKind::Projects).flat_map(|r| linear_in.iter().filter(move |(s, ..)| s.node == r.to)).collect();
            if let [(source, a, b)] = projected.as_slice() {
                return Handle::Linear { source: *source, a: *a, b: *b };
            }
            // Still several: prefer what a person placed over what an
            // instance derives (an expanded node's template value), and over
            // the dragged node's own containers, whose move cancels out (a
            // fiber's end follows its plug; dragging it should move the plug,
            // not the fiber).
            let placed: Vec<&(Leaf, f64, f64)> = linear_in.iter().filter(|(s, ..)| !s.node.is_expanded() && s.node != leaf.node && !doc.is_ancestor(s.node, leaf.node)).collect();
            if let [(source, a, b)] = placed.as_slice() {
                return Handle::Linear { source: *source, a: *a, b: *b };
            }
            // And a leaf of the same kind as the dragged one: dragging an x
            // moves an x, not a scale that happens to move it too.
            let alike: Vec<&&(Leaf, f64, f64)> = placed.iter().filter(|(s, ..)| s.path == leaf.path).collect();
            if let [(source, a, b)] = alike.as_slice() {
                return Handle::Linear { source: *source, a: *a, b: *b };
            }
            // And a leaf held to a range (`bounds`), which is what a person
            // sets, over the factors that scale it: a placed slider's value
            // is its level times its unit, and its own slider shows the level.
            let ranged: Vec<&(Leaf, f64, f64)> = linear_in.iter().filter(|(s, ..)| bounds(doc, reactive, *s).is_some()).collect();
            if let [(source, a, b)] = ranged.as_slice() {
                return Handle::Linear { source: *source, a: *a, b: *b };
            }
            let names: Vec<String> = many.iter().map(|l| l.to_string()).collect();
            Handle::Locked(format!("{leaf} is bound to {} free leaves ({})", many.len(), names.join(", ")))
        }
    }
}

fn binding<'a>(doc: Tree<'a>, reactive: &'a Reactive, l: Leaf) -> Option<&'a Expr> {
    reactive.expr_of(l).or_else(|| doc.leaf(l.node, l.path).and_then(|s| s.expr()))
}

fn unalias<'a>(doc: Tree<'a>, reactive: &'a Reactive, mut expr: &'a Expr) -> &'a Expr {
    let mut seen = BTreeSet::new();
    while let Expr::Ref(l) = expr && seen.insert(*l) {
        let Some(inner) = binding(doc, reactive, *l) else { break };
        expr = inner;
    }
    expr
}

/// Terminal reads and bound leaves in dependency order. Visit the binding
/// DAG once, even for chains of x + x. No expanded expression is allocated.
fn bindings<'a>(doc: Tree<'a>, reactive: &'a Reactive, expr: &Expr) -> (BTreeSet<Leaf>, Vec<(Leaf, &'a Expr)>) {
    let mut pending: Vec<_> = expr.deps().into_iter().map(|l| (l, None)).collect();
    let mut seen = BTreeSet::new();
    let mut terminals = BTreeSet::new();
    let mut order = Vec::new();
    while let Some((l, post)) = pending.pop() {
        if let Some(inner) = post {
            order.push((l, inner));
        } else if seen.insert(l) {
            if let Some(inner) = binding(doc, reactive, l) {
                pending.push((l, Some(inner)));
                pending.extend(inner.deps().into_iter().map(|d| (d, None)));
            } else {
                terminals.insert(l);
            }
        }
    }
    (terminals, order)
}

/// A number's value, or a quantity's magnitude in SI units: the scale a
/// linear handle works in.
fn magnitude(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => Some(*n),
        Value::Quantity { si, .. } => Some(*si),
        _ => None,
    }
}

/// `expr = a·var + b` over numbers, with every other leaf read through
/// `read`. `None` when the expression is not linear in `var` (or not a
/// number at all). Symbolic, so a function that happens to be straight on
/// the sampled interval is still rejected.
pub fn linear(expr: &Expr, var: Leaf, read: &dyn Fn(Leaf) -> Option<Value>) -> Option<(f64, f64)> {
    linear_in(expr, &BTreeMap::from([(var, Some((1.0, 0.0)))]), read)
}

fn linear_in(expr: &Expr, forms: &BTreeMap<Leaf, Option<(f64, f64)>>, read: &dyn Fn(Leaf) -> Option<Value>) -> Option<(f64, f64)> {
    let known = |e: &Expr| -> Option<(f64, f64)> { magnitude(&e.eval(read).ok()?).map(|v| (0.0, v)) };
    let depends = |e: &Expr| e.deps().iter().any(|l| forms.contains_key(l));
    if !depends(expr) {
        return known(expr);
    }
    match expr {
        Expr::Ref(l) => forms.get(l).copied().flatten(),
        Expr::Neg(e) => linear_in(e, forms, read).map(|(a, b)| (-a, -b)),
        Expr::Bin(op, x, y) => {
            let (ax, bx) = linear_in(x, forms, read)?;
            let (ay, by) = linear_in(y, forms, read)?;
            match op {
                BinOp::Add => Some((ax + ay, bx + by)),
                BinOp::Sub => Some((ax - ay, bx - by)),
                BinOp::Mul if ax == 0.0 => Some((ay * bx, by * bx)),
                BinOp::Mul if ay == 0.0 => Some((ax * by, bx * by)),
                BinOp::Div if ay == 0.0 && by != 0.0 => Some((ax / by, bx / by)),
                _ => None,
            }
        }
        // The branch must not switch as `var` moves, so the condition may
        // not read it; the taken branch then holds for every value.
        Expr::If(c, x, y) if !depends(c) => match c.eval(read).ok()? {
            Value::Bool(true) => linear_in(x, forms, read),
            Value::Bool(false) => linear_in(y, forms, read),
            _ => None,
        },
        // Two floor functions are linear in their arguments by definition;
        // rewrite them and recurse. Everything else (clamp, trig, …) is not.
        Expr::Call(name, args) => match (name.as_str(), args.as_slice()) {
            ("lerp", [p, q, t]) => {
                let span = Expr::Bin(BinOp::Sub, Box::new(q.clone()), Box::new(p.clone()));
                let e = Expr::Bin(BinOp::Add, Box::new(p.clone()), Box::new(Expr::Bin(BinOp::Mul, Box::new(span), Box::new(t.clone()))));
                linear_in(&e, forms, read)
            }
            ("scale", [x, d0, d1, r0, r1]) => {
                let t = Expr::Bin(
                    BinOp::Div,
                    Box::new(Expr::Bin(BinOp::Sub, Box::new(x.clone()), Box::new(d0.clone()))),
                    Box::new(Expr::Bin(BinOp::Sub, Box::new(d1.clone()), Box::new(d0.clone()))),
                );
                let span = Expr::Bin(BinOp::Sub, Box::new(r1.clone()), Box::new(r0.clone()));
                let e = Expr::Bin(BinOp::Add, Box::new(r0.clone()), Box::new(Expr::Bin(BinOp::Mul, Box::new(span), Box::new(t))));
                linear_in(&e, forms, read)
            }
            _ => None,
        },
        _ => None,
    }
}

/// The leaf a target value for `leaf` would be written to, with the value.
/// `Direct` answers the leaf itself; `Linear` inverts; `Locked` is an error.
pub fn resolve_target(doc: Tree<'_>, reactive: &Reactive, leaf: Leaf, value: Value) -> Result<(Leaf, Value), String> {
    match handle(doc, reactive, leaf) {
        Handle::Direct => Ok((leaf, clamp_to_bounds(doc, reactive, leaf, value))),
        Handle::Linear { source, a, b } => invert(doc, reactive, leaf, source, a, b, &value),
        Handle::Alias { source } => Ok((source, value)),
        Handle::Entry(e) => {
            let y = magnitude(&value).ok_or_else(|| format!("{leaf}: a drag takes a number"))?;
            resolve_entry(doc, reactive, &e, y).map_err(|why| format!("{leaf}: {why}"))
        }
        Handle::Locked(reason) => Err(reason),
    }
}

/// `value` for `leaf`, bound to `a·source + b`, as `source`'s value.
fn invert(doc: Tree<'_>, reactive: &Reactive, leaf: Leaf, source: Leaf, a: f64, b: f64, value: &Value) -> Result<(Leaf, Value), String> {
    let y = match value {
        Value::Str(text) => typed_number(doc, reactive, leaf, text).ok_or_else(|| format!("{leaf}: \"{text}\" is not a number"))?,
        v => magnitude(v).ok_or_else(|| format!("{leaf}: a linear handle takes a number or quantity, got {}", v.kind().name()))?,
    };
    // The source keeps its own kind: a quantity stays one, in SI.
    // Held to its bounds, so whatever reads it stops where it does.
    let x = (y - b) / a;
    let x = match bounds(doc, reactive, source) {
        Some((lo, hi)) => x.clamp(lo, hi),
        None => x,
    };
    let v = match doc.leaf(source.node, source.path).and_then(|s| s.constant()) {
        Some(Value::Quantity { dim, .. }) => Value::Quantity { si: x, dim: *dim },
        _ => Value::Number(x),
    };
    Ok((source, v))
}

/// A view that moves its subject rigidly (timeline.md §12.3; a slice's
/// bar, a part's bar inside a transition): its `projects` relation names,
/// as `with`, other leaves that move by as much as the handle's source,
/// so dragging the bar moves a tween's start and end together, or all of a
/// part's slices. `with` is a path of the subject (`tween.end`), or several
/// leaves by id (`#a.tween.start #a.tween.end #b.tween.start …`).
/// Answers the leaves and the range they stay in.
pub fn rigid(doc: Tree<'_>, node: crate::id::NodeId) -> Option<(Vec<Leaf>, (f64, f64))> {
    let r = doc.relations_from(node).find(|r| r.rel == crate::document::RelKind::Projects && r.data.contains_key("with"))?;
    let text = r.data.get("with")?.as_str()?;
    let leaves: Vec<Leaf> = text
        .split_whitespace()
        .filter_map(|w| match w.strip_prefix('#') {
            Some(_) => {
                let (id, path) = w.split_once('.')?;
                Some(Leaf { node: id.parse().ok()?, path: path.parse().ok()? })
            }
            None => Some(Leaf { node: r.to, path: w.parse().ok()? }),
        })
        .collect();
    let tween = leaves.iter().all(|l| l.path.facet == crate::facet::FacetKind::Tween);
    Some((leaves, if tween { (0.0, 1.0) } else { (f64::NEG_INFINITY, f64::INFINITY) }))
}

/// The number typed into words that show one: plain (`12.5`), or with a
/// unit (`5 mW`), a plain number taking the unit the words are formatted in
/// (`fmt(x, "mW", 2)`). In SI for a quantity, as a linear handle works.
fn typed_number(doc: Tree<'_>, reactive: &Reactive, leaf: Leaf, text: &str) -> Option<f64> {
    let text = text.trim();
    let unit = reactive.expr_of(leaf).or_else(|| doc.leaf(leaf.node, leaf.path).and_then(|s| s.expr())).and_then(|e| match e {
        Expr::Call(f, args) if f == "fmt" => match args.get(1) {
            Some(Expr::Lit(Value::Str(u))) => Some(u.clone()),
            _ => None,
        },
        _ => None,
    });
    match (text.parse::<f64>(), unit) {
        (Ok(n), Some(u)) => Value::parse_quantity(&format!("{n} {u}")).ok().as_ref().and_then(magnitude),
        (Ok(n), None) => Some(n),
        (Err(_), _) => Value::parse_quantity(text).ok().as_ref().and_then(magnitude),
    }
}

/// The range a leaf's value is held to, if it declares one
/// (constraint-system.md §4.7): a slider's value lies between its `min` and
/// `max`. A drag or an edit that inverts onto a bounded leaf stops at the
/// bound, and so does everything that reads it.
pub fn bounds(doc: Tree<'_>, reactive: &Reactive, leaf: Leaf) -> Option<(f64, f64)> {
    // A tween's slice (machines.md): within its transition, its start
    // before its end, so a trim stops at the other edge.
    if leaf.path.facet == crate::facet::FacetKind::Tween {
        let other = |f: &str| reactive.read(doc, Leaf { node: leaf.node, path: crate::facet::LeafPath::new(crate::facet::FacetKind::Tween, f).ok()? }).as_ref().and_then(magnitude);
        return match leaf.path.field {
            "start" => Some((0.0, other("end").unwrap_or(1.0).clamp(0.0, 1.0))),
            "end" => Some((other("start").unwrap_or(0.0).clamp(0.0, 1.0), 1.0)),
            _ => None,
        };
    }
    // What a cue does begins with it, and not before.
    if let Some(floor) = crate::time::floor(doc, leaf) {
        return Some((floor, f64::INFINITY));
    }
    // An instance's argument its own slider shows (a placed `std:slider`'s
    // level): held to that slider's range.
    if leaf.path.facet == crate::facet::FacetKind::Args {
        let shows = |c: NodeId| {
            let value = Leaf { node: c, path: crate::facet::LeafPath::new(crate::facet::FacetKind::Slider, "value").ok()? };
            let expr = reactive.expr_of(value).or_else(|| doc.leaf(c, value.path).and_then(|s| s.expr()))?;
            matches!(unalias(doc, reactive, expr), Expr::Ref(l) if *l == leaf).then_some(value)
        };
        return doc
            .relations_to(leaf.node)
            .filter(|r| r.rel == crate::document::RelKind::Figures)
            // Anywhere in its picture (a stack may hold it); only its own binds this argument.
            .flat_map(|r| doc.descendants(r.from))
            .filter(|&c| doc.has(c, crate::facet::FacetKind::Slider))
            .find_map(shows)
            .and_then(|value| bounds(doc, reactive, value));
    }
    if leaf.path.facet != crate::facet::FacetKind::Slider || leaf.path.field != "value" {
        return None;
    }
    let read = |f: &str| reactive.read(doc, Leaf { node: leaf.node, path: crate::facet::LeafPath::new(crate::facet::FacetKind::Slider, f).ok()? }).as_ref().and_then(magnitude);
    let (lo, hi) = (read("min")?, read("max")?);
    Some(if lo <= hi { (lo, hi) } else { (hi, lo) })
}

fn clamp_to_bounds(doc: Tree<'_>, reactive: &Reactive, leaf: Leaf, value: Value) -> Value {
    match (bounds(doc, reactive, leaf), value) {
        (Some((lo, hi)), Value::Number(n)) => Value::Number(n.clamp(lo, hi)),
        (_, v) => v,
    }
}
