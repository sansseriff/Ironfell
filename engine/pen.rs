//! Editable point paths. Only the target survives between clicks, so undo
//! and other document edits always feed the next hit test.
use iron_document::{
    Actor, LeafStruct, NodeId, Op, OrderKey, Slot, Store, TransactionInput, TypeId, Value, contour, facet,
    shape::Anchor,
};
use kurbo::{Affine, CubicBez, ParamCurve, ParamCurveNearest, Point, Vec2};

#[derive(Default)]
pub struct Pen {
    pub path: Option<NodeId>,
}

fn editable(doc: &Store, id: NodeId) -> bool {
    let tree = doc.tree();
    !id.is_expanded()
        && tree.live(id).is_some_and(|n| n.ty.name() == "path")
        && !contour::bound(tree, id)
        && contour::packed(tree, id).is_none()
        && tree
            .children(id)
            .iter()
            .any(|&c| tree.live(c).is_some_and(|n| n.ty.name() == "contour"))
}

fn after_last(doc: &Store, parent: NodeId) -> OrderKey {
    let tree = doc.tree();
    tree.children(parent)
        .last()
        .and_then(|&id| tree.order_of(id))
        .map_or_else(OrderKey::first, OrderKey::after)
}

fn set(id: NodeId, leaf: &str, value: Value) -> Op {
    Op::Set {
        id,
        path: leaf.parse().expect("declared leaf"),
        slot: Slot::Const(value),
    }
}

fn commit(doc: &mut Store, label: &str, ops: Vec<Op>, now: u64) -> Result<(), String> {
    doc.apply(TransactionInput {
        label: label.into(),
        actor: Actor::Human,
        ts: now,
        ops,
        exact: false,
        idempotency_key: None,
    })
    .map(|_| ())
    .map_err(|errors| errors.iter().map(ToString::to_string).collect::<Vec<_>>().join("; "))
}

impl Pen {
    pub fn edit(&mut self, doc: &Store, id: NodeId) {
        self.path = editable(doc, id).then_some(id);
    }

    pub fn cursor(&self, doc: &Store, screen: Affine, at: Point, radius: f64) -> &'static str {
        let Some(id) = self.path.filter(|&n| editable(doc, n)) else {
            return "pen";
        };
        let m = screen * Affine::new(doc.world_affine(id).0);
        let contours = contour::contours(doc, id);
        for c in &contours {
            for (i, (_, a)) in c.points.iter().enumerate() {
                if (m * a.at).distance(at) <= radius {
                    return if i == 0 && !c.closed && c.points.len() >= 2 {
                        "pen-close"
                    } else {
                        "pen-remove"
                    };
                }
            }
        }
        if nearest(&contours, m, at, radius).is_some() {
            "pen-add"
        } else {
            "pen"
        }
    }
    pub fn anchors(&self, doc: &Store) -> Vec<Point> {
        let Some(id) = self.path.filter(|&id| editable(doc, id)) else {
            return vec![];
        };
        let transform = Affine::new(doc.local_affine(id).0);
        contour::contours(doc, id)
            .into_iter()
            .flat_map(|c| c.points)
            .map(|(_, a)| transform * a.at)
            .collect()
    }

    /// Press position, outgoing handle vector and hit radius are parent-local.
    /// Returns the affected path even when closing ends the gesture.
    pub fn click(
        &mut self,
        doc: &mut Store,
        parent: NodeId,
        at: Point,
        handle: Vec2,
        radius: f64,
        now: u64,
    ) -> Result<NodeId, String> {
        if let Some(path) = self
            .path
            .filter(|&id| editable(doc, id) && doc.tree().parent_of(id) == Some(parent))
        {
            let transform = Affine::new(doc.local_affine(path).0);
            let inv = transform.inverse();
            if !inv.is_finite() {
                return Err("Cannot edit a collapsed path".into());
            }
            let out = inv * (at + handle) - inv * at;
            let contours = contour::contours(doc, path);
            let drawing = contours.last().filter(|c| !c.closed);
            if let Some(c) = drawing
                && c.points.len() >= 2
                && (transform * c.points[0].1.at).distance(at) <= radius
            {
                let first = c.points[0].0;
                let mut ops = vec![set(c.id, "contour.closed", Value::Bool(true))];
                if out != Vec2::ZERO {
                    ops.extend([
                        set(first, "handles.ix", Value::Number(-out.x)),
                        set(first, "handles.iy", Value::Number(-out.y)),
                        set(first, "handles.ox", Value::Number(out.x)),
                        set(first, "handles.oy", Value::Number(out.y)),
                    ]);
                }
                commit(doc, "close path", ops, now)?;
                self.path = None;
                return Ok(path);
            }
            for c in &contours {
                if let Some(&(id, _)) = c.points.iter().find(|(_, a)| (transform * a.at).distance(at) <= radius) {
                    if c.points.len() > 2 {
                        commit(doc, "delete point", vec![Op::Delete { id }], now)?;
                    }
                    return Ok(path);
                }
            }
            if let Some(ops) = split(doc, &contours, transform, at, radius)? {
                commit(doc, "add point", ops, now)?;
                return Ok(path);
            }
            if let Some(c) = drawing {
                let anchor = Anchor {
                    at: inv * at,
                    inn: -out,
                    out,
                };
                let op = contour::point_op(doc.tree().next_id(), c.id, after_last(doc, c.id), &anchor);
                commit(doc, "add point", vec![op], now)?;
                return Ok(path);
            }
        }

        let mut ids = doc.tree().next_ids(3).into_iter();
        let id = ids.next().unwrap();
        let num = |v| Slot::Const(Value::Number(v));
        let transform = facet::Transform2d {
            x: num(at.x),
            y: num(at.y),
            ..Default::default()
        };
        let stroke = facet::Stroke {
            width: num(2.),
            ..Default::default()
        };
        let name = facet::Name {
            text: Slot::Const(Value::Str("path".into())),
            ..Default::default()
        };
        let mut ops = vec![Op::Create {
            id,
            parent: Some(parent),
            ty: TypeId::lookup("path").unwrap(),
            order: after_last(doc, parent),
            facets: vec![
                transform.wrap(),
                facet::PathShape::default().wrap(),
                stroke.wrap(),
                name.wrap(),
            ],
        }];
        let first = Anchor {
            at: Point::ZERO,
            inn: -handle,
            out: handle,
        };
        ops.extend(contour::contour_ops(id, OrderKey::first(), &[first], false, &mut ids));
        commit(doc, "draw path", ops, now)?;
        self.path = Some(id);
        Ok(id)
    }
}

/// The segment nearest `at`, within `radius` once `transform` has placed it.
pub fn nearest(
    contours: &[contour::Contour],
    transform: Affine,
    at: Point,
    radius: f64,
) -> Option<(&contour::Contour, usize, usize, CubicBez, f64)> {
    let mut best = None;
    let mut limit = radius * radius;
    for c in contours {
        let p = &c.points;
        let ends = (1..p.len()).chain(contour::draws_closed(c).then_some(0));
        for (i, j) in ends.enumerate() {
            let (_, a) = p[i];
            let (_, b) = p[j];
            let curve = CubicBez::new(a.at, a.at + a.out, b.at + b.inn, b.at);
            let near = (transform * curve).nearest(at, 1e-9);
            if near.distance_sq <= limit {
                limit = near.distance_sq;
                best = Some((c, i, j, curve, near.t));
            }
        }
    }
    best
}

// Find the nearest segment in parent space, then split in path space.
// The parameter survives the affine transform, including nonuniform scale.
fn split(
    doc: &Store,
    contours: &[contour::Contour],
    transform: Affine,
    at: Point,
    radius: f64,
) -> Result<Option<Vec<Op>>, String> {
    let best = nearest(contours, transform, at, radius);
    let Some((c, i, j, curve, t)) = best else {
        return Ok(None);
    };
    let (left, a) = c.points[i];
    let (right, b) = c.points[j];
    let tree = doc.tree();
    let order = if j == 0 {
        after_last(doc, c.id)
    } else {
        OrderKey::between(tree.order_of(left), tree.order_of(right)).map_err(|e| e.to_string())?
    };
    let mut ops = vec![];
    let anchor = if a.out == Vec2::ZERO && b.inn == Vec2::ZERO {
        Anchor {
            at: curve.eval(t),
            inn: Vec2::ZERO,
            out: Vec2::ZERO,
        }
    } else {
        let l = curve.subsegment(0.0..t);
        let r = curve.subsegment(t..1.0);
        let out = l.p1 - l.p0;
        let inn = r.p2 - r.p3;
        ops.extend([
            set(left, "handles.ox", Value::Number(out.x)),
            set(left, "handles.oy", Value::Number(out.y)),
            set(right, "handles.ix", Value::Number(inn.x)),
            set(right, "handles.iy", Value::Number(inn.y)),
        ]);
        Anchor {
            at: l.p3,
            inn: l.p2 - l.p3,
            out: r.p1 - r.p0,
        }
    };
    ops.push(contour::point_op(tree.next_id(), c.id, order, &anchor));
    Ok(Some(ops))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene() -> (Store, NodeId, Pen) {
        let mut doc = Store::new();
        let id = doc.authored().next_id();
        let page = Op::Create {
            id,
            parent: None,
            order: OrderKey::first(),
            ty: TypeId::lookup("composition").unwrap(),
            facets: vec![facet::Name::default().wrap(), facet::Composition::default().wrap()],
        };
        commit(&mut doc, "page", vec![page], 0).unwrap();
        (doc, id, Pen::default())
    }

    #[test]
    fn split_preserves_cubic_and_undo_restores_both_handles() {
        let (mut doc, page, mut pen) = scene();
        let start = Point::new(20., 50.);
        let end = Point::new(120., 50.);
        let handle = Vec2::new(0., 80.);
        let path = pen.click(&mut doc, page, start, handle, 2., 1).unwrap();
        pen.click(&mut doc, page, end, -handle, 2., 2).unwrap();
        assert_eq!(pen.anchors(&doc), [start, end]);
        let before = contour::contours(&doc, path);
        let original = CubicBez::new(start, start + handle, end + handle, end);
        pen.click(&mut doc, page, original.eval(0.5), Vec2::ZERO, 2., 3)
            .unwrap();
        let split = contour::contours(&doc, path);
        let points = &split[0].points;
        assert_eq!(points.len(), 3);
        for (i, pair) in points.windows(2).enumerate() {
            let (a, b) = (pair[0].1, pair[1].1);
            let curve = CubicBez::new(a.at, a.at + a.out, b.at + b.inn, b.at);
            for t in [0., 0.25, 0.5, 0.75, 1.] {
                let at = start + curve.eval(t).to_vec2();
                assert!(at.distance(original.eval((i as f64 + t) / 2.)) < 0.01);
            }
        }
        doc.undo(4).unwrap().unwrap();
        assert_eq!(contour::contours(&doc, path), before);
    }

    #[test]
    fn edit_closed_path_across_seam_and_remove_anchor() {
        let (mut doc, page, mut pen) = scene();
        let a = Point::new(10., 20.);
        let b = Point::new(110., 20.);
        let c = Point::new(110., 120.);
        let path = pen.click(&mut doc, page, a, Vec2::ZERO, 2., 1).unwrap();
        for (now, at) in [(2, b), (3, c), (4, a)] {
            assert_eq!(pen.click(&mut doc, page, at, Vec2::ZERO, 2., now).unwrap(), path);
        }
        assert_eq!(pen.path, None);
        assert!(contour::contours(&doc, path)[0].closed);
        pen.edit(&doc, path);
        let mid = a.midpoint(c);
        pen.click(&mut doc, page, mid, Vec2::ZERO, 2., 5).unwrap();
        let points = pen.anchors(&doc);
        assert_eq!(&points[..3], &[a, b, c]);
        assert!(points[3].distance(mid) < 0.01);
        pen.click(&mut doc, page, mid, Vec2::ZERO, 2., 6).unwrap();
        assert_eq!(pen.anchors(&doc), [a, b, c]);
        doc.undo(7).unwrap().unwrap();
        assert_eq!(pen.anchors(&doc), points);
    }

    #[test]
    fn undo_creation_then_click_starts_fresh() {
        let (mut doc, page, mut pen) = scene();
        pen.click(&mut doc, page, Point::ZERO, Vec2::ZERO, 2., 1).unwrap();
        doc.undo(2).unwrap().unwrap();
        assert!(pen.anchors(&doc).is_empty());
        let at = Point::new(80., 90.);
        let path = pen.click(&mut doc, page, at, Vec2::ZERO, 2., 3).unwrap();
        assert_eq!(pen.path, Some(path));
        assert_eq!(pen.anchors(&doc), [at]);
        pen.edit(&doc, page);
        assert_eq!(pen.path, None);
    }
}
