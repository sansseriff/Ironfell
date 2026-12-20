import { chromium } from "playwright-core";
import { counters, diff } from "./coax-counters.mjs";
import assert from "node:assert/strict";
const browser = await chromium.launch({
  executablePath: process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  args: ["--use-angle=metal", "--enable-gpu", "--ignore-gpu-blocklist"],
});
try {
  const p = await browser.newPage({ viewport: { width: 1500, height: 900 } });
  const errors = [];
  p.on("pageerror", (e) => {
    errors.push(e.message);
    console.error(e.message);
  });
  p.on("console", (m) => {
    if (m.type() === "error") console.error(m.text().slice(0, 400));
  });
  await p.goto(process.env.BASE + "?demo&showcase=0&gfx=webgpu");
  await p.waitForFunction(() => window.__documentOpened && !document.querySelector(".loading"));
  await p.evaluate((doc) => window.__iron.load(doc), await Bun.file(process.env.COAX_FIXTURE).text());
  const rows = [];
  const sample = async (path) => {
    if (!process.env.COUNTERS) return;
    await p.waitForTimeout(6000);
    const cdp = await browser.newBrowserCDPSession();
    const cpu = async () => (await cdp.send("SystemInfo.getProcessInfo")).processInfo;
    const reset = () =>
      p.evaluate(async () => [
        (await window.__iron.timings(true)).phases.frame?.n ?? 0,
        await window.live?.take(),
      ]);
    await reset();
    const a = await counters(cpu);
    const start = performance.now();
    await p.waitForTimeout(1800);
    const elapsed = performance.now() - start;
    const b = await counters(cpu);
    const [hostFrames, stats] = await reset();
    const n = stats?.[0] ?? hostFrames;
    assert.ok(n > 90 && n < 125);
    if (stats) {
      assert.equal(hostFrames, 0);
      assert.equal(stats[8], n);
      assert.equal(stats[10], 0);
    }
    rows.push({ path, n, hostFrames, elapsed, ...diff(a, b, n) });
    await cdp.detach();
  };
  await p.waitForTimeout(1800);
  await sample("stock editor");
  await p.evaluate(async () => {
    window.live = await window.__iron.retained();
  });
  await p.waitForTimeout(1800);
  await sample("retained fullscreen");
  const info = () => p.evaluate(() => window.live.inspect());
  const x = () => p.evaluate(async () => JSON.parse(await window.live.save()).facets.transform2d["#V"].x);
  const host = () =>
    p.evaluate(async () => JSON.parse(await window.__iron.save()).facets.transform2d["#V"].x);
  const first = await info();
  assert.equal(first.layers, 145);
  assert.equal(first.indices, 66504);
  assert.equal(first.meshes.length, 11);
  const drag = async (x, y) => {
    await p.mouse.move(x, y);
    await p.mouse.down();
    await p.mouse.move(x + 25, y + 10, { steps: 5 });
    await p.mouse.up();
    await p.waitForTimeout(200);
  };
  await drag(80, 45);
  assert.equal((await info()).selected, "#V");
  assert.equal(await x(), 65);
  await p.keyboard.press("Control+z");
  assert.equal(await x(), 40);
  await p.keyboard.press("Control+Shift+z");
  assert.equal(await x(), 65);
  await drag(350, 268);
  assert.notDeepEqual((await info()).camera, first.camera);
  await p.mouse.wheel(0, -120);
  await p.waitForTimeout(250);
  assert.ok((await info()).size[0] > 1000);
  await p.keyboard.down("Shift");
  await drag(30, 60);
  await p.keyboard.up("Shift");
  await p.setViewportSize({ width: 1320, height: 815 });
  await p.waitForTimeout(350);
  await p.evaluate(() => window.live.edit('<edit><set id="#V" x="95"/></edit>'));
  assert.equal(await x(), 95);
  await p.evaluate(() => window.live.apply());
  assert.equal(await host(), 95);
  await p.evaluate(() => window.__iron.undo());
  await p.waitForFunction(
    async () => JSON.parse(await window.__iron.save()).facets.transform2d["#V"].x === 40,
  );
  assert.equal(await host(), 40);
  await p.evaluate(async () => {
    window.live = await window.__iron.retained();
  });
  await p.evaluate(() => window.live.edit('<edit><set id="#V" x="75"/></edit>'));
  await p.evaluate(() => window.live.close());
  assert.equal(await host(), 40);
  // Independent host writes invalidate the expected version of the draft.
  await p.evaluate(async () => {
    window.live = await window.__iron.retained();
    await window.live.edit('<edit><set id="#V" x="90"/></edit>');
    const edit = await window.__iron.edit('<edit><set id="#V" x="60"/></edit>');
    if (!edit.ok) throw Error(JSON.stringify(edit));
  });
  await assert.rejects(p.evaluate(() => window.live.apply()));
  await p.evaluate(() => window.live.close());
  assert.equal(await host(), 60);
  if (process.env.CHECK) {
    await p.setViewportSize({ width: 1600, height: 1000 });
    await p.evaluate(
      (doc) => window.__iron.load(doc),
      await Bun.file(process.env.CHECK + "doc0.json").text(),
    );
    await p.evaluate(() => window.__dock.getPanel("viewer").api.setActive());
    await p.waitForTimeout(2000);
    await p.addStyleTag({ content: ".ui-layer{visibility:hidden!important}" });
    await p.screenshot({
      path: process.env.CHECK + "stock.png",
      clip: { x: 340, y: 36, width: 960, height: 714 },
    });
    await p.evaluate(async () => {
      window.live = await window.__iron.retained();
    });
    await p.waitForTimeout(1800);
    await p.screenshot({
      path: process.env.CHECK + "interactive.png",
      clip: { x: 0, y: 0, width: 960, height: 714 },
    });
    await p.evaluate(() => window.live.close());
  }
  assert.deepEqual(errors, []);
  console.log(JSON.stringify({ browser: browser.version(), rows }));
  console.error("Editor round trip passed");
} finally {
  await browser.close();
}
