// bun .claude/skills/run-iron/coax-cpu.mjs > run.json
// Private fixture as in run.sh. No document contents are written to results.
import { chromium } from "playwright-core";
import { readFileSync } from "node:fs";
import { createHash } from "node:crypto";

const fixture = readFileSync(process.env.COAX_FIXTURE ?? ".agents/bench/coax/fixture.json", "utf8");
const gfx = process.env.GFX ?? "webgpu";
const duration = Number(process.env.MS ?? 5000);
const browser = await chromium.launch({
  headless: process.env.WINDOW !== "window",
  executablePath: process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  args: ["--use-angle=metal", "--enable-gpu", "--ignore-gpu-blocklist"],
});
try {
  const cdp = await browser.newBrowserCDPSession();
  const cpu = async () => (await cdp.send("SystemInfo.getProcessInfo")).processInfo;
  const page = await browser.newPage({ viewport: {width:1600, height:1000}, deviceScaleFactor: Number(process.env.DPR ?? 1) });
  // Compare archived wasm-bindgen pairs under the same shell. Keep
  // production files untouched while switching builds between launches.
  const build = process.env.WASM_PAIR && ".agents/coax-pair/"+process.env.WASM_PAIR+"/"+gfx;
  const served = new Set();
  if (build) {
    for (const file of ["ironfell.js", "ironfell_bg.wasm"]) {
      await page.route("**/"+gfx+"/"+file+"*", async route => {
        if (new URL(route.request().url()).searchParams.has("url")) return route.continue();
        served.add(file);
        const url = new URL(build+"/"+file, process.env.BASE ?? "http://localhost:5173/Ironfell/");
        await route.continue({url:url.href});
      });
    }
  }
  if(process.env.REPLACE_WORKER) await (await import("./coax-counters.mjs")).install(page);
  const errors = [];
  const modules = new Set();
  page.on("response", response => {
    if (response.headers()["content-type"]?.includes("application/wasm") && response.url().includes("ironfell_bg.wasm")) modules.add(response.url().split("?")[0]);
  });
  page.on("pageerror", e => errors.push(e.message));
  page.on("console", msg => {
    if (msg.type() === "error" && !msg.text().includes("net::ERR_CONNECTION_REFUSED")) errors.push(msg.text().slice(0, 300));
    if (process.env.VERBOSE) console.error(msg.text().slice(0,180));
  });
  const trial=process.env.RETAINED;
  if(trial) await page.route("**/retained.js*",async route=>{
    const response=await route.fetch();
    await route.fulfill({response,body:"globalThis.ironCpuBuilder="+(trial!=="stock")+";\n"+await response.text()});
  });
  await page.goto((process.env.BASE ?? "http://localhost:5173/Ironfell/") + "?demo&showcase=0&gfx="+gfx);
  await page.waitForFunction(() => window.__iron && window.__documentOpened && !document.querySelector(".loading"), null, {timeout:60000});
  await page.evaluate(async data => {
    await window.__iron.load(data);
    window.__dock.getPanel("viewer").api.setActive();
  }, fixture);
  await page.waitForTimeout(3500);
  if (build && served.size !== 2) throw Error("Incomplete wasm override "+[...served]);
  const camera = await page.evaluate(async () => {
    const d = JSON.parse(await window.__iron.save());
    const c = await window.__iron.rawDocumentCall("view_camera", ["viewer"]);
    if (c.composition !== "#1" || !d.nodes["#d"] || d.nodes["#d"].tombstoned != null ||
        d.facets.let["#P"].value !== true || !JSON.stringify(d).includes("Cable length"))
      throw Error("Expected the animated coax fixture on Main with cutaway");
    return c;
  });
  const probe = process.env.PROBE3D === "1";
  const control = (...args) => page.evaluate(args => window.__iron.rawDocumentCall("coax_probe",args),args);
  const graph = !!process.env.GRAPH_TRACE;
  if (graph && !probe) throw Error("GRAPH_TRACE needs PROBE3D=1");
  const state=cmd=>control("retained",...(cmd?[cmd]:[]));
  if(trial){
    await state(process.env.GRID==="dynamic"?"dynamic":process.env.GRID?"grid":"full");
    await page.waitForTimeout(1100);
    console.error(await state());
  }
  const modes = graph ? ["bevy"] : probe ? ["bevy", process.env.MSAA ? "msaa" : "live", "hosted", "bare", "direct"] : [null];
  const runs = [];
  const pins = new Map();
  for (const mode of modes) {
    if (probe && mode !== "bevy") {
      if (mode === "live" && process.env.SHOTS) {
        for (const step of ["hold","still"]) {
          await control(step);
          await page.waitForTimeout(450);
          await page.locator('[data-panel-id="viewer"]').screenshot({path:process.env.SHOTS+step+".png"});
        }
      }
      await control(mode);
      await page.waitForTimeout(2100);
      const info = await control();
      console.error(mode,info);
      if (info.mode !== mode || info.frames !== 60 || !info.submitted) throw Error("Incomplete capture");
    }
    if (process.env.SHOTS) {
      for (const i of [0, 1]) {
        await page.waitForTimeout(350);
        await page.locator('[data-panel-id="viewer"]').screenshot({path: process.env.SHOTS+(mode ? mode+"-" : "")+i+".png"});
      }
      await page.waitForTimeout(500);
    }
    if (![...modules].some(url => url.includes("/"+gfx+"/ironfell_bg.wasm")) ||
        [...modules].some(url => !url.includes("/"+gfx+"/ironfell_bg.wasm")))
      throw Error("Requested backend mismatch: "+[...modules]);
    if (probe && process.env.REPLACE_WORKER) {
      await (await import("./coax-counters.mjs")).compare({page,control,cpu,duration,runs,mode,fixture});
      continue;
    }
    if (probe && process.env.LIFECYCLE) {
      const {measure}=await import("./lifecycle.mjs");
      await measure({page,control,cpu,duration,runs,mode});
      continue;
    }
    if (probe && process.env.REACTIVE) {
      const {matrix}=await import("./reactive-render.mjs");
      await matrix({page,control,cpu,duration,runs,mode,pins});
      continue;
    }
    if (probe && process.env.CUTS) {
      if (mode !== "bare") continue;
      const {measure} = await import("./replay-cpu.mjs");
      await measure({page,control,cpu,duration,runs});
      break;
    }
    for (let i = 0; i < Number(process.env.RUNS ?? 3); ++i) {
      let path, old;
      if(trial){
        path=trial==="stock"?"stock":[1,2].includes(i%4)?"reuse":"full";
        await state(path==="reuse"?"reuse":"full");
        await page.waitForTimeout(400);
        old=await state();
      }
      const omit = !!process.env.VALIDITY && [1,2].includes(i%4);
      if(process.env.VALIDITY){
        await control("validity",omit?"omit":"normal");
        await page.waitForTimeout(400);
      }
      const reuse = graph && process.env.TIMELINE_AB === "1" && i%4 >= 1 && i%4 <= 2;
      if(graph && process.env.TIMELINE_AB === "1") {
        await control("timeline",reuse);
        await page.waitForTimeout(300);
      }
      const before = probe ? await control() : null;
      await page.evaluate(() => window.__iron.timings(true));
      const start = performance.now();
      const initial = await cpu();
      await page.waitForTimeout(duration);
      const end = await cpu();
      const elapsed = performance.now() - start;
      const {phases, schedules, commands, drawn, raster} = await page.evaluate(() => window.__iron.timings(true));
      const after = probe ? await control() : null;
      const stage = mode === "direct" ? "coax forward"
        : mode === "bare" || mode === "hosted" ? "coax replay" : "render: update";
      const frames = schedules[stage]?.n;
      const submitted = after && after.submitted-before.submitted;
      if (probe && mode !== "bevy" && Math.abs(submitted-frames)>2) throw Error("Submission count mismatch");
      if (!frames || frames < 20) throw Error("No rendered animation");
      const ms = {};
      for (const p of end) {
        const prior = initial.find(q => q.id === p.id);
        if (!prior) throw Error("Process started during sample");
        ms[p.type] = (ms[p.type] ?? 0) + (p.cpuTime - prior.cpuTime)*1000;
      }
      if (initial.length !== end.length) throw Error("Process exited during sample");
      const cpuPerRender = Object.values(ms).reduce((a,b) => a+b,0)/frames;
      const delta = key => Object.fromEntries(Object.entries(after[key]).map(([k,v])=>[k,v-(before[key][k]??0)]));
      let stats;
      if(trial){
        const now=await state();
        stats={...now};
        for(const k of ["full","hits","writes","tileWrites","sorted","missing","camera"]) stats[k]-=old[k];
        console.error(path,stats);
      }
      runs.push({path,stats,...(process.env.VALIDITY && {omit}),...(graph && {reuse,graph:delta("graph"),answers:delta("answers")}),...(probe && {mode,submitted,bytes:after.bytes-before.bytes,scene:after.scene,size:after.size}),elapsed, frames, cpuPerRender, ms, phases, schedules, commands, drawn, raster});
      console.error({frames, cpuPerRender, ms, frame: phases.frame, changed: phases.changed_frame});
    }
    if (process.env.SHOTS && (mode === "hosted" || mode === "bare")) {
      await control("pin");
      await page.waitForTimeout(250);
      await page.locator('[data-panel-id="viewer"]').screenshot({path:process.env.SHOTS+mode+"-pin.png"});
    }
  }
  let retained;
  if(trial){
    retained={gpu:{},checks:[]};
    const wait=ms=>page.waitForTimeout(ms);
    const shot=label=>page.locator('[data-panel-id="viewer"]').screenshot({path:process.env.CHECK+label+".png"});
    if(process.env.PIN_SIGNAL){
      // Cross-builder control. Hold time constant in the signal query on a
      // disposable copy while keeping its other inputs and the kernel intact.
      for(const t of [0.15,0.73]){
        const result=await page.evaluate(async t=>{
          const d=JSON.parse(await window.__iron.save());
          const input=d.facets.query["#Q"].input.bind.replace(/^record\(t: [^,]+,/, "record(t: "+t+",");
          return window.__iron.edit(`<edit><set id="#P" value="false"/><set id="#Q" query.input="{= ${input}}"/></edit>`);
        },t);
        if(!result.ok)throw Error(JSON.stringify(result.errors));
        await wait(800);
        if(t===0.15){
          const old=await state();
          for(let i=0;i<3;i++){await state(trial==="stock"?"full":"reuse");await wait(80)}
          const now=await state();
          retained.inactive=now.inactive-old.inactive;
          if(!retained.inactive || now.hits!==old.hits)throw Error("Inactive view replayed");
          await state("pin");
        }
        await state("full");await wait(120);
        await shot("full-"+t);
        if(trial!=="stock"){
          const old=await state();
          for(let i=0;i<3;i++){await state("reuse");await wait(100)}
          if((await state()).hits===old.hits)throw Error("No pinned replay "+JSON.stringify([old,await state()]));
          await shot("reuse-"+t);
        }
      }
    }else if(process.env.CHECK && trial!=="stock"){
      const pair=async label=>{
        await state("freeze");
        for(let i=0;i<30 && !(await state()).frozen;i++)await wait(40);
        if(!(await state()).frozen) throw Error("Could not freeze "+label);
        await wait(100);await shot(label);
        const count=(await state()).references;
        await state("reference");await wait(180);
        if((await state()).references!==count+1)throw Error("Reference did not draw");
        await shot(label+"-ref");
        await state("resume");await wait(240);
      };
      await state("reuse");
      await wait(350);
      await pair("live");await pair("motion");
      const check=async(label,action)=>{
        const old=await state();
        await action();await wait(650);
        const now=await state();
        retained.checks.push({label,full:now.full-old.full,hits:now.hits-old.hits,camera:now.camera-old.camera});
        await pair(label);
      };
      await check("camera",()=>state("camera"));
      await check("return",()=>state("camera"));
      for(const [label,id,value] of [["length","#5",10.5],["cable","#A",1]]){
        await check(label,async()=>{
          const r=await page.evaluate(xml=>window.__iron.edit(xml),`<edit><set id="${id}" value="${value}"/></edit>`);
          if(!r.ok)throw Error(JSON.stringify(r.errors));
        });
      }
    }
    if(!process.env.CHECK)for(const path of trial==="stock"?["stock"]:["full","reuse"]){
      await state(path==="reuse"?"reuse":"full");
      await wait(500);
      if(!await state("start"))throw Error("No timestamp-query");
      await wait(1500);
      retained.gpu[path]=await state("stop");
    }
  }
  // Install WebGPU wrappers only after the CPU baseline.
  let validity;
  if(process.env.VALIDITY){
    if(!graph)throw Error("VALIDITY requires GRAPH_TRACE");
    if(process.env.SHOTS){
      for(const state of ["omit","normal"]){
        await control("validity",state);
        for(let j=0;j<2;j++){
          await page.waitForTimeout(400);
          await page.locator('[data-panel-id="viewer"]').screenshot({path:process.env.SHOTS+state+"-"+j+".png"});
        }
      }
    }
    await control("validity","normal");
    await page.waitForTimeout(500);
    await control("validity","start");
    await page.waitForTimeout(duration);
    validity=await control("validity");
    if(!validity.counts.frames)throw Error("No live phases");
    const edit=async ops=>{
      const r=await page.evaluate(xml=>window.__iron.edit(xml),`<edit>${ops}</edit>`);
      if(!r.ok)throw Error(JSON.stringify(r.errors));
      await page.waitForTimeout(850);
    };
    const set=(id,value)=>`<set id="${id}" value="${value}"/>`;
    await edit(set("#P",false));
    const diff=(a,b)=>Object.fromEntries(Object.entries(b).map(([k,v])=>[k,v-(a[k]??0)]));
    const read=async()=>{
      const {counts,cutawayHash}=await control("validity");
      return {trace:counts,cutawayHash,graph:(await control()).graph};
    };
    validity.edits=[];
    for(const wiring of ["original","nested","narrow"]){
      if(wiring!=="original"){
        // Same JS kernel. Project just its five inputs in a nested record.
        // This also changes scheduling because query::links recognizes
        // only top-level data references.
        const fields=["T","Th","Tc","eps","cable"].map(k=>`${k}: get(get(#B.query.value, 'data', record()), '${k}', 0)`);
        await edit(set("#6",1.2000000000000002)+set("#5",9.5)+set("#A",0));
        const data=wiring==="nested"
          ? "get(record(up: get(#B.query.value, 'data', record())), 'up', record())"
          : `record(${fields.join(", ")})`;
        await edit(`<set id="#J" query.input="{= record(d: ${data})}"/>`);
      }
      let before=await read();
      for(const [test,id,value] of [["idle"],["frequency","#6",2],["length","#5",10.5],["cable","#A",1]]){
        if(id)await edit(set(id,value));
        else await page.waitForTimeout(850);
        const after=await read();
        validity.edits.push({test,wiring,cutawayHash:after.cutawayHash,trace:diff(before.trace,after.trace),graph:diff(before.graph,after.graph)});
        before=after;
      }
    }
  }
  if (process.env.TRACE) {
    await browser.startTracing(page, {categories:["gpu","viz","cc","blink","toplevel","devtools.timeline","v8","disabled-by-default-v8.cpu_profiler"]});
    await page.waitForTimeout(3000);
    await Bun.write(process.env.TRACE, await browser.stopTracing());
  }
  // Untimed controls in the disposable browser only. Fractional placement
  // exercises ordinary texture replay, undo must restore the aligned composite.
  if (process.env.SHOTS && !probe) {
    for (const step of ["paused", "fractional", "restored"]) {
      await page.evaluate(async step => {
        if (step === "restored") await window.__iron.undo();
        else {
          const attr = step === "paused" ? 'id="#P" value="false"' : 'id="#d" transform2d.x="47.5"';
          const result = await window.__iron.edit("<edit><set "+attr+"/></edit>");
          if (!result.ok) throw Error(JSON.stringify(result.errors));
        }
      }, step);
      await page.waitForTimeout(550);
      await page.locator('[data-panel-id="viewer"]').screenshot({path:process.env.SHOTS+step+".png"});
    }
  }
  if (errors.length) throw Error(errors.join("\n"));
  const hash = bytes => createHash("sha256").update(bytes).digest("hex");
  console.log(JSON.stringify({...(process.env.CUTS && {headless:process.env.WINDOW !== "window"}),retained,validity,browser: browser.version(), gfx, dpr: Number(process.env.DPR ?? 1), camera, fixture:hash(fixture),
    wasm: hash(readFileSync((build ?? "src-ui/wasm/"+gfx)+"/ironfell_bg.wasm")), runs}));
} finally {
  await browser.close();
}
