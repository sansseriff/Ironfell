import { chromium } from "playwright-core";
import assert from "node:assert/strict";
import { counters, diff } from "./coax-counters.mjs";
const browser = await chromium.launch({
  executablePath:
    process.env.CHROME ??
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  args: ["--use-angle=metal", "--enable-gpu", "--ignore-gpu-blocklist"],
});
try {
  const cdp = await browser.newBrowserCDPSession();
  const cpu = () =>
    counters(
      async () => (await cdp.send("SystemInfo.getProcessInfo")).processInfo,
    );
  const page = await browser.newPage({
    viewport: { width: 1600, height: 960 },
  });
  const errors = [];
  page.on("pageerror", (e) => errors.push(e.message));
  await page.goto(
    (process.env.BASE ?? "http://localhost:5379/Ironfell/") +
      "?new=empty&showcase=0&gfx=webgpu",
  );
  await page.waitForFunction(
    () =>
      window.__iron?.code &&
      window.__documentOpened &&
      window.__iron.scope().current &&
      !document.querySelector(".loading"),
  );
  const run = async (code) => {
    const result = await page.evaluate(
      (source) => window.__iron.code.run(source),
      code,
    );
    assert.ok(result.ok, result.error);
    return result.returned;
  };
  const source = `function run({step},ui){
const n=Math.floor(step/10), mode=step%10;
const xy=new Float32Array(2*n);
for(let i=0;i<n;i++){
xy[2*i]=100+2*(i%320)+(mode===2 && i===n/2 || mode===3 && i%2 ? 1:0);
xy[2*i+1]=80+2*Math.floor(i/320);
}
return {data:{step},scene:[ui.points({key:'cloud',xy,diameter:1.5,color:'#ff00ff'})]};
}`;
  const [id, model] =
    await run(`const page=(await iron.index()).compositions.find(c=>c.dims==='2d').id;
const tx=await iron.tx(), step=tx.createParam(page,'Step',1);
const m=tx.createCodeModel(page,{name:'Cloud',inputs:{step},source:${JSON.stringify(source)}});
const r=await tx.commit('Seed');if(!r.ok)throw Error(JSON.stringify(r.errors));return [step.id,m.id]`);
  const worker = page
    .workers()
    .find((w) => w.url().includes("src-ui/worker.ts"));
  const timing = () => page.evaluate(() => window.__iron.timings(true));
  const advance = (n, mode, count) =>
    run(
      `for(let i=0;i<${count};i++){const tx=await iron.tx();tx.setParam('${id}',${n * 10}+(i%2?1:${mode}));const r=await tx.commit('Step');if(!r.ok)throw Error(JSON.stringify(r.errors));}`,
    );
  const count = Number(process.env.N ?? 12);
  for (const n of [0, 10000, 100000]) {
    await advance(n, 2, 8);
    await page.waitForTimeout(350);
    const status = async () =>
      page.evaluate(async () => {
        const start = performance.now();
        let last;
        for (let i = 0; i < 40; i++)
          last = await window.__iron.rawDocumentCall("settled", [[]]);
        return { elapsed: (performance.now() - start) / 40, last };
      });
    const a = await cpu();
    const { elapsed, last } = await status();
    const statusCost = diff(a, await cpu(), 40);
    const row = last.models.find((r) => r.id === model);
    assert.ok(last.done);
    assert.deepEqual(row.dataKeys, ["step"]);
    assert.equal(row.sceneItems, 1);
    console.log(
      JSON.stringify({
        n,
        statusMs: elapsed,
        cpu: statusCost.cpu,
        million: statusCost.million,
      }),
    );
    for (const mode of n ? [2, 3] : [2]) {
      await worker.evaluate(() => globalThis.__ironModelTrace.start());
      await timing();
      const a = await cpu();
      await advance(n, mode, count);
      await page.waitForTimeout(120);
      const b = await cpu();
      const { phases } = await timing();
      const events = await worker.evaluate(() =>
        globalThis.__ironModelTrace.take(),
      );
      const rows = events.filter((e) => e.k === "eval" && e.node === model);
      const mean = (k) => rows.reduce((s, r) => s + r[k], 0) / rows.length;
      const work = diff(a, b, count);
      console.log(
        JSON.stringify({
          n,
          mode,
          count,
          jobs: rows.length,
          normalise: mean("normaliseMs"),
          run: mean("runMs"),
          bytes: mean("bytes"),
          cpu: work.cpu,
          million: work.million,
          phases: Object.fromEntries(
            Object.entries(phases)
              .filter(([k, v]) => v.total / count > 0.04)
              .map(([k, v]) => [k, v.total / count]),
          ),
        }),
      );
      assert.equal(rows.length, count);
      assert.equal(
        events.filter(
          (e) => e.k === "deliver" && e.node === model && !e.dropped,
        ).length,
        count,
      );
    }
  }
  assert.deepEqual(errors, []);
} finally {
  await browser.close();
}
