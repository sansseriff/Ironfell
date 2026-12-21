// Run against the ordinary retained dev server. No benchmark worker or fixture.
import { readFileSync } from "node:fs";
import assert from "node:assert/strict";
import { chromium } from "playwright-core";
const browser = await chromium.launch({
  executablePath: process.env.CHROME || "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  args: ["--use-angle=metal", "--enable-gpu", "--ignore-gpu-blocklist"],
});
try {
  const page = await browser.newPage({ viewport: { width: 1680, height: 1000 }, deviceScaleFactor: Number(process.env.DPR || 1) });
  const errors = [], wasm = [];
  page.on("pageerror", e => errors.push(String(e)));
  page.on("console", m => { if (/panicked at|GPUValidationError|uncaptured error/i.test(m.text())) errors.push(m.text()); });
  page.on("response", r => {
    const path = new URL(r.url()).pathname;
    if (path.endsWith("/ironfell_bg.wasm") && r.headers()["content-type"]?.includes("application/wasm")) wasm.push(path);
  });
  await page.goto((process.env.BASE || "http://localhost:5173/Ironfell/") + "?demo&showcase=0");
  await page.waitForFunction(() => window.__iron?.protocolState().version > 0 && window.__dock);
  const cmd = c => page.evaluate(c => window.__iron.command(c), c);
  const camera = panel => cmd({ op: "view_camera", panel });
  const waitView = (panel, visible) => page.waitForFunction(async ([panel, visible]) =>
    (await window.__iron.command({ op: "view_camera", panel })).ok === visible, [panel, visible]);
  await waitView("viewer", true);
  assert.equal(await page.evaluate(() => window.__iron.engine), "retained");
  assert.equal(wasm.length, 1);
  assert.match(wasm[0], /\/retained\//);
  const xml = () => page.evaluate(() => window.__iron.view({ fidelity: "full" }));
  const node = (await xml()).match(/<rect id="([^"]+)" name="square"/)[1];
  assert.ok((await cmd({ op: "select", items_json: JSON.stringify([{ node }]), mode: "replace" })).ok);
  const counters = () => cmd({ op:"frame_stats" });
  await page.waitForTimeout(900);
  const initial = await counters();
  const cropViewer = () => page.screenshot({clip:{x:380,y:150,width:810,height:480}});
  const original = await cropViewer();
  const set = await cmd({ op: "inspect_set", node, leaf: "transform2d.x", text: "551" });
  assert.ok(set.ok, JSON.stringify(set));
  assert.match(await xml(), /name="shadow" x="651"/);
  await page.waitForTimeout(250);
  const edited = await counters();
  assert.equal(edited.work.leaf_patches-initial.work.leaf_patches,2);
  assert.equal(edited.work.projections,initial.work.projections);
  assert.ok(!original.equals(await cropViewer()), "edit did not change pixels");
  await page.keyboard.press("Meta+z");
  await page.waitForTimeout(250);
  assert.ok(original.equals(await cropViewer()), "undo differed from initial pixels");
  assert.match(await xml(), /name="square" x="500"/);
  await page.keyboard.press("Meta+Shift+z");
  assert.match(await xml(), /name="square" x="551"/);
  await page.evaluate(() => window.__dock.addPanel({
    id: "spatial", component: "view", title: "Spatial",
    params: { spec: { source: "assembly", notation: "composition" } },
    position: { referencePanel: "viewer", direction: "right" },
  }).api.setActive());
  await waitView("spatial", true);
  await page.waitForTimeout(400);
  const left = await camera("viewer"), right = await camera("spatial");
  assert.equal(left.dims, "2d");
  assert.equal(right.dims, "3d");
  const startPan = await counters();
  const leftPixels = () => page.screenshot({clip:{x:360,y:90,width:450,height:550}});
  const fresh = await leftPixels();
  await page.mouse.move(500, 280);
  await page.mouse.wheel(30, 40);
  await page.waitForTimeout(200);
  assert.notEqual(left.x, (await camera("viewer")).x);
  assert.ok(!fresh.equals(await leftPixels()), "pan did not change pixels");
  await page.mouse.wheel(-30,-40);
  await page.waitForTimeout(200);
  assert.ok(fresh.equals(await leftPixels()), "reverse pan differed from fresh view");
  await page.keyboard.down("Control");
  await page.mouse.wheel(0, -50);
  await page.keyboard.up("Control");
  await page.waitForTimeout(200);
  const moved = await camera("viewer");
  assert.ok(moved.zoom > left.zoom);
  assert.deepEqual(await camera("spatial"), right);
  const zoomed = await counters();
  assert.equal(zoomed.views.spatial,startPan.views.spatial);
  assert.equal(zoomed.work.projections,startPan.work.projections);
  assert.equal(zoomed.work.rebuilds,startPan.work.rebuilds);
  await page.mouse.move(1050, 300);
  await page.mouse.down();
  await page.mouse.move(1150, 300, { steps: 8 });
  await page.mouse.up();
  await page.waitForTimeout(150);
  assert.notEqual((await camera("spatial")).orbit, right.orbit);
  assert.deepEqual(await camera("viewer"), moved);
  assert.equal((await counters()).views.viewer,zoomed.views.viewer);
  await page.setViewportSize({ width: 1500, height: 900 });
  await page.waitForTimeout(400);
  assert.notEqual((await camera("viewer")).x, moved.x);
  if (process.env.SHOT) await page.screenshot({ path: process.env.SHOT });
  await page.evaluate(() => window.__dock.getPanel("spatial").api.close());
  await waitView("spatial", false);
  assert.match(await xml(), /name="shadow" x="651"/);
  if (process.env.COAX_FIXTURE) {
    await page.evaluate(doc => window.__iron.load(doc), readFileSync(process.env.COAX_FIXTURE, "utf8"));
    await page.waitForFunction(async () =>
      (await window.__iron.command({ op: "view_camera", panel: "viewer" })).composition === "#1");
    await page.waitForTimeout(1800);
    const crop = () => page.screenshot({ clip: { x: 410, y: 190, width: 650, height: 250 } });
    const before = await crop();
    const warm = await counters();
    const baseline = warm.views.viewer;
    await page.waitForTimeout(500);
    const active = await counters();
    assert.equal(active.work.projections,warm.work.projections);
    assert.equal(active.work.rebuilds,warm.work.rebuilds);
    assert.equal(active.work.patches-warm.work.patches,4*(active.views.viewer-baseline));
    assert.ok(active.views.viewer > baseline + 2, "Coax stopped updating");
    assert.ok(!before.equals(await crop()), "Coax pixels stayed frozen");
    if (process.env.SHOT) await page.screenshot({ path: process.env.SHOT + ".coax.png" });
    console.log("PASS live Coax document replacement and continued draws");
  }
  await page.goto((process.env.BASE || "http://localhost:5173/Ironfell/") + "?new=empty&showcase=0");
  await page.waitForFunction(() => window.__iron?.code && window.__documentOpened && window.__iron.scope().current);
  const result = await page.evaluate(() => window.__iron.code.run(`
    const page = (await iron.index()).compositions.find(c => c.dims === '2d').id;
    const tx = await iron.tx();
    tx.createParam(page, "RetainedCheck", 123);
    const r = await tx.commit("Retained SDK check");
    if (!r.ok) throw Error(JSON.stringify(r.errors));
    return page;
  `));
  assert.ok(result.ok, JSON.stringify(result));
  assert.match(await xml(), /RetainedCheck/);
  // The same rectangular clip on adjacent siblings, then a nested ellipse.
  // The red and blue rectangles extend beyond both clipping boundaries.
  const clipped = await page.evaluate(id => window.__iron.edit(`<edit>
    <group in="${id}" id="$outer" x="120" y="100"/>
    <add id="$outer" group_clip.enabled="true" group_clip.shape="rect" group_clip.w="100" group_clip.h="80"/>
    <rect in="$outer" x="-30" y="-20" w="160" h="60" color="#ff0000"/>
    <rect in="$outer" x="-30" y="40" w="160" h="60" color="#ff0000"/>
    <group in="$outer" id="$inner" x="10" y="0"/>
    <add id="$inner" group_clip.enabled="true" group_clip.shape="ellipse" group_clip.w="80" group_clip.h="80"/>
    <rect in="$inner" x="-20" y="-20" w="120" h="120" color="#0000ff"/>
  </edit>`),result.returned);
  assert.ok(clipped.ok, JSON.stringify(clipped));
  await page.waitForTimeout(500);
  const clipPixels = () => page.screenshot({clip:{x:390,y:90,width:260,height:190}});
  const still = await clipPixels();
  const area = await page.evaluate(async data=>{
    const image = await createImageBitmap(await (await fetch("data:image/png;base64,"+data)).blob());
    const c = new OffscreenCanvas(image.width,image.height).getContext("2d");
    c.drawImage(image,0,0);
    const p=c.getImageData(0,0,image.width,image.height).data;
    let red=0, blue=0;
    for(let i=0;i<p.length;i+=4){
      if(p[i]>245 && p[i+1]<10 && p[i+2]<10) red++;
      if(p[i]<10 && p[i+1]<10 && p[i+2]>245) blue++;
    }
    return [red,blue].map(n=>n/devicePixelRatio**2);
  },still.toString("base64"));
  assert.ok(Math.abs(area[0]+area[1]-8000)<250 && Math.abs(area[1]-Math.PI*1600)<200,JSON.stringify(area));
  await page.mouse.move(520,220);
  const prior = await counters();
  await page.mouse.wheel(12, 4);
  await page.waitForTimeout(180);
  assert.ok(!still.equals(await clipPixels()));
  await page.mouse.wheel(-12, -4);
  await page.waitForTimeout(180);
  assert.ok(still.equals(await clipPixels()));
  assert.equal((await counters()).work.pan_replays-prior.work.pan_replays,2);
  assert.deepEqual(errors, []);
  console.log("PASS", wasm[0], "inspector, binding, history, pan, orbit, resize, close");
} finally {
  await browser.close();
}
