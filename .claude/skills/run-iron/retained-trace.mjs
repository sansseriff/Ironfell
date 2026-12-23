// Real slider motion and inspector exports with and without the worker hold.
import assert from "node:assert/strict";
import {chromium} from "playwright-core";
const browser=await chromium.launch({executablePath:process.env.CHROME || "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",args:["--use-angle=metal","--enable-gpu"]});
try {
  for (const [runtime,hold,dpr] of [["worker","auto",2],["worker","off",1],["main","off",1],["worker","unisolated",1],["worker","busy",1]]) {
    const p=await browser.newPage({viewport:{width:1800,height:1120},deviceScaleFactor:dpr});
    const errors=[];
    p.on("pageerror",e=>errors.push(String(e)));
    p.setDefaultTimeout(8000);
    await p.addInitScript(()=>localStorage.setItem("iron.settings.v1",JSON.stringify({developer:true})));
    if(hold==="unisolated") await p.route("**/*",async route=>{
      if(!route.request().isNavigationRequest()) return route.continue();
      const response=await route.fetch();
      const headers=response.headers();
      delete headers["cross-origin-embedder-policy"];
      await route.fulfill({response,headers});
    });
    await p.goto((process.env.BASE||"http://localhost:5173/Ironfell/")+"?demo=gallery&runtime="+runtime+"&frameHold="+(hold==="busy"?"off&workerTickBusy=26":hold));
    assert.equal(await p.evaluate(()=>crossOriginIsolated),hold!=="unisolated");
    await p.waitForFunction(()=>window.__documentOpened && window.__iron?.protocolState().version>0 && window.__dock?.getPanel("refraction")&&window.__iron?.engine==="retained");
    await p.evaluate(()=>window.__dock.getPanel("refraction").api.setActive());
    await p.waitForTimeout(1200);
    const panel=p.locator('[data-panel-id="refraction"]');
    if (!await panel.locator("[data-fps]").count()) {
      await p.locator('button[aria-label="Composition settings"]:visible').first().click();
      await p.locator("[data-show-fps]").first().click();
    }
    const toggle=p.locator("[data-frame-graph-toggle]:visible").first();
    if(process.env.OVERHEAD) {
      await compare(p,panel,toggle);
      break;
    }
    await toggle.click();
    const box=p.locator("[data-frame-inspector]");
    const action=name=>box.getByRole("button",{name,exact:true}).click();
    await box.waitFor();
    const stats=()=>p.evaluate(()=>window.__iron.command({op:"frame_stats"}));
    await p.waitForTimeout(550);
    const idle=await stats();
    await p.waitForTimeout(650);
    assert.equal((await stats()).ticks,idle.ticks,"inspector woke engine");
    await action("Trace reads");
    if(hold==="busy") {
      await action("Catch bursts");
      await p.waitForTimeout(400);
    }
    const r=await panel.boundingBox();
    await p.mouse.move(r.x+708,r.y+472);
    await p.mouse.down();
    await p.mouse.move(r.x+805,r.y+472,{steps:35});
    await p.mouse.up();
    await p.waitForTimeout(500);
    console.log(runtime,hold,(await box.innerText()).slice(0,280),errors);
    if(hold==="busy") await box.getByText(/within 100 ms · median/).waitFor();
    else await box.locator(".plot").click();
    await action("Slowest");
    if(process.env.SHOTS) await box.screenshot({path:process.env.SHOTS+runtime+hold+".png"});
    const download=p.waitForEvent("download");
    await action("Export");
    const data=await Bun.file(await (await download).path()).json();
    const edits=data.ticks.filter(t=>t.changed && t.render.some(r=>r.startsWith("Redraw refraction")));
    assert.equal(data.runtime,runtime);
    assert.ok(data.pages.length);
    assert.equal(!!data.holds.length,hold==="auto");
    assert.ok(edits.length && edits.some(t=>t.graph.length && t.changes.length && t.render.length));
    assert.ok(edits.every(t=>t.ms>=0&&t.ms<500&&t.at<=data.end));
    if(runtime==="worker") assert.ok(edits.some(t=>t.input[3]));
    assert.ok(data.ticks.every(t=>t.graph.length<=48 && t.changes.length<=24));
    assert.ok(edits.every(t=>!t.work.asks && !t.work.projections && t.work.leaf_patches),JSON.stringify(edits.find(t=>t.work.asks || t.work.projections || !t.work.leaf_patches)?.render));
    console.log("iron_engine",edits.length,"edits",edits[0].render,edits[0].graph.slice(-3));
    await action("Resume");
    await toggle.click();
    await box.waitFor({state:"detached"});
    if (hold==="busy") {
      await toggle.click();
      await action("Trace reads"); // back to light mode
      await action("Auto-save >5 ms");
      await toggle.click();
      await box.waitFor({state:"detached"});
      await p.mouse.move(r.x+805,r.y+472);
      await p.mouse.down();
      await p.mouse.move(r.x+708,r.y+472,{steps:35});
      await p.mouse.up();
      await p.waitForTimeout(550);
      await toggle.click();
      const saved=box.getByRole("button",{name:/Export saved \([1-9]/});
      await saved.waitFor();
      await action("Auto-save >5 ms");
      await p.reload();
      await p.waitForFunction(()=>window.__documentOpened && window.__dock?.getPanel("refraction"));
      await p.evaluate(()=>window.__dock.getPanel("refraction").api.setActive());
      await p.waitForTimeout(900);
      if (!await panel.locator("[data-fps]").count()) {
        await p.locator('button[aria-label="Composition settings"]:visible').first().click();
        await p.locator("[data-show-fps]").first().click();
      }
      await toggle.click();
      const file=p.waitForEvent("download");
      await saved.click();
      const report=await Bun.file(await (await file).path()).json();
      assert.equal(report.thresholdMs,5);
      assert.ok(report.windows.length && report.windows.length<=64);
      assert.ok(report.windows.every(w=>!w.detail));
      const peaks=report.windows.flatMap(w=>w.ticks.filter(t=>w.slow.includes(t.tick)));
      assert.ok(peaks.length && peaks.every(t=>t.ms>5));
      console.log("iron_engine archive",report.windows.length,peaks.length,peaks.map(t=>t.interaction).filter(Boolean).slice(0,2));
      assert.ok(peaks.some(t=>t.interaction?.includes("refraction · slider") && t.interaction.includes("slider.value") && t.changes.length));
      assert.ok(report.windows.some(w=>w.interactions.some(e=>e.action==="pointerdown")));
      await action("Clear saved");
      await box.getByText("Export saved (0)").waitFor();
      // Verify eviction in this disposable origin, independently of frame timing.
      const bounds = await p.evaluate(async () => {
        const {archive} = await import("/Ironfell/src-ui/runtime/frame_archive.ts");
        for (let i=0;i<66;i++) await archive("save",{i});
        const {records} = await archive("export");
        await archive("clear");
        return [records.length,JSON.parse(records[0]).i,JSON.parse(records.at(-1)).i];
      });
      assert.deepEqual(bounds,[64,2,65]);
    }
    assert.deepEqual(errors,[]);
    await p.close();
  }
} finally { await browser.close(); }

// Measure with the existing independent adapter timer, including the end of the tick.
async function compare(p,panel,toggle) {
  await p.keyboard.press("Escape");
  const r=await panel.boundingBox();
  const trace=action=>p.evaluate(action=>window.__iron.rawDocumentCall("frame_trace",[action,"bench"]),action);
  const modes=["off","start","visible","detail"];
  for(const mode of ["warm",...modes,...[...modes].reverse(),...modes]) {
    const recording=mode==="start" || mode==="detail";
    if(recording) await trace(mode);
    if(mode==="visible") await toggle.click();
    const y=r.y+472;
    await p.mouse.move(r.x+708,y);
    await p.mouse.down();
    await p.waitForTimeout(80);
    const redraws=()=>p.evaluate(async()=> (await window.__iron.command({op:"frame_stats"})).views.refraction);
    const before=await redraws();
    await p.evaluate(()=>{window.__lastProbeStats=null;window.__probeReset()});
    for(const dx of [800,620,708]) await p.mouse.move(r.x+dx,y,{steps:24});
    await p.mouse.up();
    await p.waitForTimeout(70);
    await p.evaluate(()=>window.__probe());
    await p.waitForFunction(()=>window.__lastProbeStats);
    const stats=await p.evaluate(()=>window.__lastProbeStats);
    const count=await redraws()-before;
    if(mode!=="warm") assert.ok(count>55,"drag missed slider");
    console.log("iron_engine",mode,count,stats.frames,JSON.stringify(stats.tickMs));
    if(recording) await trace("stop");
    if(mode==="visible") await toggle.click();
  }
}
