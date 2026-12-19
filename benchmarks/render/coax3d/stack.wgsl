@group(0) @binding(0) var<uniform> clip: mat4x4f;
struct Vertex { @builtin(position) position: vec4f, @location(0) color: vec3f }
@vertex fn vs(@location(0) p:vec3f, @location(1) c:vec3f)->Vertex {
  return Vertex(clip*vec4f(p,1.), c);
}
@fragment fn fs(v:Vertex)->@location(0) vec4f {
  return vec4f(1.055*pow(v.color,vec3f(1./2.4))-.055,1.);
}
