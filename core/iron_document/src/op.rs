//! Operations, transactions, and the applier.
//!
//! Every mutation to authored state is one of these ops (doc 04 §3). Applying
//! an op computes its inverse while the pre-state is in hand, so undo is
//! ordinary application of ops and needs no special casing downstream.

use crate::Tree;
use crate::facet::{Facet, FacetKind, LeafPath};
use crate::document::{Node, RelKind, Relation};
use crate::tree::Docs;
use crate::id::{NodeId, RelationId, Version};
use crate::order::OrderKey;
use crate::registry::TypeId;
use crate::value::{Slot, Value};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Op {
    /// Mint a node. `id` must be at or past the document's allocation counter
    /// (reserve with [`Document::next_ids`]), or name a tombstoned node, in
    /// which case this is a restore and the given placement and facets
    /// replace the old ones.
    Create {
        id: NodeId,
        ty: TypeId,
        parent: Option<NodeId>,
        order: OrderKey,
        #[serde(default)]
        facets: Vec<Facet>,
    },
    /// Tombstone a node and its live descendants.
    Delete {
        id: NodeId,
    },
    Reparent {
        id: NodeId,
        parent: Option<NodeId>,
        order: OrderKey,
    },
    Reorder {
        id: NodeId,
        order: OrderKey,
    },
    /// Replace one leaf's slot.
    Set {
        id: NodeId,
        path: LeafPath,
        slot: Slot,
    },
    AddFacet {
        id: NodeId,
        facet: Facet,
    },
    RemoveFacet {
        id: NodeId,
        kind: FacetKind,
    },
    /// `rel.id` must not be in use; take fresh ids from `next_relation_id`.
    Link {
        rel: Relation,
    },
    Unlink {
        id: RelationId,
    },
    /// Set or clear a persisted solver pose on a derived copy's leaf (EN-12).
    Solve {
        leaf: crate::expr::Leaf,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        slot: Option<Slot>,
    },
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Actor {
    Human,
    Model,
    System,
}

/// What a caller submits.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TransactionInput {
    /// Semantic, in the user's vocabulary: "move 3 objects", never "set x14".
    pub label: String,
    pub actor: Actor,
    /// Caller's clock, milliseconds. The store has no clock of its own.
    pub ts: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idempotency_key: Option<String>,
    pub ops: Vec<Op>,
    /// Refuse the transaction if the solver cannot honour every value it
    /// sets (constraint-system.md §9.2). Off, the value is adjusted and
    /// reported as `unmet`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exact: bool,
}

/// What the log records.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transaction {
    pub version: Version,
    pub label: String,
    pub actor: Actor,
    pub ts: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idempotency_key: Option<String>,
    pub ops: Vec<Op>,
    /// What the solver changed to keep every constraint holding after
    /// `ops` (constraint-system.md §7). Redo and replay apply `ops` then
    /// these, without solving; `inverse` covers both.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub derived_ops: Vec<Op>,
    /// Applying these in reverse order undoes `ops` and `derived_ops`.
    pub inverse: Vec<Op>,
    /// Causes the model is told about: which clusters re-solved and which
    /// requested values were not honoured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solver: Option<crate::solve::SolverSummary>,
}

impl Transaction {
    /// The ops that undo this transaction, in the order to apply them.
    pub fn undo_ops(&self) -> Vec<Op> {
        self.inverse.iter().rev().cloned().collect()
    }

    /// The ops that redo or replay it: requested, then derived, no solve.
    pub fn replay_ops(&self) -> Vec<Op> {
        self.ops.iter().chain(self.derived_ops.iter()).cloned().collect()
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    ReadOnly,
    UnknownNode,
    Tombstoned,
    BadId,
    BadParent,
    Cycle,
    ChildNotAdmitted,
    FacetNotAllowed,
    FacetRequired,
    FacetPresent,
    FacetAbsent,
    UnknownPath,
    TypeMismatch,
    UnknownRelation,
    /// An entity's instance or params disagree with its definition.
    BadInstance,
    /// A constraint's kind, roles, anchors or operands are wrong, or it
    /// duplicates another.
    BadConstraint,
    /// A connection joins ports that cannot be joined: two kinds, two
    /// inputs, an input already fed, or a signal loop (ECM §6.1).
    BadConnection,
    /// A binding reaches across a component boundary it may not cross
    /// (component-model.md §8): a definition reading outside itself, or
    /// outside reading an instance's insides other than its ports.
    OutOfScope,
    /// The required constraints cannot all hold after this transaction (or,
    /// with `exact`, a requested value could not be honoured).
    Unsatisfiable,
    /// A path holds packed geometry (`path.d`) and `contour` children at
    /// once (plans/specs/packed-paths.md §2).
    MixedPath,
    /// A `context` node's markup does not parse (contexts.md §2.1).
    BadContext,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ApplyError {
    /// Index of the failing op within the transaction.
    pub op: usize,
    pub kind: ErrorKind,
    pub message: String,
}

impl fmt::Display for ApplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "op {}: {:?}: {}", self.op, self.kind, self.message)
    }
}
impl std::error::Error for ApplyError {}

struct Ctx {
    index: usize,
    /// The version the transaction will carry; tombstones are stamped with it.
    stamp: Version,
}

impl Ctx {
    fn err(&self, kind: ErrorKind, message: impl Into<String>) -> ApplyError {
        ApplyError {
            op: self.index,
            kind,
            message: message.into(),
        }
    }
}

/// Apply one op to the store's documents, returning the ops that invert it.
/// Each write goes to the document its id belongs to (`Docs::of_node`), and
/// every check reads both through a fresh `Tree`. On error the documents are
/// as they were: a check precedes its mutation, or the mutation is undone.
pub(crate) fn apply_op(
    docs: &mut Docs,
    index: usize,
    op: &Op,
    stamp: Version,
) -> Result<Vec<Op>, ApplyError> {
    let cx = Ctx { index, stamp };
    if holds_array(op) {
        return Err(cx.err(ErrorKind::TypeMismatch, "a typed array is in no document: bind to it, or make it a list with series(…)"));
    }
    match op {
        Op::Create {
            id,
            ty,
            parent,
            order,
            facets,
        } => create(docs, &cx, *id, *ty, *parent, order, facets),
        Op::Delete { id } => delete(docs, &cx, *id),
        Op::Reparent { id, parent, order } => reparent(docs, &cx, *id, *parent, order),
        Op::Reorder { id, order } => {
            let n = live(Tree::of(docs), &cx, *id)?;
            let old = n.order.clone();
            docs.set_order(*id, order.clone());
            Ok(vec![Op::Reorder {
                id: *id,
                order: old,
            }])
        }
        Op::Set { id, path, slot } => set(docs, &cx, *id, *path, slot),
        Op::AddFacet { id, facet } => add_comp(docs, &cx, *id, facet),
        Op::RemoveFacet { id, kind } => remove_comp(docs, &cx, *id, *kind),
        Op::Link { rel } => link(docs, &cx, rel),
        Op::Unlink { id } => {
            let r = docs
                .remove_relation(*id)
                .ok_or_else(|| cx.err(ErrorKind::UnknownRelation, format!("no relation {id}")))?;
            Ok(vec![Op::Link { rel: r }])
        }
        Op::Solve { leaf, slot } => solve_op(docs, &cx, *leaf, slot),
    }
}

/// Whether a constant in it is a typed array, or has one in it (crossing.md §6).
fn holds_array(op: &Op) -> bool {
    let slot = |s: &Slot| s.constant().is_some_and(crate::array::holds);
    let facet = |f: &Facet| f.field_names().into_iter().any(|n| f.get(n).is_some_and(slot));
    match op {
        Op::Set { slot: s, .. } => slot(s),
        Op::AddFacet { facet: f, .. } => facet(f),
        Op::Create { facets, .. } => facets.iter().any(facet),
        Op::Link { rel } => rel.data.values().any(crate::array::holds),
        Op::Solve { slot: s, .. } => s.as_ref().is_some_and(slot),
        _ => false,
    }
}

fn solve_op(docs: &mut Docs, cx: &Ctx, leaf: crate::expr::Leaf, slot: &Option<Slot>) -> Result<Vec<Op>, ApplyError> {
    if !leaf.node.is_expanded() {
        return Err(cx.err(ErrorKind::BadId, format!("solve op requires a derived copy id, got {}", leaf.node)));
    }
    if let Some(s) = slot {
        let Some(v) = s.constant() else {
            return Err(cx.err(ErrorKind::TypeMismatch, format!("solve pose on {leaf} must be a constant")));
        };
        if !leaf.path.kind().matches(v) {
            return Err(cx.err(ErrorKind::TypeMismatch, format!("solve pose on {leaf} has wrong type")));
        }
    }
    let old = docs.set_solve(leaf, slot.clone());
    Ok(vec![Op::Solve { leaf, slot: old }])
}

/// `apply_op` on a scratch document that holds no copies apart from it (a
/// plan's working copy).
pub(crate) fn apply_op_to(doc: &mut crate::Document, index: usize, op: &Op, stamp: Version) -> Result<Vec<Op>, ApplyError> {
    let mut docs = Docs::new(std::mem::replace(doc, crate::Document::new()));
    let out = apply_op(&mut docs, index, op, stamp);
    *doc = docs.authored;
    out
}

fn live<'d>(doc: Tree<'d>, cx: &Ctx, id: NodeId) -> Result<std::borrow::Cow<'d, Node>, ApplyError> {
    match doc.node(id) {
        Some(n) if n.is_live() => Ok(n),
        Some(n) => Err(cx.err(
            ErrorKind::Tombstoned,
            format!(
                "{id} was deleted at version {}",
                n.tombstoned.expect("tombstoned").0
            ),
        )),
        None => Err(cx.err(ErrorKind::UnknownNode, format!("no node {id}"))),
    }
}

fn check_parent(
    doc: Tree<'_>,
    cx: &Ctx,
    id: NodeId,
    parent: Option<NodeId>,
    child_ty: TypeId,
) -> Result<(), ApplyError> {
    let Some(p) = parent else {
        if !child_ty.spec().may_be_root() {
            return Err(cx.err(ErrorKind::ChildNotAdmitted, format!("a {child_ty} must be inside a page: say which page it goes in")));
        }
        return Ok(());
    };
    let pn = live(doc, cx, p).map_err(|e| cx.err(ErrorKind::BadParent, e.message))?;
    // A copy's children are its owner's to derive: an authored or session
    // node placed there would outlive the copy when the owner expands again
    // (handoff §4.6).
    if p.is_expanded() && !id.is_expanded() {
        return Err(cx.err(ErrorKind::BadParent, format!("{p} is a derived copy: only its owner places children in it")));
    }
    // A timeline is its page's (`EN-20`): its clips play at that page's
    // playhead, so it sits directly in the composition.
    if child_ty.name() == "timeline" && pn.ty.name() != "composition" {
        return Err(cx.err(ErrorKind::ChildNotAdmitted, format!("a timeline goes directly in a page (a composition), not in {p} ({})", pn.ty)));
    }
    if child_ty.name() == "clip" && !matches!(pn.ty.name(), "timeline" | "cue") {
        return Err(cx.err(ErrorKind::ChildNotAdmitted, format!("a clip goes in a page's timeline, not in {p} ({}): <clip in=\"#page\"> puts it there", pn.ty)));
    }
    if !pn.ty.spec().admits_child(child_ty) {
        return Err(cx.err(
            ErrorKind::ChildNotAdmitted,
            {
                // The usual fix where there is one (AF-27): a group takes it
                // and fires or applies for anything inside it.
                let group = TypeId::lookup("group").filter(|g| *g != pn.ty && g.spec().admits_child(child_ty) && g.spec().admits_child(pn.ty));
                let hint = match group {
                    Some(_) => format!("; wrap the {} in a group (<wrap ids=\"{p}\" id=\"$g\"/>) and put the {child_ty} in that, where it applies to everything inside", pn.ty),
                    None => String::new(),
                };
                format!("{} ({}) does not admit a {} child{hint}", p, pn.ty, child_ty)
            },
        ));
    }
    Ok(())
}

fn check_facets(cx: &Ctx, ty: TypeId, comps: &[Facet]) -> Result<(), ApplyError> {
    let spec = ty.spec();
    for (i, c) in comps.iter().enumerate() {
        let k = c.kind();
        if !spec.allows(k) {
            return Err(cx.err(
                ErrorKind::FacetNotAllowed,
                format!("{} does not allow {}", ty, k.name()),
            ));
        }
        if comps[..i].iter().any(|o| o.kind() == k) {
            return Err(cx.err(
                ErrorKind::FacetPresent,
                format!("{} given twice", k.name()),
            ));
        }
    }
    for req in spec.required() {
        if !comps.iter().any(|c| c.kind() == req) {
            return Err(cx.err(
                ErrorKind::FacetRequired,
                format!("{} requires {}", ty, req.name()),
            ));
        }
    }
    Ok(())
}

fn create(
    docs: &mut Docs,
    cx: &Ctx,
    id: NodeId,
    ty: TypeId,
    parent: Option<NodeId>,
    order: &OrderKey,
    comps: &[Facet],
) -> Result<Vec<Op>, ApplyError> {
    let restoring = match Tree::of(docs).node(id) {
        Some(n) if n.is_live() => {
            return Err(cx.err(ErrorKind::BadId, format!("{id} already exists")));
        }
        Some(_) => true,
        None => {
            // Against the counter of the client that minted it: each
            // client counts in its own range (id.rs).
            let below = if id.is_session() { id < docs.authored.next_session_ids(1)[0] } else { docs.authored.counted(id) };
            if below {
                return Err(cx.err(
                    ErrorKind::BadId,
                    format!("{id} is below its client's allocation counter; reserve ids from next_id"),
                ));
            }
            false
        }
    };
    if parent == Some(id) {
        return Err(cx.err(ErrorKind::Cycle, format!("{id} cannot be its own parent")));
    }
    check_parent(Tree::of(docs), cx, id, parent, ty)?;
    check_facets(cx, ty, comps)?;
    if restoring {
        docs.restore_node(id, ty, parent, order.clone(), comps.to_vec());
    } else {
        docs.insert_node(
            Node {
                id,
                ty,
                parent,
                order: order.clone(),
                tombstoned: None,
            },
            comps.to_vec(),
        );
        docs.authored.advance_next_id(id);
    }
    // Bindings and entity rules are checked once the whole transaction has
    // applied (`check_created`): a restored subtree's nodes may read each
    // other in any order.
    let mut inverse = new_input_args(docs, id);
    inverse.push(Op::Delete { id });
    Ok(inverse)
}

/// A new `in` port_spec on a definition gives every instance of it the
/// argument at its default, as authoring from the UI does (author.rs), so
/// a plain `create` (the model's) never leaves instances without one.
/// Answers the inverses, before the create's own `Delete` so that undo
/// (which runs inverses in reverse) removes the port first.
fn new_input_args(docs: &mut Docs, id: NodeId) -> Vec<Op> {
    use crate::facet::{Args, LeafStruct};
    let doc = Tree::of(docs);
    if doc.live(id).map(|n| n.ty.name()) != Some("port_spec") {
        return Vec::new();
    }
    let Some(def) = doc.live(id).and_then(|n| n.parent).filter(|&p| doc.live(p).is_some_and(|n| n.ty.name() == "definition")) else { return Vec::new() };
    let Ok(inputs) = crate::definition::inputs_of(doc, def) else { return Vec::new() };
    let Some(spec) = inputs.into_iter().find(|s| s.spec == id) else { return Vec::new() };
    let mut inverse = Vec::new();
    for e in crate::author::entities_of(doc, def) {
        let Some(old) = Tree::of(docs).get::<Args>(e).cloned() else { continue };
        if old.slots.contains_key(spec.name) {
            continue;
        }
        let mut args = old.clone();
        args.insert(spec.name, Slot::Const(spec.default.clone()));
        docs.remove_facet(e, FacetKind::Args);
        docs.insert_facet(e, args.wrap());
        inverse.push(Op::AddFacet { id: e, facet: old.wrap() });
    }
    inverse
}

/// The checks a `Create` defers to the end of its transaction: its bindings
/// read live leaves without a cycle, and an entity or embed is valid.
pub(crate) fn check_created(doc: Tree<'_>, index: usize, op: &Op, stamp: Version) -> Result<(), ApplyError> {
    // A connection is checked once both of its ends exist (ECM §6.1).
    if let Op::Link { rel } = op
        && rel.rel == crate::document::RelKind::Connects
    {
        let cx = Ctx { index, stamp };
        if doc.is_live(rel.from) {
            crate::port::validate_connection(doc, rel.from).map_err(|e| cx.err(ErrorKind::BadConnection, e))?;
        }
        return Ok(());
    }
    let cx = Ctx { index, stamp };
    // A path is packed or expanded, never both; whichever op could make it
    // both is checked once the transaction has applied, so expanding (an
    // emptied `d` and new contours) may come in any order.
    let path = match op {
        Op::Create { id, ty, parent, .. } => match ty.name() {
            "path" => Some(*id),
            "contour" => *parent,
            _ => None,
        },
        Op::Reparent { id, parent, .. } if doc.live(*id).is_some_and(|n| n.ty.name() == "contour") => *parent,
        Op::Set { id, path, .. } if path.facet == FacetKind::PathShape => Some(*id),
        Op::AddFacet { id, facet } if facet.kind() == FacetKind::PathShape => Some(*id),
        _ => None,
    };
    if let Some(path) = path {
        check_path_form(doc, &cx, path)?;
    }
    let context = match op {
        Op::Create { id, ty, .. } if ty.name() == "context" => Some(*id),
        Op::Set { id, path, .. } if path.facet == FacetKind::ContextDef => Some(*id),
        Op::AddFacet { id, facet } if facet.kind() == FacetKind::ContextDef => Some(*id),
        _ => None,
    };
    if let Some(c) = context
        && let Some(markup) = doc.get::<crate::facet::ContextDef>(c).and_then(|d| d.markup.constant().and_then(Value::as_str).map(str::to_owned))
    {
        crate::contexts::parse(&markup).map_err(|e| cx.err(ErrorKind::BadContext, format!("{c}: {e}")))?;
    }
    let inline = match op {
        Op::Set { id, path, .. } if path.facet == FacetKind::Affords => Some(*id),
        Op::AddFacet { id, facet } if facet.kind() == FacetKind::Affords => Some(*id),
        Op::Create { id, .. } if doc.facet(*id, FacetKind::Affords).is_some() => Some(*id),
        _ => None,
    };
    if let Some(n) = inline
        && let Some(f) = doc.get::<crate::facet::Affords>(n)
    {
        let scope = f.scope.constant().and_then(Value::as_str).unwrap_or("self").to_owned();
        let style = f.style.constant().and_then(Value::as_str).unwrap_or("").to_owned();
        crate::contexts::parse_style(&style, &scope).map_err(|e| cx.err(ErrorKind::BadContext, format!("{n}.affords: {e}")))?;
    }
    if let Op::Set { id, path, slot } = op
        && let Some(expr) = slot.expr().filter(|e| reads_expanded(e))
        && doc.is_live(*id)
    {
        return check_binding(doc, &cx, crate::expr::Leaf { node: *id, path: *path }, expr);
    }
    let Op::Create { id, .. } = op else { return Ok(()) };
    if doc.live(*id).is_none() {
        return Ok(());
    }
    let comps: Vec<Facet> = doc.facets_of(*id).cloned().collect();
    check_facet_bindings(doc, &cx, *id, &comps)?;
    check_node(doc, &cx, *id)
}

fn check_path_form(doc: Tree<'_>, cx: &Ctx, path: NodeId) -> Result<(), ApplyError> {
    let packed = doc.get::<crate::facet::PathShape>(path).and_then(|p| p.d.constant()).and_then(Value::as_geometry).is_some_and(|g| !g.is_empty());
    let expanded = doc.children(path).iter().any(|&c| doc.live(c).is_some_and(|n| n.ty.name() == "contour"));
    if expanded && crate::contour::bound(doc, path) {
        return Err(cx.err(ErrorKind::MixedPath, format!("{path} is drawn by its bound path.d and cannot also hold contour children")));
    }
    if packed && expanded {
        return Err(cx.err(ErrorKind::MixedPath, format!("{path} holds its outlines in path.d and in contour children; a path has one or the other")));
    }
    Ok(())
}

/// Validate spatial placement, entity arguments and embed references.
fn check_node(doc: Tree<'_>, cx: &Ctx, id: NodeId) -> Result<(), ApplyError> {
    check_space(doc, cx, id)?;
    match doc.live(id).map(|n| n.ty.name()) {
        Some("composition" | "template") => {
            for child in doc.descendants(id) { check_space(doc, cx, child)?; }
        }
        Some("entity") => crate::definition::validate_entity(doc, id).map_err(|e| cx.err(ErrorKind::BadInstance, e))?,
        Some("embed") => crate::composition::validate_embed(doc, id).map_err(|e| cx.err(ErrorKind::Cycle, e))?,
        _ => {}
    }
    Ok(())
}

pub(crate) fn check_document_spaces(doc: &crate::document::Document) -> Result<(), String> {
    let cx = Ctx { index: 0, stamp: doc.version() };
    for n in doc.raw_nodes().values().filter(|n| n.is_live()) {
        check_space(Tree::authored_only(doc), &cx, n.id).map_err(|e| e.message)?;
    }
    Ok(())
}

fn check_space(doc: Tree<'_>, cx: &Ctx, id: NodeId) -> Result<(), ApplyError> {
    let Some(n) = doc.live(id) else { return Ok(()) };
    let two = doc.has(id, FacetKind::Transform2d);
    let three = doc.has(id, FacetKind::Transform3d);
    if !two && !three {
        if matches!(n.ty.name(), "use" | "embed") {
            return Err(cx.err(ErrorKind::FacetRequired, format!("{} needs a transform", n.ty)));
        }
        return Ok(());
    }
    let dims = crate::composition::space(doc, n.parent);
    if two && three || !doc.has(id, dims.transform()) {
        return Err(cx.err(ErrorKind::BadInstance, format!("{} {id} has the wrong transform for a {} space", n.ty, dims.name())));
    }
    Ok(())
}

/// A move can change every descendant's space or close an embed loop.
fn check_subtree(doc: Tree<'_>, cx: &Ctx, id: NodeId) -> Result<(), ApplyError> {
    for n in std::iter::once(id).chain(doc.descendants(id)) {
        check_space(doc, cx, n)?;
        if doc.live(n).is_some_and(|x| x.ty.name() == "embed") {
            crate::composition::validate_embed(doc, n).map_err(|e| cx.err(ErrorKind::Cycle, e))?;
        }
    }
    Ok(())
}

fn delete(docs: &mut Docs, cx: &Ctx, id: NodeId) -> Result<Vec<Op>, ApplyError> {
    live(Tree::of(docs), cx, id)?;
    let mut order = vec![id];
    order.extend(docs.authored.descendants(id));
    // Inverses are pushed bottom-up so that the reversed list restores parents
    // before children.
    let mut inverse = Vec::with_capacity(order.len());
    for &n in order.iter().rev() {
        let node = docs.authored.node(n).expect("descendant exists").clone();
        let comps: Vec<Facet> = docs.authored.facets_of(n).cloned().collect();
        inverse.push(Op::Create {
            id: n,
            ty: node.ty,
            parent: node.parent,
            order: node.order,
            facets: comps,
        });
        docs.delete_node(n, cx.stamp);
    }
    Ok(inverse)
}

fn reparent(
    docs: &mut Docs,
    cx: &Ctx,
    id: NodeId,
    parent: Option<NodeId>,
    order: &OrderKey,
) -> Result<Vec<Op>, ApplyError> {
    let n = live(Tree::of(docs), cx, id)?;
    // A child in a slot has a derived parent in the view. The inverse
    // must restore its authored parent, even after the slot disappears.
    let old_parent = docs.authored.live(id).expect("live authored node").parent;
    let (old_order, ty) = (n.order.clone(), n.ty);
    if let Some(p) = parent {
        if p == id {
            return Err(cx.err(ErrorKind::Cycle, format!("{id} cannot be its own parent")));
        }
        if Tree::of(docs).is_ancestor(id, p) {
            return Err(cx.err(ErrorKind::Cycle, format!("{p} is a descendant of {id}")));
        }
    }
    check_parent(Tree::of(docs), cx, id, parent, ty)?;
    docs.set_parent(id, parent, order.clone());
    // A refused op leaves the document as it was.
    if let Err(e) = check_subtree(Tree::of(docs), cx, id) {
        docs.set_parent(id, old_parent, old_order);
        return Err(e);
    }
    Ok(vec![Op::Reparent {
        id,
        parent: old_parent,
        order: old_order,
    }])
}

/// Whether a binding reads a node an instance expands (`#entity/spec`).
fn reads_expanded(expr: &crate::expr::Expr) -> bool {
    expr.deps().iter().any(|d| d.node.is_expanded())
}

/// A binding may only read leaves that exist, and may not reach itself.
fn check_binding(
    doc: Tree<'_>,
    cx: &Ctx,
    target: crate::expr::Leaf,
    expr: &crate::expr::Expr,
) -> Result<(), ApplyError> {
    for dep in expr.deps() {
        live(doc, cx, dep.node).map_err(|e| cx.err(e.kind, format!("binding reads {dep}: {}", e.message)))?;
        let Some(comp) = doc.facet(dep.node, dep.path.facet) else {
            return Err(cx.err(
                ErrorKind::UnknownPath,
                format!(
                    "binding reads {dep}, but {} has no {} component",
                    dep.node,
                    dep.path.facet.name()
                ),
            ));
        };
        if comp.get(dep.path.field).is_none() {
            return Err(cx.err(ErrorKind::UnknownPath, format!("binding reads {dep}, but {} has no such argument", dep.node)));
        }
    }
    // Interaction state is presentation: it may drive how a node looks,
    // never what the document holds (affordances.md §8.1).
    // The rule follows values through bindings: a `let` may carry such a
    // value on its way to a look (a shared hover colour), and nothing that
    // is content may read it, however many lets lie between
    // (reactivity.md §4.2).
    let look = |f: FacetKind| matches!(f, FacetKind::Appearance | FacetKind::Fill | FacetKind::Gradient | FacetKind::Stroke | FacetKind::Shadow);
    if doc.reads_interaction(expr) {
        if target.path.facet == FacetKind::Let {
            if let Some((reader, _)) = doc.bound_slots().find(|(l, e)| !look(l.path.facet) && l.path.facet != FacetKind::Let && doc.binding_cycles(target, e)) {
                return Err(cx.err(ErrorKind::OutOfScope, format!("{target} would read interaction state, but {reader} reads it, and interaction state may drive only how a node looks (appearance, fill, gradient, stroke, shadow)")));
            }
        } else if !look(target.path.facet) {
            return Err(cx.err(ErrorKind::OutOfScope, format!("{target} reads interaction state, which may drive only how a node looks (appearance, fill, gradient, stroke, shadow)")));
        }
    }
    if doc.binding_cycles(target, expr) {
        return Err(cx.err(ErrorKind::Cycle, format!("binding {target} would depend on itself")));
    }
    Ok(())
}

/// Validate every bound slot in `comps` as if it were being set on `id`.
/// Runs after the facets are in place so a node may bind its own leaves;
/// on failure the transaction's working copy is discarded anyway.
fn check_facet_bindings(doc: Tree<'_>, cx: &Ctx, id: NodeId, comps: &[Facet]) -> Result<(), ApplyError> {
    for c in comps {
        for field in c.field_names() {
            if let Some(expr) = c.get(field).and_then(|s| s.expr()) {
                let path = LeafPath::new(c.kind(), field).expect("declared field");
                check_binding(doc, cx, crate::expr::Leaf { node: id, path }, expr)?;
            }
        }
    }
    Ok(())
}

fn set(
    docs: &mut Docs,
    cx: &Ctx,
    id: NodeId,
    path: LeafPath,
    slot: &Slot,
) -> Result<Vec<Op>, ApplyError> {
    live(Tree::of(docs), cx, id)?;
    // A binding that reads an instance's expanded node is checked once the
    // transaction's instances have expanded (`check_created`): the instance
    // may be placed by an earlier op of the same transaction.
    if let Some(expr) = slot.expr()
        && !reads_expanded(expr)
    {
        check_binding(Tree::of(docs), cx, crate::expr::Leaf { node: id, path }, expr)?;
    }
    if path.facet == FacetKind::Args
        && let Some(inverse) = catch_up_args(docs, cx, id, path.field, slot)?
    {
        return Ok(inverse);
    }
    let old = docs
        .set_leaf(id, path, slot.clone())
        .ok_or_else(|| {
            cx.err(
                ErrorKind::UnknownPath,
                format!("{id} has no {} component", path.facet.name()),
            )
        })?
        .map_err(|e| cx.err(ErrorKind::TypeMismatch, e.to_string()))?;
    if (matches!(path.facet, FacetKind::Args | FacetKind::Instance | FacetKind::Embed | FacetKind::EmbedCamera) || path.field == "dims")
        && let Err(e) = check_node(Tree::of(docs), cx, id)
    {
        // A refused op leaves the document as it was.
        let _ = docs.set_leaf(id, path, old);
        return Err(e);
    }
    Ok(vec![Op::Set {
        id,
        path,
        slot: old,
    }])
}

/// Setting an argument the entity lacks but its definition declares (a
/// document saved before `create` caught instances up, `new_input_args`):
/// bring the entity's args up to date, every missing input at its default,
/// then this one. The inverse sets this argument back to its default, not
/// to missing, so undo never restores an entity its definition refuses.
/// `None` when the argument exists or is not declared (the ordinary set
/// path then accepts or refuses it).
fn catch_up_args(docs: &mut Docs, cx: &Ctx, id: NodeId, field: &str, slot: &Slot) -> Result<Option<Vec<Op>>, ApplyError> {
    use crate::facet::{Args, Instance};
    let doc = Tree::of(docs);
    let Some(old) = doc.get::<Args>(id).cloned() else { return Ok(None) };
    if old.slots.contains_key(field) {
        return Ok(None);
    }
    let Some(def) = doc.get::<Instance>(id).and_then(|i| i.def.constant()).and_then(|v| v.as_ref()) else { return Ok(None) };
    let Ok(specs) = crate::definition::inputs_of(doc, def) else { return Ok(None) };
    if !specs.iter().any(|s| s.name == field) {
        return Ok(None);
    }
    let mut args = old.clone();
    for s in &specs {
        if !args.slots.contains_key(s.name) {
            args.insert(s.name, Slot::Const(s.default.clone()));
        }
    }
    let default = args.slots.get(field).cloned().expect("declared input inserted above");
    args.insert(field, slot.clone());
    docs.remove_facet(id, FacetKind::Args);
    docs.insert_facet(id, crate::facet::LeafStruct::wrap(args));
    if let Err(e) = check_node(Tree::of(docs), cx, id) {
        docs.remove_facet(id, FacetKind::Args);
        docs.insert_facet(id, crate::facet::LeafStruct::wrap(old));
        return Err(e);
    }
    Ok(Some(vec![Op::Set { id, path: LeafPath::new(FacetKind::Args, field).expect("an argument path"), slot: default }]))
}

fn add_comp(
    docs: &mut Docs,
    cx: &Ctx,
    id: NodeId,
    comp: &Facet,
) -> Result<Vec<Op>, ApplyError> {
    let n = live(Tree::of(docs), cx, id)?;
    let kind = comp.kind();
    if !n.ty.spec().allows(kind) {
        return Err(cx.err(
            ErrorKind::FacetNotAllowed,
            format!("{} does not allow {}", n.ty, kind.name()),
        ));
    }
    // A dynamic facet (an instance's `args`) is replaced whole: its fields
    // are the definition's inputs, which can gain, lose or rename one at
    // once (component-authoring.md §2).
    let replaced = match Tree::of(docs).facet(id, kind) {
        Some(old) if kind.is_dynamic() => Some(old.clone()),
        Some(_) => {
            return Err(cx.err(
                ErrorKind::FacetPresent,
                format!("{id} already has {}", kind.name()),
            ));
        }
        None => None,
    };
    if replaced.is_some() {
        docs.remove_facet(id, kind);
    }
    docs.insert_facet(id, comp.clone());
    let checked = check_facet_bindings(Tree::of(docs), cx, id, std::slice::from_ref(comp)).and_then(|_| check_node(Tree::of(docs), cx, id));
    if let Err(e) = checked {
        // A refused op leaves the document as it was.
        docs.remove_facet(id, kind);
        if let Some(old) = replaced {
            docs.insert_facet(id, old);
        }
        return Err(e);
    }
    Ok(vec![match replaced {
        Some(old) => Op::AddFacet { id, facet: old },
        None => Op::RemoveFacet { id, kind },
    }])
}

fn remove_comp(
    docs: &mut Docs,
    cx: &Ctx,
    id: NodeId,
    kind: FacetKind,
) -> Result<Vec<Op>, ApplyError> {
    let n = live(Tree::of(docs), cx, id)?;
    if n.ty.spec().requires(kind) || matches!(n.ty.name(), "use" | "embed") && matches!(kind, FacetKind::Transform2d | FacetKind::Transform3d) {
        return Err(cx.err(
            ErrorKind::FacetRequired,
            format!("{} requires {}", n.ty, kind.name()),
        ));
    }
    let comp = docs.remove_facet(id, kind).ok_or_else(|| {
        cx.err(
            ErrorKind::FacetAbsent,
            format!("{id} has no {}", kind.name()),
        )
    })?;
    Ok(vec![Op::AddFacet { id, facet: comp }])
}

fn link(docs: &mut Docs, cx: &Ctx, rel: &Relation) -> Result<Vec<Op>, ApplyError> {
    let doc = Tree::of(docs);
    live(doc, cx, rel.from)?;
    // An instance's expanded node appears when the transaction's expansion
    // runs, so a link to one needs only its instance to exist here (an undo
    // may relink before it restores the instance); the checks after
    // expansion (a connection's) see the node itself.
    match rel.to.expanded_root() {
        Some(root) if doc.node(root).is_some() => {}
        Some(root) => return Err(cx.err(ErrorKind::UnknownNode, format!("no node {root}"))),
        None => live(doc, cx, rel.to).map(|_| ())?,
    }
    // Until runs exist (notes/setups-lines-and-runs.md §11), an entity or
    // other node outside the pages keeps one value however many pages show
    // it, so the clips keying it come from one page: two pages' playheads
    // would fight over it (`EN-20`, the user's stopgap, 2026-12-06).
    if rel.rel == RelKind::Animates && crate::composition::composition_of(doc, rel.to).is_none() {
        let home = crate::time::home(doc, rel.from);
        let other = doc.relations_to(rel.to).filter(|r| r.rel == RelKind::Animates && r.from != rel.from && doc.is_live(r.from)).find_map(|r| crate::time::home(doc, r.from).filter(|&h| Some(h) != home));
        if let Some(other) = other {
            let name = |n: NodeId| doc.get::<crate::facet::Name>(n).and_then(|x| x.text.constant()).and_then(|v| v.as_str()).map_or_else(|| n.to_string(), str::to_owned);
            return Err(cx.err(ErrorKind::ChildNotAdmitted, format!("{} is already animated on page {}: until it can have its own state per page, the clips keying it stay on one page (key it there, or use another instance)", name(rel.to), name(other))));
        }
    }
    // Any unused id is accepted, not only ids past the counter: the inverse of
    // an unlink re-links with the original id, and relations are not
    // tombstoned. Fresh links should still take ids from `next_relation_id`.
    if doc.relation(rel.id).is_some() {
        return Err(cx.err(
            ErrorKind::BadId,
            format!("relation {} already exists", rel.id),
        ));
    }
    docs.insert_relation(rel.clone());
    docs.authored.advance_next_relation_id(rel.id);
    Ok(vec![Op::Unlink { id: rel.id }])
}
