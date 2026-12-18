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
  await page.goto((process.env.BASE ?? "http://localhost:5173/Ironfell/") + "?demo&showcase=0&gfx="+gfx);
  await page.waitForFunction(() => window.__iron && window.__documentOpened && !document.querySelector(".loading"), null, {timeout:60000});
  await page.evaluate(async data => {
    await window.__iron.load(data);
    window.__dock.getPanel("viewer").api.setActive();
  }, fixture);
  await page.waitForTimeout(3500);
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
  const modes = graph ? ["bevy"] : probe ? ["bevy", process.env.MSAA ? "msaa" : "live", "hosted", "bare", "direct"] : [null];
  const runs = [];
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
    if (probe && process.env.CUTS) {
      if (mode !== "bare") continue;
      const {measure} = await import("./replay-cpu.mjs");
      await measure({page,control,cpu,duration,runs});
      break;
    }
    for (let i = 0; i < Number(process.env.RUNS ?? 3); ++i) {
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
      runs.push({...(graph && {reuse,graph:delta("graph"),answers:delta("answers")}),...(probe && {mode,submitted,bytes:after.bytes-before.bytes,scene:after.scene,size:after.size}),elapsed, frames, cpuPerRender, ms, phases, schedules, commands, drawn, raster});
      console.error({frames, cpuPerRender, ms, frame: phases.frame, changed: phases.changed_frame});
    }
    if (process.env.SHOTS && (mode === "hosted" || mode === "bare")) {
      await control("pin");
      await page.waitForTimeout(250);
      await page.locator('[data-panel-id="viewer"]').screenshot({path:process.env.SHOTS+mode+"-pin.png"});
    }
  }
  if (process.env.TRACE) {
    await browser.startTracing(page, {categories:["gpu","viz","cc","blink","toplevel","devtools.timeline","v8","disabled-by-default-v8.cpu_profiler"]});
    await page.waitForTimeout(3000);
    await Bun.write(process.env.TRACE, await browser.stopTracing());
  }
  // Untimed controls in the disposable browser only. Fractional placement
  // exercises normal Vello replay, undo must restore the aligned composite.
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
  console.log(JSON.stringify({...(process.env.CUTS && {headless:process.env.WINDOW !== "window"}),browser: browser.version(), gfx, dpr: Number(process.env.DPR ?? 1), camera, fixture:hash(fixture),
    wasm: hash(readFileSync("src-ui/wasm/"+gfx+"/ironfell_bg.wasm")), runs}));
} finally {
  await browser.close();
}
