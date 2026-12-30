// The demo (plans/specs/demo.md) as a visitor meets it: every page opens whole, every model
// answers, and a real drag on each page changes what it says it does.
//   BASE=http://localhost:5173/Ironfell/ SCHEME=dark DPR=2 OUT=/tmp/shots bun retained-demo.mjs
import { chromium } from "playwright-core";
import assert from "node:assert/strict";
const { BASE = "http://localhost:5173/Ironfell/", SCHEME = "light", DPR = "1", OUT, CHROME } = process.env;
const browser = await chromium.launch({
  executablePath: CHROME || "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  args: ["--use-angle=metal", "--enable-gpu", "--ignore-gpu-blocklist"],
});
// Page, the parameter a drag writes, and the drag, in the page's px. The 3D views' solids and
// buttons (a click) are the page's too; `ORBITS` drags empty space in a 3D view.
const DRAGS = [
  ["heatsink", "airflow", [1197, 236], [1330, 236]],
  ["cantilever beam", "load position a (m)", [1405, 360], [1250, 360]],
  ["achromatic doublet", "R1", [364, 232], [380, 232]],
  ["ising model", "T", [974, 220], [900, 220]],
  ["low-pass filter", "fc", [568, 150], [650, 150]],
  ["solar + battery", "peak solar kW", [648, 402], [648, 340]],
  ["cryogenic coax", "L", [1359, 791], [1300, 780]],
];
const MORE = [
  ["heatsink", "cut", [523, 280], [608, 270]],
  ["cantilever beam", "load position a (m)", [646, 422], [496, 398]],
  ["ising model", "running", [861, 291], null],
];
const ORBITS = { "heatsink": [192, 830], "cantilever beam": [192, 766], "achromatic doublet": [860, 930], "cryogenic coax": [900, 440] };
try {
  const page = await browser.newPage({ viewport: { width: 1680, height: 1000 }, deviceScaleFactor: +DPR, colorScheme: SCHEME });
  const errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  await page.goto(BASE + "?demo&layout=default");
  await page.waitForFunction(() => globalThis.__documentOpened);
  const run = async (script) => {
    const r = await page.evaluate((s) => __iron.code.run(s), script);
    assert.ok(r.ok, JSON.stringify(r));
    return r.returned;
  };
  const doc = JSON.parse(await page.evaluate(() => __iron.save()));
  const named = (ty, name, parent) => Object.keys(doc.nodes).find((k) => doc.nodes[k].ty === ty && doc.facets.name[k]?.text === name && (!parent || doc.nodes[k].parent === parent));
  const value = (id) => page.evaluate(async (n) => (await __iron.code.run(`return (await iron.get('${n}')).leaves['let.value'].resolved`)).returned, id);
  const tabs = await page.evaluate(() => __dock.panels.filter((p) => p.params?.spec?.notation === "composition" && p.params.spec.source.startsWith("#")).map((p) => [p.id, p.params.spec.source]));
  // The last two are tried in diagram.mjs and iron-map.ts.
  assert.deepEqual(tabs.map((t) => t[1]), [...DRAGS.map((d) => d[0]), "how iron works", "iron"].map((n) => named("composition", n)), "a tab for each page, in order, and none for the 3D scenes inside them");
  for (const [name, param, from, to] of DRAGS) {
    const id = named("composition", name), panel = tabs.find((t) => t[1] === id)[0];
    await page.evaluate((i) => __dock.getPanel(i).api.setActive(), panel);
    await page.waitForFunction((c) => __iron.code.run("return (await iron.index()).codeModels").then((r) => r.returned.filter((m) => m.composition === c).every((m) => m.status === "ready")), id, { timeout: 15000 });
    await page.waitForTimeout(700);
    if (OUT) await page.screenshot({ path: `${OUT}/${panel}-${SCHEME}.png` });
    const box = await page.locator(`[data-panel-id="${panel}"]`).boundingBox();
    const camera = await page.evaluate((p) => __iron.command({ op: "view_camera", panel: p }), panel);
    const at = ([x, y]) => [box.x + box.width / 2 + (x - camera.x) * camera.zoom, box.y + box.height / 2 + (y - camera.y) * camera.zoom];
    const [l, t] = at([0, 0]), [r, b] = at([1600, 1000]);
    assert.ok(l >= box.x - 1 && t >= box.y - 1 && r <= box.x + box.width + 1 && b <= box.y + box.height + 1, `${name} is all in view: ${[l, t, r, b]} in ${Object.values(box)}`);
    const drag = async (from, to) => {
      await page.mouse.move(...at(from));
      await page.waitForTimeout(100);
      await page.mouse.down();
      if (to) await page.mouse.move(...at(to), { steps: 6 });
      await page.mouse.up();
      await page.waitForTimeout(400);
    };
    if (param === "R1" || param === "peak solar kW") {
      const rim = param === "R1";
      const model = named("code_model", rim ? "ray trace" : "planner page", id);
      const read = () => run(`return (await iron.get('${model}')).data.${rim ? "rms" : "peak"}`);
      const before = await read(), input = named("let", param, id), original = await value(input);
      assert.ok(Number.isFinite(before));
      await page.mouse.move(...at(from));
      await page.mouse.down();
      await page.mouse.move(...at(to), { steps: 6 });
      await page.waitForTimeout(350);
      assert.notEqual(await read(), before, name + " changed before release");
      assert.equal(await value(input), original, "preview does not write the parameter");
      await page.keyboard.press("Escape");
      await page.mouse.up();
      await page.waitForTimeout(350);
      assert.equal(await read(), before, name + " cancelled the preview");
      assert.equal(await value(input), original);
    }
    const spin = ORBITS[name];
    for (const [, key, a, z] of [...MORE.filter((m) => m[0] === name), [name, param, from, to]]) {
      const let_ = named("let", key, id), before = await value(let_);
      await drag(a, z);
      const after = await value(let_);
      assert.notEqual(after, before, `${name}: the drag changes ${key}`);
      if (name === "heatsink") {
        const world = named("composition", "heatsink 3D");
        const hits = await run(`return await iron.raycast('${world}', [-5,0.2,0], [1,0,0])`);
        assert.equal(hits.length, 2, "the ghost and solid are present");
        const cut = await value(named("let","cut",id));
        assert.ok(Math.abs(hits[1].point[0]-cut*0.1) < 1e-5, "the filled face follows the section");
      }
      if (name === "cryogenic coax") {
        const world = named("composition", "coax 3D");
        const meshes = await run(`return (await iron.scene3d('${world}')).map(m => m.id)`);
        for (const jacket of ["jacket", "open"])
          assert.ok(meshes.includes(named("mesh", jacket)), "coax jacket present: " + jacket);
      }
      console.log(name, key, before, "->", after);
      await page.keyboard.press("Meta+z");
      await page.waitForTimeout(400);
      assert.equal(await value(let_), before, `${name}: one undo takes ${key} back`);
    }
    if (spin) {
      const facets = async () => JSON.parse(await page.evaluate(() => __iron.save())).facets;
      if (name === "heatsink") {
        const before = await facets();
        await drag([590, 590], [660, 568]);
        const after = await facets();
        assert.deepEqual(after.transform3d, before.transform3d, "the body stays with the ghost");
        assert.notDeepEqual(after.orbit, before.orbit, "dragging the body turns the view");
        await page.keyboard.press("Meta+z");
        await page.waitForTimeout(400);
        // The first orbit adds a facet. Undo restores the original camera there.
        const frame = Object.keys(after.orbit).find(k => after.orbit[k].yaw !== before.orbit?.[k]?.yaw);
        assert.ok(frame);
        assert.deepEqual((await facets()).orbit[frame], before.orbit?.[frame] ??
          { yaw: 0, pitch: Math.fround(0.5743), zoom: 1 }, "one undo restores the view");
      }
      const was = await facets();
      await drag(spin, [spin[0] + 100, spin[1] - 25]);
      const now = await facets();
      const frames = Object.keys(doc.nodes).filter((k) => doc.nodes[k].ty === "embed");
      const turned = frames.filter((k) => JSON.stringify(now.orbit?.[k]) !== JSON.stringify(was.orbit?.[k]));
      assert.equal(turned.length, 1, `${name}: a drag turns its 3D view`);
      for (const k of frames) assert.deepEqual(now.transform2d[k], was.transform2d[k], `${name}: and leaves its frame`);
    }
  }
  assert.deepEqual(errors, []);
  assert.deepEqual((await run("return (await iron.index()).codeModels")).filter((m) => m.error).map((m) => m.name + ": " + m.error), []);
  console.log("ok");
} finally {
  await browser.close();
}
