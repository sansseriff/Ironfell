use super::display_list::{DrawCmd, Recorded, Shape};
use kurbo::{Affine, BezPath, PathEl};
use std::{
    cell::{Cell, RefCell},
    sync::Arc,
};
use wgpu::*;
const CAP: usize = 16384;
thread_local! {
 pub static MODE:Cell<usize>=const{Cell::new(0)};
 // Geometry replacements, sample write calls, bytes, masks, uniform writes, composites, stream ticks.
 pub static COUNTS:Cell<[usize;7]>=const{Cell::new([0;7])};
 static STATE:RefCell<State>=RefCell::default();
}
fn add(i: usize, n: usize) {
    let mut c = COUNTS.get();
    c[i] += n;
    COUNTS.set(c);
}
pub fn linked(store: &iron_document::Store, id: iron_document::NodeId) -> bool {
    store
        .reactive()
        .transitive_deps(iron_document::Leaf {
            node: id,
            path: "transform2d.x".parse().unwrap(),
        })
        .iter()
        .any(|d| d.path.facet == iron_document::FacetKind::Port && d.path.field == "signal")
}
#[derive(Default)]
struct State {
    paths: [Option<Arc<BezPath>>; 3],
    dx: [f32; 4],
    dirty: [bool; 3],
    mask: bool,
    uniform: bool,
    stream: Option<f32>,
    gpu: Option<Gpu>,
}
pub fn mode(name: &str) {
    MODE.set(
        ["base", "stream", "gpu", "delta", "upload"]
            .iter()
            .position(|s| *s == name)
            .unwrap(),
    );
    STATE.with_borrow_mut(|s| {
        let gpu = s.gpu.take();
        *s = State {
            gpu,
            ..Default::default()
        };
    });
}
pub fn pending() -> bool {
    STATE.with_borrow(|s| s.mask || s.uniform)
}
pub fn offset(r: &Recorded, _m: Affine) -> f32 {
    r.cmds()
        .iter()
        .find_map(|c| match c {
            DrawCmd::Fill { transform, .. } => Some(transform.as_coeffs()[4] as f32),
            _ => None,
        })
        .unwrap()
}
fn bump(y: f64, i: usize, x: f32) -> f64 {
    y + ((x - 480.) / 18.) as f64 * (std::f64::consts::PI * i as f64 / 127.).sin()
}
fn region(n: usize) -> std::ops::Range<usize> {
    let a = n / 2 - 64;
    a..a + 128
}
pub fn trace(i: usize, r: &mut Arc<Recorded>, _m: Affine, cursor: f32) {
    let (path, x) = r
        .cmds()
        .iter()
        .find_map(|c| match c {
            DrawCmd::Stroke {
                transform,
                shape: Shape::Path(p),
                ..
            } => Some((p.0.clone(), transform.as_coeffs()[4] as f32)),
            _ => None,
        })
        .unwrap();
    let n = path.elements().len();
    assert!((2..=CAP).contains(&n));
    if MODE.get() == 1 {
        if i == 1 && n >= 128 {
            let mut cmds = r.cmds().to_vec();
            for c in &mut cmds {
                if let DrawCmd::Stroke {
                    shape: Shape::Path(p),
                    ..
                } = c
                {
                    for (k, e) in Arc::make_mut(&mut p.0).elements_mut()[region(n)]
                        .iter_mut()
                        .enumerate()
                    {
                        if let PathEl::LineTo(pt) = e {
                            pt.y = bump(pt.y, k, cursor);
                        }
                    }
                }
            }
            *r = Arc::new(Recorded::of(cmds));
            add(6, 1);
        }
        return;
    }
    STATE.with_borrow_mut(|s| {
        if s.paths[i].as_ref() != Some(&path) {
            s.paths[i] = Some(path);
            s.dirty[i] = true;
            s.mask = true;
            add(0, 1);
        }
        if s.dx[i] != x {
            s.dx[i] = x;
            s.mask = true;
            s.uniform = true;
        }
        if s.dx[3] != cursor {
            s.dx[3] = cursor;
            s.uniform = true;
        }
        if i == 1 && MODE.get() >= 3 && n >= 128 && s.stream != Some(cursor) {
            s.stream = Some(cursor);
            s.mask = true;
            add(6, 1);
        }
    });
}
struct Gpu {
    samples: Buffer,
    uniform: Buffer,
    view: TextureView,
    pipeline: RenderPipeline,
    bind: BindGroup,
}
impl Gpu {
    fn new(d: &Device) -> Self {
        let buffer = |size, usage| {
            d.create_buffer(&BufferDescriptor {
                label: Some("series"),
                size,
                usage: usage | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let samples = buffer((CAP * 24) as u64, BufferUsages::STORAGE);
        let uniform = buffer(16, BufferUsages::UNIFORM);
        let view = d
            .create_texture(&TextureDescriptor {
                label: Some("coverage"),
                size: Extent3d {
                    width: 960,
                    height: 192,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: TextureFormat::Rgba8Unorm,
                usage: TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let module = d.create_shader_module(include_wgsl!("lines.wgsl"));
        let max = BlendComponent {
            src_factor: BlendFactor::One,
            dst_factor: BlendFactor::One,
            operation: BlendOperation::Max,
        };
        let pipeline = d.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("series"),
            layout: None,
            vertex: VertexState {
                module: &module,
                entry_point: Some("vs"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(FragmentState {
                module: &module,
                entry_point: Some("fs"),
                targets: &[Some(ColorTargetState {
                    format: TextureFormat::Rgba8Unorm,
                    blend: Some(BlendState {
                        color: max,
                        alpha: max,
                    }),
                    write_mask: ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let bind = d.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: samples.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: uniform.as_entire_binding(),
                },
            ],
        });
        Self {
            samples,
            uniform,
            view,
            pipeline,
            bind,
        }
    }
}
pub fn draw(d: &Device, q: &Queue, enc: &mut CommandEncoder) -> Option<(TextureView, Buffer)> {
    STATE.with_borrow_mut(|s| {
        if s.paths.iter().any(Option::is_none) {
            return None;
        }
        let g = s.gpu.get_or_insert_with(|| Gpu::new(d));
        if s.uniform {
            q.write_buffer(&g.uniform, 0, &s.dx.map(f32::to_ne_bytes).concat());
            s.uniform = false;
            add(4, 1);
        }
        if s.mask {
            let mut counts = [0; 3];
            for (i, path) in s.paths.iter().enumerate() {
                let pts = path.as_ref().unwrap().elements();
                let n = pts.len();
                counts[i] = n;
                let stream = if i == 1 && n >= 128 { s.stream } else { None };
                let range = if s.dirty[i] || stream.is_some() && MODE.get() == 4 {
                    0..n
                } else if stream.is_some() {
                    region(n)
                } else {
                    continue;
                };
                let mut bytes = Vec::with_capacity(range.len() * 8);
                for k in range.clone() {
                    let mut pt = match pts[k] {
                        PathEl::MoveTo(p) | PathEl::LineTo(p) => p,
                        _ => panic!("polyline required"),
                    };
                    if let Some(x) = stream {
                        if region(n).contains(&k) {
                            pt.y = bump(pt.y, k - region(n).start, x);
                        }
                    }
                    for v in [pt.x, pt.y] {
                        bytes.extend_from_slice(&(v as f32).to_ne_bytes());
                    }
                }
                q.write_buffer(&g.samples, ((i * CAP + range.start) * 8) as u64, &bytes);
                add(1, 1);
                add(2, bytes.len());
                s.dirty[i] = false;
            }
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
                label: Some("plot coverage"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &g.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Clear(Color::TRANSPARENT),
                        store: StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&g.pipeline);
            pass.set_bind_group(0, &g.bind, &[]);
            for (i, n) in counts.into_iter().enumerate() {
                let a = (i * CAP) as u32;
                pass.draw(0..6, a..a + n as u32 - 1);
            }
            s.mask = false;
            add(3, 1);
        }
        add(5, 1);
        Some((g.view.clone(), g.uniform.clone()))
    })
}
