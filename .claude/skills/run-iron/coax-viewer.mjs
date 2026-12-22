import { start, counters, diff } from "./coax-counters.mjs";
// From the repo root. Private inputs and images stay outside the checkout.
import { chromium } from "playwright-core";
import { readFileSync } from "node:fs";
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
const hash = (b) => createHash("sha256").update(b).digest("hex");
const tree = execFileSync(
  "cargo",
  [
    "tree",
    "--locked",
    "--offline",
    "-p",
    "iron_engine",
    "--features", "coax-probe",
    "--target",
    "wasm32-unknown-unknown",
    "-e",
    "normal,build",
    "--prefix",
    "none",
  ],
  { encoding: "utf8" },
);
if (/^(?:bevy|vello)(?:_| )/m.test(tree)) throw Error("Bevy or Vello dependency");
const wasm = readFileSync(".agents/coax-viewer/iron_engine_bg.wasm");
if (wasm.includes("bevy_ecs") || wasm.includes("bevy_render")) throw Error("Bevy marker");
const dir = process.env.CHECK,
  base = process.env.BASE;
const viewport = [340, 36, 960, 714];
const browser = await chromium.launch({
  headless: true,
  executablePath: process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  args: ["--use-angle=metal", "--enable-gpu", "--ignore-gpu-blocklist"],
});
try {
  const cdp = await browser.newBrowserCDPSession();
  const cpu = async () => (await cdp.send("SystemInfo.getProcessInfo")).processInfo;
  const runs = [],
    errors = [],
    poses = new Set();
  const fixture = readFileSync(process.env.COAX_FIXTURE, "utf8");
  const pixels = process.env.PIXELS;
  for (const index of pixels ? [0, 1, 2] : [-1]) {
    const doc = pixels ? readFileSync(dir + "doc" + index + ".json", "utf8") : fixture;
    const page = await browser.newPage({ viewport: { width: 1600, height: 1000 }, deviceScaleFactor: 1 });
    const modules = [];
    page.on("response", (res) => {
      if (res.url().includes(".wasm") || res.headers()["content-type"]?.includes("application/wasm"))
        modules.push(res.url());
    });
    page.on("pageerror", (e) => {
      errors.push(String(e));
      console.error(e.message);
    });
    page.on("console", (m) => {
      if (m.type() === "error") errors.push(m.text());
      if (m.type() === "error" || process.env.VERBOSE) console.error(m.text().slice(0, 400));
    });
    await page.route(base + "isolated.html", (route) =>
      route.fulfill({
        contentType: "text/html",
        headers: {
          "Cross-Origin-Opener-Policy": "same-origin",
          "Cross-Origin-Embedder-Policy": "require-corp",
        },
        body: '<!doctype html><style>body{margin:0}</style><canvas width="1600" height="1000"></canvas>',
      }),
    );
    await page.goto(base + "isolated.html");
    await start(page, viewport, doc);
    await page.waitForTimeout(pixels ? 2200 : 8000);
    if (modules.length !== 1 || !modules[0].includes("iron_engine_bg.wasm"))
      throw Error(JSON.stringify(modules));
    const get = (mode) => page.evaluate((mode) => window.call({ mode }), mode);
    if (pixels) {
      const shot = await page.screenshot({
        path: dir + "lean" + index + ".png",
        clip: { x: viewport[0], y: viewport[1], width: viewport[2], height: viewport[3] },
      });
      poses.add(hash(shot));
      const maxError = await page.evaluate(
        async (images) => {
          const data = await Promise.all(
            images.map(async (base64) => {
              const image = await createImageBitmap(
                await (await fetch("data:image/png;base64," + base64)).blob(),
              );
              if (image.width !== 960 || image.height !== 714) throw Error("crop changed");
              const ctx = new OffscreenCanvas(960, 714).getContext("2d");
              ctx.drawImage(image, 0, 0);
              return ctx.getImageData(0, 0, 960, 714).data;
            }),
          );
          return data[0].reduce((m, v, i) => Math.max(m, Math.abs(v - data[1][i])), 0);
        },
        [shot, readFileSync(dir + "ref" + index + ".png")].map((b) => b.toString("base64")),
      );
      runs.push({ index, maxError });
      console.error(runs.at(-1), (await get(4)).stats);
    } else {
      const cuts = process.env.INTERACTIVE ? [4, 5, 6, 7, 8, 9, 10, 11, 4] : [4, 1, 3, 0, 2, 4];
      if (process.env.REVERSE) cuts.reverse();
      for (const mode of cuts) {
        await get(mode);
        await page.waitForTimeout(500);
        await get(mode);
        const a = await counters(cpu);
        const startTime = performance.now();
        await page.waitForTimeout(Number(process.env.MS ?? 1800));
        const elapsed = performance.now() - startTime;
        const b = await counters(cpu);
        const { times, stats } = await get(mode);
        const [n, queries, early, answers, late, patched, graph, bytes, presents, projections, paints] =
          stats;
        if (times.length !== n || n < 20 || a.length !== b.length) throw Error("Unstable window");
        if (
          process.env.INTERACTIVE &&
          (projections !== 0 ||
            presents !== n ||
            patched !== 4 * n ||
            ([5, 7, 8, 10, 11].includes(mode) && paints !== n))
        )
          throw Error("Inactive or invalidated control " + JSON.stringify({ mode, stats }));
        times.sort((a, b) => a - b);
        const row = {
          mode,
          elapsed,
          n,
          queries,
          early,
          answers,
          late,
          patched,
          graph: graph / n,
          bytes,
          presents,
          projections,
          paints,
          worker: times.reduce((a, b) => a + b, 0) / n,
          p95: times[Math.floor(n * 0.95)],
          ...diff(a, b, n),
        };
        console.error(JSON.stringify(row));
        runs.push(row);
      }
    }
    await page.close();
  }
  if (pixels && (poses.size !== 3 || !runs.every((r) => r.maxError <= 1))) throw Error("Pinned mismatch");
  if (errors.length) throw Error(errors.join("\n"));
  console.log(
    JSON.stringify({
      browser: browser.version(),
      wasm: hash(wasm),
      size: wasm.length,
      fixture: hash(fixture),
      tree: hash(tree),
      runs,
    }),
  );
} finally {
  await browser.close();
}
