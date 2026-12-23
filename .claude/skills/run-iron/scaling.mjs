// iron_engine EN-18. Use a quiet machine, one headed Chrome at a time.
// Fixed input counts. Include work outside tick, in particular document calls.
import assert from "node:assert/strict";
import { chromium } from "playwright-core";
import { writeFileSync } from "node:fs";
import { settled } from "./settled.mjs";
const base = process.env.BASE ?? "http://localhost:5385/Ironfell/";
const panels = (process.env.PANELS ?? "layers,tour,entities,model,library").split(",");
const sizes = (process.env.SIZES ?? "64,1024,4096").split(",").map(Number);
const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const command = (page, op, args = {}) => page.evaluate((c) => __iron.command(c), { op, ...args });
const stats = (page) => command(page, "frame_stats");
const results = {},
  failures = [];

async function meter(page) {
  const cdp = await page.context().newCDPSession(page);
  const pending = new Map();
  let sessionId,
    seq = 0;
  cdp.on("Target.attachedToTarget", (e) => {
    if (e.targetInfo.type === "worker" && e.targetInfo.url.includes("/worker.ts")) sessionId = e.sessionId;
  });
  cdp.on("Target.receivedMessageFromTarget", (e) => {
    const { id, result, error } = JSON.parse(e.message);
    if (!pending.has(id)) return;
    const { resolve, reject } = pending.get(id);
    pending.delete(id);
    if (error) reject(Error(error.message));
    else resolve(result);
  });
  await cdp.send("Target.setAutoAttach", { autoAttach: true, waitForDebuggerOnStart: false, flatten: false });
  assert(sessionId, "engine worker missing");
  async function worker(method, params = {}) {
    const id = ++seq;
    const reply = new Promise((resolve, reject) => pending.set(id, { resolve, reject }));
    await cdp.send("Target.sendMessageToTarget", { sessionId, message: JSON.stringify({ id, method, params }) });
    return reply;
  }
  await cdp.send("Performance.enable");
  const main = async () =>
    (await cdp.send("Performance.getMetrics")).metrics.find((m) => m.name === "ThreadTime").value * 1000;
  await worker("Profiler.enable");
  await worker("Profiler.setSamplingInterval", { interval: 200 });
  return async (run) => {
    await worker("Profiler.start");
    const start = await main();
    await run();
    const cpu = (await main()) - start;
    const { profile: p } = await worker("Profiler.stop");
    const nodes = new Map(p.nodes.map((n) => [n.id, n]));
    assert(p.samples.length > 100, "short worker profile");
    let busy = 0;
    const parent = new Map(),
      stack = {};
    for (const n of nodes.values()) for (const c of n.children ?? []) parent.set(c, n.id);
    for (const [i, id] of p.samples.entries()) {
      const ms = p.timeDeltas[i] / 1000;
      if (["(idle)", "(program)", "(root)"].includes(nodes.get(id).callFrame.functionName)) continue;
      busy += ms;
      const seen = new Set();
      for (let n = id; n; n = parent.get(n)) {
        const f = nodes.get(n).callFrame.functionName;
        if (!seen.has(f)) stack[f] = (stack[f] ?? 0) + ms;
        seen.add(f);
      }
    }
    return {
      main: cpu,
      worker: busy,
      hot: Object.entries(stack)
        .sort((a, b) => b[1] - a[1])
        .slice(0, 30),
    };
  };
}

async function fixture(browser, kind) {
  const page = await browser.newPage({ viewport: { width: 1680, height: 1000 }, deviceScaleFactor: 2 });
  const errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  page.on("console", (m) => {
    if (/panicked at|GPUValidationError/.test(m.text())) errors.push(m.text());
  });
  await page.addInitScript(() => {
    const post = Worker.prototype.postMessage;
    window.calls = {};
    Worker.prototype.postMessage = function (m, ...rest) {
      if (m?.ty === "setUiInterest") window.watched = m.expressions;
      if (m?.fn) calls[m.fn] = (calls[m.fn] ?? 0) + 1;
      return post.call(this, m, ...rest);
    };
  });
  await page.goto(base + (kind === "demo" ? "?demo" : "?new=empty") + "&layout=default");
  await page.waitForFunction(() => window.__documentOpened && __iron.engine === "retained");
  await wait(600);
  const activate = async (id, ms = 250) => {
    await page.evaluate((id) => __dock.getPanel(id).api.setActive(), id);
    await wait(ms);
  };
  const tabs = await page.evaluate(() =>
    __dock.panels
      .filter((p) => p.params.spec.notation === "composition" && !["timeline", "library"].includes(p.id))
      .map((p) => p.id),
  );
  if (kind === "demo") {
    assert.equal(tabs.length, 7);
    for (const t of tabs) await activate(t);
  }
  const edit = async (xml) => {
    const r = await page.evaluate((xml) => __iron.edit(xml), "<edit>" + xml + "</edit>");
    assert.ok(r.ok, JSON.stringify(r.errors));
    return r.aliases;
  };
  // Every hidden lamp after the eighth has a diagnostic. No hidden lamp
  // should be visited to show a square in Layers or Inspector.
  const size = typeof kind === "number" ? kind : 0;
  if (size)
    await edit('<composition name="hidden" dims="3d">' + '<light kind="point"/>'.repeat(size) + "</composition>");
  const { $p, $q, $square } = await edit(
    '<composition id="$q" name="other"/><composition id="$p" name="probe"><rect id="$square" x="300" y="250" w="120" h="120" color="#336699"/></composition>',
  );
  assert($p && $q && $square, "missing fixture ids");
  const add = (id, source, referencePanel, notation = "composition") =>
    page.evaluate(
      ({ id, source, referencePanel, notation }) => {
        __dock
          .addPanel({
            id,
            component: "view",
            title: id,
            params: { spec: { source, notation } },
            position: { referencePanel, direction: "within" },
          })
          .api.setActive();
      },
      { id, source, referencePanel, notation },
    );
  if (kind !== "demo") {
    // One watched input, more sleeping bindings and offscreen atoms at each size.
    const aliases = await edit(
      '<composition name="rest"><rect id="$a" x="10" w="20" h="20"/><rect id="$b" x="{= $a.transform2d.x * 2}" w="20" h="20"/>' +
        Array.from(
          { length: size },
          (_, i) => `<rect ${i % 16 === 0 ? `id="$extra${i}"` : ""} x="{= $a.transform2d.x + 1}" w="10" h="10"/>`,
        ).join("") +
        "</composition>",
    );
    const markdown =
      `One :val{${aliases.$b}.transform2d.x}` +
      "\n\nMore text.".repeat(50) +
      Array.from(
        { length: Math.ceil(size / 16) },
        (_, i) => `\n\nRead :val{${aliases["$extra" + i * 16]}.transform2d.x}`,
      ).join("");
    const n = await command(page, "narrative_create", { name: "tour", markdown, actor: "human" });
    assert(n.ok);
    await add("tour", n.id, "layers", "narrative");
    await activate("layers");
  }
  await add("other", $q, tabs[0]);
  await add("probe", $p, tabs[0]);
  await wait(800);
  const measure = await meter(page);
  const camera = () => command(page, "view_camera", { panel: "probe" });
  const x = () => page.evaluate(async (id) => JSON.parse(await __iron.save()).facets.transform2d[id].x, $square);
  for (const panel of panels.filter((p) => !size || ["layers", "tour"].includes(p))) {
    await activate(panel, 500);
    await activate("probe");
    const visible = await page.evaluate(() => __dock.panels.filter((p) => p.api.isVisible).map((p) => p.id));
    for (const id of [panel, "selection", "timeline", "probe"]) assert(visible.includes(id), visible.join(","));
    if (panel === "tour") {
      const count = await page.evaluate(() => window.watched?.length ?? 0);
      if (!count) failures.push(kind + " Tour has no subscriptions");
      if (kind !== "demo") {
        assert.equal(await page.locator(".nb-value").count(), 1 + Math.ceil(size / 16));
        if (count !== 1) failures.push(kind + " watched offscreen marks");
        assert.equal(await page.locator(".nb-value").first().textContent(), "20");
      }
    }
    const box = await page.locator('[data-panel-id="probe"]').boundingBox();
    let c = await camera();
    for (let attempt = 0; !c.ok && attempt < 100; attempt++) {
      await wait(50);
      c = await camera();
    }
    assert(c.ok && Number.isFinite(c.zoom) && c.zoom > 0, JSON.stringify({ c, errors, kind, panel }));
    assert.equal(c.composition, $p);
    const a = [box.x + box.width / 2 + (360 - c.x) * c.zoom, box.y + box.height / 2 + (310 - c.y) * c.zoom];
    const move = (dx) => page.mouse.move(a[0] + dx, a[1]);
    await page.mouse.click(...a);
    await page.mouse.down();
    await move(10);
    await move(20);
    await page.mouse.up();
    await page.evaluate(() => __iron.undo());
    await move(0);
    await wait(400);
    assert.equal(await x(), 300);
    const record = async (action, run) => {
      const name = kind + "/" + panel + "/" + action;
      if (action === "idle") await settled(page);
      const before = await stats(page);
      await page.evaluate(() => {
        window.calls = {};
      });
      const out = await measure(async () => {
        await run();
        const end = action === "commit" || action === "undo";
        await wait(end ? 350 : 100);
        if (end) await settled(page);
      });
      const calls = await page.evaluate(() => window.calls);
      const after = await stats(page);
      const work = Object.fromEntries(
        Object.keys(after.work)
          .map((k) => [k, after.work[k] - before.work[k]])
          .filter(([, v]) => v),
      );
      const ticks = after.ticks - before.ticks;
      const draws = (after.views.probe ?? 0) - (before.views.probe ?? 0);
      const check = (v, msg) => {
        if (!v) failures.push(name + " " + msg);
      };
      console.log(name, ...["worker", "main"].map((t) => t + " " + out[t].toFixed(1)), ticks, draws);
      const perDraw = draws ? { worker: out.worker / draws, main: out.main / draws } : null;
      results[name] = { ...out, ticks, draws, perDraw, work, calls };
      check(!work.asks, "unexpected model request");
      check(!calls.narrative_values && !calls.narrative_value, "unrelated mark evaluated");
      if (action === "idle") check(!ticks, "awake while idle");
      if (action === "drag" || action === "pan") check(draws >= 30, "missed input");
      if (action === "switch") check(after.views.other > (before.views.other ?? 0) && draws > 0, "missing switch");
    };
    await record("idle", () => wait(400));
    await page.mouse.down();
    await record("drag", async () => {
      for (let i = 1; i <= 36; i++) await move(i * 2);
    });
    await record("commit", () => page.mouse.up());
    assert((await x()) > 300, "square did not move");
    await record("undo", () => page.evaluate(() => __iron.undo()));
    assert.equal(await x(), 300);
    await move(0);
    await page.mouse.down({ button: "middle" });
    await record("pan", async () => {
      for (let i = 1; i <= 36; i++) {
        await move(Math.min(i, 36 - i) * 3);
        if (i === 18) assert.notEqual((await camera()).x, c.x, "camera did not pan");
      }
    });
    await page.mouse.up({ button: "middle" });
    await record("switch", async () => {
      await activate("other", 160);
      await activate("probe", 160);
    });
    assert.deepEqual(errors, []);
  }
  await page.close();
}
const browser = await chromium.launch({
  headless: false,
  executablePath: process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  args: [
    "--use-angle=metal",
    "--ignore-gpu-blocklist",
    "--window-size=1700,1100",
    "--disable-backgrounding-occluded-windows",
  ],
});
console.log("iron_engine Chrome", browser.version(), "2x, CPU ms/window, ticks, probe draws");
try {
  assert(sizes.length && sizes.every((s) => Number.isSafeInteger(s) && s > 0));
  const order = ["empty", "demo", ...sizes];
  if (process.env.REVERSE) order.reverse();
  for (const kind of order) await fixture(browser, kind);
} finally {
  await browser.close();
  if (process.env.OUT) writeFileSync(process.env.OUT, JSON.stringify(results, null, 2));
}
// Compare after capture so paired runs can reverse the fixture order.
for (const [name, out] of Object.entries(results)) {
  const [kind, panel, action] = name.split("/");
  if (kind === "empty") continue;
  for (const control of Number(kind) > sizes[0] ? ["empty", sizes[0]] : ["empty"]) {
    const ref = results[control + "/" + panel + "/" + action];
    assert(ref, "missing control for " + name);
    for (const t of ["worker", "main"]) {
      const limit = ref[t] * 1.4 + { idle: 9, drag: 12, pan: 12, commit: 8, undo: 8, switch: 20 }[action];
      if (out[t] >= limit)
        failures.push(name + " " + t + " " + out[t].toFixed(1) + " ms exceeds " + limit.toFixed(1) + " vs " + control);
    }
  }
}
assert.deepEqual(failures, []);
console.log("PASS iron_engine scaling");
