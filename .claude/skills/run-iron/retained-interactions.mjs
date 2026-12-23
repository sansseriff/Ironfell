// Exercise real pointer routing through the normal iron_engine worker.
import { settled } from "./settled.mjs";
import assert from "node:assert/strict";
import { chromium } from "playwright-core";
const browser = await chromium.launch({
  executablePath: process.env.CHROME || "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  args: ["--use-angle=metal", "--enable-gpu", "--ignore-gpu-blocklist"],
});
try {
  const open = () => browser.newPage({viewport:{width:1800,height:1120},deviceScaleFactor:Number(process.env.DPR || 1)});
  let page=await open();
  const errors = [];
  const observe=()=>{
  page.on("pageerror", e => errors.push(String(e)));
  page.on("console", m => { if (/panicked at|GPUValidationError|uncaptured error/i.test(m.text())) errors.push(m.text()); });
  };
  observe();
  const base = process.env.BASE || "http://localhost:5173/Ironfell/";
  const cmd = c => page.evaluate(c=>window.__iron.command(c), c);
  const stats = () => cmd({op:"frame_stats"});
  const xml = () => page.evaluate(()=>window.__iron.view({fidelity:"full"}));
  const rect = id => page.locator(`[data-panel-id="${id}"]`).boundingBox();
  const drag = async (r,x,y,end,cancel=false) => {
    await page.mouse.move(r.x+x,r.y+y);
    await page.mouse.down();
    await page.mouse.move(r.x+end,r.y+y,{steps:10});
    if(cancel) await page.keyboard.press("Escape");
    await page.mouse.up();
    await page.waitForTimeout(200);
  };
  await page.goto(base+"?demo=scene");
  await page.waitForSelector("[data-timeline-column] [data-key=next]");
  assert.equal(await page.evaluate(()=>window.__iron.engine),"retained");
  const timeline=await rect("timeline");
  const rows=()=>cmd({op:"timeline_rows",panel:"timeline"});
  const data=await rows();
  const row=data.rows.find(r=>r.prop==="transform2d.x");
  const y=(row.y+data.row_h/2-data.y0)*data.zoom;
  const clock=async()=>(await cmd({op:"clock_read"})).t;
  await drag(timeline,300,20,420);
  assert.equal(await clock(),2.6);
  assert.match(await xml(),/name="square" x="700"/);
  await drag(timeline,300,y,400);
  assert.match(await xml(),/name="slide" start="1.5"/);
  await drag(timeline,510,y,560);
  assert.match(await xml(),/<key [^>]*t="2\.5" value="700"/);
  for(let i=0;i<2;i++)await page.keyboard.press("Meta+z");
  assert.match(await xml(),/name="slide" start="0.5"/);
  await cmd({op:"clock_set",fields:JSON.stringify({t:1})});
  const button=action=>page.locator(`[data-prop="transform2d.x"] [data-key="${action}"]`).first().click();
  await button("next");
  await page.waitForFunction(async()=> (await window.__iron.command({op:"clock_read"})).t===2.5);
  await cmd({op:"clock_set",fields:JSON.stringify({t:1.5})});
  for(const keyed of [true,false]){
    await button("toggle");
    await page.waitForFunction(async keyed=>(await window.__iron.command({op:"timeline_rows",panel:"timeline"})).rows.find(r=>r.prop==="transform2d.x").keyed===keyed,keyed);
  }
  console.log("PASS iron_engine scrub, retime, trim, undo, next and toggle");
  await page.close();
  page=await open();
  observe();
  await page.goto(base+"?demo=gallery");
  await page.waitForFunction(()=>window.__dock?.getPanel("pulses") && window.__iron?.engine==="retained");
  const activate=async id=>{
    await page.evaluate(id=>window.__dock.getPanel(id).api.setActive(),id);
    await page.waitForFunction(async id=>(await window.__iron.command({op:"frame_stats"})).views[id]>0,id);
    await page.waitForTimeout(700);
  };
  await activate("interference");
  const r=await rect("interference");
  const wavelength=async()=> (await xml()).match(/<slider[^>]*name="wavelength slider"[^>]*>/)[0];
  const before=await wavelength();
  assert.match(before,/value="633"/);
  const crop=()=>settled(page).then(()=>page.screenshot({clip:{x:r.x+30,y:r.y+60,width:700,height:475}}));
  const image=await crop();
  await drag(r,195,596,110);
  assert.match(await wavelength(),/x="40" y="584".*value="505"/);
  assert.ok(!image.equals(await crop()),"slider did not change linked visualization");
  await page.keyboard.press("Meta+z");
  await page.waitForTimeout(250);
  assert.equal(await wavelength(),before);
  await drag(r,195,596,85,true);
  assert.equal(await wavelength(),before);
  await settled(page);
  const idle=await stats();
  await page.waitForTimeout(350);
  assert.equal((await stats()).work.presents,idle.work.presents);
  await activate("pulses");
  const a=await stats();
  await page.waitForTimeout(1500);
  const b=await stats();
  const frames=b.views.pulses-a.views.pulses;
  const full=b.work.projections-a.work.projections;
  assert.ok(frames>5 && full<frames/2 && b.work.leaf_patches>a.work.leaf_patches,JSON.stringify({frames,full}));
  assert.deepEqual(errors,[]);
  console.log("PASS iron_engine slider, linked pixels, undo, cancel, sleep and Pulses",{frames,full});
}finally{await browser.close()}
