// Drive the actual editor in disposable contexts. Only the session document changes.
// BASE=http://localhost:5379/Ironfell/ bun .claude/skills/run-iron/retained-fourier.mjs
import assert from "node:assert/strict";
import { chromium } from "playwright-core";
import { mkdirSync, writeFileSync } from "node:fs";
import { gzipSync } from "node:zlib";

const root = process.env.OUT || ".agents/fourier";
mkdirSync(root, {recursive:true});
const browser = await chromium.launch({
  executablePath: process.env.CHROME || "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  args:["--use-angle=metal", "--enable-gpu"],
});
const dpr = Number(process.env.DPR || 2);
const summary = [];
try {
  for (const [i, timeline] of [true,false,false,true].entries()) {
    const p = await browser.newPage({viewport:{width:1800,height:1120},deviceScaleFactor:dpr});
    const errors = [];
    p.on("pageerror", e=>errors.push(String(e)));
    await p.goto(new URL("?demo=gallery&runtime=worker",process.env.BASE || "http://localhost:5379/Ironfell/").href);
    await p.waitForFunction(()=>window.__documentOpened && window.__iron?.protocolState().version>0 && window.__dock?.getPanel("fourier") && window.__iron?.engine==="retained");
    await p.evaluate(show=>{
      window.__dock.getPanel("fourier").api.setActive();
      if (!show) window.__dock.getPanel("timeline").api.close();
    },timeline);
    await p.waitForTimeout(1100);
    const cmd = c=>p.evaluate(c=>window.__iron.command(c),c);
    const clock = fields=>cmd({op:"clock_set",fields:JSON.stringify(fields)});
    const trace = action=>p.evaluate(a=>window.__iron.rawDocumentCall("frame_trace",[a,"fourier"]),action);
    const edit = async xml=>{
      const result = await p.evaluate(x=>window.__iron.edit("<edit>"+x+"</edit>"),xml);
      assert.ok(result.ok,JSON.stringify(result));
    };
    const xml = await p.evaluate(()=>window.__iron.view({fidelity:"full"}));
    const id = (kind,name)=>xml.match(new RegExp('<'+kind+' id="([^"]+)" name="'+name+'"'))[1];
    const page = id("composition","fourier"), slider = id("slider","t slider"), plot = id("entity","partial sum plot");
    assert.equal((await cmd({op:"clock_read"})).page,page);
    await edit(`<clip in="${page}" id="$play" name="play t" start="0" prop="slider.value">
      <key t="0" value="0" easing="linear"/><key t="2" value="2" easing="linear"/>
      </clip><link from="$play" to="${slider}" rel="animates"/>`);
    for (const moving of i<2 ? [true,false] : [false,true]) {
      if (!moving || i>=2) await edit(`<set id="${plot}" cursor="${moving ? "{= "+slider+".slider.value}" : "0.36"}"/>`);
      assert.ok((await clock({playing:true,t:0,loop_in:0,loop_out:2})).ok);
      await p.waitForTimeout(650);
      const modes = timeline && moving && i===0 ? ["closed","start","detail"] : ["start"];
      for (const mode of modes) {
        const label = [i,timeline?"timeline":"solo",moving?"cursor":"fixed",mode].join("-");
        const before = await cmd({op:"frame_stats"});
        await p.evaluate(()=>{
          window.__lastProbeStats=null;
          window.__probeReset();
          window.times=[];
          window.raf=requestAnimationFrame(function sample(t){
            window.times.push(t);
            window.raf=requestAnimationFrame(sample);
          });
        });
        const ticks = [];
        if (mode!=="closed") await trace(mode);
        const until = performance.now()+(mode==="detail"?1600:6000);
        do {
          await p.waitForTimeout(500);
          if (mode!=="closed") {
            const [batch,lost] = await trace("read");
            assert.equal(lost,0);
            ticks.push(...batch);
          }
        } while(performance.now()<until);
        if (mode!=="closed") {
          const [batch,lost] = await trace("stop");
          assert.equal(lost,0);
          ticks.push(...batch);
        }
        const times = await p.evaluate(()=>{
          cancelAnimationFrame(window.raf);
          window.__probe();
          return window.times;
        });
        await p.waitForFunction(()=>window.__lastProbeStats);
        const probe = await p.evaluate(()=>window.__lastProbeStats);
        const after = await cmd({op:"frame_stats"});
        const frames = after.views.fourier-before.views.fourier;
        const timelineFrames = (after.views.timeline||0)-(before.views.timeline||0);
        assert.ok(frames>30 && (timeline ? timelineFrames>30 : !timelineFrames),JSON.stringify({frames,timelineFrames}));
        const asks = after.work.asks-before.work.asks;
        assert.equal(asks,0,label);
        const projections=after.work.projections-before.work.projections;
        assert.equal(projections,0,JSON.stringify({label,projections,reasons:ticks.flatMap(t=>t.render.filter(r=>r.startsWith("Project "))).slice(0,4)}));
        const row = {engine:"iron_engine",label,dpr,frames,timelineFrames,asks,projections,probe:probe.tickMs};
        summary.push(row);
        console.log(JSON.stringify(row));
        writeFileSync(root+"/"+label+".json.gz",gzipSync(JSON.stringify({...row,browser:browser.version(),before,after,times,ticks,probe})));
      }
      await clock({playing:false});
    }
    assert.deepEqual(errors,[]);
    await p.close();
  }
  writeFileSync(root+"/summary.json",JSON.stringify(summary,null,2));
} finally {await browser.close()}
