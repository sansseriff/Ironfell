import bevy_pbr::render::view_transformations::position_world_to_clip;

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var<storage, read> transforms: array<mat4x4<f32>>;

struct TileVertex {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
}

@vertex
fn vertex(@location(0) point: vec3<f32>, @location(2) slot: vec2<f32>, @location(5) color: vec4<f32>) -> TileVertex {
    let world = transforms[u32(slot.x)] * vec4(point, 1.);
    return TileVertex(position_world_to_clip(world.xyz), color);
}

@fragment
fn fragment(in: TileVertex) -> @location(0) vec4<f32> {
    return in.color;
}
