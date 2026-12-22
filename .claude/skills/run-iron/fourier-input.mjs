// Interactive complement to retained-fourier. One disposable context per run.
import assert from "node:assert/strict";
import {chromium} from "playwright-core";
import {mkdirSync,writeFileSync} from "node:fs";
import {gzipSync} from "node:zlib";
const out=process.env.OUT || ".agents/fourier-input";
mkdirSync(out,{recursive:true});
const b=await chromium.launch({executablePath:process.env.CHROME||"/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",args:["--use-angle=metal","--enable-gpu"]});
try {
  const p=await b.newPage({viewport:{width:2560,height:1440},deviceScaleFactor:2});
  const errors=[];
  p.on("pageerror",e=>errors.push(String(e)));
  await p.goto(new URL("?demo&runtime=worker",process.env.BASE||"http://localhost:5379/Ironfell/").href);
  await p.waitForFunction(()=>window.__documentOpened && window.__iron?.protocolState().version>0 && window.__dock?.getPanel("fourier")&&window.__iron?.engine==="retained");
  await p.evaluate(()=>window.__dock.getPanel("fourier").api.setActive());
  await p.waitForTimeout(1200);
  const r=await p.locator('[data-panel-id="fourier"]').boundingBox();
  const w=p.workers().find(w=>w.url().includes("src-ui/worker.ts"));
  const stats=()=>p.evaluate(()=>window.__iron.command({op:"frame_stats"}));
  const trace=a=>p.evaluate(a=>window.__iron.rawDocumentCall("frame_trace",[a,"drag"]),a);
  for (const [name,y,start,ds] of [["time",622,90,[286,55,280]],["N",552,130,[287,55,288]],["time24",622,280,[55,285,55]],["sandbox",622,55,[285,55]]]) {
    if(name==="sandbox") await w.evaluate(()=>globalThis.__ironModelTrace.start());
    await p.mouse.move(r.x+start,r.y+y);
    await p.mouse.down();
    await p.waitForTimeout(120);
    const before=await stats(),ticks=[];
    await trace("start");
    for(const x of ds){
      await p.mouse.move(r.x+x,r.y+y,{steps:name==="N"?48:82});
      const [batch,lost]=await trace("read");
      assert.equal(lost,0);
      ticks.push(...batch);
    }
    await p.mouse.up();
    await p.waitForTimeout(250);
    const after=await stats();
    ticks.push(...(await trace("stop"))[0]);
    const jobs=name==="sandbox"?await w.evaluate(()=>globalThis.__ironModelTrace.take().filter(e=>e.k==="eval")):[];
    const frames=after.views.fourier-before.views.fourier;
    assert.ok(frames>30);
    const edits=ticks.filter(t=>t.render.some(r=>r.startsWith("Redraw fourier")));
    const ms=edits.map(t=>t.ms).sort((a,b)=>a-b);
    const pct=q=>ms[Math.floor((ms.length-1)*q)].toFixed(2);
    const diff=k=>after.work[k]-before.work[k];
    if(name==="N") {
      assert.ok(diff("asks")>0);
      assert.equal(diff("projections"),0);
      assert.ok(diff("row_inserts")>0 && diff("row_removals")>0 && diff("row_reuses")>0);
    }
    else {assert.equal(diff("asks"),0);assert.equal(diff("projections"),0);assert.equal(jobs.length,0);}
    const gaps=edits.slice(1).map((t,i)=>t.at-edits[i].at);
    console.log("iron_engine",name,frames,pct(.5),pct(.95),pct(1),"over33",ms.filter(m=>m>33).length,"gaps>33",gaps.filter(g=>g>33).length,"asks",diff("asks"),"full",diff("projections"),"bytes/draw",Math.round(diff("batch_bytes")/frames),"jobs",jobs.length,jobs[0]?.inputBytes,jobs[0]?.bytes);
    writeFileSync(out+"/"+name+".json.gz",gzipSync(JSON.stringify({before,after,ticks,jobs})));
    await p.screenshot({path:out+"/"+name+".png",clip:r});
  }
  assert.deepEqual(errors,[]);
} finally {await b.close()}
