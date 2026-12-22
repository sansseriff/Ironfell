// Large groups move by one matrix. Every state must match a full redraw.
import assert from "node:assert/strict";
import { chromium } from "playwright-core";
const base = process.env.BASE || "http://localhost:5173/Ironfell/";
const browser = await chromium.launch({
  executablePath: process.env.CHROME || "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  args: ["--use-angle=metal", "--enable-gpu"],
});
const cell = (i) => {
  const x = (i % 40) * 11 + 60, y = Math.floor(i / 40) * 11 + 60;
  return `<path d="M${x} ${y}C${x + 12} ${y - 4} ${x + 12} ${y + 12} ${x + 2} ${y + 10}Z" fill="#${((i * 7919) % 0xffffff).toString(16).padStart(6, "0")}"/>`;
};
const cells = (a, b) => Array.from({ length: b - a }, (_, i) => cell(a + i)).join("");
// `flat` replays a bundle. The other holds layers, a clip and a blur.
const drawing = (flat) => `<svg xmlns="http://www.w3.org/2000/svg" width="700" height="560"><defs><clipPath id="c"><circle cx="250" cy="250" r="120"/></clipPath></defs>
${cells(0, 100)}<g id="all">${cells(100, 420)}<g id="inner"${flat ? "" : ' opacity=".5"'}>${cells(420, 700)}</g>
${flat ? "" : `<g id="round" clip-path="url(#c)"><g id="within">${cells(700, 900)}</g></g>`}
<g id="hollow"><g id="hollow-child"/></g><path id="red" d="M60 330h90v60h-90z" fill="#dd2200"/><path d="M200 330h90v60h-90z" fill="#0044cc" opacity=".6"/></g>${cells(900, 1000)}</svg>`;
try {
  const page = await browser.newPage({
    viewport: { width: 1500, height: 900 },
    deviceScaleFactor: +(process.env.DPR || 1),
    colorScheme: "light",
  });
  const errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  page.on("console", (m) => /panicked|GPUValidation/i.test(m.text()) && errors.push(m.text()));
  for (const flat of [true, false]) {
    await page.goto(base + "?new=empty&showcase=0");
    await page.waitForFunction(() => window.__documentOpened && window.__iron?.engine === "retained");
    await page.waitForTimeout(500);
    const r = await page.locator('[data-panel-id="viewer"]').boundingBox();
    const imported = await page.evaluate((x) => window.__iron.importSvg(x), drawing(flat));
    assert(imported.ok, JSON.stringify(imported).slice(0, 200));
    await page.mouse.move(r.x + 5, r.y + 300);
    await page.keyboard.press("Escape");
    await page.keyboard.press("Escape");
    await page.waitForTimeout(400);
    const view = () => page.evaluate(() => window.__iron.view({ fidelity: "full" }));
    const xml = await view();
    const id = (name) => xml.match(new RegExp(`id="([^"]+)" name="${name}"`))[1];
    const work = async () => (await page.evaluate(() => window.__iron.command({ op: "frame_stats" }))).work;
    const spent = async (f) => {
      const a = await work();
      await f();
      const b = await work();
      return Object.fromEntries(Object.keys(b).filter((k) => typeof b[k] === "number").map((k) => [k, b[k] - a[k]]));
    };
    const set = async (name, attrs) => {
      const res = await page.evaluate((x) => window.__iron.edit(x), `<edit><set id="${id(name)}" ${attrs}/></edit>`);
      assert(res.ok, JSON.stringify(res));
      await page.waitForTimeout(60);
    };
    const picture = async () => {
      await page.waitForTimeout(260);
      return (await page.screenshot({ clip: { x: r.x + 1, y: r.y + 1, width: r.width - 60, height: r.height - 90 } })).toString("base64");
    };
    const differ = (a, b) => page.evaluate(async (pngs) => {
      const [p, q] = await Promise.all(pngs.map(async (png) => {
        const image = await createImageBitmap(await (await fetch("data:image/png;base64," + png)).blob());
        const c = new OffscreenCanvas(image.width, image.height).getContext("2d");
        c.drawImage(image, 0, 0);
        return c.getImageData(0, 0, image.width, image.height).data;
      }));
      let n = 0;
      for (let i = 0; i < p.length; i += 4)
        if (Math.max(...[0, 1, 2].map((k) => Math.abs(p[i + k] - q[i + k]))) > 40) n++;
      return n / (p.length / 4);
    }, [a, b]);
    const matches = async (name) => {
      const kept = await picture();
      const full = await spent(async () => {
        await page.emulateMedia({ colorScheme: "dark" });
        await page.waitForTimeout(150);
        await page.emulateMedia({ colorScheme: "light" });
        await page.waitForTimeout(150);
      });
      assert(full.placements >= 1500, `${name}: not redrawn (${full.placements})`);
      // One matrix rounds an edge's coverage differently from another.
      const off = await differ(await picture(), kept);
      assert(off < 0.0005, `${flat ? "flat" : "layered"}, ${name}: ${(off * 100).toFixed(3)}% of pixels differ from a full redraw`);
      assert.equal(errors.length, 0, errors[0]);
    };
    const start = await picture();
    await set("all", 'x="3"');
    const slide = await spent(async () => {
      for (const x of [12, 25.5, 37.25]) await set("all", `x="${x}"`);
    });
    assert(slide.leaf_patches === 0 && slide.projections === 0 && slide.presents >= 3, JSON.stringify(slide));
    if (flat) assert.equal(slide.placements, 0, "moving a group placed its shapes again");
    const went = await differ(start, await picture());
    assert(went > 0.01, `the group did not move: ${went}`);
    await matches("move");
    // A shape in a moved group is still where it is drawn.
    await set("all", 'x="0"');
    // Half size, so a press placed where the shape was drags it half as far.
    await set("all", 'x="200" y="30" sx="0.5" sy="0.5"');
    const red = async () => Object.fromEntries(["x", "y"].map((k) => [k, 0]).map(([k]) => [k, +(new RegExp(`name="red"[^>]* ${k}="([^"]*)"`).exec(xmlNow)[1])]));
    let xmlNow = await view();
    const [was, spot] = [await red(), [200 + 105 / 2, 30 + 360 / 2]];
    await page.mouse.move(r.x + spot[0], r.y + spot[1]);
    await page.keyboard.down("Meta");
    await page.mouse.down();
    await page.mouse.move(r.x + spot[0] + 24, r.y + spot[1] + 13, { steps: 4 });
    await page.waitForTimeout(80);
    await page.mouse.up();
    await page.keyboard.up("Meta");
    await page.waitForTimeout(100);
    xmlNow = await view();
    const now = await red();
    assert(Math.abs(now.x - was.x - 48) < 0.01 && Math.abs(now.y - was.y - 26) < 0.01, `dragged by ${now.x - was.x}, ${now.y - was.y}`);
    await matches("a drag inside a moved group");
    await page.keyboard.press("Meta+z");
    await page.keyboard.press("Escape");
    await page.keyboard.press("Escape");
    await page.mouse.move(r.x + 5, r.y + 300);
    await set("all", 'rot="4" sx="1" sy="1"');
    await set("all", 'rot="11" x="90"');
    await matches("turn");
    // A theme change projects the page again, so begin motions anew here.
    await set("all", 'rot="6"');
    await set("inner", 'x="20" y="-14"');
    await set("inner", 'x="30" y="-24" rot="-5"');
    await set("all", 'x="70"');
    await matches("a moving group in a moving group");
    await set("all", 'x="60"');
    await set("red", 'x="24" color="#00aa33"');
    await matches("an edit inside a moving group");
    await set("all", 'x="50"');
    await set("all", 'opacity="0.7"');
    await set("all", 'x="40"');
    await matches("opacity on a moved group");
    await set("all", 'opacity="1" rot="0"');
    const hollow = await spent(() => set("hollow", 'x="9"'));
    assert.equal(hollow.projections, 0, "moving an empty group projected the page");
    if (!flat) {
      await set("within", 'x="30"');
      await set("within", 'x="60" rot="3"');
      await matches("a group moving behind a clip");
    }
    await set("all", 'sx="1.4" sy="1.4"');
    await set("all", 'sx="1.8" sy="1.8" x="-20" y="-60"');
    await page.waitForTimeout(300);
    await matches("growing");
    await set("all", 'sx="1" sy="1" x="40" y="0"');
    await page.mouse.move(r.x + 400, r.y + 300);
    await page.keyboard.down("Control");
    for (const dy of [-6, -6]) await page.mouse.wheel(0, dy);
    await page.keyboard.up("Control");
    await set("all", 'x="55"');
    await page.mouse.wheel(0, 9);
    await set("all", 'x="60"');
    await page.waitForTimeout(300);
    await matches("moving while zooming");
    for (let i = 0; i < 3; i++) await page.keyboard.press("Meta+z");
    await matches("undo");
  }
  console.log("iron_engine group motion passed");
} finally {
  await Promise.race([browser.close(), new Promise((r) => setTimeout(r, 2000))]);
}
process.exit(0);
