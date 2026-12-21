
@group(0) @binding(0) var src: texture_2d<f32>;

struct VOut { @builtin(position) pos: vec4<f32> };

@vertex
fn vs(@builtin(vertex_index) i: u32) -> VOut {
    var p = array<vec2<f32>, 3>(vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0));
    var o: VOut;
    o.pos = vec4(p[i], 0.0, 1.0);
    return o;
}

fn encode(c: vec3<f32>) -> vec3<f32> {
    return select(c * 12.92, 1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, c > vec3(0.0031308));
}

@fragment
fn fs(in: VOut) -> @location(0) vec4<f32> {
    // Texel for pixel; the sRGB source decodes to linear on load.
    let c = textureLoad(src, vec2<i32>(in.pos.xy), 0);
    return vec4(encode(c.rgb) * c.a, c.a);
}

@group(0) @binding(1) var surround: texture_2d<f32>;
@group(0) @binding(2) var<uniform> rect: vec4<i32>;
@fragment
fn composite(in: VOut) -> @location(0) vec4<f32> {
    let pos = vec2<i32>(in.pos.xy);
    let fg = textureLoad(surround, pos, 0);
    if any(pos < rect.xy) || any(pos >= rect.zw) { return fg; }
    let c = textureLoad(src, pos - rect.xy, 0);
    return fg + (1.0 - fg.a) * vec4(encode(c.rgb), 1.0);
}

// Standalone views allocate exact targets up to the device budget.
@fragment
fn scaled(in: VOut) -> @location(0) vec4<f32> {
    let pos = vec2<i32>(in.pos.xy);
    let fg = textureLoad(surround, pos, 0);
    if any(pos < rect.xy) || any(pos >= rect.zw) { return fg; }
    let xy = (pos - rect.xy) * vec2i(textureDimensions(src)) / (rect.zw - rect.xy);
    let c = textureLoad(src, xy, 0);
    return fg + (1.0 - fg.a) * vec4(encode(c.rgb), 1.0);
}
