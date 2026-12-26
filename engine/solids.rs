//! The solids of a 3D page: what is drawn of each mesh, and where a ray meets
//! it. Drawing and asking use the same triangles.
use crate::forward::Geometry;
use glam::{DAffine3, DVec3, Vec3, Vec4};
use iron_document::{NodeId, Store, Value};
use iron_document::tables::HashMap;
use std::{cell::OnceCell, rc::Rc};

const MIN_INDEXED_POSITIONS: usize = 9;
const MAX_INDEXED_POSITIONS: usize = 3_000_000;
const MIN_INDEXED_INDICES: usize = 3;
const MAX_INDEXED_INDICES: usize = 6_000_000;
const INDEXED_NAME: &'static str = "indexed";

/// A geometry and, once something asks, a tree over its triangles. Primitives
/// share one.
#[derive(Clone)]
pub struct Shape {
    pub plane: Option<Vec4>,
    pub cap: Option<Rc<Shape>>,
    pub geometry: Rc<Geometry>,
    lo: Vec3,
    hi: Vec3,
    tree: Rc<OnceCell<Tree>>,
}

#[derive(Clone)]
pub struct Model {
    pub asset: String,
    pub data: Option<Value>,
    /// The hash of the image it shows.
    pub photo: Option<String>,
    pub shape: Rc<Shape>,
}

/// The longest side of an image, px.
pub const MAX_SIDE: u32 = 4096;

fn get(doc: &Store, id: NodeId, key: &str) -> Option<Value> {
    doc.resolved(id, key.parse().unwrap())
}

/// Per read of the world. The document owns the columns throughout this
/// traversal. Only shared source columns can match, never an authored key.
#[derive(Default)]
pub struct Copies(HashMap<[usize; 5], Rc<Shape>>);

impl Copies {
    fn key(data: &Value) -> Option<[usize; 5]> {
        let mut key = [0; 5];
        for (slot, name) in key.iter_mut().zip(["positions","indices","normals","colors","uvs"]) {
            if let Some(value) = data.field(name) {
                let (column, _) = value.as_series()?;
                *slot = std::sync::Arc::as_ptr(column).cast::<f64>() as usize;
            }
        }
        Some(key)
    }
}

impl Model {
    /// `old` is kept if nothing it was made from changed.
    pub fn read(
        doc: &Store,
        id: NodeId,
        ty: &str,
        old: Option<Model>,
        primitives: &mut HashMap<String, Rc<Shape>>,
        copies: &mut Copies,
    ) -> Result<Self, String> {
        let asset = if ty == "line3" {
            "line3".to_owned()
        } else {
            let named = get(doc, id, "mesh.asset");
            named.as_ref().and_then(|v| v.as_str()).unwrap_or("torus").to_owned()
        };
        let data = match asset.as_str() {
            INDEXED_NAME => get(doc, id, "mesh.geometry"),
            "line3" => get(doc, id, "line3.points"),
            "image" => Some(plane(doc, id)?),
            _ => get(doc, id, "mesh.geometry").filter(|v| v.field("clip").is_some()),
        };
        // Independently scheduled surface and section jobs can finish in
        // different frames. Never draw or pick a mixed pair.
        if let Some(value) = data.as_ref()
            && let Some(clip) = value.field("clip")
            && let Some(surface) = value.field("surface")
            && surface.field("revision") != clip.field("revision")
        {
            return old.filter(|m| m.asset == asset).ok_or_else(|| format!("{id}: waiting for matching surface and section revisions"));
        }
        let photo = (asset == "image")
            .then(|| {
                let hash = get(doc, id, "mesh.image").and_then(|v| v.as_asset()?.hash().map(str::to_owned));
                hash.ok_or_else(|| format!("{id}.mesh.image is not a valid image asset"))
            })
            .transpose()?;
        let key = data.as_ref().filter(|v| asset == INDEXED_NAME && v.field("clip").is_none() && v.field("surface").is_none()).and_then(Copies::key);
        if let Some(shape) = key.and_then(|k| copies.0.get(&k)) {
            return Ok(Self { asset, data, photo, shape: shape.clone() });
        }
        if let Some(old) = old.as_ref().filter(|old| old.asset == asset && old.data == data).cloned() {
            if let Some(k) = key { copies.0.insert(k, old.shape.clone()); }
            return Ok(Self { photo, ..old });
        }
        let surface = |v: &Value| v.field("surface").unwrap_or(v).clone();
        let shape = match asset.as_str() {
            INDEXED_NAME => {
                let after = surface(data.as_ref().ok_or_else(|| format!("{id}: missing mesh.geometry"))?);
                let previous = old.as_ref().filter(|m| m.asset == asset);
                let before = previous.and_then(|m| m.data.as_ref()).map(surface);
                let was = before.as_ref().zip(previous.map(|m| &*m.shape.geometry));
                let make = || indexed(&after, was).map_err(|e| format!("invalid indexed geometry: {id}: {e}"));
                if let (Some(prev), Some(before)) = (previous, &before)
                    && ["positions", "indices"].iter().all(|k| before.field(k) == after.field(k))
                {
                    // The synchronization revision can change without any new stream.
                    let geometry = if ["normals", "colors", "uvs"].iter().all(|k| before.field(k) == after.field(k)) {
                        prev.shape.geometry.clone()
                    } else {
                        Rc::new(make()?)
                    };
                    Rc::new(Shape { geometry, plane: None, cap: None, ..(*prev.shape).clone() })
                } else {
                    Shape::new(make()?)?
                }
            }
            "image" => Shape::new(card(data.as_ref().unwrap()))?,
            "line3" => Shape::new(line(data.as_ref()).ok_or("a 3D line needs two points")?)?,
            _ => match primitives.get(&asset) {
                Some(shape) => shape.clone(),
                None => {
                    let made = if asset == "cylinder" { cylinder() } else { primitive(&asset) };
                    let shape = Shape::new(made)?;
                    primitives.insert(asset.clone(), shape.clone());
                    shape
                }
            },
        };
        let shape = if let Some(clip) = data.as_ref().and_then(|v| v.field("clip")) {
            let error = || format!("{id}: clip.plane needs four finite values and a nonzero normal");
            let (coefficients, _) = clip.field("plane").and_then(Value::as_series).ok_or_else(error)?;
            let [x,y,z,w] = coefficients.as_ref() else { return Err(error()) };
            let plane = Vec4::new(*x as f32, *y as f32, *z as f32, *w as f32);
            if !plane.is_finite() || plane.truncate() == Vec3::ZERO { return Err(error()); }
            let had = old.as_ref().and_then(|m| Some((m.data.as_ref()?.field("clip")?.field("cap")?, &*m.shape.cap.as_ref()?.geometry)));
            let cap = clip.field("cap").map(|v| Shape::new(indexed(v, had)?)).transpose()
                .map_err(|e| format!("{id}: invalid clip.cap: {e}"))?;
            Rc::new(Shape { plane: Some(plane), cap, ..(*shape).clone() })
        } else {
            shape
        };
        if let Some(k) = key { copies.0.insert(k, shape.clone()); }
        Ok(Self { asset, data, photo, shape })
    }
}

/// An image's width and height, px, and its crop: left, top, right and bottom
/// as parts of the whole.
fn plane(doc: &Store, id: NodeId) -> Result<Value, String> {
    let side = |key: &str| {
        let n = get(doc, id, key).and_then(|v| v.as_f64());
        let whole = |n: &f64| n.fract() == 0. && (1. ..=MAX_SIDE as f64).contains(n);
        n.filter(whole).ok_or_else(|| format!("{id}.{key} is not an image size"))
    };
    let size = [side("mesh.image_width")?, side("mesh.image_height")?];
    let crop = iron_document::crop::crop_of(doc, id)?;
    Ok(Value::List(size.into_iter().chain(crop).map(Value::Number).collect()))
}

/// A picture on the XY plane, facing +Z, centred on the origin. The whole
/// image is 2 units on its longer side. A crop keeps its scale. A vertex's
/// place in the picture stands where a lit solid has its normal.
fn card(data: &Value) -> Geometry {
    let Value::List(n) = data else { unreachable!("made by plane") };
    let n: Vec<f64> = n.iter().filter_map(Value::as_f64).collect();
    let [w, h, l, t, r, b] = n[..] else { unreachable!("made by plane") };
    let unit = 2. / w.max(h);
    let half = [(r - l) * w * unit / 2., (b - t) * h * unit / 2.];
    let corner = |x: f64, y: f64| {
        let u = if x < 0. { l } else { r };
        let v = if y > 0. { t } else { b };
        [x * half[0], y * half[1], 0., u, v, 0., 1., 1., 1., 1.].map(|n| n as f32)
    };
    Geometry::of(&[corner(-1., 1.), corner(1., 1.), corner(1., -1.), corner(-1., -1.)], vec![1, 0, 3, 1, 3, 2], false)
}

/// A 2D page standing in a 3D one: its corner on the node's origin, down and to
/// the right, facing +Z. Sizes are in document px.
pub fn sheet(width: f64, height: f64) -> Geometry {
    let (w, h) = ((width / crate::stage::PX_PER_UNIT) as f32, (height / crate::stage::PX_PER_UNIT) as f32);
    let corner = |u: f32, v: f32| [w * u, -h * v, 0., u, v, 0., 1., 1., 1., 1.];
    Geometry::of(&[corner(0., 0.), corner(1., 0.), corner(1., 1.), corner(0., 1.)], vec![1, 0, 3, 1, 3, 2], false)
}

fn line(points: Option<&Value>) -> Option<Geometry> {
    let points = points?.as_series()?.0;
    if points.len() < 6 {
        return None;
    }
    let vertex = |p: &[f64]| [p[0] as f32, p[1] as f32, p[2] as f32, 0., 0., 1., 1., 1., 1., 1.];
    let vertices: Vec<_> = points.chunks_exact(3).map(vertex).collect();
    let indices = (1..vertices.len() as u32).flat_map(|i| [i - 1, i]).collect();
    Some(Geometry::of(&vertices, indices, true))
}

/// Triangles from a `mesh.geometry` record, or why it is not one. `before` is
/// what it was and the triangles made from that: parts that are the same are
/// not looked at again.
pub fn indexed(value: &Value, before: Option<(&Value, &Geometry)>) -> Result<Geometry, String> {
    if !matches!(value, Value::Record { .. }) {
        return Err("mesh.geometry must be a record".into());
    }
    let field = |name: &str| match value.field(name) {
        None => Ok(None),
        Some(v) => match v.as_series() {
            Some((s, _)) => Ok(Some(s)),
            None => Err(format!("geometry.{name} must be a numeric series")),
        },
    };
    let need = |name: &str| field(name)?.ok_or_else(|| format!("geometry.{name} must be a numeric series"));
    let same = |names: &[&str]| before.filter(|(was, _)| names.iter().all(|n| was.field(n) == value.field(n))).map(|(_, made)| made);
    let size = |name: &str, len: usize| format!("invalid geometry.{name} length ({len})");
    let triples = |name: &str, s: &[f64]| -> Result<Rc<Vec<[f32; 3]>>, String> {
        let made: Vec<_> = s.chunks_exact(3).map(|p| [p[0] as f32, p[1] as f32, p[2] as f32]).collect();
        match made.iter().flatten().all(|v| v.is_finite()) {
            true => Ok(Rc::new(made)),
            false => Err(format!("geometry.{name} contains non-finite f32 values")),
        }
    };
    let positions = need("positions")?;
    if !(MIN_INDEXED_POSITIONS..=MAX_INDEXED_POSITIONS).contains(&positions.len()) || positions.len() % 3 != 0 {
        return Err(size("positions", positions.len()));
    }
    let raw = need("indices")?;
    if !(MIN_INDEXED_INDICES..=MAX_INDEXED_INDICES).contains(&raw.len()) || raw.len() % 3 != 0 {
        return Err(size("indices", raw.len()));
    }
    let count = positions.len() / 3;
    let points = match same(&["positions"]) {
        Some(made) => made.points.clone(),
        None => triples("positions", positions)?,
    };
    let indices = match same(&["indices"]) {
        Some(made) if made.points.len() <= count => made.indices.clone(),
        _ => {
            for &i in raw.iter() {
                if !i.is_finite() || i < 0. || i.fract() != 0. {
                    return Err("geometry.indices must contain non-negative integer vertex indices".into());
                }
                if i >= count as f64 {
                    return Err(format!("geometry.indices vertex index {i} out of range (vertices: {count})"));
                }
            }
            Rc::new(raw.iter().map(|&i| i as u32).collect())
        }
    };
    let normals = if let Some(given) = field("normals")? {
        if given.len() != positions.len() {
            return Err(size("normals", given.len()));
        }
        match same(&["normals"]) {
            Some(made) => made.normals.clone(),
            None => triples("normals", given)?,
        }
    } else if let Some(made) = same(&["normals", "positions", "indices"]) {
        made.normals.clone()
    } else {
        let mut normals = vec![Vec3::ZERO; count];
        for t in indices.chunks_exact(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| Vec3::from(points[i as usize]));
            let cross = (b - a).cross(c - a);
            for i in t {
                normals[*i as usize] += cross;
            }
        }
        Rc::new(normals.into_iter().map(|n| n.normalize_or_zero().to_array()).collect())
    };
    if let Some(uvs) = field("uvs")? {
        if uvs.len() != count * 2 {
            return Err(size("uvs", uvs.len()));
        }
        if !uvs.iter().all(|v| (*v as f32).is_finite()) {
            return Err("geometry.uvs contains non-finite f32 values".into());
        }
    }
    let colors = match field("colors")? {
        Some(c) if c.len() != count * 4 => return Err(size("colors", c.len())),
        given => match (same(&["colors"]), given) {
            (Some(made), _) if made.colors.len() == count => made.colors.clone(),
            (_, None) => Rc::new(vec![[1.; 4]; count]),
            (_, Some(c)) => {
                if !c.iter().all(|v| (0. ..=1.).contains(v)) {
                    return Err("geometry.colors values must be in [0, 1]".into());
                }
                Rc::new(c.chunks_exact(4).map(|c| [c[0] as f32, c[1] as f32, c[2] as f32, c[3] as f32]).collect())
            }
        },
    };
    Ok(Geometry { points, normals, colors, indices, lines: false })
}

/// Where a ray meets a solid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// In lengths of the ray's direction.
    pub distance: f64,
    pub triangle: usize,
}

pub use crate::stage::Ray;

impl Ray {
    pub fn at(&self, distance: f64) -> DVec3 {
        self.origin + self.direction * distance
    }
    /// Where the ray enters a box, if it does before `far`.
    pub fn enters(&self, lo: DVec3, hi: DVec3, far: f64) -> Option<f64> {
        let (mut near, mut far) = (0f64, far);
        for i in 0..3 {
            let (o, d) = (self.origin[i], self.direction[i]);
            if d == 0. {
                if o < lo[i] || o > hi[i] {
                    return None;
                }
                continue;
            }
            let (a, b) = ((lo[i] - o) / d, (hi[i] - o) / d);
            near = near.max(a.min(b));
            far = far.min(a.max(b));
        }
        (near <= far).then_some(near)
    }
    /// Where the ray crosses a triangle, from either side.
    fn crosses(&self, [a, b, c]: [DVec3; 3]) -> Option<f64> {
        let (edge, other) = (b - a, c - a);
        let cross = self.direction.cross(other);
        let det = edge.dot(cross);
        if det.abs() <= 1e-12 * edge.length() * other.length() * self.direction.length() {
            return None;
        }
        let from = self.origin - a;
        let u = from.dot(cross) / det;
        let normal = from.cross(edge);
        let v = self.direction.dot(normal) / det;
        let t = other.dot(normal) / det;
        // Rays along a shared edge meet one side or the other.
        let slack = 1e-9;
        (u >= -slack && v >= -slack && u + v <= 1. + slack && t >= 0. && t.is_finite()).then_some(t)
    }
}

/// Boxes round triangles, halved until a few are left. A node's second child
/// follows its first's whole subtree.
struct Tree {
    nodes: Vec<Bough>,
    order: Vec<u32>,
}
struct Bough {
    lo: Vec3,
    hi: Vec3,
    /// A leaf's triangles in `order`, or where the second child is.
    start: u32,
    count: u32,
}
const LEAF: usize = 4;

impl Tree {
    fn new(shape: &Shape) -> Self {
        let n = shape.geometry.indices.len() / 3;
        let boxes: Vec<_> = (0..n)
            .map(|i| {
                let [a, b, c] = shape.triangle(i);
                (a.min(b).min(c), a.max(b).max(c))
            })
            .collect();
        let mut tree = Self { nodes: Vec::with_capacity(n), order: (0..n as u32).collect() };
        tree.split(&boxes, 0, n);
        tree
    }
    fn split(&mut self, boxes: &[(Vec3, Vec3)], start: usize, end: usize) {
        let part = &mut self.order[start..end];
        let whole = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        let (lo, hi) = part.iter().map(|&i| boxes[i as usize]).fold(whole, |a, b| (a.0.min(b.0), a.1.max(b.1)));
        let me = self.nodes.len();
        self.nodes.push(Bough { lo, hi, start: start as u32, count: (end - start) as u32 });
        if end - start <= LEAF {
            return;
        }
        let size = hi - lo;
        let axis = if size.x >= size.y && size.x >= size.z { 0 } else if size.y >= size.z { 1 } else { 2 };
        let middle = |i: &u32| {
            let (lo, hi) = boxes[*i as usize];
            lo[axis] + hi[axis]
        };
        let half = part.len() / 2;
        part.select_nth_unstable_by(half, |a, b| middle(a).total_cmp(&middle(b)));
        self.split(boxes, start, start + half);
        let second = self.nodes.len() as u32;
        self.split(boxes, start + half, end);
        self.nodes[me] = Bough { lo, hi, start: second, count: 0 };
    }
}

impl Shape {
    pub fn new(geometry: Geometry) -> Result<Rc<Self>, String> {
        let whole = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        // Vertices no triangle uses are neither seen nor hit.
        let used = geometry.indices.iter().map(|&i| Vec3::from(geometry.points[i as usize]));
        let (lo, hi) = used.fold(whole, |(lo, hi), p| (lo.min(p), hi.max(p)));
        if !geometry.points.iter().flatten().all(|v| v.is_finite()) || !lo.is_finite() {
            return Err("its geometry is not finite".into());
        }
        Ok(Rc::new(Self { geometry: Rc::new(geometry), lo, hi, tree: Rc::default(), plane: None, cap: None }))
    }
    pub fn center(&self) -> Vec3 {
        (self.lo + self.hi) * 0.5
    }
    pub fn half(&self) -> Vec3 {
        (self.hi - self.lo) * 0.5
    }
    fn triangle(&self, i: usize) -> [Vec3; 3] {
        [0, 1, 2].map(|j| Vec3::from(self.geometry.points[self.geometry.indices[i * 3 + j] as usize]))
    }
    /// The box round it as posed. A turned box holds more than the shape.
    pub fn around(&self, pose: &DAffine3) -> Option<(DVec3, DVec3)> {
        let center = pose.transform_point3(self.center().as_dvec3());
        let half = self.half().as_dvec3();
        let m = pose.matrix3;
        let reach = m.x_axis.abs() * half.x + m.y_axis.abs() * half.y + m.z_axis.abs() * half.z;
        (center.is_finite() && reach.is_finite()).then_some((center - reach, center + reach))
    }
    /// The box its points fill as posed.
    pub fn fills(&self, pose: &DAffine3) -> (DVec3, DVec3) {
        let whole = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        let m = pose.matrix3;
        // Unturned, its own box is exact.
        let straight = [m.x_axis, m.y_axis, m.z_axis].iter().all(|a| a.to_array().iter().filter(|x| **x != 0.).count() <= 1);
        if straight && let Some(r) = self.around(pose) {
            return r;
        }
        let used = self.geometry.indices.iter().map(|&i| {
            pose.transform_point3(Vec3::from(self.geometry.points[i as usize]).as_dvec3())
        });
        used.fold(whole, |(lo, hi), p| (lo.min(p), hi.max(p)))
    }
    /// The nearest triangle along a ray, the first of those as near.
    pub fn hit(&self, pose: &DAffine3, ray: &Ray) -> Option<Hit> {
        if self.geometry.lines {
            return None;
        }
        // An affine keeps distances along a ray, counted in its direction. A
        // flattened solid has no way back, so its triangles are all tried.
        let back = pose.inverse();
        let own = Ray { origin: back.transform_point3(ray.origin), direction: back.transform_vector3(ray.direction) };
        // The section belongs to this solid. Its faces follow the surface's.
        let mut best = self.cap.as_ref().and_then(|cap| cap.hit(pose, ray)).map(|mut h| {
            h.triangle += self.geometry.indices.len() / 3;
            h
        });
        let mut try_one = |i: usize| {
            let t = ray.crosses(self.triangle(i).map(|p| pose.transform_point3(p.as_dvec3())));
            let nearer = |b: &Hit, t: f64| t < b.distance || t == b.distance && i < b.triangle;
            if let Some(distance) = t.filter(|&t| best.as_ref().is_none_or(|b| nearer(b, t)))
                && self.plane.is_none_or(|p| p.as_dvec4().dot((own.origin + own.direction * distance).extend(1.)) >= 0.)
            {
                best = Some(Hit { distance, triangle: i });
            }
            best.map_or(f64::INFINITY, |b| b.distance)
        };
        if !own.origin.is_finite() || !own.direction.is_finite() {
            (0..self.geometry.indices.len() / 3).for_each(|i| {
                try_one(i);
            });
            return best;
        }
        let tree = self.tree.get_or_init(|| Tree::new(self));
        let slack = (self.half().as_dvec3() * 1e-6).max_element().max(1e-9);
        let enters = |n: usize, far: f64| {
            let n = &tree.nodes[n];
            own.enters(n.lo.as_dvec3() - slack, n.hi.as_dvec3() + slack, far)
        };
        let mut far = f64::INFINITY;
        let mut open: Vec<_> = enters(0, far).map(|t| (t, 0)).into_iter().collect();
        while let Some((t, at)) = open.pop() {
            if t > far {
                continue;
            }
            let n = &tree.nodes[at];
            if n.count > 0 {
                for &i in &tree.order[n.start as usize..][..n.count as usize] {
                    far = try_one(i as usize);
                }
                continue;
            }
            let mut next = [at + 1, n.start as usize].map(|c| enters(c, far).map(|t| (t, c)));
            // The nearer one goes last, to be tried first.
            if next[0].zip(next[1]).is_some_and(|(a, b)| a.0 < b.0) {
                next.swap(0, 1);
            }
            open.extend(next.into_iter().flatten());
        }
        best
    }
}

/// A unit cylinder along y, its caps with their own normals.
pub fn cylinder() -> Geometry {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for (y, cap) in [(-0.5, false), (0.5, false), (0.5, true), (-0.5, true)] {
        let base = vertices.len() as u32;
        for i in 0..if cap { 24 } else { 25 } {
            let (z, x) = (i as f32 * (std::f32::consts::TAU / 24.)).sin_cos();
            let [a, b, c] = if cap { [0., 2. * y, 0.] } else { [x, 0., z] };
            vertices.push([x * 0.5, y, z * 0.5, a, b, c, 1., 1., 1., 1.]);
        }
        if base == 0 {
            for i in 0..24 {
                indices.extend([i, i + 25, i + 1, i + 25, i + 26, i + 1]);
            }
        } else if cap {
            for i in base + 1..base + 23 {
                indices.extend(if y > 0. {
                    [base, i + 1, i]
                } else {
                    [base, i, i + 1]
                });
            }
        }
    }
    Geometry::of(&vertices, indices, false)
}

// A patch has outward winding along du × dv. Duplicate cube corners so
// each face retains its flat normal, and close both curved seams.
fn primitive(asset: &str) -> Geometry {
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    let mut patch = |cols: u32, rows: u32, point: &dyn Fn(f32, f32) -> (Vec3, Vec3)| {
        let base = vertices.len() as u32;
        for j in 0..=rows {
            for i in 0..=cols {
                let (p, n) = point(i as f32 / cols as f32, j as f32 / rows as f32);
                vertices.push([p.x, p.y, p.z, n.x, n.y, n.z, 1., 1., 1., 1.]);
                if i < cols && j < rows {
                    let a = base + j * (cols + 1) + i;
                    let b = a + cols + 1;
                    indices.extend([a, a + 1, b, b, a + 1, b + 1]);
                }
            }
        }
    };
    if asset == "cube" {
        for n in [
            Vec3::X,
            Vec3::Y,
            Vec3::Z,
            Vec3::NEG_X,
            Vec3::NEG_Y,
            Vec3::NEG_Z,
        ] {
            let x = if n.x == 0. { Vec3::X } else { Vec3::Y };
            let y = n.cross(x);
            patch(1, 1, &|u, v| (n * 0.5 + x * (u - 0.5) + y * (v - 0.5), n));
        }
    } else {
        use std::f32::consts::{PI, TAU};
        patch(32, 16, &|u, v| {
            let (s, c) = (u * TAU).sin_cos();
            let radial = Vec3::new(c, 0., -s);
            let sphere = asset == "sphere";
            let (t, r) = if sphere {
                ((v - 0.5) * PI).sin_cos()
            } else {
                (v * TAU).sin_cos()
            };
            let n = radial * r + Vec3::Y * t;
            (
                if sphere {
                    n * 0.5
                } else {
                    radial * 0.75 + n * 0.25
                },
                n,
            )
        });
    }
    Geometry::of(&vertices, indices, false)
}
