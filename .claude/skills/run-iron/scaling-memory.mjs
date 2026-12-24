// iron_engine WebGPU resource census after retiring submitted work and collecting JS.
// No strong references to allocations. Excludes canvas swapchains and driver padding.
import { chromium } from "playwright-core";
import assert from "node:assert/strict";
import { writeFileSync } from "node:fs";
import { engineSession } from "./engine-session.mjs";
function instrument() {
  const heap = new Set(),
    buffers = new Set(),
    textures = new Set(),
    queues = new Set();
  for (const method of ["instantiate", "instantiateStreaming"]) {
    const original = WebAssembly[method];
    WebAssembly[method] = async function (...args) {
      const result = await original.apply(this, args);
      const memory = (result.instance ?? result).exports.memory;
      if (memory) heap.add(new WeakRef(memory));
      return result;
    };
  }
  const destroyed = new WeakSet();
  for (const [create, Type, set] of [
    ["createBuffer", GPUBuffer, buffers],
    ["createTexture", GPUTexture, textures],
  ]) {
    const make = GPUDevice.prototype[create],
      drop = Type.prototype.destroy;
    GPUDevice.prototype[create] = function (...args) {
      const obj = make.apply(this, args);
      set.add(new WeakRef(obj));
      queues.add(this.queue);
      return obj;
    };
    Type.prototype.destroy = function () {
      destroyed.add(this);
      return drop.call(this);
    };
  }
  const live = (set) => new Set([...set].map((ref) => ref.deref()).filter((x) => x && !destroyed.has(x)));
  self.finish = () => Promise.all([...queues].map((q) => q.onSubmittedWorkDone()));
  self.census = () => {
    const sizes = {
      r8unorm: 1,
      rg8unorm: 2,
      rgba8unorm: 4,
      bgra8unorm: 4,
      "rgba8unorm-srgb": 4,
      "bgra8unorm-srgb": 4,
      rgba16float: 8,
      r16float: 2,
      rg16float: 4,
      r32float: 4,
      depth32float: 4,
      depth24plus: 4,
      "depth24plus-stencil8": 4,
      stencil8: 1,
    };
    const totals = { heap: 0, buffers: 0, textures: 0, formats: {} };
    for (const m of live(heap)) totals.heap += m.buffer.byteLength;
    for (const b of live(buffers)) totals.buffers += b.size;
    for (const t of live(textures)) {
      if (!sizes[t.format]) throw Error(t.format);
      for (let level = 0; level < t.mipLevelCount; level++) {
        const dim = (n) => Math.max(1, n >> level);
        const bytes =
          dim(t.width) *
          dim(t.height) *
          (t.dimension === "3d" ? dim(t.depthOrArrayLayers) : t.depthOrArrayLayers) *
          t.sampleCount *
          sizes[t.format];
        totals.textures += bytes;
        totals.formats[t.format] = (totals.formats[t.format] ?? 0) + bytes;
      }
    }
    return totals;
  };
}
const base = process.env.BASE ?? "http://localhost:5385/Ironfell/";
const browser = await chromium.launch({
  headless: false,
  executablePath: process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  args: ["--use-angle=metal", "--ignore-gpu-blocklist", "--window-size=1700,1100"],
});
const data = {};
try {
  const page = await browser.newPage({ viewport: { width: 1680, height: 1000 }, deviceScaleFactor: 2 });
  const errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  await page.route(/src-ui\/worker\.ts/, async (route) => {
    const r = await route.fetch();
    await route.fulfill({ response: r, body: `(${instrument})();\n` + (await r.text()) });
  });
  await page.goto(base + "?demo&layout=default");
  await page.waitForFunction(() => window.__documentOpened && __iron.engine === "retained");
  const { worker } = await engineSession(page);
  const tabs = await page.evaluate(() =>
    __dock.panels
      .filter((p) => p.params.spec.notation === "composition" && p.params.spec.source.startsWith("#"))
      .map((p) => [p.id, p.params.spec.source]),
  );
  assert.equal(tabs.length, 7);
  const activate = (id) => page.evaluate((id) => __dock.getPanel(id).api.setActive(), id);
  const add = (id, source, near) =>
    page.evaluate(
      ({ id, source, near }) =>
        __dock
          .addPanel({
            id,
            title: id,
            component: "view",
            params: { spec: { source, notation: "composition" } },
            position: { referencePanel: near, direction: "within" },
          })
          .api.setActive(),
      { id, source, near },
    );
  const read = async (name) => {
    await page.waitForTimeout(1200);
    const { work } = await page.evaluate(() => __iron.command({ op: "frame_stats" }));
    const finish = await worker("Runtime.evaluate", { expression: "self.finish()", awaitPromise: true });
    assert(!finish.exceptionDetails, JSON.stringify(finish));
    await worker("HeapProfiler.collectGarbage");
    const result = await worker("Runtime.evaluate", { expression: "self.census()", returnByValue: true });
    assert(!result.exceptionDetails, JSON.stringify(result));
    const r = result.result.value;
    assert(r.heap && r.buffers && r.textures, JSON.stringify(r));
    data[name] = { ...r, worlds: work.live_worlds, panels: work.live_panels };
    console.log(
      name,
      ...[r.heap, r.buffers, r.textures, r.buffers + r.textures].map((n) => (n / 1048576).toFixed(2)),
      work.live_worlds,
      work.live_panels,
    );
  };
  const probe = await page.evaluate(
    async () =>
      (await __iron.edit('<edit><composition id="$p" name="probe"><rect w="60" h="60"/></composition></edit>')).aliases
        .$p,
  );
  await activate("layers");
  await add("probe", probe, tabs[0][0]);
  console.log("iron_engine", browser.version(), "2x MiB wasm buffer texture GPU worlds panels");
  await read("initial probe");
  for (const [id] of tabs) {
    await activate(id);
    await read(id);
  }
  await activate("probe");
  await read("hidden");
  for (const [id] of tabs) await page.evaluate((id) => __dock.getPanel(id).api.close(), id);
  await read("closed");
  const world = tabs.find(([id]) => data[id].worlds > 0);
  assert(world, "never drew a 3D world");
  assert.equal(data.hidden.worlds, 0);
  assert.equal(data.closed.worlds, 0);
  const [name, source] = world;
  await add(name, source, "probe");
  await read("reopened " + name);
  assert.deepEqual(errors, []);
} finally {
  await browser.close();
  if (process.env.OUT) writeFileSync(process.env.OUT, JSON.stringify(data, null, 2));
}
