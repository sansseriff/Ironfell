// See benchmarks/render/coax3d/stack.md. All traffic stays in Playwright routes.
import {chromium} from "playwright-core";
import {gpuTimers} from "./mesh-gpu.mjs";
const dir=process.env.MESH_DIR, out=process.env.STACK_DIR;
const ms=Number(process.env.MS??1200),runs=Number(process.env.RUNS??3);
const width=Number(process.env.WIDTH??5120),height=width*9/16;
const engines=(process.env.ENGINES??"three-gl,bevy-gl,rust-gl,js-copy,js-gl,three-gpu,bevy-gpu,rust-gpu,js-gpu").split(",");
for(const samples of (process.env.SAMPLES??"4,1").split(",").map(Number)){
  for(const engine of samples===4?engines:[...engines].reverse()){
    const gl=engine.endsWith("-gl")||["js-copy","js-resolve","js-flip","js-sync"].includes(engine);
    const browser=await chromium.launch({headless:false,executablePath:process.env.CHROME??"/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"});
    try{
      const cdp=await browser.newBrowserCDPSession();
      const cpu=async()=>(await cdp.send("SystemInfo.getProcessInfo")).processInfo;
      const device=(await cdp.send("SystemInfo.getInfo")).gpu.devices[0].deviceString;
      const p=await browser.newPage({viewport:{width,height},deviceScaleFactor:1});
      const errors=[];
      p.on("pageerror",e=>{console.error(e);errors.push(String(e));});
      p.on("console",m=>{
        if(process.env.VERBOSE||m.type()==="error")console.error(m.text().slice(0,350));
        if(m.type()==="error")errors.push(m.text());
      });
      const wasmDir=dir+(gl?"/webgl2":"/webgpu");
      await p.route("http://localhost/**",r=>{
        const path=new URL(r.request().url()).pathname;
        if(path==="/")return r.fulfill({contentType:"text/html",body:`<!doctype html><style>body{margin:0}canvas{display:block}</style><script type="importmap">{"imports":{"three":"/three.module.js","three/webgpu":"/three.webgpu.js","three/tsl":"/three.tsl.js"}}</script><canvas id="screen" width="${width}" height="${height}"></canvas>`});
        if(path==="/city.glb")return r.fulfill({path:dir+"/LittlestTokyo.glb"});
        if(path==="/stack.wgsl")return r.fulfill({path:"benchmarks/render/coax3d/stack.wgsl"});
        if(path==="/mesh_scale.js")return r.fulfill({path:wasmDir+path});
        if(/^\/stack-(page|bare)\.mjs$/.test(path))return r.fulfill({path:import.meta.dir+path,contentType:"text/javascript"});
        if(/^\/three[.a-z]+js$/.test(path))return r.fulfill({path:dir+"/node_modules/three/build"+path});
        if(/^\/addons\/[\w/]+\.(js|wasm)$/.test(path))return r.fulfill({path:dir+"/node_modules/three/examples/jsm/"+path.slice(8)});
        return r.abort();
      });
      await p.addInitScript(gpuTimers,gl?"webgl":engine);
      await p.goto("http://localhost/");
      if(/^(bevy|rust|cut-)/.test(engine)){
        const bytes=Buffer.from(await Bun.file(wasmDir+"/mesh_scale_bg.wasm").arrayBuffer());
        await p.evaluate(n=>{window.binary=new ArrayBuffer(n);},bytes.length);
        for(let offset=0;offset<bytes.length;offset+=8<<20){
          const chunk=bytes.subarray(offset,offset+(8<<20)).toString("base64");
          await p.evaluate(([offset,chunk])=>new Uint8Array(window.binary).set(Uint8Array.fromBase64(chunk),offset),[offset,chunk]);
        }
      }
      const info=await p.evaluate(async ([engine,n,gl])=>{
        const counts=new Set();
        const proto=gl?WebGL2RenderingContext.prototype:GPUDevice.prototype;
        const name=gl?"renderbufferStorageMultisample":"createTexture";
        const original=proto[name];
        proto[name]=function(...args){
          const value=original.apply(this,args);
          if(gl&&args[3]===innerWidth)counts.add(this.getRenderbufferParameter(args[0],this.RENDERBUFFER_SAMPLES));
          if(!gl && (args[0].size.width??args[0].size[0])===innerWidth)counts.add(args[0].sampleCount??1);
          return value;
        };
        window.check=()=>{
          const c=document.querySelector("canvas"),ctx=c.getContext(gl?"webgl2":"webgpu");
          if(!ctx||c.width!==innerWidth||c.height!==innerHeight)throw Error("wrong surface");
          if(gl&&ctx.getContextAttributes().antialias)counts.add(ctx.getParameter(ctx.SAMPLES));
          if(Math.max(1,...counts)!==n)throw Error("samples "+[...counts]);
        };
        return (await import("/stack-page.mjs")).setup(engine,n);
      },[engine,samples,gl]);
      const stages=process.env.STAGES?.split(",")??[...(engine==="three-gl"?["live"]:[]),"posed","merged","triangle"];
      for(const stage of stages){
        await p.evaluate(s=>window.stage(s),stage);
        await p.waitForTimeout(1200);
        await p.evaluate(()=>window.pin());
        await p.waitForTimeout(200);
        await p.evaluate(()=>window.check());
        await p.screenshot({path:out+"/"+[width,samples,engine,stage].join("-")+".png"});
        await p.evaluate(()=>window.resume());
        await p.waitForTimeout(500);
        const windows=[];
        for(let i=0;i<runs;i++){
          await p.evaluate(()=>window.sample());
          const start=performance.now(),before=await cpu();
          await p.waitForTimeout(ms);
          const after=await cpu(),elapsed=performance.now()-start;
          const times=await p.evaluate(()=>window.sample()),ticks=times.length;
          if(!ticks||before.length!==after.length)throw Error("invalid window");
          const costs={};
          for(const x of after)costs[x.type]=(costs[x.type]??0)+1000*(x.cpuTime-before.find(y=>y.id===x.id).cpuTime)/ticks;
          windows.push({ticks,elapsed,costs,...(engine.startsWith("cut-")?{p95:[...times].sort((a,b)=>a-b)[Math.ceil(.95*ticks)-1]}:{}),cpu:Object.values(costs).reduce((a,b)=>a+b),loop:times.reduce((a,b)=>a+b)/ticks});
        }
        const completion=await p.evaluate(()=>window.finish());
        const audit=await p.evaluate(()=>window.audit());
        if(engine==="cut-periodic"){
          audit.cycle=[audit.counts];
          for(let i=1;i<8;i++)audit.cycle.push((await p.evaluate(()=>window.audit())).counts);
        }
        if(["cut-main","cut-hot"].includes(engine)){
          for(const phase of ["lit","restored","relit","back"]){
            await p.evaluate(on=>{window.lighting(on);window.resume();},phase.endsWith("lit"));
            await p.waitForTimeout(650);
            await p.evaluate(()=>window.pin());
            await p.waitForTimeout(150);
            await p.screenshot({path:out+"/"+[width,samples,engine,stage,phase].join("-")+".png"});
            audit[phase]=(await p.evaluate(()=>window.audit())).counts;
          }
        }
        if(errors.length)throw Error(errors.join("\n").slice(0,500));
        console.log(JSON.stringify({device,chrome:browser.version(),engine,width,samples,stage,info,windows,completion,audit}));
      }
    } finally {await browser.close();}
  }
}
