// Run with the WebGPU build served at BASE. Observe the production worker
// without adding counters to editor code.
import { chromium } from "playwright-core";
import assert from "node:assert/strict";
const browser = await chromium.launch({
  executablePath: process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  args: ["--use-angle=metal", "--enable-gpu", "--ignore-gpu-blocklist"],
});
try {
  const page = await browser.newPage({ viewport: { width: 1680, height: 1000 } });
  const buffers = [];
  const passes = {};
  const events = [],
    errors = [];
  const gpu = process.env.GFX !== "webgl2";
  // PAN_CPU loads an archived WebGPU build and disables API interception.
  // The normal buffer assertions would bias the CPU comparison by logging
  // every write in one build and every allocation in the other.
  const pair = process.env.PAN_CPU;
  const instrument = gpu && !pair;
  const served = new Set();
  const cdp = pair && await browser.newBrowserCDPSession();
  const cpu = async () => (await cdp.send("SystemInfo.getProcessInfo")).processInfo;
  if (pair) {
    assert.ok(gpu && process.env.DENSE);
    for (const file of ["ironfell.js", "ironfell_bg.wasm"]) {
      await page.route("**/webgpu/" + file + "*", route => {
        if (new URL(route.request().url()).searchParams.has("url")) return route.continue();
        served.add(file);
        const path = ".agents/coax-pair/" + pair + "/webgpu/" + file;
        return route.continue({url: new URL(path, process.env.BASE ?? "http://localhost:5379/Ironfell/").href});
      });
    }
  }
  page.on("pageerror", (e) => errors.push(e.message));
  page.on("console", (msg) => {
    const s = msg.text();
    if (s.startsWith("attachments:")) passes[s] = (passes[s] ?? 0) + 1;
    if (s.startsWith("mesh:")) buffers.push(s.slice(5));
    if (s.startsWith("stroke:")) events.push(s.slice(7));
    if ((msg.type() === "error" && !s.includes("ERR_CONNECTION_REFUSED")) || /panicked at|validation error/i.test(s)) {
      console.error(s.slice(0, 800));
      errors.push(s);
    }
  });
  if (instrument) await page.route("**/webgpu/ironfell.js*", async (route) => {
    const response = await route.fetch();
    const prefix = `
    if(typeof GPUQueue!=="undefined"){
      const allocate=GPUDevice.prototype.createBuffer;
      GPUDevice.prototype.createBuffer=function(d){
        if(d.label==="Iron retained triangles"||d.label==="Iron placements") console.log("mesh:"+d.label+" "+d.size);
        return allocate.apply(this,arguments);
      };
      const write=GPUQueue.prototype.writeBuffer,pass=GPUCommandEncoder.prototype.beginRenderPass;
      GPUQueue.prototype.writeBuffer=function(b,offset,src,start=0,size){
        if(b.label==="Iron placements") console.log("mesh:placement-write "+(size===undefined?src.byteLength:size*(src.BYTES_PER_ELEMENT??1)));
        if(b.label?.startsWith("series ")) console.log("stroke:"+b.label+" "+(size===undefined?src.byteLength:size*(src.BYTES_PER_ELEMENT??1)));
        return write.apply(this,arguments);
      };
      GPUCommandEncoder.prototype.beginRenderPass=function(d){
        if(d.label==="Iron retained 2D") {
          const color=d.colorAttachments[0], mask=d.depthStencilAttachment?.view;
          console.log("attachments:"+(mask?"stencil":color.resolveTarget?"color-only":"direct"));
        }
        if(d.label==="series coverage") console.log("stroke:coverage");
        return pass.apply(this,arguments);
      };
    }`;
    await route.fulfill({ response, body: prefix + "\n" + (await response.text()) });
  });
  await page.goto(
    (process.env.BASE ?? "http://localhost:5379/Ironfell/") + "?demo&showcase=0&gfx=" + (gpu ? "webgpu" : "webgl2"),
  );
  await page.waitForFunction(() => window.__iron && window.__documentOpened && !document.querySelector(".loading"));
  if (process.env.COAX_FIXTURE) {
    const fixture = await Bun.file(process.env.COAX_FIXTURE).text();
    await page.evaluate(async (data) => {
      await window.__iron.load(data);
      window.__dock.getPanel("viewer").api.setActive();
    }, fixture);
    await page.waitForTimeout(2500);
  }
  const edit = async (xml) => {
    const r = await page.evaluate((x) => window.__iron.edit(x), "<edit>" + xml + "</edit>");
    assert.ok(r.ok, JSON.stringify(r.errors));
    return r.aliases;
  };
  if (process.env.LIVE_MESH) await page.evaluate(() => window.__iron.raster(false));
  const control = !!process.env.EMBEDDED;
  if (process.env.COAX_FIXTURE && !control) {
    // A saved document embeds its original standard definitions. Detach
    // their import tags in this disposable session so new placements load
    // the current definitions. Existing occurrences keep their own copy.
    const imports = await page.evaluate(async () => JSON.parse(await window.__iron.save()).facets.import);
    const detach = Object.entries(imports ?? {}).filter(([, v]) => v.source === "std:plot_line");
    if (detach.length) await edit(detach.map(([id]) => `<set id="${id}" import.source=""/>`).join(""));
  }
  const plot = (id, y, w) => `
    <place def="std:plot" id="${id}" in="#1" name="Retained ${y}" x="40" y="${y}" w="${w}" h="240" data="{= $source}" xKey="t" columns="{= list('a')}"/>
    <place def="std:plot_line" in="${id}" frame="{= ${id}.frame}" dataKey="a" stroke="#ff0088" strokeWidth="4" layout_item.column="1" layout_item.row="1" layout_item.w="fill" layout_item.h="fill"/>`;
  const dense = !!process.env.DENSE;
  const source = dense
    ? "record(t: range(0,10,16384), a: sin(range(0,10,16384)))"
    : "record(t: series(1,2,3,4,5), a: series(0,1,0,2,1))";
  const aliases = await edit(
    `<let in="#1" id="$source" name="samples" value="{= ${source}}"/>` + plot("$p", 20, 480) + plot("$q", 290, 350),
  );
  const wait = (ms) => page.waitForTimeout(ms);
  await wait(1600);
  const panel = page.locator('[data-panel-id="viewer"]');
  const box = await panel.boundingBox();
  console.log("initial", events);
  const pink = async () =>
    page.evaluate(
      async (bytes) => {
        const bitmap = await createImageBitmap(new Blob([new Uint8Array(bytes)], { type: "image/png" }));
        const ctx = new OffscreenCanvas(bitmap.width, bitmap.height).getContext("2d");
        ctx.drawImage(bitmap, 0, 0);
        const pixels = ctx.getImageData(0, 0, bitmap.width, bitmap.height).data;
        let count = 0,
          x = 0,
          y = 0;
        for (let i = 0; i < pixels.length; i += 4) {
          if (pixels[i] > 220 && pixels[i + 1] < 65 && pixels[i + 2] > 95 && pixels[i + 2] < 170) {
            count++;
            x += (i / 4) % bitmap.width;
            y += Math.floor(i / 4 / bitmap.width);
          }
        }
        return { count, x: x / count, y: y / count };
      },
      Array.from(await panel.screenshot()),
    );
  const before = await pink();
  assert.ok(before.count > 500);
  const timing = () => page.evaluate(() => window.__iron.timings(true));
  if (instrument) assert.equal(events.includes("coverage"), !control);
  const uploads = () => events.filter((s) => s.startsWith("series edges"));
  if (instrument && !control) assert.deepEqual(uploads(), [dense ? "series edges 262128" : "series edges 64"]);
  events.length = 0;
  await page.mouse.move(box.x + 300, box.y + 150);
  await page.mouse.down({ button: "middle" });
  await timing();
  for (let i = 1; i <= 60; i++) {
    await page.mouse.move(box.x + 300 + 2 * i, box.y + 150 + i);
  }
  const { phases, schedules } = await timing();
  console.log(JSON.stringify({ phases, schedules }));
  await page.mouse.up({ button: "middle" });
  await wait(600);
  console.log("pan", events);
  const after = await pink();
  console.log({ before, after });
  assert.ok(after.x - before.x > 90 && after.y - before.y > 45);
  assert.equal(after.count, before.count);
  // The first movement can bake newly visible tiles. Neither movement
  // should upload geometry. On the return trip both endpoints are warm.
  assert.deepEqual(uploads(), []);
  if (dense) {
    events.length = 0;
    buffers.length = 0;
    await page.mouse.down({ button: "middle" });
    await timing();
    const start = pair && await cpu();
    for (let i = 59; i >= 0; i--) await page.mouse.move(box.x + 300 + 2 * i, box.y + 150 + i);
    const end = pair && await cpu();
    const { phases, schedules } = await timing();
    if (pair) {
      assert.equal(served.size, 2);
      assert.equal(start.length, end.length);
      const ms = end.reduce((sum, p) => {
        const prior = start.find(q => q.id === p.id);
        assert.ok(prior, "Chrome process changed during pan");
        return sum + 1000 * (p.cpuTime - prior.cpuTime);
      }, 0);
      const frames = schedules["render: update"].n;
      assert.ok(frames > 0);
      console.log("pan CPU", JSON.stringify({pair, frames, ms, cpuPerRender:ms/frames, worker:phases.frame}));
    }
    console.log(JSON.stringify({ phases, schedules }));
    await page.mouse.up({ button: "middle" });
    await wait(600);
    console.log("warm", events);
    if (instrument) {
      const bytes = label => buffers.filter(b => b.startsWith(label)).map(b => Number(b.split(" ").at(-1)));
      const triangles = bytes("Iron retained triangles");
      const placements = bytes("Iron placements");
      const writes = bytes("placement-write");
      console.log("passes through warm pan", passes);
      console.log("warm GPU buffers", JSON.stringify({triangles:triangles.length, triangleBytes:triangles.reduce((a,b)=>a+b,0),
        writes:writes.length, writeBytes:writes.reduce((a,b)=>a+b,0), maxWrite:Math.max(0,...writes),
        largest:Math.max(0,...triangles), placements:placements.length, placementBytes:placements.reduce((a,b)=>a+b,0)}));
      if (!process.env.COAX_FIXTURE) {
        assert.ok(writes.length > 0, "expected the pan to update resident placements");
        assert.equal(placements.length, 0, "warm pan allocated a placement buffer");
      }
    }
    assert.deepEqual(events, []);
    const back = await pink();
    assert.equal(back.count, before.count);
    assert.ok(Math.abs(back.x - before.x) < 4 && Math.abs(back.y - before.y) < 4);
  }
  events.length = 0;
  if (!dense && !control) {
    await edit(`<set id="${aliases.$source}" let.value="{= record(t: series(1,2,3,4,5), a: series(0,1,2,2,1))}"/>`);
    await wait(500);
    const edited = await pink();
    console.log("edit", events, edited);
    if (instrument) assert.deepEqual(uploads(), ["series edges 32"]);
    if (instrument) assert.ok(events.filter((s) => s === "coverage").length >= 2);
    assert.notEqual(after.count, edited.count);
    for (const [key, expected] of [
      ["Meta+z", after],
      ["Meta+Shift+z", edited],
    ]) {
      events.length = 0;
      await page.keyboard.press(key);
      await wait(500);
      const image = await pink();
      console.log(key, events, image);
      assert.deepEqual(image, expected);
    }
  }
  events.length = 0;
  await wait(500);
  assert.deepEqual(events, []);
  assert.deepEqual(errors, []);
} finally {
  await browser.close();
}
