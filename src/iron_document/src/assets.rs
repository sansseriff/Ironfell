//! Logical image dependencies. The renderer and snapshot transport both
//! follow evaluated mesh leaves. Historical tombstones are not live owners.

use crate::{LeafPath, NodeId, Op, Store, Tree};
use std::collections::BTreeSet;

/// Whether `hash` is a valid content-addressed asset hash: 64 lowercase hex digits.
pub fn is_valid_hash(hash: &str) -> bool {
    hash.len() == 64 && hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub fn images(store: &Store) -> impl Iterator<Item = (NodeId, String)> + '_ {
    let asset: LeafPath = "mesh.asset".parse().expect("declared leaf");
    let image: LeafPath = "mesh.image".parse().expect("declared leaf");
    store.tree().live_nodes().filter_map(move |node| {
        let id = node.id;
        if id.is_session() || node.ty.name() != "mesh" || store.resolved(id, asset)?.as_str()? != "image" {
            return None;
        }
        let value = store.resolved(id, image)?;
        let hash = value.as_str()?;
        is_valid_hash(hash).then(|| (id, hash.to_owned()))
    })
}

pub fn required_hashes(store: &Store) -> Vec<String> {
    images(store).map(|(_, hash)| hash).collect::<BTreeSet<_>>().into_iter().collect()
}

/// Crop edges remain individually addressable by the gesture solver, but
/// history and transaction validation treat them as a single rectangle.
pub const CROP: [LeafPath; 4] = [
    LeafPath { facet: crate::FacetKind::Mesh, field: "crop_left" },
    LeafPath { facet: crate::FacetKind::Mesh, field: "crop_top" },
    LeafPath { facet: crate::FacetKind::Mesh, field: "crop_right" },
    LeafPath { facet: crate::FacetKind::Mesh, field: "crop_bottom" },
];
pub fn valid_crop([left, top, right, bottom]: [f64; 4]) -> bool {
    0.0 <= left && left < right && right <= 1.0 && 0.0 <= top && top < bottom && bottom <= 1.0
}

/// Freeze the author's rectangle before replication. Recomputing the other
/// edges on replay could combine two valid crops into a third, unintended one.
pub(crate) fn complete_crop_writes(doc: Tree<'_>, ops: &mut Vec<Op>) {
    let mut writes = std::collections::BTreeMap::new();
    for op in ops.iter() {
        if let Op::Set { id, path, .. } = op
            && let Some(i) = CROP.iter().position(|p| p == path)
        {
            writes.entry(*id).or_insert([false; 4])[i] = true;
        }
    }
    for (id, written) in writes {
        // New and replacement facets already include the entire rectangle.
        if ops.iter().any(|op| matches!(op, Op::Delete { id: n } if *n == id)
            || matches!(op, Op::AddFacet { id: n, facet } if *n == id && facet.kind() == crate::FacetKind::Mesh)) {
            continue;
        }
        for (path, changed) in CROP.into_iter().zip(written) {
            if !changed && let Some(slot) = doc.leaf(id, path) {
                ops.push(Op::Set { id, path, slot: slot.clone() });
            }
        }
    }
}
