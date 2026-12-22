@group(0) @binding(0) var<storage,read> xy:array<vec2f>;
@group(0) @binding(1) var<uniform> dx:vec4f;
struct Segment {
    @builtin(position) pos:vec4f,
    @location(0) @interpolate(flat) a:vec2f,
    @location(1) @interpolate(flat) b:vec2f,
    @location(2) @interpolate(flat) channel:u32,
}
@vertex fn vs(@builtin(vertex_index) v:u32,@builtin(instance_index) i:u32)->Segment {
    let c=i/16384u;
    let a=xy[i]+vec2f(dx[c],0.);
    let b=xy[i+1u]+vec2f(dx[c],0.);
    let corners=array(vec2f(0,0),vec2f(0,1),vec2f(1,0),vec2f(1,0),vec2f(0,1),vec2f(1,1));
    let p=mix(min(a,b)-1.5,max(a,b)+1.5,corners[v]);
    return Segment(vec4f(p/vec2f(480.,-96.)+vec2f(-1.,1.),0.,1.),a,b,c);
}
@fragment fn fs(s:Segment)->@location(0) vec4f {
    let d=s.b-s.a;
    let p=s.pos.xy-s.a;
    let r=p-d*clamp(dot(p,d)/max(dot(d,d),1e-12),0.,1.);
    var result=vec4f(0.);
    result[s.channel]=clamp(1.25-length(r),0.,1.);
    return result;
}
