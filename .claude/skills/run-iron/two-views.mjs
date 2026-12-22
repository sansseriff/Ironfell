import { chromium } from "playwright-core";
import { readFileSync } from "node:fs";
import assert from "node:assert/strict";
const fixture = readFileSync(process.env.COAX_FIXTURE ?? ".agents/bench/coax/fixture.json", "utf8");
const browser = await chromium.launch({
  executablePath: process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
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
    if (m.type() === "error" && !m.text().includes("net::ERR_CONNECTION_REFUSED"))
      errors.push(m.text().slice(0, 300));
  });
  const wait = (ms) => p.waitForTimeout(ms);
  const probe = (...args) => p.evaluate((args) => window.__iron.rawDocumentCall("coax_probe", args), args);
  const nodes = () =>
    p.evaluate(async () => Object.keys(JSON.parse(await window.__iron.save()).nodes).sort());
  const add = (id, source, referencePanel, direction) =>
    p.evaluate(
      ([id, source, referencePanel, direction]) => {
        window.__dock
          .addPanel({
            id,
            component: "view",
            title: id,
            params: { spec: { source, notation: "composition" } },
            position: { referencePanel, direction },
          })
          .api.setActive();
      },
      [id, source, referencePanel, direction],
    );
  const pixels = async (id) => {
    const png = await p.locator('[data-panel-id="' + id + '"]').screenshot({ timeout: 5000 });
    return p.evaluate(async (s) => {
      const bitmap = await createImageBitmap(await (await fetch("data:image/png;base64," + s)).blob());
      const ctx = new OffscreenCanvas(bitmap.width, bitmap.height).getContext("2d");
      ctx.drawImage(bitmap, 0, 0);
      const { data } = ctx.getImageData(0, 0, bitmap.width, bitmap.height);
      let n = 0,
        hash = 0;
      for (let i = 0; i < data.length; i += 4)
        if (data[i] > 210 && data[i + 1] < 64 && data[i + 2] > 210) {
          n++;
          hash = (Math.imul(hash, 31) + i) >>> 0;
        }
      return { n, hash };
    }, png.toString("base64"));
  };
  await p.goto((process.env.BASE ?? "http://localhost:5379/Ironfell/") + "?demo&showcase=0&gfx=webgpu");
  await p.waitForFunction(
    () => window.__iron && window.__documentOpened && !document.querySelector(".loading"),
    null,
    { timeout: 60000 },
  );
  await p.evaluate(async (data) => {
    await window.__iron.load(data);
    window.__dock.getPanel("viewer").api.setActive();
  }, fixture);
  await wait(2300);
  await add("linked", "#1", "viewer", "right");
  await wait(1200);
  const camera = (id) => p.evaluate((id) => window.__iron.rawDocumentCall("view_camera", [id]), id);
  const cameras = () => Promise.all(["viewer", "linked"].map(camera));
  const initial = await nodes();
  const off = await pixels("linked");
  await probe("stream", 10000, !!process.env.ZOOM);
  const before = await cameras();
  const box = await p.locator('[data-panel-id="linked"]').boundingBox();
  await p.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await p.mouse.wheel(13, 19);
  if (process.env.ZOOM) {
    await wait(200);
    await p.keyboard.down("Control");
    await p.mouse.wheel(0, -37);
    await wait(150);
    await p.keyboard.up("Control");
  }
  await wait(1600);
  const after = await cameras();
  assert.equal(after[1].composition, "#1");
  if (process.env.ZOOM) assert.notEqual(before[1].zoom, after[1].zoom);
  assert.deepEqual(before[0], after[0]);
  assert.notDeepEqual(before[1], after[1]);

  await wait(1100);
  const { graph: g, ...a } = await probe("stream");
  assert.equal(a.count, 10000);
  const visible = [await pixels("viewer"), await pixels("linked")];
  await wait(600);
  const moving = await pixels("linked");
  assert.ok(moving.n > off.n + 500);
  assert.notEqual(moving.hash, visible[1].hash);
  const { graph: h, ...b } = await probe("stream");
  const delta = Object.fromEntries(Object.keys(h).map((k) => [k, h[k] - (g[k] ?? 0)]));
  const active = "viewer/#d",
    other = "linked/#d";
  assert.ok(visible.every((v) => v.n > off.n + 500));
  assert.ok(b.revision - a.revision > 10);
  assert.equal(b.writes - a.writes, b.revision - a.revision);
  for (const k of [active, other]) {
    assert.equal(b.readers[k].last, b.revision);
    assert.ok(b.readers[k].draws - a.readers[k].draws >= b.writes - a.writes);
  }
  if (process.env.ZOOM) assert.ok(delta["atlas reuse"] > 0);
  assert.ok(delta["camera pixels"] >= 20);
  assert.ok(delta["layers visited"] < 12 * (b.revision - a.revision));
  assert.equal(delta["texture wakes"], delta["camera pixels"]);
  assert.equal((delta["surround composites"] ?? 0) + (delta["textured draws"] ?? 0), delta["camera pixels"]);
  for (const k of [
    "content preparations",
    "plain recordings",
    "embed recordings",
    "layers rebuilt",
    "raster scan",
    "chunk reconciliation",
    "camera bindings",
  ])
    assert.equal(delta[k] ?? 0, 0, k);

  await add("cover", "#6j", "linked", "within");
  await wait(600);
  const { graph: gs, ...sleeping } = await probe("stream");
  await wait(2000);
  const { graph: gl, ...later } = await probe("stream");
  await p.evaluate(() => window.__dock.getPanel("linked").api.setActive());
  await wait(600);
  const { graph: gw, ...awake } = await probe("stream"),
    returned = await pixels("linked");
  assert.ok(sleeping.readers[other].asleep && later.readers[other].asleep);
  assert.equal(sleeping.readers[other].draws, later.readers[other].draws);
  assert.ok(later.readers[active].draws - sleeping.readers[active].draws > 30);
  const [first, current] = awake.readers[other].first_after_sleep;
  assert.equal(first, current);
  assert.ok(first > sleeping.readers[other].last + 30);
  assert.ok(awake.readers[other].draws - later.readers[other].draws <= awake.revision - later.revision + 1);
  assert.ok(returned.n > off.n + 500);
  assert.notEqual(returned.hash, visible[1].hash);
  await probe("stream", 0);
  await wait(350);
  assert.equal((await pixels("linked")).n, off.n);

  assert.deepEqual(initial, await nodes());
  assert.deepEqual(errors, []);
  console.log(
    JSON.stringify({
      browser: browser.version(),
      before,
      after,
      off,
      visible,
      moving,
      a,
      b,
      delta,
      sleeping,
      later,
      awake,
      returned,
      nodes: initial.length,
    }),
  );
} finally {
  await browser.close();
}
