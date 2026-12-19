//! Device-local immutable series buffers. Each occurrence retains only its
//! own coverage and placement. All coverage passes share a submission.
use iron_document::retained::Series;
use kurbo::{Affine, Rect, Stroke};
use std::{
    collections::HashMap,
    sync::{Arc, Weak},
};
use wgpu::*;

type Key = (usize, usize);
type Edge = [f32; 4];

struct Mesh {
    // Owning the columns prevents address reuse while the key is live.
    x: Arc<[f64]>,
    y: Arc<[f64]>,
    edges: Vec<Edge>,
    buffer: Buffer,
}

impl Mesh {
    fn key(&self) -> Key {
        (self.x.as_ptr() as usize, self.y.as_ptr() as usize)
    }
}

struct Layer {
    mesh: Arc<Mesh>,
    params: [f32; 16],
    view: TextureView,
    uniform: Buffer,
    bind: BindGroup,
}

#[derive(Default)]
pub(super) struct Layers(Vec<Layer>);
impl Layers {
    pub fn bind(&self, bindings: &mut vello_gpu::TextureBindings) {
        for (i, layer) in self.0.iter().enumerate() {
            bindings.insert(id(i), layer.view.clone());
        }
    }
}

fn id(i: usize) -> vello_common::TextureId {
    vello_common::TextureId(0x7365_7269_0000_0000 + i as u64)
}

#[derive(Default)]
pub(super) struct Cache {
    pipeline: Option<RenderPipeline>,
    // A baked view may have no live draws for many frames. Keep its mesh
    // while the recording holds the resolved series.
    meshes: HashMap<Key, (Weak<Series>, Arc<Mesh>)>,
    // Queue writes precede the entire submission. Keep copy sources
    // shared until all later occurrences have chosen their allocations.
    copying: Vec<Arc<Mesh>>,
}

pub(super) struct Frame<'a> {
    cache: &'a mut Cache,
    device: &'a Device,
    queue: &'a Queue,
    encoder: &'a mut Option<CommandEncoder>,
    layers: &'a mut Layers,
    used: usize,
    pixels: u64,
}

impl Cache {
    pub fn begin<'a>(
        &'a mut self,
        device: &'a Device,
        queue: &'a Queue,
        encoder: &'a mut Option<CommandEncoder>,
        layers: &'a mut Layers,
    ) -> Frame<'a> {
        Frame {
            cache: self,
            device,
            queue,
            encoder,
            layers,
            used: 0,
            pixels: 0,
        }
    }

    pub fn collect(&mut self) {
        self.copying.clear();
        self.meshes
            .retain(|_, (source, mesh)| source.strong_count() != 0 || Arc::strong_count(mesh) > 1);
    }

    fn mesh(
        &mut self,
        d: &Device,
        q: &Queue,
        s: &Arc<Series>,
        old: Option<&Layer>,
        encoder: &mut Option<CommandEncoder>,
    ) -> Option<Arc<Mesh>> {
        let key = (s.x.as_ptr() as usize, s.y.as_ptr() as usize);
        if let Some((source, mesh)) = self.meshes.get_mut(&key) {
            *source = Arc::downgrade(s);
            return Some(mesh.clone());
        }
        // Rebase before narrowing to f32 (e.g. epoch timestamps).
        let [ox, oy] = s.origin()?;
        let edges: Vec<Edge> = s
            .edges()
            .map(|(a, b)| {
                [
                    (s.x[a] - ox) as f32,
                    (s.y[a] - oy) as f32,
                    (s.x[b] - ox) as f32,
                    (s.y[b] - oy) as f32,
                ]
            })
            .collect();
        let size = edges.len() as u64 * 16;
        if size == 0
            || size > d.limits().max_buffer_size
            || edges.iter().flatten().any(|v| !v.is_finite())
        {
            return None;
        }
        // An exclusive allocation may be recycled. Compare the actual edge
        // payload, so reordering draws or changing gap topology is safe.
        let allocate = || {
            d.create_buffer(&BufferDescriptor {
                label: Some("series edges"),
                size,
                usage: BufferUsages::VERTEX | BufferUsages::COPY_DST | BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            })
        };
        let (buffer, range) = if let Some(layer) = old.filter(|l| l.mesh.buffer.size() == size) {
            let source = &layer.mesh;
            let range = changed(&source.edges, &edges);
            if Arc::strong_count(source) == 2 {
                // cache and one layer
                self.meshes.remove(&source.key());
                (source.buffer.clone(), range)
            } else {
                // Other views may still draw the old revision. Copy the
                // unchanged prefix and suffix without a second CPU upload.
                let dest = allocate();
                if range.len() != edges.len() {
                    let enc = encoder
                        .get_or_insert_with(|| d.create_command_encoder(&Default::default()));
                    for span in [0..range.start, range.end..edges.len()] {
                        if !span.is_empty() {
                            let offset = span.start as u64 * 16;
                            enc.copy_buffer_to_buffer(
                                &source.buffer,
                                offset,
                                &dest,
                                offset,
                                span.len() as u64 * 16,
                            );
                        }
                    }
                    self.copying.push(source.clone());
                }
                (dest, range)
            }
        } else {
            (allocate(), 0..edges.len())
        };
        if !range.is_empty() {
            q.write_buffer(
                &buffer,
                range.start as u64 * 16,
                bytemuck::cast_slice(&edges[range]),
            );
        }
        let mesh = Arc::new(Mesh {
            x: s.x.clone(),
            y: s.y.clone(),
            edges,
            buffer,
        });
        self.meshes.insert(key, (Arc::downgrade(s), mesh.clone()));
        Some(mesh)
    }
}

fn changed(old: &[Edge], new: &[Edge]) -> std::ops::Range<usize> {
    let mut start = 0;
    let mut end = new.len();
    while start < end && old[start] == new[start] {
        start += 1;
    }
    while end > start && old[end - 1] == new[end - 1] {
        end -= 1;
    }
    start..end
}

impl Frame<'_> {
    pub fn count(&self) -> usize {
        self.used
    }

    // Bake jobs consume only the coverage emitted for that tile. They
    // run after the coverage submission and before any dependent view.
    pub fn bind_tile(&self, first: usize, bindings: &mut vello_gpu::TextureBindings) {
        for i in first..self.used {
            bindings.insert(id(i), self.layers.0[i].view.clone());
        }
    }

    pub fn finish(self) {
        self.layers.0.truncate(self.used);
    }

    pub fn paint(
        &mut self,
        scene: &mut vello_gpu::Scene,
        s: &Arc<Series>,
        m: Affine,
        style: &Stroke,
        color: peniko::Color,
        viewport: Rect,
    ) -> Option<()> {
        use vello_common::{
            geometry::RectU16,
            paint::{Image, ImageSource},
        };
        let [a, b, c, d, _, _] = m.as_coeffs();
        let scale = a.hypot(b);
        if !style.dash_pattern.is_empty()
            || style.join != kurbo::Join::Round
            || style.start_cap != kurbo::Cap::Round
            || style.end_cap != kurbo::Cap::Round
            || scale <= 0.
            || (scale - c.hypot(d)).abs() > scale * 1e-6
            || (a * c + b * d).abs() > scale * scale * 1e-6
        {
            return None;
        }
        let radius = scale * style.width * 0.5;
        let rect = m
            .transform_rect_bbox(s.bounds)
            .inflate(radius + 1., radius + 1.)
            .expand()
            .intersect(viewport);
        let (w, h) = (rect.width() as u32, rect.height() as u32);
        // Limit retained coverage to 64 MiB per target. Beyond the budget
        // replay the ordinary outline at its original painter position.
        let pixels = self.pixels + w as u64 * h as u64;
        if w == 0
            || h == 0
            || pixels > 16 * 1024 * 1024
            || w.max(h) > self.device.limits().max_texture_dimension_2d
        {
            return None;
        }
        let [ox, oy] = s.origin()?;
        let map =
            Affine::translate((-rect.x0, -rect.y0)) * m * s.placement * Affine::translate((ox, oy));
        let [a, b, c, d, x, y] = map.as_coeffs().map(|v| v as f32);
        let [r, g, blue, alpha] = color.components;
        let params = [
            a,
            b,
            c,
            d,
            x,
            y,
            w as f32,
            h as f32,
            r,
            g,
            blue,
            alpha,
            radius as f32,
            0.,
            0.,
            0.,
        ];
        if params.iter().any(|v| !v.is_finite()) {
            return None;
        }
        let old = self.layers.0.get_mut(self.used);
        let mesh = self
            .cache
            .mesh(self.device, self.queue, s, old.as_deref(), self.encoder)?;
        let pipeline = self
            .cache
            .pipeline
            .get_or_insert_with(|| pipeline(self.device));
        let current = old
            .as_ref()
            .is_some_and(|l| Arc::ptr_eq(&l.mesh, &mesh) && l.params == params);
        if !current {
            let layer = if let Some(layer) = old {
                if layer.params[6..8] != params[6..8] {
                    layer.view = texture(self.device, w, h);
                }
                layer.mesh = mesh;
                layer.params = params;
                layer
            } else {
                let uniform = self.device.create_buffer(&BufferDescriptor {
                    label: Some("series view"),
                    size: 64,
                    usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                let bind = self.device.create_bind_group(&BindGroupDescriptor {
                    label: None,
                    layout: &pipeline.get_bind_group_layout(0),
                    entries: &[BindGroupEntry {
                        binding: 0,
                        resource: uniform.as_entire_binding(),
                    }],
                });
                self.layers.0.push(Layer {
                    mesh,
                    params,
                    uniform,
                    bind,
                    view: texture(self.device, w, h),
                });
                self.layers.0.last_mut().unwrap()
            };
            self.queue
                .write_buffer(&layer.uniform, 0, bytemuck::cast_slice(&params));
            let encoder = self
                .encoder
                .get_or_insert_with(|| self.device.create_command_encoder(&Default::default()));
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("series coverage"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &layer.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Clear(Color::TRANSPARENT),
                        store: StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &layer.bind, &[]);
            pass.set_vertex_buffer(0, layer.mesh.buffer.slice(..));
            pass.draw(0..6, 0..layer.mesh.edges.len() as u32);
        }
        scene.set_transform(Affine::translate(rect.origin().to_vec2()));
        scene.set_paint(Image {
            image: ImageSource::external_texture(
                id(self.used),
                RectU16::new(0, 0, w as u16, h as u16),
                true,
            ),
            sampler: peniko::ImageSampler {
                quality: peniko::ImageQuality::Low,
                ..Default::default()
            },
        });
        scene.fill_rect(&Rect::new(0., 0., w as f64, h as f64));
        self.used += 1;
        self.pixels = pixels;
        Some(())
    }
}

fn texture(d: &Device, width: u32, height: u32) -> TextureView {
    d.create_texture(&TextureDescriptor {
        label: Some("series coverage"),
        size: Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: TextureFormat::Rgba8Unorm,
        usage: TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    })
    .create_view(&Default::default())
}

fn pipeline(d: &Device) -> RenderPipeline {
    let module = d.create_shader_module(include_wgsl!("series.wgsl"));
    let max = BlendComponent {
        src_factor: BlendFactor::One,
        dst_factor: BlendFactor::One,
        operation: BlendOperation::Max,
    };
    d.create_render_pipeline(&RenderPipelineDescriptor {
        label: Some("series"),
        layout: None,
        vertex: VertexState {
            module: &module,
            entry_point: Some("vs"),
            buffers: &[Some(VertexBufferLayout {
                array_stride: 16,
                step_mode: VertexStepMode::Instance,
                attributes: &vertex_attr_array![0=>Float32x4],
            })],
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
    })
}
