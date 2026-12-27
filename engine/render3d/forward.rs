//! Retained indexed forward pass shared by editor cameras and renderer probes.
#[path = "../../core/render/gather.rs"]
mod gather;
use crate::pool::{Lent, Pool};
use crate::target::Target;
use gather::Gather;
use std::cell::OnceCell;
use std::rc::Rc;
use wgpu::*;
#[path = "geometry.rs"]
mod geometry;
pub use geometry::Geometry;
pub struct Draw {
    pub geometry: Rc<Geometry>,
    /// Model matrix, local clip plane, RGBA and finish.
    pub object: [f32; 28],
    pub double_sided: bool,
    pub picture: Option<Picture>,
}
/// What an image plane shows. Without a view its pixels have not arrived, and
/// it is not drawn.
#[derive(Clone, Default)]
pub struct Picture {
    pub view: Option<Rc<Target>>,
    pub see_through: bool,
}
/// `object[26]` of an image plane (forward.wgsl).
pub const PICTURED: f32 = 1.25;
impl Draw {
    fn pose(&self) -> [f32; 12] {
        std::array::from_fn(|i| self.object[4 * (i % 4) + i / 4])
    }
    fn mirrored(&self) -> bool {
        let m = &self.object;
        m[0] * (m[5] * m[10] - m[6] * m[9]) - m[4] * (m[1] * m[10] - m[2] * m[9]) + m[8] * (m[1] * m[6] - m[2] * m[5]) < 0.
    }
    fn view(&self) -> *const Target {
        let view = self.picture.as_ref().and_then(|p| p.view.as_ref());
        view.map_or(std::ptr::null(), Rc::as_ptr)
    }
    fn waits(&self) -> bool {
        self.picture.as_ref().is_some_and(|p| p.view.is_none())
    }
    /// Whether it blends with what is behind it, as far as the draw can tell.
    fn blends(&self) -> bool {
        self.object[23] < 1. || self.picture.as_ref().is_some_and(|p| p.see_through)
    }
}
/// Clip transform and padded eye position, matching Camera in forward.wgsl.
pub type CameraData = [f32; 20];
pub struct Frame {
    pub camera: CameraData,
    pub clear: Color,
    pub draws: Vec<Draw>,
}
/// Part of a buffer. The small parts a frame sends share one, made when all
/// of them are known: a write costs far more than the few numbers in it.
#[derive(Clone)]
struct Piece {
    of: Rc<OnceCell<Lent>>,
    at: std::ops::Range<u64>,
}
impl Piece {
    fn slice(&self) -> BufferSlice<'_> {
        self.of.get().expect("sent").slice(self.at.clone())
    }
}
impl PartialEq for Piece {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.of, &other.of) && self.at == other.at
    }
}
/// A part larger than this has a buffer of its own, which goes when it does.
const SMALL: usize = 16 << 10;
#[derive(Clone)]
struct Slot {
    data: Rc<Geometry>,
    tinted_alpha: bool,
    streams: [Piece; 3],
    indices: Piece,
}
// The page owns rows and geometry. A camera owns only the view uniforms,
// attachments and pipelines. Order is independent of stable slot numbers.
#[derive(Default)]
pub struct Buffers {
    pub order: Vec<usize>,
    pub dirty: Vec<usize>,
    pub lights: Lighting,
    map: Option<LightMap>,
    shadow_dirty: bool,
    pages: Vec<Page>,
    slots: Vec<Option<Rc<Slot>>>,
    cache: std::collections::HashMap<*const Geometry, std::rc::Weak<Slot>>,
    /// Where the buffers of its meshes come from.
    pub pool: Pool,
}
pub const SHADOW_SIZE: u32 = 2048;
// Matching Lighting and Light in forward.wgsl. The shadow index is one
// based so a zero-filled uniform means there is no shadow.
#[repr(C)]
#[derive(Default, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Lighting {
    pub clip: [[f32; 4]; 4],
    pub ground: [f32; 4],
    pub count: f32,
    pub caster: f32,
    pub pad: [f32; 2],
    pub sources: [Light; 8],
}
#[repr(C)]
#[derive(Default, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Light {
    pub axis_cone: [f32; 4],
    pub position_range: [f32; 4],
    pub color_power: [f32; 4],
}
pub fn default_lights() -> Lighting {
    let mut data = Lighting { count: 2., ..Default::default() };
    data.sources[0].axis_cone = [-0.36, 0.8, 0.48, -1.];
    data.sources[0].color_power = [1., 1., 1., 0.47];
    data.sources[1].axis_cone = [2. / 3., 1. / 3., -2. / 3., -1.];
    data.sources[1].color_power = [1., 1., 1., 0.15];
    data
}
const SHADOW: usize = 16;
const GROUND: usize = 17;

struct LightMap {
    last: Lighting,
    uniform: Buffer,
    camera: BindGroup,
    bind: BindGroup,
    depth: Target,
}
impl LightMap {
    fn new(d: &Device, pass: &CameraPass, cast: bool) -> Self {
        let width = if cast { SHADOW_SIZE } else { 1 };
        let depth: Target = d.create_texture(&TextureDescriptor {
            label: Some(if cast { "page shadow" } else { "no shadow" }),
            size: Extent3d { width, height: width, ..Default::default() },
            mip_level_count: 1, sample_count: 1, dimension: TextureDimension::D2,
            format: TextureFormat::Depth32Float,
            usage: TextureUsages::TEXTURE_BINDING | if cast { TextureUsages::RENDER_ATTACHMENT } else { TextureUsages::empty() },
            view_formats: &[],
        }).into();
        let uniform = buffer(d, size_of::<Lighting>() as u64, BufferUsages::UNIFORM);
        let camera = d.create_bind_group(&BindGroupDescriptor {
            label: None, layout: &pass.pipes[SHADOW].get_bind_group_layout(0),
            entries: &[BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() }],
        });
        let sampler = d.create_sampler(&SamplerDescriptor {
            mag_filter: FilterMode::Linear, min_filter: FilterMode::Linear,
            compare: Some(CompareFunction::LessEqual), ..Default::default()
        });
        let bind = d.create_bind_group(&BindGroupDescriptor {
            label: None, layout: &pass.pipes[0].get_bind_group_layout(3),
            entries: &[
                BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
                BindGroupEntry { binding: 1, resource: BindingResource::TextureView(&depth) },
                BindGroupEntry { binding: 2, resource: BindingResource::Sampler(&sampler) },
            ],
        });
        Self { last: Lighting::default(), uniform, camera, bind, depth }
    }
}
const PAGE_LEN: usize = 2048;
impl Buffers {
    pub fn has_map(&self) -> bool {
        self.map.as_ref().is_some_and(|m| m.depth.texture().width() == SHADOW_SIZE)
    }
    pub fn trim(&mut self, n: usize) {
        self.slots.truncate(n);
        self.pages.truncate(n.div_ceil(PAGE_LEN));
    }
    pub fn release(&mut self, i: usize) {
        if let Some(slot) = self.slots.get_mut(i) {
            if slot.as_ref().is_some_and(|s| !s.data.lines) {
                let len = self.pages[0].last.len();
                self.shadow_dirty |= self.pages[i / len].casts(i % len);
            }
            *slot = None;
        }
    }
}
#[derive(Default)]
pub struct Upload {
    pub shadow_passes: usize,
    pub shadow_draws: usize,
    pub light_writes: usize,
    pub pose_rows: usize,
    pub material_rows: usize,
    pub geometry_bytes: usize,
    pub rows: usize,
}
pub struct CameraPass {
    pub upload: Upload,
    camera_bind: BindGroup,
    pipes: Vec<RenderPipeline>,
    layout: BindGroupLayout,
    page_len: usize,
    camera: crate::retained_buffer::Words,
    camera_data: Vec<f32>,

    pub cache_opaque: bool,
    pub hits: usize,
    pub builds: usize,
    // The paired depth lives in self.depth. A full pass destroys its validity.
    background: Option<Target>,
    opaque_key: Option<([u32; 2], Color, Vec<(bool, *const Target)>)>,

    depth: Target,
    msaa: Option<Target>,

    picture_layout: BindGroupLayout,
    sampler: Sampler,
    /// Bound by every draw that shows no picture.
    blank: BindGroup,
    pictures: std::collections::HashMap<*const Target, (Rc<Target>, BindGroup)>,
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
// Fixed chunks keep all existing bindings valid when a new slot is added.
struct Page {
    bind: BindGroup,
    streams: [Buffer; 2],
    last: Vec<[[f32; 12]; 2]>,
}
impl Page {
    fn casts(&self, i: usize) -> bool {
        let material = &self.last[i][1];
        material[7] > 0. && material[11] >= 0. && (0.0..=1.0).contains(&material[10])
    }
    fn new(d: &Device, layout: &BindGroupLayout, count: usize) -> Self {
        let streams = std::array::from_fn(|_| buffer(d, count as u64 * 48, BufferUsages::STORAGE));
        let bind = d.create_bind_group(&BindGroupDescriptor {
            label: Some("scene rows"),
            layout,
            entries: &[0, 1].map(|binding| BindGroupEntry { binding, resource: streams[binding as usize].as_entire_binding() }),
        });
        Self { streams, bind, last: vec![[[0.; 12]; 2]; count] }
    }
}
impl CameraPass {
    pub fn new(d: &Device, target: &Texture, samples: u32) -> Self {
        Self::with_vertex(d, target, samples, "vs")
    }
    pub fn with_vertex(d: &Device, target: &Texture, samples: u32, entry: &str) -> Self {
        let shader = d.create_shader_module(include_wgsl!("forward.wgsl"));
        let mut camera = crate::retained_buffer::Words::default();
        camera.allocate(d, BufferUsages::UNIFORM, CameraData::default().len(), "Camera");
        let binding = |binding, ty| BindGroupLayoutEntry {
            binding,
            visibility: ShaderStages::VERTEX_FRAGMENT,
            ty: BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let uniforms = d.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: None,
            entries: &[binding(0, BufferBindingType::Uniform)],
        });
        let camera_bind = d.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &uniforms,
            entries: &[BindGroupEntry { binding: 0, resource: camera.buffer().as_entire_binding() }],
        });
        let bind_layout = d.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: None,
            entries: &[0, 1].map(|i| binding(i, BufferBindingType::Storage { read_only: true })),
        });
        let texture = |binding, sample_type| BindGroupLayoutEntry {
            binding, visibility: ShaderStages::FRAGMENT, count: None,
            ty: BindingType::Texture { sample_type, view_dimension: TextureViewDimension::D2, multisampled: false },
        };
        let sampling = |binding, ty| BindGroupLayoutEntry {
            binding, visibility: ShaderStages::FRAGMENT, count: None, ty: BindingType::Sampler(ty),
        };
        let picture_layout = d.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("image plane"),
            entries: &[texture(0, TextureSampleType::Float { filterable: true }), sampling(1, SamplerBindingType::Filtering)],
        });
        let lighting = d.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("page lighting"),
            entries: &[binding(0, BufferBindingType::Uniform), texture(1, TextureSampleType::Depth), sampling(2, SamplerBindingType::Comparison)],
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
        let groups = [Some(&uniforms), Some(&picture_layout), Some(&bind_layout), Some(&lighting)];
        let layout = |n| d.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: None, bind_group_layouts: &groups[..n], immediate_size: 0,
        });
        let (layout, depth_layout) = (layout(4), layout(3));
        let pipes = (0..=GROUND)
            .map(|i| {
                let shadow = i == SHADOW;
                let ground = i == GROUND;
                let blend = ground || i & 4 != 0;
                let targets = [Some(ColorTargetState {
                    format: target.format(), blend: blend.then_some(BlendState::ALPHA_BLENDING), write_mask: ColorWrites::ALL,
                })];
                let streams = [
                    Some(VertexBufferLayout { array_stride: 12, step_mode: VertexStepMode::Vertex, attributes: &vertex_attr_array![0=>Float32x3] }),
                    Some(VertexBufferLayout { array_stride: 12, step_mode: VertexStepMode::Vertex, attributes: &vertex_attr_array![1=>Float32x3] }),
                    Some(VertexBufferLayout { array_stride: 16, step_mode: VertexStepMode::Vertex, attributes: &vertex_attr_array![2=>Float32x4] }),
                ];
                d.create_render_pipeline(&RenderPipelineDescriptor {
                    label: Some("forward"),
                    layout: Some(if shadow { &depth_layout } else { &layout }),
                    vertex: VertexState {
                        module: &shader,
                        entry_point: Some(if shadow { "vs_shadow" } else if ground { "vs_ground" } else { entry }),
                        compilation_options: Default::default(),
                        buffers: &streams[..if shadow { 1 } else if ground { 0 } else { 3 }],
                    },
                    primitive: PrimitiveState {
                        topology: if !ground && i & 1 != 0 { PrimitiveTopology::LineList } else { PrimitiveTopology::TriangleList },
                        front_face: if i & 8 == 0 { FrontFace::Ccw } else { FrontFace::Cw },
                        cull_mode: (i < SHADOW && i & 2 == 0).then_some(Face::Back),
                        ..Default::default()
                    },
                    depth_stencil: Some(DepthStencilState {
                        format: TextureFormat::Depth32Float,
                        depth_write_enabled: Some(!blend),
                        depth_compare: Some(if shadow { CompareFunction::LessEqual } else { CompareFunction::GreaterEqual }),
                        stencil: Default::default(),
                        bias: if shadow { DepthBiasState { constant: 4, slope_scale: 2., clamp: 0. } } else { Default::default() },
                    }),
                    multisample: MultisampleState { count: if shadow { 1 } else { samples }, ..Default::default() },
                    fragment: Some(FragmentState {
                        module: &shader,
                        entry_point: Some(if shadow { "fs_shadow" } else if ground { "fs_ground" } else { "fs" }),
                        compilation_options: Default::default(),
                        targets: &targets[..usize::from(!shadow)],
                    }),
                    multiview_mask: None,
                    cache: None,
                })
            })
            .collect();
        Self {
            pipes,
            layout: bind_layout,
            page_len: PAGE_LEN,
            camera_bind,
            upload: Default::default(),
            camera,
            depth: attachment(d, target, samples, TextureFormat::Depth32Float),
            msaa: (samples > 1).then(|| attachment(d, target, samples, target.format())),

            picture_layout,
            sampler,
            blank,
            pictures: Default::default(),
            packed: entry == "vs_tiles",
            coalesce: true,
            writes: 0,
            fine: 1,
            gather: None,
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
        buffers: &mut Buffers,
    ) -> usize {
        self.camera_data.clear();
        self.camera_data.extend_from_slice(&frame.camera);
        let mut bytes = self.camera.write(q, &mut self.camera_data);
        let count = buffers.order.len();
        if self.packed && count != self.page_len {
            // The packed probe indexes one table by vertex number.
            self.page_len = count.max(1);
            buffers.pages.clear();
            buffers.slots.clear();
        }
        let len = self.page_len;
        self.writes = 0;
        self.upload = Upload::default();
        let opaque = if self.cache_opaque { frame.draws.iter().take_while(|draw| !draw.blends()).count() } else { 0 };
        let eligible = self.cache_opaque
            && !self.packed
            && self.msaa.is_none()
            && target.texture().usage().contains(TextureUsages::COPY_DST)
            && opaque > 0
            && frame.draws[opaque..].iter().all(Draw::blends);
        let reuse = eligible
            && bytes == 0
            && self.opaque_key.as_ref().is_some_and(|(viewport, clear, sides)| {
                size == *viewport
                    && *clear == frame.clear
                    && sides.len() == opaque
                    && frame.draws[..opaque].iter().enumerate().all(|(i, draw)| {
                        (draw.double_sided, draw.view()) == sides[i]
                            && buffers
                                .slots
                                .get(i)
                                .and_then(Option::as_ref)
                                .is_some_and(|s| Rc::ptr_eq(&s.data, &draw.geometry))
                            && buffers.pages[i / len].last[i % len] == [draw.pose(), draw.object[16..].try_into().unwrap()]
                    })
            });
        buffers.dirty.sort_unstable();
        buffers.dirty.dedup();
        self.upload.rows = buffers.dirty.len();
        let mut changed = [Vec::new(), Vec::new()];
        let mut retired = Vec::new();
        let (shared, mut small) = (Rc::new(OnceCell::new()), Vec::<u8>::new());
        for i in buffers.dirty.drain(..) {
            let draw = &frame.draws[i];
            while buffers.pages.len() <= i / len {
                buffers.pages.push(Page::new(d, &self.layout, len));
            }
            if buffers.slots.len() <= i {
                buffers.slots.resize(i + 1, None);
            }
            let page = &mut buffers.pages[i / len];
            let cast = page.casts(i % len);
            let last = &mut page.last[i % len];
            let prior = &mut buffers.slots[i];
            let pose = draw.pose();
            let moved = last[0] != pose || last[1][..4] != draw.object[16..20];
            for (j, row) in [pose, draw.object[16..].try_into().unwrap()].into_iter().enumerate() {
                if prior.is_none() || last[j] != row {
                    last[j] = row;
                    changed[j].push(i);
                }
            }
            let now = page.casts(i % len);
            buffers.shadow_dirty |= !draw.geometry.lines && (cast != now || now && moved);
            if self.packed && i > 0 {
                buffers.slots[i] = buffers.slots[0].clone();
                continue;
            }
            let geo = &draw.geometry;
            if prior.as_ref().is_some_and(|s| Rc::ptr_eq(&s.data, geo)) {
                continue;
            }
            let key = Rc::as_ptr(geo);
            let slot = buffers.cache.entry(key).or_default();
            let next = slot.upgrade().unwrap_or_else(|| {
                let old = prior.as_ref();
                let mut upload = |data: &[u8]| {
                    self.upload.geometry_bytes += data.len();
                    if data.len() <= SMALL {
                        let at = small.len() as u64;
                        small.extend_from_slice(data);
                        return Piece { of: shared.clone(), at: at..small.len() as u64 };
                    }
                    let b = buffers.pool.take(d, data.len() as u64);
                    q.write_buffer(&b, 0, data);
                    Piece { of: Rc::new(OnceCell::from(b)), at: 0..data.len() as u64 }
                };
                let (points, normals, colors, indices) = match old {
                    Some(s) => (
                        Rc::ptr_eq(&s.data.points, &geo.points).then(|| s.streams[0].clone()),
                        Rc::ptr_eq(&s.data.normals, &geo.normals).then(|| s.streams[1].clone()),
                        Rc::ptr_eq(&s.data.colors, &geo.colors).then(|| s.streams[2].clone()),
                        Rc::ptr_eq(&s.data.indices, &geo.indices).then(|| s.indices.clone()),
                    ),
                    None => Default::default(),
                };
                let tinted_alpha = match old {
                    Some(s) if colors.is_some() => s.tinted_alpha,
                    _ => geo.colors.iter().any(|c| c[3] < 1.),
                };
                let streams = [
                    points.unwrap_or_else(|| upload(bytemuck::cast_slice(&geo.points))),
                    normals.unwrap_or_else(|| upload(bytemuck::cast_slice(&geo.normals))),
                    colors.unwrap_or_else(|| upload(bytemuck::cast_slice(&geo.colors))),
                ];
                let indices = indices.unwrap_or_else(|| upload(bytemuck::cast_slice(&geo.indices)));
                let slot_data = Rc::new(Slot { data: geo.clone(), tinted_alpha, streams, indices });
                *slot = Rc::downgrade(&slot_data);
                slot_data
            });
            buffers.shadow_dirty |= now && !geo.lines
                && prior.as_ref().is_none_or(|s| s.streams[0] != next.streams[0] || s.indices != next.indices);
            retired.push(prior.replace(next));
        }
        if !small.is_empty() {
            let b = buffers.pool.take(d, small.len() as u64);
            q.write_buffer(&b, 0, &small);
            let _ = shared.set(b);
        }
        drop(retired);
        if buffers.cache.len() > 2 * count.max(16) {
            buffers.cache.retain(|_, s| s.strong_count() > 0);
        }
        bytes += self.upload.geometry_bytes;
        [self.upload.pose_rows, self.upload.material_rows] = changed.each_ref().map(Vec::len);
        let mut data = Vec::new();
        for (j, indices) in changed.iter().enumerate() {
            let mut rest = indices.as_slice();
            while let Some(&start) = rest.first() {
                let page = &buffers.pages[start / len];
                data.clear();
                for &i in rest {
                    if i / len != start / len || i != start + data.len() {
                        break;
                    }
                    data.push(page.last[i % len][j]);
                    if !self.coalesce {
                        break;
                    }
                }
                q.write_buffer(&page.streams[j], (start % len * 48) as u64, bytemuck::cast_slice(&data));
                self.writes += 1;
                bytes += data.len() * 48;
                rest = &rest[data.len()..];
            }
        }
        self.light_page(d, q, enc, buffers);
        bytes += self.upload.light_writes * size_of::<Lighting>();
        let mut old = std::mem::take(&mut self.pictures);
        for view in buffers.order.iter().filter_map(|&i| frame.draws[i].picture.as_ref()?.view.as_ref()) {
            let key = Rc::as_ptr(view);
            self.pictures.entry(key).or_insert_with(|| {
                old.remove(&key).unwrap_or_else(|| (view.clone(), bind_picture(d, &self.picture_layout, &self.sampler, view)))
            });
        }
        let eligible = eligible && buffers.slots[..opaque].iter().all(|s| !s.as_ref().unwrap().tinted_alpha);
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
                    .into()
                });
                self.pass(enc, self.background.as_ref().unwrap(), size, frame, buffers, 0..opaque, false, true, None);
                self.opaque_key =
                    Some((size, frame.clear, frame.draws[..opaque].iter().map(|x| (x.double_sided, x.view())).collect()));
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
                self.pass(enc, target, size, frame, buffers, opaque..frame.draws.len(), true, true, None);
            }
        } else {
            self.background = None;
            self.opaque_key = None;
            let whole = target.texture().size();
            let whole = [whole.width, whole.height];
            let n = Gather::most(d, whole, self.fine);
            if n == 1 {
                self.pass(enc, target, size, frame, buffers, 0..count, false, false, None);
                return bytes;
            }
            let format = target.texture().format();
            if self.gather.as_ref().is_none_or(|g| g.0 != n) {
                self.gather = Some((n, gather::pipeline(d, format, n)));
            }
            // The tiles are a little larger where the target is not whole blocks.
            let tiles = Gather::new(whole, n, gather::tile(d, Gather::area(whole, n), format));
            let own = tiles.tile.texture().size() != self.depth.texture().size();
            let kept = own.then(|| {
                let samples = self.depth.texture().sample_count();
                let (tile, depth) = (tiles.tile.texture(), TextureFormat::Depth32Float);
                let msaa = self.msaa.as_ref().map(|_| attachment(d, tile, samples, format));
                let depth = attachment(d, tile, samples, depth);
                (std::mem::replace(&mut self.depth, depth), std::mem::replace(&mut self.msaa, msaa))
            });
            for i in 0..tiles.count() {
                self.pass(enc, &tiles.tile, size, frame, buffers, 0..count, false, false, Some((&tiles, i)));
                tiles.put(d, enc, &self.gather.as_ref().unwrap().1, target, &[(tiles.part(i), [0; 2])], i == 0);
            }
            if let Some(kept) = kept {
                (self.depth, self.msaa) = kept;
            }
        }
        bytes
    }

    fn light_page(&mut self, d: &Device, q: &Queue, enc: &mut CommandEncoder, buffers: &mut Buffers) {
        let len = self.page_len;
        let cast = buffers.lights.caster != 0.;
        if buffers.map.is_none() || buffers.has_map() != cast {
            buffers.map = Some(LightMap::new(d, self, cast));
        }
        let map = buffers.map.as_mut().unwrap();
        if map.last != buffers.lights {
            buffers.shadow_dirty |= map.last.clip != buffers.lights.clip;
            map.last = buffers.lights;
            q.write_buffer(&map.uniform, 0, bytemuck::bytes_of(&map.last));
            self.upload.light_writes = 1;
        }
        if std::mem::take(&mut buffers.shadow_dirty) && cast {
            self.upload.shadow_passes = 1;
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
                label: Some("page shadow"),
                depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                    view: &map.depth, stencil_ops: None,
                    depth_ops: Some(Operations { load: LoadOp::Clear(1.), store: StoreOp::Store }),
                }),
                ..Default::default()
            });
            pass.set_pipeline(&self.pipes[SHADOW]);
            pass.set_bind_group(0, &map.camera, &[]);
            pass.set_bind_group(1, &self.blank, &[]);
            // Depth has no blend order or face culling. A contiguous
            // run only needs the same position and index streams.
            let slot = |i: usize| buffers.slots[i].as_ref().unwrap();
            let casts = |i: usize| buffers.pages[i / len].casts(i % len) && !slot(i).data.lines;
            let alike = |&i: &usize, &j: &usize| {
                j == i + 1 && i / len == j / len && Rc::ptr_eq(slot(i), slot(j)) && casts(i) == casts(j)
            };
            for run in buffers.order.chunk_by(alike) {
                let i = run[0];
                if !casts(i) { continue; }
                self.upload.shadow_draws += 1;
                let slot = slot(i);
                pass.set_bind_group(2, &buffers.pages[i / len].bind, &[]);
                pass.set_vertex_buffer(0, slot.streams[0].slice());
                pass.set_index_buffer(slot.indices.slice(), IndexFormat::Uint32);
                let row = (i % len) as u32;
                pass.draw_indexed(0..slot.data.indices.len() as u32, 0, row..row + run.len() as u32);
            }
        }
    }

    fn pass(
        &self,
        enc: &mut CommandEncoder,
        target: &TextureView,
        size: [u32; 2],
        frame: &Frame,
        buffers: &Buffers,
        range: std::ops::Range<usize>,
        restore: bool,
        preserve: bool,
        tile: Option<(&Gather, u32)>,
    ) {
        let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment {
                view: self.msaa.as_deref().unwrap_or(target),
                resolve_target: self.msaa.as_ref().map(|_| target),
                depth_slice: None,
                ops: Operations {
                    load: if restore { LoadOp::Load } else { LoadOp::Clear(frame.clear) },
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
        match tile {
            Some((tiles, i)) => tiles.look(&mut pass, tiles.part(i), [0; 2]),
            None => pass.set_viewport(0., 0., size[0] as f32, size[1] as f32, 0., 1.),
        }
        pass.set_bind_group(0, &self.camera_bind, &[]);
        pass.set_bind_group(3, &buffers.map.as_ref().unwrap().bind, &[]);
        if buffers.lights.ground[3] > 0. && !restore {
            pass.set_bind_group(1, &self.blank, &[]);
            pass.set_bind_group(2, &buffers.pages[0].bind, &[]);
            pass.set_pipeline(&self.pipes[GROUND]);
            pass.draw(0..6, 0..1);
        }
        let mut bound = None;
        let mut shown = None;
        let mut piped = None;
        let mut run = |start: usize, end: usize, blend: bool| {
            let (slot, draw) = (buffers.slots[start].as_ref().unwrap(), &frame.draws[start]);
            let page = start / self.page_len;
            if bound != Some(page) {
                pass.set_bind_group(2, &buffers.pages[page].bind, &[]);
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
                + 4 * usize::from(blend)
                + 8 * usize::from(draw.mirrored());
            if piped != Some(k) {
                pass.set_pipeline(&self.pipes[k]);
                piped = Some(k);
            }
            for (j, stream) in slot.streams.iter().enumerate() {
                pass.set_vertex_buffer(j as u32, stream.slice());
            }
            pass.set_index_buffer(slot.indices.slice(), IndexFormat::Uint32);
            pass.draw_indexed(
                0..slot.data.indices.len() as u32,
                0,
                (start % self.page_len) as u32..(end - page * self.page_len) as u32,
            );
        };
        if self.packed {
            if !range.is_empty() {
                let blend = frame.draws[0].blends() || buffers.slots[0].as_ref().unwrap().tinted_alpha;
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
                && a.mirrored() == b.mirrored()
                && a.view() == b.view()
                && !b.waits()
        };
        // Opaque runs in document order. A stable depth sort keeps that
        // order at equal depths, even when a recycled slot comes first.
        let mut blended = Vec::new();
        let mut batch = None;
        for &i in &buffers.order[range] {
            let draw = &frame.draws[i];
            if draw.waits() {
                continue;
            }
            if draw.blends() || buffers.slots[i].as_ref().unwrap().tinted_alpha {
                let (c, o) = (&frame.camera, &draw.object);
                blended.push((c[3] * o[12] + c[7] * o[13] + c[11] * o[14] + c[15], i));
            } else {
                match batch {
                    Some((start, end)) if end == i && alike(start, i) => batch = Some((start, i + 1)),
                    _ => {
                        if let Some((start, end)) = batch {
                            run(start, end, false);
                        }
                        batch = Some((i, i + 1));
                    }
                }
            }
        }
        if let Some((start, end)) = batch {
            run(start, end, false);
        }
        blended.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut rest = blended.as_slice();
        while let Some((&(_, start), more)) = rest.split_first() {
            rest = more;
            let mut end = start + 1;
            while rest.first().is_some_and(|n| n.1 == end) && alike(start, end) {
                end += 1;
                rest = &rest[1..];
            }
            run(start, end, true);
        }
    }
}

// Standalone probes supply a complete frame each time. They use the same
// page storage and upload code as the editor.
#[allow(dead_code)]
pub struct Forward(CameraPass, Buffers);
impl std::ops::Deref for Forward {
    type Target = CameraPass;
    fn deref(&self) -> &CameraPass {
        &self.0
    }
}
impl std::ops::DerefMut for Forward {
    fn deref_mut(&mut self) -> &mut CameraPass {
        &mut self.0
    }
}
#[allow(dead_code)]
impl Forward {
    pub fn new(d: &Device, target: &Texture, samples: u32) -> Self {
        Self::with_vertex(d, target, samples, "vs")
    }
    pub fn with_vertex(d: &Device, target: &Texture, samples: u32, entry: &str) -> Self {
        let buffers = Buffers { lights: default_lights(), ..Default::default() };
        Self(CameraPass::with_vertex(d, target, samples, entry), buffers)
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
        let n = frame.draws.len();
        self.1.slots.truncate(n);
        self.1.pages.truncate(n.div_ceil(self.0.page_len));
        self.1.order = (0..n).collect();
        self.1.dirty.extend(0..n);
        self.0.record(d, q, enc, target, size, frame, &mut self.1)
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

fn attachment(d: &Device, target: &Texture, samples: u32, format: TextureFormat) -> Target {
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
    .into()
}

// Called by the native renderer harness, which owns GPU setup and readback.
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn check_forward_pages(
    device: &Device, queue: &Queue, view: &TextureView, size: [u32; 2], pixels: impl Fn() -> Vec<u8>,
) {
    let mut page = Buffers { lights: default_lights(), ..Default::default() };
    let mut a = CameraPass::new(device, view.texture(), 1);
    let mut b = CameraPass::new(device, view.texture(), 1);
    a.page_len = 2;
    b.page_len = 2;
    let triangle = |alpha| {
        let vertices = [[-0.5, -0.5], [0.5, -0.5], [0., 0.5]].map(|[x, y]| [x, y, 0., 0., 0., 1., 1., 1., 1., alpha]);
        Rc::new(Geometry::of(&vertices, vec![0, 1, 2], false))
    };
    let geo = triangle(1.);
    let mut frame = Frame { camera: Default::default(), clear: Color::BLACK, draws: vec![] };
    let mut object = [0.; 28];
    for i in [0, 5, 10, 15] {
        frame.camera[i] = 1.;
        object[i] = 1.;
    }
    object[20..24].copy_from_slice(&[1., 0., 0., 1.]);
    object[26] = 1.;
    frame.draws.extend((0..3).map(|_| Draw { geometry: geo.clone(), object, double_sided: false, picture: None }));
    frame.draws[0].object[12] = 2.;
    frame.draws[1].object[12] = 2.;
    page.order = vec![0, 1, 2];
    let render = |p: &mut CameraPass, page: &mut Buffers, f: &Frame, dirty: &[usize]| {
        page.dirty.extend(dirty);
        let mut enc = device.create_command_encoder(&Default::default());
        let bytes = p.record(device, queue, &mut enc, view, size, f, page);
        queue.submit([enc.finish()]);
        bytes
    };
    let center = || {
        let i = ((size[1] / 2 * size[0] + size[0] / 2) * 4) as usize;
        pixels()[i..i + 3].to_vec()
    };
    assert_eq!(render(&mut a, &mut page, &frame, &[0, 1, 2]), 80 + size_of::<Lighting>() + 3 * 96 + 132);
    assert_eq!(center(), [255, 0, 0]);
    assert_eq!(render(&mut b, &mut page, &frame, &[]), 80);
    assert_eq!(b.upload.rows, 0);
    frame.draws[2].object[0] = -1.;
    assert_eq!(render(&mut a, &mut page, &frame, &[2]), 48);
    assert_eq!(center(), [255, 0, 0], "a mirror flips winding");
    frame.draws[2].object[16..20].copy_from_slice(&[1., 0., 0., -0.1]);
    assert_eq!(render(&mut a, &mut page, &frame, &[2]), 48);
    assert_eq!(center(), [0, 0, 0]);
    for draw in &mut frame.draws {
        draw.object[19] = 1.;
        draw.object[21] = 1.;
    }
    assert_eq!(render(&mut a, &mut page, &frame, &[2, 0, 1]), 3 * 48);
    assert_eq!(a.writes, 2);
    assert_eq!(render(&mut b, &mut page, &frame, &[]), 0);
    assert_eq!(center(), [255, 255, 0]);
    let faint = Rc::new(geo.colors.iter().map(|c| [c[0], c[1], c[2], 0.5]).collect());
    frame.draws[2].geometry = Rc::new(Geometry { colors: faint, ..(*geo).clone() });
    assert_eq!(render(&mut a, &mut page, &frame, &[2]), 3 * 16);
    assert!(center()[0].abs_diff(128) <= 1);
    let old = Rc::downgrade(page.slots[2].as_ref().unwrap());
    page.release(2);
    page.order.pop();
    assert_eq!(old.strong_count(), 0);
    assert_eq!(render(&mut b, &mut page, &frame, &[]), 0);
    assert_eq!(center(), [0, 0, 0]);
}
