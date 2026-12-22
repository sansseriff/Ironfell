//! Transient creation state. Geometry enters the document only on release.
use crate::{
    View,
    pen::Pen,
    shapes::{self, Destination},
};
use iron_document::{NodeId, Store};
use kurbo::{Affine, BezPath, Ellipse, Point, Shape, Vec2};

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Tool {
    #[default]
    Select,
    Rect,
    Ellipse,
    Pen,
    Text,
}

impl Tool {
    pub fn name(self) -> &'static str {
        match self {
            Self::Select => "select",
            Self::Rect => "rect",
            Self::Ellipse => "ellipse",
            Self::Pen => "pen",
            Self::Text => "text",
        }
    }
}

#[derive(Default)]
pub struct Drawing {
    pub tool: Tool,
    pub pen: Pen,
    pub destination: Option<(String, Destination)>,
}

#[derive(Clone, PartialEq, Default)]
pub struct Overlay {
    pub outline: BezPath,
    pub anchors: Vec<Point>,
    pub radii: Vec<Point>,
    /// Selected characters, tinted.
    pub highlight: BezPath,
    pub caret: Option<kurbo::Line>,
    /// Drawn with the selection's boxes, not in place of them.
    pub marquee: Option<kurbo::Rect>,
}

pub struct Press {
    pub dest: Destination,
    pub start: Point,
    pub screen: Point,
    pub radius: f64,
}

impl Drawing {
    pub fn press(&mut self, doc: &Store, v: &View, page: Point, screen: Point) -> Option<Press> {
        let dest = match &self.destination {
            Some((panel, d)) if panel == &v.id && self.pen.path.is_some_and(|id| doc.tree().is_live(id)) => *d,
            _ => {
                let mut d = shapes::destination(doc, v.page, page)?;
                let grid = iron_document::contexts::Field::GRID;
                if v.policy.source(grid).is_some() {
                    d.grid = v
                        .policy
                        .get(grid)
                        .parse()
                        .ok()
                        .filter(|g: &f64| *g > 0. && g.is_finite());
                }
                self.destination = Some((v.id.clone(), d));
                d
            }
        };
        let scale = (v.transform * dest.local.inverse()).determinant().abs().sqrt();
        Some(Press {
            dest,
            start: page,
            screen,
            radius: 6. * v.reach() / scale.max(1e-6),
        })
    }

    pub fn release(
        &mut self,
        doc: &mut Store,
        press: Press,
        at: Point,
        mods: u8,
        clicked: bool,
        now: u64,
    ) -> Result<NodeId, String> {
        let d = press.dest;
        if self.tool == Tool::Pen {
            let pos = d.snap(press.start, mods);
            let handle = if clicked {
                Vec2::ZERO
            } else {
                d.local * at - d.local * press.start
            };
            self.pen.click(doc, d.parent, pos, handle, press.radius, now)
        } else if self.tool == Tool::Text {
            let rect = (!clicked).then(|| d.rect(press.start, at, mods, false));
            d.create_text(doc, d.snap(press.start, mods), rect, now)
        } else {
            d.create(doc, self.tool.name(), d.rect(press.start, at, mods, clicked), now)
        }
    }

    pub fn preview(&self, doc: &Store, v: &View, press: Option<&Press>, at: Point, mods: u8) -> Option<Overlay> {
        let (panel, d) = self.destination.as_ref()?;
        if panel != &v.id {
            return None;
        }
        let m = v.transform * d.local.inverse();
        let mut overlay = Overlay::default();
        if self.tool != Tool::Pen {
            let rect = d.rect(press?.start, at, mods, false);
            overlay.outline = m * if self.tool != Tool::Ellipse {
                rect.to_path(0.1)
            } else {
                Ellipse::from_rect(rect).to_path(0.1)
            };
        } else {
            let anchors = self.pen.anchors(doc);
            overlay.anchors.extend(anchors.iter().map(|p| m * *p));
            let pos = d.snap(press.map_or(at, |p| p.start), mods);
            let handle = press.map_or(Vec2::ZERO, |p| d.local * at - d.local * p.start);
            if let Some(id) = self.pen.path.filter(|id| doc.tree().is_live(*id))
                && let Some(c) = iron_document::contour::contours(doc, id).last()
                && !c.closed
                && let Some((_, a)) = c.points.last()
            {
                let local = m * Affine::new(doc.local_affine(id).0);
                overlay.outline.move_to(local * a.at);
                overlay
                    .outline
                    .curve_to(local * (a.at + a.out), m * (pos - handle), m * pos);
            }
            if press.is_some() {
                overlay.outline.move_to(m * (pos - handle));
                overlay.outline.line_to(m * (pos + handle));
                overlay
                    .anchors
                    .extend([m * pos, m * (pos + handle), m * (pos - handle)]);
            }
        }
        Some(overlay)
    }
}

/// Edit points in path coordinates, independent of camera and embed scale.
pub struct Points {
    pub panel: String,
    pub path: NodeId,
    pub into_page: Affine,
}

pub struct Grip {
    point: NodeId,
    gesture: Option<iron_document::GestureId>,
    fields: [&'static str; 2],
    inverse: Affine,
    offset: Vec2,
    opposite: Option<([&'static str; 2], Option<f64>)>,
}

impl Points {
    pub fn overlay(&self, doc: &Store, v: &View, hit: Option<Point>) -> (Overlay, Option<Grip>) {
        let mut o = Overlay::default();
        let mut grip = None;
        let world = self.into_page.inverse() * Affine::new(doc.world_affine(self.path).0);
        let m = v.transform * world;
        for (id, a) in iron_document::contour::contours(doc, self.path)
            .into_iter()
            .flat_map(|c| c.points)
        {
            let inn = ["handles.ix", "handles.iy"];
            let out = ["handles.ox", "handles.oy"];
            for (p, fields, opposite) in [
                (a.at, ["transform2d.x", "transform2d.y"], None),
                (a.at + a.inn, inn, Some(out)),
                (a.at + a.out, out, Some(inn)),
            ] {
                if opposite.is_some() {
                    if p == a.at {
                        continue;
                    }
                    o.outline.move_to(m * a.at);
                    o.outline.line_to(m * p);
                }
                o.anchors.push(m * p);
                if let Some(q) = hit
                    && (m * p).distance(v.transform * q) < 7. * v.reach()
                {
                    let start = if opposite.is_some() { (p - a.at).to_point() } else { p };
                    grip = Some(Grip {
                        point: id,
                        gesture: None,
                        fields,
                        inverse: world.inverse(),
                        offset: start - world.inverse() * q,
                        opposite: opposite.and_then(|keys| {
                            if (a.inn + a.out).hypot() < 1e-6 {
                                return Some((keys, None));
                            }
                            let other = if keys == inn { a.inn } else { a.out };
                            let dot = a.inn.dot(a.out);
                            (dot < 0. && a.inn.cross(a.out).abs() < -dot * 1e-6).then_some((keys, Some(other.hypot())))
                        }),
                    });
                }
            }
        }
        (o, grip)
    }
}

impl Grip {
    pub fn start(&mut self, doc: &mut Store) {
        self.gesture = Some(doc.begin_gesture(&[self.point]));
    }
    pub fn update(&self, doc: &mut Store, at: Point, mods: u8) {
        if self.gesture != doc.active_gesture() {
            return;
        }
        let p = self.inverse * at + self.offset;
        let (other, scale) = self
            .opposite
            .filter(|_| mods & 4 == 0)
            .map_or((None, 0.), |(keys, len)| {
                (Some(keys), -len.map_or(1., |l| l / p.to_vec2().hypot().max(1e-9)))
            });
        for (fields, sign) in [(Some(self.fields), 1.), (other, scale)] {
            if let Some(keys) = fields {
                for (key, x) in keys.into_iter().zip([p.x, p.y]) {
                    if let Err(e) =
                        doc.preview_target(self.point, key.parse().unwrap(), iron_document::Value::Number(sign * x))
                    {
                        log::warn!("Cannot edit point: {e}");
                        doc.cancel_gesture();
                        return;
                    }
                }
            }
        }
    }
    pub fn finish(self, doc: &mut Store, cancel: bool, now: u64) {
        if doc.active_gesture() != self.gesture {
            return;
        }
        if cancel {
            doc.cancel_gesture();
        } else if let Some(Err(e)) = doc.commit_gesture("edit path point", iron_document::Actor::Human, now) {
            log::warn!("Cannot commit point: {e:?}");
        }
    }
}
