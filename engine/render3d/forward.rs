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
    pub scalars: Vec<f32>,
    pub camera: [f32; 28],
    pub clear: Color,
    pub draws: Vec<Draw>,
}
#[derive(Clone)]
struct Slot {
    data: Rc<Geometry>,
    vertices: Buffer,
    indices: Buffer,
}
// A world owns the lookup. Cameras hold strong references to exactly
// the slots they draw. Weak entries cannot keep deleted meshes resident.
#[derive(Default)]
pub struct Buffers(std::collections::HashMap<*const Geometry, std::rc::Weak<Slot>>);
pub struct Forward {
    pipes: Vec<RenderPipeline>,
    bind: BindGroup,
    camera: crate::retained_buffer::Words,
    camera_data: Vec<f32>,
    field: crate::retained_buffer::Words,
    field_data: Vec<f32>,
    pub cache_opaque: bool,
    pub hits: usize,
    pub builds: usize,
    // The paired depth lives in self.depth. A full pass destroys its validity.
    background: Option<TextureView>,
    opaque_key: Option<([u32; 2], Color, Vec<bool>)>,
    objects: Buffer,
    depth: TextureView,
    msaa: Option<TextureView>,
    slots: Vec<Rc<Slot>>,
    last: Vec<[f32; 40]>,
    packed: bool,
    pub coalesce: bool,
    pub writes: usize,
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
        let mut camera = crate::retained_buffer::Words::default();
        camera.allocate(d, BufferUsages::UNIFORM, 28, "Camera");
        let mut field = crate::retained_buffer::Words::default();
        field.allocate(d, BufferUsages::STORAGE, 1024, "Scalar field");
        let objects = buffer(d, 160 * 1024, BufferUsages::STORAGE);
        let bind_layout = d.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: None,
            entries: &[0, 1, 2].map(|binding| BindGroupLayoutEntry {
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
                    resource: camera.buffer().as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: objects.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 2,
                    resource: field.buffer().as_entire_binding(),
                },
            ],
        });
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
            depth: attachment(d, target, samples, TextureFormat::Depth32Float),
            msaa: (samples > 1).then(|| attachment(d, target, samples, target.format())),
            slots: vec![],
            last: vec![],
            packed: entry == "vs_tiles",
            coalesce: false,
            writes: 0,
            camera_data: Vec::new(),
            field,
            field_data: Vec::new(),
            cache_opaque: false,
            background: None,
            opaque_key: None,
            hits: 0,
            builds: 0,
        }
    }
    // Only size-dependent attachments change. Preserve pipeline and mesh residency.
    pub fn resize(&mut self, d: &Device, target: &Texture) {
        let samples = self.depth.texture().sample_count();
        self.depth = attachment(d, target, samples, TextureFormat::Depth32Float);
        self.msaa = (samples > 1).then(|| attachment(d, target, samples, target.format()));
        self.background = None;
        self.opaque_key = None;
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
        self.record_shared(d, q, enc, target, size, frame, None)
    }
    pub fn record_shared(
        &mut self,
        d: &Device,
        q: &Queue,
        enc: &mut CommandEncoder,
        target: &TextureView,
        size: [u32; 2],
        frame: &Frame,
        mut buffers: Option<&mut Buffers>,
    ) -> usize {
        self.camera_data.clear();
        self.camera_data.extend_from_slice(&frame.camera);
        let mut bytes = self.camera.write(q, &mut self.camera_data);
        if !frame.scalars.is_empty() {
            assert_eq!(frame.scalars.len(), frame.draws.len());
            self.field_data.clear();
            self.field_data.extend_from_slice(&frame.scalars);
            bytes += self.field.write(q, &mut self.field_data);
        }
        let opaque = if self.cache_opaque {
            frame.draws.iter().take_while(|draw| draw.object[35] >= 1.).count()
        } else {
            0
        };
        let eligible = self.cache_opaque
            && !self.packed
            && self.msaa.is_none()
            && target.texture().usage().contains(TextureUsages::COPY_DST)
            && opaque > 0
            && frame.draws[opaque..].iter().all(|draw| draw.object[35] < 1.);
        let reuse = eligible
            && bytes == 0
            && self.opaque_key.as_ref().is_some_and(|(viewport, clear, sides)| {
                size == *viewport
                    && *clear == frame.clear
                    && sides.len() == opaque
                    && frame.draws[..opaque].iter().enumerate().all(|(i, draw)| {
                        draw.double_sided == sides[i]
                            && self.last[i] == draw.object
                            && Rc::ptr_eq(&self.slots[i].data, &draw.geometry)
                    })
            });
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
            if i > 0 && Rc::ptr_eq(&self.slots[i - 1].data, geo) {
                let shared = self.slots[i - 1].clone();
                if i == self.slots.len() {
                    self.slots.push(shared);
                } else {
                    self.slots[i] = shared;
                }
                continue;
            }
            let key = Rc::as_ptr(geo);
            if let Some(slot) = buffers.as_ref().and_then(|b| b.0.get(&key)).and_then(|s| s.upgrade()) {
                if i == self.slots.len() {
                    self.slots.push(slot);
                } else {
                    self.slots[i] = slot;
                }
                continue;
            }
            let v = bytemuck::cast_slice(&geo.vertices);
            let idx = bytemuck::cast_slice(&geo.indices);
            // Slots may share immutable buffers. Never overwrite a sibling.
            let slot = Rc::new(Slot {
                data: geo.clone(),
                vertices: buffer(d, v.len() as u64, BufferUsages::VERTEX),
                indices: buffer(d, idx.len() as u64, BufferUsages::INDEX),
            });
            if let Some(b) = buffers.as_mut() {
                b.0.insert(key, Rc::downgrade(&slot));
            }
            if i == self.slots.len() {
                self.slots.push(slot);
            } else {
                self.slots[i] = slot;
            }
            let slot = &self.slots[i];
            q.write_buffer(&slot.vertices, 0, v);
            q.write_buffer(&slot.indices, 0, idx);
            bytes += v.len() + idx.len();
        }
        self.slots.truncate(frame.draws.len());
        if eligible {
            if !reuse {
                self.builds += 1;
                let tex = target.texture();
                self.background.get_or_insert_with(|| {
                    d.create_texture(&TextureDescriptor {
                        label: Some("opaque camera color"),
                        size: tex.size(),
                        format: tex.format(),
                        sample_count: 1,
                        mip_level_count: 1,
                        dimension: TextureDimension::D2,
                        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
                        view_formats: &[],
                    })
                    .create_view(&Default::default())
                });
                self.pass(
                    enc,
                    self.background.as_ref().unwrap(),
                    size,
                    frame,
                    0..opaque,
                    false,
                    true,
                );
                self.opaque_key = Some((
                    size,
                    frame.clear,
                    frame.draws[..opaque].iter().map(|x| x.double_sided).collect(),
                ));
            } else {
                self.hits += 1;
            }
            // Restore pristine color every frame. Transparent pipelines only
            // read depth, so the depth attachment is reused without a copy.
            enc.copy_texture_to_texture(
                self.background.as_ref().unwrap().texture().as_image_copy(),
                target.texture().as_image_copy(),
                target.texture().size(),
            );
            if opaque < frame.draws.len() {
                self.pass(enc, target, size, frame, opaque..frame.draws.len(), true, true);
            }
        } else {
            self.background = None;
            self.opaque_key = None;
            self.pass(enc, target, size, frame, 0..frame.draws.len(), false, false);
        }
        bytes
    }

    fn pass(
        &self,
        enc: &mut CommandEncoder,
        target: &TextureView,
        size: [u32; 2],
        frame: &Frame,
        range: std::ops::Range<usize>,
        restore: bool,
        preserve: bool,
    ) {
        let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment {
                view: self.msaa.as_ref().unwrap_or(target),
                resolve_target: self.msaa.as_ref().map(|_| target),
                depth_slice: None,
                ops: Operations {
                    load: if restore {
                        LoadOp::Load
                    } else {
                        LoadOp::Clear(frame.clear)
                    },
                    store: StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view: &self.depth,
                depth_ops: Some(Operations {
                    load: if restore { LoadOp::Load } else { LoadOp::Clear(0.) },
                    store: if preserve { StoreOp::Store } else { StoreOp::Discard },
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_viewport(0., 0., size[0] as f32, size[1] as f32, 0., 1.);
        pass.set_bind_group(0, &self.bind, &[]);
        let mut i = range.start;
        while i < range.end {
            let (slot, draw) = (&self.slots[i], &frame.draws[i]);
            let k = usize::from(slot.data.lines)
                + 2 * usize::from(draw.double_sided)
                + 4 * usize::from(draw.object[35] < 1.);
            pass.set_pipeline(&self.pipes[k]);
            pass.set_vertex_buffer(0, slot.vertices.slice(..));
            pass.set_index_buffer(slot.indices.slice(..), IndexFormat::Uint32);
            let mut end = i + 1;
            while !self.packed
                && end < range.end
                && Rc::ptr_eq(&draw.geometry, &frame.draws[end].geometry)
                && draw.double_sided == frame.draws[end].double_sided
                && (draw.object[35] < 1.) == (frame.draws[end].object[35] < 1.)
            {
                end += 1;
            }
            pass.draw_indexed(0..slot.data.indices.len() as u32, 0, i as u32..end as u32);
            if self.packed {
                break;
            }
            i = end;
        }
    }
}

fn attachment(d: &Device, target: &Texture, samples: u32, format: TextureFormat) -> TextureView {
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
}
