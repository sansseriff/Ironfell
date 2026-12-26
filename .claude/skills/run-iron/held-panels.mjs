// While a value moves, panels not in use neither read nor hear. Afterwards
// each shows what a freshly opened one shows (plans/specs/one-graph.md §2.8).
import assert from "node:assert/strict";
import { chromium } from "playwright-core";
const browser = await chromium.launch({
  executablePath: process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  args: ["--use-angle=metal", "--enable-gpu"],
});
try {
  const page = await browser.newPage({ viewport: { width: 1680, height: 1000 }, deviceScaleFactor: Number(process.env.DPR ?? 2) });
  page.setDefaultTimeout(5000);
  const errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  await page.addInitScript(() => {
    window.reads = {};
    window.heard = 0;
    const post = Worker.prototype.postMessage;
    Worker.prototype.postMessage = function (m, ...args) {
      if (m?.fn) reads[m.fn] = (reads[m.fn] ?? 0) + 1;
      return post.call(this, m, ...args);
    };
    const on = Worker.prototype.addEventListener;
    Worker.prototype.addEventListener = function (ty, f, ...rest) {
      if (ty === "message" && !this.counted) {
        this.counted = true;
        on.call(this, "message", (e) => void (e.data?.ty === "stateChanged" && window.heard++));
      }
      return on.call(this, ty, f, ...rest);
    };
  });
  await page.goto((process.env.BASE ?? "http://localhost:5385/Ironfell/") + "?new=empty&layout=default");
  await page.waitForFunction(() => window.__documentOpened && __iron.engine === "retained");
  const { aliases, ok, errors: refused } = await page.evaluate(() => __iron.edit(
    '<edit><composition id="$p" name="held"><rect id="$a" x="200" y="200" w="80" h="80" color="#336699"/><rect id="$b" x="{= $a.transform2d.x + 200}" y="200" w="80" h="80" color="#336699"/>' +
    '</composition></edit>'));
  assert(ok, JSON.stringify(refused));
  const { $a: a, $b: b, $p: p } = aliases;
  const n = await page.evaluate((x) => __iron.command({ op: "narrative_create", name: "held", markdown: `It is at :val{${x}}.`, actor: "human" }), b + ".transform2d.x");
  assert(n.ok, n.error);
  await page.evaluate(([p, n]) => {
    __dock.addPanel({ id: "held", component: "view", title: "held", params: { spec: { source: p, notation: "composition" } } }).api.setActive();
    __dock.addPanel({ id: "told", component: "view", title: "told", params: { spec: { source: n, notation: "narrative" } }, position: { referencePanel: "held", direction: "right" } }).api.setActive();
    for (const id of ["layers", "selection", "timeline"]) __dock.getPanel(id)?.api.setActive();
  }, [p, n.id]);
  await page.waitForTimeout(500);
  const at = async (x, y) => {
    const box = await page.locator('[data-panel-id="held"]').boundingBox();
    const c = await page.evaluate(() => __iron.command({ op: "view_camera", panel: "held" }));
    return [box.x + box.width / 2 + (x - c.x) * c.zoom, box.y + box.height / 2 + (y - c.y) * c.zoom];
  };
  const texts = () => page.evaluate(() => Object.fromEntries(["layers", "selection", "told"].map((id) => {
    const v = document.querySelector(`[data-view="${id}"]`);
    return [id, v.innerText + [...v.querySelectorAll("input")].map((i) => i.value).join("|")];
  })));
  const move = async (from, to, steps = 20) => {
    for (let i = 1; i <= steps; i++) {
      await page.mouse.move(from[0] + ((to[0] - from[0]) * i) / steps, from[1] + ((to[1] - from[1]) * i) / steps);
      await page.waitForTimeout(16);
    }
  };
  const count = async (run) => {
    await page.evaluate(() => { window.reads = {}; window.heard = 0; });
    await run();
    return page.evaluate(() => ({ reads: window.reads, heard: window.heard }));
  };
  const fresh = async (what) => {
    await page.waitForTimeout(500);
    const caught = await texts();
    const inspected = await page.evaluate((b) => __iron.command({ op: "leaf_json", nodes: [b], leaf: "transform2d.x" }), a);
    assert(caught.selection.includes(String(Math.round(inspected[a]))), `${what}: the Inspector shows ${inspected[a]}: ${caught.selection}`);
    const told = await page.evaluate((x) => __iron.command({ op: "narrative_value", expression: x }), b + ".transform2d.x");
    assert(caught.told.includes(told.text), `${what}: the text shows ${told.text}: ${caught.told}`);
    return caught;
  };

  const from = await at(240, 240), to = await at(400, 240);
  await page.mouse.click(...from);
  await page.waitForTimeout(300);
  if (process.env.SHOT) await page.screenshot({ path: process.env.SHOT });
  const before = await fresh("selected");

  await page.mouse.move(...from);
  await page.mouse.down();
  await move(from, [from[0] + 20, from[1]], 3);
  await page.waitForTimeout(100);
  const drag = await count(() => move([from[0] + 20, from[1]], to));
  assert.deepEqual(drag, { reads: {}, heard: 0 }, "a drag on a page: " + JSON.stringify(drag));
  await page.mouse.up();
  const after = await fresh("released");
  assert.notEqual(after.selection, before.selection);
  assert.notEqual(after.told, before.told);

  await page.mouse.move(...to);
  await page.mouse.down();
  await move(to, from);
  await page.keyboard.press("Escape");
  await page.mouse.up();
  assert.deepEqual(await fresh("cancelled"), after);

  // The Inspector's own scrub: it follows, the others hold.
  const input = await page.locator('[data-view="selection"] [data-leaf="transform2d.x"] input').boundingBox();
  const handle = [input.x + 25, input.y + 12];
  await page.keyboard.down("Alt");
  await page.mouse.move(...handle);
  await page.mouse.down();
  await move(handle, [handle[0] + 6, handle[1]], 3);
  const scrub = await count(() => move([handle[0] + 6, handle[1]], [handle[0] + 60, handle[1]]));
  assert(scrub.reads.inspect_nodes > 5, "the Inspector follows its own drag: " + JSON.stringify(scrub));
  for (const op of ["layers", "narrative_value", "machine_view", "timeline_rows"]) assert(!scrub.reads[op], "held: " + JSON.stringify(scrub));
  await page.mouse.up();
  await page.keyboard.up("Alt");
  assert.notEqual((await fresh("scrubbed")).told, after.told);

  // Playback: the clock's own reading goes on, and nothing else.
  await page.mouse.click(...(await at(240, 350)));
  const clip = await page.evaluate(([a, p]) => __iron.edit(`<edit><clip in="${p}" id="$c" start="0" prop="transform2d.y"><key t="0" value="200"/><key t="9" value="500"/></clip><link from="$c" to="${a}" rel="animates"/></edit>`), [a, p]);
  assert(clip.ok, JSON.stringify(clip.errors));
  await page.evaluate(() => __iron.command({ op: "clock_set", fields: JSON.stringify({ playing: true }) }));
  await page.waitForTimeout(300);
  const play = await count(() => page.waitForTimeout(600));
  await page.evaluate(() => __iron.command({ op: "clock_set", fields: JSON.stringify({ playing: false }) }));
  const y = await page.evaluate((a) => __iron.command({ op: "leaf_json", nodes: [a], leaf: "transform2d.y" }), a);
  assert(y[a] > 205, "nothing played: " + JSON.stringify(y));
  delete play.reads.clock_read;
  delete play.reads.scope_log; // the save of the edit above
  assert.deepEqual(play, { reads: {}, heard: 0 }, "playback: " + JSON.stringify(play));
  assert.equal(errors.length, 0, errors.join("\n"));
  console.log("PASS held panels");
} finally {
  await browser.close();
}
