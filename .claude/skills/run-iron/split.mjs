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
  const edit=async ops=>{
    const r=await page.evaluate(xml=>window.__iron.edit(xml),"<edit>"+ops+"</edit>");
    if(!r.ok)throw Error(JSON.stringify(r.errors));
  };
  let state=(...args)=>page.evaluate(a=>window.__iron.rawDocumentCall("coax_probe",["retained",...a]),args);
  if(MODE==="material") await page.route("**/retained.js*",async r=>{const res=await r.fetch();await r.fulfill({response:res,body:"globalThis.ironCpuBuilder=true;\n"+await res.text()})});
  const queue=MODE==="queue"?await import("../../../benchmarks/render/frame/queue.mjs"):null;
  if(queue)await queue.hook(page);
  await page.goto(BASE+"?demo&showcase=0&gfx=webgpu");
  await page.waitForFunction(()=>window.__iron&&window.__documentOpened&&!document.querySelector(".loading"),null,{timeout:60000});
  await page.evaluate(async data=>{await window.__iron.load(data);window.__dock.getPanel("viewer").api.setActive()},fixture);
  await wait(2800);
  const signal="#1B/14.port.signal";
  const bar=t=>`{= 470 + 200 * sin(3 * ${t})}`;
  if(!queue&&MODE!=="material")await edit(`<rect in="#1" name="Frame marker" x="${bar(signal)}" y="15" w="28" h="14" fill.color="#ff0077ff"/>`);
  await wait(1100);
  await shot("a");await wait(410);await shot("b");
  const result={browser:browser.version(),fixture:hash(fixture),wasm:hash(readFileSync("src-ui/wasm/webgpu/ironfell_bg.wasm")),runs:[]};
  if(queue)state=await queue.replay({page,wait,shot});
  for(const label of process.env.ORDER.split(",")){
    if(label==="freezeColor")await state("reuse");
    if(label==="reuse")await state("normal");
    await state(label);
    await wait(650);
    const start=await state();
    await timing();
    const before=await cpu();
    await wait(Number(process.env.MS||2100));
    const after=await cpu();
    const {phases,schedules,raster,commands}=await timing();
    const end=await state();
    const clock=queue?schedules["coax replay"]:phases.frame;
    const n=clock.n,times={};
    if(!n||before.length!==after.length)throw Error("Invalid counters");
    for(const {id,type,cpuTime} of after){
      times[type]=(times[type]||0)+1000*(cpuTime-before.find(x=>x.id===id).cpuTime)/n;
    }
    const delta=k=>end[k]-start[k];
    const row=queue?{label,n,times,worker:clock.mean,p95:clock.p95,bytes:delta("bytes"),submitted:delta("submitted")}:{label,n,times,worker:phases.frame.total/n,p95:phases.frame.p95,encode:phases.encode.total/n,
      overlay:phases.overlay_encode.total/n,tiles:raster.tiles,mb:raster.mb,commands,full:delta("full"),hits:delta("hits"),
      reasons:end.reasons.map((x,i)=>x-start.reasons[i]),render:schedules["render: update"].mean};
    console.error(JSON.stringify(row));
    result.runs.push(row);
  }
  if(process.env.POSES){
    const doc=await page.evaluate(async()=>JSON.parse(await window.__iron.save()));
    const id=Object.keys(doc.facets.name).find(k=>doc.facets.name[k].text==="Frame marker");
    if(!process.env.SLEEPING)await state("pin");
    result.poses=[];
    for(const [t,y] of [[0.15,15],[0.73,15],[0.25,280],[0.65,280]]){
      const input=doc.facets.query["#Q"].input.bind.replace(/^record\(t: [^,]+,/, "record(t: "+(process.env.SLEEPING?0.15:t)+",");
      const old=await state();
      await timing();
      await edit(`<set id="#P" value="false"/><set id="#Q" query.input="{= ${input}}"/><set id="${id}" transform2d.x="${bar("("+t+" + 0 * "+signal+")")}" transform2d.y="${y}"/>`);
      await wait(700);
      const {phases,raster}=await timing();
      result.poses.push({t,inactive:(await state()).inactive-old.inactive,overlay:phases.overlay_encode.n,encode:phases.encode.n,tiles:raster.tiles});
      await shot("pose"+t);
    }
  }
  if(errors.length)throw Error(errors.join("\n"));
  writeFileSync(OUT+"/"+MODE+".json",JSON.stringify(result));
}finally{await browser.close()}
