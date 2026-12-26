//! The selection's box: resizing, turning, and a lone shape's own handles.
//! Hit distances are in CSS pixels. A drag is one affine of the page, made
//! from the poses at the press, and each node takes it in its own way.
use crate::{View, boxes::Boxes, select, tools::Overlay};
use iron_document::{
    Actor, GestureId, Handle, NodeId, Store, Value, composition,
    contexts::{self, Field},
    contour,
    geometry::Geometry,
    shape::Anchor,
    text::Sizing,
};
use kurbo::{Affine, Point, Rect, Vec2};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

const CORNERS: [Point; 4] = [
    Point::new(0., 0.),
    Point::new(1., 0.),
    Point::new(1., 1.),
    Point::new(0., 1.),
];

fn num(doc: &Store, id: NodeId, key: &str) -> Option<f64> {
    doc.resolved(id, key.parse().unwrap())?.as_f64()
}

fn free(doc: &Store, id: NodeId, key: &str) -> bool {
    let path = key.parse().unwrap();
    doc.tree().leaf(id, path).is_some() && !matches!(doc.handle(id, path), Handle::Locked(_))
}

const RADII: [&str; 4] = ["corners.tl", "corners.tr", "corners.br", "corners.bl"];
const ARC: [&str; 3] = ["arc.start", "arc.sweep", "arc.inner"];
const FRAME: [&str; 4] = ["frame.x0", "frame.y0", "frame.x1", "frame.y1"];

fn corner(rect: Rect, i: usize) -> (Point, Vec2) {
    let c = CORNERS[i];
    (
        Point::new(rect.x0 + c.x * rect.width(), rect.y0 + c.y * rect.height()),
        Vec2::new(1. - 2. * c.x, 1. - 2. * c.y),
    )
}

/// How a node takes a resize.
#[derive(Clone, PartialEq)]
enum Kind {
    Sized,
    /// Its box, never its letters.
    Text(Sizing),
    Ellipse,
    /// An artboard's frame.
    Window,
    /// A path's points move, so its stroke keeps its width.
    Points(Vec<(NodeId, Anchor)>),
    Packed(std::sync::Arc<Geometry>),
    Scaled,
}

fn kind(doc: &Store, id: NodeId) -> Option<Kind> {
    let tree = doc.tree();
    Some(match tree.ty_of(id)?.name() {
        "empty" | "slider" => return None,
        "text" => {
            let sizing = doc.resolved(id, "text.sizing".parse().unwrap());
            Kind::Text(match sizing.as_ref().and_then(|v| v.as_str()) {
                Some("fixed") => Sizing::Fixed,
                Some("auto_height") => Sizing::AutoHeight,
                _ => Sizing::AutoWidth,
            })
        }
        "ellipse" => Kind::Ellipse,
        "embed" if num(doc, id, FRAME[0]).is_some() => Kind::Window,
        "path" if !contour::bound(tree, id) && !id.is_expanded() => match contour::packed(tree, id) {
            Some(g) => Kind::Packed(g.clone()),
            None => Kind::Points(vec![]),
        },
        _ if num(doc, id, "size.w").is_some_and(f64::is_finite) => Kind::Sized,
        "embed" => return None,
        _ => Kind::Scaled,
    })
}

/// Whether each axis of a node can be resized.
fn resizes(doc: &Store, id: NodeId) -> [bool; 2] {
    let keys = match kind(doc, id) {
        None => return [false; 2],
        Some(Kind::Points(_) | Kind::Packed(_)) => return [true; 2],
        Some(Kind::Text(_)) => return [free(doc, id, "text.sizing"); 2],
        Some(Kind::Sized) => ["size.w", "size.h"],
        Some(Kind::Ellipse) => ["radius.rx", "radius.ry"],
        Some(Kind::Window) => [FRAME[0], FRAME[1]],
        Some(Kind::Scaled) => ["transform2d.sx", "transform2d.sy"],
    };
    keys.map(|key| free(doc, id, key))
}

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Resize(Point),
    Rotate,
    Radius(usize),
    /// One of `ARC`, with all three at the press.
    Arc(usize, [f64; 3]),
}

/// One node of the selection at the press.
struct Part {
    id: NodeId,
    kind: Kind,
    /// Its parent's space to the page's.
    parent: Affine,
    local: Affine,
    rect: Rect,
    rot: f64,
    scale: Vec2,
}

pub struct Grip {
    ids: Vec<NodeId>,
    parts: Vec<Part>,
    gesture: Option<GestureId>,
    cursor: &'static str,
    action: Action,
    can: [bool; 2],
    start: Point,
    page: NodeId,
    /// The unit square onto the box at the press, on the page.
    frame: Affine,
}

/// Draws the selection's handles, and finds what a press at `at` on the
/// view's page would take hold of.
pub fn overlay(doc: &Store, boxes: &Boxes, ids: &[NodeId], v: &View, at: Point, o: &mut Overlay) -> Option<Grip> {
    let tree = doc.tree();
    let lone = if let &[id] = ids { Some(id) } else { None };
    let shows = |id: NodeId, part: &str| {
        let Some(source) = composition::composition_of(tree, id) else { return false };
        let mut chain = contexts::chain_of(tree, id);
        if source != v.page {
            let Some(board) = select::artboard(doc, source, v.page) else { return false };
            chain.splice(..0, contexts::chain_of(tree, board));
        }
        chain.last() == Some(&id) && doc.resolver().values(&chain, chain.len() - 1).has(Field::GRIPS, part)
    };
    let world = select::placed(doc, *ids.first()?, v.page)?;
    let rect = match lone {
        Some(id) => select::own(doc, boxes, id)?,
        None => select::frame(doc, boxes, ids, v.page)?,
    };
    let frame = if lone.is_some() { world } else { Affine::IDENTITY }
        * Affine::translate(rect.origin().to_vec2())
        * Affine::scale_non_uniform(rect.width(), rect.height());
    let screen = v.transform * frame;
    let own = lone.filter(|&id| tree.ty_of(id).is_some_and(|t| matches!(t.name(), "rect" | "ellipse")) && shows(id, "shape"));
    let show_box = ids.iter().all(|&id| shows(id, "box"));
    if !show_box && own.is_none() || !screen.inverse().is_finite() {
        return None;
    }
    let p = v.transform * at;
    let corners = CORNERS.map(|c| screen * c);
    let each = || ids.iter().map(|&id| resizes(doc, id));
    let can = if show_box {
        each().reduce(|a, b| [a[0] && b[0], a[1] && b[1]]).unwrap_or_default()
    } else {
        [false; 2]
    };
    if show_box {
        o.outline.move_to(corners[0]);
        for c in &corners[1..] {
            o.outline.line_to(*c);
        }
        o.outline.close_path();
        if can[0] || can[1] {
            o.anchors.extend(corners);
        }
    }
    let grip = |cursor, action| {
        Some(Grip {
            ids: ids.to_vec(),
            parts: vec![],
            gesture: None,
            cursor,
            action,
            can,
            start: at,
            page: v.page,
            frame,
        })
    };
    if let Some(id) = own {
        let dots = shape_dots(doc, id, rect, v.transform * world, v.dpr);
        o.radii.extend(dots.iter().map(|d| d.1));
        if let Some((action, _)) = dots.into_iter().find(|d| d.1.distance(p) <= 7. * v.dpr) {
            return grip(if matches!(action, Action::Arc(..)) { "point" } else { "radius" }, action);
        }
    }
    if !show_box {
        return None;
    }
    let nearest = |dist: [f64; 4]| {
        let i = (0..4).min_by(|&i, &j| dist[i].total_cmp(&dist[j])).unwrap();
        (i, dist[i] / v.reach().max(1e-9))
    };
    let (i, d) = nearest(corners.map(|c| c.distance(p)));
    let (j, edge) = nearest(std::array::from_fn(|j| {
        if !can[(j + 1) % 2] {
            return f64::INFINITY;
        }
        let a = corners[j];
        let ab = corners[(j + 1) % 4] - a;
        p.distance(a + ab * ((p - a).dot(ab) / ab.hypot2()).clamp(0., 1.))
    }));
    let outside = || !Rect::new(0., 0., 1., 1.).contains(screen.inverse() * p);
    let (g, rotate) = if d <= 8. && (can[0] || can[1]) {
        (CORNERS[i], false)
    } else if edge <= 5. {
        (CORNERS[j].midpoint(CORNERS[(j + 1) % 4]), false)
    } else if d <= 24. && outside() && ids.iter().all(|&id| free(doc, id, "transform2d.rot")) {
        (CORNERS[i], true)
    } else {
        return None;
    };
    let direction =
        (corners[1] - corners[0]).normalize() * (g.x - 0.5) + (corners[3] - corners[0]).normalize() * (g.y - 0.5);
    let angle = (direction.atan2().to_degrees() / 45.).round() as i32;
    let cursor = if rotate {
        [
            "rotate:0",
            "rotate:45",
            "rotate:90",
            "rotate:135",
            "rotate:180",
            "rotate:225",
            "rotate:270",
            "rotate:315",
        ][angle.rem_euclid(8) as usize]
    } else {
        ["resize:0", "resize:45", "resize:90", "resize:135"][angle.rem_euclid(4) as usize]
    };
    grip(cursor, if rotate { Action::Rotate } else { Action::Resize(g) })
}

/// A lone rectangle's corner dots, or an ellipse's: where its sweep ends and
/// starts, and its hole. None while it is small on screen.
fn shape_dots(doc: &Store, id: NodeId, rect: Rect, screen: Affine, dpr: f64) -> Vec<(Action, Point)> {
    let [a, b, c, d, _, _] = screen.as_coeffs();
    let (kx, ky) = (a.hypot(b).max(1e-9), c.hypot(d).max(1e-9));
    let (min, inset) = (48. * dpr, 14. * dpr);
    if rect.width() * kx < min || rect.height() * ky < min {
        return vec![];
    }
    if doc.tree().ty_of(id).is_some_and(|t| t.name() == "ellipse") {
        let (rx, ry) = (rect.width() / 2., rect.height() / 2.);
        let arc = arc_of(doc, id);
        let [start, sweep, inner] = arc;
        let at = |t: f64, k: f64| screen * Point::new(rx * k * t.cos(), ry * k * t.sin());
        // Inside the rim, clear of the box's edges.
        let rim = |t: f64| at(t, (1. - inset / at(t, 1.).distance(at(t, 0.)).max(1.)).max(0.));
        let mut out = vec![(Action::Arc(1, arc), rim(start + sweep))];
        if sweep.abs() < TAU - 1e-9 {
            out.push((Action::Arc(0, arc), rim(start)));
        }
        out.push((Action::Arc(2, arc), at(start + sweep / 2., inner)));
        return out;
    }
    let radii = iron_document::shape::clamp_radii(
        rect.width(),
        rect.height(),
        RADII.map(|key| num(doc, id, key).unwrap_or(0.)),
    );
    let dot = |(i, r): (usize, f64)| {
        let (at, inward) = corner(rect, i);
        let dx = r.max(inset / kx).min(rect.width() * 0.5);
        let dy = r.max(inset / ky).min(rect.height() * 0.5);
        (Action::Radius(i), screen * (at + Vec2::new(inward.x * dx, inward.y * dy)))
    };
    radii.into_iter().enumerate().map(dot).collect()
}

fn arc_of(doc: &Store, id: NodeId) -> [f64; 3] {
    let n = |i: usize, other| num(doc, id, ARC[i]).unwrap_or(other);
    [n(0, 0.), n(1, TAU), n(2, 0.)]
}

/// What a node's placement becomes: its origin, its angle, and how much
/// longer each of its axes is, negative if mirrored. A turn is never more than
/// a quarter where a mirror would do. Any skew is dropped.
fn decompose(f: Affine, rot: f64, scale: Vec2) -> (Point, f64, Vec2) {
    let [a, b, c, d, e, g] = f.as_coeffs();
    let sign = scale.x.signum();
    let phi = (b * sign).atan2(a * sign);
    let mut turn = (phi - rot + PI).rem_euclid(TAU) - PI;
    let mut mirror = 1.;
    if turn.abs() > FRAC_PI_2 + 1e-9 {
        turn -= PI.copysign(turn);
        mirror = -1.;
    }
    let (sin, cos) = (rot + turn).sin_cos();
    let along = a * cos + b * sin;
    let across = d * cos - c * sin;
    let by = |now: f64, was: f64| if was.abs() < 1e-12 { 1. } else { now / was };
    debug_assert!(along * sign * mirror >= -1e-9);
    (Point::new(e, g), rot + turn, Vec2::new(by(along, scale.x), by(across, scale.y)))
}

impl Part {
    fn begin(doc: &Store, boxes: &Boxes, id: NodeId, page: NodeId) -> Option<Self> {
        let local = Affine::new(doc.local_affine(id).0);
        let mut kind = kind(doc, id).unwrap_or(Kind::Scaled);
        if let Kind::Points(points) = &mut kind {
            points.extend(contour::contours(doc, id).into_iter().flat_map(|c| c.points));
        }
        Some(Self {
            id,
            kind,
            parent: select::placed(doc, id, page)? * local.inverse(),
            local,
            rect: select::own(doc, boxes, id).unwrap_or_default(),
            rot: num(doc, id, "transform2d.rot")?,
            scale: Vec2::new(num(doc, id, "transform2d.sx")?, num(doc, id, "transform2d.sy")?),
        })
    }

    /// Apply `a`, an affine of the page.
    fn apply(&self, doc: &mut Store, a: Affine, resize: bool) -> Result<(), String> {
        let id = self.id;
        let to = self.parent.inverse() * a * self.parent * self.local;
        // The same change in the node's own space.
        let within = self.local.inverse() * to;
        if resize {
            let map = |p: Anchor| {
                let turn = |v: Vec2| within * v.to_point() - within * Point::ORIGIN;
                Anchor { at: within * p.at, inn: turn(p.inn), out: turn(p.out) }
            };
            match &self.kind {
                Kind::Points(points) => {
                    for &(point, was) in points {
                        let p = map(was);
                        put(doc, point, "transform2d.x", p.at.x)?;
                        put(doc, point, "transform2d.y", p.at.y)?;
                        if was.inn != Vec2::ZERO || was.out != Vec2::ZERO {
                            let keys = ["handles.ix", "handles.iy", "handles.ox", "handles.oy"];
                            for (key, x) in keys.into_iter().zip([p.inn.x, p.inn.y, p.out.x, p.out.y]) {
                                put(doc, point, key, x)?;
                            }
                        }
                    }
                    return Ok(());
                }
                Kind::Packed(g) => {
                    let d = Value::Geometry(std::sync::Arc::new(g.map_anchors(map)));
                    return doc.preview_target(id, "path.d".parse().unwrap(), d);
                }
                Kind::Window => {
                    let r = within.transform_rect_bbox(self.rect);
                    for (key, x) in FRAME.into_iter().zip([r.x0, r.y0, r.x1, r.y1]) {
                        put(doc, id, key, round(x))?;
                    }
                    return Ok(());
                }
                _ => {}
            }
        }
        let (at, rot, by) = decompose(to, self.rot, self.scale);
        let size = Vec2::new(self.rect.width() * by.x.abs(), self.rect.height() * by.y.abs());
        if resize {
            // Its size changes. Its scale only mirrors.
            let sized = match &self.kind {
                Kind::Sized => Some(["size.w", "size.h"]),
                Kind::Ellipse => Some(["radius.rx", "radius.ry"]),
                Kind::Text(was) => {
                    let wide = (size.x - self.rect.width()).abs() > 0.5;
                    let tall = (size.y - self.rect.height()).abs() > 0.5;
                    let now = match was {
                        _ if tall => "fixed",
                        Sizing::Fixed => "fixed",
                        Sizing::AutoWidth if !wide => "auto_width",
                        _ => "auto_height",
                    };
                    // First, so that the box measures the new way.
                    doc.preview_target(id, "text.sizing".parse().unwrap(), Value::Enum(now.into()))?;
                    Some(["size.w", "size.h"])
                }
                _ => None,
            };
            let half = if self.kind == Kind::Ellipse { 0.5 } else { 1. };
            let by = match sized {
                Some(keys) => {
                    put(doc, id, keys[0], round(size.x * half))?;
                    put(doc, id, keys[1], round(size.y * half))?;
                    Vec2::new(by.x.signum(), by.y.signum())
                }
                None => by,
            };
            put(doc, id, "transform2d.sx", self.scale.x * by.x)?;
            put(doc, id, "transform2d.sy", self.scale.y * by.y)?;
        }
        if !resize || (rot - self.rot).abs() > 1e-12 {
            put(doc, id, "transform2d.rot", rot)?;
        }
        // A text's place is a point of its box, which its new box may have
        // elsewhere: the corner is what the drag placed.
        let at = match self.kind {
            Kind::Text(_) if resize => {
                let turn = Affine::rotate(rot) * Affine::scale_non_uniform(self.scale.x * by.x.signum(), self.scale.y * by.y.signum());
                let corner = iron_document::text::measure(doc, id).frame.origin().to_vec2();
                to * self.rect.origin() - (turn * corner.to_point()).to_vec2()
            }
            _ => at,
        };
        put(doc, id, "transform2d.x", at.x)?;
        put(doc, id, "transform2d.y", at.y)
    }
}

/// To six decimals: a drag leaves 395, not 395.00000000000006.
fn round(x: f64) -> f64 {
    (x * 1e6).round() / 1e6
}

/// Show a value, unless something else decides it.
fn put(doc: &mut Store, id: NodeId, key: &str, value: f64) -> Result<(), String> {
    let path = key.parse().unwrap();
    if !value.is_finite() {
        return Err("invalid transform".into());
    }
    if matches!(doc.handle(id, path), Handle::Locked(_)) {
        return Ok(());
    }
    doc.preview_target(id, path, Value::Number(value))
}

impl Grip {
    /// Turn a node about its origin. `world` takes it to the view's page.
    pub fn turn(id: NodeId, page: NodeId, world: Affine, at: Point) -> Self {
        Self {
            ids: vec![id],
            parts: vec![],
            gesture: None,
            cursor: "rotate:0",
            action: Action::Rotate,
            can: [false; 2],
            start: at,
            page,
            // A box of no size there.
            frame: Affine::translate((world * Point::ORIGIN).to_vec2() - Vec2::new(0.5, 0.5)),
        }
    }

    pub fn cursor(&self) -> &'static str {
        self.cursor
    }

    /// The box at the press on the view's page, the part of it a resize holds
    /// and the part that stays.
    pub fn edges(&self, mods: u8) -> Option<(Affine, Point, Point)> {
        let Action::Resize(g) = self.action else { return None };
        let stays = if mods & 4 != 0 { Point::new(0.5, 0.5) } else { Point::new(1. - g.x, 1. - g.y) };
        Some((self.frame, g, stays))
    }

    pub fn start(&mut self, doc: &mut Store, boxes: &Boxes) {
        self.parts = self.ids.iter().filter_map(|&id| Part::begin(doc, boxes, id, self.page)).collect();
        self.gesture = Some(doc.begin_gesture(&self.ids));
    }

    pub fn update(&self, doc: &mut Store, at: Point, mods: u8) {
        if self.gesture.is_none() || doc.active_gesture() != self.gesture {
            return;
        }
        if let Err(e) = self.preview(doc, at, mods) {
            log::warn!("Cannot transform selection: {e}");
            doc.cancel_gesture();
        }
    }

    /// The affine of the page the pointer asks for.
    fn change(&self, at: Point, mods: u8) -> Affine {
        let Some((frame, g, stays)) = self.edges(mods) else {
            let center = self.frame * Point::new(0.5, 0.5);
            let (a, b) = (self.start - center, at - center);
            let mut turn = a.cross(b).atan2(a.dot(b));
            if mods & 1 != 0 {
                // A lone node lands on a multiple of 15 degrees.
                let from = if let [one] = &self.parts[..] { one.rot } else { 0. };
                let step = PI / 12.;
                turn = ((from + turn) / step).round() * step - from;
            }
            return Affine::rotate_about(turn, center);
        };
        // From where the press landed, not the exact corner, so that a press
        // alone changes nothing.
        let (from, to) = (frame.inverse() * self.start, frame.inverse() * at);
        let factor = |g: f64, stays: f64, moved: f64| if g == 0.5 { 1. } else { 1. + moved / (g - stays) };
        let mut x = factor(g.x, stays.x, to.x - from.x);
        let mut y = factor(g.y, stays.y, to.y - from.y);
        if mods & 1 != 0 {
            let m = if g.x == 0.5 {
                y.abs()
            } else if g.y == 0.5 {
                x.abs()
            } else {
                x.abs().max(y.abs())
            };
            x = m.copysign(x);
            y = m.copysign(y);
        }
        let [a, b, c, d, ..] = frame.as_coeffs();
        let floor = |f: f64, size: f64| f.abs().max(1. / size.max(1.)).copysign(f);
        x = if self.can[0] { floor(x, a.hypot(b)) } else { 1. };
        y = if self.can[1] { floor(y, c.hypot(d)) } else { 1. };
        let stays = stays.to_vec2();
        frame * Affine::translate(stays) * Affine::scale_non_uniform(x, y) * Affine::translate(-stays) * frame.inverse()
    }

    fn preview(&self, doc: &mut Store, at: Point, mods: u8) -> Result<(), String> {
        let resize = match self.action {
            Action::Radius(i) => return self.round_corner(doc, i, at, mods),
            Action::Arc(i, arc) => return self.bend_arc(doc, i, arc, at, mods),
            Action::Resize(_) => true,
            Action::Rotate => false,
        };
        let a = self.change(at, mods);
        self.parts.iter().try_for_each(|p| p.apply(doc, a, resize))
    }

    /// The pointer in a lone shape's own space, and the shape.
    fn within(&self, at: Point) -> Result<(&Part, Point), String> {
        let part = self.parts.first().ok_or("selection removed")?;
        Ok((part, (part.parent * part.local).inverse() * at))
    }

    fn round_corner(&self, doc: &mut Store, i: usize, at: Point, mods: u8) -> Result<(), String> {
        let (part, at) = self.within(at)?;
        let rect = Boxes::default().get(doc, part.id).ok_or("missing rectangle bounds")?;
        let (corner, inward) = corner(rect, i);
        let r = ((at - corner).dot(inward) * 0.5).clamp(0., rect.width().min(rect.height()) * 0.5);
        for (j, key) in RADII.into_iter().enumerate() {
            let other = mods & 4 != 0 && i != j;
            if other || num(doc, part.id, key).is_some_and(|old| (old - r).abs() < 1e-9) {
                continue;
            }
            if let Err(reason) = doc.preview_target(part.id, key.parse().unwrap(), Value::Number(r)) {
                log::debug!("{}.{key}: {reason}", part.id);
            }
        }
        Ok(())
    }

    fn bend_arc(&self, doc: &mut Store, i: usize, arc: [f64; 3], at: Point, mods: u8) -> Result<(), String> {
        let (part, at) = self.within(at)?;
        let unit = Vec2::new(at.x / (part.rect.width() / 2.), at.y / (part.rect.height() / 2.));
        let step = PI / 12.;
        let t = if mods & 1 != 0 { (unit.atan2() / step).round() * step } else { unit.atan2() };
        // Within a degree of closing up it is the whole ellipse.
        let sweep = |a: f64| {
            let (a, degree) = (a.rem_euclid(TAU), 1f64.to_radians());
            if a < degree || a > TAU - degree { TAU } else { a }
        };
        let [start, was, inner] = arc;
        let to = match i {
            0 => [t, sweep(start + was - t), inner],
            1 => [start, sweep(t - start), inner],
            _ => [start, was, unit.hypot().clamp(0., 0.99)],
        };
        ARC.into_iter().zip(to).try_for_each(|(key, x)| put(doc, part.id, key, x))
    }

    pub fn finish(self, doc: &mut Store, cancel: bool, now: u64) {
        if self.gesture.is_none() || doc.active_gesture() != self.gesture {
            return;
        }
        if cancel {
            doc.cancel_gesture();
        } else if let Some(Err(e)) = doc.commit_gesture(
            match self.action {
                Action::Resize(_) => "resize",
                Action::Rotate => "rotate",
                Action::Radius(_) => "round corners",
                Action::Arc(..) => "edit arc",
            },
            Actor::Human,
            now,
        ) {
            log::warn!("Cannot commit transform: {e:?}");
        }
    }
}
