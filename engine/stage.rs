//! A 3D page as a view shows it, whole in a panel or in a frame on a 2D page:
//! one camera for drawing, pointing and the handles drawn over it.
use glam::{DAffine3, DMat3, DMat4, DVec2, DVec3, DVec4};
use iron_document::{NodeId, Store};
use kurbo::{Affine, BezPath, Point, Rect};

#[derive(Clone, Copy, Debug)]
pub struct Ray {
    pub origin: DVec3,
    pub direction: DVec3,
}
impl Ray {
    /// Where it crosses a plane, ahead of it.
    pub fn meets(&self, at: DVec3, normal: DVec3) -> Option<DVec3> {
        let slope = self.direction.dot(normal);
        let t = (at - self.origin).dot(normal) / slope;
        (slope.abs() > 1e-6 && t >= 0. && t.is_finite()).then(|| self.origin + self.direction * t)
    }
    /// How far along a line it passes nearest, in lengths of `along`.
    pub fn nearest(&self, at: DVec3, along: DVec3) -> Option<f64> {
        let (d, from) = (self.direction, at - self.origin);
        let (aa, ad, dd) = (along.dot(along), along.dot(d), d.dot(d));
        let det = aa * dd - ad * ad;
        let t = (ad * d.dot(from) - dd * along.dot(from)) / det;
        (det > 1e-9 * aa * dd && t.is_finite()).then_some(t)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stage {
    /// The view it is in. Every pixel here is that view's own.
    pub view: String,
    pub page: NodeId,
    /// The embed that shows it, on a 2D page.
    pub frame: Option<NodeId>,
    pub eye: DAffine3,
    /// World to clip space, with a reversed, endless depth.
    clip: DMat4,
    back: DMat4,
    size: DVec2,
    /// The view's pixels to the camera's.
    to_camera: Affine,
    /// Where it shows.
    pub bounds: Rect,
}

impl Stage {
    pub fn new(
        view: String,
        page: NodeId,
        frame: Option<NodeId>,
        eye: DAffine3,
        clip: DMat4,
        size: [u32; 2],
        to_camera: Affine,
    ) -> Option<Self> {
        let size = DVec2::new(size[0] as f64, size[1] as f64);
        let from_camera = to_camera.inverse();
        let bounds = from_camera.transform_rect_bbox(Rect::new(0., 0., size.x, size.y));
        let back = clip.inverse();
        (back.is_finite() && from_camera.is_finite() && size.min_element() > 0.).then_some(Self {
            view,
            page,
            frame,
            eye,
            clip,
            back,
            size,
            to_camera,
            bounds,
        })
    }

    pub fn ray(&self, at: Point) -> Ray {
        let p = self.to_camera * at;
        let (x, y) = (2. * p.x / self.size.x - 1., 1. - 2. * p.y / self.size.y);
        let world = |z: f64| self.back.project_point3(DVec3::new(x, y, z));
        let origin = world(1.);
        Ray { origin, direction: (world(0.5) - origin).normalize_or(self.eye.matrix3.z_axis * -1.) }
    }

    fn seen(&self, c: DVec4) -> Point {
        let at = Point::new((c.x / c.w + 1.) * 0.5 * self.size.x, (1. - c.y / c.w) * 0.5 * self.size.y);
        self.to_camera.inverse() * at
    }

    /// Where a point shows. None behind the camera.
    pub fn project(&self, p: DVec3) -> Option<Point> {
        let c = self.clip * p.extend(1.);
        (c.w > 1e-6).then(|| self.seen(c)).filter(|p| p.is_finite())
    }

    /// Add a line in space, cut where it passes the camera.
    pub fn line(&self, out: &mut BezPath, a: DVec3, b: DVec3) {
        let (mut a, mut b) = (self.clip * a.extend(1.), self.clip * b.extend(1.));
        let near = 1e-3;
        if a.w < near && b.w < near {
            return;
        }
        if a.w < near {
            a = a.lerp(b, (near - a.w) / (b.w - a.w));
        } else if b.w < near {
            b = b.lerp(a, (near - b.w) / (a.w - b.w));
        }
        out.move_to(self.seen(a));
        out.line_to(self.seen(b));
    }

    /// The direction from the camera to a point.
    pub fn toward(&self, p: DVec3) -> DVec3 {
        (p - self.eye.translation).normalize_or(self.eye.matrix3.z_axis * -1.)
    }

    /// How long one of the view's pixels is at a point, in the world.
    pub fn pixel(&self, p: DVec3) -> Option<f64> {
        let a = self.project(p)?;
        let step = 1e-3 * (p - self.eye.translation).length().max(1e-6);
        let b = self.project(p + self.eye.matrix3.x_axis.normalize_or_zero() * step)?;
        Some(step / a.distance(b)).filter(|n| n.is_finite() && *n > 0.)
    }

    /// The view's pixels to a 2D page standing in the world, `corner` at its
    /// node's origin. Its third row is positive in front of the camera.
    pub fn onto(&self, pose: &DAffine3, corner: Point) -> Option<DMat3> {
        let at = |v: DVec3, w: f64| {
            let c = self.clip * v.extend(w);
            let half = self.size * 0.5;
            let camera = DVec3::new(half.x * (c.x + c.w), half.y * (c.w - c.y), c.w);
            let [a, b, c, d, e, f] = self.to_camera.inverse().as_coeffs();
            DMat3::from_cols(DVec3::new(a, b, 0.), DVec3::new(c, d, 0.), DVec3::new(e, f, 1.)) * camera
        };
        let unit = 1. / PX_PER_UNIT;
        let origin = DVec3::new(-corner.x * unit, corner.y * unit, 0.);
        let m = DMat3::from_cols(
            at(pose.matrix3.x_axis * unit, 0.),
            at(pose.matrix3.y_axis * -unit, 0.),
            at(pose.transform_point3(origin), 1.),
        );
        let back = m.inverse();
        (m.determinant().abs() > 1e-12 && back.is_finite()).then_some(back)
    }
}

/// Document px per world unit of a 2D page standing in a 3D one.
pub const PX_PER_UNIT: f64 = 100.;

pub fn pose(doc: &Store, id: NodeId) -> DAffine3 {
    DAffine3::from_cols_array(&doc.world_affine3(id).to_cols())
}

/// The edges of a solid's own box, as posed.
pub fn edges(stage: &Stage, pose: &DAffine3, center: DVec3, half: DVec3) -> BezPath {
    let corner = |k: usize| {
        let side = |bit: usize| if k & bit != 0 { 1. } else { -1. };
        pose.transform_point3(center + half * DVec3::new(side(1), side(2), side(4)))
    };
    let mut out = BezPath::new();
    for (a, bit) in (0..8usize).flat_map(|a| [1, 2, 4].map(|bit| (a, bit))) {
        // A flat solid has one face, not two on top of each other.
        let flat = [(1, half.x), (2, half.y), (4, half.z)].iter().any(|&(b, h)| h == 0. && (b == bit || a & b != 0));
        if a & bit == 0 && !flat {
            stage.line(&mut out, corner(a), corner(a | bit));
        }
    }
    out
}
