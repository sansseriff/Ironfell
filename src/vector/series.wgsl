// A screen-space capsule per edge. Max coverage joins round strokes without
// accumulating the alpha of overlapping segments of the same stroke.
struct View {
    matrix: vec4f,
    offset_size: vec4f,
    color: vec4f,
    stroke: vec4f,
}
@group(0) @binding(0) var<uniform> view: View;
struct Segment {
    @builtin(position) position: vec4f,
    @location(0) @interpolate(flat) a: vec2f,
    @location(1) @interpolate(flat) b: vec2f,
}
@vertex fn vs(@builtin(vertex_index) i: u32, @location(0) edge: vec4f) -> Segment {
    let m = mat2x2f(view.matrix.xy, view.matrix.zw);
    let a = m * edge.xy + view.offset_size.xy;
    let b = m * edge.zw + view.offset_size.xy;
    let corners = array(vec2f(0,0),vec2f(0,1),vec2f(1,0),vec2f(1,0),vec2f(0,1),vec2f(1,1));
    let delta = b-a;
    let axis = select(vec2f(1,0), delta/max(length(delta),1e-8), length(delta)>1e-8);
    let pad = view.stroke.x + 0.5;
    let uv = corners[i];
    let p = mix(a,b,uv.x) + mat2x2f(axis,vec2f(-axis.y,axis.x)) * ((uv*2.-1.)*pad);
    return Segment(vec4f(p/view.offset_size.zw * vec2f(2,-2) + vec2f(-1,1),0,1),a,b);
}
@fragment fn fs(s: Segment) -> @location(0) vec4f {
    let d = s.b-s.a;
    let p = s.position.xy-s.a;
    let dist = length(p-d*clamp(dot(p,d)/max(dot(d,d),1e-12),0.,1.));
    let coverage = clamp(view.stroke.x+0.5-dist,0.,min(1.,2.*view.stroke.x));
    return vec4f(view.color.rgb,1.) * (view.color.a*coverage);
}
