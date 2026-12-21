//! One transparent canvas. Each panel retains its own placements and each
//! camera its own forward buffers so all can be submitted together.
use super::*;
use display_list::{DrawCmd, Recorded};
use glam::{Mat4, Vec3};
use iron_document::{
    Value as DocValue,
    composition::{self, Dims},
};
use kurbo::{Affine, Rect};
use std::{collections::HashMap, rc::Rc, sync::Arc};

pub struct Panels {
    canvas: web_sys::OffscreenCanvas,
    surface: Surface<'static>,
    config: SurfaceConfiguration,
    d: Device,
    q: Queue,
    present: RenderPipeline,
    renderer: mesh::Renderer,
    geometry: mesh::Geometry,
    panels: HashMap<String, Panel>,
    meshes: HashMap<NodeId, Model>,
}

#[derive(Default)]
struct Panel {
    output: Option<TextureView>,
    lists: Vec<Arc<Recorded>>,
    scene: mesh::Scene,
    cameras: Vec<Camera>,
}

struct Camera {
    renderer: Forward,
    target: TextureView,
    image: TextureView,
}

// Panel images already contain premultiplied display-space bytes.
const PRESENT: &str = r#"
@group(0) @binding(0) var panel: texture_2d<f32>;
struct V { @builtin(position) pos: vec4f, @location(0) uv: vec2f }
@vertex fn vs(@builtin(vertex_index) i: u32) -> V {
    let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return V(vec4f(uv * vec2f(2.,-2.) + vec2f(-1.,1.),0.,1.), uv);
}
@fragment fn fs(v: V) -> @location(0) vec4f {
    return textureLoad(panel, vec2i(v.uv * vec2f(textureDimensions(panel))), 0);
}
"#;

impl Panels {
    pub async fn new(canvas: web_sys::OffscreenCanvas) -> Result<Self, JsValue> {
        let instance = Instance::default();
        let surface = instance
            .create_surface(SurfaceTarget::OffscreenCanvas(canvas.clone()))
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        let adapter = instance
            .request_adapter(&RequestAdapterOptions {
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        let (d, q) = adapter
            .request_device(&DeviceDescriptor::default())
            .await
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        let mut config = surface
            .get_default_config(&adapter, canvas.width().max(1), canvas.height().max(1))
            .ok_or_else(|| JsValue::from_str("No compatible WebGPU surface format"))?;
        config.alpha_mode = CompositeAlphaMode::PreMultiplied;
        surface.configure(&d, &config);
        Ok(Self {
            present: pipeline(&d, PRESENT.into(), "fs", config.format),
            renderer: mesh::Renderer::new(&d),
            geometry: Default::default(),
            panels: HashMap::new(),
            meshes: HashMap::new(),
            canvas,
            surface,
            config,
            d,
            q,
        })
    }

    pub fn render(&mut self, doc: &Store, views: &[super::View], selected: Option<NodeId>) {
        let (w, h) = (self.canvas.width(), self.canvas.height());
        if w == 0 || h == 0 {
            return;
        }
        if (w, h) != (self.config.width, self.config.height) {
            self.config.width = w;
            self.config.height = h;
            self.surface.configure(&self.d, &self.config);
        }
        let frame = match self.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(f) | CurrentSurfaceTexture::Suboptimal(f) => f,
            _ => {
                self.surface.configure(&self.d, &self.config);
                return;
            }
        };
        let dst = frame.texture.create_view(&Default::default());
        let mut enc = self.d.create_command_encoder(&Default::default());
        let mut outputs = Vec::new();
        let mut previous = std::mem::take(&mut self.panels);
        let mut models = std::mem::take(&mut self.meshes);
        let mut gpu = Painter {
            d: &self.d,
            q: &self.q,
            enc: &mut enc,
            renderer: &mut self.renderer,
            geometry: &mut self.geometry,
            doc,
            old: &mut models,
            meshes: &mut self.meshes,
        };
        for view in views {
            let [x, y, width, height] = view.rect;
            let size = [
                width.min(w.saturating_sub(x)),
                height.min(h.saturating_sub(y)),
            ];
            if size.contains(&0) {
                continue;
            }
            let mut panel = previous.remove(&view.id).unwrap_or_default();
            let image = gpu.paint(&mut panel, view, size, selected);
            let group = self.d.create_bind_group(&BindGroupDescriptor {
                label: None,
                layout: &self.present.get_bind_group_layout(0),
                entries: &[BindGroupEntry {
                    binding: 0,
                    resource: BindingResource::TextureView(&image),
                }],
            });
            outputs.push(([x, y, size[0], size[1]], group));
            self.panels.insert(view.id.clone(), panel);
        }
        drop(previous);
        self.geometry.collect();
        {
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &dst,
                    resolve_target: None,
                    depth_slice: None,
                    ops: Operations {
                        load: LoadOp::Clear(Color::TRANSPARENT),
                        store: StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.present);
            for ([x, y, w, h], group) in &outputs {
                pass.set_viewport(*x as f32, *y as f32, *w as f32, *h as f32, 0., 1.);
                pass.set_scissor_rect(*x, *y, *w, *h);
                pass.set_bind_group(0, group, &[]);
                pass.draw(0..3, 0..1);
            }
        }
        self.q.submit([enc.finish()]);
        self.q.present(frame);
    }
}

struct Painter<'a> {
    d: &'a Device,
    q: &'a Queue,
    enc: &'a mut CommandEncoder,
    renderer: &'a mut mesh::Renderer,
    geometry: &'a mut mesh::Geometry,
    doc: &'a Store,
    old: &'a mut HashMap<NodeId, Model>,
    meshes: &'a mut HashMap<NodeId, Model>,
}

fn extent(v: &TextureView) -> [u32; 2] {
    [v.texture().width(), v.texture().height()]
}

impl Painter<'_> {
    fn paint(
        &mut self,
        panel: &mut Panel,
        view: &super::View,
        size: [u32; 2],
        selected: Option<NodeId>,
    ) -> TextureView {
        let doc = self.doc;
        let Panel {
            scene,
            lists,
            cameras,
            output,
        } = panel;
        scene.reset();
        if composition::dims(doc.tree(), view.page) == Some(Dims::Three) {
            lists.clear();
            *output = None;
            cameras.truncate(1);
            return self.spatial(cameras, 0, size, view.page, None, None, view);
        }
        let viewport = Rect::new(0., 0., size[0] as f64, size[1] as f64);
        let mut textures = mesh::TextureBindings::default();
        let mut previous = std::mem::take(lists).into_iter();
        let (device, queue) = (self.d, self.q);
        let mut replay =
            |geometry: &mut mesh::Geometry,
             scene: &mut mesh::Scene,
             commands: Vec<DrawCmd>,
             m: Affine,
             embed: Option<(mesh::TextureId, Rect, Affine, f32)>| {
                let list = previous
                    .next()
                    .filter(|l| l.cmds() == commands)
                    .unwrap_or_else(|| Arc::new(Recorded::of(commands)));
                let mut i = 0;
                let mut image = embed;
                while i < list.cmds().len() {
                    if !matches!(list.cmds()[i], DrawCmd::PushClip { .. })
                        && let Some((key, r, src, a)) = image.take()
                    {
                        if a < 1. {
                            scene.begin(mesh::Effect::Opacity(a));
                        }
                        scene.image(key, m, r, src, false, false);
                        if a < 1. {
                            scene.pop();
                        }
                    }
                    if matches!(list.cmds()[i], DrawCmd::PopLayer) {
                        scene.pop();
                        i += 1;
                    } else {
                        i = geometry.run(device, queue, scene, &list, i, m);
                    }
                }
                lists.push(list);
            };
        let mut highlight = None;
        let bg = background(doc, view.page);
        let base = Recorded::record(|b| b.fill(Affine::IDENTITY, peniko::Color::new(bg), viewport));
        replay(
            self.geometry,
            scene,
            base.cmds().to_vec(),
            Affine::IDENTITY,
            None,
        );
        for item in projection::project(doc, view.page) {
            let m = view.transform * item.world;
            let r = m.transform_rect_bbox(item.bounds);
            if selected == Some(item.id) {
                highlight = Some(r);
            }
            let mut image = None;
            if item.embed
                && let Some((page, cam, w, h)) = composition::embed_3d_extent(doc, item.id)
            {
                if r.intersect(viewport).is_zero_area() || !(w > 0. && h > 0.) {
                    continue;
                }
                let [a, b, c, d, _, _] = m.as_coeffs();
                let dims = [a.hypot(b) * w, c.hypot(d) * h];
                let scale = 4096. / dims[0].max(dims[1]).max(4096.);
                let pixels = dims.map(|s| (s * scale).round().max(1.) as u32);
                let i = textures.len();
                let key = mesh::TextureId(i as u64);
                let tex = self.spatial(cameras, i, pixels, page, cam, Some(item.id), view);
                textures.insert(key, tex);
                let src = Affine::scale_non_uniform(pixels[0] as f64 / w, pixels[1] as f64 / h);
                image = Some((key, item.bounds, src, item.alpha));
            }
            replay(self.geometry, scene, item.commands, m, image);
        }
        cameras.truncate(textures.len());
        if let Some(r) = highlight {
            let outline = Recorded::record(|b| {
                b.stroke(
                    Affine::IDENTITY,
                    kurbo::Stroke::new(2.),
                    peniko::Color::from_rgb8(20, 120, 255),
                    r,
                )
            });
            replay(
                self.geometry,
                scene,
                outline.cmds().to_vec(),
                Affine::IDENTITY,
                None,
            );
        }
        if output.as_ref().is_none_or(|v| extent(v) != size) {
            *output = Some(
                texture(self.d, size, TextureFormat::Rgba8Unorm).create_view(&Default::default()),
            );
        }
        let dst = output.as_ref().unwrap();
        self.renderer
            .render(scene, self.d, self.q, self.enc, dst, &textures);
        dst.clone()
    }

    fn spatial(
        &mut self,
        cameras: &mut Vec<Camera>,
        i: usize,
        size: [u32; 2],
        page: NodeId,
        cam: Option<NodeId>,
        embed: Option<NodeId>,
        view: &super::View,
    ) -> TextureView {
        let orbit = view.orbit;
        let doc = self.doc;
        let tree = doc.tree();
        let [r, g, b, _] = background(doc, page);
        let mut frame = Frame {
            camera: [0.; 28],
            scalars: vec![],
            draws: vec![],
            clear: Color {
                r: linear(r) as f64,
                g: linear(g) as f64,
                b: linear(b) as f64,
                a: 1.,
            },
        };
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        for id in tree.descendants(page).into_iter().rev() {
            let Some(node) = tree.live(id) else { continue };
            let ty = node.ty.name();
            if !matches!(ty, "mesh" | "line3") {
                continue;
            }
            let mut child = id;
            let mut prototype = false;
            while let Some(p) = tree.parent_of(child) {
                if p == page {
                    break;
                }
                if iron_document::expand::is_item_owner(tree, p) && child.item_of(p).is_none() {
                    prototype = true;
                    break;
                }
                child = p;
            }
            if prototype {
                continue;
            }
            if !self.meshes.contains_key(&id) {
                let Some(model) = Model::read(doc, id, ty, self.old.remove(&id)) else {
                    continue;
                };
                self.meshes.insert(id, model);
            }
            let model = &self.meshes[&id];
            let world = pose(doc, id);
            let normal = world.inverse().transpose();
            if !normal.is_finite() {
                continue;
            }
            let center = world.transform_point3(model.center);
            let half = world.x_axis.truncate().abs() * model.half.x
                + world.y_axis.truncate().abs() * model.half.y
                + world.z_axis.truncate().abs() * model.half.z;
            lo = lo.min(center - half);
            hi = hi.max(center + half);
            let mut object = [0.; 40];
            object[..16].copy_from_slice(&world.to_cols_array());
            object[16..32].copy_from_slice(&normal.to_cols_array());
            let [r, g, b, a] = get(doc, id, "fill.color")
                .and_then(|v| v.as_color())
                .unwrap_or(if ty == "line3" {
                    [0.2, 0.2, 0.2, 1.]
                } else {
                    [1.; 4]
                });
            let look = get(doc, id, "mesh.look");
            let look = look.as_ref().and_then(DocValue::as_str);
            let glass = look == Some("glass");
            let a = if glass && a >= 1. { 0.28 } else { a };
            object[32..36].copy_from_slice(&[
                linear(r),
                linear(g),
                linear(b),
                a * number(doc, id, "fill.opacity", 1.).clamp(0., 1.),
            ]);
            object[36] =
                number(doc, id, "mesh.roughness", if glass { 0.06 } else { 0.7 }).clamp(0., 1.);
            object[37] = number(doc, id, "mesh.metallic", 0.).clamp(0., 1.);
            object[38] = (ty == "line3" || look == Some("unlit")) as u8 as f32;
            object[39] = if glass { 0.9 } else { 0.5 };
            frame.draws.push(Draw {
                geometry: model.geometry.clone(),
                object,
                double_sided: glass,
            });
        }
        frame.draws.sort_by_key(|d| d.object[35] < 1.);
        if frame.draws.len() > 1024 {
            log::warn!("3D composition {page} exceeds the forward renderer limit of 1024 draws");
            frame.draws.truncate(1024);
        }
        let aspect = size[0] as f32 / size[1] as f32;
        let (world, fov, near) = if let Some(id) = cam {
            (
                Mat4::from_rotation_y(orbit) * pose(doc, id),
                number(doc, id, "camera.fov", 0.8).clamp(0.01, 3.13),
                number(doc, id, "camera.near", 0.1).max(0.0001),
            )
        } else {
            if !lo.is_finite() {
                lo = -Vec3::ONE;
                hi = Vec3::ONE;
            }
            let param = |key, default| embed.map_or(default, |id| number(doc, id, key, default));
            let yaw = param("orbit.yaw", 0.) + orbit;
            let pitch = param("orbit.pitch", 0.5743).clamp(-1.5, 1.5);
            let zoom = param("orbit.zoom", 1.).clamp(0.05, 50.);
            let fov = if embed.is_some() {
                0.8
            } else {
                std::f32::consts::FRAC_PI_3
            };
            let center = (lo + hi) * 0.5;
            let half = ((hi - lo) * 0.5).max(Vec3::splat(0.1));
            let basis = Mat4::from_rotation_y(yaw) * Mat4::from_rotation_x(-pitch);
            let radius = |axis: glam::Vec4| axis.truncate().abs().dot(half);
            let distance = radius(basis.y_axis).max(radius(basis.x_axis) / aspect) * 1.12
                / ((fov * 0.5).tan() * zoom)
                + radius(basis.z_axis);
            (
                Mat4::from_translation(center + basis.z_axis.truncate() * distance) * basis,
                fov,
                0.01,
            )
        };
        let mut projection = Mat4::perspective_infinite_reverse_rh(fov, aspect, near);
        // Embedded cameras already inherit the 2D panel transform during composition.
        if embed.is_none() {
            let [s, _, _, _, x, y] = view.transform.as_coeffs();
            let z = (s / view.dpr) as f32;
            let shift = Vec3::new(
                z - 1. + 2. * x as f32 / size[0] as f32,
                1. - z - 2. * y as f32 / size[1] as f32,
                0.,
            );
            projection =
                Mat4::from_translation(shift) * Mat4::from_scale(Vec3::new(z, z, 1.)) * projection;
        }
        frame.camera[..16].copy_from_slice(&(projection * world.inverse()).to_cols_array());
        frame.camera[16..19].copy_from_slice(&world.w_axis.truncate().to_array());
        frame.camera[20..].copy_from_slice(&[8., 9., 16., 7_000_000., -8., 9., -10., 2_000_000.]);
        if cameras.get(i).is_none_or(|c| extent(&c.target) != size) {
            // Store linear lighting through an sRGB attachment, then sample
            // the same bytes as display-space RGBA in the vector pipeline.
            let tex = self.d.create_texture(&TextureDescriptor {
                label: Some("3D view"),
                size: Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: 1,
                },
                dimension: TextureDimension::D2,
                format: TextureFormat::Rgba8UnormSrgb,
                view_formats: &[TextureFormat::Rgba8Unorm],
                mip_level_count: 1,
                sample_count: 1,
                usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
            });
            let target = tex.create_view(&Default::default());
            let image = tex.create_view(&TextureViewDescriptor {
                format: Some(TextureFormat::Rgba8Unorm),
                ..Default::default()
            });
            if let Some(camera) = cameras.get_mut(i) {
                camera.renderer.resize(self.d, &tex);
                camera.target = target;
                camera.image = image;
            } else {
                cameras.push(Camera {
                    renderer: Forward::new(self.d, &tex, 1),
                    target,
                    image,
                });
            }
        }
        let camera = &mut cameras[i];
        camera
            .renderer
            .record(self.d, self.q, self.enc, &camera.target, size, &frame);
        camera.image.clone()
    }
}

fn get(doc: &Store, id: NodeId, key: &str) -> Option<DocValue> {
    doc.resolved(id, key.parse().unwrap())
}
fn number(doc: &Store, id: NodeId, key: &str, default: f32) -> f32 {
    get(doc, id, key)
        .and_then(|v| v.as_f64())
        .map(|v| v as f32)
        .filter(|v| v.is_finite())
        .unwrap_or(default)
}
fn background(doc: &Store, page: NodeId) -> [f32; 4] {
    if get(doc, page, "composition.background").is_some_and(|v| v.as_str() == Some("custom")) {
        return get(doc, page, "composition.background_color")
            .and_then(|v| v.as_color())
            .unwrap_or([1.; 4]);
    }
    [1.; 4]
}
fn pose(doc: &Store, id: NodeId) -> Mat4 {
    Mat4::from(glam::Affine3A::from_cols_array(
        &doc.world_affine3(id).to_cols().map(|x| x as f32),
    ))
}
fn linear(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

struct Model {
    asset: String,
    data: Option<DocValue>,
    geometry: Rc<Geometry>,
    center: Vec3,
    half: Vec3,
}
impl Model {
    fn read(doc: &Store, id: NodeId, ty: &str, old: Option<Model>) -> Option<Self> {
        let asset = if ty == "line3" {
            "line3".to_owned()
        } else {
            get(doc, id, "mesh.asset")
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_else(|| "torus".into())
        };
        let data = match asset.as_str() {
            "indexed" => get(doc, id, "mesh.geometry"),
            "line3" => get(doc, id, "line3.points"),
            _ => None,
        };
        if let Some(old) = old
            && old.asset == asset
            && old.data == data
        {
            return Some(old);
        }
        let geometry = match asset.as_str() {
            "indexed" | "cylinder" => draw_from_doc(doc, id)?.geometry,
            "image" => return None,
            "line3" => {
                let points = data.as_ref()?.as_series()?.0;
                if points.len() < 6 {
                    return None;
                }
                let vertices: Vec<_> = points
                    .chunks_exact(3)
                    .map(|p| {
                        [
                            p[0] as f32,
                            p[1] as f32,
                            p[2] as f32,
                            0.,
                            0.,
                            1.,
                            1.,
                            1.,
                            1.,
                            1.,
                        ]
                    })
                    .collect();
                let indices = (1..vertices.len() as u32)
                    .flat_map(|i| [i - 1, i])
                    .collect();
                Rc::new(Geometry {
                    vertices,
                    indices,
                    lines: true,
                })
            }
            _ => Rc::new(primitive(&asset)),
        };
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        for v in &geometry.vertices {
            let p = Vec3::new(v[0], v[1], v[2]);
            if !p.is_finite() {
                return None;
            }
            lo = lo.min(p);
            hi = hi.max(p);
        }
        Some(Self {
            asset,
            data,
            geometry,
            center: (lo + hi) * 0.5,
            half: (hi - lo) * 0.5,
        })
    }
}

// A patch has outward winding along du × dv. Duplicate cube corners so
// each face retains its flat normal, and close both curved seams.
fn primitive(asset: &str) -> Geometry {
    let mut g = Geometry {
        vertices: vec![],
        indices: vec![],
        lines: false,
    };
    let mut patch = |cols: u32, rows: u32, point: &dyn Fn(f32, f32) -> (Vec3, Vec3)| {
        let base = g.vertices.len() as u32;
        for j in 0..=rows {
            for i in 0..=cols {
                let (p, n) = point(i as f32 / cols as f32, j as f32 / rows as f32);
                g.vertices
                    .push([p.x, p.y, p.z, n.x, n.y, n.z, 1., 1., 1., 1.]);
                if i < cols && j < rows {
                    let a = base + j * (cols + 1) + i;
                    let b = a + cols + 1;
                    g.indices.extend([a, a + 1, b, b, a + 1, b + 1]);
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
    g
}
