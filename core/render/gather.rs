//! Finer edges for the same memory. A picture is drawn several times its size,
//! one target-sized tile after another, and each block of its pixels averaged
//! into one: 4 samples a pixel become 4 x n x n. What is aligned to pixels
//! stays sharp, which moving the samples about would not do.
use wgpu::*;

pub struct Gather {
    /// Times larger each way.
    pub n: u32,
    size: [u32; 2],
    /// What each tile is drawn into: the target's size, rounded up to whole blocks.
    pub tile: TextureView,
}

impl Gather {
    pub fn area([w, h]: [u32; 2], n: u32) -> [u32; 2] {
        [w.next_multiple_of(n), h.next_multiple_of(n)]
    }
    /// The most this device can draw a target of `size` at.
    pub fn most(d: &Device, [w, h]: [u32; 2], n: u32) -> u32 {
        n.min(d.limits().max_texture_dimension_2d / w.max(h).max(1)).max(1)
    }
    pub fn new(d: &Device, size: [u32; 2], n: u32, format: TextureFormat) -> Self {
        let [width, height] = Self::area(size, n);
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
        Self { n, size, tile }
    }
    pub fn count(&self) -> u32 {
        self.n * self.n
    }
    /// Look at tile `i` of the enlarged picture.
    pub fn look(&self, pass: &mut RenderPass<'_>, i: u32) {
        let ([w, h], n) = (Self::area(self.size, self.n), self.n);
        let corner = [i % n * w, i / n * h].map(|v| -(v as f32));
        let [width, height] = self.size.map(|v| (v * n) as f32);
        pass.set_viewport(corner[0], corner[1], width, height, 0., 1.);
    }
    /// Put tile `i` in its place in the target.
    pub fn put(&self, d: &Device, enc: &mut CommandEncoder, pipeline: &RenderPipeline, dst: &TextureView, i: u32) {
        let n = self.n;
        let [w, h] = Self::area(self.size, n).map(|v| v / n);
        let [x, y] = [i % n * w, i / n * h];
        if x >= self.size[0] || y >= self.size[1] {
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
                    load: if i == 0 { LoadOp::Clear(Color::TRANSPARENT) } else { LoadOp::Load },
                    store: StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_scissor_rect(x, y, w.min(self.size[0] - x), h.min(self.size[1] - y));
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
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
