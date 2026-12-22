//! Single-selection box. Hit distances are in CSS pixels. The frozen press
//! pose maps page motion into local axes even while the preview changes.
use crate::{View, boxes::Boxes, tools::Overlay};
use iron_document::{
    Actor, GestureId, Handle, NodeId, Store, Value, composition,
    contexts::{self, Field},
};
use kurbo::{Affine, Point, Rect, Vec2};

const CORNERS: [Point; 4] = [
    Point::new(0., 0.),
    Point::new(1., 0.),
    Point::new(1., 1.),
    Point::new(0., 1.),
];

fn num(doc: &Store, id: NodeId, key: &str) -> Option<f64> {
    doc.resolved(id, key.parse().unwrap())?.as_f64()
}

const RADII: [&str; 4] = ["corners.tl", "corners.tr", "corners.br", "corners.bl"];

fn corner(rect: Rect, i: usize) -> (Point, Vec2) {
    let c = CORNERS[i];
    (
        Point::new(rect.x0 + c.x * rect.width(), rect.y0 + c.y * rect.height()),
        Vec2::new(1. - 2. * c.x, 1. - 2. * c.y),
    )
}

#[derive(Clone, Copy)]
enum Action {
    Resize(Point),
    Rotate,
    Radius(usize),
}

pub struct Grip {
    id: NodeId,
    gesture: Option<GestureId>,
    cursor: &'static str,
    action: Action,
    can: [bool; 2],
    start: Point,
    local: Affine,
    inverse: Affine,
    rect: Rect,
    rot: f64,
    scale: Vec2,
}

pub fn overlay(doc: &Store, boxes: &Boxes, id: NodeId, v: &View, at: Point, o: &mut Overlay) -> Option<Grip> {
    let tree = doc.tree();
    let source = composition::composition_of(tree, id)?;
    let mut chain = contexts::chain_of(tree, id);
    let mut world = Affine::new(doc.world_affine(id).0);
    if source != v.page {
        let embed = composition::embeds_in(tree, v.page)
            .into_iter()
            .find(|&e| composition::embedded(tree, e) == Some(source))?;
        world = Affine::new(doc.world_affine(embed).0) * world;
        chain.splice(..0, contexts::chain_of(tree, embed));
    }
    if chain.last() != Some(&id) {
        return None;
    }
    let policy = doc.resolver().values(&chain, chain.len() - 1);
    let show_box = policy.has(Field::GRIPS, "box");
    let show_radius = tree.ty_of(id)?.name() == "rect" && policy.has(Field::GRIPS, "shape");
    if !show_box && !show_radius {
        return None;
    }
    let rect = boxes.get(doc, id)?;
    let frame = v.transform
        * world
        * Affine::translate(rect.origin().to_vec2())
        * Affine::scale_non_uniform(rect.width(), rect.height());
    if !frame.inverse().is_finite() {
        return None;
    }
    let p = v.transform * at;
    let corners = CORNERS.map(|c| frame * c);
    let free = |key: &str| {
        let path = key.parse().unwrap();
        tree.leaf(id, path).is_some() && !matches!(doc.handle(id, path), Handle::Locked(_))
    };
    let axes = match tree.ty_of(id)?.name() {
        "rect" | "raster" => ["size.w", "size.h"],
        "ellipse" => ["radius.rx", "radius.ry"],
        "empty" | "slider" => ["", ""],
        _ => ["transform2d.sx", "transform2d.sy"],
    };
    let can = axes.map(|key| show_box && !key.is_empty() && free(key));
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
            id,
            gesture: None,
            cursor,
            action,
            can,
            start: at,
            local: Affine::new(doc.local_affine(id).0),
            inverse: world.inverse(),
            rect,
            rot: num(doc, id, "transform2d.rot")?,
            scale: Vec2::new(num(doc, id, "transform2d.sx")?, num(doc, id, "transform2d.sy")?),
        })
    };
    let mut radius_hit = None;
    if show_radius {
        let screen = v.transform * world;
        let [a, b, c, d, _, _] = screen.as_coeffs();
        let (kx, ky) = (a.hypot(b).max(1e-9), c.hypot(d).max(1e-9));
        let min = 48. * v.dpr;
        if rect.width() * kx >= min && rect.height() * ky >= min {
            let radii = iron_document::shape::clamp_radii(
                rect.width(),
                rect.height(),
                RADII.map(|key| num(doc, id, key).unwrap_or(0.)),
            );
            let inset = 14. * v.dpr;
            for (i, r) in radii.into_iter().enumerate() {
                let (at, inward) = corner(rect, i);
                let dx = r.max(inset / kx).min(rect.width() * 0.5);
                let dy = r.max(inset / ky).min(rect.height() * 0.5);
                let dot = screen * (at + Vec2::new(inward.x * dx, inward.y * dy));
                o.radii.push(dot);
                if radius_hit.is_none() && dot.distance(p) <= 7. * v.dpr {
                    radius_hit = Some(i);
                }
            }
        }
    }
    if let Some(i) = radius_hit {
        return grip("radius", Action::Radius(i));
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
    let (g, rotate) = if d <= 8. && (can[0] || can[1]) {
        (CORNERS[i], false)
    } else if edge <= 5. {
        (CORNERS[j].midpoint(CORNERS[(j + 1) % 4]), false)
    } else if d <= 24. && !Rect::new(0., 0., 1., 1.).contains(frame.inverse() * p) && free("transform2d.rot") {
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

impl Grip {
    /// Turn a node about its origin. `world` takes it to the view's page.
    pub fn turn(doc: &Store, id: NodeId, world: Affine, at: Point) -> Self {
        Self {
            id,
            gesture: None,
            cursor: "rotate:0",
            action: Action::Rotate,
            can: [false; 2],
            start: at,
            local: Affine::new(doc.local_affine(id).0),
            inverse: world.inverse(),
            rect: Rect::ZERO,
            rot: num(doc, id, "transform2d.rot").unwrap_or(0.),
            scale: Vec2::new(1., 1.),
        }
    }

    pub fn cursor(&self) -> &'static str {
        self.cursor
    }

    /// The box at the press on the view's page, the part of it a resize holds
    /// and the part that stays.
    pub fn edges(&self, mods: u8) -> Option<(Affine, Point, Point)> {
        let Action::Resize(g) = self.action else { return None };
        let r = self.rect;
        let frame = self.inverse.inverse()
            * Affine::translate(r.origin().to_vec2())
            * Affine::scale_non_uniform(r.width(), r.height());
        let stays = if mods & 4 != 0 { Point::new(0.5, 0.5) } else { Point::new(1. - g.x, 1. - g.y) };
        Some((frame, g, stays))
    }

    pub fn start(&mut self, doc: &mut Store) {
        self.gesture = Some(doc.begin_gesture(&[self.id]));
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

    fn preview(&self, doc: &mut Store, at: Point, mods: u8) -> Result<(), String> {
        let id = self.id;
        let ty = doc.tree().ty_of(id).ok_or("selection removed")?.name();
        if let Action::Radius(i) = self.action {
            let rect = Boxes::default().get(doc, id).ok_or("missing rectangle bounds")?;
            let (corner, inward) = corner(rect, i);
            let delta = self.inverse * at - corner;
            let r = (delta.dot(inward) * 0.5).clamp(0., rect.width().min(rect.height()) * 0.5);
            for (j, key) in RADII.into_iter().enumerate() {
                if mods & 4 != 0 && i != j {
                    continue;
                }
                if num(doc, id, key).is_some_and(|old| (old - r).abs() < 1e-9) {
                    continue;
                }
                if let Err(reason) = doc.preview_target(id, key.parse().unwrap(), Value::Number(r)) {
                    log::debug!("{id}.{key}: {reason}");
                }
            }
            return Ok(());
        }
        let mut put = |key: &str, value: f64| {
            let path = key.parse().unwrap();
            if !value.is_finite() {
                return Err("invalid transform".into());
            }
            if matches!(doc.handle(id, path), Handle::Locked(_)) {
                return Ok(());
            }
            doc.preview_target(id, path, Value::Number(value))
        };
        let r = self.rect;
        let origin = if let Action::Resize(g) = self.action {
            let anchor = if mods & 4 != 0 {
                r.center()
            } else {
                Point::new(r.x1 - g.x * r.width(), r.y1 - g.y * r.height())
            };
            let delta = self.inverse * at - self.inverse * self.start;
            let factor = |g: f64, d: f64, size: f64| {
                if g == 0.5 {
                    1.
                } else {
                    1. + d / ((g - 0.5) * size * if mods & 4 != 0 { 1. } else { 2. })
                }
            };
            let mut x = factor(g.x, delta.x, r.width());
            let mut y = factor(g.y, delta.y, r.height());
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
            let floor = |f: f64, size: f64| f.abs().max(1. / size.max(1.)).copysign(f);
            x = if self.can[0] { floor(x, r.width()) } else { 1. };
            y = if self.can[1] { floor(y, r.height()) } else { 1. };
            let sized = matches!(ty, "rect" | "raster" | "ellipse");
            if sized {
                let round = |d: f64| (d * 1e6).round() / 1e6;
                if ty == "ellipse" {
                    put("radius.rx", round(r.width() * x.abs() / 2.))?;
                    put("radius.ry", round(r.height() * y.abs() / 2.))?;
                } else {
                    put("size.w", round(r.width() * x.abs()))?;
                    put("size.h", round(r.height() * y.abs()))?;
                }
            }
            put("transform2d.sx", self.scale.x * if sized { x.signum() } else { x })?;
            put("transform2d.sy", self.scale.y * if sized { y.signum() } else { y })?;
            self.local * Point::new(anchor.x * (1. - x), anchor.y * (1. - y))
        } else {
            let parent = self.local * self.inverse;
            let center = self.local * r.center();
            let a = parent * self.start - center;
            let b = parent * at - center;
            let mut rot = self.rot + a.cross(b).atan2(a.dot(b));
            if mods & 1 != 0 {
                let step = std::f64::consts::PI / 12.;
                rot = (rot / step).round() * step;
            }
            put("transform2d.rot", rot)?;
            center + (Affine::rotate(rot - self.rot) * (self.local * Point::ORIGIN - center).to_point()).to_vec2()
        };
        put("transform2d.x", origin.x)?;
        put("transform2d.y", origin.y)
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
            },
            Actor::Human,
            now,
        ) {
            log::warn!("Cannot commit transform: {e:?}");
        }
    }
}
