// Opt-in unlit tile batch. Slot IDs are independent of Bevy's mesh allocator.
use super::Pose;
use bevy::{
    asset::uuid_handle,
    prelude::*,
    reflect::TypePath,
    render::{
        render_resource::{AsBindGroup, Buffer, BufferDescriptor, BufferUsages},
        renderer::{RenderDevice, RenderQueue},
    },
    shader::ShaderRef,
};

const SHADER: Handle<Shader> = uuid_handle!("ca631103-c740-4756-93fa-f2a013073715");

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
struct Tiles {
    #[storage(0, read_only, buffer, visibility(vertex))]
    matrices: Buffer,
}

impl Material for Tiles {
    fn vertex_shader() -> ShaderRef {
        ShaderRef::Handle(SHADER)
    }
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Handle(SHADER)
    }
}

#[derive(Resource, Default)]
pub struct Builder {
    positions: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    slots: Vec<[f32; 2]>,
    indices: Vec<u32>,
    count: usize,
}
impl Builder {
    pub fn add(&mut self, v: &[f32], indices: &[u32], rank: usize) {
        assert_eq!(rank, self.count);
        self.count += 1;
        let offset = self.positions.len() as u32;
        self.indices.extend(indices.iter().map(|i| i + offset));
        for p in v.chunks_exact(6) {
            self.positions.push([p[0], p[1], p[2]]);
            self.colors.push([p[3], p[4], p[5], 1.]);
            self.slots.push([rank as f32, 0.]);
        }
    }
}

#[derive(Resource)]
struct Batch {
    buffer: Buffer,
    matrices: Vec<[f32; 16]>,
}

// The benchmark supplies an already ordered dirty range. Upload only that range.
fn update(pose: Res<Pose>, mut batch: ResMut<Batch>, queue: Res<RenderQueue>) {
    if pose.1 == 0 {
        return;
    }
    let matrix = Mat4::from_quat(pose.0).to_cols_array();
    let batch = &mut *batch;
    let changed = &mut batch.matrices[..pose.1];
    if changed.iter().all(|m| *m == matrix) {
        return;
    }
    changed.fill(matrix);
    queue.write_buffer(&batch.buffer, 0, bytemuck::cast_slice(changed));
}

pub fn install(app: &mut App) {
    app.world_mut()
        .resource_mut::<Assets<Shader>>()
        .insert(
            SHADER.id(),
            Shader::from_wesl(include_str!("tiles.wesl"), file!()),
        )
        .unwrap();
    app.add_plugins(MaterialPlugin::<Tiles>::default())
        .init_resource::<Builder>()
        .add_systems(Update, update);
}
pub fn finish(world: &mut World) {
    let b = world.remove_resource::<Builder>().unwrap();
    let mesh = Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, b.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, b.colors)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, b.slots)
        .with_inserted_indices(bevy::mesh::Indices::U32(b.indices));
    let matrices = vec![Mat4::IDENTITY.to_cols_array(); b.count];
    let buffer = world
        .resource::<RenderDevice>()
        .create_buffer(&BufferDescriptor {
            label: Some("Tile transforms"),
            size: 64 * b.count as u64,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
    world
        .resource::<RenderQueue>()
        .write_buffer(&buffer, 0, bytemuck::cast_slice(&matrices));
    let material = world.resource_mut::<Assets<Tiles>>().add(Tiles {
        matrices: buffer.clone(),
    });
    let mesh = world.resource_mut::<Assets<Mesh>>().add(mesh);
    world.insert_resource(Batch { buffer, matrices });
    // The fixture always shows the entire grid. Static mesh bounds don't follow shader transforms.
    world.spawn((
        Mesh3d(mesh),
        MeshMaterial3d(material),
        bevy::camera::visibility::NoFrustumCulling,
    ));
}
