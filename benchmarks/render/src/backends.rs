use crate::{FORMAT, Gpu, field::*};
use kurbo::{Affine, BezPath};
use vello_gpu as v;
use wgpu::{util::DeviceExt, *};

pub trait Backend {
    fn prepare(&mut self, g: &Gpu, f: &Field, edit: Edit, count: usize);
    fn encode(&mut self, g: &Gpu, e: &mut CommandEncoder);
}
pub struct Retained {
    points: Buffer,
    poses: Buffer,
    colors: Buffer,
    indices: Buffer,
    pipeline: RenderPipeline,
    bind: BindGroup,
    msaa: TextureView,
    n: u32,
}
impl Retained {
    pub fn new(g: &Gpu, f: &Field) -> Self {
        let d = &g.device;
        let buffer = |contents: &[u8], usage| {
            d.create_buffer_init(&util::BufferInitDescriptor {
                label: None,
                contents,
                usage,
            })
        };
        let points = buffer(
            bytemuck::cast_slice(&f.paths),
            BufferUsages::STORAGE | BufferUsages::COPY_DST,
        );
        let poses = buffer(
            bytemuck::cast_slice(&f.poses),
            BufferUsages::VERTEX | BufferUsages::COPY_DST,
        );
        let colors = buffer(
            bytemuck::cast_slice(&f.colors),
            BufferUsages::VERTEX | BufferUsages::COPY_DST,
        );
        let fan: Vec<u16> = (0..SIDES as u16)
            .flat_map(|i| [0, i + 1, (i + 1) % SIDES as u16 + 1])
            .collect();
        let indices = buffer(bytemuck::cast_slice(&fan), BufferUsages::INDEX);
        let shader = d.create_shader_module(ShaderModuleDescriptor {
            label: None,
            source: ShaderSource::Wgsl(
                format!(
                    "const STRIDE={}u; const WIDTH={W}.0; const HEIGHT={H}.0;\n{}",
                    SIDES + 1,
                    include_str!("fan.wgsl")
                )
                .into(),
            ),
        });
        let pipeline = d.create_render_pipeline(&RenderPipelineDescriptor {
            label: None,
            layout: None,
            vertex: VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[
                    Some(VertexBufferLayout {
                        array_stride: 16,
                        step_mode: VertexStepMode::Instance,
                        attributes: &vertex_attr_array![0=>Float32x4],
                    }),
                    Some(VertexBufferLayout {
                        array_stride: 4,
                        step_mode: VertexStepMode::Instance,
                        attributes: &vertex_attr_array![1=>Unorm8x4],
                    }),
                ],
            },
            fragment: Some(FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(FORMAT.into())],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: MultisampleState {
                count: 4,
                ..Default::default()
            },
            multiview_mask: None,
            cache: None,
        });
        let bind = d.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[BindGroupEntry {
                binding: 0,
                resource: points.as_entire_binding(),
            }],
        });
        Self {
            points,
            poses,
            colors,
            indices,
            pipeline,
            bind,
            msaa: g.texture(4).create_view(&Default::default()),
            n: f.paths.len() as u32,
        }
    }
}
impl Backend for Retained {
    fn prepare(&mut self, g: &Gpu, f: &Field, edit: Edit, count: usize) {
        if count == 0 {
            return;
        }
        let (buffer, bytes): (&Buffer, &[u8]) = match edit {
            Edit::Transform => (&self.poses, bytemuck::cast_slice(&f.poses[..count])),
            Edit::Paint => (&self.colors, bytemuck::cast_slice(&f.colors[..count])),
            Edit::Path => (&self.points, bytemuck::cast_slice(&f.paths[..count])),
        };
        g.queue.write_buffer(buffer, 0, bytes);
    }
    fn encode(&mut self, g: &Gpu, e: &mut CommandEncoder) {
        let mut pass = e.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &self.msaa,
                resolve_target: Some(&g.view),
                depth_slice: None,
                ops: Operations {
                    load: LoadOp::Clear(Color::TRANSPARENT),
                    store: StoreOp::Discard,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind, &[]);
        pass.set_vertex_buffer(0, self.poses.slice(..));
        pass.set_vertex_buffer(1, self.colors.slice(..));
        pass.set_index_buffer(self.indices.slice(..), IndexFormat::Uint16);
        pass.draw_indexed(0..3 * SIDES as u32, 0, 0..self.n);
    }
}
pub struct Vello {
    renderer: v::Renderer,
    resources: v::Resources,
    scene: v::Scene,
    paths: Vec<BezPath>,
    ready: bool,
}
impl Vello {
    pub fn new(g: &Gpu, f: &Field) -> Self {
        let (renderer, resources) = v::Renderer::new(
            &g.device,
            &v::RenderTargetConfig {
                width: W as u16,
                height: H as u16,
                format: FORMAT,
            },
        );
        Self {
            renderer,
            resources,
            scene: v::Scene::new(W as u16, H as u16),
            paths: vec![BezPath::new(); f.paths.len()],
            ready: false,
        }
    }
}
impl Backend for Vello {
    fn prepare(&mut self, _: &Gpu, f: &Field, edit: Edit, count: usize) {
        if self.ready && count == 0 {
            return;
        }
        self.scene.reset();
        for (i, path) in self.paths.iter_mut().enumerate() {
            if !self.ready || (matches!(edit, Edit::Path) && i < count) {
                path.truncate(0);
                for (j, &[x, y]) in f.paths[i][1..].iter().enumerate() {
                    let p = (x as f64, y as f64);
                    if j == 0 {
                        path.move_to(p)
                    } else {
                        path.line_to(p)
                    }
                }
                path.close_path();
            }
            let [x, y, c, s] = f.poses[i].map(f64::from);
            self.scene.set_transform(Affine::new([c, s, -s, c, x, y]));
            let [r, g, b, a] = f.colors[i];
            self.scene.set_paint(peniko::Color::from_rgba8(r, g, b, a));
            self.scene.fill_path(path);
        }
        self.ready = true;
    }
    fn encode(&mut self, g: &Gpu, e: &mut CommandEncoder) {
        self.renderer
            .render(
                &self.scene,
                &mut self.resources,
                &g.device,
                &g.queue,
                e,
                &v::RenderSize {
                    width: W as u16,
                    height: H as u16,
                },
                &g.view,
                None,
                &v::TextureBindings::new(),
                v::TargetInit::Clear(v::ClearSettings::default()),
            )
            .unwrap();
    }
}
