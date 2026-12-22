// Standalone browser control. The 36 vertices use a fixed table of corner IDs.
@group(0) @binding(0) var<uniform> angle: f32;
struct Out {
    @builtin(position) pos: vec4f,
    @location(0) point: vec3f,
}
@vertex fn vs(@builtin(vertex_index) vertex: u32) -> Out {
    let i = array(0,1,3,0,3,2, 4,6,7,4,7,5, 0,4,5,0,5,1,
                  2,3,7,2,7,6, 0,2,6,0,6,4, 1,5,7,1,7,3)[vertex];
    let v = vec3f(f32(i&1),f32((i>>1u)&1),f32((i>>2u)&1))*2.-1.;
    let c = cos(angle);
    let s = sin(angle);
    let q = vec3f(c*v.x+s*v.z,v.y,c*v.z-s*v.x);
    let p = vec3f(q.x,0.8*q.y-0.6*q.z,0.6*q.y+0.8*q.z);
    let w = 5.0-p.z;
    return Out(vec4f(p.x*1.25,p.y*2.,w-1.,w),p);
}
@fragment fn fs(in: Out) -> @location(0) vec4f {
    let n = normalize(cross(dpdx(in.point),dpdy(in.point)));
    let light = abs(dot(n, normalize(vec3f(0.4,0.7,1.))));
    return vec4f(vec3f(0.2,0.55,0.9)*(0.2+light),1.);
}
