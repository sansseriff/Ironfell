//! Asset dependencies at two different times (plans/integration-recovery.md
//! 2A). What must travel with a revision is authored: a walk over typed
//! [`AssetRef`]s in the live authored document, inactive choices included,
//! without evaluating anything. What a view needs now is evaluated: the
//! images live `mesh` nodes resolve to. Tombstones and the session tier own
//! neither.

use crate::{AssetRef, Expr, LeafPath, NodeId, Slot, Store, Value};
use crate::document::Document;
use std::collections::BTreeSet;

/// Whether `hash` is a valid content-addressed asset hash: 64 lowercase hex digits.
pub fn is_valid_hash(hash: &str) -> bool {
    hash.len() == 64 && hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// What must travel with this revision: every asset a live authored slot
/// names, as a constant (nested in lists and records too) or a literal in a
/// formula's text, either branch. Definitions, overrides, ports, machine
/// patches and persisted poses are slots like any other. Sorted, unique.
pub fn required_hashes(store: &Store) -> Vec<String> {
    authored(store.authored()).into_iter().collect()
}

fn authored(doc: &Document) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let live = |id: NodeId| !id.is_session() && doc.node(id.expanded_root().unwrap_or(id)).is_some_and(|n| n.is_live());
    for node in doc.live_nodes().filter(|n| !n.id.is_session()) {
        for facet in doc.facets_of(node.id) {
            for field in facet.field_names() {
                facet.get(field).into_iter().for_each(|s| slot_assets(s, &mut out));
            }
        }
    }
    for (leaf, slot) in doc.solved() {
        if live(leaf.node) {
            slot_assets(slot, &mut out);
        }
    }
    for rel in doc.relations().filter(|r| live(r.from) && live(r.to)) {
        rel.data.values().for_each(|v| value_assets(v, &mut out));
    }
    out
}

fn slot_assets(slot: &Slot, out: &mut BTreeSet<String>) {
    match slot {
        Slot::Bound(e) => e.walk(&mut |e| if let Expr::Lit(v) = e { value_assets(v, out) }),
        slot => slot.constant().into_iter().for_each(|v| value_assets(v, out)),
    }
}

fn value_assets(v: &Value, out: &mut BTreeSet<String>) {
    match v {
        Value::Asset(a) => out.extend(a.hash().map(str::to_owned)),
        Value::List(items) => items.iter().for_each(|v| value_assets(v, out)),
        Value::Record { vals, .. } => vals.iter().for_each(|v| value_assets(v, out)),
        _ => {}
    }
}

/// What the views need now: each live image `mesh` (authored or derived)
/// and the asset it resolves to. Evaluates; for the renderer, not transfer.
pub fn images(store: &Store) -> impl Iterator<Item = (NodeId, AssetRef)> + '_ {
    let asset: LeafPath = "mesh.asset".parse().expect("declared leaf");
    let image: LeafPath = "mesh.image".parse().expect("declared leaf");
    store.tree().live_nodes().filter_map(move |node| {
        let id = node.id;
        if id.is_session() || node.ty.name() != "mesh" || store.resolved(id, asset)?.as_str()? != "image" {
            return None;
        }
        let image = store.resolved(id, image)?.as_asset()?.clone();
        image.hash().is_some().then_some((id, image))
    })
}

/// The hashes [`images`] resolve to, sorted and unique: what the renderer
/// keeps decoded. Never a manifest: an inactive choice is not here.
pub fn live_hashes(store: &Store) -> Vec<String> {
    images(store).filter_map(|(_, a)| a.hash().map(str::to_owned)).collect::<BTreeSet<_>>().into_iter().collect()
}

/// Live images whose asset no authored slot names (a code model's output
/// that is not one of its declared inputs): a copy would lack their bytes,
/// so publication reports them rather than ships an incomplete manifest.
pub fn undeclared_hashes(store: &Store) -> Vec<String> {
    let declared = authored(store.authored());
    live_hashes(store).into_iter().filter(|h| !declared.contains(h)).collect()
}
