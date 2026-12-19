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
  const scale=Number(process.env.SERIES_DPR||1);
  const page=await browser.newPage({viewport:{width:1600,height:1000},deviceScaleFactor:scale});
  const errors=[];
  page.on("pageerror",e=>errors.push(e.message));
  page.on("console",msg=>{
    if(msg.type()==="error"&&!msg.text().includes("net::ERR_CONNECTION_REFUSED"))errors.push(msg.text().slice(0,300));
    if(process.env.VERBOSE)console.error(msg.text().slice(0,200));
  });
  const wait=ms=>page.waitForTimeout(ms);
  const shot=name=>page.locator('[data-panel-id="viewer"]').screenshot({path:OUT+"/"+MODE+"-"+name+".png"});
  const timing=()=>page.evaluate(()=>window.__iron.timings(true));
  const edit=async ops=>{
    const r=await page.evaluate(xml=>window.__iron.edit(xml),"<edit>"+ops+"</edit>");
    if(!r.ok)throw Error(JSON.stringify(r.errors));
  };
  const state=MODE==="stock"?async()=>null:(...args)=>page.evaluate(a=>window.__iron.rawDocumentCall("coax_probe",["retained",...a]),args);
  if(process.env.PLOT_TIMESTAMPS)await page.route("**/webgpu/ironfell.js*",async route=>{
    const response=await route.fetch();
    let prefix=readFileSync("benchmarks/render/frame/passes.js","utf8");
    if(process.env.COVERAGE_PROBE)prefix=prefix.replace("if(rows.length)rows.at(-1)[1]++;",
      'if(rows.length)rows.at(-1)[1]+=method==="dispatchWorkgroups"&&rows.at(-1)[0]==="series gather"?args[0]:1;');
    if(process.env.ALTERNATE_LEVELS)prefix+="\n"+readFileSync("benchmarks/render/view_lod/alternate.js","utf8");
    if(process.env.COVERAGE_CYCLE)prefix+="\n"+readFileSync("benchmarks/render/coverage/cycle.js","utf8");
    await route.fulfill({response,body:prefix+"\n"+await response.text()});
  });
  await page.goto(BASE+"?demo&showcase=0&gfx=webgpu");
  await page.waitForFunction(()=>window.__iron&&window.__documentOpened&&!document.querySelector(".loading"),null,{timeout:60000});
  await page.evaluate(async data=>{await window.__iron.load(data);window.__dock.getPanel("viewer").api.setActive()},fixture);
  await wait(2800);
  const signal="#1B/14.port.signal";
  const count=Number(process.env.SAMPLES||2048);
  const series=!!process.env.SERIES, bare=!!process.env.PATH_FREE;
  const samples=[[],[],[]];
  const output=data=>state("series:"+JSON.stringify(data));
  const names=["Trace A","Trace B","Trace C","Time cursor"];
  const colors=["#007f8aff","#c24e17ff","#6846c5ff"];
  let snap=false;
  function x(i,t=signal){
    const dx=`${i===3?325:12} * sin(${[2,3,5,4][i]} * (${t}))`;
    return `{= ${i===3?480:72} + ${snap?"round("+dx+")":dx}}`;
  }
  const rect=(a,b,w,h,color)=>`<rect in="#1" x="${a}" y="${b}" w="${w}" h="${h}" fill.color="${color}"/>`;
  const label=(a,b,s)=>`<text in="#1" x="${a}" y="${b}" font.size="12" fill.color="#192d44ff" content="${s}"/>`;
  let plot=rect(16,4,928,182,"#f8fbffff");
  for(let i=0;i<=10;i++)plot+=rect(60+84*i,29,1,125,"#d4dee9ff")+label(56+84*i,156,String(i));
  for(let i=-1;i<=1;i++)plot+=rect(60,91-55*i,840,1,"#b1c3d5ff")+label(28,84-55*i,String(i));
  plot+=label(60,8,"Amplitude (V)")+label(792,8,"Time (ms)");
  for(let j=0;j<3;j++){
    let d="";
    for(let i=0;i<count;i++){
      const t=i/(count-1),p=t*2*Math.PI;
      const y=process.env.MULTI_PULSES
        ? 124-88*Math.exp(-1*(((i+23*j)%128-64)/14)**2)
        : 91-42*Math.sin([4,6,9][j]*p+j)*Math.exp(-0.65*t)-6*Math.cos(51*p+j);
      if(series)samples[j].push([+((816*t).toFixed(3)),+y.toFixed(3)]);
      if(bare)continue;
      d+=(i?"L":"M")+(816*t).toFixed(3)+" "+y.toFixed(3);
    }
    plot+=`<path in="#1" name="${names[j]}" x="${x(j)}" y="0" d="${bare?"M0 91L1 91":d}" fill.opacity="0" stroke.color="${colors[j]}" stroke.width="1.5"/>`;
    if(!j){
      const line=rect(60,90,840,3,"#354b65ff");
      plot+=series?line.replace("<rect ",'<rect name="Series reference" '):line;
    }
  }
  plot+=`<rect in="#1" name="${names[3]}" x="${x(3)}" y="27" w="5" h="130" fill.color="#db116bff"/>`;
  await edit(plot);
  await wait(1400);
  const doc=await page.evaluate(async()=>JSON.parse(await window.__iron.save()));
  const ids=names.map(n=>Object.keys(doc.facets.name).find(k=>doc.facets.name[k].text===n));
  if(!ids.every(Boolean))throw Error("Missing series");
  if(series){
    const ref=Object.keys(doc.facets.name).find(k=>doc.facets.name[k].text==="Series reference");
    await output({scale,ids:[ids[0],ref,...ids.slice(1)],samples});
  }
  const set=(i,t)=>`<set id="${ids[i]}" transform2d.x="${x(i,t)}"/>`;
  const fixed=t=>`${t} + 0 * ${signal}`;
  const result={browser:browser.version(),fixture:hash(fixture),wasm:hash(readFileSync("src-ui/wasm/webgpu/ironfell_bg.wasm")),count,runs:[],checks:[]};
  if(series)Object.assign(result,{pathFree:bare,scale});
  if(process.env.MULTI_PULSES)result.pulses=true;
  let timer;
  if(process.env.PLOT_TIMESTAMPS){
    for(const w of page.workers())if(await w.evaluate(()=>!!globalThis.startPasses))timer=w;
    if(!timer)throw Error("Missing GPU timer");
    await timer.evaluate(()=>globalThis.startPasses());
    if(process.env.ALTERNATE_LEVELS)await timer.evaluate(()=>globalThis.alternateLevels());
    if(process.env.COVERAGE_CYCLE)await timer.evaluate(()=>globalThis.cycleCoverage());
  }
  for(const scene of (process.env.SCENES||"all,cursor").split(",").filter(v=>v!=="skip")){
    snap=scene==="pixel";
    await edit(ids.map((_,i)=>set(i,scene!=="cursor"||i===3?signal:fixed(0.15))).join(""));
    await wait(600);
    for(const label of process.env.ORDER.split(",")){
      const prior=process.env.MULTISCALE?await state():null;
      if(process.env.COVERAGE_CYCLE)await timer.evaluate(stack=>{
        const order=stack?["stack","spread"]:["base","clip1","two","clip2","four","clip4","tight","wide"];
        globalThis.variants=[...order,...order.reverse()];
      },label.endsWith("stack"));
      await state(process.env.FRAGMENTATION?"frag:"+label:label);
      if(process.env.VIEW_LEVELS)await output({zoom:Number(label.split("-")[3]||1)});
      if(process.env.LOD_ZOOM)await output({zoom:result.zoom=Number(process.env.LOD_ZOOM)});
      await wait(Number(process.env.PLOT_WARMUP||800));
      if(timer){
        if(process.env.ALTERNATE_LEVELS)await timer.evaluate(mode=>{globalThis.levelTest=mode},label.startsWith("fixed")?"learn":"alternate");
        await timer.evaluate(()=>{globalThis.passSamples=[]});
        await wait(Number(process.env.MS||2000));
        if(process.env.ALTERNATE_LEVELS)await timer.evaluate(()=>{globalThis.levelTest=null});
        result.runs.push({scene,label,passes:await timer.evaluate(()=>globalThis.passSamples)});
        continue;
      }
      const start=await state();await timing();
      const before=await cpu();
      if(process.env.LOD_SWEEP){
        // Paced producer commands. Count applied changes independently of
        // the requests, since the worker can coalesce successive updates.
        const origin=performance.now();
        for(let i=0;i<90;i++){
          await output({zoom:2**(2-2*Math.cos(2*Math.PI*i/90))});
          await wait(Math.max(0,origin+(i+1)*1000/60-performance.now()));
        }
        result.zoomCommands=90;
      }else await wait(Number(process.env.MS||2000));
      const after=await cpu();
      const {phases,schedules,raster,commands}=await timing(),end=await state();
      const n=phases.frame.n,times={};
      if(!n||before.length!==after.length)throw Error("Invalid counters");
      for(const {id,type,cpuTime} of after)times[type]=(times[type]||0)+1000*(cpuTime-before.find(x=>x.id===id).cpuTime)/n;
      const row={scene,label,n,times,worker:phases.frame.total/n,p95:phases.frame.p95,encode:phases.encode.total/n,
        list:phases.display_list.total/n,tiles:raster.tiles,mb:raster.mb,commands,area:end?.area,
        builds:end?.builds.map((x,i)=>x-start.builds[i]),render:schedules["render: update"].mean};
      if(prior)row.setup=start.builds.map((x,i)=>x-prior.builds[i]);
      console.error(JSON.stringify(row));result.runs.push(row);
      if(process.env.MOTION && result.runs.filter(r=>r.label===label&&r.scene===scene).length===1){
        await shot(scene+label+"a");await wait(310);await shot(scene+label+"b");
      }
    }
  }
  if(process.env.DEMAND_CHECK){
    const {compare}=await import("../../../benchmarks/render/demand/poses.mjs");
    await compare({state,output,edit,ids,set,fixed,wait,shot,result});
  }
  if(process.env.VIEW_CHECK){
    const {compare}=await import("../../../benchmarks/render/view_lod/poses.mjs");
    await compare({state,output,edit,ids,set,fixed,wait,shot,result});
  }
  if(process.env.COVERAGE_CHECK){
    await edit('<set id="#P" value="false"/>');
    const move=t=>edit(ids.map((_,i)=>set(i,fixed(t))).join(""));
    await move(.12);await wait(600);
    for(const label of process.env.ORDER.split(",")){
      await state("frag:"+label);
      await move(.21);await wait(1400);
      for(const t of [.33,.12]){
        const a=await state();
        await move(t);await wait(330);
        const b=await state();
        result.checks.push({label,t,counts:b.builds.map((v,i)=>v-a.builds[i])});
        await shot(label+"-"+t);
      }
    }
  }
  if(process.env.MANY_CHECK){
    await edit('<set id="#P" value="false"/>');
    const move=t=>edit(ids.map((_,i)=>set(i,fixed(t))).join(""));
    await move(.12);await wait(600);
    for(const n of [10,50,100])for(const layout of ["cpu","gpu","repair"]){
      const key=layout+"-"+n;
      await state("frag:"+key+"-live");
      await move(.21);await wait(1400);
      for(const t of [.33,.12]){
        const a=await state();
        await move(t);await wait(400);
        const b=await state();
        result.checks.push({key,t,counts:b.builds.map((v,i)=>v-a.builds[i])});
        await shot(key+"-"+t);
      }
    }
  }
  if(process.env.FRAG_CHECK){
    const {compare}=await import("../../../benchmarks/render/fragmentation/poses.mjs");
    await compare({state,output,edit,ids,set,fixed,wait,shot,samples,result});
  }
  if(process.env.LOD_CHECK){
    const {compare}=await import("../../../benchmarks/render/resolution/poses.mjs");
    await compare({state,output,edit,ids,set,fixed,wait,shot,samples,result});
  }
  if(process.env.CHECK){
    const view=await page.locator('[data-panel-id="viewer"]').boundingBox();
    // Focus the viewer before taking any references. Otherwise the first
    // click changes the state dot of its floating settings control.
    await page.mouse.click(view.x+4,view.y+10);
    await wait(400);
    await page.keyboard.press("Escape");await wait(300);
    for(const mode of (process.env.MODES||"base,shared,bands,shift,resident").split(",")){
      await page.mouse.move(view.x+4,view.y+10);
      await wait(220);
      if((await page.evaluate(()=>window.__iron.selection())).length)throw Error("Unexpected selection");
      await state(mode);
      for(const [k,t] of [0.15,0.73,1.1,1.5,1.97].entries()){
        snap=k>=3;
        const input=doc.facets.query["#Q"].input.bind.replace(/^record\(t: [^,]+,/, "record(t: "+(k?0.73:0.15)+",");
        const a=await state();
        await edit(`<set id="#P" value="false"/><set id="#Q" query.input="{= ${input}}"/>`+
          ids.map((_,i)=>set(i,fixed(k===2&&i<3?0.73:t))).join(""));
        await wait(720);
        const b=await state();
        result.checks.push({mode,k,builds:b?.builds.map((x,i)=>x-a.builds[i]),inactive:b?b.inactive-a.inactive:undefined});
        await shot(mode+k);
      }
      await page.mouse.click(view.x+482+Math.round(325*Math.sin(4*1.97)),view.y+48);
      await page.mouse.move(view.x+4,view.y+10);await wait(500);
      const selected=await page.evaluate(()=>window.__iron.selection());
      result.checks.push({mode,selected:selected.includes(ids[3])});
      await shot(mode+"selected");
      await page.keyboard.press("Escape");await wait(300);
      if((await page.evaluate(()=>window.__iron.selection())).length)throw Error("Selection persisted");
      // Replace actual sample geometry while the other traces and camera are stationary.
      const a=await state();
      if(mode==="series"||mode==="updates"){
        await output({revision:100000,points:[[0,91],[200,91],[320,46],[420,136],[580,54],[816,91]]});
      }else await edit(`<set id="${ids[1]}" path.d="M0 91 L200 91 L320 46 L420 136 L580 54 L816 91"/>`);
      await wait(450);
      const b=await state();
      result.checks.push({mode,edit:true,builds:b?.builds.map((x,i)=>x-a.builds[i])});
      await shot(mode+"edit");
      const original=plot.match(/name="Trace B"[^>]* d="([^"]+)"/)[1];
      if(mode==="series"||mode==="updates"){
        await output({revision:100001,points:samples[1]});
      }else await edit(`<set id="${ids[1]}" path.d="${original}"/>`);
      await wait(350);
    }
    if(series){
      snap=false;
      await state("series");
      await edit(ids.map((_,i)=>set(i,fixed(0.73))).join(""));
      await wait(500);
      const dx=72+12*Math.sin(3*.73);
      const indices=[0,1,Math.floor(count/2),count-2,count-1];
      for(const i of indices){
        const picked=await output({pick:dx+samples[1][i][0]});
        if(picked!==i)throw Error("Incorrect sample index "+picked+" for "+i);
      }
      result.picks=indices;
      await shot("before");
      async function update(name,change){
        const a=await state();
        await output(change);
        await wait(350);
        const b=await state();
        result.checks.push({name,builds:b.builds.map((x,i)=>x-a.builds[i])});
        await shot(name);
      }
      const start=count/2-64;
      const points=samples[1].slice(start,start+128).map(([x,y])=>[x,y-24]);
      await update("range",{revision:200000,start,points});
      await update("stale",{revision:199999,start,points:samples[1].slice(start,start+128)});
      await update("style",{paint:[0,0.7,0,1],clip:[0,520]});
      await update("hidden",{paint:[0,0.7,0,0],clip:[0,520]});
      await update("gap",{revision:200001,start:count/4,points:samples[1].slice(count/4,count/4+count/32).map(([x])=>[x,1e30])});
      await update("visible",{paint:[0,0.7,0,1],clip:[0,520]});
    }
    console.error(JSON.stringify(result.checks));
  }
  if(process.env.PLOT_CLIP){
    // Cross both horizontal viewport boundaries. Keep the other traces fixed.
    await edit('<set id="#P" value="false"/>'+ids.map((_,i)=>set(i,fixed(0.73))).join("")+
      `<set id="${ids[1]}" path.d="M-150 44 L85 85 L105 35 L125 85 L780 88 L1000 43"/>`);
    for(const mode of ["base","gpu"]){
      await state(mode);
      await edit(set(3,fixed(0.15)));
      await wait(350);
      await edit(set(3,fixed(0.73)));
      await wait(800);
      result.checks.push({mode,builds:(await state()).builds});
      await shot(mode);
    }
  }
  if(errors.length)throw Error(errors.join("\n"));
  writeFileSync(OUT+"/"+MODE+".json",JSON.stringify(result));
}finally{await browser.close()}
