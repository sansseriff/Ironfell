//! Retained indexed forward pass shared by editor cameras and renderer probes.
#[path = "../../core/render/gather.rs"]
mod gather;
use gather::Gather;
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
    pub picture: Option<Picture>,
}
/// What an image plane shows. Without a view its pixels have not arrived, and
/// it is not drawn.
#[derive(Clone, Default)]
pub struct Picture {
    pub view: Option<Rc<TextureView>>,
    pub see_through: bool,
}
/// `object[38]` of an image plane (forward.wgsl).
pub const PICTURED: f32 = 1.25;
impl Draw {
    fn view(&self) -> *const TextureView {
        let view = self.picture.as_ref().and_then(|p| p.view.as_ref());
        view.map_or(std::ptr::null(), Rc::as_ptr)
    }
    fn waits(&self) -> bool {
        self.picture.as_ref().is_some_and(|p| p.view.is_none())
    }
    /// Whether it blends with what is behind it, as far as the draw can tell.
    fn blends(&self) -> bool {
        self.object[35] < 1. || self.picture.as_ref().is_some_and(|p| p.see_through)
    }
}
/// Clip transform and padded eye position, matching Camera in forward.wgsl.
pub type CameraData = [f32; 20];
pub struct Frame {
    pub scalars: Vec<f32>,
    pub camera: CameraData,
    pub clear: Color,
    pub draws: Vec<Draw>,
}
#[derive(Clone)]
struct Slot {
    data: Rc<Geometry>,
    tinted_alpha: bool,
    streams: [Buffer; 3],
    indices: Buffer,
}
// A world owns the lookup. Cameras hold strong references to exactly
// the slots they draw. Weak entries cannot keep deleted meshes resident.
#[derive(Default)]
pub struct Buffers(std::collections::HashMap<*const Geometry, std::rc::Weak<Slot>>);
// Only the latest delta is needed. A reader that slept through two changes
// reconciles directly with the current frame. New worlds start with a fresh token.
#[derive(Default)]
pub struct Revision {
    current: Rc<()>,
    previous: Option<Rc<()>>,
    slots: Vec<usize>,
}
impl Revision {
    pub fn advance(&mut self, mut slots: Vec<usize>) {
        if slots.is_empty() {
            return;
        }
        slots.sort_unstable();
        self.previous = Some(std::mem::take(&mut self.current));
        self.slots = slots;
    }
    fn since(&self, seen: &Rc<()>) -> Option<&[usize]> {
        if Rc::ptr_eq(&self.current, seen) {
            Some(&[])
        } else if self
            .previous
            .as_ref()
            .is_some_and(|old| Rc::ptr_eq(old, seen))
        {
            Some(&self.slots)
        } else {
            None
        }
    }
}
pub struct Forward {
    seen: Option<Rc<()>>,
    pub object_rows: usize,
    pipes: Vec<RenderPipeline>,
    layout: BindGroupLayout,
    pages: Vec<Page>,
    page_len: usize,
    camera: crate::retained_buffer::Words,
    camera_data: Vec<f32>,

    pub cache_opaque: bool,
    pub hits: usize,
    pub builds: usize,
    // The paired depth lives in self.depth. A full pass destroys its validity.
    background: Option<TextureView>,
    opaque_key: Option<([u32; 2], Color, Vec<(bool, *const TextureView)>)>,

    depth: TextureView,
    msaa: Option<TextureView>,
    slots: Vec<Rc<Slot>>,

    /// The draws that blend, in document order.
    blended: Vec<usize>,
    picture_layout: BindGroupLayout,
    sampler: Sampler,
    /// Bound by every draw that shows no picture.
    blank: BindGroup,
    pictures: std::collections::HashMap<*const TextureView, (Rc<TextureView>, BindGroup)>,
    packed: bool,
    pub coalesce: bool,
    pub writes: usize,
    /// Times larger each way to draw, then average (`gather.rs`).
    pub fine: u32,
    gather: Option<(u32, RenderPipeline)>,
}
fn buffer(d: &Device, size: u64, usage: BufferUsages) -> Buffer {
    d.create_buffer(&BufferDescriptor {
        label: None,
        size: size.max(4),
        usage: usage | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}
// A page is independently bound. Instance IDs are local to it, so a batch
// can cross a device storage-binding limit without truncating the scene.
struct Page {
    objects: Buffer,
    field: Buffer,
    bind: BindGroup,
    last: Vec<[f32; 40]>,
    scalars: Vec<f32>,
}

impl Page {
    fn new(d: &Device, layout: &BindGroupLayout, camera: &Buffer, count: usize) -> Self {
        let objects = buffer(d, count as u64 * 160, BufferUsages::STORAGE);
        let field = buffer(d, count as u64 * 4, BufferUsages::STORAGE);
        let bind = d.create_bind_group(&BindGroupDescriptor {
            label: Some("forward instances"),
            layout,
            entries: &[(0, camera), (1, &objects), (2, &field)].map(|(binding, b)| {
                BindGroupEntry {
                    binding,
                    resource: b.as_entire_binding(),
                }
            }),
        });
        Self {
            objects,
            field,
            bind,
            last: vec![],
            scalars: vec![],
        }
    }
}

// Keep the live prefix only. New allocations start with an empty shadow,
// and a removed suffix must be written again even if its values recur.
fn upload<T: bytemuck::Pod + PartialEq>(
    q: &Queue,
    buffer: &Buffer,
    last: &mut Vec<T>,
    count: usize,
    at: impl Fn(usize) -> T,
    coalesce: bool,
) -> (usize, usize) {
    last.truncate(count);
    let (mut bytes, mut writes) = (0, 0);
    let mut i = 0;
    while i < count {
        if last.get(i) == Some(&at(i)) {
            i += 1;
            continue;
        }
        let start = i;
        loop {
            if i == last.len() {
                last.push(at(i));
            } else {
                last[i] = at(i);
            }
            i += 1;
            if !coalesce || i == count || last.get(i) == Some(&at(i)) {
                break;
            }
        }
        let data = bytemuck::cast_slice(&last[start..i]);
        q.write_buffer(buffer, (start * size_of::<T>()) as u64, data);
        writes += 1;
        bytes += data.len();
    }
    (bytes, writes)
}

impl Forward {
    pub fn new(d: &Device, target: &Texture, samples: u32) -> Self {
        Self::with_vertex(d, target, samples, "vs")
    }
    pub fn with_vertex(d: &Device, target: &Texture, samples: u32, entry: &str) -> Self {
        let shader = d.create_shader_module(include_wgsl!("forward.wgsl"));
        let mut camera = crate::retained_buffer::Words::default();
        camera.allocate(d, BufferUsages::UNIFORM, CameraData::default().len(), "Camera");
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
        let picture_layout = d.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("image plane"),
            entries: &[
                BindGroupLayoutEntry {
                    binding: 0,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Texture {
                        sample_type: TextureSampleType::Float { filterable: true },
                        view_dimension: TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 1,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Sampler(SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let sampler = d.create_sampler(&SamplerDescriptor {
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..Default::default()
        });
        let blank = d.create_texture(&TextureDescriptor {
            label: Some("no picture"),
            size: Extent3d::default(),
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8Unorm,
            usage: TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let blank = bind_picture(d, &picture_layout, &sampler, &blank.create_view(&Default::default()));
        let layout = d.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&bind_layout), Some(&picture_layout)],
            immediate_size: 0,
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
                        buffers: &[
                            Some(VertexBufferLayout { array_stride: 12, step_mode: VertexStepMode::Vertex, attributes: &vertex_attr_array![0=>Float32x3] }),
                            Some(VertexBufferLayout { array_stride: 12, step_mode: VertexStepMode::Vertex, attributes: &vertex_attr_array![1=>Float32x3] }),
                            Some(VertexBufferLayout { array_stride: 16, step_mode: VertexStepMode::Vertex, attributes: &vertex_attr_array![2=>Float32x4] }),
                        ],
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
            layout: bind_layout,
            pages: Vec::new(),
            page_len: (d
                .limits()
                .max_storage_buffer_binding_size
                .min(d.limits().max_buffer_size)
                / 160) as usize,
            camera,
            depth: attachment(d, target, samples, TextureFormat::Depth32Float),
            msaa: (samples > 1).then(|| attachment(d, target, samples, target.format())),
            slots: vec![],

            blended: vec![],
            picture_layout,
            sampler,
            blank,
            pictures: Default::default(),
            packed: entry == "vs_tiles",
            coalesce: true,
            writes: 0,
            fine: 1,
            gather: None,
            seen: None,
            object_rows: 0,
            camera_data: Vec::new(),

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
        self.record_shared(d, q, enc, target, size, frame, None, None)
    }
    /// A new world has a fresh token even when it occupies the same camera slot.
    pub fn has_revision(&self, revision: &Revision) -> bool {
        self.seen
            .as_ref()
            .is_some_and(|seen| Rc::ptr_eq(seen, &revision.current))
    }

    pub fn record_shared(
        &mut self,
        d: &Device,
        q: &Queue,
        enc: &mut CommandEncoder,
        target: &TextureView,
        size: [u32; 2],
        frame: &Frame,
        buffers: Option<&mut Buffers>,
        revision: Option<&Revision>,
    ) -> usize {
        self.camera_data.clear();
        self.camera_data.extend_from_slice(&frame.camera);
        let mut bytes = self.camera.write(q, &mut self.camera_data);
        let count = frame.draws.len();
        self.pages.truncate(count.div_ceil(self.page_len));
        for (i, draws) in frame.draws.chunks(self.page_len).enumerate() {
            let n = draws.len();
            let capacity = n.next_power_of_two().min(self.page_len);
            if i == self.pages.len() {
                self.pages
                    .push(Page::new(d, &self.layout, self.camera.buffer(), capacity));
            } else if self.pages[i].objects.size() < n as u64 * 160
                || self.pages[i].objects.size() > n as u64 * 160 * 4
            {
                self.pages[i] = Page::new(d, &self.layout, self.camera.buffer(), capacity);
            }
            let page = &mut self.pages[i];
            if frame.scalars.is_empty() {
                page.scalars.clear();
            } else {
                assert_eq!(frame.scalars.len(), count);
                bytes += upload(
                    q,
                    &page.field,
                    &mut page.scalars,
                    n,
                    |j| frame.scalars[i * self.page_len + j],
                    true,
                )
                .0;
            }
        }
        let opaque = if self.cache_opaque {
            frame
                .draws
                .iter()
                .take_while(|draw| !draw.blends())
                .count()
        } else {
            0
        };
        let eligible = self.cache_opaque
            && !self.packed
            && self.msaa.is_none()
            && target.texture().usage().contains(TextureUsages::COPY_DST)
            && opaque > 0
            && frame.draws[opaque..].iter().all(Draw::blends);
        let reuse = eligible
            && bytes == 0
            && self
                .opaque_key
                .as_ref()
                .is_some_and(|(viewport, clear, sides)| {
                    size == *viewport
                        && *clear == frame.clear
                        && sides.len() == opaque
                        && frame.draws[..opaque].iter().enumerate().all(|(i, draw)| {
                            (draw.double_sided, draw.view()) == sides[i]
                                && self.pages[i / self.page_len].last.get(i % self.page_len)
                                    == Some(&draw.object)
                                && Rc::ptr_eq(&self.slots[i].data, &draw.geometry)
                        })
                });
        self.writes = 0;
        // A matching token also guarantees stable order, geometry and page lengths.
        let changed = revision.and_then(|rev| rev.since(self.seen.as_ref()?));
        self.seen = revision.map(|rev| rev.current.clone());
        self.object_rows = changed.map_or(count, <[usize]>::len);
        if let Some(mut slots) = changed {
            while let Some((&start, rest)) = slots.split_first() {
                let page = &mut self.pages[start / self.page_len];
                let offset = start % self.page_len;
                slots = rest;
                let mut n = 1;
                while self.coalesce
                    && offset + n < page.last.len()
                    && slots.first() == Some(&(start + n))
                {
                    n += 1;
                    slots = &slots[1..];
                }
                let rows = &mut page.last[offset..offset + n];
                for (row, draw) in rows.iter_mut().zip(&frame.draws[start..]) {
                    *row = draw.object;
                }
                let data = bytemuck::cast_slice(rows);
                q.write_buffer(
                    &page.objects,
                    (offset * size_of::<[f32; 40]>()) as u64,
                    data,
                );
                bytes += data.len();
                self.writes += 1;
            }
        } else {
            for (page, draws) in self.pages.iter_mut().zip(frame.draws.chunks(self.page_len)) {
                let (written, calls) = upload(
                    q,
                    &page.objects,
                    &mut page.last,
                    draws.len(),
                    |i| draws[i].object,
                    self.coalesce,
                );
                bytes += written;
                self.writes += calls;
            }
        }
        // Keep displaced slots alive until the whole reorder is resolved.
        // Another camera can still hold an older revision of the same mesh.
        let meshes = &frame.draws[..if self.packed { count.min(1) } else { count }];
        let first = if changed.is_some() {
            meshes.len()
        } else {
            self.slots
                .iter()
                .zip(meshes)
                .take_while(|(s, draw)| Rc::ptr_eq(&s.data, &draw.geometry))
                .count()
        };
        if first < meshes.len() || first < self.slots.len() {
            let mut local = Buffers::default();
            let cache = buffers.unwrap_or(&mut local);
            for slot in &self.slots {
                cache.0.insert(Rc::as_ptr(&slot.data), Rc::downgrade(slot));
            }
            let retired = self.slots.split_off(first);
            for (i, draw) in meshes[first..].iter().enumerate() {
                let geo = &draw.geometry;
                let key = Rc::as_ptr(geo);
                if let Some(slot) = cache.0.get(&key).and_then(|s| s.upgrade()) {
                    self.slots.push(slot);
                    continue;
                }
                // Each stream is immutable. Another camera can still draw
                // the previous colors while this one adopts a new field.
                let old = retired.get(i);
                let mut upload = |data: &[u8], usage| {
                    let b = buffer(d, data.len() as u64, usage);
                    q.write_buffer(&b, 0, data);
                    bytes += data.len();
                    b
                };
                let streams = std::array::from_fn(|j| {
                    let range = [0..3, 3..6, 6..10][j].clone();
                    if let Some(prev) = old
                        && prev.data.vertices.len() == geo.vertices.len()
                        && prev.data.vertices.iter().zip(&geo.vertices).all(|(a,b)| a[range.clone()] == b[range.clone()])
                    {
                        return prev.streams[j].clone();
                    }
                    let mut column = Vec::with_capacity(range.len() * geo.vertices.len());
                    for v in &geo.vertices {
                        column.extend_from_slice(&v[range.clone()]);
                    }
                    upload(bytemuck::cast_slice(&column), BufferUsages::VERTEX)
                });
                let indices = match old {
                    Some(prev) if prev.data.indices == geo.indices => prev.indices.clone(),
                    _ => upload(bytemuck::cast_slice(&geo.indices), BufferUsages::INDEX),
                };
                let slot = Rc::new(Slot {
                    data: geo.clone(),
                    tinted_alpha: geo.vertices.iter().any(|v| v[9] < 1.),
                    streams,
                    indices,
                });
                cache.0.insert(key, Rc::downgrade(&slot));
                self.slots.push(slot);
            }
            drop(retired);
            cache.0.retain(|_, slot| slot.strong_count() > 0);
            if cache.0.capacity() > 4 * cache.0.len().max(16) {
                cache.0.shrink_to_fit();
            }
            if self.slots.capacity() > 4 * self.slots.len().max(16) {
                self.slots.shrink_to_fit();
            }
        }
        if !self.packed && changed.is_none_or(|slots| !slots.is_empty()) {
            let blends = |&i: &usize| frame.draws[i].blends() || self.slots[i].tinted_alpha;
            self.blended = (0..count).filter(blends).collect();
            let mut old = std::mem::take(&mut self.pictures);
            for view in frame.draws.iter().filter_map(|d| d.picture.as_ref()?.view.as_ref()) {
                let key = Rc::as_ptr(view);
                self.pictures.entry(key).or_insert_with(|| {
                    old.remove(&key).unwrap_or_else(|| {
                        (view.clone(), bind_picture(d, &self.picture_layout, &self.sampler, view))
                    })
                });
            }
        }
        let eligible = eligible
            && self.slots[..opaque.min(self.slots.len())]
                .iter()
                .all(|s| !s.tinted_alpha);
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
                    None,
                );
                self.opaque_key = Some((
                    size,
                    frame.clear,
                    frame.draws[..opaque]
                        .iter()
                        .map(|x| (x.double_sided, x.view()))
                        .collect(),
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
                self.pass(
                    enc,
                    target,
                    size,
                    frame,
                    opaque..frame.draws.len(),
                    true,
                    true,
                    None,
                );
            }
        } else {
            self.background = None;
            self.opaque_key = None;
            let whole = target.texture().size();
            let whole = [whole.width, whole.height];
            let n = Gather::most(d, whole, self.fine);
            if n == 1 {
                self.pass(enc, target, size, frame, 0..frame.draws.len(), false, false, None);
                return bytes;
            }
            let format = target.texture().format();
            if self.gather.as_ref().is_none_or(|g| g.0 != n) {
                self.gather = Some((n, gather::pipeline(d, format, n)));
            }
            // The tiles are a little larger where the target is not whole blocks.
            let tiles = Gather::new(d, whole, Gather::area(whole, n), n, format);
            let own = tiles.tile.texture().size() != self.depth.texture().size();
            let kept = own.then(|| {
                let samples = self.depth.texture().sample_count();
                let (tile, depth) = (tiles.tile.texture(), TextureFormat::Depth32Float);
                let msaa = self.msaa.as_ref().map(|_| attachment(d, tile, samples, format));
                let depth = attachment(d, tile, samples, depth);
                (std::mem::replace(&mut self.depth, depth), std::mem::replace(&mut self.msaa, msaa))
            });
            for i in 0..tiles.count() {
                self.pass(enc, &tiles.tile, size, frame, 0..frame.draws.len(), false, false, Some((&tiles, i)));
                tiles.put(d, enc, &self.gather.as_ref().unwrap().1, target, tiles.part(i), i == 0);
            }
            if let Some(kept) = kept {
                (self.depth, self.msaa) = kept;
            }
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
        tile: Option<(&Gather, u32)>,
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
                    load: if restore {
                        LoadOp::Load
                    } else {
                        LoadOp::Clear(0.)
                    },
                    store: if preserve {
                        StoreOp::Store
                    } else {
                        StoreOp::Discard
                    },
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        match tile {
            Some((tiles, i)) => tiles.look(&mut pass, tiles.part(i)),
            None => pass.set_viewport(0., 0., size[0] as f32, size[1] as f32, 0., 1.),
        }
        let mut bound = None;
        let mut shown = None;
        let mut run = |start: usize, end: usize, blend: bool| {
            let (slot, draw) = (&self.slots[start], &frame.draws[start]);
            let page = start / self.page_len;
            if bound != Some(page) {
                pass.set_bind_group(0, &self.pages[page].bind, &[]);
                bound = Some(page);
            }
            let view = draw.view();
            if shown != Some(view) {
                let bind = self.pictures.get(&view).map_or(&self.blank, |p| &p.1);
                pass.set_bind_group(1, bind, &[]);
                shown = Some(view);
            }
            let k = usize::from(slot.data.lines)
                + 2 * usize::from(draw.double_sided)
                + 4 * usize::from(blend);
            pass.set_pipeline(&self.pipes[k]);
            for (j, stream) in slot.streams.iter().enumerate() {
                pass.set_vertex_buffer(j as u32, stream.slice(..));
            }
            pass.set_index_buffer(slot.indices.slice(..), IndexFormat::Uint32);
            pass.draw_indexed(
                0..slot.data.indices.len() as u32,
                0,
                (start % self.page_len) as u32..(end - page * self.page_len) as u32,
            );
        };
        if self.packed {
            if !range.is_empty() {
                let blend = frame.draws[0].blends() || self.slots[0].tinted_alpha;
                run(range.start, range.start + 1, blend);
            }
            return;
        }
        // Whether one call can draw both.
        let alike = |i: usize, j: usize| {
            let (a, b) = (&frame.draws[i], &frame.draws[j]);
            i / self.page_len == j / self.page_len
                && Rc::ptr_eq(&a.geometry, &b.geometry)
                && a.double_sided == b.double_sided
                && a.view() == b.view()
                && !b.waits()
        };
        // Every depth writer first, between the draws that blend.
        let blended = {
            let at = |n| self.blended.partition_point(|&i| i < n);
            &self.blended[at(range.start)..at(range.end)]
        };
        let mut i = range.start;
        for stop in blended.iter().copied().chain([range.end]) {
            while i < stop {
                let mut end = i + 1;
                while end < stop && alike(i, end) {
                    end += 1;
                }
                if !frame.draws[i].waits() {
                    run(i, end, false);
                }
                i = end;
            }
            i = stop + 1;
        }
        // Then the rest, the farthest first. Equals keep document order.
        let far = |i: usize| {
            let (c, o) = (&frame.camera, &frame.draws[i].object);
            c[3] * o[12] + c[7] * o[13] + c[11] * o[14] + c[15]
        };
        let mut order: Vec<_> = blended.iter().map(|&i| (far(i), i)).collect();
        order.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut rest = &order[..];
        while let Some((&(_, start), more)) = rest.split_first() {
            rest = more;
            let mut end = start + 1;
            while rest.first().is_some_and(|n| n.1 == end) && alike(start, end) {
                end += 1;
                rest = &rest[1..];
            }
            if !frame.draws[start].waits() {
                run(start, end, true);
            }
        }
    }
}

fn bind_picture(d: &Device, layout: &BindGroupLayout, sampler: &Sampler, view: &TextureView) -> BindGroup {
    d.create_bind_group(&BindGroupDescriptor {
        label: Some("image plane"),
        layout,
        entries: &[
            BindGroupEntry { binding: 0, resource: BindingResource::TextureView(view) },
            BindGroupEntry { binding: 1, resource: BindingResource::Sampler(sampler) },
        ],
    })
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

// The native renderer harness includes this module directly.
#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
#[ignore = "requires a GPU"]
fn forward_pages_rebind_patch_and_retire() {
    use crate::{Gpu, H, W};
    let g = futures_lite::future::block_on(Gpu::new());
    let mut p = Forward::new(&g.device, g.view.texture(), 1);
    // Exercise the device limit without allocating hundreds of megabytes.
    p.page_len = 1025;
    let mut buffers = Buffers::default();
    let mut record = |p: &mut Forward, frame: &Frame, revision: Option<&Revision>| {
        let mut enc = g.device.create_command_encoder(&Default::default());
        let bytes = p.record_shared(
            &g.device,
            &g.queue,
            &mut enc,
            &g.view,
            [W, H],
            frame,
            Some(&mut buffers),
            revision,
        );
        g.queue.submit([enc.finish()]);
        bytes
    };
    let mut run = |p: &mut Forward, frame: &Frame| record(p, frame, None);
    let triangle = |alpha| {
        Rc::new(Geometry {
            vertices: vec![
                [-0.5, -0.5, 0., 0., 0., 1., 1., 1., 1., alpha],
                [0.5, -0.5, 0., 0., 0., 1., 1., 1., 1., alpha],
                [0., 0.5, 0., 0., 0., 1., 1., 1., 1., alpha],
            ],
            indices: vec![0, 1, 2],
            lines: false,
        })
    };
    let geo = triangle(1.);
    let mut frame = Frame {
        camera: Default::default(),
        clear: Color::BLACK,
        scalars: vec![0.],
        draws: vec![],
    };
    let mut object = [0.; 40];
    for i in [0, 5, 10, 15] {
        frame.camera[i] = 1.;
        object[i] = 1.;
    }
    object[12] = 2.;
    object[35] = 1.;
    object[38] = 2.;
    let make = || Draw {
        geometry: geo.clone(),
        object,
        double_sided: false,
        picture: None,
    };
    frame.draws.push(make());
    assert_eq!(run(&mut p, &frame), 80 + 164 + 132);
    frame.draws.extend((1..1026).map(|_| make()));
    frame.scalars.resize(1026, 0.);
    frame.draws[1025].object[12] = 0.;
    frame.scalars[1025] = 1.;
    assert_eq!(run(&mut p, &frame), 1026 * 164);
    let center = || {
        let i = ((H / 2 * W + W / 2) * 4) as usize;
        g.pixels()[i..i + 3].to_vec()
    };
    assert_eq!(center(), [255, 0, 0]);
    assert_eq!(run(&mut p, &frame), 0);
    frame.draws[1025].object[28..32].copy_from_slice(&[1., 0., 0., -0.1]);
    assert_eq!(run(&mut p, &frame), 160, "moving the plane only updates its object");
    assert_eq!(center(), [0, 0, 0]);
    frame.draws[1025].object[31] = 0.1;
    assert_eq!(run(&mut p, &frame), 160);
    assert_eq!(center(), [255, 0, 0]);
    frame.scalars[0] = 1.;
    frame.scalars[1024] = 1.;
    assert_eq!(run(&mut p, &frame), 8);
    frame.draws[1].geometry = triangle(0.5);
    frame.draws[1].object[12] = 0.;
    frame.draws[1].object[14] = 0.5;
    assert_eq!(run(&mut p, &frame), 3 * 16 + 160, "only RGBA and pose");
    let pixel = center();
    assert!(pixel[0].abs_diff(128) <= 1 && pixel[2].abs_diff(128) <= 1);
    frame.draws.swap(1, 2);
    assert_eq!(run(&mut p, &frame), 320);
    assert_eq!(center(), pixel);
    // A second camera shares both meshes, but owns its uploads. Keep its
    // revision alive while the first camera removes the translucent mesh.
    let mut sibling = Forward::new(&g.device, g.view.texture(), 1);
    assert_eq!(run(&mut sibling, &frame), 80 + 1026 * 164);
    assert_eq!(center(), pixel);
    let old = Rc::downgrade(&sibling.slots[2]);
    let small = Frame {
        draws: vec![make()],
        scalars: vec![1.],
        camera: frame.camera,
        clear: frame.clear,
    };
    assert_eq!(run(&mut p, &small), 164);
    assert_eq!(p.pages.len(), 1);
    assert_eq!(old.strong_count(), 1);
    sibling.resize(&g.device, g.view.texture());
    assert_eq!(run(&mut sibling, &frame), 0);
    assert_eq!(center(), pixel);
    // Two independent readers. Both see the initial state, only one consumes
    // the next two changes. Cross the storage page boundary in one delta.
    let mut rev = Revision::default();
    record(&mut p, &frame, Some(&rev));
    record(&mut sibling, &frame, Some(&rev));
    assert!(p.has_revision(&rev) && sibling.has_revision(&rev));
    assert!(!p.has_revision(&Revision::default()));
    frame.camera[12] = 0.01;
    assert_eq!(record(&mut p, &frame, Some(&rev)), 4);
    assert_eq!(p.object_rows, 0);
    frame.camera[12] = 0.;
    for i in 1023..1026 {
        frame.draws[i].object[32] = 0.3;
    }
    rev.advance(vec![1025, 1023, 1024]);
    assert_eq!(record(&mut p, &frame, Some(&rev)), 4 + 480);
    assert_eq!((p.object_rows, p.writes), (3, 2));
    assert!(p.has_revision(&rev) && !sibling.has_revision(&rev));
    frame.draws[1025].object[12] = 2.;
    rev.advance(vec![1025]);
    assert_eq!(record(&mut p, &frame, Some(&rev)), 160);
    let warm = center();
    record(&mut sibling, &frame, Some(&rev));
    assert_eq!(sibling.object_rows, 1026);
    assert_eq!(center(), warm);
    assert!(sibling.has_revision(&rev));
    record(&mut sibling, &frame, Some(&Revision::default()));
    assert!(!sibling.has_revision(&rev));
    assert_eq!(sibling.object_rows, 1026);
    assert_eq!(center(), warm);
    record(&mut p, &small, None);
    drop(sibling);
    assert_eq!(old.strong_count(), 0);

    frame.draws.clear();
    frame.scalars.clear();
    assert_eq!(record(&mut p, &frame, None), 0);
    assert!(p.pages.is_empty() && p.slots.is_empty() && buffers.0.is_empty());
}
