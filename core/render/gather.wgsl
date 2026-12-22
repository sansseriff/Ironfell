// Average each N by N block of an enlarged tile into one pixel of the target.
override N: u32 = 2u;
@group(0) @binding(0) var tile: texture_2d<f32>;
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
 return vec4f(f32((i << 1u) & 2u) * 2. - 1., f32(i & 2u) * 2. - 1., 0., 1.);
}
@fragment fn fs(@builtin(position) at: vec4f) -> @location(0) vec4f {
 let corner = vec2u(at.xy) % (textureDimensions(tile) / N) * N;
 var sum = vec4f(0);
 for (var y = 0u; y < N; y++) {
  for (var x = 0u; x < N; x++) { sum += textureLoad(tile, corner + vec2u(x, y), 0); }
 }
 return sum / f32(N * N);
}
