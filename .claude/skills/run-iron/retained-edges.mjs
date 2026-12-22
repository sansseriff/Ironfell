// Edges are drawn with 36 samples a pixel at rest, in 2D, in 3D and in agents'
// pictures. What is large and moving has 4; what stands still beside it, or is
// small, keeps its 36.
import { settled } from "./settled.mjs";
import assert from "node:assert/strict";
import { chromium } from "playwright-core";
const browser = await chromium.launch({
  executablePath: process.env.CHROME || "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  args: ["--use-angle=metal", "--enable-gpu"],
});
try {
  const page = await browser.newPage({ viewport: { width: 1600, height: 1000 }, deviceScaleFactor: +(process.env.DPR || 1), colorScheme: "light" });
  const errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  page.on("console", (m) => /panicked|validation/i.test(m.text()) && errors.push(m.text()));
  await page.goto((process.env.BASE || "http://localhost:5173/Ironfell/") + "?new=empty&showcase=0");
  await page.waitForFunction(() => window.__documentOpened && window.__iron?.engine === "retained");
  await page.waitForTimeout(400);
  const edit = async (xml) => {
    const r = await page.evaluate((x) => window.__iron.edit(x), `<edit>${xml}</edit>`);
    assert(r.ok, JSON.stringify(r).slice(0, 600));
    return r.aliases;
  };
  const main = (await page.evaluate(() => window.__iron.view({ fidelity: "full" }))).match(/<composition id="([^"]+)"/)[1];
  const { $r } = await edit(`<rect in="${main}" id="$r" x="120" y="120" w="160" h="160" rot="0.3" color="#000000"/>`);
  const { $c } = await edit(`<composition id="$c" name="room" dims="3d"><mesh asset="cube" look="unlit" color="#000000" rot="0.2,0.3,0.1"/></composition>`);
  await page.evaluate((id) => window.__dock.addPanel({
    id: "room", component: "view", title: "room", params: { spec: { source: id, notation: "composition" } }, position: { referencePanel: "viewer", direction: "right" },
  }), $c);
  await page.mouse.move(5, 990);
  await page.waitForTimeout(1200);
  const clip = (panel) => page.evaluate((panel) => {
    const b = document.querySelector(`[data-panel-id="${panel}"]`).getBoundingClientRect();
    return { x: b.x + 4, y: b.y + 50, width: b.width - 8, height: b.height - 130 };
  }, panel);
  const shot = async (panel, still = true) => (still && (await settled(page)), 0) || page.screenshot({ clip: await clip(panel) });
  /** How many shades there are, black and white included. */
  const shades = (png) => page.evaluate(async (src) => {
    const img = await createImageBitmap(await (await fetch("data:image/png;base64," + src)).blob());
    const g = new OffscreenCanvas(img.width, img.height).getContext("2d");
    g.drawImage(img, 0, 0);
    const p = g.getImageData(0, 0, img.width, img.height).data, seen = {};
    for (let i = 0; i < p.length; i += 4) seen[p[i]] = (seen[p[i]] ?? 0) + 1;
    return Object.values(seen).filter((n) => n > 1).length;
  }, png.toString("base64"));
  const flat = await shot("viewer"), solid = await shot("room");
  for (const [name, png] of [["2D", flat], ["3D", solid]]) {
    const n = await shades(png);
    console.log(name, "at rest:", n, "shades");
    assert(n > 20, `${name} edges at rest have ${n} shades`);
  }
  const presents = async () => (await page.evaluate(() => window.__iron.command({ op: "frame_stats" }))).work.presents;
  const idle = await presents();
  await page.waitForTimeout(400);
  assert.equal(await presents(), idle, "a page at rest is drawn once more, not for ever");
  console.log("ok smooth at rest, then idle");

  for (const source of [main, $c]) {
    const data = await page.evaluate(async (source) => {
      const start = await window.__iron.command({ op: "picture", source });
      for (let i = 0; i < 100; i++) {
        const r = await window.__iron.command({ op: "picture_poll", ticket: start.ticket, cancel: false });
        if (r.image) return r.image.data;
        if (r.error || start.error) throw new Error(JSON.stringify([start, r]));
        await new Promise((done) => setTimeout(done, 30));
      }
    }, source);
    const n = await shades(Buffer.from(data, "base64"));
    assert(n > 20, `an agent's picture of ${source} has ${n} shades`);
  }
  console.log("ok agents' pictures");

  // While it turns it is as smooth; stopped, it is the same picture as before.
  await edit(`<clip in="${main}" id="$k" name="turn" start="0" prop="transform2d.rot"><key t="0" value="0.3" easing="linear"/><key t="4" value="1.2" easing="linear"/></clip><link from="$k" to="${$r}" rel="animates"/>`);
  const clock = (fields) => page.evaluate((f) => window.__iron.command({ op: "clock_set", fields: JSON.stringify(f) }), fields);
  await clock({ playing: true, t: 0.5 });
  await page.waitForTimeout(500);
  const moving = await shades(await shot("viewer", false));
  console.log("2D in motion:", moving, "shades");
  assert(moving > 14, `a small shape has ${moving} shades in motion`);
  await clock({ playing: false, t: 0 });
  assert((await shot("viewer")).equals(flat), "stopped, it is what it was");

  // One that covers most of the view turns quickly instead.
  await edit(`<set id="${$r}" x="20" y="20" w="2000" h="2000"/>`);
  await clock({ playing: true, t: 0.5 });
  await page.waitForTimeout(500);
  const large = await shades(await shot("viewer", false));
  console.log("a large one in motion:", large, "shades");
  // Five, and four of the buttons over the page.
  assert(large <= 10, `${large} shades in motion`);
  await clock({ playing: false, t: 0 });
  assert.deepEqual(errors, []);
  console.log("PASS edges");
} finally {
  await browser.close();
}
