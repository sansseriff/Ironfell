@group(0) @binding(0) var img: texture_2d<f32>;
@group(0) @binding(1) var smp: sampler;
struct V {
 @builtin(position) pos:vec4f,
 @location(0) rgba:vec4f,
 @location(1) uv:vec2f,
 @location(2) @interpolate(flat) paint:vec4f,
 @location(3) @interpolate(flat) params:vec4f,
}
@vertex fn vs(@location(0) point:vec4f,@location(1) color:vec4f,
 @location(2) axes:vec4f,@location(3) scale:vec2f,@location(4) paint:vec4f,
 @location(5) p:vec4f,@location(6) tex:vec4f, @location(7) origin:vec2f)->V {
 let pos=axes.xy*point.x+axes.zw*point.y+origin;
 let uv=select(point.zw,(p.xy*point.z+p.zw*point.w+tex.xy)*tex.zw,paint.x==1.);
 return V(vec4f(pos*scale+vec2f(-1,1),0,1),color,uv,paint,p);
}
fn sample_at(uv:vec2f)->vec4f{return textureSampleLevel(img,smp,uv,0.);}
@fragment fn fs(v:V)->@location(0) vec4f {
 let k=v.paint.x;
 if k==0. {return v.rgba;}
 if k==1. {return sample_at(v.uv);}
 if k==5. {return sample_at(v.uv)*v.paint.y;}
 let p=v.params;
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
 return sample_at(vec2f((clamp(t,0.,1.)*1023.+0.5)/1024.,0.5));
}
