import { chromium } from "playwright-core";
const BASE = process.env.BASE ?? "http://localhost:5385/Ironfell/";
const P = [
  ["heatsink", "airflow", [1197, 236], [1330, 236]],
  ["heatsink", "cut (3D ball)", [523, 280], [640, 266]],
  ["heatsink", "orbit", [192, 830], [330, 800]],
  ["cantilever beam", "load", [1405, 360], [1250, 360]],
  ["cantilever beam", "orbit", [192, 766], [330, 740]],
  ["achromatic doublet", "R1", [364, 232], [380, 232]],
  ["achromatic doublet", "orbit", [860, 930], [980, 900]],
  ["low-pass filter", "fc", [568, 150], [650, 150]],
  ["solar + battery", "solar", [648, 402], [648, 340]],
  ["cryogenic coax", "L", [1359, 791], [1300, 780]],
  ["cryogenic coax", "orbit", [900, 440], [1020, 415]],
  ["ising model", "T (sim running)", [974, 220], [900, 220]],
];
const b = await chromium.launch({
  headless: false,
  executablePath:
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  args: [
    "--use-angle=metal",
    "--ignore-gpu-blocklist",
    "--window-size=1700,1100",
    "--disable-backgrounding-occluded-windows",
  ],
});
try {
  const page = await b.newPage({
    viewport: { width: 1680, height: 1000 },
    deviceScaleFactor: 2,
  });
  await page.goto(BASE + "?demo&layout=default");
  await page.waitForFunction(() => globalThis.__documentOpened);
  if ((await page.evaluate(() => __iron.engine)) !== "retained")
    throw Error("requires iron_engine");
  console.log("iron_engine WebGPU, 2x, 1.5 seconds per drag");
  const doc = JSON.parse(await page.evaluate(() => __iron.save()));
  const nm = (i) => doc.facets.name[i]?.text ?? i;
  const tabs = await page.evaluate(() =>
    __dock.panels
      .filter((p) => p.params?.spec?.source?.startsWith?.("#"))
      .map((p) => [p.id, p.params.spec.source]),
  );
  const med = (a, q = 0.5) =>
    a.length
      ? a.sort((x, y) => x - y)[
          Math.min(a.length - 1, Math.floor(a.length * q))
        ]
      : 0;
  let cur;
  let W;
  for (const w of page.workers()) {
    if (
      await w.evaluate(() => !!globalThis.__ironModelTrace).catch(() => false)
    )
      W = w;
  }
  if (!W) throw Error("no trace worker");
  for (const [name, what, from, to] of P.filter((p) =>
    process.env.ORBITS ? p[1] === "orbit" : p[1] !== "orbit",
  )) {
    const id = Object.keys(doc.nodes).find(
      (k) => doc.nodes[k].ty === "composition" && nm(k) === name,
    );
    const panel = tabs.find((t) => t[1] === id)[0];
    if (cur !== name) {
      await page.evaluate((i) => __dock.getPanel(i).api.setActive(), panel);
      await page.waitForTimeout(1300);
      cur = name;
    } else {
      // Let undo settle before pressing on the same page again.
      await page.waitForTimeout(500);
    }
    const box = await page.locator(`[data-panel-id="${panel}"]`).boundingBox();
    const c = await page.evaluate(
      (p) => __iron.command({ op: "view_camera", panel: p }),
      panel,
    );
    const at = ([x, y]) => [
      box.x + box.width / 2 + (x - c.x) * c.zoom,
      box.y + box.height / 2 + (y - c.y) * c.zoom,
    ];
    const A = at(from),
      Z = at(to);
    await page.mouse.move(...A);
    await page.mouse.down();
    await W.evaluate(() => __ironModelTrace.start());
    await page.evaluate(async () => {
      globalThis.__s0 = await __iron.command({ op: "frame_stats" });
      globalThis.__f = [];
      globalThis.__go = true;
      let l = performance.now();
      const t = (n) => {
        __f.push(n - l);
        l = n;
        if (__go) requestAnimationFrame(t);
      };
      requestAnimationFrame(t);
    });
    const t0 = performance.now();
    let i = 0;
    while (performance.now() - t0 < 1500) {
      const u =
        (Math.sin(
          ((performance.now() - t0) / 1500) * 2 * Math.PI - Math.PI / 2,
        ) +
          1) /
        2;
      await page.mouse.move(A[0] + (Z[0] - A[0]) * u, A[1] + (Z[1] - A[1]) * u);
      i++;
      await new Promise((r) => setTimeout(r, 8));
    }
    const r = await page.evaluate(async () => {
      __go = false;
      return {
        f: __f.slice(1),
        tm: await __iron.command({ op: "frame_stats" }),
        t0: __s0,
      };
    });
    r.ev = await W.evaluate(() => {
      __ironModelTrace.stop();
      return __ironModelTrace.take();
    });
    const mid = (
      await page.evaluate(() => __iron.command({ op: "frame_stats" }))
    ).work.presents;
    await page.mouse.up();
    await page.waitForTimeout(500);
    const aft = (
      await page.evaluate(() => __iron.command({ op: "frame_stats" }))
    ).work.presents;
    console.log("\npresents in 0.5 s after release", aft - mid);
    await page.waitForTimeout(150);
    await page.keyboard.press("Meta+z");
    const by = {};
    for (const e of r.ev) {
      if (!e.node) continue;
      const o = (by[e.node] ??= { run: [], norm: [], bytes: 0, ans: 0 });
      if (e.k === "eval" && !e.memo) {
        o.run.push(e.runMs);
        o.norm.push(e.normaliseMs);
        o.bytes = e.bytes;
      }
      if (e.k === "deliver") {
        o.ans += !e.dropped;
        o.drop = (o.drop ?? 0) + e.dropped;
      }
    }

    console.log(
      `\n## ${name} · ${what}: inputs ${i}, rAF ${(r.f.length / 1.5).toFixed(0)}/s, gap p95 ${med(r.f, 0.95).toFixed(0)} ms`,
    );
    for (const [k, o] of Object.entries(by).filter(([, o]) => o.run.length))
      console.log(
        `   ${nm(k)}: ${(o.ans / 1.5).toFixed(0)}/s, run ${med(o.run).toFixed(1)} ms, normalise ${med(o.norm).toFixed(1)} ms, ${(o.bytes / 1024).toFixed(0)} KB, dropped ${o.drop ?? 0}`,
      );
    const w = {};
    for (const k in r.tm.work) {
      const d = r.tm.work[k] - r.t0.work[k];
      if (typeof d === "number" && d) w[k] = +(d / 1.5).toFixed(1);
    }
    if (!w.presents) {
      console.log("   drawn 0/s");
      continue;
    }
    const pr = w.presents;
    console.log(
      `   drawn ${w.presents ?? 0}/s; per drawn frame: graph ${(w.graph_ms / pr).toFixed(1)} ms of which waiting on models ${((w.model_collect_ms ?? 0) / pr).toFixed(1)}, project ${((w.project_ms ?? 0) / pr).toFixed(1)}, compose ${((w.compose_ms ?? 0) / pr).toFixed(1)}, upload ${(((w.bytes ?? 0) + (w.batch_bytes ?? 0)) / pr / 1024).toFixed(0)} KB`,
    );
  }
} finally {
  await b.close();
}
