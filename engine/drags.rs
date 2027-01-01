//! Drags a node's context asks for in place of moving it: trimming by an
//! edge, reordering among its container's items, and strokes a code model
//! reads.
use crate::{View, boxes::Boxes, select};
use iron_document::{
    Actor, NodeId, Op, OrderKey, Store, TransactionInput, Value, contexts,
    contexts::Field,
    layout::Preview,
};
use kurbo::{Affine, Point};
use serde_json::json;

fn number(doc: &Store, id: NodeId, key: &str) -> Option<f64> {
    doc.resolved(id, key.parse().unwrap())?.as_f64()
}

/// A node whose left and right edges set its start and length
/// (`affords.grips="ends"`): a clip on the timeline.
pub struct Ends {
    id: NodeId,
    pub left: bool,
    start: Point,
    x: f64,
    w: f64,
}

impl Ends {
    /// The edge of `id` within reach of `at`, a point on the page.
    pub fn hit(doc: &Store, boxes: &Boxes, v: &View, id: NodeId, at: Point) -> Option<Self> {
        let chain = contexts::chain_of(doc.tree(), id);
        let i = chain.len().checked_sub(1)?;
        if !doc.resolver().values(&chain, i).has(Field::GRIPS, "ends") {
            return None;
        }
        let m = v.transform * select::placed(doc, id, v.page)?;
        let r = boxes.get(doc, id)?;
        let p = v.transform * at;
        let near = |x: f64| {
            let (a, b) = (m * Point::new(x, r.y0), m * Point::new(x, r.y1));
            let t = ((p - a).dot(b - a) / (b - a).hypot2().max(1e-9)).clamp(0., 1.);
            a.lerp(b, t).distance(p) <= 7. * v.reach()
        };
        let left = near(r.x0);
        if !left && !near(r.x1) {
            return None;
        }
        Some(Self {
            id,
            left,
            start: at,
            x: number(doc, id, "transform2d.x")?,
            w: number(doc, id, "size.w")?,
        })
    }
    pub fn cursor(&self) -> &'static str {
        if self.left { "trim-start" } else { "trim-end" }
    }
    pub fn begin(&self, doc: &mut Store) {
        doc.begin_gesture(&[self.id]);
    }
    pub fn update(&self, doc: &mut Store, at: Point) {
        let dx = at.x - self.start.x;
        // The edges never cross.
        let w = (self.w + if self.left { -dx } else { dx }).max(4.);
        let x = self.left.then_some(("transform2d.x", self.x + self.w - w));
        for (key, value) in [Some(("size.w", w)), x].into_iter().flatten() {
            if let Err(why) = doc.preview_target(self.id, key.parse().unwrap(), Value::Number(value)) {
                log::info!("{} cannot follow: {why}", self.id);
            }
        }
    }
    pub fn label(&self, doc: &Store) -> String {
        select::label(doc.tree(), "trim", &[self.id])
    }
}

/// An item dragged among its container's others (`affords.drag="sequence"`).
/// The store lays the container out in the order it would land in, with the
/// item floating at the pointer.
pub struct Sequence {
    container: NodeId,
    item: NodeId,
    others: Vec<NodeId>,
    from: usize,
    index: usize,
    start: Point,
    /// Page to the container's space.
    inverse: Affine,
    base: [f64; 2],
    /// The others' middles along the run, and the item's, on the page.
    mids: Vec<f64>,
    center: f64,
    sideways: bool,
}

impl Sequence {
    pub fn begin(doc: &Store, boxes: &Boxes, page: NodeId, id: NodeId, start: Point) -> Option<Self> {
        let tree = doc.tree();
        let chain = contexts::chain_of(tree, id);
        let r = doc.resolver();
        let i = chain.len().checked_sub(1)?;
        if !r.values(&chain, i).is(Field::DRAG, "sequence") {
            return None;
        }
        let c = (0..i).rev().find(|&k| !r.values(&chain, k).is(Field::SELECT, "through"))?;
        let container = chain[c];
        let sideways = r.values(&chain, c).is(Field::NAV, "list-x");
        let items = select::all(doc, Some(id), page);
        let from = items.iter().position(|&n| n == id)?;
        let mid = |n: NodeId| {
            let c = select::frame(doc, boxes, &[n], page)?.center();
            Some(if sideways { c.x } else { c.y })
        };
        let others: Vec<_> = items.into_iter().filter(|&n| n != id).collect();
        Some(Self {
            mids: others.iter().map(|&n| mid(n)).collect::<Option<_>>()?,
            center: mid(id)?,
            container,
            item: id,
            others,
            from,
            index: from,
            start,
            inverse: select::placed(doc, container, page)?.inverse(),
            base: [
                number(doc, id, "transform2d.x").unwrap_or(0.),
                number(doc, id, "transform2d.y").unwrap_or(0.),
            ],
            sideways,
        })
    }
    pub fn update(&mut self, doc: &mut Store, at: Point) {
        let d = at - self.start;
        let along = self.center + if self.sideways { d.x } else { d.y };
        self.index = self.mids.iter().filter(|&&m| m < along).count();
        let mut order = self.others.clone();
        order.insert(self.index, self.item);
        let by = self.inverse * at - self.inverse * self.start;
        doc.set_layout_preview(Some(Preview {
            container: self.container,
            order,
            floating: Some((self.item, [self.base[0] + by.x, self.base[1] + by.y])),
        }));
    }
    /// The step that keeps the new place. None when it is where it was.
    pub fn finish(self, doc: &mut Store, cancel: bool) -> Option<TransactionInput> {
        doc.set_layout_preview(None);
        if cancel || self.index == self.from {
            return None;
        }
        let tree = doc.tree();
        let order = |n: &NodeId| tree.live(*n).map(|n| n.order.clone());
        let before = self.index.checked_sub(1).and_then(|i| order(&self.others[i]));
        let after = self.others.get(self.index).and_then(order);
        let order = OrderKey::between(before.as_ref(), after.as_ref()).ok()?;
        Some(TransactionInput {
            label: select::label(tree, "reorder", &[self.item]),
            actor: Actor::Human,
            ts: 0,
            idempotency_key: None,
            ops: vec![Op::Reorder { id: self.item, order }],
            exact: false,
        })
    }
}

/// A stroke over a code model's scene item whose drag names an action. Each
/// move sends its new point, and the release the whole path.
pub struct Stroke {
    model: NodeId,
    action: String,
    /// The key the program gave the item, fixed however often it redraws.
    key: String,
    points: Vec<[f64; 2]>,
}

impl Stroke {
    /// The model, the action and the key a drag of `hit` would call.
    pub fn of(doc: &Store, hit: NodeId) -> Option<(NodeId, String, String)> {
        let tree = doc.tree();
        let chain = contexts::chain_of(tree, hit);
        let item = |n: NodeId| doc.resolved(n, "item.value".parse().unwrap());
        // A part whose drag writes its own overrides moves instead.
        let writes = |&n: &NodeId| item(n).is_some_and(|v| v.field("drag").and_then(|d| d.field("input")).is_some());
        if chain.iter().any(writes) {
            return None;
        }
        chain.iter().rev().find_map(|&n| {
            let value = item(n)?;
            let action = value.field("drag")?.field("action")?.as_str()?.to_owned();
            let key = value.field("key").and_then(Value::as_str).unwrap_or_default().to_owned();
            let scene = tree.parent_of(n)?;
            Some((iron_document::handle::model_of_scene(tree, doc.reactive(), scene)?, action, key))
        })
    }
    pub fn begin(doc: &mut Store, hit: NodeId, at: Point, mods: u8) -> Option<Self> {
        let (model, action, key) = Self::of(doc, hit)?;
        let stroke = Self {
            model,
            action,
            key,
            points: vec![place(at)],
        };
        stroke.call(doc, "move", &stroke.points, mods);
        Some(stroke)
    }
    pub fn update(&mut self, doc: &mut Store, at: Point, mods: u8) {
        let p = place(at);
        if self.points.last() != Some(&p) {
            self.points.push(p);
            self.call(doc, "move", &[p], mods);
        }
    }
    /// Esc sends `cancel` as a preview, so the model drops what it held.
    pub fn finish(self, doc: &mut Store, cancel: bool, mods: u8) {
        self.call(doc, if cancel { "cancel" } else { "end" }, &self.points, mods);
    }
    fn call(&self, doc: &mut Store, phase: &str, points: &[[f64; 2]], mods: u8) {
        let args = args(phase, &self.key, self.points[0], points, mods);
        if let Err(why) = doc.call_action(self.model, &self.action, args) {
            log::warn!("stroke on {}: {why}", self.model);
        }
    }
}

/// Page px to a hundredth.
fn place(p: Point) -> [f64; 2] {
    [p.x, p.y].map(|v| (v * 100.).round() / 100.)
}

fn args(phase: &str, key: &str, start: [f64; 2], points: &[[f64; 2]], mods: u8) -> serde_json::Value {
    let current = points.last().copied().unwrap_or(start);
    let delta = [0, 1].map(|i| ((current[i] - start[i]) * 100.).round() / 100.);
    json!({"phase":phase,"points":points,"shift":mods & 1 != 0,"alt":mods & 4 != 0,"meta":mods & 8 != 0,
        "key":key,"start":start,"current":current,"delta":delta})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_stroke_reports_its_key_start_current_and_delta() {
        let (key, start) = ("cell 3/b", [10.25, 20.]);
        let a = args("move", key, start, &[[15.35, 18.9]], 1);
        assert_eq!(
            a,
            json!({"phase":"move","points":[[15.35,18.9]],"shift":true,"alt":false,"meta":false,
                "key":key,"start":start,"current":[15.35,18.9],"delta":[5.1,-1.1]})
        );
        let path = [start, [12., 21.], [30., 25.5]];
        let a = args("end", key, start, &path, 0);
        assert_eq!((&a["points"], &a["delta"]), (&json!(path), &json!([19.75, 5.5])));
    }
}

/// Whether no drag moves `hit`: a repeat's copy that its list places and that
/// answers no stroke, such as a code model's label. What is drawn in a placed component goes with that, so it takes the press for it.
pub fn fixed(doc: &Store, hit: NodeId) -> bool {
    hit.repeat_item().is_some()
        && !hit.path().first().is_some_and(|&n| doc.tree().ty_of(n).is_some_and(|t| t.name() == "use"))
        && ["transform2d.x", "transform2d.y"].iter().all(|p| doc.handle(hit, p.parse().unwrap()).is_locked())
        && doc.listens_for(hit, "drag").is_none()
        && Stroke::of(doc, hit).is_none()
}
