// Run against a disposable browser. Save only measurements in the repository.
import { chromium } from "playwright-core";
import { readFileSync, writeFileSync } from "node:fs";
import { createHash } from "node:crypto";
const {COAX_FIXTURE,OUT,BASE="http://localhost:5379/Ironfell/",MODE="stock"}=process.env;
const fixture=readFileSync(COAX_FIXTURE,"utf8");
const hash=x=>createHash("sha256").update(x).digest("hex");
const browser=await chromium.launch({headless:true,
  executablePath:process.env.CHROME??"/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  args:["--use-angle=metal","--enable-gpu","--ignore-gpu-blocklist"]});
try{
  const cdp=await browser.newBrowserCDPSession();
  const cpu=async()=> (await cdp.send("SystemInfo.getProcessInfo")).processInfo;
  const page=await browser.newPage({viewport:{width:1600,height:1000},deviceScaleFactor:1});
  const errors=[];
  page.on("pageerror",e=>errors.push(e.message));
  page.on("console",msg=>{
    if(msg.type()==="error"&&!msg.text().includes("net::ERR_CONNECTION_REFUSED"))errors.push(msg.text().slice(0,300));
    if(process.env.VERBOSE)console.error(msg.text().slice(0,200));
  });
  const wait=ms=>page.waitForTimeout(ms);
  const shot=name=>page.locator('[data-panel-id="viewer"]').screenshot({path:OUT+"/"+MODE+"-"+name+".png"});
  const timing=()=>page.evaluate(()=>window.__iron.timings(true));
  const control=(on,omit=[])=>page.evaluate(args=>window.__iron.rawDocumentCall("flame",args),[on,omit]);
  const edit=async ops=>{
    const r=await page.evaluate(xml=>window.__iron.edit(xml),"<edit>"+ops+"</edit>");
    if(!r.ok)throw Error(JSON.stringify(r.errors));
  };
  if(process.env.GPU)await page.route("**/webgpu/ironfell.js*",async route=>{
    const response=await route.fetch();
    const prefix=readFileSync("benchmarks/render/frame/passes.js","utf8");
    await route.fulfill({response,body:prefix+"\n"+await response.text()});
  });
  await page.goto(BASE+"?demo&showcase=0&gfx=webgpu");
  await page.waitForFunction(()=>window.__iron&&window.__documentOpened&&!document.querySelector(".loading"),null,{timeout:60000});
  await page.evaluate(async data=>{await window.__iron.load(data);window.__dock.getPanel("viewer").api.setActive()},fixture);
  await wait(2800);
  const signal="#1B/14.port.signal";
  const bar=t=>`{= 470 + 200 * sin(3 * ${t})}`;
  await edit(`<rect in="#1" name="Frame marker" x="${bar(signal)}" y="15" w="28" h="14" fill.color="#ff0077ff"/>`);
  await wait(1100);
  await shot("a");await wait(410);await shot("b");
  const result={browser:browser.version(),fixture:hash(fixture),wasm:hash(readFileSync("src-ui/wasm/webgpu/ironfell_bg.wasm")),runs:[]};
  async function sample(label,ms,profile=false,omit=[]){
    if(MODE!=="stock")await control(profile,omit);
    await wait(350);
    if(MODE!=="stock")await control(profile,omit);
    await timing();
    const before=await cpu(), start=performance.now();
    await wait(ms);
    const elapsed=performance.now()-start,after=await cpu();
    const data=await timing();
    const [tree,skipped]=MODE==="stock"?[[],0]:await control(false);
    const times={};
    for(const row of after){
      const old=before.find(x=>x.id===row.id);
      if(!old)throw Error("Process changed");
      times[row.type]=(times[row.type]??0)+1000*(row.cpuTime-old.cpuTime);
    }
    if(before.length!==after.length)throw Error("Chrome process count changed");
    const n=data.phases.frame.n;
    if(!n||!data.schedules["render: update"]?.n)throw Error("No rendered animation");
    console.error(label,n,data.phases.frame.total/n,Object.values(times).reduce((a,b)=>a+b,0)/n,tree.length,skipped);
    result.runs.push({label,elapsed,times,tree,skipped,...data});
  }
  let marker;
  if(MODE==="stock"){
    marker=await page.evaluate(async()=>{
      const doc=JSON.parse(await window.__iron.save());
      return Object.keys(doc.facets.name).find(k=>doc.facets.name[k].text==="Frame marker");
    });
    if(!marker)throw Error("marker missing");
    for(const moving of [true,false,false,true,true,false,false,true]){
      await edit(`<set id="${marker}" transform2d.x="${moving?bar(signal):470}"/>`);
      await wait(500);
      await sample(moving?"mixed":"fixed",2400);
    }
  }
  else {
    const omit=["Timeline sync","ironfell::bevy_app::select::draw_select_overlay","bevy_sprite_render::tilemap_chunk::update_tilemap_chunk_indices"];
    for(const mode of ["off","profile","omit","audit","off","omit","profile","off"]){
      await sample(mode,mode==="audit"?1300:2300,mode==="profile"||mode==="audit",
        mode==="audit"?["Audit"]:mode==="omit"?omit:[]);
    }
    marker=await page.evaluate(async()=>{
      const doc=JSON.parse(await window.__iron.save());
      return Object.keys(doc.facets.name).find(k=>doc.facets.name[k].text==="Frame marker");
    });
    result.omit=omit;
    // Compare identical signal poses, with different prior poses to catch stale pixels.
    for(const skip of [false,true]){
      await control(false,skip?omit:[]);
      for(const t of [0.15,0.73]){
        const input=JSON.parse(fixture).facets.query["#Q"].input.bind.replace(/^record\(t: [^,]+,/, "record(t: "+t+",");
        await edit(`<set id="#P" value="false"/><set id="#Q" query.input="{= ${input}}"/><set id="${marker}" transform2d.x="${bar(t)}"/>`);
        await wait(720);await shot((skip?"skip":"all")+t);
      }
    }
    await control(false);
  }

  if(process.env.TRACE){
    await browser.startTracing(page,{categories:["toplevel","v8","devtools.timeline","disabled-by-default-v8.cpu_profiler","disabled-by-default-v8.cpu_profiler.hires","gpu","viz","cc"]});
    await wait(4200);
    writeFileSync(OUT+"/trace.json",await browser.stopTracing());
  }
  if(process.env.GPU){
    for(const w of page.workers()){
      if(!await w.evaluate(()=>!!globalThis.startPasses))continue;
      await w.evaluate(()=>globalThis.startPasses());
      await wait(2200);
      result.gpu=await w.evaluate(()=>globalThis.passSamples);
      await edit(`<set id="${marker}" transform2d.x="470"/>`);
      await wait(750);
      await w.evaluate(()=>{globalThis.passSamples=[]});
      await wait(1700);
      result.fixedGpu=await w.evaluate(()=>globalThis.passSamples);
      await shot("still-a");await wait(410);await shot("still-b");
    }
    if(!result.gpu?.length)throw Error("No GPU worker");
  }
  if(errors.length)throw Error(errors.slice(0,4).join("\n"));
  writeFileSync(OUT+"/"+MODE+".json",JSON.stringify(result));
}finally{await browser.close()}
