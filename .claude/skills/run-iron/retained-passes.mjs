// WebGPU pass controls for iron_engine. Run headed on the scaled 60 Hz LG.
import { chromium } from "playwright-core";
import { counters, diff } from "./coax-counters.mjs";
import assert from "node:assert/strict";
const [left, top] = process.env.DISPLAY_XY.split(",").map(Number);
const browser = await chromium.launch({
  headless: false,
  executablePath:
    process.env.CHROME ||
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  args: [
    `--window-position=${left},${top}`,
    "--window-size=2560,1527",
    "--use-angle=metal",
  ],
});
try {
  const page = await browser.newPage({ viewport: null });
  const cdp = await page.context().newCDPSession(page);
  const host = await browser.newBrowserCDPSession();
  const cpu = async () =>
    (await host.send("SystemInfo.getProcessInfo")).processInfo;
  const { windowId } = await cdp.send("Browser.getWindowForTarget");
  await cdp.send("Browser.setWindowBounds", {
    windowId,
    bounds: { left, top, width: 2560, height: 1527 },
  });
  await page.route("http://localhost/", (r) =>
    r.fulfill({
      contentType: "text/html",
      body: '<body style="margin:0"><canvas width="5120" height="2880" style="width:100%"></canvas>',
    }),
  );
  await page.goto("http://localhost/");
  await page.evaluate(async () => {
    const w = new Worker(
      URL.createObjectURL(
        new Blob([`(${worker.toString()})()`], { type: "text/javascript" }),
      ),
    );
    function worker() {
      self.onmessage = async ({ data: canvas }) => {
        const a = await navigator.gpu.requestAdapter(),
          ts = a.features.has("timestamp-query");
        const d = await a.requestDevice({
          requiredFeatures: ts ? ["timestamp-query"] : [],
        });
        let fault;
        d.onuncapturederror = (e) => (fault = e.error.message);
        const ctx = canvas.getContext("webgpu"),
          format = navigator.gpu.getPreferredCanvasFormat();
        ctx.configure({ device: d, format, alphaMode: "premultiplied" });
        const tex = (sampleCount = 1) =>
          d
            .createTexture({
              size: [5120, 2880],
              format,
              sampleCount,
              usage:
                GPUTextureUsage.RENDER_ATTACHMENT |
                GPUTextureUsage.TEXTURE_BINDING,
            })
            .createView();
        const panel = tex(),
          ms = tex(4),
          off = tex();
        const make = (count, copy = false) => {
          const module = d.createShaderModule({
            code:
              "@vertex fn vs(@builtin(vertex_index)i:u32)->@builtin(position)vec4f{return vec4f(array(vec2f(-1,-1),vec2f(3,-1),vec2f(-1,3))[i],0,1);}" +
              (copy
                ? "@group(0) @binding(0) var t:texture_2d<f32>; @fragment fn fs(@builtin(position)p:vec4f)->@location(0)vec4f{return textureLoad(t,vec2i(p.xy),0);}"
                : "@fragment fn fs(@builtin(position)p:vec4f)->@location(0)vec4f{return vec4f(p.xy/vec2f(5120,2880),0.4,1);}"),
          });
          return d.createRenderPipeline({
            layout: "auto",
            vertex: { module },
            fragment: { module, targets: [{ format }] },
            multisample: { count },
          });
        };
        const one = make(1),
          four = make(4),
          copy = make(1, true);
        const group = d.createBindGroup({
          layout: copy.getBindGroupLayout(0),
          entries: [{ binding: 0, resource: panel }],
        });
        const query = ts && d.createQuerySet({ type: "timestamp", count: 2 });
        const resolve =
          ts &&
          d.createBuffer({
            size: 16,
            usage: GPUBufferUsage.QUERY_RESOLVE | GPUBufferUsage.COPY_SRC,
          });
        let mode = "empty",
          n = 0,
          times = [],
          sample = false,
          lat = [],
          sizes = new Set();
        self.onmessage = ({ data }) => {
          if (data !== "read") {
            mode = data.mode;
            n = 0;
            times = [];
            lat = [];
            sample = data.sample;
          }
          postMessage({ n, times, lat, fault, sizes: [...sizes] });
        };
        function tick() {
          const start = performance.now(),
            enc = d.createCommandEncoder(),
            values = times,
            delays = lat;
          const target = mode.startsWith("off")
            ? off
            : mode === "empty"
              ? null
              : ctx.getCurrentTexture();
          const dst = target === off ? off : target?.createView();
          if (target && target !== off)
            sizes.add(target.width + "x" + target.height);
          const draw = (view, pipeline, resolveTarget, first, last) => {
            const pass = enc.beginRenderPass({
              colorAttachments: [
                {
                  view,
                  resolveTarget,
                  loadOp: "clear",
                  clearValue: [(n % 2) * 0.1, 0.2, 0.3, 1],
                  storeOp: resolveTarget ? "discard" : "store",
                },
              ],
              ...(ts && sample
                ? {
                    timestampWrites: {
                      querySet: query,
                      ...(first ? { beginningOfPassWriteIndex: 0 } : {}),
                      ...(last ? { endOfPassWriteIndex: 1 } : {}),
                    },
                  }
                : {}),
            });
            if (pipeline) {
              pass.setPipeline(pipeline);
              if (pipeline === copy) pass.setBindGroup(0, group);
              pass.draw(3);
            }
            pass.end();
          };
          const composite = mode.includes("panel"),
            aa = mode.includes("4x");
          if (dst) {
            const out = composite ? panel : dst;
            draw(
              aa ? ms : out,
              mode.endsWith("clear") ? null : aa ? four : one,
              aa ? out : undefined,
              true,
              !composite,
            );
            if (composite) draw(dst, copy, undefined, false, true);
          }
          let read;
          if (ts && sample && dst) {
            read = d.createBuffer({
              size: 16,
              usage: GPUBufferUsage.MAP_READ | GPUBufferUsage.COPY_DST,
            });
            enc.resolveQuerySet(query, 0, 2, resolve, 0);
            enc.copyBufferToBuffer(resolve, 0, read, 0, 16);
          }
          d.queue.submit([enc.finish()]);
          n++;
          if (sample)
            d.queue
              .onSubmittedWorkDone()
              .then(() => delays.push(performance.now() - start));
          if (read)
            read.mapAsync(GPUMapMode.READ).then(() => {
              const [a, b] = new BigUint64Array(read.getMappedRange());
              values.push(Number(b - a) / 1e6);
              read.destroy();
            });
          requestAnimationFrame(tick);
        }
        tick();
        postMessage("ready");
      };
    }
    const canvas = document
      .querySelector("canvas")
      .transferControlToOffscreen();
    window.send = (m, list = []) =>
      new Promise((resolve, reject) => {
        w.onmessage = (e) => resolve(e.data);
        w.onerror = (e) => reject(Error(e.message));
        w.postMessage(m, list);
      });
    window.screens = new Set();
    function audit() {
      screens.add(
        [
          screenX,
          screenY,
          screen.width,
          screen.height,
          innerWidth,
          innerHeight,
          devicePixelRatio,
        ].join(),
      );
      requestAnimationFrame(audit);
    }
    audit();
    await send(canvas, [canvas]);
  });
  const send = (m) => page.evaluate((m) => send(m), m);
  const modes = [
    "empty",
    "off-clear",
    "clear",
    "off-1x",
    "1x",
    "4x",
    "panel-1x",
    "panel-4x",
  ];
  for (const mode of [...modes, ...modes.toReversed()]) {
    await send({ mode });
    await page.waitForTimeout(600);
    const before = await counters(cpu),
      start = await send("read");
    await page.waitForTimeout(2300);
    const end = await send("read"),
      cost = diff(before, await counters(cpu), end.n - start.n);
    await send({ mode, sample: true });
    await page.waitForTimeout(1300);
    const { times, lat, fault, sizes } = await send("read");
    const screens = await page.evaluate(() => [...window.screens]);
    assert.deepEqual(screens, [[left, top, 3008, 1692, 2560, 1440, 2].join()]);
    assert.ok(!fault, fault);
    assert.ok(end.n - start.n > 110 && lat.length > 45);
    if (!mode.startsWith("off") && mode !== "empty")
      assert.deepEqual(sizes, ["5120x2880"]);
    const quantiles = (xs) => {
      xs.sort((a, b) => a - b);
      return [0.5, 0.95].map((q) => xs[Math.floor(q * xs.length)]);
    };
    console.log(
      JSON.stringify({
        engine: "WebGPU control for iron_engine",
        mode,
        screens,
        frames: end.n - start.n,
        cost,
        gpu: quantiles(times),
        completion: quantiles(lat),
      }),
    );
  }
} finally {
  await browser.close();
}
