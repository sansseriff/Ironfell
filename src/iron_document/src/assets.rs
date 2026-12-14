//! Logical image dependencies. The renderer and snapshot transport both
//! follow evaluated mesh leaves. Historical tombstones are not live owners.

use crate::{LeafPath, NodeId, Store};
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
