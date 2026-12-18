@group(0) @binding(0) var<storage, read> points: array<vec2f>;
struct Output {
    @builtin(position) position: vec4f,
    @location(0) color: vec4f,
}
@vertex fn vs(@builtin(vertex_index) vertex: u32,
              @builtin(instance_index) object: u32,
              @location(0) pose: vec4f, @location(1) color: vec4f) -> Output {
    let p = points[object * STRIDE + vertex];
    let xy = pose.xy + p.x * pose.zw + p.y * vec2f(-pose.w, pose.z);
    let clip = xy / vec2f(WIDTH, HEIGHT) * vec2f(2,-2) + vec2f(-1,1);
    return Output(vec4f(clip, 0, 1), color);
}
@fragment fn fs(in: Output) -> @location(0) vec4f { return in.color; }
