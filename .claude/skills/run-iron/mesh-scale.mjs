// Run from the checkout root. See benchmarks/render/coax3d/scale.md.
import { auditCommands } from "./mesh-audit.mjs";
import { gpuTimers } from "./mesh-gpu.mjs";
import { chromium } from "playwright-core";
const dir = process.env.MESH_DIR;
const ms = Number(process.env.MS ?? 3000);
const rounds = Number(process.env.RUNS ?? 3);
const study = process.env.STUDY;
const audit = study==="bevy" || study==="inside";
const engines = (process.env.ENGINES ?? (study==="inside" ? "bevy-iron,bevy-packed,packed" : study==="bevy" ? "bevy-iron,bevy,packed,direct" : study ? "direct,webgl,writes,bevy,packed,webgpu" : "webgl,webgpu,direct,bevy")).split(",");
const uncapped = study === "fast" || study === "bounded";
for (const [k, workload] of ["small","dense","tiles"].entries()) {
  if (study && workload !== "tiles") continue;
  if (process.env.ONLY && workload !== process.env.ONLY) continue;
  for (const engine of k%2 ? [...engines].reverse() : engines) {
    const browser = await chromium.launch({headless:false,
      args:uncapped ? ["--disable-frame-rate-limit","--disable-gpu-vsync"] : [],
      executablePath:process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"});
    try {
      const cdp = await browser.newBrowserCDPSession();
      const cpu = async () => (await cdp.send("SystemInfo.getProcessInfo")).processInfo;
      const device = (await cdp.send("SystemInfo.getInfo")).gpu.devices[0].deviceString;
      const p = await browser.newPage({viewport:{width:1600,height:1000},deviceScaleFactor:1});
      const errors = [];
      p.on("pageerror",e=>{errors.push(e);console.error(e)});
      p.on("console",m=>{if(m.type()==="error"){errors.push(m.text());console.error(m.text().slice(0,500))}});
      await p.route("http://localhost/**",async r=>{
        const f = new URL(r.request().url()).pathname.slice(1);
        if (!f) return r.fulfill({contentType:"text/html",body:'<!doctype html><body style="margin:0"><canvas style="display:block" id="screen" width="1600" height="1000"></canvas>'});
        if (/^three[.a-z]+js$/.test(f)) return r.fulfill({path:dir+"/node_modules/three/build/"+f});
        if (["mesh_scale.js","mesh_scale_bg.wasm"].includes(f)) return r.fulfill({path:dir+"/"+f});
        return r.abort();
      });
      if (uncapped) await p.addInitScript(gpuTimers,engine);
      await p.goto("http://localhost/");
      await p.evaluate(async ({engine,workload,study,audit})=>{
        const canvas=document.querySelector("canvas");
        let add, draw, configure, writes=0;
        if (!["webgl","webgpu"].includes(engine)) {
          const wasm=await import("/mesh_scale.js");
          await wasm.default();
          const test=await wasm.Test.init(canvas,engine,audit);
          if(audit && engine.startsWith("bevy")) window.report=()=>JSON.parse(test.report());
          const start=performance.now();
          while (!test.ready()) {
            if (performance.now()-start>15000) throw Error("Plugins timeout");
            await new Promise(r=>setTimeout(r,10));
          }
          add=(v,i,rank)=>test.add(v,i,rank);
          configure=()=>test.configure(engine==="packed"?2:engine==="writes"?1:0);
          draw=(t,n)=>{writes=test.draw(t,n)};
        } else {
          const gpu=engine==="webgpu";
          const T=await import(gpu?"/three.webgpu.js":"/three.module.js");
          if (T.REVISION!=="187") throw Error("Expected r187");
          const r=gpu?new T.WebGPURenderer({canvas}):new T.WebGLRenderer({canvas});
          if (gpu) {
            await r.init();
            if (!r.backend.isWebGPUBackend) throw Error("WebGPU unavailable");
          }
          const scene=new T.Scene(), camera=new T.PerspectiveCamera(0.8*180/Math.PI,1.6,0.1,100);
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
          draw=(t,n)=>{
            for(let i=0;i<n;i++) scene.children[i].rotation.set(0.32,t,0,"YXZ");
            r.render(scene,camera);
          };
        }
        const parts=workload==="tiles"?32:1;
        const w=(workload==="small"?32:1024)/parts,h=w/2;
        // Consecutive buffer slots map to spatially dispersed tiles.
        for(let rank=0;rank<parts*parts;rank++){
          const tile=study ? (397*rank)%(parts*parts) : rank;
          const i=tile%parts,j=Math.floor(tile/parts);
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
      },{engine,workload,study,audit});
      await p.waitForTimeout(1600);
      const sizes = study==="inside" ? [0,10,102,1024] : study==="bevy" ? [0,1024] : study==="sparse" ? [10,102,1024] : [workload==="tiles"?1024:1];
      for(const active of sizes){
        await p.evaluate(n=>window.change(n),active);
        for (const angle of [0,0.48]) {
          await p.evaluate(t=>window.pin(t),angle);
          await p.waitForTimeout(400);
          await p.screenshot({path:dir+"/"+engine+"-"+workload+(study?"-"+active:"")+"-"+angle+".png"});
        }
        if (study==="bounded") {
          const windows=await p.evaluate(([n,t])=>window.complete(n,t),[rounds,ms]);
          if (errors.length) throw Error(String(errors));
          console.log(JSON.stringify({engine,study,active,device,chrome:browser.version(),windows}));
          continue;
        }
        await p.evaluate(()=>window.pin(null));
        await p.waitForTimeout(1200);
        for(let run=0;run<rounds;run++) {
          await p.evaluate(()=>window.sample());
          const start=performance.now(),before=await cpu();
          await p.waitForTimeout(ms);
          const after=await cpu(), elapsed=performance.now()-start;
          const {samples,calls,stages,systems}=await p.evaluate(()=>window.sample());
          const ticks=samples.length;
          if(errors.length || ticks<10 || before.length!==after.length) throw Error(JSON.stringify({engine,workload,ticks,errors}));
          const costs={};
          for(const x of after) costs[x.type]=(costs[x.type]??0)+(x.cpuTime-before.find(y=>y.id===x.id).cpuTime)*1000/ticks;
          samples.sort((a,b)=>a-b);
          const total=Object.values(costs).reduce((a,b)=>a+b);
          console.log(JSON.stringify({engine,workload,study,active,calls,stages,systems,run,device,chrome:browser.version(),ticks,elapsed,total,costs,
            p50:samples[Math.floor(ticks*.5)],p95:samples[Math.floor(ticks*.95)],mean:samples.reduce((a,b)=>a+b)/ticks}));
        }
        if (uncapped) {
          const gpu=await p.evaluate(()=>window.profile());
          if(errors.length) throw Error(String(errors));
          console.log(JSON.stringify({engine,study:"gpu",active,...gpu}));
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
