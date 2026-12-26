import { chromium } from "playwright-core";
import assert from "node:assert/strict";
const browser = await chromium.launch({
  executablePath:
    process.env.CHROME ??
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  args: ["--use-angle=metal", "--enable-gpu", "--ignore-gpu-blocklist"],
});
try {
  const p = await browser.newPage({ viewport: { width: 2000, height: 1100 } });
  const errors = [];
  p.on("pageerror", (e) => {
    errors.push(String(e));
    console.error(String(e));
  });
  p.on("console", (m) => {
    if (
      m.type() === "error" &&
      !m.text().includes("net::ERR_CONNECTION_REFUSED") &&
      !m.location().url.endsWith("/api/me") // accounts: a server's, not Vite's
    )
      errors.push(m.text().slice(0, 300));
  });
  const wait = (ms) => p.waitForTimeout(ms);
  const probe = (...args) =>
    p.evaluate(
      (args) => window.__iron.rawDocumentCall("coax_probe", args),
      args,
    );
  const nodes = () =>
    p.evaluate(async () =>
      Object.keys(JSON.parse(await window.__iron.save()).nodes).sort(),
    );
  const run = async (source) => {
    const r = await p.evaluate((src) => window.__iron.code.run(src), source);
    assert.ok(r.ok, r.error);
    return r.returned;
  };
  const open = async (p) => {
    await p.goto(
      (process.env.BASE ?? "http://localhost:5379/Ironfell/") +
        "?new=empty&gfx=" +
        (process.env.GFX ?? "webgpu") +
        (process.env.MAIN ? "&runtime=main" : ""),
    );
    await p.waitForFunction(
      () =>
        window.__iron?.code &&
        window.__documentOpened &&
        window.__iron.scope().current &&
        !document.querySelector(".loading"),
      null,
      { timeout: 60000 },
    );
  };
  await open(p);
  const model = `defineModel(({t:clock},ui) => {
    const points=()=>{ const t=clock(), xy=new Float32Array(t === 0 ? 0 : 20000);
    for(let i=0;i<xy.length/2;i++) {
      xy[2*i]=80+4*(i%100)+80*Math.min(t,2)+(i===5050 && t===3 ? 2 : 0);
      xy[2*i+1]=90+4*Math.floor(i/100);
    }
    return xy; };
    return {outputs:{pressure:clock},scene:[ui.points({key:'gas',xy:points,color:'#ff00ff',diameter:3})]};
  })`;
  const [t, m] = await run(`
    const page = (await iron.index()).compositions.find(c=>c.dims==='2d').id;
    const tx=await iron.tx(), t=tx.createParam(page,'Step',1);
    const m=tx.createCodeModel(page,{name:'Particles',inputs:{t},source:${JSON.stringify(model)}});
    tx.createCodeModel(page,{name:'Gauge',inputs:{value:m.out('pressure')},source:"defineModel(({value},ui)=>({scene:[ui.rect({key:'gauge',x:()=>80+80*value(),y:50,width:40,height:25,fill:'#00ff00'})]}))"});
    const r=await tx.commit('Particles');if(!r.ok)throw Error(JSON.stringify(r.errors));
    return [t.id,m.id];
  `);
  const sample = async () => {
    await wait(700);
    const png = await p.screenshot();
    return p.evaluate(async (s) => {
      const bitmap = await createImageBitmap(
        await (await fetch("data:image/png;base64," + s)).blob(),
      );
      const ctx = new OffscreenCanvas(bitmap.width, bitmap.height).getContext(
        "2d",
      );
      ctx.drawImage(bitmap, 0, 0);
      const { data } = ctx.getImageData(0, 0, bitmap.width, bitmap.height);
      let dots = 0,
        gauge = 0,
        x = 0,
        g = 0;
      for (let i = 0; i < data.length; i += 4) {
        if (data[i] > 200 && data[i + 1] < 80 && data[i + 2] > 200) {
          dots++;
          x += (i / 4) % bitmap.width;
        }
        if (data[i] < 80 && data[i + 1] > 200 && data[i + 2] < 80) {
          gauge++;
          g += (i / 4) % bitmap.width;
        }
      }
      return {
        dots,
        gauge,
        x: dots ? x / dots : null,
        g: gauge ? g / gauge : null,
      };
    }, png.toString("base64"));
  };
  const set = (v) =>
    run(
      `const tx=await iron.tx();tx.setParam('${t}',${v});const r=await tx.commit('Advance');if(!r.ok)throw Error(JSON.stringify(r.errors));`,
    );
  const first = await sample();
  const ids = await nodes();
  assert.ok(
    ids.length < 100 && first.dots > 10000 && first.gauge > 300,
    JSON.stringify(first),
  );
  const items = await run(`return await iron.sceneItems('${m}')`);
  assert.deepEqual(
    items.map((i) => i.key),
    ["gas"],
  );
  const bytes = async () => (await probe("stream")).graph["point upload bytes"];
  const start = process.env.PROBE ? await bytes() : 0;
  await set(2);
  const next = await sample();
  assert.equal(next.x - first.x, 80);
  assert.equal(next.g - first.g, 80);
  if (process.env.PROBE) assert.equal(await bytes(), start);
  await set(3);
  const changed = await sample();
  assert.ok(changed.x > next.x);
  if (process.env.PROBE) {
    assert.equal(start, 160000);
    assert.equal((await bytes()) - start, 16);
  }
  await set(0);
  const empty = await sample();
  assert.equal(empty.dots, 0);
  assert.deepEqual(await nodes(), ids);
  await set(1);
  await p.evaluate(async () => window.__iron.load(await window.__iron.save()));
  const restored = await sample();
  assert.deepEqual(restored, first);
  assert.deepEqual(await nodes(), ids);
  // Compare the warmed editor with another engine that has only ever
  // received the final authored state. Match the camera independently.
  const camera = (page) =>
    page.evaluate(() =>
      window.__iron.rawDocumentCall("view_camera", ["viewer"]),
    );
  const panel = (page) => page.locator('[data-panel-id="viewer"]');
  const gesture = async (page, zoom) => {
    const box = await panel(page).boundingBox();
    await page.mouse.move(box.x + 360, box.y + 300);
    if (zoom) await page.keyboard.down("Control");
    if (zoom) await page.mouse.wheel(0, -37);
    else for (let i = 0; i < 16; i++) await page.mouse.wheel(2, 1);
    if (zoom) {
      await page.waitForTimeout(150);
      await page.keyboard.up("Control");
    }
  };
  const shot = async (page) => {
    await page.mouse.move(2, 2);
    await page.waitForTimeout(550);
    // The upper right DOM badge marks a locally edited document. Exclude
    // the rightmost toolbar strip from the document pixel comparison.
    const box = await panel(page).boundingBox();
    return page.screenshot({ clip: { ...box, width: box.width - 40 } });
  };
  const initial = await camera(p);
  const poses = [];
  for (const [step, zoom] of [
    [2, false],
    [3, true],
  ]) {
    const prior = await shot(p);
    const edit = async () => {
      if (!zoom) for (let i = 0; i < 12; i++) await set(i % 2 ? 1 : 2);
      await set(step);
    };
    await Promise.all([gesture(p, zoom), edit()]);
    const live = await shot(p);
    const pose = await camera(p);
    assert.ok(pose.ok);
    if (zoom) assert.notEqual(pose.zoom, initial.zoom);
    else assert.notEqual(pose.x, initial.x);
    assert.ok(!live.equals(prior));
    poses.push(pose);
    const doc = await p.evaluate(() => window.__iron.save());
    const fresh = await browser.newPage({ viewport: p.viewportSize() });
    fresh.on("pageerror", (e) => errors.push(String(e)));
    await open(fresh);
    await fresh.evaluate((doc) => window.__iron.load(doc), doc);
    await fresh.waitForTimeout(800);
    const clean = await camera(fresh);
    assert.deepEqual(clean, initial);
    await gesture(fresh, false);
    if (zoom) {
      await fresh.waitForTimeout(300);
      await gesture(fresh, true);
    }
    const reference = await shot(fresh);
    assert.deepEqual(await camera(fresh), pose);
    if (!reference.equals(live)) {
      await Bun.write("/tmp/points-live.png", live);
      await Bun.write("/tmp/points-fresh.png", reference);
      throw Error("Mismatched panel at " + JSON.stringify(pose));
    }
    await fresh.close();
    await p.bringToFront();
  }
  const overlaps = process.env.PROBE
    ? (await probe("stream")).graph["content and camera"]
    : undefined;
  if (process.env.PROBE) assert.ok(overlaps > 0, "No same-frame layer updates");
  console.log({ poses, overlaps });
  assert.deepEqual(errors, []);
  console.log({ first, next, changed, empty, restored, nodes: ids.length });
} finally {
  await browser.close();
}
