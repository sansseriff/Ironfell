@group(0) @binding(0) var img: texture_2d<f32>;
@group(0) @binding(1) var smp: sampler;
@group(0) @binding(2) var backdrop: texture_2d<f32>;
struct V {
 @builtin(position) pos:vec4f,
 @location(0) rgba:vec4f,
 @location(1) uv:vec2f,
 @location(2) @interpolate(flat) paint:vec4f,
 @location(3) @interpolate(flat) params:vec4f,
}
struct Vertex {
 @location(0) point:vec4f, @location(1) color:vec4f,
 @location(2) axes:vec4f, @location(3) scale:vec2f, @location(4) paint:vec4f,
 @location(5) p:vec4f, @location(6) tex:vec4f, @location(7) origin:vec2f,
}
// A frame moves everything drawn in it: the page, or one moving group.
struct Frame { axes:vec4f, origin:vec2f }
const STILL=Frame(vec4f(1,0,0,1),vec2f(0));
fn turn(f:Frame, p:vec2f)->vec2f {return f.axes.xy*p.x+f.axes.zw*p.y;}
fn place(v:Vertex, f:Frame)->V {
 let pos=turn(f,v.axes.xy*v.point.x+v.axes.zw*v.point.y)+(turn(f,v.origin)+f.origin);
 let uv=select(v.point.zw,(v.p.xy*v.point.z+v.p.zw*v.point.w+v.tex.xy)*v.tex.zw,v.paint.x==1.);
 return V(vec4f(pos*v.scale+vec2f(-1,1),0,1),v.color,uv,v.paint,v.p);
}
@vertex fn vs(v:Vertex)->V {return place(v,STILL);}
@vertex fn vs_pan(v:Vertex,@location(8) axes:vec4f,@location(9) origin:vec2f)->V {return place(v,Frame(axes,origin));}

// Slot 2 supplies local XY per instance. Slot 3 is the frame.
struct Marker {
 @location(0) point:vec4f, @location(2) axes:vec4f,
 @location(3) scale:vec2f, @location(5) rgba:vec4f, @location(6) origin:vec4f,
 @location(7) center:vec2f,
}
fn marker(v:Marker, f:Frame)->V {
 let local=v.point.xy+v.center;
 let pos=turn(f,v.axes.xy*local.x+v.axes.zw*local.y)+(turn(f,v.origin.xy)+f.origin);
 return V(vec4f(pos*v.scale+vec2f(-1,1),0,1),v.rgba,vec2f(0),vec4f(0),vec4f(0));
}
@vertex fn vs_points(v:Marker)->V {return marker(v,STILL);}
@vertex fn vs_points_pan(v:Marker,@location(8) axes:vec4f,@location(9) origin:vec2f)->V {return marker(v,Frame(axes,origin));}
fn sample_at(uv:vec2f)->vec4f{return textureSampleLevel(img,smp,uv,0.);}
// W3C soft-light operates on straight channels. The overlap and
// non-overlapping portions are then combined in premultiplied space.
fn soft_light(src: vec4f, dst: vec4f) -> vec4f {
 let s=src.rgb/max(src.a,1e-6);
 let b=dst.rgb/max(dst.a,1e-6);
 let d=select(sqrt(b),((16.*b-12.)*b+4.)*b,b<=vec3f(0.25));
 let mix_rgb=select(b+(2.*s-1.)*(d-b), b-(1.-2.*s)*b*(1.-b), s<=vec3f(0.5));
 let overlap=src.a*dst.a;
 return vec4f(src.rgb*(1.-dst.a)+dst.rgb*(1.-src.a)+overlap*mix_rgb,src.a+dst.a-overlap);
}
@fragment fn fs(v:V)->@location(0) vec4f { return fs_color(v); }
fn fs_color(v:V)->vec4f {
 let k=v.paint.x;
 if k==0. {return v.rgba;}
 if k==1. {return sample_at(v.uv);}
 let p=v.params;
 if k==5. {
   // Fades sharing a sheet read their own already resolved pixels, even
   // where the next cell touches this one.
   if p.z>0. {
     let pixel=clamp(floor(v.uv*p.zw),vec2f(0),p.zw-1.);
     return textureLoad(img,vec2i(p.xy+pixel),0)*v.paint.y;
   }
   return sample_at(v.uv)*v.paint.y;
 }
 if k>=9. {
   let src=sample_at(v.uv);
   let dst=textureSampleLevel(backdrop,smp,v.uv,0.);
   if k==9. {return src*dst.a;}
   return soft_light(src,dst);
 }
 if k>=6. {
   let pixel=1./vec2f(textureDimensions(img));
   let uv=v.uv-v.paint.zw*pixel;
   let axis=select(vec2f(0,1),vec2f(1,0),k==6.)*pixel;
   let sigma=max(v.paint.y,0.01);
   let step=max(1.,sigma*0.25);
   let count=i32(ceil(3.*sigma/step));
   var sum=vec4f(0);
   var weight=0.;
   for(var i= -count;i<=count;i++){
     let x=f32(i)*step;
     let w=exp(-0.5*x*x/(sigma*sigma));
     let loc=uv+axis*x;
     if all(loc>=vec2f(0)) && all(loc<=vec2f(1)){sum+=sample_at(loc)*w;}
     weight+=w;
   }
   return select(sum,p*sum.a,k==8.)/weight;
 }
 let delta=v.uv-p.xy;
 let axis=p.zw-p.xy;
 var t=dot(delta,axis)/max(dot(axis,axis),1e-15);
 if k==3. {
   let r=v.paint.z;
   let dr=v.paint.w-r;
   let a=dot(axis,axis)-dr*dr;
   let b=dot(delta,axis)+r*dr;
   let c=dot(delta,delta)-r*r;
   t=select((b-sign(dr)*sqrt(max(0.,b*b-a*c)))/a,c/(2.*b),abs(a)<1e-8);
 }
 if k==4. {t=(atan2(delta.y,delta.x)-p.z)/(p.w-p.z);}
 if v.paint.y==1. {t=fract(t);}
 if v.paint.y==2. {t=1.-abs(2.*fract(t*0.5)-1.);}
 let width=f32(textureDimensions(img).x);
 return sample_at(vec2f((clamp(t,0.,1.)*(width-1.)+0.5)/width,0.5));
}

struct Fades {
 @location(0) a:vec4f, @location(1) b:vec4f,
 @location(2) c:vec4f, @location(3) d:vec4f,
}
@fragment fn fs_fades(v:V)->Fades {
 var out:Fades;
 let color=fs_color(v);
 switch u32(v.paint.y) {
  case 0u: {out.a=color;}
  case 1u: {out.b=color;}
  case 2u: {out.c=color;}
  default: {out.d=color;}
 }
 return out;
}
