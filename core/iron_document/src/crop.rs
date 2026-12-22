//! Source rectangle semantics shared by editing, replay and presentation.
use crate::{LeafPath, NodeId, Op, Store, Tree};
use std::collections::BTreeSet;

/// An image's source region: normalized top-left texture coordinates,
/// `[left, top, right, bottom]`, the whole image `[0, 0, 1, 1]`. Each edge is
/// its own leaf, so drags, bindings and overrides address one edge; the
/// document edit boundary treats the four as one rectangle. A write to any
/// edge has one conflict identity (`crop_rectangle`), and every rectangle a
/// transaction reaches is validated once it has expanded (`invalid_crops`).
pub const CROP: [LeafPath; 4] = [
    LeafPath { facet: crate::FacetKind::Mesh, field: "crop_left" },
    LeafPath { facet: crate::FacetKind::Mesh, field: "crop_top" },
    LeafPath { facet: crate::FacetKind::Mesh, field: "crop_right" },
    LeafPath { facet: crate::FacetKind::Mesh, field: "crop_bottom" },
];
pub fn valid_crop([left, top, right, bottom]: [f64; 4]) -> bool {
    0.0 <= left && left < right && right <= 1.0 && 0.0 <= top && top < bottom && bottom <= 1.0
}

/// The rectangle `op` edits, as the node that shows it: a crop edge set on
/// the mesh, or an override (made, set or removed) of an instance's crop
/// edge, naming the copy it reaches. `None` for anything else.
pub(crate) fn crop_rectangle(doc: Tree<'_>, op: &Op) -> Option<NodeId> {
    use crate::facet::{FacetKind, LeafStruct, Override};
    let (o, parent, facet) = match op {
        Op::Set { id, path, .. } if CROP.contains(path) => return Some(*id),
        Op::Set { id, path, .. } if path.facet == FacetKind::Override => (*id, None, None),
        Op::Create { id, parent, facets, .. } => (*id, *parent, Some(facets.iter().find(|f| f.kind() == FacetKind::Override)?)),
        Op::Delete { id } => (*id, None, None),
        _ => return None,
    };
    let node = doc.node(o);
    let parent = parent.or_else(|| node.as_ref().and_then(|n| n.parent))?;
    let stored;
    let o = match facet {
        Some(f) => Override::unwrap_ref(f)?,
        None => {
            if node?.ty.name() != "override" {
                return None;
            }
            stored = doc.get::<Override>(o)?;
            stored
        }
    };
    let leaf: LeafPath = o.leaf.constant()?.as_str()?.parse().ok()?;
    let target = o.target.constant()?.as_ref()?;
    CROP.contains(&leaf).then(|| NodeId::from_path(&[parent.path(), target.path()].concat())).flatten()
}

/// The rectangles `ops` reach once applied and expanded, by node, that are
/// not a positive area inside the image: those set on a mesh, and every
/// copy whose crop edges the transaction changed, through a template, an
/// override or a nested instance. Constant edges are checked here; a pair
/// with a binding is checked where it evaluates (`crop_of`).
pub(crate) fn invalid_crops(doc: Tree<'_>, ops: &[Op], expanded: &crate::engine::views::ViewDelta) -> Vec<(NodeId, String)> {
    let mut meshes = BTreeSet::new();
    for op in ops {
        match op {
            Op::Set { id, path, .. } if CROP.contains(path) => {
                meshes.insert(*id);
            }
            Op::Create { id, facets, .. } if facets.iter().any(|f| f.kind() == crate::FacetKind::Mesh) => {
                meshes.insert(*id);
            }
            Op::AddFacet { id, facet } if facet.kind() == crate::FacetKind::Mesh => {
                meshes.insert(*id);
            }
            _ => {}
        }
    }
    meshes.extend(expanded.slots.iter().filter(|l| CROP.contains(&l.path)).map(|l| l.node));
    meshes.extend(expanded.created.iter().map(|c| c.0).chain(expanded.facet_shaped.iter().copied()));
    meshes
        .into_iter()
        .filter(|&id| doc.is_live(id) && doc.has(id, crate::FacetKind::Mesh))
        .filter_map(|id| {
            let edge = |i: usize| doc.leaf(id, CROP[i]).and_then(crate::Slot::constant).and_then(crate::Value::as_f64);
            let edges: [Option<f64>; 4] = std::array::from_fn(edge);
            let inside = edges.iter().flatten().all(|&e| (0.0..=1.0).contains(&e));
            let ordered = |a: Option<f64>, b: Option<f64>| a.zip(b).is_none_or(|(a, b)| a < b);
            (!(inside && ordered(edges[0], edges[2]) && ordered(edges[1], edges[3]))).then(|| (id, format!("{id}: crop must have positive area inside the image")))
        })
        .collect()
}

/// `id`'s evaluated source region, or why it has none: an edge that does not
/// evaluate to a number, or a rectangle a binding has made invalid. The
/// renderer leaves such an image out and reports it; other images and
/// queries are unaffected.
pub fn crop_of(store: &Store, id: NodeId) -> Result<[f64; 4], String> {
    let mut crop = [0.0; 4];
    for (edge, path) in crop.iter_mut().zip(CROP) {
        *edge = store.resolved(id, path).and_then(|v| v.as_f64()).ok_or_else(|| format!("{id}.{path} is not a number"))?;
    }
    if valid_crop(crop) { Ok(crop) } else { Err(format!("{id}: crop {crop:?} is not a positive area inside the image")) }
}

/// Which of `id`'s crop edges a person may change. The drag handles and
/// Reset ask this one question: an edge is free unless its handle is locked
/// (a computed value with nothing reversible to write).
pub fn crop_free(store: &Store, id: NodeId) -> [bool; 4] {
    CROP.map(|path| !matches!(store.handle(id, path), crate::handle::Handle::Locked(_)))
}

/// The ops that reset `id`'s crop. Each free edge returns to what it
/// inherits: an instance's override of it is removed, revealing its
/// definition's value; an authored constant takes the facet default. A bound
/// edge keeps its binding. Empty when nothing would change.
pub fn reset_crop(store: &Store, id: NodeId) -> Result<Vec<Op>, String> {
    let doc = store.tree();
    if store.resolved(id, "mesh.asset".parse().expect("declared leaf")).and_then(|v| v.as_str().map(|s| s == "image")) != Some(true) {
        return Err("Select an image".into());
    }
    let free = crop_free(store, id);
    if !free.contains(&true) {
        return Err("Cannot reset computed crop bounds".into());
    }
    let defaults = crate::FacetKind::Mesh.default_facet();
    let site = match id.expanded_parts() {
        None => Ok(id),
        Some(_) if let Some(part) = crate::expand::main_part(doc, id) => Ok(part),
        Some((owner, local)) => Err(crate::expand::override_site(doc, owner, local)?),
    };
    let mut ops = Vec::new();
    for (path, _) in CROP.into_iter().zip(free).filter(|(_, free)| *free) {
        match site {
            Ok(node) => {
                let default = defaults.get(path.field).expect("declared crop field");
                if let Some(slot @ crate::Slot::Const(_)) = doc.leaf(node, path)
                    && slot != default
                {
                    ops.push(Op::Set { id: node, path, slot: default.clone() });
                }
            }
            Err((owner, local)) => {
                let own = crate::expand::own_overrides(doc, owner);
                ops.extend(own.into_iter().filter(|(_, t, l, _)| *t == local && *l == path).map(|(o, ..)| Op::Delete { id: o }));
            }
        }
    }
    Ok(ops)
}
