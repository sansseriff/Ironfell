import bevy_pbr::render::view_transformations::position_world_to_clip;
@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var<storage, read> records: array<vec4<f32>>;
struct Vertex {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
}
@vertex
fn vertex(@location(0) point:vec3<f32>, @location(2) slot:vec2<f32>) -> Vertex {
    let item = records[u32(slot.x)];
    return Vertex(position_world_to_clip(point + vec3(item.x, 0., 0.)), vec4(item.yzw, 1.));
}
@fragment
fn fragment(in:Vertex) -> @location(0) vec4<f32> {return in.color;}
