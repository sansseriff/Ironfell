// Browser WebGPU probe. No Bevy types or scheduler in the drawing path.
use std::rc::Rc;
use wgpu::*;
pub struct Geometry {
    pub vertices: Vec<[f32; 10]>,
    pub indices: Vec<u32>,
    pub lines: bool,
}
pub struct Draw {
    pub geometry: Rc<Geometry>,
    pub object: [f32; 40],
    pub double_sided: bool,
}
pub struct Frame {
    pub camera: [f32; 28],
    pub clear: Color,
    pub draws: Vec<Draw>,
}
struct Slot {
    data: Rc<Geometry>,
    vertices: Buffer,
    indices: Buffer,
}
pub struct Forward {
    pipes: Vec<RenderPipeline>,
    bind: BindGroup,
    camera: Buffer,
    objects: Buffer,
    depth: TextureView,
    msaa: Option<TextureView>,
    slots: Vec<Slot>,
    last: Vec<[f32; 40]>,
    packed: bool,
    pub coalesce: bool,
    pub writes: usize,
    last_camera: Option<[f32; 28]>,
}
fn buffer(d: &Device, size: u64, usage: BufferUsages) -> Buffer {
    d.create_buffer(&BufferDescriptor {
        label: None,
        size: size.max(4),
        usage: usage | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}
impl Forward {
    pub fn new(d: &Device, target: &Texture, samples: u32) -> Self {
        Self::with_vertex(d, target, samples, "vs")
    }
    pub fn with_vertex(d: &Device, target: &Texture, samples: u32, entry: &str) -> Self {
        let shader = d.create_shader_module(include_wgsl!("forward.wgsl"));
        let camera = buffer(d, 112, BufferUsages::UNIFORM);
        let objects = buffer(d, 160 * 1024, BufferUsages::STORAGE);
        let bind_layout = d.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: None,
            entries: &[0, 1].map(|binding| BindGroupLayoutEntry {
                binding,
                visibility: ShaderStages::VERTEX_FRAGMENT,
                ty: BindingType::Buffer {
                    ty: if binding == 0 {
                        BufferBindingType::Uniform
                    } else {
                        BufferBindingType::Storage { read_only: true }
                    },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }),
        });
        let layout = d.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&bind_layout)],
            immediate_size: 0,
        });
        let bind = d.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &bind_layout,
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: camera.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: objects.as_entire_binding(),
                },
            ],
        });
        let attachment = |format| {
            d.create_texture(&TextureDescriptor {
                label: None,
                size: target.size(),
                mip_level_count: 1,
                sample_count: samples,
                dimension: TextureDimension::D2,
                format,
                usage: TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&Default::default())
        };
        let pipes = (0..8)
            .map(|i| {
                d.create_render_pipeline(&RenderPipelineDescriptor {
                    label: Some("coax forward"),
                    layout: Some(&layout),
                    vertex: VertexState {
                        module: &shader,
                        entry_point: Some(entry),
                        compilation_options: Default::default(),
                        buffers: &[Some(VertexBufferLayout {
                            array_stride: 40,
                            step_mode: VertexStepMode::Vertex,
                            attributes: &vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x4],
                        })],
                    },
                    primitive: PrimitiveState {
                        topology: if i & 1 != 0 {
                            PrimitiveTopology::LineList
                        } else {
                            PrimitiveTopology::TriangleList
                        },
                        cull_mode: (i & 2 == 0).then_some(Face::Back),
                        ..Default::default()
                    },
                    depth_stencil: Some(DepthStencilState {
                        format: TextureFormat::Depth32Float,
                        depth_write_enabled: Some(i & 4 == 0),
                        depth_compare: Some(CompareFunction::GreaterEqual),
                        stencil: Default::default(),
                        bias: Default::default(),
                    }),
                    multisample: MultisampleState {
                        count: samples,
                        ..Default::default()
                    },
                    fragment: Some(FragmentState {
                        module: &shader,
                        entry_point: Some("fs"),
                        compilation_options: Default::default(),
                        targets: &[Some(ColorTargetState {
                            format: target.format(),
                            blend: (i & 4 != 0).then_some(BlendState::ALPHA_BLENDING),
                            write_mask: ColorWrites::ALL,
                        })],
                    }),
                    multiview_mask: None,
                    cache: None,
                })
            })
            .collect();
        Self {
            pipes,
            bind,
            camera,
            objects,
            depth: attachment(TextureFormat::Depth32Float),
            msaa: (samples > 1).then(|| attachment(target.format())),
            slots: vec![],
            last: vec![],
            packed: entry == "vs_tiles",
            coalesce: false,
            writes: 0,
            last_camera: None,
        }
    }
    pub fn record(
        &mut self,
        d: &Device,
        q: &Queue,
        enc: &mut CommandEncoder,
        target: &TextureView,
        size: [u32; 2],
        frame: &Frame,
    ) -> usize {
        let mut bytes = 0;
        if self.last_camera != Some(frame.camera) {
            q.write_buffer(&self.camera, 0, bytemuck::cast_slice(&frame.camera));
            self.last_camera = Some(frame.camera);
            bytes += 112;
        }
        assert!(frame.draws.len() <= 1024);
        // Combine adjacent dirty records without uploading unchanged gaps.
        self.writes = 0;
        let mut i = 0;
        while i < frame.draws.len() {
            if self.last.get(i) == Some(&frame.draws[i].object) {
                i += 1;
                continue;
            }
            let start = i;
            loop {
                let object = frame.draws[i].object;
                if i == self.last.len() {
                    self.last.push(object)
                } else {
                    self.last[i] = object
                }
                i += 1;
                if !self.coalesce || i == frame.draws.len() || self.last.get(i) == Some(&frame.draws[i].object) {
                    break;
                }
            }
            q.write_buffer(
                &self.objects,
                160 * start as u64,
                bytemuck::cast_slice(&self.last[start..i]),
            );
            self.writes += 1;
            bytes += 160 * (i - start);
        }
        for (i, draw) in frame.draws.iter().enumerate() {
            let geo = &draw.geometry;
            if i > 0 && self.packed {
                break;
            }
            if self.slots.get(i).is_some_and(|s| Rc::ptr_eq(&s.data, geo)) {
                continue;
            }
            let v = bytemuck::cast_slice(&geo.vertices);
            let idx = bytemuck::cast_slice(&geo.indices);
            if self
                .slots
                .get(i)
                .is_none_or(|s| s.vertices.size() < v.len() as u64 || s.indices.size() < idx.len() as u64)
            {
                let slot = Slot {
                    data: geo.clone(),
                    vertices: buffer(d, v.len() as u64, BufferUsages::VERTEX),
                    indices: buffer(d, idx.len() as u64, BufferUsages::INDEX),
                };
                if i == self.slots.len() {
                    self.slots.push(slot)
                } else {
                    self.slots[i] = slot
                }
            }
            let slot = &mut self.slots[i];
            slot.data = geo.clone();
            q.write_buffer(&slot.vertices, 0, v);
            q.write_buffer(&slot.indices, 0, idx);
            bytes += v.len() + idx.len();
        }
        let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment {
                view: self.msaa.as_ref().unwrap_or(target),
                resolve_target: self.msaa.as_ref().map(|_| target),
                depth_slice: None,
                ops: Operations {
                    load: LoadOp::Clear(frame.clear),
                    store: StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view: &self.depth,
                depth_ops: Some(Operations {
                    load: LoadOp::Clear(0.),
                    store: StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_viewport(0., 0., size[0] as f32, size[1] as f32, 0., 1.);
        pass.set_bind_group(0, &self.bind, &[]);
        for (i, (slot, draw)) in self.slots.iter().zip(&frame.draws).enumerate() {
            let k = usize::from(slot.data.lines)
                + 2 * usize::from(draw.double_sided)
                + 4 * usize::from(draw.object[35] < 1.);
            pass.set_pipeline(&self.pipes[k]);
            pass.set_vertex_buffer(0, slot.vertices.slice(..));
            pass.set_index_buffer(slot.indices.slice(..), IndexFormat::Uint32);
            pass.draw_indexed(0..slot.data.indices.len() as u32, 0, i as u32..i as u32 + 1);
        }
        bytes
    }
}
