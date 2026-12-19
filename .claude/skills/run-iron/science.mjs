// Standalone WebGPU controls. No Iron app, chart layout or presentation.
import { chromium } from "playwright-core";
const browser = await chromium.launch({
  executablePath: process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  args: ["--use-angle=metal", "--enable-gpu", "--ignore-gpu-blocklist"],
});
try {
  const page = await browser.newPage();
  await page.route("http://localhost/", r => r.fulfill({contentType:"text/html", body:"<title>GPU control</title>"}));
  await page.goto("http://localhost/");
  const results = await page.evaluate(async () => {
    const adapter = await navigator.gpu.requestAdapter();
    const device = await adapter.requestDevice();
    device.pushErrorScope("validation");
    const {queue} = device;
    const width = 2048, height = 1536;
    const output = device.createTexture({size:[width,height],format:"rgba8unorm",
      usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.COPY_SRC});
    const view = output.createView();
    const tex = device.createTexture({size:[width,width],format:"r8unorm",
      usage: GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST});
    const field = Uint8Array.from({length:width**2}, (_,i) => (i%width + Math.floor(i/width))/8);
    queue.writeTexture({texture:tex},field,{bytesPerRow:width},[width,width]);
    const params = device.createBuffer({size:16,usage:GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST});
    const module = device.createShaderModule({code:`
      @group(0) @binding(0) var<uniform> p: vec4f;
      @group(0) @binding(1) var field: texture_2d<f32>;
      struct Out { @builtin(position) pos: vec4f, @location(0) ends: vec4f }
      @vertex fn vs(@builtin(vertex_index) i: u32, @location(0) ends: vec4f) -> Out {
        let q = array(vec2f(0,0),vec2f(1,0),vec2f(0,1),vec2f(1,1))[i];
        let e = ends + p.xyxy;
        let b = mix(min(e.xy,e.zw)-2., max(e.xy,e.zw)+2., q);
        return Out(vec4f(b / vec2f(1024,-768) + vec2f(-1,1),0,1),e);
      }
      @fragment fn fs(in: Out) -> @location(0) vec4f {
        if p.w > 0. {
          let s = textureLoad(field,vec2i(in.pos.xy * vec2f(1,4./3.)),0).r;
          return vec4f(s,p.z*s,1.-s,1.);
        }
        let v = in.ends.zw-in.ends.xy;
        let u = in.pos.xy-in.ends.xy;
        let t = clamp(dot(u,v)/max(dot(v,v),1e-8),0.,1.);
        return vec4f(clamp(2.-length(u-v*t),0.,1.));
      }`});
    const blend = {operation:"max",srcFactor:"one",dstFactor:"one"};
    const pipeline = await device.createRenderPipelineAsync({layout:"auto",
      vertex:{module,buffers:[{arrayStride:16,stepMode:"instance",
        attributes:[{shaderLocation:0,offset:0,format:"float32x4"}]}]},
      primitive:{topology:"triangle-strip"},
      fragment:{module,targets:[{format:"rgba8unorm",blend:{color:blend,alpha:blend}}]}});
    const group = device.createBindGroup({layout:pipeline.getBindGroupLayout(0),
      entries:[{binding:0,resource:{buffer:params}},{binding:1,resource:tex.createView()}]});
    const now = () => performance.now();
    const signal = Float32Array.from({length:1e6}, (_,i) => 750+490*Math.sin(i/25000)+15*Math.sin(i/20));
    signal[123456] = 14;
    const start = now();
    const indices = [];
    for(let x=0;x<width;x++){
      let lo = Math.floor(x*signal.length/width), hi = lo;
      const end = Math.floor((x+1)*signal.length/width);
      for(let i=lo+1;i<end;i++){
        if(signal[i]<signal[lo]) lo=i;
        if(signal[i]>signal[hi]) hi=i;
      }
      indices.push(Math.min(lo,hi));
      if(lo!==hi) indices.push(Math.max(lo,hi));
    }
    const reduceMs = now()-start;
    if(!indices.includes(123456) || indices.some((v,i)=>i && v<=indices[i-1])) throw Error("lost peak or sample order");
    const cases = [];
    for(const [name,count] of [["move",100000],["pan",1000000],["trace",indices.length-1],["palette",1]]){
      const data = new Float32Array(count*4);
      let seed = 17;
      const rand = () => (seed = (Math.imul(1664525,seed)+1013904223)>>>0)/2**32;
      for(let i=0;i<count;i++){
        const x=rand()*width, y=rand()*height;
        const a=indices[i], b=indices[i+1];
        data.set(name==="trace" ? [width*a/1e6,signal[a],width*b/1e6,signal[b]] :
          name==="palette" ? [0,0,width,height] : [x,y,x,y],4*i);
      }
      const buf = device.createBuffer({size:data.byteLength,usage:GPUBufferUsage.VERTEX|GPUBufferUsage.COPY_DST});
      queue.writeBuffer(buf,0,data);
      async function draw(i){
        const t = now();
        if(name==="move"){
          for(let k=0;k<data.length;k+=4) data[k+2]=data[k]+=(k&4)?0.5:-0.5;
          queue.writeBuffer(buf,0,data);
        }
        queue.writeBuffer(params,0,new Float32Array([name==="pan"?i:0,name==="trace"?i:0,i/70,+(name==="palette")]));
        const enc=device.createCommandEncoder();
        const pass=enc.beginRenderPass({colorAttachments:[{view,loadOp:"clear",clearValue:[0,0,0,0],storeOp:"store"}]});
        pass.setPipeline(pipeline);
        pass.setBindGroup(0,group);
        pass.setVertexBuffer(0,buf);
        pass.draw(4,count);
        pass.end();
        queue.submit([enc.finish()]);
        const host=now()-t;
        await queue.onSubmittedWorkDone();
        return [host,now()-t];
      }
      async function digest(){
        const buffer=device.createBuffer({size:width*height*4,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
        const e=device.createCommandEncoder();
        e.copyTextureToBuffer({texture:output},{buffer,bytesPerRow:width*4},[width,height]);
        queue.submit([e.finish()]);
        await buffer.mapAsync(GPUMapMode.READ);
        const hash=await crypto.subtle.digest("SHA-256",buffer.getMappedRange());
        buffer.destroy();
        return [...new Uint8Array(hash)].join(",");
      }
      const cold=await draw(0), before=await digest();
      for(let i=1;i<=9;i++) await draw(i);
      const samples=[];
      for(let i=10;i<70;i++) samples.push(await draw(i));
      if(before===await digest()) throw Error("unchanged "+name);
      const stats = k => {
        const a=samples.map(s=>s[k]).sort((a,b)=>a-b);
        return {p50:a[29],p95:a[56]};
      };
      cases.push({name,count,bytes:buf.size,update:16+(name==="move"?buf.size:0),cold,host:stats(0),drained:stats(1),samples});
      buf.destroy();
    }
    const error=await device.popErrorScope();
    if(error) throw Error(error.message);
    return {adapter:adapter.info.architecture,width,height,reduceMs,cases};
  });
  console.log(JSON.stringify({browser:browser.version(),...results}));
} finally { await browser.close(); }
