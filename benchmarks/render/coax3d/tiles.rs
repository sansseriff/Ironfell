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
    merged: bool,
    phase: bool,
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

pub fn install(app: &mut App, backend: &str) {
    let merged = backend == "bevy-merged";
    let phase = backend == "bevy-phase";
    app.insert_resource(Builder {
        phase,
        merged,
        ..default()
    });
    if merged {
        return;
    }
    app.add_systems(Update, update);
    if phase {
        super::phase::install(app);
        return;
    }
    let source = include_str!("tiles.wesl");
    let shader = match backend {
        "bevy-packed" => source.to_owned(),
        "bevy-single" => source.replace("transforms[u32(slot.x)]", "transforms[0]"),
        _ => panic!("unknown tile mode"),
    };
    app.world_mut()
        .resource_mut::<Assets<Shader>>()
        .insert(SHADER.id(), Shader::from_wesl(shader, file!()))
        .unwrap();
    app.add_plugins(MaterialPlugin::<Tiles>::default());
}
pub fn finish(app: &mut App) {
    let world = app.world_mut();
    let b = world.remove_resource::<Builder>().unwrap();
    let mesh = |positions: Vec<[f32; 3]>, colors: Vec<[f32; 4]>, slots: Vec<[f32; 2]>, indices| {
        Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, slots)
            .with_inserted_indices(bevy::mesh::Indices::U32(indices))
    };
    if b.merged {
        let n = b.positions.len();
        let mesh = mesh(b.positions, b.colors, b.slots, b.indices)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 0., 1.]; n]);
        let h = world.resource_mut::<Assets<Mesh>>().add(mesh);
        let mat = world.resource::<super::Shared>().0.clone();
        world.spawn((Mesh3d(h), MeshMaterial3d(mat), super::Rank(0)));
        return;
    }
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
    if b.phase {
        world.insert_resource(Batch {
            buffer: buffer.clone(),
            matrices,
        });
        super::phase::upload(app, b.positions, b.colors, b.slots, b.indices, buffer);
        return;
    }
    let mesh = mesh(b.positions, b.colors, b.slots, b.indices);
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
