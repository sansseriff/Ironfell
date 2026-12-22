// Editing one part of a large page projects that part alone, and leaves the
// pixels a full projection would.
// BASE=http://localhost:5379/Ironfell/ DPR=1 bun .claude/skills/run-iron/retained-parts.mjs
import { settled } from "./settled.mjs";
import assert from "node:assert/strict";
import { chromium } from "playwright-core";
const browser = await chromium.launch({
  executablePath: process.env.CHROME || "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  args: ["--use-angle=metal", "--enable-gpu"],
});
const cell = (i) =>
  `<path d="M${(i % 60) * 14 + 20} ${Math.floor(i / 60) * 12 + 20}l12 -4l2 14z" fill="#${((i * 7919) % 0xffffff).toString(16).padStart(6, "0")}"/>`;
const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="900" height="640"><g>${Array.from({ length: 2400 }, (_, i) => cell(i)).join("")}</g></svg>`;
try {
  const page = await browser.newPage({
    viewport: { width: 1600, height: 1000 },
    deviceScaleFactor: +(process.env.DPR || 1),
    colorScheme: "light",
  });
  const errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  page.on("console", (m) => /panicked|GPUValidation/i.test(m.text()) && errors.push(m.text()));
  await page.goto((process.env.BASE || "http://localhost:5173/Ironfell/") + "?new=empty&showcase=0");
  await page.waitForFunction(() => window.__documentOpened && window.__iron?.engine === "retained");
  await page.waitForTimeout(500);
  const edit = async (xml) => {
    const r = await page.evaluate((x) => window.__iron.edit(x), `<edit>${xml}</edit>`);
    assert(r.ok, JSON.stringify(r).slice(0, 600));
    return r;
  };
  const view = () => page.evaluate(() => window.__iron.view({ fidelity: "full" }));
  const root = (await view()).match(/<composition id="([^"]+)"/)[1];
  // Drawn below the SVG, so a wrong place in the order shows.
  await edit(`<rect in="${root}" name="under" x="60" y="60" w="500" h="300" fill.color="#224466"/>`);
  assert((await page.evaluate((x) => window.__iron.importSvg(x), svg)).ok);
  await page.waitForTimeout(700);
  const cells = (await view()).match(/<group id="([^"]+)"/)[1];
  const shapes = (n, x, y) => Array.from({ length: n }, (_, i) =>
    `<rect name="s${i}" x="${x + i * 22}" y="${y + (i % 3) * 9}" w="40" h="34" fill.color="#${["e03020", "20a040", "3050e0"][i % 3]}"/>`).join("");
  await edit(`
    <group in="${root}" name="clipped" x="80" y="90" group_clip.w="120" group_clip.h="40">${shapes(6, 0, 0)}</group>
    <group in="${root}" name="faded" x="260" y="90" appearance.opacity="0.5">${shapes(4, 0, 0)}</group>
    <group in="${root}" name="gone" x="400" y="90" appearance.opacity="0">${shapes(4, 0, 0)}</group>
    <group in="${root}" name="soft" x="80" y="190" blur.radius="3">${shapes(3, 0, 0)}
      <group name="inner" x="90" y="0" group_clip.w="60" group_clip.h="50">${shapes(4, 0, 0)}</group></group>
    <group in="${root}" name="nest" x="300" y="190"><group name="deep" x="0" y="0" group_clip.w="70" group_clip.h="50">${shapes(4, 0, 0)}</group></group>
    <group in="${root}" name="rows" id="$rows" x="80" y="290" repeat.count="4"><rect name="row" x="{= $rows.repeat.index * 30}" y="0" w="24" h="40" fill.color="#aa22aa"/></group>
    <group in="${root}" name="crowd" x="300" y="290" appearance.opacity="1">${shapes(90, 0, 0).replaceAll('w="40"', 'w="6"')}<group name="late" x="0" y="50" appearance.opacity="0">${shapes(3, 0, 0)}</group></group>
    <rect in="${root}" name="over" x="380" y="110" w="60" h="200" fill.color="#ddcc22"/>`);
  await page.mouse.move(1500, 950);
  await page.waitForTimeout(600);
  const xml = await view();
  const id = (name) => xml.match(new RegExp(`id="([^"]+)" name="${name}"`))[1];
  const work = async () => (await page.evaluate(() => window.__iron.command({ op: "frame_stats" }))).work;
  const box = await page.evaluate(() => {
    const all = [...document.querySelectorAll("[data-panel-id]")].map((e) => e.getBoundingClientRect());
    const b = all.sort((a, b) => b.width * b.height - a.width * a.height)[0];
    return { x: b.x, y: b.y };
  });
  const picture = async () => {
    await page.waitForTimeout(300);
    await settled(page);
    return page.screenshot({ clip: { x: box.x + 5, y: box.y + 60, width: 900, height: 560 } });
  };
  // A theme change projects and draws everything again, then back.
  const redrawn = async () => {
    const before = await work();
    for (const colorScheme of ["dark", "light"]) {
      await page.emulateMedia({ colorScheme });
      await page.waitForTimeout(200);
    }
    assert((await work()).projections > before.projections, "a theme change did not project the page");
    return picture();
  };
  let last = await redrawn();
  const check = async (name, change, act) => {
    const a = await work();
    await (act ? act() : edit(change));
    const kept = await picture();
    const b = await work();
    assert.equal(b.projections, a.projections, `${name}: projected the whole page`);
    assert(b.placements - a.placements <= 1100, `${name}: drew ${b.placements - a.placements} shapes again`);
    assert.equal(kept.equals(last), false, `${name}: the picture did not change`);
    const full = await redrawn();
    if (!full.equals(kept)) {
      if (process.env.OUT) for (const [k, v] of Object.entries({ kept, full })) await Bun.write(`${process.env.OUT}/${k}.png`, v);
      assert.fail(`${name}: differs from a full projection`);
    }
    last = full;
    console.log("ok", name, b.placements - a.placements, "shapes drawn again");
  };
  const set = (name, attrs) => `<set id="${id(name)}" ${attrs}/>`;
  await check("wider clip", set("clipped", 'group_clip.w="70"'));
  await check("clip in a clip's group", set("deep", 'group_clip.w="30"'));
  await check("clip inside a blur", set("inner", 'group_clip.w="25"'));
  await check("blur", set("soft", 'blur.radius="1"'));
  await check("blur off", set("soft", 'blur.radius="0"'));
  await check("layer off", set("faded", 'appearance.opacity="1"'));
  await check("layer on", set("faded", 'appearance.opacity="0.3"'));
  await check("fade out", set("faded", 'appearance.opacity="0"'));
  await check("fade in, in order", set("faded", 'appearance.opacity="1"'));
  await check("first showing", set("gone", 'appearance.opacity="0.6"'));
  await check("one more row", set("rows", 'repeat.count="7"'));
  await check("fewer rows", set("rows", 'repeat.count="2"'));
  await check("no rows", set("rows", 'repeat.count="0"'));
  await check("rows again", set("rows", 'repeat.count="5"'));
  // The same while large groups are carried by their motions.
  await check("a large group moves", set("crowd", 'x="320"') + `<set id="${cells}" transform2d.y="6"/>`);
  await check("rows beside a moved group", set("rows", 'repeat.count="3"'));
  await check("showing inside a moved group", set("late", 'appearance.opacity="1"'));
  await check("hiding inside a moved group", set("late", 'appearance.opacity="0"'));
  await check("a moved group fades", set("crowd", 'appearance.opacity="0.5"'));
  // Shapes made, deleted, reordered and moved between groups.
  await check("a shape made on top", `<rect in="${root}" name="top" x="350" y="100" w="60" h="60" fill.color="#00bbbb"/>`);
  await check("one made in a moved group", `<rect in="${id("crowd")}" name="low" x="30" y="10" w="90" h="60" fill.color="#bb00bb"/>`);
  await check("two groups made", `<group in="${root}" name="g1" x="90" y="130">${shapes(3, 0, 0)}</group><group in="${root}" name="g2" x="110" y="140">${shapes(3, 0, 0)}</group>`);
  await check("deleted", `<delete id="${id("over")}"/>`);
  await check("a deleted group and a new shape", `<delete id="${id("clipped")}"/><rect in="${root}" name="top2" x="300" y="100" w="60" h="60" fill.color="#bbbb00"/>`);
  await check("into another group", `<reparent id="${id("faded")}" in="${id("nest")}"/>`);
  await check("to the bottom", `<reparent id="${id("nest")}" in="${root}" first="true"/><set id="${cells}" transform2d.y="140"/>`);
  await check("into a moved group", `<reparent id="${id("soft")}" in="${id("crowd")}"/>`);
  await check("a new layer around a group", set("soft", 'appearance.opacity="0.4"'));
  await check("made inside a layer", `<rect in="${id("soft")}" name="mid" x="20" y="10" w="60" h="60" fill.color="#113311"/>`);
  await check("a moved group deleted", `<delete id="${id("crowd")}"/>`);
  await check("a shape under the cells", `<rect in="${root}" id="$floor" name="floor" x="20" y="200" w="700" h="60" fill.color="#999911"/><reparent id="$floor" in="${root}" first="true"/>`);
  await check("several at once", set("rows", 'repeat.count="6"') + set("faded", 'appearance.opacity="0"') + set("gone", 'x="370"'));
  for (const [key, n] of [["Meta+z", 3], ["Meta+Shift+z", 2]])
    for (let i = 0; i < n; i++) await check(`${key} ${i + 1}`, null, () => page.keyboard.press(key));
  assert.deepEqual(errors, []);
  console.log("PASS parts");
} finally {
  await browser.close();
}
