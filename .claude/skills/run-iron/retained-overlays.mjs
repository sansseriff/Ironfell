// Run against the ordinary retained dev server. No benchmark worker or fixture.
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
  const waitView = (panel, visible) => page.waitForFunction(async ([panel, visible]) =>
    (await window.__iron.command({ op: "view_camera", panel })).ok === visible, [panel, visible]);
  await waitView("viewer", true);
  assert.equal(await page.evaluate(() => window.__iron.engine), "retained");
  assert.equal(wasm.length, 1);
  assert.match(wasm[0], /\/retained(-small)?\//);
  const xml = () => page.evaluate(() => window.__iron.view({ fidelity: "full" }));
  const node = (await xml()).match(/<rect id="([^"]+)" name="square"/)[1];
  const r = await page.locator('[data-panel-id="viewer"]').boundingBox();
  const shot = () => page.screenshot({clip:{x:r.x+475,y:r.y+395,width:130,height:130}});
  const wait = () => page.waitForTimeout(220);
  const stats = async () => (await cmd({op:"frame_stats"})).work;
  const move = async (x,y) => {await page.mouse.move(r.x+x,r.y+y); await wait()};
  await page.waitForTimeout(1100);
  await move(480,400);
  const blank = await shot(), start = await stats();
  await move(540,460);
  const hover = await shot();
  await move(480,400);
  const clear = await shot(), end = await stats();
  console.log("iron_engine hover + clear",Object.fromEntries(Object.keys(start).filter(k=>end[k]!==start[k]).map(k=>[k,end[k]-start[k]])));
  assert.ok(!blank.equals(hover) && blank.equals(clear),"hover pixels");
  const isolated = (a,b) => {
    for(const k of ["projections","placements","batch_bytes","compositions","cameras","rebuilds"])
      assert.equal(b[k],a[k],k);
    assert.ok(b.overlay_updates > a.overlay_updates && b.presents > a.presents);
  };
  isolated(start,end);
  assert.ok(end.overlay_pixels-start.overlay_pixels > 0 && end.overlay_pixels-start.overlay_pixels < 10000*Number(process.env.DPR || 1)**2);
  assert.ok((await cmd({op:"select",items_json:JSON.stringify([{node}]),mode:"replace"})).ok);
  await wait();
  const selected=await stats();
  isolated(end,selected);
  assert.ok(!blank.equals(await shot()),"selection pixels");
  assert.ok((await cmd({op:"inspect_set",node,leaf:"transform2d.x",text:"551"})).ok);
  await wait();
  const edit=await stats();
  assert.ok(edit.compositions>selected.compositions);
  assert.equal(edit.cameras,selected.cameras,"2D edits redrew a 3D camera");
  assert.equal(edit.rebuilds,selected.rebuilds);
  await move(590,460);
  await page.keyboard.down("Alt");
  await page.mouse.down();
  await move(700,460);
  await page.mouse.up();
  await page.keyboard.up("Alt");
  await wait();
  const duplicate=await stats();
  assert.ok(duplicate.compositions>edit.compositions);
  assert.equal(duplicate.rebuilds,edit.rebuilds,"2D insertion rebuilt a 3D world");
  assert.equal(duplicate.cameras,edit.cameras,"2D insertion redrew a 3D camera");
  console.log("iron_engine independent selection and retained 3D image passed");
  assert.deepEqual(errors,[]);
} finally {await browser.close()}
