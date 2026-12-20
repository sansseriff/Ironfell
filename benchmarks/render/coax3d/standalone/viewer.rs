#![cfg(target_arch = "wasm32")]
#[path = "../forward.rs"]
mod forward;
#[path = "../../../../src/retained_buffer.rs"]
mod retained_buffer;
use forward::{Draw, Forward, Frame, Geometry};
use iron_document::{Interest, NodeId, Store, query};
use serde::Deserialize;
use serde_json::{Value, json};
use wasm_bindgen::prelude::*;
use wgpu::{util::DeviceExt, *};

#[derive(Deserialize)]
struct Seed {
    camera: [f32; 28],
    clear: [f64; 4],
    ids: Vec<NodeId>,
    size: [u32; 2],
    rect: [i32; 4],
    pos: [u32; 2],
    extent: [u32; 2],
    output: [u32; 2],
    target: [u32; 2],
    convert: String,
}
// Resolve indexed meshes directly after the JS queries settle. Coax has
// immutable topology, material class and finish while time advances.
fn draw_from_doc(doc: &Store, id: NodeId) -> Option<Draw> {
    use glam::Vec3;
    let get = |name: &str| doc.resolved(id, name.parse().unwrap());
    if get("mesh.asset").is_some_and(|v| v.as_str() == Some("cylinder")) {
        return Some(pulse());
    }
    let value = get("mesh.geometry")?;
    let field = |name: &str| {
        value
            .field(name)
            .and_then(|v| v.as_series().map(|(s, _)| s.clone()))
    };
    let positions = field("positions")?;
    let points: Vec<_> = positions
        .chunks_exact(3)
        .map(|p| Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32))
        .collect();
    let indices: Vec<u32> = field("indices")?
        .iter()
        .map(|&i| {
            assert!(i >= 0. && i.fract() == 0. && i < points.len() as f64);
            i as u32
        })
        .collect();
    assert_eq!(indices.len() % 3, 0);
    let normals = if let Some(values) = field("normals") {
        values
            .chunks_exact(3)
            .map(|p| Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32))
            .collect()
    } else {
        let mut normals = vec![Vec3::ZERO; points.len()];
        for t in indices.chunks_exact(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| i as usize);
            let cross = (points[b] - points[a]).cross(points[c] - points[a]);
            for i in [a, b, c] {
                normals[i] += cross;
            }
        }
        normals
            .into_iter()
            .map(Vec3::normalize_or_zero)
            .collect::<Vec<_>>()
    };
    let colors = field("colors");
    let vertices = points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let n = normals[i];
            let mut v = [p.x, p.y, p.z, n.x, n.y, n.z, 1., 1., 1., 1.];
            if let Some(c) = &colors {
                for j in 0..4 {
                    v[6 + j] = c[i * 4 + j] as f32;
                }
            }
            v
        })
        .collect();
    let unlit = get("mesh.look").is_some_and(|v| v.as_str() == Some("unlit"));
    let finish = |k, default| {
        let v = get(k)
            .and_then(|v| v.as_f64())
            .filter(|v| v.is_finite())
            .unwrap_or(default);
        (v.clamp(0., 1.) * 1000.).round() as f32 / 1000.
    };
    let mut object = [0.; 40];
    object[36..].copy_from_slice(&[
        if unlit {
            0.5
        } else {
            finish("mesh.roughness", 0.7)
        },
        if unlit {
            0.
        } else {
            finish("mesh.metallic", 0.)
        },
        unlit as u8 as f32,
        0.5,
    ]);
    Some(Draw {
        geometry: std::rc::Rc::new(Geometry {
            vertices,
            indices,
            lines: false,
        }),
        object,
        double_sided: false,
    })
}

#[wasm_bindgen]
extern "C" {
    fn enqueue(json: &str);
    fn collect() -> String;
    #[wasm_bindgen(js_namespace=performance, js_name=now)]
    fn now_ms() -> f64;
}
fn send(due: Vec<query::Request>) {
    if due.is_empty() {
        return;
    }
    let jobs:Vec<_>=due.into_iter().map(|r|{
        assert!(r.action.is_none() && r.model.starts_with("code:"));
        let links:Vec<_>=r.links.iter().map(|l|json!({"field":l.field,"node":l.node,"path":l.path})).collect();
        json!({"node":r.node,"seq":r.seq,"model":r.model,"source":r.source,"input":query::to_plain(&r.input),"links":links})
    }).collect();
    enqueue(&serde_json::to_string(&jobs).unwrap());
}

#[wasm_bindgen]
pub struct Viewer {
    doc: Store,
    ids: Vec<NodeId>,
    frame: Frame,
    renderer: Forward,
    d: Device,
    q: Queue,
    surface: Surface<'static>,
    target: TextureView,
    output: TextureView,
    surround: TextureView,
    rect: Buffer,
    convert: RenderPipeline,
    present: RenderPipeline,
    group: BindGroup,
    size: [u32; 2],
    pos: [u32; 2],
    extent: [u32; 2],
    stats: [f64; 9],
}
fn pipeline(d: &Device, src: String, entry: &str, format: TextureFormat) -> RenderPipeline {
    let shader = d.create_shader_module(ShaderModuleDescriptor {
        label: None,
        source: ShaderSource::Wgsl(src.into()),
    });
    d.create_render_pipeline(&RenderPipelineDescriptor {
        label: None,
        layout: None,
        vertex: VertexState {
            module: &shader,
            entry_point: Some("vs"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(FragmentState {
            module: &shader,
            entry_point: Some(entry),
            targets: &[Some(format.into())],
            compilation_options: Default::default(),
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}
#[wasm_bindgen]
impl Viewer {
    pub async fn init(
        canvas: web_sys::OffscreenCanvas,
        document: &str,
        seed: &str,
        pixels: &[u8],
        w: u32,
        h: u32,
    ) -> Viewer {
        console_error_panic_hook::set_once();
        let s: Seed = serde_json::from_str(seed).unwrap();
        let mut doc = Store::load(document).unwrap();
        doc.set_observe_all(false);
        let ids = s.ids;
        assert_eq!(ids.len(), 11);
        doc.observe(Interest::Region {
            composition: "#1".parse().unwrap(),
            rect: [-1e6, -1e6, 2e6, 2e6],
            zoom: 1.,
        });
        doc.observe(Interest::Nodes(ids.clone()));
        doc.set_motion(true);
        let [r, g, b, a] = s.clear;
        let frame = Frame {
            camera: s.camera,
            clear: Color { r, g, b, a },
            draws: vec![],
            scalars: vec![],
        };
        let instance = Instance::default();
        let dims = (canvas.width(), canvas.height());
        let surface = instance
            .create_surface(SurfaceTarget::OffscreenCanvas(canvas))
            .unwrap();
        let adapter = instance
            .request_adapter(&RequestAdapterOptions {
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await
            .unwrap();
        let (d, q) = adapter
            .request_device(&DeviceDescriptor::default())
            .await
            .unwrap();
        let config = surface
            .get_default_config(&adapter, dims.0, dims.1)
            .unwrap();
        surface.configure(&d, &config);
        let texture = |[width, height]: [u32; 2], format| {
            d.create_texture(&TextureDescriptor {
                label: None,
                size: Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                dimension: TextureDimension::D2,
                format,
                mip_level_count: 1,
                sample_count: 1,
                usage: TextureUsages::RENDER_ATTACHMENT
                    | TextureUsages::TEXTURE_BINDING
                    | TextureUsages::COPY_DST,
                view_formats: &[],
            })
        };
        let target = texture(s.target, TextureFormat::Rgba8UnormSrgb);
        let renderer = Forward::new(&d, &target, 1);
        let output = texture(s.output, TextureFormat::Rgba8Unorm).create_view(&Default::default());
        let bg = texture([w, h], TextureFormat::Rgba8Unorm);
        q.write_texture(
            bg.as_image_copy(),
            pixels,
            TexelCopyBufferLayout {
                bytes_per_row: Some(w * 4),
                ..Default::default()
            },
            bg.size(),
        );
        let rect = d.create_buffer_init(&util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&s.rect),
            usage: BufferUsages::UNIFORM,
        });
        let convert = pipeline(&d, s.convert, "composite", TextureFormat::Rgba8Unorm);
        let present = pipeline(
            &d,
            format!(
                "const offset=vec2i({},{});\n{}",
                s.pos[0],
                s.pos[1],
                include_str!("../present.wgsl")
            ),
            "fs",
            config.format,
        );
        let group = d.create_bind_group(&BindGroupDescriptor {
            layout: &present.get_bind_group_layout(0),
            label: None,
            entries: &[BindGroupEntry {
                binding: 0,
                resource: BindingResource::TextureView(&output),
            }],
        });
        Viewer {
            doc,
            ids,
            frame,
            renderer,
            d,
            q,
            surface,
            target: target.create_view(&Default::default()),
            output,
            surround: bg.create_view(&Default::default()),
            rect,
            convert,
            present,
            group,
            size: s.size,
            pos: s.pos,
            extent: s.extent,
            stats: [0.; 9],
        }
    }
    pub fn take(&mut self) -> Vec<f64> {
        std::mem::take(&mut self.stats).to_vec()
    }
    pub fn tick(&mut self, now: f64, mode: u32) {
        let start = now_ms();
        self.stats[0] += 1.;
        if mode == 0 {
            return;
        }
        if mode != 2 {
            let out = self.doc.advance(now);
            self.stats[1] += out.queries.len() as f64;
            send(out.queries);
            let early = self.doc.take_changes().nodes();
            self.stats[2] += early.len() as f64;
            send(self.doc.ask_queries(now).0);
            if !self.doc.pending_queries().is_empty() {
                let answers: Vec<(NodeId, u64, bool, Value)> =
                    serde_json::from_str(&collect()).unwrap();
                for (id, seq, ok, mut value) in answers {
                    assert!(ok, "model failed {id}");
                    if let Some(map) = value.as_object_mut() {
                        map.remove("writes");
                        map.remove("action");
                    }
                    if self
                        .doc
                        .resolve_query(id, seq, Ok(query::from_plain(&value)))
                    {
                        self.stats[3] += 1.;
                    }
                }
                send(self.doc.ask_queries(now).0);
            }
            let late = self.doc.take_changes().nodes();
            self.stats[4] += late.len() as f64;
            let fresh = self.frame.draws.is_empty();
            if fresh {
                let Some(draws) = self
                    .ids
                    .iter()
                    .map(|&id| draw_from_doc(&self.doc, id))
                    .collect::<Option<Vec<_>>>()
                else {
                    return;
                };
                assert_eq!(
                    draws
                        .iter()
                        .map(|d| d.geometry.indices.len())
                        .sum::<usize>(),
                    66504
                );
                self.frame.draws = draws;
            }
            for (&id, draw) in self.ids.iter().zip(&mut self.frame.draws) {
                if !fresh && !early.contains(&id) && !late.contains(&id) {
                    continue;
                }
                let c = self
                    .doc
                    .resolved(id, "fill.color".parse().unwrap())
                    .and_then(|v| v.as_color())
                    .unwrap();
                let pose = self.doc.world_affine3(id).to_cols().map(|v| v as f32);
                let model = glam::Mat4::from(glam::Affine3A::from_cols_array(&pose));
                draw.object[..16].copy_from_slice(&model.to_cols_array());
                draw.object[16..32].copy_from_slice(&model.inverse().transpose().to_cols_array());
                for i in 0..3 {
                    let v = c[i];
                    draw.object[32 + i] = if v <= 0.04045 {
                        v / 12.92
                    } else {
                        ((v + 0.055) / 1.055).powf(2.4)
                    };
                }
                draw.object[35] = c[3];
                self.stats[5] += 1.;
            }
        }
        self.stats[6] += now_ms() - start;
        if mode == 1 {
            return;
        }
        let mut enc = self.d.create_command_encoder(&Default::default());
        self.stats[7] += self.renderer.record(
            &self.d,
            &self.q,
            &mut enc,
            &self.target,
            self.size,
            &self.frame,
        ) as f64;
        if mode == 3 {
            self.q.submit([enc.finish()]);
            return;
        }
        let bind = self.d.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &self.convert.get_bind_group_layout(0),
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: BindingResource::TextureView(&self.target),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::TextureView(&self.surround),
                },
                BindGroupEntry {
                    binding: 2,
                    resource: self.rect.as_entire_binding(),
                },
            ],
        });
        self.pass(&mut enc, &self.output, &self.convert, &bind, false);
        let frame = match self.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(f) | CurrentSurfaceTexture::Suboptimal(f) => f,
            _ => panic!("surface lost"),
        };
        self.pass(
            &mut enc,
            &frame.texture.create_view(&Default::default()),
            &self.present,
            &self.group,
            true,
        );
        self.q.submit([enc.finish()]);
        self.q.present(frame);
        self.stats[8] += 1.;
    }
}
impl Viewer {
    fn pass(
        &self,
        enc: &mut CommandEncoder,
        dst: &TextureView,
        pipe: &RenderPipeline,
        group: &BindGroup,
        window: bool,
    ) {
        let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment {
                view: dst,
                resolve_target: None,
                depth_slice: None,
                ops: Operations {
                    load: LoadOp::Clear(Color::TRANSPARENT),
                    store: StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        if window {
            pass.set_scissor_rect(self.pos[0], self.pos[1], self.extent[0], self.extent[1]);
        }
        pass.set_pipeline(pipe);
        pass.set_bind_group(0, group, &[]);
        pass.draw(0..3, 0..1);
    }
}

// Unit cylinder along Y with separate cap normals. Coax pulse finish is matte.
fn pulse() -> Draw {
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
    let mut object = [0.; 40];
    object[36..].copy_from_slice(&[0.7, 0., 0., 0.5]);
    Draw {
        object,
        double_sided: false,
        geometry: std::rc::Rc::new(Geometry {
            vertices,
            indices,
            lines: false,
        }),
    }
}
