// TD-1. Two fast Wasm builds bundled with vite build --outDir <dir>.
// bun .claude/skills/run-iron/placement-input.mjs <vectors-dir> <candidate-dir>
import { chromium } from "playwright-core";
import assert from "node:assert/strict";
import { resolve } from "node:path";
const dirs = process.argv.slice(2);
assert.equal(dirs.length, 2);
const servers = dirs.map(dir => Bun.serve({
  hostname: "127.0.0.1", port: 0,
  fetch(req) {
    const path = new URL(req.url).pathname;
    if (!path.startsWith("/Ironfell/")) return new Response(null, {status:404});
    const file = Bun.file(resolve(dir, "." + path.slice(9) + (path.endsWith("/") ? "index.html" : "")));
    return new Response(file, {headers:{"Cross-Origin-Opener-Policy":"same-origin","Cross-Origin-Embedder-Policy":"require-corp"}});
  }
}));
const browser = await chromium.launch({
  executablePath: process.env.CHROME || "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  args:["--use-angle=metal","--enable-gpu","--ignore-gpu-blocklist"],
});
// Decide on twelve clean pairs. Reject both halves on process overlap,
// regardless of the measured times. Never log other processes' arguments.
const rounds = 12;
function busy() {
  const ps = Bun.spawnSync(["ps", "-Aww", "-o", "ppid=,ucomm=,args="]);
  assert.equal(ps.exitCode, 0);
  const found = new Set();
  for (const line of ps.stdout.toString().split("\n")) {
    const match = line.trim().match(/^(\d+)\s+(rustc|cargo|iron-native|Google Chrome|Chromium|chrome|headless_shell)\s+(.*)$/);
    if (!match) continue;
    const [, parent, command, args] = match;
    if (/^(rustc|cargo|iron-native)$/.test(command)) found.add(command);
    else if (+parent !== process.pid && !args.includes("--type=") &&
        /--(headless|enable-automation|remote-debugging-pipe)|headless_shell/.test(args)) found.add("test Chrome");
  }
  return [...found];
}
let discarded = 0;
const gates = [];
const median = values => {
  const a = values.toSorted((x,y)=>x-y);
  return (a[Math.floor(a.length/2)] + a[Math.floor((a.length-1)/2)])/2;
};
const errors = [];
try {
  console.log("iron_engine WebGPU Chrome", browser.version(), dirs);
  const pages = [];
  for (const server of servers) {
    const p = await browser.newPage({viewport:{width:1680,height:1000}, deviceScaleFactor:2});
    p.on("pageerror", e=>{errors.push(String(e));console.error(String(e))});
    p.on("console", m=>{if (/panicked|GPUValidationError/i.test(m.text())) errors.push(m.text())});
    await p.goto(new URL("Ironfell/?demo&layout=default&runtime=worker",server.url).href);
    await p.waitForFunction(()=>window.__documentOpened && __iron.engine==="retained" && crossOriginIsolated);
    const doc = JSON.parse(await p.evaluate(()=>__iron.save()));
    console.log(doc.schema, Object.keys(Object.values(doc.facets.transform3d)[0]));
    pages.push(p);
  }
  for (const [panel,x,y,to] of [["heatsink",1197,236,1330],["cantileverbeam",1405,360,1250]]) {
    const results = [[],[]];
    const sample = async (round, i) => {
      const p = pages[i];
      await p.bringToFront();
      await p.evaluate(id=>__dock.getPanel(id).api.setActive(),panel);
      await p.waitForTimeout(round ? 250 : 1200);
      const box = await p.locator(`[data-panel-id="${panel}"]`).boundingBox();
      const c = await p.evaluate(panel=>__iron.command({op:"view_camera",panel}),panel);
      const at = u=>[box.x+box.width/2+(u-c.x)*c.zoom,box.y+box.height/2+(y-c.y)*c.zoom];
      const stats = ()=>p.evaluate(()=>__iron.command({op:"frame_stats"}));
      await p.mouse.move(...at(x));
      await p.mouse.down();
      await p.waitForTimeout(150);
      const before = await stats();
      for(let j=1;j<=48;j++) {
        await p.mouse.move(...at(x+(to-x)*j/48));
        await p.waitForTimeout(32);
      }
      await p.waitForTimeout(150);
      const after = await stats();
      const delta = k=>after.work[k]-before.work[k];
      const draws = after.views[panel]-before.views[panel];
      const ms = delta("graph_ms")/draws;
      const row = {panel,round,i,draws,ms,collect:delta("model_collect_ms")/draws,asks:delta("asks"),rows:delta("object_rows"),instances:delta("instances_3d")};
      await p.keyboard.press("Escape");
      await p.mouse.up();
      await p.waitForTimeout(300);
      assert.deepEqual(errors,[]);
      return row;
    };
    let since = Date.now();
    for (let round=0; round<=rounds;) {
      let waiting = false;
      for (let other; (other = busy()).length;) {
        if (!waiting) console.log("waiting for", other.join(", "));
        waiting = true;
        assert.ok(Date.now()-since < 900000, "no clean window in 15 minutes");
        await Bun.sleep(1000);
      }
      const overlap = new Set();
      const check = () => busy().forEach(name => overlap.add(name));
      const timer = setInterval(check, 500);
      const pair = [];
      try {
        for (const i of (round%2 ? [0,1] : [1,0])) pair.push(await sample(round,i));
      } finally {
        clearInterval(timer);
        check();
      }
      if (overlap.size) {
        console.log("discarded pair", ++discarded, panel, round, [...overlap]);
        assert.ok(Date.now()-since < 900000, "no clean window in 15 minutes");
        continue;
      }
      for (const row of pair) {
        console.log(JSON.stringify(row));
        assert.ok(row.draws>25 && row.asks>25 && row.instances>0);
        if (round) results[row.i].push(row.ms);
      }
      since = Date.now();
      round++;
    }
    const [old,now] = results.map(median);
    const ratios = results[1].map((v,i)=>v/results[0][i]);
    const growth = (median(ratios)-1)*100;
    const spread = Math.max(...results[0].map(v=>Math.abs(v/old-1)*100));
    const verdict = spread>6 ? "INVALID" : growth>5 ? "FAIL" : "PASS";
    console.log(panel, "median ms/draw", old, now, "median paired growth %", growth,
      "largest baseline deviation %", spread, verdict);
    gates.push(verdict);
  }
  console.log("discarded pairs",discarded);
  if (gates.includes("INVALID")) process.exitCode = 2;
  else if (gates.includes("FAIL")) process.exitCode = 1;
} finally {
  await browser.close();
  servers.forEach(s=>s.stop(true));
}
