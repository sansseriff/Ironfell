// Only what changed is drawn again: boxes over the picture that is there, and
// the strips a pan uncovers. What it leaves is what drawing it all gives.
// BASE=http://localhost:5379/Ironfell/ DPR=1 bun .claude/skills/run-iron/retained-boxes.mjs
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
  await page.goto((process.env.BASE || "http://localhost:5173/Ironfell/") + "?new=empty");
  await page.waitForFunction(() => window.__documentOpened && window.__iron?.engine === "retained");
  await page.waitForTimeout(400);
  const edit = async (xml) => {
    const r = await page.evaluate((x) => window.__iron.edit(x), `<edit>${xml}</edit>`);
    assert(r.ok, JSON.stringify(r).slice(0, 600));
    return r.aliases;
  };
  const main = (await page.evaluate(() => window.__iron.view({ fidelity: "full" }))).match(/<composition id="([^"]+)"/)[1];
  const slant = (id, x, y, extra = "") => `<rect in="${main}" id="$${id}" name="${id}" x="${x}" y="${y}" w="70" h="70" rot="0.3" color="#204060" ${extra}/>`;
  const ids = await edit(`
    ${slant("still", 60, 80)}${slant("under", 210, 90)}${slant("mover", 220, 110)}${slant("over", 260, 120, 'appearance.opacity="0.5"')}
    <group in="${main}" id="$soft" name="soft" x="420" y="100" blur.radius="6"><rect name="in" w="60" h="60" color="#a02020"/></group>
    <group in="${main}" id="$cut" name="cut" x="60" y="260" group_clip.w="90" group_clip.h="60"><rect id="$inner" name="inner" w="80" h="80" rot="0.4" color="#208040"/></group>
    <text in="${main}" id="$words" x="230" y="280" content="Changed boxes" size="28"/>`);
  const { $room, $ball } = await edit(`<composition id="$room" name="room" dims="3d"><mesh id="$ball" asset="cube" look="unlit" color="#000000" rx="0.2" ry="0.3" rz="0.1"/></composition>`);
  const box = await page.evaluate(() => {
    const b = document.querySelector('[data-panel-id="viewer"]').getBoundingClientRect();
    return { x: b.x, y: b.y, w: b.width, h: b.height };
  });
  await page.mouse.move(box.x + box.w - 30, box.y + 250);
  const clip = { x: box.x + 4, y: box.y + 60, width: box.w - 80, height: box.h - 150 };
  const work = async () => (await page.evaluate(() => window.__iron.command({ op: "frame_stats" }))).work;
  const picture = async () => (await page.waitForTimeout(250), await settled(page), page.screenshot({ clip }));
  const redrawn = async () => {
    for (const colorScheme of ["dark", "light"]) {
      await page.emulateMedia({ colorScheme });
      await page.waitForTimeout(150);
    }
    return picture();
  };
  /** How many pixels differ, and by how much at most. */
  const apart = (...two) => page.evaluate(async (two) => {
    const [a, b] = await Promise.all(two.map(async (src) => {
      const img = await createImageBitmap(await (await fetch("data:image/png;base64," + src)).blob());
      const g = new OffscreenCanvas(img.width, img.height).getContext("2d");
      g.drawImage(img, 0, 0);
      return g.getImageData(0, 0, img.width, img.height).data;
    }));
    let [n, most] = [0, 0];
    for (let i = 0; i < a.length; i += 4) {
      const by = Math.max(...[0, 1, 2].map((k) => Math.abs(a[i + k] - b[i + k])));
      n += by > 0;
      most = Math.max(most, by);
    }
    return { n, most };
  }, two.map((p) => p.toString("base64")));
  let last = await redrawn();
  // Drawn from another corner, one of a pixel's 36 samples may round the other
  // way.
  const check = async (name, act) => {
    const a = await work();
    await (typeof act === "string" ? edit(act) : act());
    const kept = await picture(), b = await work();
    assert(b.boxes > a.boxes, `${name}: drew no boxes`);
    assert(!kept.equals(last), `${name}: nothing changed`);
    const full = await redrawn();
    const off = full.equals(kept) ? { n: 0, most: 0 } : await apart(kept, full);
    if (off.n > 20 || off.most > 8) {
      if (process.env.OUT) for (const [k, v] of Object.entries({ kept, full })) await Bun.write(`${process.env.OUT}/${k}.png`, v);
      assert.fail(`${name}: differs from drawing it all: ${JSON.stringify(off)}`);
    }
    last = full;
    console.log("ok", name, b.boxes - a.boxes, "boxes", off.n ? `${off.n} pixels off by ${off.most}` : "");
  };
  const set = (id, attrs) => `<set id="${ids["$" + id]}" ${attrs}/>`;
  await check("a shape between two others", set("mover", 'x="240" y="100"'));
  await check("far, two boxes", set("mover", 'x="560" y="330"'));
  await check("a blurred group", set("soft", 'x="450"'));
  await check("a wider blur", set("soft", 'blur.radius="11"'));
  await check("inside a clip", set("inner", 'x="20"'));
  await check("text", set("words", 'content="Boxes changed"'));
  await check("fainter", set("over", 'appearance.opacity="0.2"'));
  const pan = (...by) => async () => {
    for (const [x, y] of by) {
      await page.mouse.wheel(x, y);
      await page.waitForTimeout(40);
    }
  };
  await check("a pan", pan([13, 7]));
  await check("a pan of many steps", pan([-30, 11], [5, -40], [-9, 3], [40, 20]));
  await check("a pan while a shape moves", async () => {
    const steps = pan([9, 4], [9, 4], [-4, 2])();
    for (let i = 0; i < 4; i++) await edit(set("mover", `x="${500 - 40 * i}"`));
    await steps;
  });
  await edit(`<embed in="${main}" name="window" x="600" y="80" w="160" h="140" source="${$room}"/>`);
  last = await redrawn();
  await check("a 3D view turns", `<set id="${$ball}" rx="0.5" ry="0.9" rz="0.1"/>`);
  await check("a shape beside a 3D view", set("mover", 'x="300"'));

  // One small thing goes round for ever, and the rest is drawn finely.
  await edit(`<clip in="${main}" id="$k" name="turn" start="0" prop="transform2d.rot"><key t="0" value="0" easing="linear"/><key t="60" value="60" easing="linear"/></clip><link from="$k" to="${ids.$mover}" rel="animates"/>`);
  const clock = (fields) => page.evaluate((f) => window.__iron.command({ op: "clock_set", fields: JSON.stringify(f) }), fields);
  const corner = () => page.screenshot({ clip: { ...clip, width: 140 } });
  await page.waitForTimeout(250);
  await settled(page);
  const fine = await corner();
  await clock({ playing: true, t: 1 });
  // The whole view is drawn anew, quickly, and refined with the clock running.
  await pan([0, 5000], [0, -5000])();
  const a = await work();
  await page.waitForTimeout(900);
  const still = await corner(), off = await apart(fine, still);
  if (process.env.OUT) for (const [k, v] of Object.entries({ fine, still })) await Bun.write(`${process.env.OUT}/${k}.png`, v);
  assert(off.n <= 20 && off.most <= 8, `still shapes are refined beside one that moves: ${JSON.stringify(off)}`);
  assert((await work()).boxes - a.boxes > 20, "the moving one is drawn as boxes");
  await clock({ playing: false });
  assert.deepEqual(errors, []);
  console.log("PASS boxes");
} finally {
  await browser.close();
}
