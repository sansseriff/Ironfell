// Single-view, single-sample opaque tiles. A standalone Core3d pass avoids
// mesh extraction, per-material queueing and the standard mesh allocator.
use bevy::{
    core_pipeline::{Core3dSystems, core_3d::main_opaque_pass_3d, schedule::Core3d},
    prelude::*,
    render::{
        RenderApp,
        render_resource::{BindGroup, Buffer, RenderPipeline},
        renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery},
        view::{ExtractedView, ViewDepthStencilTexture, ViewTarget},
    },
};
use wgpu::*;

#[derive(Resource)]
struct Tiles {
    vertices: Buffer,
    indices: Buffer,
    count: u32,
    matrices: Buffer,
    camera: Buffer,
}

pub fn install(app: &mut App) {
    app.sub_app_mut(RenderApp).add_systems(
        Core3d,
        draw.after(main_opaque_pass_3d)
            .in_set(Core3dSystems::MainPass),
    );
}
pub fn upload(
    app: &mut App,
    positions: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    slots: Vec<[f32; 2]>,
    indices: Vec<u32>,
    matrices: Buffer,
) {
    let d = app.world().resource::<RenderDevice>();
    let vertices: Vec<[f32; 8]> = positions
        .iter()
        .zip(colors)
        .zip(slots)
        .map(|((p, c), s)| [p[0], p[1], p[2], s[0], c[0], c[1], c[2], c[3]])
        .collect();
    let data = Tiles {
        vertices: d.create_buffer_with_data(&util::BufferInitDescriptor {
            label: None,
            usage: BufferUsages::VERTEX,
            contents: bytemuck::cast_slice(&vertices),
        }),
        indices: d.create_buffer_with_data(&util::BufferInitDescriptor {
            label: None,
            usage: BufferUsages::INDEX,
            contents: bytemuck::cast_slice(&indices),
        }),
        count: indices.len() as u32,
        matrices,
        camera: d.create_buffer(&BufferDescriptor {
            label: None,
            size: 64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }),
    };
    app.sub_app_mut(RenderApp).insert_resource(data);
}
fn draw(
    view: ViewQuery<(&ExtractedView, &ViewTarget, &ViewDepthStencilTexture)>,
    mut ctx: RenderContext,
    d: Res<RenderDevice>,
    q: Res<RenderQueue>,
    tiles: Res<Tiles>,
    mut cache: Local<Option<(RenderPipeline, BindGroup)>>,
) {
    let (camera, target, depth) = view.into_inner();
    let (pipeline, group) = cache.get_or_insert_with(|| {
        let device = d.wgpu_device();
        let shader = device.create_shader_module(ShaderModuleDescriptor {
            label: None,
            source: ShaderSource::Wgsl(
                r#"
 @group(0) @binding(0) var<uniform> clip: mat4x4<f32>;
 @group(0) @binding(1) var<storage,read> models: array<mat4x4<f32>>;
 struct V { @builtin(position) p:vec4f, @location(0) c:vec4f }
 @vertex fn vs(@location(0) v:vec4f,@location(1) color:vec4f)->V {
 return V(clip*(models[u32(v.w)]*vec4f(v.xyz,1)),color);
 }
 @fragment fn fs(v:V)->@location(0) vec4f {return v.c;}
 "#
                .into(),
            ),
        });
        let pipe = d.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("packed tiles"),
            layout: None,
            vertex: VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: default(),
                buffers: &[Some(VertexBufferLayout {
                    array_stride: 32,
                    step_mode: VertexStepMode::Vertex,
                    attributes: &vertex_attr_array![0=>Float32x4,1=>Float32x4],
                })],
            },
            primitive: PrimitiveState {
                cull_mode: Some(Face::Back),
                ..default()
            },
            depth_stencil: Some(DepthStencilState {
                format: TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(CompareFunction::GreaterEqual),
                stencil: default(),
                bias: default(),
            }),
            multisample: default(),
            fragment: Some(FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: default(),
                targets: &[Some(target.main_texture_format().into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let group = device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipe.get_bind_group_layout(0),
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: tiles.camera.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: tiles.matrices.as_entire_binding(),
                },
            ],
        });
        (pipe, group.into())
    });
    let clip = camera
        .clip_from_world
        .unwrap_or_else(|| camera.clip_from_view * camera.world_from_view.to_matrix().inverse());
    q.write_buffer(
        &tiles.camera,
        0,
        bytemuck::cast_slice(&clip.to_cols_array()),
    );
    let mut pass = ctx
        .command_encoder()
        .begin_render_pass(&RenderPassDescriptor {
            label: Some("Iron tiles"),
            color_attachments: &[Some(target.get_color_attachment())],
            depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Store)),
            ..default()
        });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, Some(&**group), &[]);
    pass.set_vertex_buffer(0, (*tiles.vertices).slice(..));
    pass.set_index_buffer((*tiles.indices).slice(..), IndexFormat::Uint32);
    pass.draw_indexed(0..tiles.count, 0, 0..1);
}
