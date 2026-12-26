//! What a selection covers, and how a marquee, a key or a command changes it.
//! Nothing here writes to the document.
use crate::{boxes::Boxes, shapes};
use iron_document::{
    NodeId, RelKind, Store, Tree, composition, contexts,
    contexts::Field,
    expand,
    facet::{Frame, Name},
};
use kurbo::{Affine, BezPath, Point, Rect, Shape};

/// The first artboard on `page` showing the composition `source`.
pub fn artboard(doc: &Store, source: NodeId, page: NodeId) -> Option<NodeId> {
    let tree = doc.tree();
    composition::embeds_in(tree, page)
        .into_iter()
        .find(|&e| composition::embedded(tree, e) == Some(source))
}

/// A composition's space to a page's: the page itself, or as the first
/// artboard on `page` shows it.
pub fn space(doc: &Store, source: NodeId, page: NodeId) -> Option<Affine> {
    if source == page {
        return Some(Affine::IDENTITY);
    }
    Some(Affine::new(doc.world_affine(artboard(doc, source, page)?).0))
}

/// A node's space to a page's.
pub fn placed(doc: &Store, id: NodeId, page: NodeId) -> Option<Affine> {
    let source = composition::composition_of(doc.tree(), id)?;
    Some(space(doc, source, page)? * Affine::new(doc.world_affine(id).0))
}

/// A node's box in its own space. An artboard's is its frame, or its content.
pub fn own(doc: &Store, boxes: &Boxes, id: NodeId) -> Option<Rect> {
    boxes.get(doc, id).or_else(|| {
        let tree = doc.tree();
        let source = composition::embedded(tree, id)?;
        if let Some(f) = tree.get::<Frame>(id) {
            let n = |s: &iron_document::Slot| s.constant().and_then(|v| v.as_f64()).unwrap_or(0.);
            return Some(Rect::new(n(&f.x0), n(&f.y0), n(&f.x1), n(&f.y1)));
        }
        let child = |&c: &NodeId| Some(Affine::new(doc.local_affine(c).0).transform_rect_bbox(boxes.get(doc, c)?));
        tree.children(source).iter().filter_map(child).reduce(|a, b| a.union(b))
    })
}

/// The box around every one of `ids`, in the page's space.
pub fn frame(doc: &Store, boxes: &Boxes, ids: &[NodeId], page: NodeId) -> Option<Rect> {
    ids.iter()
        .filter_map(|&id| Some(placed(doc, id, page)?.transform_rect_bbox(own(doc, boxes, id)?)))
        .reduce(|a, b| a.union(b))
}

/// The nodes' own boxes, turned as they are, then the box around them all.
pub fn outline(doc: &Store, boxes: &Boxes, ids: &[NodeId], page: NodeId) -> BezPath {
    let mut out = BezPath::new();
    for &id in ids {
        if let Some((m, r)) = placed(doc, id, page).zip(own(doc, boxes, id)) {
            out.extend(m * r.to_path(0.1));
        }
    }
    if let Some(r) = frame(doc, boxes, ids, page) {
        out.extend(r.to_path(0.1));
    }
    out
}

/// Whether a press at `at` is inside the selection's box: one node's as it is
/// turned, or the box around several.
pub fn inside(doc: &Store, boxes: &Boxes, ids: &[NodeId], page: NodeId, at: Point) -> bool {
    match ids {
        [] => false,
        &[id] => placed(doc, id, page)
            .zip(own(doc, boxes, id))
            .is_some_and(|(m, r)| m.determinant() != 0. && r.contains(m.inverse() * at)),
        _ => frame(doc, boxes, ids, page).is_some_and(|r| r.contains(at)),
    }
}

fn selectable(doc: &Store, id: NodeId) -> bool {
    let chain = contexts::chain_of(doc.tree(), id);
    !chain.is_empty() && doc.resolver().values(&chain, chain.len() - 1).selectable()
}

/// Selecting whatever a dragged rectangle touches. The boxes are read once,
/// at the press, so a move costs one comparison per node.
pub struct Marquee {
    start: Point,
    at: Point,
    /// Each node's space to the page's, and its box.
    nodes: Vec<(NodeId, Affine, Rect)>,
    /// Kept whatever the rectangle touches (Shift).
    base: Vec<NodeId>,
    /// What Esc puts back.
    pub before: Vec<NodeId>,
}

impl Marquee {
    /// Over the page's top level, or an artboard's content when the press is
    /// on one.
    pub fn begin(
        doc: &Store,
        boxes: &Boxes,
        page: NodeId,
        start: Point,
        before: Vec<NodeId>,
        base: Vec<NodeId>,
    ) -> Self {
        let tree = doc.tree();
        let artboard = shapes::destination(doc, page, start)
            .map(|d| d.parent)
            .filter(|&p| p != page && composition::dims(tree, p).is_some());
        let mut nodes = Vec::new();
        for &id in tree.children(artboard.unwrap_or(page)).iter() {
            if selectable(doc, id)
                && let Some((m, r)) = placed(doc, id, page).zip(own(doc, boxes, id))
                && m.determinant() != 0.
            {
                nodes.push((id, m, r));
            }
        }
        Self {
            start,
            at: start,
            nodes,
            base,
            before,
        }
    }

    pub fn rect(&self) -> Rect {
        Rect::from_points(self.start, self.at)
    }

    pub fn drag(&mut self, at: Point) -> Vec<NodeId> {
        self.at = at;
        let rect = self.rect();
        let touched = self.nodes.iter().filter(|(_, m, r)| touches(*m, *r, rect));
        let mut out = self.base.clone();
        let kept: iron_document::tables::HashSet<_> = out.iter().copied().collect();
        out.extend(touched.map(|n| n.0).filter(|id| !kept.contains(id)));
        out
    }
}

/// Whether a turned box and an upright rectangle overlap: they do unless one
/// of their four edge directions separates them.
fn touches(m: Affine, own: Rect, rect: Rect) -> bool {
    let apart = |a: Rect, b: Rect| a.x1 < b.x0 || b.x1 < a.x0 || a.y1 < b.y0 || b.y1 < a.y0;
    !apart(m.transform_rect_bbox(own), rect) && !apart(m.inverse().transform_rect_bbox(rect), own)
}

/// Those with no selected ancestor, so nothing moves or goes twice.
pub fn outermost(tree: Tree<'_>, ids: &[NodeId]) -> Vec<NodeId> {
    let all: iron_document::tables::HashSet<_> = ids.iter().copied().collect();
    ids.iter()
        .copied()
        .filter(|&id| {
            let mut above = tree.parent_of(id);
            while let Some(p) = above {
                if all.contains(&p) {
                    return false;
                }
                above = tree.parent_of(p);
            }
            true
        })
        .collect()
}

/// Every selectable node beside `id`, or at the top of `page`.
pub fn all(doc: &Store, beside: Option<NodeId>, page: NodeId) -> Vec<NodeId> {
    let tree = doc.tree();
    let parent = beside.and_then(|id| tree.parent_of(id)).unwrap_or(page);
    tree.children(parent).iter().copied().filter(|&id| selectable(doc, id)).collect()
}

/// The next node beside `id`, or the previous one.
pub fn next(doc: &Store, id: NodeId, back: bool) -> Option<NodeId> {
    let beside = all(doc, Some(id), doc.tree().parent_of(id)?);
    let i = beside.iter().position(|&n| n == id)?;
    let n = beside.len();
    Some(beside[if back { i + n - 1 } else { i + 1 } % n])
}

/// What entering a node selects, past anything pressed through.
pub fn within(doc: &Store, id: NodeId) -> Vec<NodeId> {
    let tree = doc.tree();
    let holder = composition::embedded(tree, id)
        .or_else(|| expand::reference_template(tree, id))
        .unwrap_or(id);
    let through = |&n: &NodeId| {
        let chain = contexts::chain_of(tree, n);
        let through = !chain.is_empty() && doc.resolver().values(&chain, chain.len() - 1).is(Field::SELECT, "through");
        if through {
            within(doc, n)
        } else if selectable(doc, n) {
            vec![n]
        } else {
            vec![]
        }
    };
    tree.children(holder).iter().flat_map(through).collect()
}

/// The containers of `ids`, past anything pressed through. What is loose in
/// an artboard on `page` is in the artboard.
pub fn up(doc: &Store, ids: &[NodeId], page: Option<NodeId>) -> Vec<NodeId> {
    let tree = doc.tree();
    let mut out = Vec::new();
    for &id in ids {
        let chain = contexts::chain_of(tree, id);
        let parent = if chain.len() > 1 {
            Some(chain[iron_document::interaction::up(&doc.resolver(), &chain) - 1])
        } else {
            let home = composition::composition_of(tree, id);
            home.zip(page).filter(|(h, p)| h != p).and_then(|(h, p)| artboard(doc, h, p))
        };
        out.extend(parent.filter(|p| !out.contains(p)));
    }
    out
}

/// "rect", or "3 nodes".
fn kinds(tree: Tree<'_>, ids: &[NodeId]) -> String {
    match ids {
        [one] => tree.ty_of(*one).map_or("node".into(), |t| t.name().to_owned()),
        many => format!("{} nodes", many.len()),
    }
}

/// What a step in history says. Timeline pieces are named by the clip or key
/// they stand for.
pub fn label(tree: Tree<'_>, verb: &str, ids: &[NodeId]) -> String {
    let stands_for = |&id: &NodeId| Some(tree.relations_from(id).find(|r| r.rel == RelKind::Projects)?.to);
    let subjects: Vec<_> = ids.iter().filter_map(stands_for).collect();
    let name = |id: NodeId| Some(tree.get::<Name>(id)?.text.constant()?.as_str()?.to_owned());
    let key = |id: NodeId| tree.ty_of(id).is_some_and(|t| t.name() == "key");
    match subjects.as_slice() {
        [] => format!("{verb} {}", kinds(tree, ids)),
        &[one] if key(one) => {
            let clip = tree.parent_of(one).and_then(name).unwrap_or("clip".into());
            format!("{verb} key of {clip}")
        }
        &[one] => format!("{verb} {}", name(one).unwrap_or("clip".into())),
        many if many.iter().all(|&k| key(k)) => format!("{verb} keys"),
        _ => format!("{verb} clips"),
    }
}
