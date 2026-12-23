struct Pose { x: vec4f, y: vec4f, z: vec4f }
struct Material { plane: vec4f, color: vec4f, finish: vec4f }
struct Camera {
    clip: mat4x4f,
    eye: vec4f,
}
@group(0) @binding(0) var<uniform> camera: Camera;
@group(2) @binding(0) var<storage,read> poses: array<Pose>;
@group(2) @binding(1) var<storage,read> materials: array<Material>;
@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var smooth_edge: sampler;
// An image plane: unlit, with its texture place in the vertex normal.
fn pictured(obj: Material) -> bool { return obj.finish.z > 1.1 && obj.finish.z < 1.5; }
struct Vertex {
    @builtin(position) clip: vec4f,
    @location(0) world: vec3f,
    @location(1) normal: vec3f,
    @location(3) tint: vec4f,
    @location(4) section: f32,
    @location(2) @interpolate(flat) id: u32,
}
@vertex fn vs(@location(0) p: vec3f, @location(1) n: vec3f, @location(2) tint: vec4f, @builtin(instance_index) id: u32) -> Vertex {
    return transform_vertex(p, n, tint, id);
}
// The scale fixture packs its indexed 33 by 17 vertex grids in tile order.
@vertex fn vs_tiles(@location(0) p: vec3f, @location(1) n: vec3f, @location(2) tint: vec4f, @builtin(vertex_index) vertex: u32) -> Vertex {
    return transform_vertex(p, n, tint, vertex / 561u);
}
fn transform_vertex(p: vec3f, n: vec3f, tint: vec4f, id: u32) -> Vertex {
    let m = poses[id];
    let obj = materials[id];
    let local = vec4f(p, 1);
    let world = vec4f(dot(m.x,local), dot(m.y,local), dot(m.z,local), 1);
    // Rows of the cofactor matrix. Divide by the signed determinant
    // before interpolating normals (including mirrored, uneven scales).
    let a = cross(m.y.xyz, m.z.xyz);
    let b = cross(m.z.xyz, m.x.xyz);
    let c = cross(m.x.xyz, m.y.xyz);
    let normal = vec3f(dot(a,n), dot(b,n), dot(c,n)) / dot(m.x.xyz,a);
    return Vertex(camera.clip * world, world.xyz, select(normal,n,pictured(obj)), tint, dot(obj.plane,local), id);
}
// Degenerate faces or opposite view/light vectors
// must not inject NaNs into the accumulated colour.
fn direction(v: vec3f) -> vec3f {
    return v * inverseSqrt(max(dot(v, v), 1e-20));
}
@fragment fn fs(v: Vertex, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    // Outside any branch, where the sampler can tell how fast it moves.
    let texel = textureSample(picture, smooth_edge, v.normal.xy);
    let obj = materials[v.id];
    if v.section < 0. { discard; }
    if pictured(obj) {
        // Shared with 2D pages: display values times alpha. This target is linear.
        let c = texel.rgb / max(texel.a, 1e-4);
        let linear = select(pow((c + 0.055) / 1.055, vec3f(2.4)), c / 12.92, c <= vec3f(0.04045));
        return vec4f(linear, texel.a * obj.color.a);
    }
    let base = obj.color.rgb * v.tint.rgb;
    if obj.finish.z > 0.5 { return obj.color * v.tint; }
    let n = direction(select(-v.normal,v.normal,front));
    let eye = direction(camera.eye.xyz - v.world);
    let metal = obj.finish.y;
    let rough = max(0.09,obj.finish.x);
    let a2 = rough * rough * rough * rough;
    let f0 = mix(vec3f(0.16 * obj.finish.w * obj.finish.w),base,metal);
    // Page-space directions. Strengths include the Lambert 1/pi factor.
    // Ground reflects a quarter of the sky. Facing the key receives 0.979
    // diffuse white, with a little room left for the highlight.
    let lights = array(vec4f(-0.36, 0.8, 0.48, 0.47), vec4f(normalize(vec3f(2,1,-2)), 0.15));
    var diffuse = 0.55 * mix(0.25, 1., 0.5 + 0.5*n.y);
    var specular = vec3f(0.);
    let nv = max(dot(n,eye),0.001);
    for(var i=0u; i<2u; i++) {
        let l = lights[i].xyz;
        let h = direction(l+eye);
        let nl = max(dot(n,l),0.);
        let nh = max(dot(n,h),0.);
        let denom = nh*nh*(a2-1.)+1.;
        let dist = a2 / (denom*denom);
        let fresnel = f0 + (1.-f0)*pow(max(1.-dot(h,eye),0.),5.);
        let vis = 0.5 / max(nl*sqrt(nv*nv*(1.-a2)+a2)+nv*sqrt(nl*nl*(1.-a2)+a2),0.0001);
        let weight = nl * lights[i].w;
        diffuse += weight;
        specular += dist * vis * fresnel * weight;
    }
    // A highlight replaces the diffuse colour. Limit its peak as a unit
    // so a bright reflection on metal keeps its hue.
    let peak = max(specular.r, max(specular.g, specular.b));
    let lit = base * (1. - metal) * diffuse;
    return vec4f(lit * (1. - min(peak, 1.)) + specular / max(1., peak), obj.color.a * v.tint.a);
}
