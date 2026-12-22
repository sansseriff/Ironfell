//! A crop session owns one document gesture across pointer drags and wheel zooms.
use crate::{View, tools::Overlay};
use iron_document::{Actor, GestureId, NodeId, Store, Value};
use kurbo::{Affine, Point, Rect, Shape, Size};

pub struct Crop {
    id: NodeId,
    gesture: GestureId,
    full: Size,
    drag: Option<Drag>,
}

struct Drag {
    pose: Pose,
    start: Point,
    edges: (i8, i8),
}

struct Pose {
    world: Affine,
    local: Affine,
    size: Size,
    frame: Rect,
}

fn number(doc: &Store, id: NodeId, key: &str) -> Option<f64> {
    doc.resolved(id, key.parse().unwrap())?
        .as_f64()
        .filter(|n| n.is_finite())
}

impl Pose {
    fn read(doc: &Store, id: NodeId, full: Size) -> Option<Self> {
        let get = |key| number(doc, id, key);
        let world = Affine::new(doc.world_affine(id).0);
        let local = Affine::new(doc.local_affine(id).0);
        let size = Size::new(get("size.w")?, get("size.h")?);
        let frame = Rect::new(
            get("frame.x0").unwrap_or(0.),
            get("frame.y0").unwrap_or(0.),
            get("frame.x1").unwrap_or(full.width),
            get("frame.y1").unwrap_or(full.height),
        );
        (world.inverse().is_finite()
            && size.width > 0.
            && size.height > 0.
            && frame.width() >= 1.
            && frame.height() >= 1.
            && frame.intersect(full.to_rect()) == frame)
            .then_some(Self {
                world,
                local,
                size,
                frame,
            })
    }
}

impl Crop {
    pub fn begin(doc: &mut Store, id: NodeId) -> Option<Self> {
        if doc.tree().ty_of(id)?.name() != "raster"
            || !matches!(doc.resolved(id, "raster.values".parse().unwrap())?, Value::Asset(_))
        {
            return None;
        }
        let full = Size::new(number(doc, id, "raster.cols")?, number(doc, id, "raster.rows")?);
        Pose::read(doc, id, full)?;
        Some(Self {
            id,
            gesture: doc.begin_gesture(&[id]),
            full,
            drag: None,
        })
    }

    pub fn id(&self) -> NodeId {
        self.id
    }

    fn pose(&self, doc: &Store) -> Option<Pose> {
        (doc.active_gesture() == Some(self.gesture)).then_some(())?;
        Pose::read(doc, self.id, self.full)
    }

    pub fn overlay(&self, doc: &Store, v: &View) -> Overlay {
        let mut o = Overlay::default();
        let Some(p) = self.pose(doc) else { return o };
        let m = v.transform * p.world * Affine::scale_non_uniform(p.size.width, p.size.height);
        o.outline = m * Rect::new(0., 0., 1., 1.).to_path(0.1);
        for t in [1. / 3., 2. / 3.] {
            o.outline.move_to(m * Point::new(t, 0.));
            o.outline.line_to(m * Point::new(t, 1.));
            o.outline.move_to(m * Point::new(0., t));
            o.outline.line_to(m * Point::new(1., t));
        }
        for t in [0., 0.5, 1.] {
            o.anchors.push(m * Point::new(t, 0.));
            o.anchors.push(m * Point::new(t, 1.));
        }
        o.anchors.push(m * Point::new(0., 0.5));
        o.anchors.push(m * Point::new(1., 0.5));
        o
    }

    pub fn press(&mut self, doc: &Store, at: Point, v: &View) -> bool {
        self.release();
        let Some(pose) = self.pose(doc) else { return false };
        let start = pose.world.inverse() * at;
        // The inverse's row norms convert screen reach to local edge distances.
        let [a, b, c, d, _, _] = (v.transform * pose.world).inverse().as_coeffs();
        let edge = |x: f64, length: f64, scale: f64| {
            let reach = 7. * v.reach() * scale;
            if x < -reach || x > length + reach {
                return None;
            }
            let band = reach.min(length * 0.3);
            Some(if x <= band {
                -1
            } else if x >= length - band {
                1
            } else {
                0
            })
        };
        let Some(x) = edge(start.x, pose.size.width, a.hypot(c)) else {
            return false;
        };
        let Some(y) = edge(start.y, pose.size.height, b.hypot(d)) else {
            return false;
        };
        self.drag = Some(Drag {
            pose,
            start,
            edges: (x, y),
        });
        true
    }

    pub fn motion(&mut self, doc: &mut Store, at: Point) {
        let Some(drag) = &self.drag else { return };
        let p = &drag.pose;
        let delta = p.world.inverse() * at - drag.start;
        let f = p.frame;
        let sx = p.size.width / f.width();
        let sy = p.size.height / f.height();
        let adjust = |lo: f64, hi: f64, limit: f64, edge, delta: f64| match edge {
            -1 => ((lo + delta).clamp(0., hi - 1.), hi),
            1 => (lo, (hi + delta).clamp(lo + 1., limit)),
            _ if drag.edges == (0, 0) => {
                let shift = (-delta).clamp(-lo, limit - hi);
                (lo + shift, hi + shift)
            }
            _ => (lo, hi),
        };
        let (x0, x1) = adjust(f.x0, f.x1, self.full.width, drag.edges.0, delta.x / sx);
        let (y0, y1) = adjust(f.y0, f.y1, self.full.height, drag.edges.1, delta.y / sy);
        let frame = Rect::new(x0, y0, x1, y1);
        let (origin, size) = if drag.edges == (0, 0) {
            (Point::ORIGIN, p.size)
        } else {
            (
                Point::new((x0 - f.x0) * sx, (y0 - f.y0) * sy),
                Size::new(frame.width() * sx, frame.height() * sy),
            )
        };
        self.preview(doc, frame, p.local * origin, size);
    }

    pub fn zoom(&mut self, doc: &mut Store, at: Point, dy: f64) {
        if self.drag.is_some() || !dy.is_finite() {
            return;
        }
        let Some(p) = self.pose(doc) else { return };
        let q = p.world.inverse() * at;
        let f = p.frame;
        let scale = (dy * 0.002).exp().clamp(
            1. / f.width().min(f.height()),
            (self.full.width / f.width()).min(self.full.height / f.height()),
        );
        let axis = |lo: f64, len: f64, limit: f64, t: f64| {
            let span = (len * scale).clamp(1., limit);
            let start = (lo + t.clamp(0., 1.) * (len - span)).clamp(0., limit - span);
            (start, (start + span).min(limit))
        };
        let (x0, x1) = axis(f.x0, f.width(), self.full.width, q.x / p.size.width);
        let (y0, y1) = axis(f.y0, f.height(), self.full.height, q.y / p.size.height);
        self.preview(doc, Rect::new(x0, y0, x1, y1), p.local * Point::ORIGIN, p.size);
    }

    fn preview(&self, doc: &mut Store, f: Rect, origin: Point, size: Size) {
        if doc.active_gesture() != Some(self.gesture) {
            return;
        }
        // Returning to the original full image must not create an optional facet.
        let implicit = f == self.full.to_rect() && doc.tree().leaf(self.id, "frame.x0".parse().unwrap()).is_none();
        for (key, value) in [
            ("frame.x0", f.x0),
            ("frame.y0", f.y0),
            ("frame.x1", f.x1),
            ("frame.y1", f.y1),
            ("size.w", size.width),
            ("size.h", size.height),
            ("transform2d.x", origin.x),
            ("transform2d.y", origin.y),
        ] {
            if implicit && key.starts_with("frame.") {
                if number(doc, self.id, key).is_some() {
                    doc.unpreview(self.id, key.parse().unwrap());
                }
                continue;
            }
            if number(doc, self.id, key).is_some_and(|n| (n - value).abs() < 1e-9) {
                continue;
            }
            if !value.is_finite()
                || doc
                    .preview_target(self.id, key.parse().unwrap(), Value::Number(value))
                    .is_err()
            {
                doc.cancel_gesture();
                return;
            }
        }
    }

    pub fn release(&mut self) {
        self.drag = None;
    }

    pub fn finish(self, doc: &mut Store, cancel: bool, now: u64) {
        if doc.active_gesture() != Some(self.gesture) {
            return;
        }
        if cancel {
            doc.cancel_gesture();
        } else if let Some(Err(e)) = doc.commit_gesture("crop", Actor::Human, now) {
            log::warn!("Cannot commit crop: {e:?}");
        }
    }
}
