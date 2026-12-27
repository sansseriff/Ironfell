// Average each N by N block of an enlarged tile into one pixel of the target.
override N: u32 = 2u;
@group(0) @binding(0) var tile: texture_2d<f32>;
struct V { @builtin(position) at: vec4f, @location(0) @interpolate(flat) corner: vec2u }
// The instance number says where the tile's corner is in the target, or would
// be: a box beside others in the tile puts it before the target, so what it
// says is higher by BIAS.
const BIAS = 0x7fffu;
@vertex fn vs(@builtin(vertex_index) i: u32, @builtin(instance_index) corner: u32) -> V {
 let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u)) * 2. - 1.;
 return V(vec4f(p, 0., 1.), vec2u(corner & 0xffffu, corner >> 16u));
}
@fragment fn fs(v: V) -> @location(0) vec4f {
 let first = (vec2u(v.at.xy) + BIAS - v.corner) * N;
 var sum = vec4f(0);
 for (var y = 0u; y < N; y++) {
  for (var x = 0u; x < N; x++) { sum += textureLoad(tile, first + vec2u(x, y), 0); }
 }
 return sum / f32(N * N);
}
