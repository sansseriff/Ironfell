// Run against the regular iron_engine editor. Only the timed stress test
// substitutes the worker clock. Native cadence uses untouched worker rAF.
import { counters, diff } from "./coax-counters.mjs";
import { chromium } from "playwright-core";
import { readFileSync } from "node:fs";
import assert from "node:assert/strict";
const screen = process.env.DISPLAY_XY;
const [width, height] = (process.env.WINDOW_SIZE || "1680,980")
  .split(",")
  .map(Number);
const browser = await chromium.launch({
  headless: !screen,
  executablePath:
    process.env.CHROME ||
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  args: [
    ...(screen
      ? ["--window-position=" + screen, `--window-size=${width},${height}`]
      : []),
    "--use-angle=metal",
    "--enable-gpu",
    "--ignore-gpu-blocklist",
  ],
});
try {
  const cdp = await browser.newBrowserCDPSession();
  const cpu = async () =>
    (await cdp.send("SystemInfo.getProcessInfo")).processInfo;
  if (process.env.COUNTERS) await counters(cpu);
  for (const count of (process.env.SCENES || "32,512,2048,coax").split(",")) {
    const page = await browser.newPage({
      viewport: screen ? null : { width: 1680, height: 1000 },
    });
    if (screen) {
      const cdp = await page.context().newCDPSession(page);
      const { windowId } = await cdp.send("Browser.getWindowForTarget");
      const [left, top] = screen.split(",").map(Number);
      await cdp.send("Browser.setWindowBounds", {
        windowId,
        bounds: { left, top, width, height },
      });
    }
    if (process.env.SCALE)
      await page.addInitScript((renderScale) => {
        localStorage.setItem(
          "iron.settings.v1",
          JSON.stringify({ renderScale }),
        );
      }, process.env.SCALE);
    // Fit the same CSS layout into a smaller high-refresh window.
    // Preserve the monitor's reported screen dimensions and DPR.
    let fit;
    if (process.env.FIT_5K) {
      assert.ok(screen && process.env.SCALE);
      const session = await page.context().newCDPSession(page);
      const metrics = await page.evaluate(() => ({
        width: innerWidth,
        height: innerHeight,
        screen: [
          screenX,
          screenY,
          screen.width,
          screen.height,
          devicePixelRatio,
        ],
      }));
      assert.equal(
        metrics.screen.join(","),
        screen + "," + process.env.SCREEN_SIZE,
      );
      fit = {
        ...metrics,
        scale: Math.min(metrics.width / 2560, metrics.height / 1440),
      };
      await session.send("Emulation.setDeviceMetricsOverride", {
        width: 2560,
        height: 1440,
        deviceScaleFactor: 0,
        mobile: false,
        scale: fit.scale,
      });
    }
    const errors = [];
    page.on("pageerror", (e) => errors.push(String(e)));
    page.on("console", (m) => {
      if (/panicked at|GPUValidationError|uncaptured error/i.test(m.text()))
        errors.push(m.text());
    });
    await page.goto(
      (process.env.BASE || "http://localhost:5173/Ironfell/") +
        "?new=empty&showcase=0",
    );
    await page.waitForFunction(
      () =>
        window.__documentOpened &&
        window.__iron?.scope().current &&
        window.__iron.engine === "retained",
    );
    const worker = page
      .workers()
      .find((w) => w.url().includes("/src-ui/worker.ts"));
    const stats = () =>
      page.evaluate(() => window.__iron.command({ op: "frame_stats" }));
    const pan = count !== "coax";
    const grid = !count.startsWith("coax");
    if (grid) {
      const result = await page.evaluate(
        (n) =>
          window.__iron.code.run(`
      const page=(await iron.index()).compositions.find(c=>c.dims==='2d').id;
      const tx=await iron.tx();
      tx.createCodeModel(page,{name:'Grid',inputs:{},source:"function run(_,ui){const scene=[];for(let i=0;i<${n};i++)scene.push(ui.rect({key:'r'+i,x:40+13*(i%64),y:50+14*Math.floor(i/64),width:10,height:10,fill:i%2?'#bc128a':'#178dcc'}));return {scene}}"});
      const r=await tx.commit('Pan grid');if(!r.ok)throw Error(JSON.stringify(r.errors));`),
        Number(count),
      );
      assert.ok(result.ok, JSON.stringify(result));
      await page.mouse.move(500, 280);
    } else
      await page.evaluate(
        (doc) => window.__iron.load(doc),
        readFileSync(process.env.COAX_FIXTURE, "utf8"),
      );
    await page.waitForTimeout(grid ? 1800 : 4200);
    if (pan && !grid) await page.mouse.move(500, 280);
    const crop = () =>
      page.screenshot({ clip: { x: 355, y: 60, width: 920, height: 550 } });
    if (grid) {
      // The model may still be settling on larger grids. Wait for actual
      // colored pixels and an unchanged crop before testing translation.
      let original;
      for (let attempt = 0; attempt < 30; attempt++) {
        const shot = await crop();
        const ready = await page.evaluate(async (b) => {
          const image = await createImageBitmap(
            await (await fetch("data:image/png;base64," + b)).blob(),
          );
          const ctx = new OffscreenCanvas(image.width, image.height).getContext(
            "2d",
          );
          ctx.drawImage(image, 0, 0);
          const data = ctx.getImageData(0, 0, image.width, image.height).data;
          let hits = 0;
          for (let i = 0; i < data.length; i += 4)
            if (data[i] === 188 && data[i + 1] === 18 && data[i + 2] === 138)
              hits++;
          return hits;
        }, shot.toString("base64"));
        if (
          ready >= Number(count) * 35 &&
          shot.equals(original ?? Buffer.alloc(0))
        )
          break;
        original = shot;
        assert.ok(
          attempt < 29,
          "Grid failed to settle, matched pixels " + ready,
        );
        await page.waitForTimeout(120);
      }
      const move = async (dx) => {
        await page.mouse.move(500, 280);
        await worker.evaluate(
          (dx) =>
            self.onmessage({ data: { ty: "mouseWheel", dx, dy: 0, mode: 0 } }),
          dx,
        );
        await page.waitForTimeout(150);
        return crop();
      };
      const shifted = await move(12.5);
      assert.ok(
        !shifted.equals(original),
        "No visible grid movement: " + count + " " + errors,
      );
      const restore = await move(-12.5);
      if (process.env.CROPS) {
        const { writeFileSync } = await import("node:fs");
        writeFileSync(process.env.CROPS + count + "-original.png", original);
        writeFileSync(process.env.CROPS + count + "-restore.png", restore);
      }
      assert.ok(restore.equals(original), "Reverse pan differs");
      if (process.env.REFERENCE)
        assert.ok(
          shifted.equals(readFileSync(process.env.REFERENCE + count + ".png")),
          "Fractional pan differs from control",
        );
      if (process.env.CROPS) {
        const { writeFileSync } = await import("node:fs");
        writeFileSync(process.env.CROPS + count + ".png", shifted);
      }
    }
    const probe = async (ms) => {
      await page.evaluate(() => window.__probeReset());
      const start = await stats();
      const before = process.env.COUNTERS && (await counters(cpu));
      await page.waitForTimeout(ms);
      const after = before && (await counters(cpu));
      const end = await stats();
      const msg = page.waitForEvent("console", {
        predicate: (m) => m.text().includes("[cadence probe]"),
        timeout: 4000,
      });
      await page.evaluate(() => window.__probe());
      const txt = (await msg).text();
      const cadence = JSON.parse(txt.slice(txt.indexOf("{")));
      assert.deepEqual(start.canvas, end.canvas);
      if (process.env.CANVAS)
        assert.equal(end.canvas.join(","), process.env.CANVAS);
      const n = end.views.viewer - start.views.viewer;
      assert.ok(n > 10, JSON.stringify({ start, end, errors }));
      const work = Object.fromEntries(
        Object.entries(end.work)
          .map(([k, v]) => [k, +((v - start.work[k]) / n).toFixed(4)])
          .filter(([, v]) => v),
      );
      if (pan && "pan_replays" in start.work) {
        assert.equal(work.pan_replays, 1);
        assert.ok(!work.placements && !work.projections && !work.batch_bytes);
      }
      return {
        canvas: end.canvas,
        cost: before ? diff(before, after, n) : undefined,
        n,
        hz: +(n / (end.t - start.t)).toFixed(1),
        work,
        cadence,
      };
    };
    if (screen) {
      if (pan)
        await worker.evaluate(() => {
          let i = 0;
          const fire = () => {
            self.onmessage({
              data: {
                ty: "mouseWheel",
                dx: i++ % 2 ? 12.5 : -12.5,
                dy: 0,
                mode: 0,
              },
            });
            requestAnimationFrame(fire);
          };
          requestAnimationFrame(fire);
        });
      await page.waitForTimeout(650);
      const display = await page.evaluate(() => [
        screenX,
        screenY,
        screen.width,
        screen.height,
        innerWidth,
        innerHeight,
        devicePixelRatio,
      ]);
      // Check the full measurement and trace, not only window launch. A
      // monitor rearrangement can move an existing Chrome window on macOS.
      await page.evaluate(() => {
        const audit = (window.panAudit = {
          screens: new Set(),
          frames: 0,
          over10ms: 0,
        });
        let last;
        const sample = (t) => {
          audit.screens.add(
            [
              screenX,
              screenY,
              screen.width,
              screen.height,
              innerWidth,
              innerHeight,
              devicePixelRatio,
            ].join(","),
          );
          audit.frames++;
          if (last && t - last > 10) audit.over10ms++;
          last = t;
          requestAnimationFrame(sample);
        };
        requestAnimationFrame(sample);
      });
      const result = await probe(3000);
      if (process.env.MIN_HZ)
        assert.ok(
          result.hz >= Number(process.env.MIN_HZ),
          JSON.stringify(result),
        );
      assert.deepEqual(errors, []);

      if (process.env.TRACE) {
        const events = [];
        const collect = ({ value }) => events.push(...value);
        cdp.on("Tracing.dataCollected", collect);
        await cdp.send("Tracing.start", {
          categories: "benchmark,viz,cc,graphics.pipeline",
          transferMode: "ReportEvents",
        });
        await page.waitForTimeout(1600);
        const done = new Promise((resolve) =>
          cdp.once("Tracing.tracingComplete", resolve),
        );
        await cdp.send("Tracing.end");
        await done;
        cdp.off("Tracing.dataCollected", collect);
        const swaps = events
          .filter((e) => e.name === "Display::DrawAndSwap" && e.ph === "X")
          .map((e) => e.ts)
          .sort((a, b) => a - b);
        const frames = events.filter(
          (e) =>
            e.args?.chrome_graphics_pipeline?.step ===
            "STEP_RECEIVE_COMPOSITOR_FRAME",
        );
        assert.ok(swaps.length > 2 && frames.length > 2);
        result.trace = {
          swaps: swaps.length,
          received: frames.length,
          swapHz: +(
            ((swaps.length - 1) * 1e6) /
            (swaps.at(-1) - swaps[0])
          ).toFixed(1),
          gapsOverTwoPeriods: swaps.filter(
            (t, i) => i && t - swaps[i - 1] > 2e6 / result.hz,
          ).length,
        };
      }
      // Separate from timing and tracing. Include the browser round trip
      // and queued work. Never block the next frame on this promise.
      if (process.env.QUEUE_PROBE) {
        result.queue = await worker.evaluate(async () => {
          const submit = GPUQueue.prototype.submit;
          const acquire = GPUCanvasContext.prototype.getCurrentTexture;
          const sizes = new Set(),
            times = [];
          let pending = 0,
            peak = 0,
            submissions = 0;
          GPUCanvasContext.prototype.getCurrentTexture = function () {
            const texture = acquire.call(this);
            sizes.add([texture.width, texture.height].join(","));
            return texture;
          };
          GPUQueue.prototype.submit = function (commands) {
            const t = performance.now();
            submit.call(this, commands);
            submissions++;
            peak = Math.max(peak, ++pending);
            this.onSubmittedWorkDone().then(() => {
              times.push(performance.now() - t);
              pending--;
            });
          };
          await new Promise((resolve) => setTimeout(resolve, 1600));
          GPUQueue.prototype.submit = submit;
          GPUCanvasContext.prototype.getCurrentTexture = acquire;
          await new Promise((resolve) => setTimeout(resolve, 150));
          times.sort((a, b) => a - b);
          const quantile = (p) => times[Math.floor(times.length * p)];
          return {
            sizes: [...sizes],
            submissions,
            pending,
            peak,
            p50: quantile(0.5),
            p95: quantile(0.95),
            max: times.at(-1),
          };
        });
        assert.deepEqual(result.queue.sizes, [result.canvas.join(",")]);
        assert.ok(result.queue.submissions > 10 && !result.queue.pending);
      }
      assert.deepEqual(errors, []);
      result.audit = await page.evaluate(() => ({
        ...window.panAudit,
        screens: [...window.panAudit.screens],
      }));
      assert.deepEqual(result.audit.screens, [display.join(",")]);
      assert.deepEqual(display.slice(0, 2), screen.split(",").map(Number));
      if (process.env.SCREEN_SIZE)
        assert.equal(
          [display[2], display[3], display[6]].join(","),
          process.env.SCREEN_SIZE,
        );
      if (process.env.MIN_HZ) {
        const minimum = Number(process.env.MIN_HZ);
        assert.ok(result.cadence.rafDeltaMs.p50 <= 1000 / minimum);
        assert.ok(
          result.audit.frames >= minimum * (process.env.TRACE ? 4.5 : 2.9),
        );
        if (result.trace)
          assert.ok(
            result.trace.swapHz >= minimum &&
              result.trace.received >= minimum * 1.5,
          );
      }
      console.log(
        JSON.stringify({
          engine: "iron_engine",
          count,
          clock: "display",
          fit,
          display,
          ...result,
        }),
      );
      await page.close();
      continue;
    }
    if (!pan)
      console.log(
        JSON.stringify({ count, clock: "rAF", ...(await probe(2000)) }),
      );
    await worker.evaluate((pan) => {
      const step = 1000 / 120;
      const queue = new Map();
      let id = 0,
        next = performance.now() + step,
        i = 0;
      const cancel = self.cancelAnimationFrame.bind(self);
      self.requestAnimationFrame = (cb) => {
        queue.set(--id, cb);
        return id;
      };
      self.cancelAnimationFrame = (k) => {
        if (k < 0) queue.delete(k);
        else cancel(k);
      };
      const wheel = (dx) =>
        self.onmessage({ data: { ty: "mouseWheel", dx, dy: 0, mode: 0 } });
      const fire = () => {
        const now = performance.now();
        if (now < next - 0.2) {
          setTimeout(fire, Math.ceil(next - now));
          return;
        }
        const ts = next;
        next += step;
        if (now >= next) next += Math.floor((now - next) / step + 1) * step;
        if (pan) wheel(i++ % 2 === 0 ? 12.5 : -12.5);
        const jobs = [...queue.values()];
        queue.clear();
        for (const cb of jobs) cb(ts);
        setTimeout(fire, Math.max(0, Math.ceil(next - performance.now())));
      };
      setTimeout(fire, 8);
    }, pan);
    await page.waitForTimeout(500);
    const result = await probe(2400);
    assert.deepEqual(errors, []);
    console.log(JSON.stringify({ count, clock: "120Hz-worker", ...result }));
    await page.close();
  }
} finally {
  await browser.close();
}
