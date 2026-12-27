//! One retained scene per open 3D page. Poses follow the document tree.
//! A surface and its optional section cap have independent draw slots.
use super::*;
use crate::forward::{Draw, Frame};
use iron_document::{
    FacetKind as F,
    geom::{Affine3, Pose3},
};

/// The box a page's own camera frames, on its way to another.
#[derive(Clone, Copy)]
struct Framing {
    from: (Vec3, Vec3),
    to: (Vec3, Vec3),
    start: f64,
}
impl Framing {
    const TIME: f64 = 200.;
    fn at(&self, now: f64) -> (Vec3, Vec3) {
        let t = ((now - self.start) / Self::TIME).clamp(0., 1.) as f32;
        let t = t * t * (3. - 2. * t);
        (self.from.0.lerp(self.to.0, t), self.from.1.lerp(self.to.1, t))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Part {
    Surface,
    Cap,
}

struct Placement {
    parent: NodeId,
    pose: Pose3,
    local: Affine3,
    world: Affine3,
}

pub(super) struct Scene {
    pub frame: Frame,
    pub models: HashMap<NodeId, Model>,
    pub buffers: forward::Buffers,
    pub dirty: bool,
    pub used: bool,
    pub arrived: bool,
    pub waiting: Vec<(usize, String)>,
    pub missing: HashSet<String>,
    /// Identifies the pixels cached in a camera, never used for uploads.
    pub image: Rc<()>,
    places: HashMap<NodeId, Placement>,
    primitives: HashMap<String, Rc<Shape>>,
    slots: HashMap<(NodeId, Part), usize>,
    keys: Vec<(NodeId, Part)>,
    free: Vec<usize>,
    retired: Vec<usize>,
    bounds: Vec<(Vec3, Vec3)>,
    mesh_bounds: Option<(Vec3, Vec3, f32)>,
    extent: Option<(Vec3, Vec3)>,
    framing: Option<Framing>,
    sheets: BTreeMap<NodeId, [u64; 2]>,
}

fn sheets(doc: &Store, page: NodeId, regions: &HashMap<NodeId, Rect>) -> BTreeMap<NodeId, [u64; 2]> {
    let here = regions.iter().filter(|r| composition::composition_of(doc.tree(), *r.0) == Some(page));
    here.map(|(&id, r)| (id, [r.width().to_bits(), r.height().to_bits()])).collect()
}
/// A 2D page standing here, `region` of it.
fn sheet(region: Rect, old: Option<Model>) -> Result<Model, String> {
    let data = DocValue::List([region.width(), region.height()].map(DocValue::Number).into());
    if let Some(old) = old.filter(|old| old.asset == "sheet" && old.data.as_ref() == Some(&data)) {
        return Ok(old);
    }
    let shape = Shape::new(crate::solids::sheet(region.width(), region.height()))?;
    Ok(Model { asset: "sheet".into(), data: Some(data), photo: None, shape })
}
fn object(doc: &Store, id: NodeId, model: &Model, world: Affine3, keep: Option<&Draw>) -> Option<(Vec3, Vec3, Draw)> {
    let ty = doc.tree().live(id)?.ty.name();
    let world = Mat4::from(glam::Affine3A::from_cols_array(&world.to_cols().map(|v| v as f32)));
    if !world.is_finite() || world.determinant() == 0. {
        return None;
    }
    let center = world.transform_point3(model.shape.center());
    let half = world.x_axis.truncate().abs() * model.shape.half().x
        + world.y_axis.truncate().abs() * model.shape.half().y
        + world.z_axis.truncate().abs() * model.shape.half().z;

    let mut object = [0.; 28];
    object[..16].copy_from_slice(&world.to_cols_array());
    object[16..20].copy_from_slice(&model.shape.plane.unwrap_or(glam::Vec4::W).to_array());
    // A parent drag needs no reads of its descendants' material leaves.
    if let Some(old) = keep {
        object[20..].copy_from_slice(&old.object[20..]);
        return Some((
            center - half,
            center + half,
            Draw {
                geometry: model.shape.geometry.clone(),
                object,
                double_sided: old.double_sided,
                picture: old.picture.clone(),
            },
        ));
    }
    let [r, g, b, a] = get(doc, id, "fill.color").and_then(|v| v.as_color()).unwrap_or(if ty == "line3" {
        [0.2, 0.2, 0.2, 1.]
    } else {
        [1.; 4]
    });
    let look = get(doc, id, "mesh.look");
    let look = look.as_ref().and_then(DocValue::as_str);
    let glass = look == Some("glass");
    // A picture keeps its own colors.
    let pictured = model.photo.is_some() || model.asset == "sheet";
    let a = if pictured {
        1.
    } else if glass && a >= 1. {
        0.28
    } else {
        a
    };
    object[20..24].copy_from_slice(&[linear(r), linear(g), linear(b), a * number(doc, id, "fill.opacity", 1.).clamp(0., 1.)]);
    object[24] = number(doc, id, "mesh.roughness", if glass { 0.06 } else { 0.6 }).clamp(0., 1.);
    object[25] = number(doc, id, "mesh.metallic", 0.).clamp(0., 1.);
    object[26] = if pictured { forward::PICTURED } else if glass { -1. } else { (ty == "line3" || look == Some("unlit")) as u8 as f32 };
    // The shader squares reflectance. Its sign marks a non-casting
    // annotation without changing either appearance or the row size.
    object[27] = if glass { 0.9 } else { 0.5 };
    if get(doc, id, "mesh.cast_shadow") == Some(DocValue::Bool(false)) {
        object[27] = -object[27];
    }
    Some((
        center - half,
        center + half,
        Draw {
            geometry: model.shape.geometry.clone(),
            object,
            double_sided: glass || pictured,
            picture: pictured.then(Default::default),
        },
    ))
}
impl Scene {
    pub fn new(doc: &Store, page: NodeId, regions: &HashMap<NodeId, Rect>, work: &mut Work) -> Self {
        let mut scene = Self {
            frame: Frame { camera: Default::default(), draws: vec![], clear: Color::BLACK },
            models: HashMap::default(),
            places: HashMap::default(),
            primitives: HashMap::default(),
            slots: HashMap::default(),
            keys: vec![],
            free: vec![],
            retired: vec![],
            bounds: vec![],
            buffers: Default::default(),
            dirty: true,
            used: true,
            arrived: false,
            image: Rc::new(()),
            waiting: vec![],
            missing: HashSet::default(),
            mesh_bounds: None,
            extent: None,
            framing: None,
            sheets: BTreeMap::new(),
        };
        work.rebuilds += 1;
        scene.update(doc, page, &Default::default(), true, regions, work);
        scene
    }

    pub fn surface(&self, id: NodeId) -> Option<usize> {
        self.slots.get(&(id, Part::Surface)).copied()
    }
    pub fn invalidate(&mut self) {
        self.image = Rc::new(());
        self.dirty = true;
    }

    /// The box round everything on the page.
    fn whole(&mut self) -> (Vec3, Vec3) {
        *self.extent.get_or_insert_with(|| {
            let none = (Vec3::INFINITY, Vec3::NEG_INFINITY);
            let all = self.bounds.iter().fold(none, |(a, b), (l, h)| (a.min(*l), b.max(*h)));
            if all.0.is_finite() { all } else { (-Vec3::ONE, Vec3::ONE) }
        })
    }

    /// What the page's own camera frames now.
    pub fn framed(&mut self, now: f64) -> (Vec3, Vec3) {
        let whole = self.whole();
        self.framing.get_or_insert(Framing { from: whole, to: whole, start: f64::NEG_INFINITY }).at(now)
    }

    /// Turn to what is on the page when it has outgrown the framing. Not while
    /// someone holds something, or the view would run from the pointer.
    pub fn reframe(&mut self, now: f64, hold: bool) {
        let (Some(f), whole) = (self.framing, self.whole()) else { return };
        let ball = |(lo, hi): (Vec3, Vec3)| ((lo + hi) * 0.5, ((hi - lo) * 0.5).length().max(0.25));
        let ((c0, r0), (c, r)) = (ball(f.to), ball(whole));
        let slack = 0.05 * r0;
        if !hold && ((r - r0).abs() > slack || c.distance(c0) > slack) {
            self.framing = Some(Framing { from: f.at(now), to: whole, start: now });
            self.arrived = true;
        } else if now - f.start < Framing::TIME + 50. {
            self.dirty = true;
            self.arrived = true;
        }
    }

    /// The nearest solid along a ray, and where.
    pub fn cast(&self, ray: &stage::Ray) -> Option<(NodeId, glam::DVec3)> {
        let mut best: Option<(NodeId, f64)> = None;
        for (&(id, part), &i) in &self.slots {
            if part == Part::Cap {
                continue;
            }
            let far = best.map_or(f64::INFINITY, |b| b.1);
            let (lo, hi) = self.bounds[i];
            // A flat solid's box has no depth to enter without some.
            let slack = glam::DVec3::splat(1e-6);
            if ray.enters(lo.as_dvec3() - slack, hi.as_dvec3() + slack, far).is_none() {
                continue;
            }
            let pose = glam::DAffine3::from_cols_array(&self.places[&id].world.to_cols());
            let hit = self.models.get(&id)?.shape.hit(&pose, ray);
            if let Some(h) = hit.filter(|h| h.distance < far) {
                best = Some((id, h.distance));
            }
        }
        best.map(|(id, d)| (id, ray.at(d)))
    }

    fn drop_part(&mut self, key: (NodeId, Part)) {
        if let Some(i) = self.slots.remove(&key) {
            self.retired.push(i);
            self.buffers.release(i);
            let draw = &mut self.frame.draws[i];
            draw.picture = None;
            draw.geometry = Rc::new(Default::default());
            self.waiting.retain(|w| w.0 != i);
            self.bounds[i] = (Vec3::INFINITY, Vec3::NEG_INFINITY);
            self.mesh_bounds = None;
            self.extent = None;
            self.dirty = true;
        }
    }

    fn remove(&mut self, id: NodeId) {
        self.places.remove(&id);
        self.models.remove(&id);
        self.drop_part((id, Part::Surface));
        self.drop_part((id, Part::Cap));
    }

    fn write(&mut self, key: (NodeId, Part), bounds: (Vec3, Vec3), mut draw: Draw, order: &mut HashSet<usize>) {
        let i = if let Some(&i) = self.slots.get(&key) {
            let old = &self.frame.draws[i];
            if draw.picture.is_some() && old.picture.is_some() {
                draw.picture = old.picture.clone();
            }
            if Rc::ptr_eq(&draw.geometry, &old.geometry)
                && draw.object == old.object
                && draw.double_sided == old.double_sided
                && draw.picture.is_some() == old.picture.is_some()
            {
                return;
            }
            if (draw.object[23] > 0.) != (old.object[23] > 0.) || draw.object[26..] != old.object[26..] {
                self.mesh_bounds = None;
            }
            self.frame.draws[i] = draw;
            i
        } else {
            let i = if let Some(i) = self.free.pop() {
                self.keys[i] = key;
                self.frame.draws[i] = draw;
                i
            } else {
                self.keys.push(key);
                self.frame.draws.push(draw);
                self.bounds.push((Vec3::INFINITY, Vec3::NEG_INFINITY));
                self.keys.len() - 1
            };
            self.slots.insert(key, i);
            order.insert(i);
            i
        };
        if self.bounds[i] != bounds {
            self.bounds[i] = bounds;
            if self.frame.draws[i].object[27] >= 0. {
                self.mesh_bounds = None;
            }
            self.extent = None;
        }
        self.dirty = true;
        self.buffers.dirty.push(i);
    }

    // A light uses the same world pose as a camera. The page owns the
    // projection so orbit, zoom and a second panel cannot move the texels.
    fn lighting(&mut self, doc: &Store, page: NodeId) {
        let mut data = forward::default_lights();
        let mut caster = Some(0);
        if let Some(lights) = composition::lights(doc, page, |_, _| {}) {
            caster = None;
            data.count = lights.len() as f32;
            for (i, (id, shadow)) in lights.into_iter().enumerate() {
                let pose = glam::Affine3A::from_cols_array(&self.places[&id].world.to_cols().map(|x| x as f32));
                let axis = Vec3::from(pose.matrix3.z_axis).try_normalize().unwrap_or(Vec3::Z);
                let kind = get(doc, id, "light.kind");
                let (range, cone) = match kind.as_ref().and_then(DocValue::as_str) {
                    Some("point") => (number(doc, id, "light.range", 10.).max(0.001), -1.),
                    Some("spot") => (number(doc, id, "light.range", 10.).max(0.001), number(doc, id, "light.cone", 0.6).clamp(0.01, 1.56).cos()),
                    _ => (0., -1.),
                };
                let [r, g, b, _] = get(doc, id, "light.color").and_then(|v| v.as_color()).unwrap_or([1.; 4]);
                let power = number(doc, id, "light.intensity", 1.).max(0.);
                data.sources[i] = forward::Light {
                    axis_cone: axis.extend(cone).to_array(),
                    position_range: Vec3::from(pose.translation).extend(range).to_array(),
                    color_power: [linear(r), linear(g), linear(b), power],
                };
                if shadow && power > 0. { caster = Some(i); }
            }
        }
        if self.mesh_bounds.is_none() {
            // Only casters need space in the depth map. Glass still
            // supports the floor. An annotation affects neither.
            let (mut lo, mut hi, mut floor) = (Vec3::INFINITY, Vec3::NEG_INFINITY, f32::INFINITY);
            for (&(id, part), &i) in &self.slots {
                let o = &self.frame.draws[i].object;
                if part != Part::Surface || o[23] <= 0. || o[27] < 0. || !doc.tree().has(id, F::Mesh) { continue; }
                floor = floor.min(self.bounds[i].0.y);
                if (0.0..=1.0).contains(&o[26]) {
                    lo = lo.min(self.bounds[i].0);
                    hi = hi.max(self.bounds[i].1);
                }
            }
            self.mesh_bounds = Some((lo, hi, floor));
        }
        let (lo, hi, floor) = self.mesh_bounds.unwrap();
        if let Some(i) = caster.filter(|_| lo.is_finite()) {
            let [x, y, z, cone] = data.sources[i].axis_cone;
            let [a, b, c, range] = data.sources[i].position_range;
            let axis = Vec3::new(x, y, z);
            let up = if y.abs() > 0.99 { Vec3::X } else { Vec3::Y };
            let center = (lo + hi) * 0.5;
            let radius = (hi - lo).length().max(0.001) * 0.505;
            let clip = if range > 0. {
                let view = Mat4::look_to_rh(Vec3::new(a, b, c), -axis, up);
                let p = view.transform_point3(center);
                let far = range.min(radius - p.z).max(range * 0.001);
                let near = (-p.z - radius).clamp(far * 0.0001, far * 0.99);
                let proj = Mat4::perspective_rh(2. * cone.acos(), 1., near, far);
                // Crop a distant spotlight to the page's projected sphere.
                // The full cone is already centred when the light is inside.
                let mut scale = Vec3::ONE;
                let mut shift = Vec3::ZERO;
                if -p.z > radius {
                    let xy = p.truncate() / -p.z;
                    let cover = (1. + xy.abs().max_element()) * radius * proj.x_axis.x / near;
                    if cover < 1. {
                        scale.x = cover.recip();
                        scale.y = scale.x;
                        let step = 2. / forward::SHADOW_SIZE as f32;
                        shift = -(xy * (proj.x_axis.x * scale.x / step)).round().extend(0.) * step;
                    }
                }
                Mat4::from_translation(shift) * Mat4::from_scale(scale) * proj * view
            } else {
                let view = Mat4::look_to_rh(Vec3::ZERO, -axis, up);
                let texel = 2. * radius / forward::SHADOW_SIZE as f32;
                let snap = (view.transform_point3(center) / texel).round() * texel;
                Mat4::orthographic_rh(-radius, radius, -radius, radius, -radius, radius) * Mat4::from_translation(-snap) * view
            };
            data.clip = clip.to_cols_array_2d();
            data.caster = (i + 1) as f32;
            if get(doc, page, "composition.ground").is_some_and(|v| v.as_str() == Some("shadow")) {
                let reach = if range > 0. { range } else { (hi.y - floor) / y.abs().max(0.001) };
                data.ground = [center.x, floor, center.z, radius + reach];
            }
        }
        self.dirty |= self.buffers.lights != data;
        self.buffers.lights = data;
    }

    pub fn update(
        &mut self,
        doc: &Store,
        page: NodeId,
        delta: &iron_document::Changes,
        refresh: bool,
        regions: &HashMap<NodeId, Rect>,
        work: &mut Work,
    ) {
        let tree = doc.tree();
        self.used = false;
        self.dirty = std::mem::take(&mut self.arrived);
        self.retired.sort_unstable_by(|a, b| b.cmp(a));
        self.free.append(&mut self.retired);
        let [r, g, b, _] = background(doc, page);
        let clear = Color { r: linear(r) as f64, g: linear(g) as f64, b: linear(b) as f64, a: 1. };
        self.dirty |= self.frame.clear != clear;
        self.frame.clear = clear;

        // The queue is parent first. A move propagates only as far as
        // changed world matrices. Descendants reuse their local matrices.
        let mut queue = BTreeSet::new();
        // Which numbers of its own place each has to read again, a bit for each.
        const ALL: u16 = u16::MAX;
        let mut local = HashMap::<NodeId, u16>::default();
        let mut shapes = HashSet::default();
        let mut paints = HashSet::default();
        let mut moved = HashSet::default();
        let mut ordered = HashSet::default();
        let mut order = HashSet::default();
        let cold = self.places.is_empty();
        let mut roots = Vec::new();
        if refresh || delta.geometry.everything() || !delta.loaded.is_empty() || !delta.unloaded.is_empty() {
            roots.push(page);
            let gone: Vec<_> =
                self.places.keys().copied().filter(|&id| composition::composition_of(tree, id) != Some(page)).collect();
            for id in gone {
                self.remove(id);
            }
        } else {
            for &(id, _) in &delta.removed {
                self.remove(id);
            }
            for &id in &delta.created {
                if composition::composition_of(tree, id) == Some(page) {
                    local.insert(id, ALL);
                    shapes.insert(id);
                }
            }
            for &(id, _) in &delta.moved {
                if self.places.contains_key(&id) || composition::composition_of(tree, id) == Some(page) {
                    roots.push(id);
                }
            }
        }
        // A list that changed says nothing of what is in it: what it made, removed
        // or moved is above. A node that starts or stops repeating is walked.
        roots.extend(delta.slots.iter().filter(|l| matches!(l.path.facet, F::Repeat | F::When)).map(|l| l.node).filter(|id| self.places.contains_key(id)));
        let (values, others) = (delta.values.iter().map(|l| (l, true)), delta.marks.iter().chain(&delta.slots).map(|l| (l, false)));
        for (l, value) in values.chain(others) {
            let id = l.node;
            if !self.places.contains_key(&id) {
                continue;
            }
            match l.path.facet {
                F::Transform3d => {
                    let which = Pose3::paths().iter().position(|p| *p == l.path).filter(|_| value);
                    *local.entry(id).or_default() |= which.map_or(ALL, |i| 1 << i);
                }
                F::Mesh if matches!(l.path.field, "roughness" | "metallic" | "look" | "cast_shadow") => {
                    paints.insert(id);
                }
                F::Mesh | F::Line3 => {
                    shapes.insert(id);
                }
                F::Fill => {
                    paints.insert(id);
                }
                F::Camera => self.dirty = true,
                _ => {}
            }
        }
        for root in roots {
            for id in std::iter::once(root).chain(tree.descendants(root)) {
                if id == page || !ordered.insert(id) {
                    continue;
                }
                if composition::composition_of(tree, id) != Some(page) || iron_document::expand::in_repeat_template(tree, id) {
                    self.remove(id);
                } else {
                    local.insert(id, ALL);
                    if root == page || !self.places.contains_key(&id) {
                        shapes.insert(id);
                        paints.insert(id);
                    }
                    for part in [Part::Surface, Part::Cap] {
                        if let Some(&i) = self.slots.get(&(id, part)) {
                            order.insert(i);
                        }
                    }
                }
            }
        }
        let now = sheets(doc, page, regions);
        for id in now.keys().chain(self.sheets.keys()) {
            if now.get(id) != self.sheets.get(id) {
                shapes.insert(*id);
            }
        }
        self.sheets = now;
        for &id in local.keys() {
            queue.insert((tree.depth(id), id));
        }
        while let Some((depth, id)) = queue.pop_first() {
            let Some(parent) = tree.parent_of(id) else { continue };
            if parent != page && !self.places.contains_key(&parent) {
                continue;
            }
            if iron_document::expand::is_item_owner(tree, parent) && id.item_of(parent).is_none() {
                continue;
            }
            let old = self.places.get(&id);
            let which = local.get(&id).copied().unwrap_or(if old.is_some() { 0 } else { ALL });
            let mut pose = old.filter(|_| which != ALL).map_or(Pose3::IDENTITY, |p| p.pose);
            if tree.has(id, F::Transform3d) {
                pose.read(&|l| doc.resolved(l.node, l.path), id, |i| which >> i & 1 == 1);
            }
            let here = match old {
                Some(p) if p.pose == pose => p.local,
                _ => pose.affine(),
            };
            let world = self.places.get(&parent).map_or(here, |p| p.world.then(here));
            // Another pose may place it the same, as one turned while it is flat: the next builds on it.
            if old.is_some_and(|p| p.parent == parent && p.pose == pose && p.local == here && p.world == world) {
                continue;
            }
            let changed = old.is_none_or(|p| p.world != world);
            self.places.insert(id, Placement { parent, pose, local: here, world });
            if changed {
                moved.insert(id);
                if tree.has(id, F::Camera) {
                    self.dirty = true;
                }
                for &child in tree.children(id).iter() {
                    queue.insert((depth + 1, child));
                }
            }
        }

        let mut copies = crate::solids::Copies::default();
        for id in shapes {
            if !self.places.contains_key(&id) {
                continue;
            }
            let Some(ty) = tree.ty_of(id).map(|t| t.name()) else { continue };
            let old = self.models.remove(&id);
            let photo = old.as_ref().and_then(|m| m.photo.clone());
            let read = match ty {
                "embed" => self.sheets.get(&id).map(|_| sheet(regions[&id], old)),
                "mesh" | "line3" => Some(Model::read(doc, id, ty, old, &mut self.primitives, &mut copies)),
                _ => continue,
            };
            if let Some(Ok(model)) = read.map(|r| r.inspect_err(|e| log::debug!("{id} is not drawn: {e}"))) {
                if photo != model.photo
                    && let Some(i) = self.surface(id)
                {
                    self.frame.draws[i].picture = None;
                    self.waiting.retain(|w| w.0 != i);
                }
                self.models.insert(id, model);
            }
            paints.insert(id);
        }
        // Allocate together in draw order so adjacent copies stay instanced.
        let mut updates: Vec<_> =
            paints.union(&moved).copied().filter(|id| self.models.contains_key(id) || self.surface(*id).is_some()).collect();
        if cold || !delta.created.is_empty() {
            updates.sort_by_cached_key(|&id| std::cmp::Reverse(tree.order_path(id)));
        }
        for id in updates {
            let keep = self.surface(id).filter(|_| !paints.contains(&id)).map(|i| &self.frame.draws[i]);
            let model = self.models.get(&id);
            let Some((lo, hi, draw)) = model.and_then(|m| object(doc, id, m, self.places[&id].world, keep)) else {
                self.drop_part((id, Part::Surface));
                self.drop_part((id, Part::Cap));
                continue;
            };
            let model = model.unwrap();
            let photo = model.photo.clone();
            let cap = model.shape.cap.as_ref().map(|shape| {
                let mut object = draw.object;
                object[16..20].copy_from_slice(&glam::Vec4::W.to_array());
                Draw { geometry: shape.geometry.clone(), object, double_sided: true, picture: None }
            });
            let before = self.buffers.dirty.len();
            self.write((id, Part::Surface), (lo, hi), draw, &mut order);
            if let Some(hash) = photo
                && let Some(i) = self.surface(id)
                && self.frame.draws[i].picture.as_ref().is_some_and(|p| p.view.is_none())
                && !self.waiting.iter().any(|w| w.0 == i)
            {
                self.waiting.push((i, hash));
            }
            if let Some(cap) = cap {
                self.write((id, Part::Cap), (lo, hi), cap, &mut order);
            } else {
                self.drop_part((id, Part::Cap));
            }
            if !cold {
                work.patches += (self.buffers.dirty.len() - before) as u64;
            }
        }
        order.retain(|i| self.slots.contains_key(&self.keys[*i]));
        if !order.is_empty() || !self.retired.is_empty() {
            let active = |&i: &usize| self.slots.get(&self.keys[i]) == Some(&i);
            self.buffers.dirty.retain(active);
            self.buffers.order.retain(|i| active(i) && !order.contains(i));
            let key = |i: usize| (std::cmp::Reverse(tree.order_path(self.keys[i].0)), self.keys[i].1);
            if cold {
                self.buffers.order.extend(0..self.keys.len());
            } else if self.buffers.order.is_empty() {
                self.buffers.order.extend(order);
                self.buffers.order.sort_by_cached_key(|&i| key(i));
            } else {
                for i in order {
                    let k = key(i);
                    let at = self.buffers.order.partition_point(|&j| key(j) < k);
                    self.buffers.order.insert(at, i);
                }
            }
            self.dirty = true;
        }
        if !self.retired.is_empty() {
            // Keep live slots stable. A deleted tail can release whole GPU pages.
            while self.keys.last().is_some_and(|key| !self.slots.contains_key(key)) {
                self.keys.pop();
                self.bounds.pop();
                self.frame.draws.pop();
            }
            self.free.retain(|&i| i < self.keys.len());
            self.retired.retain(|&i| i < self.keys.len());
            self.buffers.trim(self.keys.len());
        }
        self.lighting(doc, page);
        if self.dirty {
            self.invalidate();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    /// A turn made while a solid is flat is there when it is not.
    #[test]
    fn a_pose_that_places_it_the_same_is_kept() {
        use iron_document::{Actor, TransactionInput};
        let mut doc = Store::new();
        let plan = iron_document::edit::plan(&doc, r#"<edit><composition id="$c" name="world" dims="3d"><let id="$r" value="0"/><let id="$s" value="0"/><mesh id="$m" asset="cube" rz="{= $r}" sx="{= $s}" sy="{= $s}"/></composition></edit>"#, None).unwrap_or_else(|e| panic!("{}", e.message()));
        let ids = plan.aliases;
        doc.apply(TransactionInput { label: "scene".into(), actor: Actor::Human, ts: 0, idempotency_key: None, exact: false, ops: plan.ops }).unwrap();
        let (page, id, regions, mut work) = (ids["$c"], ids["$m"], HashMap::default(), Work::default());
        let mut scene = Scene::new(&doc, page, &regions, &mut work);
        doc.take_changes();
        for name in ["$r", "$s"] {
            let (tx, _) = iron_document::edit::transaction(&doc, &format!(r#"<edit><set id="{}" value="1"/></edit>"#, ids[name]), "test", Actor::Human).unwrap();
            doc.apply(tx).unwrap();
            let delta = doc.take_changes();
            scene.update(&doc, page, &delta, false, &regions, &mut work);
        }
        assert_eq!(scene.places[&id].world.to_cols(), Scene::new(&doc, page, &regions, &mut work).places[&id].world.to_cols());
    }
}
