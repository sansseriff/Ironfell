//! Every node's selection box, kept. A group's box is the union of its
//! children's, so a change re-measures that node and the groups above it, and
//! nothing else.
use iron_document::{NodeId, Store, geom::GeometryChanges};
use kurbo::{Affine, Rect};
use iron_document::tables::HashMap;
use std::{cell::RefCell, };

#[derive(Default)]
struct Kept {
    /// In the node's own space.
    own: HashMap<NodeId, Option<Rect>>,
    /// In its parent's space.
    placed: HashMap<NodeId, Option<Rect>>,
}

#[derive(Default)]
pub struct Boxes(RefCell<Kept>);

impl Boxes {
    /// Forget what a change moved. A kept group implies kept children, so the
    /// walk up ends at the first group that holds nothing.
    pub fn changed(&mut self, doc: &Store, changes: &GeometryChanges) {
        let kept = self.0.get_mut();
        if kept.own.is_empty() {
            return;
        }
        let tree = doc.tree();
        // A camera's aspect shapes the embeds that look through it.
        let camera = |id: &NodeId| tree.ty_of(*id).is_some_and(|t| t.name() == "camera");
        if changes.everything() || changes.local.iter().any(camera) {
            return self.clear();
        }
        let reshaped = changes.shaped.iter().flatten().chain(&changes.local).map(|&id| (id, true));
        for (id, reshaped) in reshaped.chain(changes.placement.iter().map(|&id| (id, false))) {
            let own = reshaped && kept.own.remove(&id).is_some();
            if !(kept.placed.remove(&id).is_some() | own) {
                continue;
            }
            let mut above = tree.parent_of(id);
            while let Some(group) = above {
                if !(kept.own.remove(&group).is_some() | kept.placed.remove(&group).is_some()) {
                    break;
                }
                above = tree.parent_of(group);
            }
        }
    }

    pub fn clear(&mut self) {
        *self.0.get_mut() = Kept::default();
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        let kept = self.0.borrow();
        kept.own.len() + kept.placed.len()
    }

    pub fn get(&self, doc: &Store, id: NodeId) -> Option<Rect> {
        // Between a change and the frame that takes it, measure afresh.
        if doc.changes_pending() {
            return Kept::default().own(doc, id);
        }
        self.0.borrow_mut().own(doc, id)
    }
}

impl Kept {
    fn own(&mut self, doc: &Store, id: NodeId) -> Option<Rect> {
        if let Some(&b) = self.own.get(&id) {
            return b;
        }
        let num = |key: &str| doc.resolved(id, key.parse().unwrap())?.as_f64();
        let measured = match doc.tree().ty_of(id)?.name() {
            // The whole ellipse, whatever arc of it shows: its grips are radii.
            "ellipse" => num("radius.rx")
                .zip(num("radius.ry"))
                .map(|(x, y)| Rect::new(-x, -y, x, y)),
            "group" | "use" => num("size.w")
                .zip(num("size.h"))
                .map(|(w, h)| Rect::new(0., 0., w, h)),
            _ => doc.local_bounds(id).map(|b| b.geometry),
        };
        let b = measured.or_else(|| {
            let children = doc.tree().children(id).to_vec();
            children
                .into_iter()
                .filter_map(|child| self.placed(doc, child))
                .reduce(|a, b| a.union(b))
        });
        self.own.insert(id, b);
        b
    }

    fn placed(&mut self, doc: &Store, id: NodeId) -> Option<Rect> {
        if let Some(&b) = self.placed.get(&id) {
            return b;
        }
        let b = self
            .own(doc, id)
            .map(|b| Affine::new(doc.local_affine(id).0).transform_rect_bbox(b));
        self.placed.insert(id, b);
        b
    }
}
