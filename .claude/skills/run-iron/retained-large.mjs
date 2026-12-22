// A page too large to redraw per frame: pans, zooms and edits reuse the kept
// drawing, and must leave the pixels a full redraw would.
import { settled } from "./settled.mjs";
import assert from "node:assert/strict";
import { chromium } from "playwright-core";
const browser = await chromium.launch({
  executablePath: process.env.CHROME || "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  args: ["--use-angle=metal", "--enable-gpu"],
});
// 3,000 curved shapes; one stretch sits in a translucent group, one is clipped.
// Then 200 lone translucent shapes and 12 small groups of overlapping ones.
const cell = (i) => {
  const x = (i % 60) * 14 + 20, y = Math.floor(i / 60) * 12 + 20;
  return `<path d="M${x} ${y}C${x + 12} ${y - 4} ${x + 12} ${y + 12} ${x + 2} ${y + 10}Z" fill="#${((i * 7919) % 0xffffff).toString(16).padStart(6, "0")}"/>`;
};
const cells = (a, b) => Array.from({ length: b - a }, (_, i) => cell(a + i)).join("");
const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="900" height="640"><defs><clipPath id="c"><circle cx="440" cy="420" r="150"/></clipPath></defs>
${cells(0, 1000)}<g opacity=".5">${cells(1000, 1400)}</g><g clip-path="url(#c)">${cells(1400, 2200)}</g>${cells(2200, 3000)}
${Array.from({ length: 200 }, (_, i) => `<path d="M${30 + (i % 40) * 20} ${560 + Math.floor(i / 40) * 12}l14 2l-6 9z" fill="#0044cc" opacity=".5"/>`).join("")}
${Array.from({ length: 12 }, (_, i) => `<g opacity=".6"><path d="M${60 + i * 60} 300l40 6l-20 30z" fill="#ffaa00"/><path d="M${75 + i * 60} 296l30 24l-34 12z" fill="#00aaaa"/></g>`).join("")}
<path d="M600 60L760 80L740 200L620 180Z" fill="#dd2200"/></svg>`;
try {
  const page = await browser.newPage({
    viewport: { width: 1600, height: 1000 },
    deviceScaleFactor: +(process.env.DPR || 1),
    colorScheme: "light",
  });
  const errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  page.on("console", (m) => /panicked|GPUValidation/i.test(m.text()) && errors.push(m.text()));
  // Count the worker's render passes and texture allocations.
  await page.route(/src-ui\/worker\.ts/, async (route) => {
    const response = await route.fetch();
    await route.fulfill({ response, body: (await response.text()) + `
;{const count={passes:0,textures:0,submits:0};const tap=(type,name,key)=>{const f=type.prototype[name];type.prototype[name]=function(...a){count[key]++;return f.apply(this,a)}};
tap(GPUCommandEncoder,"beginRenderPass","passes");tap(GPUDevice,"createTexture","textures");tap(GPUQueue,"submit","submits");
const channel=new BroadcastChannel("gpu-count");channel.onmessage=()=>channel.postMessage({...count})}` });
  });
  const gpu = () => page.evaluate(() => new Promise((done) => {
    const channel = new BroadcastChannel("gpu-count");
    channel.onmessage = (e) => (channel.close(), done(e.data));
    channel.postMessage(0);
  }));
  await page.addInitScript(() => {
    const post = Worker.prototype.postMessage;
    window.__sent = {};
    Worker.prototype.postMessage = function (m, ...rest) {
      const key = m?.fn ?? m?.ty;
      window.__sent[key] = (window.__sent[key] ?? 0) + 1;
      return post.call(this, m, ...rest);
    };
  });
  await page.goto((process.env.BASE || "http://localhost:5173/Ironfell/") + "?new=empty&showcase=0");
  await page.waitForFunction(() => window.__documentOpened && window.__iron?.engine === "retained");
  await page.waitForTimeout(500);
  const r = await page.evaluate(() => {
    const boxes = [...document.querySelectorAll("[data-panel-id]")].map((e) => e.getBoundingClientRect());
    const b = boxes.sort((a, b) => b.width * b.height - a.width * a.height)[0];
    return { x: b.x, y: b.y };
  });
  const move = (x, y) => page.mouse.move(r.x + x, r.y + y);
  const work = async () => (await page.evaluate(() => window.__iron.command({ op: "frame_stats" }))).work;
  const spent = async (f) => {
    const a = await work();
    await f();
    const b = await work();
    return Object.fromEntries(Object.keys(b).filter((k) => typeof b[k] === "number").map((k) => [k, b[k] - a[k]]));
  };
  const picture = async () => {
    await page.waitForTimeout(350);
    await settled(page);
    return page.screenshot({ clip: { x: r.x + 5, y: r.y + 60, width: 850, height: 560 } });
  };
  // A theme change reprojects and redraws everything, then back.
  const redrawn = async () => {
    const full = await spent(async () => {
      await page.emulateMedia({ colorScheme: "dark" });
      await page.waitForTimeout(250);
      await page.emulateMedia({ colorScheme: "light" });
      await page.waitForTimeout(250);
    });
    assert(full.placements >= 6000, `theme change did not redraw the page: ${full.placements}`);
    return picture();
  };
  const matches = async (name) => {
    const kept = await picture();
    assert((await redrawn()).equals(kept), `${name}: kept drawing differs from a full redraw`);
  };
  const wheel = async (mod, dys) => {
    if (mod) await page.keyboard.down(mod);
    for (const dy of dys) {
      await page.mouse.wheel(0, dy);
      await page.waitForTimeout(30);
    }
    if (mod) await page.keyboard.up(mod);
  };

  await page.evaluate(() => (window.__sent = {}));
  const imported = await page.evaluate((x) => window.__iron.importSvg(x), svg);
  assert(imported.ok && imported.nodes > 3000, JSON.stringify(imported).slice(0, 200));
  await page.waitForTimeout(600);
  const sent = await page.evaluate(() => window.__sent);
  assert((sent.setUiInterest ?? 0) <= 8, `${sent.setUiInterest} interest lists`);
  assert((sent.inspect ?? 0) + (sent.inspect_nodes ?? 0) <= 8, JSON.stringify(sent));
  await page.mouse.move(r.x + 880, r.y + 660);
  // The import is still selected, so its outline moves with the page.
  const cheap = async (name, f) => {
    const a = await gpu();
    await f();
    const b = await gpu();
    const frames = b.submits - a.submits;
    assert(frames >= 4, `${name}: ${frames} frames`);
    // Only layers crossing the panel's edge may need pixels again.
    assert((b.passes - a.passes) / frames <= 12, `${name}: ${(b.passes - a.passes) / frames} passes a frame`);
    assert((b.textures - a.textures) / frames <= 8, `${name}: ${(b.textures - a.textures) / frames} textures a frame`);
  };
  await cheap("pan", () => wheel(null, [3, 3, 3, 3, -3, -3, -3, -3]));
  await cheap("zoom", () => wheel("Control", [-3, -3, -3, 3, 3, 3]));
  await page.waitForTimeout(400);
  await page.keyboard.press("Escape");
  await page.keyboard.press("Escape");

  const pan = await spent(() => wheel(null, [9, 9, 9, -5]));
  assert.equal(pan.placements, 0, "a pan revisited the page");
  assert(pan.pan_replays >= 2);
  await matches("pan");
  await wheel(null, [-22]);

  const zoom = await spent(() => wheel("Control", [-6, -6, 4]));
  assert(zoom.zoom_replays >= 2 && zoom.placements === 0, JSON.stringify(zoom));
  const sharp = await spent(() => page.waitForTimeout(400));
  assert(sharp.placements >= 3000, "a settled zoom was not redrawn");
  const idle = await spent(() => page.waitForTimeout(300));
  assert.equal(idle.presents, 0, "a settled zoom kept drawing");
  await matches("zoom");

  // The red quad, found wherever the zoom left it.
  const at = await page.evaluate(async (png) => {
    const image = await createImageBitmap(await (await fetch("data:image/png;base64," + png)).blob());
    const c = new OffscreenCanvas(image.width, image.height).getContext("2d");
    c.drawImage(image, 0, 0);
    const d = c.getImageData(0, 0, image.width, image.height).data;
    let n = 0, x = 0, y = 0;
    for (let i = 0; i < d.length; i += 4)
      if (d[i] === 0xdd && d[i + 1] === 0x22 && d[i + 2] === 0) n++, (x += (i / 4) % image.width), (y += Math.floor(i / 4 / image.width));
    return { n, x: x / n, y: y / n, scale: image.width / 850 };
  }, (await picture()).toString("base64"));
  assert(at.n > 1000, "red shape not found");
  const [x, y] = [at.x / at.scale + 5, at.y / at.scale + 60];
  await move(x, y);
  await page.keyboard.down("Meta");
  await page.mouse.down();
  await page.mouse.up();
  await page.keyboard.up("Meta");
  await page.waitForTimeout(900);
  const drag = await spent(async () => {
    await page.mouse.down();
    for (let i = 1; i <= 8; i++) {
      await move(x - i * 14, y + i * 9);
      await page.waitForTimeout(30);
    }
    await page.mouse.up();
    await page.waitForTimeout(100);
  });
  assert(drag.leaf_patches >= 4 && drag.projections === 0, JSON.stringify(drag));
  assert(drag.placements / drag.presents < 600, `a drag revisited ${drag.placements / drag.presents} items per frame`);
  await matches("drag");
  // Edit again with the pan's offset still applied to the kept drawing.
  const moved = await picture();
  await wheel(null, [7]);
  await page.keyboard.press("Meta+z");
  await matches("undo after a pan");
  await page.keyboard.press("Meta+Shift+z");
  await wheel(null, [-7]);
  assert((await picture()).equals(moved), "redo did not restore the drawing");
  // A flat page replays a bundle, which needs no textures. An edit does.
  await page.goto((process.env.BASE || "http://localhost:5173/Ironfell/") + "?new=empty&showcase=0");
  await page.waitForFunction(() => window.__documentOpened && window.__iron?.engine === "retained");
  await page.evaluate((x) => window.__iron.importSvg(x), `<svg xmlns="http://www.w3.org/2000/svg" width="900" height="640">${cells(0, 3000)}</svg>`);
  await page.waitForTimeout(400);
  const script = async (body) => {
    const r = await page.evaluate((s) => window.__iron.code.run(s), body);
    assert(r.ok, JSON.stringify(r));
    await page.waitForTimeout(400);
  };
  await script(`
    const page=(await iron.index()).compositions.find(c=>c.dims==="2d").id;
    const tx=await iron.tx();
    tx.createCodeModel(page,{name:"Cells",inputs:{},source:"function run(_,ui){return {scene:[ui.raster({key:'cells',x:640,y:480,width:100,height:60,cols:2,rows:1,values:[0,1],palette:['#00ff00','#ff00ff']})]}}"});
    const r=await tx.commit("Cells"); if(!r.ok)throw Error(JSON.stringify(r.errors));
  `);
  assert((await work()).raster_bytes >= 8, "the image was not drawn");
  await page.mouse.move(r.x + 100, r.y + 500);
  await wheel(null, [4, -4]);
  const path = (await page.evaluate(() => window.__iron.view({ fidelity: "full" }))).match(/<path id="([^"]+)"/)[1];
  const edit = await spent(async () => {
    const r = await page.evaluate((x) => window.__iron.edit(x), `<edit><set id="${path}" x="6"/></edit>`);
    assert(r.ok, JSON.stringify(r));
    await page.waitForTimeout(300);
  });
  assert(edit.leaf_patches >= 1 && edit.placements < 600, JSON.stringify(edit));
  await matches("edit beside an image");
  assert.deepEqual(errors, []);
  console.log("PASS retained-large", JSON.stringify({ pan: pan.compose_ms / pan.presents, zoom: zoom.compose_ms / zoom.presents, drag: drag.compose_ms / drag.presents }));
} finally {
  await Promise.race([browser.close(), new Promise((r) => setTimeout(r, 3000))]);
}
