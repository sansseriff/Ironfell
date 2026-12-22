// Run from the checkout root. See benchmarks/render/coax3d/scale.md.
import { auditCommands } from "./mesh-audit.mjs";
import { gpuTimers } from "./mesh-gpu.mjs";
import { chromium } from "playwright-core";
const dir = process.env.MESH_DIR;
// Cross-check cumulative CDP process CPU against macOS user + system time.
const windowServer=process.env.OS_CPU && Bun.spawnSync(["pgrep","-x","WindowServer"]).stdout.toString().trim().split("\n").join(",");
function osSnapshot(processes) {
  if(!process.env.OS_CPU) return;
  const ps=Bun.spawnSync(["ps","-p",[windowServer,...processes.map(p=>p.id)].join(","),"-o","pid=,time=,comm="]);
  if(ps.exitCode) throw Error("ps failed");
  const result={};
  for(const line of ps.stdout.toString().split("\n")){
    const match=line.match(/^\s*(\d+)\s+([\d:.]+)\s+(.+)$/);
    if(!match) continue;
    const key=match[3].endsWith("/WindowServer")?"WindowServer":processes.find(p=>p.id===Number(match[1]))?.type;
    if(key) result[key]=(result[key]??0)+match[2].split(":").reduce((t,n)=>60*t+Number(n),0);
  }
  for(const k of ["GPU","renderer","browser","WindowServer"]) if(!(k in result)) throw Error("missing "+k);
  return result;
}
const ms = Number(process.env.MS ?? 3000);
const rounds = Number(process.env.RUNS ?? 3);
const study = process.env.STUDY;
const aa = process.env.AA;
const width = Number(process.env.WIDTH ?? 1600), height = aa ? width*9/16 : 1000;
const audit = study==="bevy" || study==="inside";
const engines = (process.env.ENGINES ?? (study==="inside" ? "bevy-iron,bevy-packed,packed" : study==="bevy" ? "bevy-iron,bevy,packed,direct" : study ? "direct,webgl,writes,bevy,packed,webgpu" : "webgl,webgpu,direct,bevy")).split(",");
const uncapped = study === "fast" || study === "bounded";
const workloads=aa ? [process.env.TRACES ? "traces" : "small"] : ["small","dense","tiles"];
for (const [k, workload] of workloads.entries()) {
  if (study && workload !== "tiles") continue;
  if (process.env.ONLY && workload !== process.env.ONLY) continue;
  for (const engine of k%2 ? [...engines].reverse() : engines) {
    const gl=["webgl","bevy-gl","three-gl"].includes(engine);
    const browser = await chromium.launch({headless:!!process.env.HEADLESS,
      args:uncapped ? ["--disable-frame-rate-limit","--disable-gpu-vsync"] : process.env.HEADLESS ? ["--use-angle=metal","--enable-gpu","--ignore-gpu-blocklist"] : [],
      executablePath:process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"});
    try {
      const cdp = await browser.newBrowserCDPSession();
      const cpu = async () => (await cdp.send("SystemInfo.getProcessInfo")).processInfo;
      const device = (await cdp.send("SystemInfo.getInfo")).gpu.devices[0].deviceString;
      const p = await browser.newPage({viewport:{width,height},deviceScaleFactor:1});
      const errors = [];
      p.on("pageerror",e=>{errors.push(e);console.error(e)});
      p.on("console",m=>{if(process.env.VERBOSE)console.error(m.text().slice(0,300));if(m.type()==="error"){errors.push(m.text());console.error(m.text().slice(0,500))}});
      const wasmDir=dir+"/"+(process.env.POST_BUILD && engine.startsWith("bevy")?(gl?"webgl2/":"webgpu/"):"");
      await p.route("http://localhost/**",async r=>{
        const f = new URL(r.request().url()).pathname.slice(1);
        if(process.env.VERBOSE)console.error("route",f);
        if (!f) return r.fulfill({contentType:"text/html",body:'<!doctype html><body style="margin:0"><script type="importmap">{"imports":{"three":"/three.module.js","three/webgpu":"/three.webgpu.js","three/tsl":"/three.tsl.js"}}</script><canvas style="display:block" id="screen" width="1600" height="1000"></canvas>'});
        if(f==="post.js") return r.fulfill({path:import.meta.dir+"/mesh-post.mjs",contentType:"text/javascript"});
        if(/^addons\/[a-zA-Z0-9_/]+\.js$/.test(f)) return r.fulfill({path:dir+"/node_modules/three/examples/jsm/"+f.slice(7)});
        if (/^three[.a-z]+js$/.test(f)) return r.fulfill({path:dir+"/node_modules/three/build/"+f});
        if (["mesh_scale.js","mesh_scale_bg.wasm"].includes(f)) return r.fulfill({path:wasmDir+f});
        return r.abort();
      });
      if (uncapped || aa || study==="rigid") await p.addInitScript(gpuTimers,gl?"webgl":engine);
      await p.goto("http://localhost/");
      // Chrome DevTools cannot fulfill the larger WebGL Wasm in one message.
      if(process.env.POST_BUILD && engine.startsWith("bevy")){
        const bytes=Buffer.from(await Bun.file(wasmDir+"mesh_scale_bg.wasm").arrayBuffer());
        await p.evaluate(n=>window.binary=new Uint8Array(n).buffer,bytes.length);
        for(let offset=0;offset<bytes.length;offset+=8<<20) {
          const chunk=bytes.subarray(offset,offset+(8<<20)).toString("base64");
          await p.evaluate(([offset,chunk])=>new Uint8Array(window.binary).set(Uint8Array.fromBase64(chunk),offset),[offset,chunk]);
        }
      }
      await p.evaluate(async ({engine,workload,study,audit,aa,width,height,gl})=>{
        const canvas=document.querySelector("canvas");
        const scale=aa==="ssaa"?1.5:1;
        const samples=aa==="msaa"?4:1;
        canvas.width=width*scale;canvas.height=height*scale;
        canvas.style.cssText="display:block;width:"+width+"px;height:"+height+"px";
        const counts=new Set();
        if(aa && gl){
          const proto=WebGL2RenderingContext.prototype;
          const alloc=proto.renderbufferStorageMultisample;
          proto.renderbufferStorageMultisample=function(target,n,fmt,w,h){
            const result=alloc.call(this,target,n,fmt,w,h);
            if(w===canvas.width && h===canvas.height) counts.add(this.getRenderbufferParameter(target,this.RENDERBUFFER_SAMPLES));
            return result;
          };
        }
        if(aa && !gl){
          const create=GPUDevice.prototype.createTexture;
          GPUDevice.prototype.createTexture=function(d){
            if((d.size.width??d.size[0])===width*scale) counts.add(d.sampleCount??1);
            return create.call(this,d);
          };
        }
        window.check=()=>{
          if(gl) {
            const ctx=canvas.getContext("webgl2");
            if(!ctx) throw Error("WebGL2 unavailable");
            counts.add(ctx.getContextAttributes().antialias?ctx.getParameter(ctx.SAMPLES):0);
          } else if(!canvas.getContext("webgpu")) throw Error("WebGPU unavailable");
          return {w:canvas.width,h:canvas.height,samples:Math.max(1,...counts)};
        };
        let add, draw, configure, writes=0;
        if (!["webgl","webgpu","three-gl"].includes(engine)) {
          console.debug("Loading benchmark Wasm");
          const wasm=await import("/mesh_scale.js");
          await wasm.default(window.binary ? {module_or_path:window.binary}:undefined);
          delete window.binary;
          console.debug("Initializing benchmark");
          const test=await wasm.Test.init(canvas,engine==="bevy-gl"?"bevy-iron":engine,audit);
          if(audit && engine.startsWith("bevy")) window.report=()=>JSON.parse(test.report());
          const start=performance.now();
          while (!test.ready()) {
            if (performance.now()-start>15000) throw Error("Plugins timeout");
            await new Promise(r=>setTimeout(r,10));
          }
          if(aa)test.aa(samples,width/height);
          if(["fxaa","smaa"].includes(aa)) test.post(aa);
          add=(v,i,rank)=>test.add(v,i,rank);
          configure=()=>test.configure(engine==="packed"?2:engine==="writes"?1:0);
          draw=(t,n)=>{writes=test.draw(t,n)};
        } else {
          const gpu=engine!=="webgl";
          const T=await import(gpu?"/three.webgpu.js":"/three.module.js");
          if (T.REVISION!=="187") throw Error("Expected r187");
          const options={canvas,antialias:samples>1,forceWebGL:engine==="three-gl"};
          const r=gpu?new T.WebGPURenderer(options):new T.WebGLRenderer(options);
          if(!gpu && aa) counts.add(r.getContext().getParameter(r.getContext().SAMPLES));
          if (gpu) {
            await r.init();
            if (gl ? !r.backend.isWebGLBackend : !r.backend.isWebGPUBackend) throw Error("Wrong Three.js backend");
          }
          const scene=new T.Scene(), camera=new T.PerspectiveCamera(0.8*180/Math.PI,width/height,0.1,100);
          camera.position.z=5;
          r.setClearColor(0x000000,1);
          const material=new T.MeshBasicMaterial({vertexColors:true});
          add=(v,i)=>{
            const g=new T.BufferGeometry();
            const buffer=new T.InterleavedBuffer(v,6);
            g.setAttribute("position",new T.InterleavedBufferAttribute(buffer,3,0));
            g.setAttribute("color",new T.InterleavedBufferAttribute(buffer,3,3));
            g.setIndex(new T.BufferAttribute(i,1));
            scene.add(new T.Mesh(g,material));
          };
          const render=["fxaa","smaa"].includes(aa)
            ? await (await import("/post.js")).post({gpu,renderer:r,scene,camera,mode:aa,T})
            : ()=>r.render(scene,camera);
          draw=(t,n)=>{
            for(let i=0;i<n;i++) scene.children[i].rotation.set(0.32,t,0,"YXZ");
            render();
          };
        }
        const parts=workload==="tiles"?32:1;
        const w=(workload==="small"?32:1024)/parts,h=w/2;
        // Consecutive buffer slots map to spatially dispersed tiles.
        for(let rank=0;rank<parts*parts;rank++){
          const tile=study ? (397*rank)%(parts*parts) : rank;
          const i=tile%parts,j=Math.floor(tile/parts);
          if(workload==="traces"){
            // Thin opaque ribbons. Blue is constant to quantify broken coverage.
            const vertices=[], indices=[];
            for(let line=0;line<64;line++) {
              for(let step=0;step<=64;step++){
                const y=step/32-1;
                const x=(line-31.5)*.06+.016*Math.sin(7*y+line*.2);
                const n=vertices.length/6;
                for(const dx of [-.0005,.0005]) vertices.push(x+dx,y,0,.4,.8,1);
                if(step) indices.push(n-2,n-1,n,n-1,n+1,n);
              }
            }
            add(new Float32Array(vertices),new Uint32Array(indices),0);
            break;
          }
          const v=new Float32Array((w+1)*(h+1)*6), idx=new Uint32Array(w*h*6);
          let a=0,b=0;
          for(let y=0;y<=h;y++) for(let x=0;x<=w;x++){
            const u=(i+x/w)/parts-0.5, q=(j+y/h)/parts-0.5;
            const z=Math.sin(u*23)*Math.cos(q*17);
            v[a++]=5*u;v[a++]=2.5*q;v[a++]=z*0.25;
            v[a++]=0.48+z*0.42;v[a++]=0.55+q*0.65;v[a++]=0.5-z*0.4;
            if(x<w && y<h){
              const n=y*(w+1)+x;
              idx[b++]=n;idx[b++]=n+1;idx[b++]=n+w+1;
              idx[b++]=n+1;idx[b++]=n+w+2;idx[b++]=n+w+1;
            }
          }
          add(v,idx,rank);
        }
        configure?.();
        let pin=0, count=0, values=[], active=parts*parts, calls=0;
        window.change=n=>{
          draw(0,parts*parts);
          active=n;count=0;pin=0;
        };
        window.pin=t=>{pin=t};
        window.sample=()=>{
          const report=window.report?.();
          const out={samples:values,calls,stages:report?.schedules,systems:report?.systems};values=[];calls=0;return out};
        let running=true;
        window.drawAudit=(t,n)=>{running=false;draw(t,n)};
        window.complete=(rounds,ms)=>{
          running=false;
          return window.bounded(i=>draw(0.48*Math.sin((i%120)*Math.PI/60),active),rounds,ms);
        };
        window.auditGL=()=>{
          running=false;
          const proto=WebGL2RenderingContext.prototype;
          const counts={},blits=[];
          for(const name of ["drawArrays","drawElements","drawArraysInstanced","drawElementsInstanced","blitFramebuffer","flush","finish","readPixels"]){
            const original=proto[name];
            proto[name]=function(...args){
              counts[name]=(counts[name]??0)+1;
              if(name==="blitFramebuffer") blits.push(args);
              return original.apply(this,args);
            };
          }
          draw(.25,active);
          return {counts,blits};
        };
        window.latency=()=>{
          running=false;
          return window.completion(i=>draw(0.48*Math.sin(i*Math.PI/30),active));
        };
        window.profile=()=>{
          running=false;
          return window.measureGpu(i=>draw(0.48*Math.sin(i*Math.PI/30),active));
        };
        function tick(){
          if(!running) return;
          const start=performance.now();
          draw(pin??0.48*Math.sin((count++%120)*Math.PI/60),active);
          calls+=writes;
          values.push(performance.now()-start);
          requestAnimationFrame(tick);
        }
        tick();
      },{engine,workload,study,audit,aa,width,height,gl});
      await p.waitForTimeout(1600);
      const sizes = study==="inside" ? [0,10,102,1024] : study==="bevy" ? [0,1024] : study==="sparse" ? [10,102,1024] : [workload==="tiles"?1024:1];
      for(const active of sizes){
        await p.evaluate(n=>window.change(n),active);
        for (const angle of (aa?[0.48]:[0,0.48])) {
          await p.evaluate(t=>window.pin(t),angle);
          await p.waitForTimeout(400);
          await p.screenshot({path:dir+"/"+(aa?width+"-"+aa+"-":"")+engine+"-"+workload+(study?"-"+active:"")+"-"+angle+".png"});
        }
        const surface=aa?await p.evaluate(()=>window.check()):undefined;
        if(aa && (surface.w!==width*(aa==="ssaa"?1.5:1)||surface.h!==height*(aa==="ssaa"?1.5:1)||surface.samples!==(aa==="msaa"?4:1))) throw Error(JSON.stringify(surface));
        if (study==="bounded") {
          const windows=await p.evaluate(([n,t])=>window.complete(n,t),[rounds,ms]);
          if (errors.length) throw Error(String(errors));
          console.log(JSON.stringify({engine,study,active,device,chrome:browser.version(),windows}));
          continue;
        }
        await p.evaluate(()=>window.pin(null));
        await p.waitForTimeout(1200);
        if(process.env.FENCE){
          const samples=await p.evaluate(()=>window.latency());
          if(errors.length) throw Error(errors.join("\n"));
          console.log(JSON.stringify({engine,aa,width,workload,surface,device,chrome:browser.version(),samples}));
          continue;
        }
        for(let run=0;run<rounds;run++) {
          await p.evaluate(()=>window.sample());
          const start=performance.now(),before=await cpu();
          const osBefore=osSnapshot(before);
          await p.waitForTimeout(ms);
          const osAfter=osSnapshot(before);
          const after=await cpu(), elapsed=performance.now()-start;
          const {samples,calls,stages,systems}=await p.evaluate(()=>window.sample());
          const ticks=samples.length;
          if(errors.length || ticks<10 || before.length!==after.length) throw Error(JSON.stringify({engine,workload,ticks,errors}));
          const os=osBefore && Object.fromEntries(Object.keys(osBefore).map(k=>[k,(osAfter[k]-osBefore[k])*1000/ticks]));
          const costs={};
          for(const x of after) costs[x.type]=(costs[x.type]??0)+(x.cpuTime-before.find(y=>y.id===x.id).cpuTime)*1000/ticks;
          samples.sort((a,b)=>a-b);
          const total=Object.values(costs).reduce((a,b)=>a+b);
          console.log(JSON.stringify({engine,workload,study,aa,width,surface,active,calls,stages,systems,run,device,chrome:browser.version(),ticks,elapsed,total,costs,os,
            p50:samples[Math.floor(ticks*.5)],p95:samples[Math.floor(ticks*.95)],mean:samples.reduce((a,b)=>a+b)/ticks}));
        }
        if (uncapped || aa || study==="rigid") {
          const gpu=await p.evaluate(()=>window.profile());
          if(errors.length) throw Error(String(errors));
          let idle;
          if(process.env.OS_IDLE){
            // profile() stopped the animation loop. Leave the last image on screen.
            await p.waitForTimeout(350);
            const ps=await cpu(), before=osSnapshot(ps);
            const start=performance.now();
            await p.waitForTimeout(ms);
            const after=osSnapshot(ps);
            const seconds=(performance.now()-start)/1000;
            idle=Object.fromEntries(Object.keys(before).map(k=>[k,(after[k]-before[k])*1000/seconds]));
          }
          const commands=gl && aa ? await p.evaluate(()=>window.auditGL()):undefined;
          console.log(JSON.stringify({engine,aa,width,workload,study:"gpu",active,commands,idle,...gpu}));
        }
      }
      if (audit) {
        await p.evaluate(()=>window.drawAudit(0,1024));
        const frames=await p.evaluate(auditCommands);
        if(errors.length || frames.some(f=>!f.counts.submit)) throw Error(JSON.stringify({engine,errors,frames}));
        console.log(JSON.stringify({engine,study:"commands",frames}));
      }
    } finally { await browser.close(); }
  }
}
