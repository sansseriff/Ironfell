//! Transient creation state. Geometry enters the document only on release.
use crate::{
    View,
    pen::{Pen, nearest},
    schematic::Schematic,
    shapes::{self, Destination},
    snap::Snap,
};
use iron_document::{NodeId, Store};
use std::borrow::Cow;
use kurbo::{Affine, BezPath, CubicBez, Ellipse, ParamCurve, Point, Shape, Vec2};

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Tool {
    #[default]
    Select,
    Rect,
    Ellipse,
    Pen,
    Text,
    Table,
    /// A control: an `empty` other things hang from.
    Empty,
    Port,
    Wire,
    /// A schematic part, by its key.
    Place(&'static str),
}

impl Tool {
    /// Its id in palettes and keymaps.
    pub fn name(self) -> Cow<'static, str> {
        Cow::Borrowed(match self {
            Self::Select => "select",
            Self::Rect => "rect",
            Self::Ellipse => "ellipse",
            Self::Pen => "pen",
            Self::Text => "text",
            Self::Table => "table",
            Self::Empty => "empty",
            Self::Port => "port",
            Self::Wire => "wire",
            Self::Place(key) => return Cow::Owned(format!("place:{key}")),
        })
    }
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "select" => Self::Select,
            "rect" => Self::Rect,
            "ellipse" => Self::Ellipse,
            "pen" => Self::Pen,
            "text" => Self::Text,
            "table" => Self::Table,
            "empty" => Self::Empty,
            "port" => Self::Port,
            "wire" => Self::Wire,
            _ => Self::Place(&iron_document::parts::find(name.strip_prefix("place:")?)?.key),
        })
    }
}

#[derive(Default)]
pub struct Drawing {
    pub tool: Tool,
    pub pen: Pen,
    pub destination: Option<(String, Destination)>,
    pub schematic: Schematic,
    /// The path whose points were being edited when the pen was taken up.
    pub resume: Option<Points>,
}

#[derive(Clone, PartialEq, Default)]
pub struct Overlay {
    pub outline: BezPath,
    pub anchors: Vec<Point>,
    pub radii: Vec<Point>,
    /// Those of `anchors` that are selected.
    pub picked: Vec<Point>,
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

    /// Where a pen click lands: level or plumb with the path's other points,
    /// unless it would close the path or the page has a grid.
    pub fn align(&self, doc: &Store, v: &View, at: Point, mods: u8) -> Option<(Point, BezPath)> {
        let (panel, d) = self.destination.as_ref()?;
        if self.tool != Tool::Pen || panel != &v.id || d.grid.is_some() {
            return None;
        }
        let onto = d.local.inverse();
        let anchors: Vec<_> = self.pen.anchors(doc).into_iter().map(|p| onto * p).collect();
        let near = |p: &Point| (v.transform * *p).distance(v.transform * at) <= 6. * v.reach();
        if anchors.iter().any(near) {
            return None;
        }
        let mut snap = Snap::points(at, anchors.into_iter(), at);
        // Shift is for the handles.
        let to = snap.update(v, at, mods & !1);
        Some((to, snap.guides()))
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
        } else if matches!(self.tool, Tool::Table | Tool::Empty | Tool::Port) {
            d.author(doc, &self.tool.name(), d.snap(press.start, mods), now)
        } else {
            d.create(doc, &self.tool.name(), d.rect(press.start, at, mods, clicked), now)
        }
    }

    pub fn preview(&self, doc: &Store, v: &View, press: Option<&Press>, at: Point, mods: u8) -> Option<Overlay> {
        match self.tool {
            Tool::Place(key) => return Some(self.schematic.preview(doc, v, Some(key), at)),
            Tool::Wire => return Some(self.schematic.preview(doc, v, None, at)),
            Tool::Table | Tool::Empty | Tool::Port => return None,
            _ => {}
        }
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
    pub selected: Vec<NodeId>,
}

/// What a press on a path being edited took hold of.
#[derive(Clone, Copy)]
enum Held {
    Point,
    /// Both ends of a segment.
    Edge(NodeId),
    Handle,
    /// A point's handles, pulled out of it anew. A click takes them away.
    Pull,
    /// A segment at `t`, to `end`. Its handles follow the pointer.
    Bend { end: NodeId, curve: CubicBez, t: f64 },
}

pub struct Grip {
    held: Held,
    pub point: NodeId,
    /// Other selected points, moving by as much, from where they were.
    others: Vec<(NodeId, Point)>,
    from: Point,
    gesture: Option<iron_document::GestureId>,
    fields: [&'static str; 2],
    inverse: Affine,
    offset: Vec2,
    opposite: Option<([&'static str; 2], Option<f64>)>,
}

impl Points {
    /// Its points and handles, and what a press at `hit` takes hold of. With
    /// Ctrl or Command a point gives new handles and a segment bends.
    pub fn overlay(&self, doc: &Store, v: &View, hit: Option<(Point, u8)>) -> (Overlay, Option<Grip>) {
        let mut o = Overlay::default();
        let mut grip = None;
        let world = self.into_page.inverse() * Affine::new(doc.world_affine(self.path).0);
        let m = v.transform * world;
        let contours = iron_document::contour::contours(doc, self.path);
        let inn = ["handles.ix", "handles.iy"];
        let out = ["handles.ox", "handles.oy"];
        for &(id, a) in contours.iter().flat_map(|c| &c.points) {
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
                if opposite.is_none() && self.selected.contains(&id) {
                    o.picked.push(m * p);
                }
                if let Some((q, mods)) = hit
                    && (m * p).distance(v.transform * q) < 7. * v.reach()
                {
                    if opposite.is_none() && mods & 10 != 0 {
                        grip = Some(Grip {
                            held: Held::Pull,
                            others: Vec::new(),
                            from: p,
                            point: id,
                            gesture: None,
                            fields: out,
                            inverse: world.inverse(),
                            offset: -a.at.to_vec2(),
                            opposite: Some((inn, None)),
                        });
                        continue;
                    }
                    let start = if opposite.is_some() { (p - a.at).to_point() } else { p };
                    grip = Some(Grip {
                        held: if opposite.is_some() { Held::Handle } else { Held::Point },
                        others: Vec::new(),
                        from: p,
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
        if grip.is_none()
            && let Some((q, mods)) = hit
            && let Some((c, i, j, curve, t)) = nearest(&contours, m, v.transform * q, 5. * v.reach())
        {
            let ((point, a), (end, _)) = (c.points[i], c.points[j]);
            let bend = mods & 10 != 0;
            grip = Some(Grip {
                held: if bend { Held::Bend { end, curve, t } } else { Held::Edge(end) },
                others: Vec::new(),
                from: a.at,
                point,
                gesture: None,
                fields: ["transform2d.x", "transform2d.y"],
                inverse: world.inverse(),
                offset: if bend { Vec2::ZERO } else { a.at - world.inverse() * q },
                opposite: None,
            });
        }
        (o, grip)
    }

    /// Lines a dragged point up with those of the path that stay.
    pub fn snap(&self, doc: &Store, grip: &Grip, at: Point) -> Option<Snap> {
        let world = self.into_page.inverse() * Affine::new(doc.world_affine(self.path).0);
        let stays = |id: &NodeId| *id != grip.point && !self.selected.contains(id);
        let others = iron_document::contour::contours(doc, self.path)
            .into_iter()
            .flat_map(|c| c.points)
            .filter(|(id, _)| stays(id))
            .map(|(_, a)| world * a.at);
        grip.anchor().then(|| Snap::points(world * grip.from, others, at))
    }

    /// The path's points inside a rectangle on the page.
    pub fn within(&self, doc: &Store, r: kurbo::Rect) -> Vec<NodeId> {
        let world = self.into_page.inverse() * Affine::new(doc.world_affine(self.path).0);
        iron_document::contour::contours(doc, self.path)
            .into_iter()
            .flat_map(|c| c.points)
            .filter(|(_, a)| r.contains(world * a.at))
            .map(|(id, _)| id)
            .collect()
    }

    /// Take out the selected points, leaving two in each contour.
    pub fn delete(&mut self, doc: &Store) -> Vec<iron_document::Op> {
        let tree = doc.tree();
        let mut left = iron_document::tables::HashMap::default();
        let mut ops = Vec::new();
        for id in std::mem::take(&mut self.selected) {
            let Some(contour) = tree.parent_of(id) else { continue };
            let point = |&&n: &&NodeId| tree.ty_of(n).is_some_and(|t| t.name() == "point");
            let n = left
                .entry(contour)
                .or_insert_with(|| tree.children(contour).iter().filter(point).count());
            if *n > 2 {
                *n -= 1;
                ops.push(iron_document::Op::Delete { id });
            }
        }
        ops
    }
}

impl Grip {
    /// The points it moves by themselves. Its handles move none.
    pub fn points(&self) -> Vec<NodeId> {
        match self.held {
            Held::Point => vec![self.point],
            Held::Edge(end) => vec![self.point, end],
            _ => vec![],
        }
    }
    pub fn anchor(&self) -> bool {
        matches!(self.held, Held::Point | Held::Edge(_))
    }
    pub fn cursor(&self, mods: u8) -> &'static str {
        match self.held {
            Held::Bend { .. } => "bend",
            Held::Edge(_) => "default",
            Held::Handle if mods & 4 != 0 => "break",
            _ => "point",
        }
    }
    pub fn start(&mut self, doc: &mut Store, selected: &[NodeId]) {
        if self.anchor() && selected.contains(&self.point) {
            let n = |id, key: &str| doc.resolved(id, key.parse().unwrap()).and_then(|v| v.as_f64()).unwrap_or(0.);
            let place = |&id: &NodeId| (id, Point::new(n(id, "transform2d.x"), n(id, "transform2d.y")));
            self.others = selected.iter().filter(|&&id| id != self.point).map(place).collect();
        }
        let mut ids: Vec<_> = std::iter::once(self.point).chain(self.others.iter().map(|o| o.0)).collect();
        if let Held::Bend { end, .. } = self.held {
            ids.push(end);
        }
        self.gesture = Some(doc.begin_gesture(&ids));
    }
    pub fn update(&self, doc: &mut Store, at: Point, mods: u8) {
        if self.gesture != doc.active_gesture() {
            return;
        }
        let p = self.inverse * at + self.offset;
        if let Held::Bend { end, curve, t } = self.held {
            // Both inner controls moved by e move the curve at t by 3t(1-t)e.
            // Near an end that is so little that the handles would fly off.
            let t = t.clamp(0.15, 0.85);
            let e = (p - curve.eval(t)) / (3. * t * (1. - t));
            let (out, inn) = (curve.p1 + e - curve.p0, curve.p2 + e - curve.p3);
            for (id, key, x) in [
                (self.point, "handles.ox", out.x),
                (self.point, "handles.oy", out.y),
                (end, "handles.ix", inn.x),
                (end, "handles.iy", inn.y),
            ] {
                if let Err(e) = doc.preview_target(id, key.parse().unwrap(), iron_document::Value::Number(x)) {
                    log::info!("{id} cannot bend: {e}");
                }
            }
            return;
        }
        for &(id, from) in &self.others {
            let to = from + (p - self.from);
            for (key, x) in [("transform2d.x", to.x), ("transform2d.y", to.y)] {
                if let Err(e) = doc.preview_target(id, key.parse().unwrap(), iron_document::Value::Number(x)) {
                    log::info!("{id} cannot follow: {e}");
                }
            }
        }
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
    /// `clicked` when the pointer never left the place it pressed.
    pub fn finish(self, doc: &mut Store, cancel: bool, clicked: bool, now: u64) {
        if doc.active_gesture() != self.gesture {
            return;
        }
        let corner = clicked && matches!(self.held, Held::Pull);
        if cancel || clicked {
            doc.cancel_gesture();
        }
        if cancel || clicked && !corner {
            return;
        }
        if corner {
            doc.begin_gesture(&[self.point]);
            for key in ["handles.ix", "handles.iy", "handles.ox", "handles.oy"] {
                if let Err(e) = doc.preview_target(self.point, key.parse().unwrap(), iron_document::Value::Number(0.)) {
                    log::info!("{} keeps {key}: {e}", self.point);
                }
            }
        }
        let label = match self.held {
            _ if corner => "make corner",
            Held::Edge(_) => "move edge",
            Held::Point if !self.others.is_empty() => "move points",
            Held::Point => "move point",
            Held::Handle | Held::Pull => "move handle",
            Held::Bend { .. } => "bend segment",
        };
        if let Some(Err(e)) = doc.commit_gesture(label, iron_document::Actor::Human, now) {
            log::warn!("Cannot commit point: {e:?}");
        }
    }
}
