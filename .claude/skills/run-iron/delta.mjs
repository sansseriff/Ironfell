// Run from checkout root. Only the generated Wasm package is served.
import {chromium} from "playwright-core";
const dir=process.env.DELTA_DIR;
const ms=Number(process.env.MS??700),runs=Number(process.env.RUNS??3);
for(const n of (process.env.SIZES??"100,1000,10000,100000").split(",").map(Number)){
  const browser=await chromium.launch({headless:false,executablePath:process.env.CHROME??"/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"});
  try{
    const cdp=await browser.newBrowserCDPSession();
    const cpu=async()=>(await cdp.send("SystemInfo.getProcessInfo")).processInfo;
    const device=(await cdp.send("SystemInfo.getInfo")).gpu.devices[0].deviceString;
    const p=await browser.newPage({viewport:{width:1280,height:720},deviceScaleFactor:1});
    const errors=[];
    p.on("pageerror",e=>{errors.push(String(e));console.error(e)});
    p.on("console",m=>{
      if(m.type()==="error"||process.env.VERBOSE)console.error(m.text().slice(0,1000));
      if(m.type()==="error")errors.push(m.text());
    });
    await p.route("http://localhost/**",r=>{
      const path=new URL(r.request().url()).pathname;
      if(path==="/")return r.fulfill({headers:{"Cross-Origin-Opener-Policy":"same-origin","Cross-Origin-Embedder-Policy":"require-corp"},contentType:"text/html",body:'<!doctype html><style>body{margin:0}canvas{display:block}</style><canvas id="screen" width="1280" height="720"></canvas>'});
      if(path==="/mesh_scale.js")return r.fulfill({path:dir+path});
      return r.abort();
    });
    await p.goto("http://localhost/");
    const bytes=Buffer.from(await Bun.file(dir+"/mesh_scale_bg.wasm").arrayBuffer());
    await p.evaluate(n=>{window.binary=new ArrayBuffer(n)},bytes.length);
    for(let offset=0;offset<bytes.length;offset+=8<<20){
      const chunk=bytes.subarray(offset,offset+(8<<20)).toString("base64");
      await p.evaluate(([offset,chunk])=>new Uint8Array(window.binary).set(Uint8Array.fromBase64(chunk),offset),[offset,chunk]);
    }
    await p.evaluate(async n=>{
      const wasm=await import("/mesh_scale.js");
      await wasm.default({module_or_path:window.binary});delete window.binary;
      window.discovery=mode=>JSON.parse(wasm.discovery(n,mode,16));
      const app=await wasm.Test.init(document.querySelector("canvas"),"cut-delta",false);
      while(!app.ready())await new Promise(r=>setTimeout(r,10));
      const trial=new wasm.Trial(app,n);
      const next=()=>new Promise(requestAnimationFrame);
      const draw=(x,path)=>trial.frame(app,x,path);
      window.reset=mode=>trial.reset(app,mode);
      window.wake=y=>trial.wake(app,y);
      window.invalidate=event=>trial.invalidate(app,event);
      window.run=async ([path,duration])=>{
        const times=[],start=performance.now();
        do{
          await next();
          const t=performance.now();
          draw(times.length%2?0.1:0.9,path);
          times.push(performance.now()-t);
        }while(performance.now()-start<duration);
        return times;
      };
      window.audit=([path,x])=>{
        const counts={},patches=[];
        for(const [proto,names] of [[GPUQueue.prototype,["writeBuffer","submit"]],[GPURenderPassEncoder.prototype,["drawIndexed","draw"]],[GPUCommandEncoder.prototype,["beginRenderPass","beginComputePass"]]]){
          for(const name of names){
            const orig=proto[name];
            proto[name]=function(...args){
              counts[name]=(counts[name]??0)+1;
              if(name==="writeBuffer"&&args[0].label==="graph outputs"){
                counts.bytes=(counts.bytes??0)+(args[4]??args[2].byteLength);
              }
              return orig.apply(this,args);
            };
            patches.push(()=>proto[name]=orig);
          }
        }
        try{counts.expected=draw(x,path);}finally{for(const undo of patches)undo();}
        return counts;
      };
      await window.run(["full",900]);
    },n);
    const pin=async name=>{
      await p.waitForTimeout(80);
      await p.screenshot({path:dir+"/"+n+"-"+name+".png"});
    };
    const audit=(path,x)=>p.evaluate(a=>window.audit(a),[path,x]);
    if(process.env.WAKE){
      await p.evaluate(()=>window.reset(4));
      await audit("full",1);await pin("before");
      for(const event of ["material","light","camera","hide","show","remove"]){
        await p.evaluate(()=>window.run(["ranges",250]));
        await audit("ranges",1);
        await p.evaluate(event=>window.invalidate(event),event);
        await pin(event+"-first");
        const next=await audit("ranges",1);await pin(event+"-next");
        await p.evaluate(()=>window.run(["full",300]));
        const settled=await audit("full",1);await pin(event+"-settled");
        if(errors.length)throw Error(errors.join("\n").slice(0,500));
        console.log(JSON.stringify({n,event,device,chrome:browser.version(),next,settled}));
      }
      continue;
    }
    for(const mode of (process.env.MODES??"0,1,2,3,4").split(",").map(Number)){
      const discovery=await p.evaluate(m=>window.discovery(m),mode);
      await p.evaluate(m=>window.reset(m),mode);
      await pin(mode+"-zero");
      const paths={};
      const order=(process.env.PATHS??"full,extract,render,whole,ranges").split(",");
      if(mode%2)order.reverse();
      for(const path of order){
        await p.evaluate(v=>window.run(v),[path,180]);
        const windows=[];
        for(let i=0;i<runs;i++){
          const before=await cpu();
          const times=await p.evaluate(v=>window.run(v),[path,ms]);
          const after=await cpu(),ticks=times.length;
          const costs={};
          for(const x of after)costs[x.type]=(costs[x.type]??0)+1000*(x.cpuTime-before.find(y=>y.id===x.id).cpuTime)/ticks;
          windows.push({ticks,costs,cpu:Object.values(costs).reduce((a,b)=>a+b),loop:times.reduce((a,b)=>a+b)/ticks});
        }
        const calls=await audit(path,1);
        await pin(mode+"-"+path);
        const equal=await audit(path,1);
        paths[path]={windows,calls,equal};
      }
      if(errors.length)throw Error(errors.join("\n").slice(0,500));
      console.log(JSON.stringify({n,mode,chrome:browser.version(),device,discovery,paths}));
    }
    await p.evaluate(()=>window.wake(1));await pin("first");
    await p.evaluate(()=>window.run(["full",350]));await audit("full",1);await pin("settled");
    await audit("ranges",1);await pin("resume");
    if(errors.length)throw Error(errors.join("\n").slice(0,500));
  }finally{await browser.close()}
}
