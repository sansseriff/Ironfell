use super::*;
use display_list::{DrawCmd, Recorded};
use iron_document::{Actor, TransactionInput, composition};
use kurbo::{Affine, Point};
use std::sync::Arc;

struct Layer {
    item: projection::Item,
    list: Arc<Recorded>,
}
pub struct Live {
    pub page: NodeId,
    pub source: Option<NodeId>,
    pub camera: Option<NodeId>,
    pub refresh: bool,
    pub dirty: bool,
    layers: Vec<Layer>,
    geometry: mesh::Geometry,
    renderer: mesh::Renderer,
    view: Affine,
    orbit: f32,
    selected: Option<NodeId>,
    drag: Option<iron_document::DragHandle>,
}
impl Live {
    pub fn new(page: NodeId, d: &Device) -> Self {
        Self {
            page,
            source: None,
            camera: None,
            refresh: true,
            dirty: true,
            layers: vec![],
            geometry: Default::default(),
            renderer: mesh::Renderer::new(d),
            view: Affine::IDENTITY,
            orbit: 0.,
            selected: None,
            drag: None,
        }
    }
    // The common case is just one placement. A clip is expressed in local
    // coordinates so moving under it requires recording the clip again.
    pub fn invalidate(&mut self, doc: &Store, changes: &iron_document::Changes) {
        if self.refresh {
            return;
        }
        let tree = doc.tree();
        if changes.structural() || !changes.relations.is_empty() {
            self.refresh = true;
            return;
        }
        for leaf in changes.values.iter().chain(&changes.slots).chain(&changes.marks) {
            let id = leaf.node;
            let Some(node) = tree.live(id) else { continue };
            if !matches!(
                node.ty.name(),
                "embed" | "rect" | "ellipse" | "path" | "group" | "text" | "slider" | "instance"
            ) {
                continue;
            }
            if tree.top_root(id) == self.source {
                continue;
            }
            if leaf.path.facet == iron_document::FacetKind::Transform2d
                && tree.parent_of(id) == Some(self.page)
                && tree.children(id).is_empty()
                && let Some(l) = self.layers.iter_mut().find(|l| l.item.id == id)
                && !matches!(l.list.cmds().first(), Some(DrawCmd::PushClip { .. }))
            {
                let m = Affine::new(doc.local_affine(id).0);
                if m.is_finite() && m.determinant() != 0. {
                    self.dirty |= m != l.item.world;
                    l.item.world = m;
                    continue;
                }
            }
            self.refresh = true;
            return;
        }
    }
    pub fn project(&mut self, doc: &Store) {
        let mut old = std::mem::take(&mut self.layers).into_iter();
        self.source = None;
        self.camera = None;
        self.layers = projection::project_page(doc, self.page, &mut Default::default())
            .into_iter()
            .map(|mut item| {
                if item.embed
                    && let Some((src, cam, _, _)) = composition::embed_3d_extent(doc, item.id)
                {
                    self.source = Some(src);
                    self.camera = cam;
                }
                let commands = std::mem::take(&mut item.commands);
                let list = old
                    .next()
                    .filter(|l| l.item.id == item.id && l.list.cmds() == commands)
                    .map(|l| l.list)
                    .unwrap_or_else(|| Arc::new(Recorded::of(commands)));
                Layer { item, list }
            })
            .collect();
        self.geometry.collect();
        self.refresh = false;
        self.dirty = true;
    }
    pub fn paint(&mut self, d: &Device, q: &Queue, enc: &mut CommandEncoder, dst: &TextureView) -> [i32; 4] {
        let mut scene = mesh::Scene::default();
        let mut rect = [0; 4];
        let mut selected = None;
        for l in &self.layers {
            let m = self.view * l.item.world;
            if self.selected == Some(l.item.id) {
                selected = Some(m.transform_rect_bbox(l.item.bounds));
            }
            if l.item.embed {
                let r = m.transform_rect_bbox(l.item.bounds);
                rect = [r.x0, r.y0, r.x1, r.y1].map(|v| v.round() as i32);
                scene.image(mesh::TextureId(0), m, l.item.bounds, Affine::IDENTITY, true, true);
            }
            let mut i = 0;
            while i < l.list.cmds().len() {
                match l.list.cmds()[i] {
                    DrawCmd::PopLayer => {
                        scene.pop();
                        i += 1;
                    }
                    _ => {
                        i = self.geometry.run(d, q, &mut scene, &l.list, i, m);
                    }
                }
            }
        }
        if let Some(r) = selected {
            let list = Arc::new(Recorded::record(|b| {
                b.stroke(
                    Affine::IDENTITY,
                    kurbo::Stroke::new(2.),
                    peniko::Color::from_rgb8(20, 120, 255),
                    r,
                )
            }));
            self.geometry.run(d, q, &mut scene, &list, 0, Affine::IDENTITY);
        }
        self.renderer.render(&mut scene, d, q, enc, dst, &Default::default());
        self.geometry.collect();
        self.dirty = false;
        rect
    }
    pub fn camera(&self, doc: &Store, aspect: f32) -> [f32; 28] {
        let mut out = [0.; 28];
        if let Some(cam) = self.camera {
            let number = |key: &str, fallback| {
                doc.resolved(cam, key.parse().unwrap())
                    .and_then(|v| v.as_f64())
                    .unwrap_or(fallback) as f32
            };
            let pose = doc.world_affine3(cam).to_cols().map(|v| v as f32);
            let world =
                glam::Mat4::from_rotation_y(self.orbit) * glam::Mat4::from(glam::Affine3A::from_cols_array(&pose));
            let p = glam::Mat4::perspective_infinite_reverse_rh(
                number("camera.fov", 0.8),
                aspect,
                number("camera.near", 0.1),
            );
            out[..16].copy_from_slice(&(p * world.inverse()).to_cols_array());
            out[16..19].copy_from_slice(&world.w_axis.truncate().to_array());
        }
        out[20..].copy_from_slice(&[8., 9., 16., 7000000., -8., 9., -10., 2000000.]);
        out
    }
}
#[wasm_bindgen]
impl Viewer {
    pub fn inspect(&self) -> String {
        json!({"page":self.live.page,"layers":self.live.layers.len(),"meshes":self.ids,"indices":self.frame.draws.iter().map(|d|d.geometry.indices.len()).sum::<usize>(),"camera":self.frame.camera,"selected":self.live.selected,"size":self.size}).to_string()
    }
    pub fn operations(&self, version: f64) -> Result<String, JsValue> {
        if self.live.drag.is_some() {
            return Err("finish the gesture first".into());
        }
        let log = self
            .doc
            .log_since(iron_document::Version(version as u64))
            .ok_or("history expired")?;
        Ok(serde_json::to_string(&log.iter().flat_map(|t| &t.ops).collect::<Vec<_>>()).unwrap())
    }
    pub fn save(&self) -> String {
        self.doc.save()
    }
    pub fn edit(&mut self, xml: &str, ts: f64) -> Result<(), JsValue> {
        if self.live.drag.is_some() {
            return Err("gesture active".into());
        }
        let plan = iron_document::edit::plan(&self.doc, xml, None).map_err(|e| format!("{e:?}"))?;
        self.doc
            .apply(TransactionInput {
                label: "Edit".into(),
                actor: Actor::Human,
                ts: ts as u64,
                idempotency_key: None,
                ops: plan.ops,
                exact: false,
            })
            .map_err(|e| format!("{e:?}"))?;

        Ok(())
    }
    pub fn input(&mut self, kind: &str, x: f64, y: f64, value: f64) -> Result<String, JsValue> {
        let live = &mut self.live;
        let at = Point::new(x, y);
        let world = live.view.inverse() * at;
        match kind {
            "pan" => {
                live.view = Affine::translate(at.to_vec2()) * live.view;
                live.dirty = true;
            }
            "zoom" => {
                let z = live.view.as_coeffs()[0];
                live.view = Affine::translate(at.to_vec2())
                    * Affine::scale((z * value).clamp(0.1, 16.) / z)
                    * Affine::translate(-at.to_vec2())
                    * live.view;
                live.dirty = true;
            }
            "orbit" => {
                live.orbit += x as f32 * 0.01;
            }
            "down" if live.drag.is_none() => {
                let hit = live
                    .layers
                    .iter()
                    .rev()
                    .find(|l| l.item.bounds.contains(l.item.world.inverse() * world));
                let selected = hit.map(|l| l.item.id);
                live.dirty |= live.selected != selected;
                live.selected = selected;
                if let Some(l) = hit {
                    if l.item.embed {
                        return Ok("orbit".into());
                    }
                    if self.doc.tree().top_root(l.item.id) == Some(live.page) {
                        let p = l.item.world.inverse() * world;
                        self.doc.begin_gesture(&[l.item.id]);
                        live.drag = Some(self.doc.begin_drag(l.item.id, [p.x, p.y]));
                    }
                }
            }
            "move" => {
                if let Some(h) = &live.drag {
                    self.doc.drag_to(h, [world.x, world.y]);
                }
            }
            "up" | "cancel" => {
                if let Some(h) = live.drag.take() {
                    self.doc.end_drag(&h);
                    if kind == "up" {
                        self.doc
                            .commit_gesture("Move", Actor::Human, value as u64)
                            .transpose()
                            .map_err(|e| format!("{e:?}"))?;
                    } else {
                        self.doc.cancel_gesture();
                    }
                }
            }
            "undo" | "redo" if live.drag.is_none() => {
                let result = if kind == "undo" {
                    self.doc.undo(value as u64)
                } else {
                    self.doc.redo(value as u64)
                };
                result.transpose().map_err(|e| format!("{e:?}"))?;
            }
            _ => return Err("unsupported input or active drag".into()),
        }
        Ok(live.selected.map(|id| id.to_string()).unwrap_or_default())
    }
}
