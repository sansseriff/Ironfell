// Chrome keyboard shortcuts and system clipboard, with no synthetic ClipboardEvents.
import assert from "node:assert/strict";
import { chromium } from "playwright-core";

const browser = await chromium.launch({
  executablePath: process.env.CHROME || "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  args: ["--use-angle=metal", "--enable-gpu"],
});
try {
  const page = await browser.newPage({
    permissions: ["clipboard-read", "clipboard-write"],
    viewport: { width: 1800, height: 1120 },
    deviceScaleFactor: Number(process.env.DPR || 1),
  });
  const errors = [];
  page.on("pageerror", e => errors.push(String(e)));
  page.on("console", m => { if (/panicked at|GPUValidationError/.test(m.text())) errors.push(m.text()); });
  await page.goto((process.env.BASE || "http://localhost:5379/Ironfell/") + "?demo=gallery");
  await page.waitForFunction(() => window.__documentOpened && window.__dock?.getPanel("controls") && window.__iron?.engine === "retained");
  const mac = await page.evaluate(() => {
    window.__dock.getPanel("controls").api.setActive();
    window.trustedPastes = 0;
    window.addEventListener("paste", e => { if (e.isTrusted) window.trustedPastes++; }, true);
    return /Mac/.test(navigator.platform);
  });
  await page.waitForTimeout(1100);
  const panel = await page.locator('[data-panel-id="controls"]').boundingBox();
  const move = (x, y) => page.mouse.move(panel.x + x, panel.y + y);
  const selection = () => page.evaluate(() => window.__iron.rawDocumentCall("selection", []));
  const xml = () => page.evaluate(() => window.__iron.view({ fidelity: "full" }));
  const waitForRect = async previous => {
    await page.waitForFunction(async old => {
      const [item] = await window.__iron.rawDocumentCall("selection", []);
      return item?.type === "rect" && item.node !== old;
    }, previous, { timeout: 5000 });
    return (await selection())[0].node;
  };
  await move(700, 240);
  await page.keyboard.press("r");
  await page.waitForTimeout(140);
  await page.mouse.down();
  await move(820, 360);
  await page.waitForTimeout(140);
  await page.mouse.up();
  let id = await waitForRect(null);
  const original = id;
  const initialCount = (await xml()).match(/<rect\b/g).length;
  const { instance } = await page.evaluate(() => window.__iron.rawDocumentCall("version", []));
  const ids = [];
  for (const mod of mac ? ["Meta", "Control"] : ["Control", "Meta"]) {
    await page.keyboard.press(mod + "+c");
    await page.waitForFunction(async ({ expected, instance }) => {
      const text = await navigator.clipboard.readText();
      if (!text.includes('"iron_fragment":')) return false;
      const fragment = JSON.parse(text);
      return fragment.origin === instance && fragment.roots[0] === expected;
    }, { expected: id, instance }, { timeout: 5000 });
    await page.keyboard.press(mod + "+v");
    id = await waitForRect(id);
    assert.ok(![original, ...ids].includes(id));
    ids.push(id);
    const scene = await xml();
    assert.equal(scene.match(/<rect\b/g).length, initialCount + ids.length);
    for (const node of [original, ...ids]) {
      const line = scene.split("\n").find(s => s.includes('id="' + node + '"'));
      assert.match(line, /x="700".*y="240"/);
      assert.match(line, /w="120".*h="120"/);
    }
    console.log("iron_engine", mod, "copied and pasted", id);
  }
  assert.equal(await page.evaluate(() => window.trustedPastes), 1);
  while (ids.length) {
    const removed = ids.pop();
    await page.keyboard.press("ControlOrMeta+z");
    await page.waitForFunction(async id => !(await window.__iron.view({ fidelity: "full" })).includes('id="' + id + '"'), removed, { timeout: 5000 });
    assert.ok((await xml()).includes('id="' + (ids.at(-1) ?? original) + '"'));
  }
  assert.deepEqual(errors, []);
  console.log("iron_engine clipboard shortcuts and one-step undo passed");
} finally {
  await browser.close();
}
