//! Finer edges for the same memory. A picture is drawn several times its size,
//! one target-sized tile after another, and each block of its pixels averaged
//! into one: 4 samples a pixel become 4 x n x n. What is aligned to pixels
//! stays sharp, which moving the samples about would not do.
use crate::target::Target;
use wgpu::*;

pub struct Gather {
    /// Times larger each way.
    pub n: u32,
    target: [u32; 2],
    pub tile: Target,
}
/// A box of the target, in its pixels: corner and size.
pub type Part = [u32; 4];

/// As in `gather.wgsl`.
const BIAS: u32 = 0x7fff;

impl Gather {
    /// The size of the tiles that draw all of a target `n` times larger: its
    /// own, rounded up to whole blocks.
    pub fn area([w, h]: [u32; 2], n: u32) -> [u32; 2] {
        [w.next_multiple_of(n), h.next_multiple_of(n)]
    }
    /// Boxes side by side in one tile, `n` times larger: its size, and where
    /// each is in it. None when they are too many for the device. In few enough
    /// sizes that boxes that grow do not need a new tile every frame.
    pub fn sheet(d: &Device, parts: &[Part], n: u32) -> Option<([u32; 2], Vec<[u32; 2]>)> {
        let most = d.limits().max_texture_dimension_2d;
        let area: u64 = parts.iter().map(|[_, _, w, h]| *w as u64 * *h as u64 * (n * n) as u64).sum();
        let mut wide = parts.iter().map(|p| p[2] * n).max()?.max((area as f64 * 1.2).sqrt() as u32).min(most);
        // In rows, the tallest first.
        let mut order: Vec<usize> = (0..parts.len()).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(parts[i][3]));
        loop {
            let mut at = vec![[0; 2]; parts.len()];
            let (mut x, mut y, mut row, mut right) = (0, 0, 0, 0);
            for &i in &order {
                let [w, h] = [parts[i][2] * n, parts[i][3] * n];
                if x + w > wide {
                    (x, y, row) = (0, y + row, 0);
                }
                at[i] = [x, y];
                x += w;
                row = row.max(h);
                right = right.max(x);
            }
            let size = [right, y + row].map(|v: u32| v.next_multiple_of(256).min(most));
            if y + row <= most {
                return Some((size, at));
            }
            if wide == most {
                return None;
            }
            wide = (wide * 2).min(most);
        }
    }
    /// The most this device can draw a target of `size` at.
    pub fn most(d: &Device, [w, h]: [u32; 2], n: u32) -> u32 {
        n.min(d.limits().max_texture_dimension_2d / w.max(h).max(1)).max(1)
    }
    pub fn new(target: [u32; 2], n: u32, tile: Target) -> Self {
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
    /// Look at one part of the enlarged picture, shown at `at` in the tile.
    pub fn look(&self, pass: &mut RenderPass<'_>, [x, y, w, h]: Part, at: [u32; 2]) {
        let n = self.n;
        let [width, height] = self.target.map(|v| (v * n) as f32);
        let from = |at: u32, v: u32| at as f32 - (v * n) as f32;
        pass.set_viewport(from(at[0], x), from(at[1], y), width, height, 0., 1.);
        pass.set_scissor_rect(at[0], at[1], w * n, h * n);
    }
    /// Put parts, each from where it is in the tile, in their places in the
    /// target, after clearing all of that or leaving the rest as it is.
    pub fn put(
        &self,
        d: &Device,
        enc: &mut CommandEncoder,
        pipeline: &RenderPipeline,
        dst: &TextureView,
        parts: &[(Part, [u32; 2])],
        clear: bool,
    ) {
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
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        for &([x, y, w, h], at) in parts.iter().filter(|([_, _, w, h], _)| *w > 0 && *h > 0) {
            pass.set_scissor_rect(x, y, w, h);
            // Moved up by half its range, as it may be negative: a picture's
            // sides are well under that.
            let corner = |v: u32, at: u32| BIAS + v - at / self.n;
            let corner = corner(x, at[0]) | corner(y, at[1]) << 16;
            pass.draw(0..3, corner..corner + 1);
        }
    }
}

pub fn tile(d: &Device, [width, height]: [u32; 2], format: TextureFormat) -> Target {
    d.create_texture(&TextureDescriptor {
        label: Some("Iron tile"),
        size: Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format,
        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_SRC | TextureUsages::COPY_DST,
        view_formats: &[],
    })
    .into()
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
