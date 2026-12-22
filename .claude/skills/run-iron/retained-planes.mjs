// Images standing in a 3D page: imported from the toolbar, cropped, shared,
// blended in depth order whatever their order in the document, and reloaded.
import { settled } from "./settled.mjs";
import assert from "node:assert/strict";
import { chromium } from "playwright-core";
const browser = await chromium.launch({
  executablePath: process.env.CHROME || "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  args: ["--use-angle=metal", "--enable-gpu"],
});
try {
  const dpr = +(process.env.DPR || 1);
  const page = await browser.newPage({ viewport: { width: 1600, height: 1000 }, deviceScaleFactor: dpr, colorScheme: "light" });
  const errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  page.on("console", (m) => /panicked|GPUValidation/i.test(m.text()) && errors.push(m.text()));
  await page.goto((process.env.BASE || "http://localhost:5173/Ironfell/") + "?new=empty&showcase=0");
  await page.waitForFunction(() => window.__documentOpened && window.__iron?.engine === "retained");
  await page.waitForTimeout(500);
  const edit = async (xml) => {
    const r = await page.evaluate((x) => window.__iron.edit(x), `<edit>${xml}</edit>`);
    assert(r.ok, JSON.stringify(r).slice(0, 600));
    await page.waitForTimeout(250);
  };
  const view = () => page.evaluate(() => window.__iron.view({ fidelity: "full" }));
  const bytes = async () => (await page.evaluate(() => window.__iron.command({ op: "frame_stats" }))).work.raster_bytes;
  await edit(`<composition id="$c" name="room" dims="3d"/>`);
  const room = (await view()).match(/<composition id="([^"]+)" name="room"/)[1];
  await page.evaluate((id) => window.__dock.addPanel({
    id: "room", component: "view", title: "room", params: { spec: { source: id, notation: "composition" } }, position: { referencePanel: "viewer", direction: "right" },
  }), room);
  await page.waitForTimeout(900);
  const box = await page.evaluate(() => {
    const b = document.querySelector('[data-panel-id="room"]').getBoundingClientRect();
    return { x: b.x + 2, y: b.y + 50, width: b.width - 4, height: b.height - 130 };
  });
  // How many CSS pixels are of each color, and their mean x.
  const colors = async (png) => {
    await settled(page);
    const shot = png ?? (await page.screenshot({ clip: box }));
    return page.evaluate(async ([src, dpr]) => {
      const img = await createImageBitmap(await (await fetch("data:image/png;base64," + src)).blob());
      const g = new OffscreenCanvas(img.width, img.height).getContext("2d");
      g.drawImage(img, 0, 0);
      const { data: p } = g.getImageData(0, 0, img.width, img.height);
      const out = {};
      for (let i = 0; i < p.length; i += 4) {
        const [r, g, b] = [p[i], p[i + 1], p[i + 2]].map((v) => (v > 240 ? 2 : v < 15 ? 0 : 1));
        const c = (out[`${r}${g}${b}`] ??= { n: 0, x: 0 });
        c.n++;
        c.x += (i / 4) % img.width;
      }
      for (const c of Object.values(out)) (c.x /= c.n * dpr), (c.n /= dpr * dpr);
      return out;
    }, [shot.toString("base64"), dpr]);
  };
  const png = (draw) => page.evaluate((draw) => {
    const c = document.createElement("canvas");
    (c.width = 200), (c.height = 100);
    new Function("g", draw)(c.getContext("2d"));
    return c.toDataURL("image/png").split(",")[1];
  }, draw);
  const load = async (name, data) => {
    await page.locator("[data-import-image-input]").last().setInputFiles({ name: name + ".png", mimeType: "image/png", buffer: Buffer.from(data, "base64") });
    await page.waitForFunction(async (n) => (await window.__iron.view({ fidelity: "full" })).includes(`name="${n}"`), name, { timeout: 8000 });
    await page.waitForTimeout(500);
    return (await view()).match(new RegExp(`<mesh id="([^"]+)" name="${name}"`))[1];
  };

  const start = await bytes();
  const halves = await load("halves", await png(`g.fillStyle="#f00";g.fillRect(0,0,100,100);g.fillStyle="#00f";g.fillRect(100,0,100,100)`));
  await page.keyboard.press("Escape");
  await page.waitForTimeout(200);
  let c = await colors();
  assert(c[200]?.n > 5000 && Math.abs(c[200].n / c["002"].n - 1) < 0.05, JSON.stringify(c));
  assert(c[200].x < c["002"].x, "the picture is mirrored");
  assert.equal((await bytes()) - start, 200 * 100 * 4);
  console.log("ok imported, upright, full strength");

  const whole = c;
  // The same page in a frame on a 2D page, as an agent sees both.
  const main = (await view()).match(/<composition id="([^"]+)"/)[1];
  await edit(`<embed in="${main}" name="window" x="40" y="40" w="300" h="300" source="${room}"/>`);
  for (const source of [room, main]) {
    const data = await page.evaluate(async (source) => {
      const start = await window.__iron.command({ op: "picture", source });
      for (let i = 0; i < 100; i++) {
        const r = await window.__iron.command({ op: "picture_poll", ticket: start.ticket, cancel: false });
        if (r.image) return r.image.data;
        if (r.error || start.error) throw new Error(JSON.stringify([start, r]));
        await new Promise((done) => setTimeout(done, 30));
      }
    }, source);
    c = await colors(Buffer.from(data, "base64"));
    assert(c[200]?.n > 1000 && c["002"]?.n > 1000, `picture of ${source}: ${JSON.stringify(c)}`);
  }
  await page.keyboard.press("ControlOrMeta+z");
  console.log("ok in agent pictures and a frame on a 2D page");

  await edit(`<set id="${halves}" mesh.crop_left="0.5"/>`);
  c = await colors();
  assert(!c[200] && c["002"].n > 5000, JSON.stringify(c));
  await edit(`<set id="${halves}" mesh.crop_left="0" transform3d.pos="0,0,-1"/>`);
  await edit(`<mesh in="${room}" name="twin" asset="image" image="${(await view()).match(/ image="([0-9a-f]{64})"/)[1]}" image_width="200" image_height="100" pos="0,1.2,-1"/>`);
  c = await colors();
  assert(c[200].n > 3000 && c["002"].n > 3000, JSON.stringify(c));
  assert.equal((await bytes()) - start, 200 * 100 * 4, "a crop, move or second plane uploaded pixels again");
  console.log("ok crop, move and a second plane share the pixels");
  await edit(`<delete id="${(await view()).match(/<mesh id="([^"]+)" name="twin"/)[1]}"/><set id="${halves}" transform3d.pos="0,0,0"/>`);
  assert.deepEqual(await colors(), whole);

  // Two see-through planes. The nearer covers the farther either way round.
  const near = await load("near", await png(`g.fillStyle="rgba(0,255,0,.9)";g.fillRect(50,0,100,100)`));
  const far = await load("far", await png(`g.fillStyle="rgba(255,255,0,.9)";g.fillRect(50,0,100,100)`));
  await page.keyboard.press("Escape");
  await edit(`<set id="${near}" transform3d.pos="0,0,0.6"/><set id="${far}" transform3d.pos="0,0,0.3"/>`);
  const shot = () => settled(page).then(() => page.screenshot({ clip: box }));
  const first = await shot();
  await edit(`<reparent id="${near}" in="${room}" first="true"/>`);
  const second = await shot();
  await edit(`<reparent id="${near}" in="${room}" after="${far}"/>`);
  assert(first.equals(second) && first.equals(await shot()), "document order changed what is in front");
  c = await colors();
  assert(c[200]?.n > 1000 && c["002"]?.n > 1000, "the clear sides hide the plane behind: " + JSON.stringify(c));
  console.log("ok see-through planes blend from the back");
  await page.keyboard.press("ControlOrMeta+z");
  await page.keyboard.press("ControlOrMeta+Shift+z");
  await page.waitForTimeout(300);
  assert(first.equals(await shot()), "undo and redo");

  // A document read back has no pixels until the host hands them over.
  const saved = await page.evaluate(() => window.__iron.save());
  assert(!saved.includes("iVBORw0KGgo"));
  await page.evaluate((s) => window.__iron.load(s), saved);
  await page.waitForTimeout(1200);
  assert(first.equals(await shot()), "reloaded");
  console.log("ok undo, redo and reload");
  assert.deepEqual(errors, []);
  console.log("PASS planes");
} catch (e) {
  if (process.env.OUT) await (browser.contexts()[0]?.pages()[0]?.screenshot({ path: process.env.OUT + "/planes.png" }));
  throw e;
} finally {
  await browser.close();
}
