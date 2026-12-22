//! Finer edges for the same memory. A picture is drawn several times its size,
//! one target-sized tile after another, and each block of its pixels averaged
//! into one: 4 samples a pixel become 4 x n x n. What is aligned to pixels
//! stays sharp, which moving the samples about would not do.
use wgpu::*;

pub struct Gather {
    /// Times larger each way.
    pub n: u32,
    target: [u32; 2],
    pub tile: TextureView,
}
/// A box of the target, in its pixels: corner and size.
pub type Part = [u32; 4];

impl Gather {
    /// The size of the tiles that draw all of a target `n` times larger: its
    /// own, rounded up to whole blocks.
    pub fn area([w, h]: [u32; 2], n: u32) -> [u32; 2] {
        [w.next_multiple_of(n), h.next_multiple_of(n)]
    }
    /// The size of a tile that draws one box, in few enough sizes that one
    /// that grows does not need a new tile every frame.
    pub fn room([_, _, w, h]: Part, n: u32) -> [u32; 2] {
        [w, h].map(|v| (v * n).next_multiple_of(256))
    }
    /// The most this device can draw a target of `size` at.
    pub fn most(d: &Device, [w, h]: [u32; 2], n: u32) -> u32 {
        n.min(d.limits().max_texture_dimension_2d / w.max(h).max(1)).max(1)
    }
    pub fn new(d: &Device, target: [u32; 2], [width, height]: [u32; 2], n: u32, format: TextureFormat) -> Self {
        let tile = d
            .create_texture(&TextureDescriptor {
                label: Some("Iron tile"),
                size: Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format,
                usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        Self { n, target, tile }
    }
    pub fn count(&self) -> u32 {
        self.n * self.n
    }
    /// What tile `i` of the whole target shows.
    pub fn part(&self, i: u32) -> Part {
        let [w, h] = Self::area(self.target, self.n).map(|v| v / self.n);
        let [x, y] = [i % self.n * w, i / self.n * h];
        [x, y, w.min(self.target[0].saturating_sub(x)), h.min(self.target[1].saturating_sub(y))]
    }
    /// Look at one part of the enlarged picture.
    pub fn look(&self, pass: &mut RenderPass<'_>, [x, y, w, h]: Part) {
        let n = self.n;
        let [width, height] = self.target.map(|v| (v * n) as f32);
        pass.set_viewport(-((x * n) as f32), -((y * n) as f32), width, height, 0., 1.);
        pass.set_scissor_rect(0, 0, w * n, h * n);
    }
    /// Put a part in its place in the target, after clearing all of that or
    /// leaving the rest as it is.
    pub fn put(
        &self,
        d: &Device,
        enc: &mut CommandEncoder,
        pipeline: &RenderPipeline,
        dst: &TextureView,
        [x, y, w, h]: Part,
        clear: bool,
    ) {
        if w == 0 || h == 0 {
            return;
        }
        let group = d.create_bind_group(&BindGroupDescriptor {
            label: Some("Iron gather"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[BindGroupEntry { binding: 0, resource: BindingResource::TextureView(&self.tile) }],
        });
        let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
            label: Some("Iron gather"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: dst,
                resolve_target: None,
                depth_slice: None,
                ops: Operations {
                    load: if clear { LoadOp::Clear(Color::TRANSPARENT) } else { LoadOp::Load },
                    store: StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_scissor_rect(x, y, w, h);
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        let corner = x | y << 16;
        pass.draw(0..3, corner..corner + 1);
    }
}

pub fn pipeline(d: &Device, format: TextureFormat, n: u32) -> RenderPipeline {
    let module = d.create_shader_module(include_wgsl!("gather.wgsl"));
    d.create_render_pipeline(&RenderPipelineDescriptor {
        label: Some("Iron gather"),
        layout: None,
        vertex: VertexState {
            module: &module,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(FragmentState {
            module: &module,
            entry_point: Some("fs"),
            compilation_options: PipelineCompilationOptions { constants: &[("N", n as f64)], ..Default::default() },
            targets: &[Some(format.into())],
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}
