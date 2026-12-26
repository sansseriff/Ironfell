//! Keeping other people's writes out of local undo (scopes.md §10.6 step 4).
//!
//! A remote transaction never joins `History::past`. What it wrote is taken
//! out of the local entries that came before it, so undo and redo never put
//! back a value someone else has since written:
//!
//! - an op that writes the same leaf, facet, placement or relation as the
//!   remote one is dropped from the entry (forward and inverse alike), and
//!   the rest of the entry still undoes;
//! - an entry that creates or deletes a node the remote one touched (itself
//!   or anything under it), or that touches a node the remote one deleted
//!   (or anything under it), is dropped whole: undoing it would tombstone or
//!   resurrect the other person's work. A slot reading or naming a node
//!   counts as touching it, so an entry that would put back a formula over
//!   a deleted input is dropped instead of failing and blocking the undo
//!   and redo behind it.
//! - a crop edge counts as its whole rectangle, so undo never pairs a local
//!   edge with an edge someone else wrote.

use crate::document::Document;
use crate::expr::Leaf;
use crate::facet::{Facet, FacetKind};
use crate::id::{NodeId, RelationId, Version};
use crate::op::{Op, Transaction};
use crate::value::{Slot, Value};
use crate::tables::HashSet;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    Leaf(Leaf),
    Facet(NodeId, FacetKind),
    Place(NodeId),
    Rel(RelationId),
    /// An image's crop rectangle: its four edges, and overrides of them, are
    /// one write (`crop::crop_rectangle`).
    Rect(NodeId),
}

/// What an op writes that a later write can collide with; `None` for the
/// structural ops, which are checked by node.
fn key(op: &Op) -> Option<Key> {
    Some(match op {
        Op::Set { id, path, .. } => Key::Leaf(Leaf { node: *id, path: *path }),
        Op::Solve { leaf, .. } => Key::Leaf(*leaf),
        Op::AddFacet { id, facet } => Key::Facet(*id, facet.kind()),
        Op::RemoveFacet { id, kind } => Key::Facet(*id, *kind),
        Op::Reparent { id, .. } | Op::Reorder { id, .. } => Key::Place(*id),
        Op::Link { rel } => Key::Rel(rel.id),
        Op::Unlink { id } => Key::Rel(*id),
        Op::Create { .. } | Op::Delete { .. } => return None,
    })
}

/// The crop rectangle an op writes, if any.
fn rect(doc: &Document, op: &Op) -> Option<Key> {
    crate::crop::crop_rectangle(crate::Tree::authored_only(doc), op).map(Key::Rect)
}

/// The nodes an op names.
fn subjects(op: &Op) -> [Option<NodeId>; 2] {
    match op {
        Op::Create { id, parent, .. } | Op::Reparent { id, parent, .. } => [Some(*id), *parent],
        Op::Delete { id } | Op::Set { id, .. } | Op::AddFacet { id, .. } | Op::RemoveFacet { id, .. } | Op::Reorder { id, .. } => [Some(*id), None],
        Op::Link { rel } => [Some(rel.from), Some(rel.to)],
        Op::Unlink { .. } => [None, None],
        Op::Solve { leaf, .. } => [Some(leaf.node), None],
    }
}

/// The nodes a slot refers to: a binding's inputs or a constant `Ref`.
fn slot_refs(slot: &Slot) -> impl Iterator<Item = NodeId> {
    let inputs = slot.expr().map(|e| e.deps()).unwrap_or_default();
    inputs.into_iter().map(|l| l.node).chain(slot.constant().and_then(Value::as_ref))
}

/// The nodes an op's slots refer to.
fn refs(op: &Op) -> Vec<NodeId> {
    let facets: &[Facet] = match op {
        Op::Set { slot, .. } => return slot_refs(slot).collect(),
        Op::AddFacet { facet, .. } => std::slice::from_ref(facet),
        Op::Create { facets, .. } => facets,
        _ => &[],
    };
    facets.iter().flat_map(|f| f.field_names().into_iter().filter_map(|n| f.get(n)).flat_map(slot_refs)).collect()
}

/// Whether `node` is `top` or lies under it, live or tombstoned. A derived
/// node answers for the authored instance it belongs to.
fn within(doc: &Document, node: NodeId, top: NodeId) -> bool {
    let mut at = Some(node.expanded_root().unwrap_or(node));
    while let Some(n) = at {
        if n == top {
            return true;
        }
        at = doc.node(n).and_then(|n| n.parent);
    }
    false
}

/// What one remote transaction wrote.
struct Remote {
    keys: HashSet<Key>,
    /// Facets the remote replaced or removed whole.
    whole: HashSet<(NodeId, FacetKind)>,
    /// Facets the remote wrote any part of.
    any: HashSet<(NodeId, FacetKind)>,
    touched: Vec<NodeId>,
    deleted: Vec<NodeId>,
}

impl Remote {
    fn of(doc: &Document, tx: &Transaction) -> Self {
        let mut r = Remote { keys: HashSet::default(), whole: HashSet::default(), any: HashSet::default(), touched: Vec::new(), deleted: Vec::new() };
        for op in tx.ops.iter().chain(&tx.derived_ops) {
            match key(op) {
                Some(Key::Leaf(l)) => {
                    r.any.insert((l.node, l.path.facet));
                }
                Some(Key::Facet(n, k)) => {
                    r.whole.insert((n, k));
                    r.any.insert((n, k));
                }
                _ => {}
            }
            r.keys.extend(key(op));
            r.keys.extend(rect(doc, op));
            r.touched.extend(subjects(op).into_iter().flatten().chain(refs(op)));
            if let Op::Delete { id } = op {
                r.deleted.push(*id);
            }
        }
        r
    }

    fn collides(&self, doc: &Document, op: &Op) -> bool {
        if rect(doc, op).is_some_and(|k| self.keys.contains(&k)) {
            return true;
        }
        match key(op) {
            Some(Key::Leaf(l)) => self.keys.contains(&Key::Leaf(l)) || self.whole.contains(&(l.node, l.path.facet)),
            Some(Key::Facet(n, k)) => self.any.contains(&(n, k)),
            Some(k) => self.keys.contains(&k),
            None => false,
        }
    }

    /// Whether undoing or redoing `entry` would reach structure the remote
    /// transaction built on or removed.
    fn structural(&self, doc: &Document, entry: &Transaction) -> bool {
        let mut made = entry.ops.iter().filter_map(|op| match op {
            Op::Create { id, .. } | Op::Delete { id } => Some(*id),
            _ => None,
        });
        let reaches_deleted = || {
            entry.ops.iter().chain(&entry.derived_ops).chain(&entry.inverse).flat_map(|op| subjects(op).into_iter().flatten().chain(refs(op))).any(|s| self.deleted.iter().any(|&d| within(doc, s, d)))
        };
        made.any(|n| self.touched.iter().any(|&t| within(doc, t, n))) || (!self.deleted.is_empty() && reaches_deleted())
    }

    /// Rebase one local entry; `false` when nothing safe is left of it.
    fn rebase(&self, doc: &Document, entry: &mut Transaction) -> bool {
        if self.structural(doc, entry) {
            return false;
        }
        entry.ops.retain(|op| !self.collides(doc, op));
        entry.derived_ops.retain(|op| !self.collides(doc, op));
        entry.inverse.retain(|op| !self.collides(doc, op));
        !entry.inverse.is_empty() && !(entry.ops.is_empty() && entry.derived_ops.is_empty())
    }
}

/// Take what `remote` wrote out of every local entry in `past` and `future`
/// (all of which precede it), after it has applied to `doc`, except those
/// recorded at a `pending` version.
pub(crate) fn rebase(doc: &Document, past: &mut Vec<Transaction>, future: &mut Vec<Transaction>, remote: &Transaction, pending: &[Version]) {
    let r = Remote::of(doc, remote);
    for stack in [past, future] {
        stack.retain_mut(|e| pending.contains(&e.version) || r.rebase(doc, e));
    }
}
