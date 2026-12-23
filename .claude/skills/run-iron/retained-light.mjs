// TD-6a. Compare the live panel with a new world after each material edit.
import assert from "node:assert/strict";
import { chromium } from "playwright-core";
import { settled } from "./settled.mjs";

const browser = await chromium.launch({
  executablePath: process.env.CHROME || "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  args: ["--use-angle=metal", "--enable-gpu"],
});
try {
  const dpr = +(process.env.DPR || 1);
  const page = await browser.newPage({ viewport: { width: 1600, height: 1000 }, deviceScaleFactor: dpr, colorScheme: "light" });
  console.log("iron_engine Chrome", browser.version(), dpr + "x");
  const errors = [];
  page.on("pageerror", e => errors.push(String(e)));
  page.on("console", m => /panicked|validation|uncaptured error/i.test(m.text()) && errors.push(m.text()));
  await page.goto((process.env.BASE || "http://localhost:5173/Ironfell/") + "?new=empty");
  await page.waitForFunction(() => window.__documentOpened && window.__iron?.engine === "retained");
  const edit = async xml => {
    const r = await page.evaluate(x => __iron.edit(x), `<edit>${xml}</edit>`);
    assert.ok(r.ok, JSON.stringify(r));
    return r.aliases;
  };
  const work = () => page.evaluate(async () => (await __iron.command({ op: "frame_stats" })).work);
  // Rotate the cube's front face square to the key (-.36, .8, .48).
  const { $c, $m } = await edit(`<composition id="$c" name="light" dims="3d">
    <mesh id="$m" asset="cube" rx="${-Math.atan2(.8,.48)}" ry="${Math.asin(-.36)}" color="#ffffff"/>
  </composition>`);
  const open = async () => {
    await page.evaluate(id => __dock.addPanel({
      id: "light", component: "view", title: "Light", params: { spec: { source: id, notation: "composition" } },
      position: { referencePanel: "viewer", direction: "within" },
    }).api.setActive(), $c);
    await page.waitForFunction(async () => (await __iron.command({ op: "frame_stats" })).work.live_worlds === 1);
  };
  const shot = async () => {
    await settled(page);
    const b = await page.locator('[data-panel-id="light"]').boundingBox();
    // Leave out the floating toolbar, whose CSS shadow can vary by one level.
    return page.screenshot({ clip: { x: b.x + 4, y: b.y + 40, width: b.width - 8, height: b.height - 140 } });
  };
  const colors = {};
  for (const [name, attrs] of [
    ["white", ""], ["color", 'color="#fc8040"'], ["unlit", 'look="unlit"'], ["glass", 'look="glass"'],
  ]) {
    const prior = await work();
    if (attrs) await edit(`<set id="${$m}" ${attrs}/>`);
    else await open();
    await page.waitForFunction(async rows => (await __iron.command({ op: "frame_stats" })).work.object_rows > rows, prior.object_rows);
    const live = await shot();
    const after = await work();
    colors[name] = await page.evaluate(async src => {
      const image = await createImageBitmap(await (await fetch("data:image/png;base64," + src)).blob());
      const ctx = new OffscreenCanvas(1, 1).getContext("2d");
      ctx.drawImage(image, -Math.floor(image.width / 2), -Math.floor(image.height / 2));
      return [...ctx.getImageData(0, 0, 1, 1).data].slice(0, 3);
    }, live.toString("base64"));
    console.log(name, colors[name], "object rows", after.object_rows - prior.object_rows, "bytes", after.bytes - prior.bytes);
    await page.evaluate(() => __dock.getPanel("light").api.close());
    await page.waitForFunction(async () => (await __iron.command({ op: "frame_stats" })).work.live_worlds === 0);
    await open();
    assert.ok(live.equals(await shot()), name + " differs from a fresh scene");
  }
  assert.deepEqual(errors, []);
  assert.deepEqual(colors.unlit, [252, 128, 64]);
  const linear = c => ((c / 255 + 0.055) / 1.055) ** 2.4;
  assert.ok(colors.white.every(c => linear(c) >= 0.97), "white below 97% linear");
  assert.ok(colors.color.every((c, i) => c < 255 && Math.abs(linear(c) - linear(colors.unlit[i])) < 0.03), "authored colour clipped or shifted");
  assert.ok(colors.glass[2] > colors.unlit[2] && colors.glass[2] < 250, "glass blends with the background");
  console.log("PASS iron_engine default light and fresh pixels");
} finally {
  await browser.close();
}
