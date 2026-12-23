//! The handles on what is selected in a 3D view: arrows and squares move it,
//! rings turn it, blocks scale it. All in the world's directions but scaling,
//! which is along the node's own.
use crate::stage::{Ray, Stage, pose};
use glam::{DAffine3, DQuat, DVec3, EulerRot};
use iron_document::{Leaf, NodeId, Store, Value, composition, handle::Handle};
use kurbo::{BezPath, ParamCurveNearest, Point, Shape};
use std::f64::consts::{PI, TAU};

/// Lengths in CSS px.
const RING: f64 = 75.;
const OUTER: f64 = 90.;
const ARROW: f64 = 112.;
const BLOCK: f64 = 52.;
const SQUARE: (f64, f64) = (18., 36.);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    /// Along an axis.
    Move(usize),
    /// Across the plane an axis is square to.
    Slide(usize),
    Turn(usize),
    /// About the line of sight.
    Roll,
    Scale(usize),
}
impl Part {
    fn axis(self) -> Option<usize> {
        match self {
            Self::Move(i) | Self::Slide(i) | Self::Turn(i) | Self::Scale(i) => Some(i),
            Self::Roll => None,
        }
    }
    pub fn verb(self) -> &'static str {
        match self {
            Self::Move(_) | Self::Slide(_) => "move",
            Self::Turn(_) | Self::Roll => "rotate",
            Self::Scale(_) => "scale",
        }
    }
}

/// One node as it was when a drag began.
#[derive(Clone)]
struct Start {
    id: NodeId,
    /// Its parent's place in the world.
    parent: DAffine3,
    pos: DVec3,
    angles: DVec3,
    scale: DVec3,
}

/// A drag of one part, or of the nodes themselves (`part` is None).
pub struct Drag {
    pub part: Option<Part>,
    pub stage: Stage,
    starts: Vec<Start>,
    written: std::collections::BTreeSet<Leaf>,
    pivot: DVec3,
    axis: DVec3,
    from: Grab,
    /// Turned so far, so a drag can go round more than once.
    turned: f64,
    last: f64,
    pub moved: bool,
}
#[derive(Clone, Copy)]
enum Grab {
    /// A distance along the axis.
    Line(f64),
    /// A point on the plane square to it.
    Plane(DVec3),
}

pub struct Shape2 {
    pub path: BezPath,
    /// Filled when None.
    pub width: Option<f64>,
    pub color: [f32; 4],
}

const POS: [&str; 3] = ["transform3d.x", "transform3d.y", "transform3d.z"];
const ROT: [&str; 3] = ["transform3d.rx", "transform3d.ry", "transform3d.rz"];
const SCALE: [&str; 3] = ["transform3d.sx", "transform3d.sy", "transform3d.sz"];

fn vec3(doc: &Store, id: NodeId, keys: [&str; 3], default: f64) -> DVec3 {
    DVec3::from_array(keys.map(|k| doc.resolved(id, k.parse().unwrap()).and_then(|v| v.as_f64()).unwrap_or(default)))
}
fn free(doc: &Store, id: NodeId, key: &str) -> bool {
    !matches!(doc.handle(id, key.parse().unwrap()), Handle::Locked(_))
}
fn axis(i: usize) -> DVec3 {
    DVec3::AXES[i]
}
/// Two directions square to one.
fn beside(n: DVec3) -> (DVec3, DVec3) {
    n.any_orthonormal_pair()
}

impl Start {
    fn read(doc: &Store, id: NodeId) -> Self {
        let tree = doc.tree();
        let above = tree.parent_of(id).filter(|&p| composition::dims(tree, p).is_none());
        let turn = vec3(doc, id, ROT, 0.);
        Self {
            id,
            parent: above.map_or(DAffine3::IDENTITY, |p| pose(doc, p)),
            pos: vec3(doc, id, POS, 0.),
            angles: turn,
            scale: vec3(doc, id, SCALE, 1.),
        }
    }
    fn turn(&self) -> DQuat {
        DQuat::from_euler(EulerRot::XYZ, self.angles.x, self.angles.y, self.angles.z)
    }
    fn at(&self) -> DVec3 {
        self.parent.transform_point3(self.pos)
    }
    fn held(&self) -> DQuat {
        self.parent.to_scale_rotation_translation().1
    }
}

/// Whether a node can stand in a 3D page.
pub fn stands(doc: &Store, id: NodeId) -> bool {
    doc.tree().has(id, iron_document::FacetKind::Transform3d)
}

pub fn movable(doc: &Store, id: NodeId) -> bool {
    stands(doc, id) && POS.into_iter().any(|key| free(doc, id, key))
}

pub struct Gizmo<'a> {
    stage: &'a Stage,
    pivot: DVec3,
    /// World units per CSS px at the pivot.
    unit: f64,
    /// A lone node's own directions.
    own: Option<DQuat>,
    parts: Vec<Part>,
    dpr: f64,
}

impl<'a> Gizmo<'a> {
    pub fn on(doc: &Store, stage: &'a Stage, ids: &[NodeId], dpr: f64) -> Option<Self> {
        if ids.is_empty() { return None; }
        let starts: Vec<_> = ids.iter().map(|&id| Start::read(doc, id)).collect();
        let pivot = starts.iter().map(Start::at).sum::<DVec3>() / starts.len() as f64;
        let unit = stage.pixel(pivot)? * dpr;
        let sight = stage.toward(pivot);
        let own = (starts.len() == 1).then(|| starts[0].held() * starts[0].turn());
        let all = |key: &str| ids.iter().all(|&id| free(doc, id, key));
        let mut parts = vec![];
        let turns = ROT.into_iter().all(all);
        // A world arrow can move several local axes under a rotated parent.
        let moves = [0, 1, 2].map(|i| starts.iter().all(|s| {
            let delta = s.parent.inverse().transform_vector3(axis(i));
            (0..3).all(|j| delta[j].abs() < 1e-12 || free(doc, s.id, POS[j]))
        }));
        if let Some(q) = own {
            parts.extend((0..3).filter(|&i| all(SCALE[i]) && (q * axis(i)).dot(sight).abs() < 0.97).map(Part::Scale));
        }
        parts.extend((0..3).filter(|&i| moves[(i+1)%3] && moves[(i+2)%3] && axis(i).dot(sight).abs() > 0.2).map(Part::Slide));
        parts.extend((0..3).filter(|&i| moves[i] && axis(i).dot(sight).abs() < 0.97).map(Part::Move));
        // Several nodes turn about the middle, which moves them too.
        if turns && (moves.into_iter().all(|m| m) || ids.len() == 1) {
            parts.extend((0..3).map(Part::Turn));
            parts.push(Part::Roll);
        }
        Some(Self { stage, pivot, unit, own, parts, dpr })
    }

    fn along(&self, part: Part) -> DVec3 {
        match (part, self.own) {
            (Part::Scale(i), Some(q)) => q * axis(i),
            (Part::Roll, _) => self.stage.toward(self.pivot),
            (part, _) => axis(part.axis().unwrap_or(0)),
        }
    }

    fn point(&self, d: DVec3, px: f64) -> DVec3 {
        self.pivot + d * px * self.unit
    }

    /// A ring's near half, or all of it.
    fn ring(&self, normal: DVec3, px: f64, all: bool) -> BezPath {
        let sight = self.stage.toward(self.pivot);
        let mut path = BezPath::new();
        let (a, b) = beside(normal);
        let spot = |k: usize| {
            let (s, c) = (k as f64 / 64. * TAU).sin_cos();
            a * c + b * s
        };
        for k in 0..64 {
            let (p, q) = (spot(k), spot(k + 1));
            if all || (p + q).dot(sight) < 0.05 {
                self.stage.line(&mut path, self.point(p, px), self.point(q, px));
            }
        }
        path
    }

    fn outline(&self, part: Part, whole: bool) -> BezPath {
        let d = self.along(part);
        let mut path = BezPath::new();
        match part {
            Part::Move(_) => self.stage.line(&mut path, self.pivot, self.point(d, ARROW)),
            Part::Scale(_) => self.stage.line(&mut path, self.pivot, self.point(d, BLOCK)),
            Part::Slide(i) => {
                let (u, v) = (axis((i + 1) % 3), axis((i + 2) % 3));
                let (near, far) = SQUARE;
                let corner = |x, y| self.stage.project(self.pivot + (u * x + v * y) * self.unit);
                let corners = [corner(near, near), corner(far, near), corner(far, far), corner(near, far)];
                if let [Some(a), Some(b), Some(c), Some(d)] = corners {
                    path.move_to(a);
                    [b, c, d].into_iter().for_each(|p| path.line_to(p));
                    path.close_path();
                }
            }
            Part::Turn(_) => path = self.ring(d, RING, whole),
            Part::Roll => path = self.ring(d, OUTER, true),
        }
        path
    }

    /// The part under the pointer.
    pub fn hit(&self, at: Point) -> Option<Part> {
        let reach = 6. * self.dpr;
        let distance = |part: &Part| {
            let path = self.outline(*part, false);
            let (tip, filled) = match part {
                Part::Move(_) => (Some(ARROW), false),
                Part::Scale(_) => (Some(BLOCK), false),
                Part::Slide(_) => (None, true),
                _ => (None, false),
            };
            if filled && path.contains(at) {
                return Some(0.);
            }
            if let Some(px) = tip {
                let end = self.stage.project(self.point(self.along(*part), px))?;
                // A block is its end alone. An arrow's line counts past the middle.
                if at.distance(end) < reach * 1.3 || matches!(part, Part::Scale(_)) {
                    return Some(at.distance(end));
                }
                let middle = self.stage.project(self.pivot)?;
                if at.distance(middle) < 14. * self.dpr {
                    return None;
                }
            }
            path.segments().map(|s| s.nearest(at, 0.1).distance_sq).min_by(f64::total_cmp).map(f64::sqrt)
        };
        self.parts.iter().copied().find(|p| distance(p).is_some_and(|d| d <= reach))
    }

    /// What to draw, with the part held or under the pointer lit. A held part
    /// is drawn alone.
    pub fn shapes(&self, lit: Option<Part>, held: bool) -> Vec<Shape2> {
        const COLORS: [[f32; 3]; 3] = [[0.90, 0.26, 0.30], [0.27, 0.66, 0.22], [0.16, 0.47, 0.90]];
        let mut out = vec![];
        for &part in self.parts.iter().rev() {
            let hot = lit == Some(part);
            if held && !hot {
                continue;
            }
            let [r, g, b] = part.axis().map_or([0.55; 3], |i| COLORS[i]);
            let color = if hot { [1., 0.72, 0.1, 1.] } else { [r, g, b, 0.95] };
            let path = self.outline(part, held);
            let width = (if hot { 4. } else { 2.5 }) * self.dpr;
            if let Part::Slide(_) = part {
                let [r, g, b, _] = color;
                out.push(Shape2 { path: path.clone(), width: None, color: [r, g, b, 0.45] });
                out.push(Shape2 { path, width: Some(self.dpr), color });
                continue;
            }
            out.push(Shape2 { path, width: Some(width), color });
            let d = self.along(part);
            let Some((from, to)) = (match part {
                Part::Move(_) => Some((ARROW - 1., ARROW)),
                Part::Scale(_) => Some((BLOCK - 1., BLOCK)),
                _ => None,
            })
            .and_then(|(a, b)| self.stage.project(self.point(d, a)).zip(self.stage.project(self.point(d, b)))) else {
                continue;
            };
            let way = (to - from).normalize();
            let way = if way.is_finite() { way } else { kurbo::Vec2::new(0., -1.) };
            let side = kurbo::Vec2::new(-way.y, way.x);
            let k = self.dpr;
            let tip = if let Part::Move(_) = part {
                let mut head = BezPath::new();
                head.move_to(to + way * 12. * k);
                head.line_to(to + side * 6. * k);
                head.line_to(to - side * 6. * k);
                head.close_path();
                head
            } else {
                kurbo::Rect::from_center_size(to, (10. * k, 10. * k)).to_path(0.1)
            };
            out.push(Shape2 { path: tip, width: None, color });
        }
        out
    }
}

impl Drag {
    /// Hold a part of the gizmo.
    pub fn part(doc: &Store, stage: &Stage, ids: &[NodeId], part: Part, at: Point, dpr: f64) -> Option<Self> {
        let g = Gizmo::on(doc, stage, ids, dpr)?;
        let axis = g.along(part);
        let ray = stage.ray(at);
        let from = match part {
            Part::Move(_) | Part::Scale(_) => Grab::Line(ray.nearest(g.pivot, axis)?),
            Part::Slide(_) | Part::Turn(_) | Part::Roll => {
                Grab::Plane(ray.meets(g.pivot, axis).unwrap_or(g.pivot))
            }
        };
        let mut drag = Self::new(doc, stage, ids, g.pivot, axis, from);
        drag.part = Some(part);
        drag.last = drag.angle(&ray, at)?;
        Some(drag)
    }

    /// Hold the nodes themselves by a point on one: they follow the pointer
    /// across the view, or over the ground.
    pub fn body(doc: &Store, stage: &Stage, ids: &[NodeId], at: DVec3, ground: bool) -> Self {
        let normal = if ground { DVec3::Y } else { stage.eye.matrix3.z_axis.normalize_or(DVec3::Z) };
        Self::new(doc, stage, ids, at, normal, Grab::Plane(at))
    }

    fn new(doc: &Store, stage: &Stage, ids: &[NodeId], pivot: DVec3, axis: DVec3, from: Grab) -> Self {
        let starts = ids.iter().map(|&id| Start::read(doc, id)).collect();
        Self { written: Default::default(), part: None, stage: stage.clone(), starts, pivot, axis, from, turned: 0., last: 0., moved: false }
    }

    /// Where round the ring the pointer is.
    fn angle(&self, ray: &Ray, at: Point) -> Option<f64> {
        let sight = self.stage.toward(self.pivot).dot(self.axis);
        if sight.abs() > 0.2 {
            let p = ray.meets(self.pivot, self.axis)? - self.pivot;
            let (u, v) = beside(self.axis);
            return Some(p.dot(v).atan2(p.dot(u)));
        }
        // A ring seen edge on is a line: along it, a radius is a radian.
        let across = self.axis.cross(self.stage.toward(self.pivot)).normalize_or(DVec3::X);
        let (o, p) = (self.stage.project(self.pivot)?, self.stage.project(self.pivot + across * self.stage.pixel(self.pivot)?)?);
        let way = p - o;
        Some(-(at - o).dot(way) / way.hypot2() / RING)
    }

    pub fn ids(&self) -> Vec<NodeId> {
        self.starts.iter().map(|s| s.id).collect()
    }

    /// Follow the pointer. Shift turns by 15° steps.
    pub fn update(&mut self, doc: &mut Store, at: Point, shift: bool) {
        let ray = self.stage.ray(at);
        let (mut shift_by, mut spin, mut grow) = (DVec3::ZERO, DQuat::IDENTITY, None);
        match (self.part, self.from) {
            (Some(Part::Turn(_) | Part::Roll), _) => {
                let Some(now) = self.angle(&ray, at) else { return };
                self.turned += (now - self.last + PI).rem_euclid(TAU) - PI;
                self.last = now;
                let step = PI / 12.;
                let turned = if shift { (self.turned / step).round() * step } else { self.turned };
                spin = DQuat::from_axis_angle(self.axis, turned);
            }
            (part, Grab::Line(from)) => {
                let Some(to) = ray.nearest(self.pivot, self.axis) else { return };
                match part {
                    Some(Part::Scale(i)) => {
                        let by = if from.abs() < 1e-9 { 1. } else { to / from };
                        grow = Some((i, by.max(0.01)));
                    }
                    _ => shift_by = self.axis * (to - from),
                }
            }
            (_, Grab::Plane(from)) => {
                let Some(to) = ray.meets(self.pivot, self.axis) else { return };
                shift_by = to - from;
            }
        }
        if ![shift_by.x, shift_by.y, shift_by.z].iter().all(|n| n.is_finite()) || !spin.is_finite() {
            return;
        }
        self.moved = true;
        let many = self.starts.len() > 1;
        // Decide which source to drive before any preview can move a
        // coupled axis. A previously driven axis can also return to zero.
        let mut targets = std::collections::BTreeMap::new();
        for s in &self.starts {
            let mut put = |keys: [&str; 3], start: DVec3, v: DVec3| {
                for (i, key) in keys.into_iter().enumerate() {
                    let leaf = Leaf { node: s.id, path: key.parse().unwrap() };
                    let delta = (v[i] - start[i]).abs();
                    if delta < 1e-12 && !self.written.contains(&leaf) { continue; }
                    let value = if delta < 1e-12 { start[i] } else { v[i] };
                    let source = match doc.handle(s.id, leaf.path) {
                        Handle::Linear { source, .. } | Handle::Alias { source } => source,
                        Handle::Locked(_) => continue,
                        _ => leaf,
                    };
                    let best = targets.entry(source).or_insert((delta, leaf, value));
                    if delta > best.0 { *best = (delta, leaf, value); }
                }
            };
            if let Some((i, by)) = grow {
                let mut scale = s.scale;
                scale[i] *= by;
                put(SCALE, s.scale, scale);
                continue;
            }
            let turning = matches!(self.part, Some(Part::Turn(_) | Part::Roll));
            if turning {
                let held = s.held();
                let (x, y, z) = (held.inverse() * spin * held * s.turn()).normalize().to_euler(EulerRot::XYZ);
                // Euler angles have two equivalent branches and may
                // contain whole turns. Stay nearest the authored angles.
                let near = |v: DVec3| s.angles + (v - s.angles + DVec3::splat(PI)).rem_euclid(DVec3::splat(TAU)) - DVec3::splat(PI);
                let a = near(DVec3::new(x, y, z));
                let b = near(DVec3::new(x + PI, PI - y, z + PI));
                put(ROT, s.angles, if a.distance_squared(s.angles) <= b.distance_squared(s.angles) { a } else { b });
            }
            if !turning || many {
                let to = self.pivot + spin * (s.at() - self.pivot) + shift_by;
                // What did not move keeps its number exactly.
                let by = s.parent.inverse().transform_vector3(to - s.at());
                put(POS, s.pos, s.pos + by);
            }
        }
        for (_, leaf, value) in targets.into_values() {
            match doc.preview_target(leaf.node, leaf.path, Value::Number(value)) {
                Ok(()) => { self.written.insert(leaf); }
                Err(why) => log::debug!("{leaf}: {why}"),
            }
        }
    }
}
