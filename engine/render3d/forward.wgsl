struct Light { axis_cone: vec4f, position_range: vec4f, color_power: vec4f }
struct Lighting {
    clip: mat4x4f, ground: vec4f, counts: vec4f, lights: array<Light,8>,
}
@group(3) @binding(0) var<uniform> page: Lighting;
@group(3) @binding(1) var depth: texture_depth_2d;
@group(3) @binding(2) var comparison: sampler_comparison;

struct Caster { @builtin(position) clip: vec4f, @location(0) section: f32 }
@vertex fn vs_shadow(@location(0) p: vec3f, @builtin(instance_index) id: u32) -> Caster {
    let m = poses[id];
    let local = vec4f(p, 1);
    let world = vec4f(dot(m.x,local), dot(m.y,local), dot(m.z,local), 1);
    return Caster(camera.clip * world, dot(materials[id].plane, local));
}
@fragment fn fs_shadow(v: Caster) {
    if v.section < 0. { discard; }
}
// Four bilinear depth comparisons. The floor can lie beyond the fitted
// far plane, where every caster on the ray is between it and the light.
fn shade(world: vec3f) -> f32 {
    let p = page.clip * vec4f(world, 1);
    if p.w <= 0. || p.z < 0. || any(abs(p.xy) >= vec2f(p.w)) { return 0.; }
    let uv = p.xy/p.w * vec2f(0.5,-0.5) + 0.5;
    let z = min(p.z/p.w, 1.);
    var light = 0.;
    for(var i=0u; i<4u; i++) {
        let offset = vec2f(f32(i&1u),f32(i>>1u)) - 0.5;
        light += textureSampleCompareLevel(depth, comparison, uv + offset / vec2f(textureDimensions(depth)), z);
    }
    return 1. - light * 0.25;
}
// The vector points towards the source. A sun has zero range.
fn incident(light: Light, world: vec3f) -> vec4f {
    let r = light.position_range.w;
    if r == 0. { return vec4f(light.axis_cone.xyz, 1); }
    let d = light.position_range.xyz - world;
    let l = direction(d);
    let d2 = dot(d,d);
    let falloff = max(0., 1. - pow(d2/(r*r),2.));
    let cone = light.axis_cone.w;
    let spot = select(1.,smoothstep(cone, mix(cone,1.,0.2),dot(l,light.axis_cone.xyz)),cone>0.);
    return vec4f(l, spot*falloff*falloff/max(d2,0.01));
}
struct Floor { @builtin(position) clip: vec4f, @location(0) world: vec3f }
@vertex fn vs_ground(@builtin(vertex_index) id: u32) -> Floor {
    let corner = array(0u,1u,2u,2u,1u,3u)[id];
    let xz = vec2f(f32(corner&1u),f32(corner>>1u))*2.-1.;
    let world = page.ground.xyz + vec3f(xz.x,0,xz.y)*page.ground.w;
    return Floor(camera.clip * vec4f(world,1), world);
}
@fragment fn fs_ground(v: Floor) -> @location(0) vec4f {
    let light = page.lights[u32(page.counts.y)-1u];
    let l = incident(light, v.world);
    if l.y <= 0. || camera.eye.y < page.ground.y { discard; }
    return vec4f(0,0,0,0.14 * shade(v.world) * min(1., l.w*light.color_power.w/0.47));
}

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
    var diffuse = vec3f(0.55 * mix(0.25, 1., 0.5 + 0.5*n.y));
    var specular = vec3f(0.);
    let nv = max(dot(n,eye),0.001);
    for(var i=0u; i<u32(page.counts.x); i++) {
        let light = page.lights[i];
        let ray = incident(light,v.world);
        let l = ray.xyz;
        let h = direction(l+eye);
        let nl = max(dot(n,l),0.);
        let nh = max(dot(n,h),0.);
        let denom = nh*nh*(a2-1.)+1.;
        let dist = a2 / (denom*denom);
        let fresnel = f0 + (1.-f0)*pow(max(1.-dot(h,eye),0.),5.);
        let vis = 0.5 / max(nl*sqrt(nv*nv*(1.-a2)+a2)+nv*sqrt(nl*nl*(1.-a2)+a2),0.0001);
        var weight = nl * ray.w * light.color_power.rgb * light.color_power.w;
        if i+1u == u32(page.counts.y) && nl > 0. { weight *= 1. - shade(v.world); }
        diffuse += weight;
        specular += dist * vis * fresnel * weight;
    }
    // A highlight replaces the diffuse colour. Limit its peak as a unit
    // so a bright reflection on metal keeps its hue.
    let peak = max(specular.r, max(specular.g, specular.b));
    let lit = base * (1. - metal) * diffuse;
    return vec4f(lit * (1. - min(peak, 1.)) + specular / max(1., peak), obj.color.a * v.tint.a);
}
