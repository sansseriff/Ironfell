// Probe-only adapter. Live capture reads the resolved scene just before extraction.
// Replay owns plain wgpu handles and immutable CPU data. No document writes.
mod forward;
pub(crate) mod lifecycle;
mod workloads;
pub(crate) mod validity;
pub(crate) mod retained;
use self::forward::{Draw, Forward, Frame, Geometry};
use super::{Convert, ExtractedViews, RetainedRenderer, Surround};
use crate::bevy_app::scene3d::{EmbedCam, ScreenRect, ViewImage};
use bevy::render::{
    render_asset::RenderAssets,
    renderer::{RenderAdapter, RenderDevice, RenderQueue},
    texture::GpuImage,
};
use bevy::{app::SubApps, camera::visibility::RenderLayers, mesh::VertexAttributeValues, prelude::*};
use serde_json::{Value, json};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

thread_local! {static STATE:RefCell<Probe>=RefCell::default();}
#[derive(Default)]
struct Probe {
    canvas: Option<web_sys::OffscreenCanvas>,
    mode: String,
    ids: Vec<iron_document::NodeId>,
    cache: HashMap<AssetId<Mesh>, Rc<Geometry>>,
    frames: Vec<Frame>,
    synthetic: Option<Vec<Frame>>,
    gpu: Option<Gpu>,
    cursor: usize,
    pinned: bool,
    cut: Cut,
    js: Option<js_sys::Function>,
    bytes: usize,
    draws: usize,
}
// Isolate worker, submission, drawing and presentation costs on the same
// device. Graph and Dynamic resume live model evaluation.
#[derive(Default, Clone, Copy, PartialEq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
enum Cut {
    Idle,
    Javascript,
    Fused,
    Graph,
    Dynamic,
    LiveFused,
    Empty,
    Camera,
    Composite,
    Present,
    #[default]
    Full,
}

struct Gpu {
    d: wgpu::Device,
    q: wgpu::Queue,
    adapter: wgpu::Adapter,
    forward: Forward,
    target: wgpu::TextureView,
    size: [u32; 2],
    view: Entity,
    pos: UVec2,
    extent: UVec2,
    output: wgpu::TextureView,
    surround: Surround,
    convert: Convert,
    window: Option<WindowPass>,
}
pub fn init(canvas: web_sys::OffscreenCanvas) {
    STATE.with_borrow_mut(|p| {
        *p = Probe {
            canvas: Some(canvas),
            ..default()
        }
    });
}
// Each launch moves in one direction. Once the probe has configured the
// worker surface Bevy cannot resume presenting to it.
pub fn command(args: &[Value]) -> String {
    STATE.with_borrow_mut(|p| {
        if let Some(mode) = args.first().and_then(Value::as_str) {
            if mode == "retained" { return retained::control(args.get(1).and_then(Value::as_str)); }
            if mode == "validity" {
                return validity::control(args.get(1).and_then(Value::as_str));
            }
            if mode == "pixels" { return read_pixels(); }
            if mode == "seed" {
                let g = p.gpu.as_ref().unwrap();
                let f = &p.frames[0];
                let r = g.surround.rect;
                let t = g.target.texture();
                let o = g.output.texture();
                let canvas = p.canvas.as_ref().unwrap();
                let c = f.clear;
                assert_eq!(p.ids.len(), f.draws.len());
                save_pixels(g.d.as_webgpu().unwrap().as_ref(),g.surround.view.texture().as_webgpu().unwrap().as_ref());
                return json!({"camera":f.camera,"clear":[c.r,c.g,c.b,c.a],"ids":p.ids,
                    "rect":[r.x0 as i32,r.y0 as i32,r.x1 as i32,r.y1 as i32],
                    "canvas":[canvas.width(),canvas.height()],"size":g.size,
                    "target":[t.width(),t.height()],"output":[o.width(),o.height()],
                    "pos":g.pos.to_array(),"extent":g.extent.to_array(),"convert":super::CONVERT_WGSL}).to_string();
            }
            if mode == "experiment" {
                assert!(matches!(p.mode.as_str(), "live" | "direct" | "bare" | "hosted"));
                lifecycle::set(args[1].as_str().unwrap());
                return "true".into();
            }
            if mode == "timeline" {
                TIMELINE.set(args[1].as_bool().unwrap());
                return "true".into();
            }
            if mode == "workload" {
                let name = args[1].as_str().unwrap();
                p.synthetic = (name != "coax").then(|| workloads::sequence(name));
                p.cursor = 0;
                p.pinned = false;
                return "true".into();
            }
            if mode == "background" {
                let f = &mut p.gpu.as_mut().unwrap().forward;
                f.cache_opaque = args[1].as_bool().unwrap();
                return "true".into();
            }
            match (p.mode.as_str(), mode) {
                ("", "hold") | ("hold", "still") => {}
                ("" | "still", "live" | "msaa") => {
                    p.frames.clear();
                    p.gpu = None;
                }
                ("live" | "msaa", "hosted") => assert_eq!(p.frames.len(), 60),
                ("hosted", "bare") => {
                    let g = p.gpu.as_mut().unwrap();
                    g.window = Some(WindowPass::new(g, p.canvas.clone().unwrap()));
                }
                ("bare", "cut") => {
                    p.cut = serde_json::from_value(args[1].clone()).expect("unknown replay cut");
                    p.cursor = args.get(2).and_then(Value::as_u64).unwrap_or(0) as usize;
                    assert!(p.cursor < p.frames.len());
                    p.pinned = args.len()>2;
                    if p.cut == Cut::Javascript && p.js.is_none() {
                        p.js = Some(javascript(
                            p.gpu.as_ref().unwrap(),
                            p.canvas.as_ref().unwrap(),
                            &p.frames,
                        ));
                    }
                    return "true".into();
                }
                ("bare", "direct") => {}
                ("hosted" | "bare", "pin") => {
                    p.cursor = args.get(1).and_then(Value::as_u64).unwrap_or(0) as usize;
                    assert!(p.cursor < p.frames.len());
                    p.pinned = true;
                    return "true".into();
                }
                _ => panic!("unexpected probe transition"),
            }
            p.mode = mode.into();
            p.pinned = false;
            p.cursor = 0;
            p.draws = 0;
            p.bytes = 0;
        }
        let counts = p.synthetic.as_ref().unwrap_or(&p.frames).first().map(|f| {
            json!({
                "objects": f.draws.len(), "lines": f.draws.iter().filter(|d| d.geometry.lines).count(),
                "unlit": f.draws.iter().filter(|d| d.object[38]>0.).count(),
                "blended": f.draws.iter().filter(|d| d.object[35]<1.).count(),
                "indices": f.draws.iter().map(|d| d.geometry.indices.len()).sum::<usize>(),
            })
        });
        json!({"graph":GRAPH.with_borrow(|g|g.clone()),"answers":ANSWERS.with_borrow(|a|a.clone()), "mode":p.mode,"frames":p.frames.len(),"submitted":p.draws,"bytes":p.bytes,
            "hits":p.gpu.as_ref().map(|g|g.forward.hits).unwrap_or(0),
            "builds":p.gpu.as_ref().map(|g|g.forward.builds).unwrap_or(0),
            "allocation":p.gpu.as_ref().map(|g|g.target.texture().width()*g.target.texture().height()*4),
            "scene":counts,"size":p.gpu.as_ref().map(|g|g.size)})
        .to_string()
    })
}
fn geometry(mesh: &Mesh) -> Geometry {
    let Some(VertexAttributeValues::Float32x3(pos)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
        panic!("missing positions")
    };
    let lines = mesh.primitive_topology() == wgpu::PrimitiveTopology::LineList;
    assert!(lines || mesh.primitive_topology() == wgpu::PrimitiveTopology::TriangleList);
    let colors = mesh.attribute(Mesh::ATTRIBUTE_COLOR);
    let normals = mesh.attribute(Mesh::ATTRIBUTE_NORMAL);
    let vertices = pos
        .iter()
        .enumerate()
        .map(|(i, &[x, y, z])| {
            let [a, b, c] = match normals {
                Some(VertexAttributeValues::Float32x3(n)) => n[i],
                _ if lines => [0., 0., 1.],
                _ => panic!("missing normals"),
            };
            let [r, g, b2, alpha] = match colors {
                Some(VertexAttributeValues::Float32x4(values)) => values[i],
                None => [1.; 4],
                _ => panic!("unsupported vertex colour"),
            };
            [x, y, z, a, b, c, r, g, b2, alpha]
        })
        .collect();
    let indices = mesh.indices().map_or_else(
        || (0..pos.len() as u32).collect(),
        |idx| idx.iter().map(|i| i as u32).collect(),
    );
    Geometry {
        vertices,
        indices,
        lines,
    }
}
fn capture(
    world: &mut World,
    origins: &mut Vec<iron_document::NodeId>,
    cache: &mut HashMap<AssetId<Mesh>, Rc<Geometry>>,
) -> (Frame, Handle<Image>, [u32; 2]) {
    let mut cams = world
        .query_filtered::<(&mut Camera, &GlobalTransform, &RenderLayers, &ViewImage, &ScreenRect), With<EmbedCam>>(
        );
    let (mut cam, pose, layers, image, screen) = cams.single_mut(world).expect("one active coax embed");
    let mut camera = [0.; 28];
    camera[..16].copy_from_slice(&(cam.clip_from_view() * pose.to_matrix().inverse()).to_cols_array());
    camera[16..19].copy_from_slice(&pose.translation().to_array());
    let (layers, image, size) = (layers.clone(), image.image.clone(), screen.size.to_array());
    cam.is_active = false;
    let lights = world
        .query::<(&PointLight, &GlobalTransform)>()
        .iter(world)
        .map(|(l, t)| t.translation().extend(l.intensity))
        .collect::<Vec<_>>();
    assert_eq!(lights.len(), 2);
    for (dst, l) in camera[20..].chunks_exact_mut(4).zip(lights) {
        dst.copy_from_slice(&l.to_array());
    }
    let [r, g, b, a] = world
        .resource::<ClearColor>()
        .0
        .to_linear()
        .to_f32_array()
        .map(f64::from);
    let mut frame = Frame {
        scalars: vec![],
        camera,
        clear: wgpu::Color { r, g, b, a },
        draws: vec![],
    };
    let mut query = world.query::<(
        Entity,
        &Mesh3d,
        &MeshMaterial3d<StandardMaterial>,
        &GlobalTransform,
        &RenderLayers,
        &InheritedVisibility,
    )>();
    let meshes = world.resource::<Assets<Mesh>>();
    let materials = world.resource::<Assets<StandardMaterial>>();
    let mut items: Vec<_> = query
        .iter(world)
        .filter(|(_, _, _, _, l, v)| v.get() && l.intersects(&layers))
        .collect();
    items.sort_by_key(|x| x.0);
    let mut ids = Vec::new();
    for (entity, mesh, material, t, _, _) in items {
        let geo = cache
            .entry(mesh.id())
            .or_insert_with(|| Rc::new(geometry(meshes.get(mesh.id()).unwrap())))
            .clone();
        if geo.indices.is_empty() {
            continue;
        }
        let m = materials.get(material.id()).unwrap();
        assert!(m.base_color_texture.is_none());
        let mut object = [0.; 40];
        let model = t.to_matrix();
        object[..16].copy_from_slice(&model.to_cols_array());
        object[16..32].copy_from_slice(&model.inverse().transpose().to_cols_array());
        object[32..36].copy_from_slice(&m.base_color.to_linear().to_f32_array());
        object[36..].copy_from_slice(&[m.perceptual_roughness, m.metallic, f32::from(m.unlit), m.reflectance]);
        ids.push((object[35] < 1., entity));
        frame.draws.push(Draw {
            geometry: geo,
            object,
            double_sided: m.cull_mode.is_none(),
        });
    }
    cache.retain(|id, _| meshes.contains(*id));
    if origins.is_empty() {
        ids.sort_by_key(|x| x.0);
        origins.extend(ids.iter().filter_map(|x|world.get::<crate::document_bridge::Provenance>(x.1).map(|p|p.0)));
    }
    if lifecycle::is("bridge") {
        ids.sort_by_key(|x| x.0);
        lifecycle::detach(world, ids);
    }
    frame.draws.sort_by_key(|d| d.object[35] < 1.);
    assert!(!frame.draws.is_empty());
    (frame, image, size)
}
use wasm_bindgen::prelude::*;
#[wasm_bindgen(module = "/benchmarks/render/coax3d/webgpu.js")]
extern "C" {
    fn save_pixels(device: &JsValue, texture: &JsValue);
    fn read_pixels() -> String;
    #[wasm_bindgen(js_name = makeRenderer)]
    fn make_renderer(
        device: &JsValue,
        canvas: &web_sys::OffscreenCanvas,
        target: &JsValue,
        output: &JsValue,
        surround: &JsValue,
        rect: &JsValue,
        config: &str,
    ) -> js_sys::Function;
}

// This control requires a static camera and geometry. Fail rather than silently
// feeding the JS renderer stale meshes if the fixture changes.
fn javascript(g: &Gpu, canvas: &web_sys::OffscreenCanvas, frames: &[Frame]) -> js_sys::Function {
    let first = &frames[0];
    let meshes: Vec<_> = first
        .draws
        .iter()
        .map(|draw| {
            assert!(!draw.geometry.lines);
            json!({"vertices":draw.geometry.vertices,"indices":draw.geometry.indices,
               "doubleSided":draw.double_sided,"alpha":draw.object[35]<1.})
        })
        .collect();
    let objects: Vec<_> = frames
        .iter()
        .map(|frame| {
            assert_eq!(frame.camera, first.camera);
            assert_eq!(frame.draws.len(), first.draws.len());
            frame
                .draws
                .iter()
                .zip(&first.draws)
                .map(|(d, initial)| {
                    assert!(Rc::ptr_eq(&d.geometry, &initial.geometry));
                    assert_eq!(d.double_sided, initial.double_sided);
                    assert_eq!(d.object[35] < 1., initial.object[35] < 1.);
                    d.object.as_slice()
                })
                .collect::<Vec<_>>()
        })
        .collect();
    let c = first.clear;
    let config = json!({"camera":first.camera,"frames":objects,"meshes":meshes,"size":g.size,
        "viewport":[g.pos.x,g.pos.y,g.extent.x,g.extent.y],"clear":[c.r,c.g,c.b,c.a],
        "forward":include_str!("forward.wgsl"), "convert":super::CONVERT_WGSL,
        "present":format!("const offset=vec2i({},{});\n{}",g.pos.x,g.pos.y,include_str!("present.wgsl"))});
    make_renderer(
        g.d.as_webgpu().unwrap().as_ref(),
        canvas,
        g.target.texture().as_webgpu().unwrap().as_ref(),
        g.output.texture().as_webgpu().unwrap().as_ref(),
        g.surround.view.as_webgpu().unwrap().as_ref(),
        g.surround.params.as_webgpu().unwrap().as_ref(),
        &config.to_string(),
    )
}

struct WindowPass {
    surface: wgpu::Surface<'static>,
    pipe: wgpu::RenderPipeline,
    group: wgpu::BindGroup,
    fused: (wgpu::RenderPipeline, wgpu::BindGroup),
}
impl WindowPass {
    fn new(g: &Gpu, canvas: web_sys::OffscreenCanvas) -> Self {
        use wgpu::*;
        let (w, h) = (canvas.width(), canvas.height());
        let surface = Instance::default()
            .create_surface(SurfaceTarget::OffscreenCanvas(canvas))
            .unwrap();
        let config = surface.get_default_config(&g.adapter, w, h).unwrap();
        surface.configure(&g.d, &config);
        let code = format!(
            "const offset=vec2i({},{});\n{}",
            g.pos.x,
            g.pos.y,
            include_str!("present.wgsl")
        );
        let pipeline = |code: String, entry| {
            let shader = g.d.create_shader_module(ShaderModuleDescriptor {
                label: None,
                source: ShaderSource::Wgsl(code.into()),
            });
            g.d.create_render_pipeline(&RenderPipelineDescriptor {
                label: Some("coax present"),
                layout: None,
                vertex: VertexState {
                    module: &shader,
                    entry_point: Some("vs"),
                    compilation_options: default(),
                    buffers: &[],
                },
                fragment: Some(FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: default(),
                    targets: &[Some(config.format.into())],
                }),
                primitive: default(),
                depth_stencil: None,
                multisample: default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let pipe = pipeline(code, "fs");
        let source = super::CONVERT_WGSL.replace(
            "let pos = vec2<i32>(in.pos.xy);",
            &format!("let pos = vec2<i32>(in.pos.xy) - vec2i({},{});", g.pos.x, g.pos.y),
        );
        let fused_pipe = pipeline(source, "composite");
        let fused_group = g.d.create_bind_group(&BindGroupDescriptor {
            layout: &fused_pipe.get_bind_group_layout(0),
            label: None,
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: BindingResource::TextureView(&g.target),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::TextureView(&g.surround.view),
                },
                BindGroupEntry {
                    binding: 2,
                    resource: g.surround.params.as_entire_binding(),
                },
            ],
        });
        let group = g.d.create_bind_group(&BindGroupDescriptor {
            layout: &pipe.get_bind_group_layout(0),
            label: None,
            entries: &[BindGroupEntry {
                binding: 0,
                resource: BindingResource::TextureView(&g.output),
            }],
        });
        Self {
            surface,
            pipe,
            group,
            fused: (fused_pipe, fused_group),
        }
    }
    fn record(&self, enc: &mut wgpu::CommandEncoder, g: &Gpu, fused: bool) -> wgpu::SurfaceTexture {
        use wgpu::*;
        let frame = match self.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(f) | CurrentSurfaceTexture::Suboptimal(f) => f,
            _ => panic!("lost canvas"),
        };
        let view = frame.texture.create_view(&default());
        let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &view,
                resolve_target: None,
                depth_slice: None,
                ops: Operations {
                    load: LoadOp::Clear(Color::TRANSPARENT),
                    store: StoreOp::Store,
                },
            })],
            ..default()
        });
        pass.set_scissor_rect(g.pos.x, g.pos.y, g.extent.x, g.extent.y);
        let (pipe, group) = if fused {
            (&self.fused.0, &self.fused.1)
        } else {
            (&self.pipe, &self.group)
        };
        pass.set_pipeline(pipe);
        pass.set_bind_group(0, group, &[]);
        pass.draw(0..3, 0..1);
        frame
    }
}
impl Gpu {
    fn new(subs: &SubApps, image: &Handle<Image>, size: [u32; 2], samples: u32) -> Self {
        let w = subs.sub_apps.values().next().unwrap().world();
        let d = w.resource::<RenderDevice>().wgpu_device().clone();
        let q = w.resource::<RenderQueue>().clone().into_inner();
        let adapter = w.resource::<RenderAdapter>().clone().into_inner();
        let images = w.resource::<RenderAssets<GpuImage>>();
        let target = (*images.get(image).unwrap().texture_view).clone();
        let forward = Forward::new(&d, target.texture(), samples);
        let state = w.resource::<RetainedRenderer>().0.lock().unwrap();
        let (view, s) = state
            .targets
            .iter()
            .find_map(|(key, t)| {
                let s = t.surround.as_ref()?;
                (s.ready && t.textures[0].1 == *image).then_some((key.unwrap(), s))
            })
            .expect("coax surround must already be warm");
        let surround = Surround {
            view: s.view.clone(),
            params: s.params.clone(),
            rect: s.rect,
            ready: true,
        };
        let v = &w.resource::<ExtractedViews>().0[&view];
        let extent = subs.main.world().get::<crate::vector::VectorView>(view).unwrap().size;
        let output = (*images.get(&v.image).unwrap().texture_view).clone();
        let convert = Convert::new(&d);
        Self {
            d,
            q,
            adapter,
            target,
            forward,
            size,
            view,
            extent,
            pos: v.pos,
            output,
            surround,
            convert,
            window: None,
        }
    }
    fn submit(&mut self, frame: &Frame, cut: Cut) -> usize {
        if cut == Cut::Idle {
            return 0;
        }
        let mut enc = self.d.create_command_encoder(&default());
        let bytes = if matches!(cut, Cut::Camera | Cut::Composite | Cut::Full | Cut::Fused) {
            self.forward
                .record(&self.d, &self.q, &mut enc, &self.target, self.size, frame)
        } else {
            0
        };
        if self.window.is_some() && matches!(cut, Cut::Composite | Cut::Full) {
            self.convert
                .record(&self.d, &mut enc, &self.target, &self.output, Some(&self.surround));
        }
        let presented = self
            .window
            .as_ref()
            .filter(|_| matches!(cut, Cut::Present | Cut::Full | Cut::Fused))
            .map(|window| window.record(&mut enc, self, cut == Cut::Fused));
        self.q.submit([enc.finish()]);
        if let Some(frame) = presented {
            self.q.present(frame);
        }
        bytes
    }
}
pub fn live(subs: &mut SubApps) -> bool {
    STATE.with_borrow_mut(|p| {
        if p.mode.is_empty() {
            if retained::live(subs) { return true; }
            validity::omit_camera(subs.main.world_mut());
            return false;
        }
        if p.mode == "bare" && p.cut == Cut::Graph {
            p.draws += 1;
            return true;
        }
        if lifecycle::is("bridge") && lifecycle::draw(p) {
            return true;
        }
        if lifecycle::is("frozen") || lifecycle::is("recorded") || lifecycle::is("paused") || lifecycle::is("no_gpu") {
            let w = subs.main.world_mut();
            w.query_filtered::<&mut Camera, With<EmbedCam>>().single_mut(w).unwrap().is_active = false;
            let g = p.gpu.as_mut().unwrap();
            let _timer = Timer::new("coax forward");
            if !lifecycle::is("no_gpu") {
                p.bytes += g.submit(&p.frames[p.cursor], Cut::Full);
            }
            p.cursor = (p.cursor + 1) % p.frames.len();
            p.draws += 1;
            return g.window.is_some();
        }
        let timer = Timer::new("coax capture");
        let (frame, image, size) = { let p = &mut *p; capture(subs.main.world_mut(), &mut p.ids, &mut p.cache) };
        drop(timer);
        let g = p
            .gpu
            .get_or_insert_with(|| Gpu::new(subs, &image, size, if p.mode == "msaa" { 4 } else { 1 }));
        assert_eq!(g.size, size);
        let start = bevy::platform::time::Instant::now();
        p.bytes += g.submit(&frame, if p.cut == Cut::LiveFused { Cut::Fused } else { Cut::Full });
        crate::perf::schedule_named("coax forward", start);
        p.draws += 1;
        if lifecycle::is("bridge") {
            lifecycle::seed(frame);
        } else if p.frames.len() < 60 {
            p.frames.push(frame);
        }
        g.window.is_some()
    })
}
pub fn replay(app: &mut crate::WorkerApp) -> bool {
    lifecycle::calibrate();
    if retained::frozen(app) { return true; }
    STATE.with_borrow_mut(|p| {
        if p.mode == "bare" && matches!(p.cut, Cut::Graph | Cut::Dynamic | Cut::LiveFused) {
            return false;
        }
        if p.mode == "hold" {
            return true;
        }
        if p.mode == "still" && p.gpu.is_none() {
            let subs = app.sub_apps_mut();
            let (frame, image, size) = { let p = &mut *p; capture(subs.main.world_mut(), &mut p.ids, &mut p.cache) };
            p.gpu = Some(Gpu::new(subs, &image, size, 1));
            p.frames.push(frame);
        }
        if !matches!(p.mode.as_str(), "hosted" | "bare" | "still") {
            return false;
        }
        let start = bevy::platform::time::Instant::now();
        let g = p.gpu.as_mut().unwrap();
        let timer = Timer::new("coax forward");
        p.bytes += if p.cut == Cut::Javascript {
            p.js.as_ref()
                .unwrap()
                .call1(&JsValue::UNDEFINED, &JsValue::from(p.cursor as u32))
                .unwrap()
                .as_f64()
                .unwrap() as usize
        } else {
            g.submit(&p.synthetic.as_ref().unwrap_or(&p.frames)[p.cursor], p.cut)
        };
        drop(timer);
        if !p.pinned {
            p.cursor = (p.cursor + 1) % p.frames.len();
        }
        p.draws += 1;
        if g.window.is_none() && !lifecycle::alternate(start) {
            let subs = app.sub_apps_mut();
            let sub = subs.sub_apps.values_mut().next().unwrap();
            sub.world()
                .resource::<RetainedRenderer>()
                .0
                .lock()
                .unwrap()
                .targets
                .get_mut(&Some(g.view))
                .unwrap()
                .rendered = false;
            let timer = Timer::new("render: extract");
            sub.extract(subs.main.world_mut());
            drop(timer);
            let timer = Timer::new("render: update");
            sub.update();
            drop(timer);
            subs.main.world_mut().clear_trackers();
        }
        crate::perf::schedule_named("coax replay", start);
        crate::perf::end_frame(start);
        true
    })
}

pub(crate) struct Timer(&'static str, bevy::platform::time::Instant);
impl Timer {
    pub(crate) fn new(name: &'static str) -> Self {
        Self(name, bevy::platform::time::Instant::now())
    }
}
impl Drop for Timer {
    fn drop(&mut self) {
        crate::perf::schedule_named(self.0, self.1);
    }
}

thread_local! {
    static ANSWERS:RefCell<std::collections::BTreeMap<String,u64>>=RefCell::default();
}
pub(crate) fn answer(node: String) {
    ANSWERS.with_borrow_mut(|a| *a.entry(node).or_default() += 1);
}

// Keep graph counters separate from the borrowed render probe during live ticks.
thread_local! {
    pub(crate) static TIMELINE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static GRAPH: RefCell<std::collections::BTreeMap<&'static str, u64>> = RefCell::default();
    static AFTER_TOOLS: std::cell::Cell<bool> = const {std::cell::Cell::new(false)};
}
pub(crate) fn count(key: &'static str, n: usize) {
    GRAPH.with_borrow_mut(|c| *c.entry(key).or_default() += n as u64);
}
pub(crate) fn after_tools(after: bool) {
    if !after { EARLY.with_borrow_mut(|e| e.clear()); }
    AFTER_TOOLS.set(after);
}
pub(crate) fn sync_stage(early: &'static str, late: &'static str) -> &'static str {
    if AFTER_TOOLS.get() { late } else { early }
}

thread_local! {
    static EARLY: RefCell<std::collections::BTreeSet<iron_document::NodeId>> = RefCell::default();
}
pub(crate) fn affected(nodes: &std::collections::BTreeSet<iron_document::NodeId>) {
    EARLY.with_borrow_mut(|earlier| {
        if AFTER_TOOLS.get() {
            count("both passes", earlier.intersection(nodes).count());
        } else {
            earlier.clone_from(nodes);
        }
    });
}
