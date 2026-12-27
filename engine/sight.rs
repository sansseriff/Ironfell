//! Questions about a 3D page: its solids, where a ray meets them, and what a
//! camera sees. Answers come from the document and the triangles drawn, so a
//! page no view shows can be asked too. `code-prompt.ts` describes the replies.
use crate::solids::{Hit, Model, Ray, Shape};
use glam::{DAffine3, DVec2, DVec3};
use iron_document::{
    NodeId, Store,
    composition::{self, Dims},
    expand,
};
use serde_json::{Value as Json, json};
use iron_document::tables::HashMap;
use std::{
    collections::BTreeMap,
    rc::Rc,
};

/// The solids of the page last asked about, kept so that a run of questions
/// reads each geometry once.
#[derive(Default)]
pub struct Solids {
    models: HashMap<NodeId, Model>,
    shapes: HashMap<String, Rc<Shape>>,
}

struct Solid {
    id: NodeId,
    asset: String,
    shape: Rc<Shape>,
    pose: DAffine3,
    around: (DVec3, DVec3),
}

impl Solid {
    fn hit(&self, ray: &Ray) -> Option<Hit> {
        let (lo, hi) = self.around;
        let slack = 1e-6 * (hi - lo).length().max(1e-3);
        ray.enters(lo - slack, hi + slack, f64::INFINITY)?;
        self.shape.hit(&self.pose, ray)
    }
}

fn pose(doc: &Store, id: NodeId) -> DAffine3 {
    DAffine3::from_cols_array(&doc.world_affine3(id).to_cols())
}

impl Solids {
    /// A page's solids in paint order, and why the others are not there.
    /// `drawn` is what a view of the page already holds.
    fn read(
        &mut self,
        doc: &Store,
        page: NodeId,
        drawn: Option<&HashMap<NodeId, Model>>,
    ) -> (Vec<Solid>, BTreeMap<NodeId, String>) {
        let tree = doc.tree();
        let mut old = std::mem::take(&mut self.models);
        let mut copies = crate::solids::Copies::default();
        let (mut out, mut missing) = (Vec::new(), BTreeMap::new());
        for id in tree.descendants(page) {
            let mesh = tree.live(id).is_some_and(|n| n.ty.name() == "mesh");
            if !mesh || id.is_session() || expand::in_repeat_template(tree, id) {
                continue;
            }
            let kept = old.remove(&id).or_else(|| drawn?.get(&id).cloned());
            let model = match Model::read(doc, id, "mesh", kept, &mut self.shapes, &mut copies) {
                Ok(m) => m,
                Err(why) => {
                    missing.insert(id, why);
                    continue;
                }
            };
            let pose = pose(doc, id);
            match model.shape.around(&pose) {
                Some(around) => out.push(Solid {
                    id,
                    asset: model.asset.clone(),
                    shape: model.shape.clone(),
                    pose,
                    around,
                }),
                None => {
                    missing.insert(id, format!("invalid mesh bounds: {id}"));
                }
            }
            self.models.insert(id, model);
        }
        (out, missing)
    }

    /// Answer a `spatial_query` with `scene3d`.
    pub fn ask(
        &mut self,
        doc: &Store,
        page: NodeId,
        q: &Json,
        drawn: Option<&HashMap<NodeId, Model>>,
    ) -> Result<Json, String> {
        if page.is_session() || composition::dims(doc.tree(), page) != Some(Dims::Three) {
            return Err("expected a 3D composition id".into());
        }
        let mut ray = None;
        if let Some(camera) = q.get("camera") {
            let eye = Eye::read(doc, page, camera, q)?;
            if let Some(point) = q.get("project") {
                let point = vector(point).ok_or("expected world [x,y,z]")?;
                return Ok(json!(eye.project(point)?.to_array()));
            }
            if let Some(target) = q.get("visibility") {
                let target = target.as_str().ok_or("visibility: expected target mesh id")?;
                let grid = q["grid"].as_f64().filter(|g| g.is_finite()).unwrap_or(4.);
                let (solids, missing) = self.read(doc, page, drawn);
                return visibility(&eye, &solids, &missing, page, target, grid.round().clamp(1., 8.) as usize);
            }
            let pixel = pair(&q["pixel"]).ok_or("expected pixel [x,y]")?;
            if let Some(depth) = q.get("depth") {
                let depth = depth.as_f64().filter(|d| d.is_finite() && *d > 0.);
                return Ok(json!(eye.unproject(pixel, depth.ok_or("expected positive camera depth")?).to_array()));
            }
            ray = Some(eye.ray(pixel));
        } else if let Some(given) = q.get("ray") {
            let part = |key: &str| vector(&given[key]).ok_or_else(|| format!("ray {key} must be three finite numbers"));
            let origin = part("origin")?;
            let direction = part("direction")?.try_normalize().ok_or("invalid ray direction")?;
            ray = Some((Ray { origin, direction }, 0.));
        }
        let (solids, _) = self.read(doc, page, drawn);
        let row = |s: &Solid| {
            let (lo, hi) = s.shape.fills(&s.pose);
            json!({
                "id": s.id, "parent": doc.tree().parent_of(s.id), "asset": s.asset,
                "world": s.pose.to_cols_array(), "min": lo.to_array(), "max": hi.to_array(),
            })
        };
        let Some((ray, before)) = ray else {
            return Ok(solids.iter().map(row).collect());
        };
        let mut hits: Vec<_> = solids.iter().filter_map(|s| Some((s, s.hit(&ray)?))).collect();
        hits.sort_by(|a, b| a.1.distance.total_cmp(&b.1.distance));
        let answer = |(s, hit): (&Solid, Hit)| {
            let mut row = row(s);
            row["distance"] = json!(hit.distance + before);
            row["point"] = json!(ray.at(hit.distance).to_array());
            row["triangle"] = json!(hit.triangle);
            row
        };
        Ok(hits.into_iter().map(answer).collect())
    }
}

fn pair(v: &Json) -> Option<DVec2> {
    let v = DVec2::from_array(serde_json::from_value(v.clone()).ok()?);
    v.is_finite().then_some(v)
}
fn vector(v: &Json) -> Option<DVec3> {
    let v = DVec3::from_array(serde_json::from_value(v.clone()).ok()?);
    v.is_finite().then_some(v)
}

/// An authored camera, looking along its -z.
struct Eye {
    pose: DAffine3,
    back: DAffine3,
    /// Of the frame, one unit in front.
    half: DVec2,
    size: DVec2,
    near: f64,
}

/// A box as a camera sees it, in frame pixels.
struct Seen {
    near_clipped: bool,
    screen: Option<[f64; 4]>,
    in_frame: Option<[f64; 4]>,
    depth: Option<[f64; 2]>,
}

impl Eye {
    fn read(doc: &Store, page: NodeId, camera: &Json, q: &Json) -> Result<Self, String> {
        let tree = doc.tree();
        let id = camera.as_str().and_then(|s| s.parse::<NodeId>().ok()).filter(|&id| {
            !id.is_session()
                && tree.live(id).is_some_and(|n| n.ty.name() == "camera")
                && composition::composition_of(tree, id) == Some(page)
        });
        let id = id.ok_or("expected a camera in this composition")?;
        let number = |key: &str| doc.resolved(id, key.parse().unwrap()).and_then(|v| v.as_f64());
        let near = match q.get("near").filter(|v| !v.is_null()) {
            Some(v) => v.as_f64(),
            None => Some(number("camera.near").unwrap_or(0.1)),
        };
        let near = near.filter(|n| n.is_finite() && *n > 0.);
        let near = near.ok_or("visibility: near must be a positive number")?;
        let size = pair(&q["viewport"]).ok_or("expected [width,height]")?;
        let fov = number("camera.fov").unwrap_or(0.8);
        if size.min_element() <= 0. || !(fov > 0. && fov < std::f64::consts::PI) {
            return Err("invalid viewport or vertical field of view".into());
        }
        let pose = pose(doc, id);
        let back = pose.inverse();
        if !pose.is_finite() || !back.is_finite() || pose.matrix3.determinant().abs() <= 1e-12 {
            return Err("invalid camera transform".into());
        }
        let up = (fov / 2.).tan();
        Ok(Self { pose, back, half: DVec2::new(up * size.x / size.y, up), size, near })
    }

    fn depth(&self, p: DVec3) -> f64 {
        -self.back.transform_point3(p).z
    }

    /// The frame pixel a point is at, and how deep.
    fn project(&self, p: DVec3) -> Result<DVec3, String> {
        let v = self.back.transform_point3(p);
        let at = DVec2::new(v.x, -v.y) / -v.z / self.half;
        let at = (at + 1.) * 0.5 * self.size;
        if v.z >= 0. || !at.is_finite() {
            return Err("point is not in front of camera".into());
        }
        Ok(at.extend(-v.z))
    }

    fn unproject(&self, pixel: DVec2, depth: f64) -> DVec3 {
        let at = (pixel / self.size * 2. - 1.) * self.half * depth;
        self.pose.transform_point3(DVec3::new(at.x, -at.y, -depth))
    }

    /// From the near plane through a pixel, with how far that is from the eye.
    fn ray(&self, pixel: DVec2) -> (Ray, f64) {
        let origin = self.unproject(pixel, self.near);
        let from = origin - self.pose.translation;
        (Ray { origin, direction: from.normalize() }, from.length())
    }

    fn sees(&self, (lo, hi): (DVec3, DVec3)) -> Result<Seen, String> {
        let corner = |k: usize| {
            let at = |bit: usize, lo: f64, hi: f64| if k & bit != 0 { hi } else { lo };
            DVec3::new(at(1, lo.x, hi.x), at(2, lo.y, hi.y), at(4, lo.z, hi.z))
        };
        let corners: [DVec3; 8] = std::array::from_fn(corner);
        let depths = corners.map(|c| self.depth(c));
        let mut kept: Vec<_> = (0..8).filter(|&k| depths[k] >= self.near).map(|k| corners[k]).collect();
        // And where its edges cross the near plane.
        for (a, bit) in (0..8).flat_map(|a| [1, 2, 4].map(|bit| (a, bit))).filter(|(a, bit)| a & bit == 0) {
            let (p, q) = (depths[a] - self.near, depths[a | bit] - self.near);
            if p * q < 0. {
                kept.push(corners[a].lerp(corners[a | bit], p / (p - q)));
            }
        }
        let near_clipped = depths.iter().any(|&d| d < self.near);
        if kept.is_empty() {
            return Ok(Seen { near_clipped, screen: None, in_frame: None, depth: None });
        }
        let (mut lo, mut hi) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        for p in kept {
            let p = self.project(p)?;
            (lo, hi) = (lo.min(p), hi.max(p));
        }
        let (a, b) = (lo.truncate().max(DVec2::ZERO), hi.truncate().min(self.size));
        Ok(Seen {
            near_clipped,
            screen: Some([lo.x, lo.y, hi.x, hi.y]),
            in_frame: (a.x <= b.x && a.y <= b.y).then_some([a.x, a.y, b.x, b.y]),
            depth: Some([lo.z.max(self.near), hi.z]),
        })
    }
}

/// How a solid shows from a camera, by a grid of rays over the part of the
/// frame it can be in. Geometry only: a clear solid still hides what is behind.
fn visibility(
    eye: &Eye,
    solids: &[Solid],
    missing: &BTreeMap<NodeId, String>,
    page: NodeId,
    target: &str,
    grid: usize,
) -> Result<Json, String> {
    let named = target.parse::<NodeId>().ok();
    let Some(solid) = solids.iter().find(|s| Some(s.id) == named) else {
        return Err(match named.and_then(|id| missing.get(&id)) {
            Some(why) => format!("visibility: {why}"),
            None => format!("visibility: {target} is not an evaluated mesh in {page} (see iron.scene3d)"),
        });
    };
    let seen = eye.sees(solid.shape.fills(&solid.pose))?;
    let mut reply = json!({
        "target": target, "evidence": "geometric-samples", "near": eye.near,
        "screen": seen.screen, "inFrame": seen.in_frame, "nearClipped": seen.near_clipped, "depth": seen.depth,
        "counts": { "samples": 0, "nearest": 0, "occluded": 0, "miss": 0 }, "occluders": [], "samples": [],
    });
    let Some([x0, y0, x1, y1]) = seen.in_frame else {
        reply["status"] = json!("outside-frame");
        reply["reason"] = json!(if seen.screen.is_none() { "behind-near-plane" } else { "off-screen" });
        return Ok(reply);
    };
    let (mut samples, mut blockers) = (Vec::new(), BTreeMap::<NodeId, usize>::new());
    let [mut nearest, mut occluded, mut miss] = [0; 3];
    for (j, i) in (0..grid).flat_map(|j| (0..grid).map(move |i| (j, i))) {
        let along = |k: usize| (k as f64 + 0.5) / grid as f64;
        let pixel = DVec2::new(x0 + along(i) * (x1 - x0), y0 + along(j) * (y1 - y0));
        let (ray, before) = eye.ray(pixel);
        let Some(mine) = solid.hit(&ray) else {
            miss += 1;
            samples.push(json!({ "pixel": pixel.to_array(), "hit": "miss" }));
            continue;
        };
        let same = 1e-6 * (mine.distance + before).max(1.);
        let others = solids.iter().filter(|s| s.id != solid.id);
        let mut others: Vec<_> = others.filter_map(|s| Some((s.id, s.hit(&ray)?.distance - mine.distance))).collect();
        others.retain(|o| o.1 <= same);
        others.sort_by(|a, b| a.1.total_cmp(&b.1));
        let (tied, by): (Vec<_>, Vec<_>) = others.into_iter().partition(|o| o.1.abs() <= same);
        for (id, _) in &by {
            *blockers.entry(*id).or_default() += 1;
        }
        *if by.is_empty() { &mut nearest } else { &mut occluded } += 1;
        let hit = if by.is_empty() { "nearest" } else { "occluded" };
        let mut sample = json!({ "pixel": pixel.to_array(), "hit": hit, "depth": eye.depth(ray.at(mine.distance)) });
        for (key, list) in [("by", by), ("tied", tied)] {
            if !list.is_empty() {
                sample[key] = list.iter().map(|o| json!(o.0)).collect();
            }
        }
        samples.push(sample);
    }
    let mut blockers: Vec<_> = blockers.into_iter().collect();
    blockers.sort_by_key(|b| std::cmp::Reverse(b.1));
    blockers.truncate(10);
    reply["status"] = json!(match (nearest, occluded) {
        (0, 0) => "no-sample-hits",
        (0, _) => "occluded",
        _ => "nearest",
    });
    reply["counts"] = json!({ "samples": samples.len(), "nearest": nearest, "occluded": occluded, "miss": miss });
    reply["occluders"] = blockers.into_iter().map(|(id, n)| json!({ "id": id, "samples": n })).collect();
    reply["samples"] = json!(samples);
    Ok(reply)
}
