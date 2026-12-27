//! Large groups that move. Their shapes keep the page positions they were
//! projected at, and one matrix carries the group from there to where it is
//! now, so a frame of a drag or an animation costs the same for ten shapes as
//! for a hundred thousand.
use crate::projection::Item;
use iron_document::{NodeId, Store};
use kurbo::{Affine, Rect};
use std::ops::Range;

/// Smaller groups move by placing their shapes again, which keeps the page in
/// fewer draws.
pub const LARGE: usize = 64;

pub struct Motion {
    /// The group's items. An instanced group has a motion per occurrence.
    pub range: Range<usize>,
    /// From the page the items were projected on to the page now. It includes
    /// the motion of any group around this one.
    pub m: Affine,
    pub path: Vec<NodeId>,
    rest: Affine,
    /// What the items cover, where they were projected.
    pub bounds: Rect,
}

fn stretch(m: Affine) -> f64 {
    m.determinant().abs().sqrt()
}

impl Motion {
    /// The first of `items` is one that no group inside this one carries: it
    /// stands where the motion `around` the group, as last drawn, carries it.
    /// None when the group cannot move as one piece: something outside it
    /// clips or blurs it, or a 3D view inside is drawn for its exact size.
    pub fn begin<'a>(
        doc: &Store,
        id: NodeId,
        range: Range<usize>,
        items: impl Iterator<Item = &'a Item>,
        around: impl Fn(&[NodeId]) -> Affine,
    ) -> Option<Self> {
        let mut items = items.peekable();
        let first = items.peek()?;
        let (depth, rest, clips) = first.ancestor(id)?;
        let path = first.ancestors()[..=depth].to_vec();
        let m = around(&path[..depth]);
        let blurred = |&id: &NodeId| {
            doc.resolved(id, "blur.radius".parse().unwrap())
                .and_then(|v| v.as_f64())
                .is_some_and(|r| r > 0.)
        };
        if clips > 0 || path[..depth].iter().any(blurred) {
            return None;
        }
        let mut bounds: Option<Rect> = None;
        for item in items {
            if item.embed {
                return None;
            }
            if !item.hidden {
                let r = item.covers();
                bounds = Some(bounds.map_or(r, |b| b.union(r)));
            }
        }
        Some(Self {
            range,
            m,
            path,
            rest,
            bounds: bounds.unwrap_or_default(),
        })
    }

    /// Follow the document. None when the group has no placement, or is so
    /// much larger or smaller that its shapes should be projected again.
    pub fn follow(&mut self, doc: &Store) -> Option<()> {
        let local = |m: Affine, &id: &NodeId| m * Affine::new(doc.local_affine(id).0);
        let world = self.path.iter().fold(Affine::IDENTITY, local);
        let m = world * self.rest.inverse();
        self.m = m;
        (m.is_finite() && (1. / 16. ..=16.).contains(&stretch(m))).then_some(())
    }

    pub fn is(&self, id: NodeId, range: &Range<usize>) -> bool {
        self.path.last() == Some(&id) && self.range == *range
    }
    pub fn covers(&self) -> Rect {
        self.m.transform_rect_bbox(self.bounds)
    }
}

/// The innermost motion an item is in: of two groups with the same shapes, the
/// one inside the other.
pub fn of(motions: &[Motion], item: usize) -> Option<usize> {
    let inside = motions.iter().enumerate().filter(|(_, m)| m.range.contains(&item));
    inside.max_by_key(|(_, m)| m.path.len()).map(|(i, _)| i)
}
