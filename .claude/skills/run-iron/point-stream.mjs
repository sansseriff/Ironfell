import { chromium } from "playwright-core";
import { execFileSync } from "node:child_process";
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
    viewport: { width: 2200, height: 960 },
  });
  const errors = [];
  // Sample live renderer and GPU threads by ID. Archive only aggregated names.
  function threads(ps) {
    if (!process.env.THREADS) return;
    const ids = ps.filter((p) => ["renderer", "GPU"].includes(p.type));
    const rows = execFileSync(
      process.env.THREADS,
      ids.map((p) => String(p.id)),
      { encoding: "utf8" },
    )
      .trim()
      .split("\n");
    return new Map(
      rows.map((row) => {
        const [pid, id, t, ...names] = row.split(" ");
        return [
          pid + "/" + id,
          {
            time: Number(t),
            name:
              ids.find((p) => p.id === Number(pid)).type +
              "/" +
              (names.join(" ") || "unnamed"),
          },
        ];
      }),
    );
  }
  function costs(a, b, n) {
    if (!a) return;
    const sums = {};
    for (const [id, r] of b) {
      const start = a.get(id);
      if (start?.name !== r.name || r.time < start.time) continue;
      sums[r.name] = (sums[r.name] ?? 0) + (r.time - start.time) / 1e6 / n;
    }
    return Object.fromEntries(
      Object.entries(sums)
        .filter(([, v]) => v > 0.01)
        .sort((a, b) => b[1] - a[1])
        .map(([k, v]) => [k, +v.toFixed(3)]),
    );
  }
  page.on("pageerror", (e) => errors.push(e.message));
  await page.goto(
    (process.env.BASE ?? "http://localhost:5379/Ironfell/") +
      "?new=empty&showcase=0&gfx=" +
      (process.env.GFX ?? "webgpu") +
      (process.env.HOLD ? "&frameHold=" + process.env.HOLD : ""),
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
  const wait = (ms) => page.waitForTimeout(ms);
  const worker = page
    .workers()
    .find((w) => w.url().includes("src-ui/worker.ts"));
  if (process.env.PATH_ONLY)
    await worker.evaluate(() => {
      globalThis.__ironPathOnly = true;
    });
  const n = 100000;
  const source = (live) => `defineModel({
 state:()=>({steps:0}),resetOn:['count','split','seed','mode'],
 run({count,split,seed,mode,t},ui,s){
 const live=${live};
 const start=live?0:mode===1||mode===2?0:split?count:${n};
 const end=mode===1||mode===2?0:live&&split?count:${n};
 if(!s.xy){
  s.xy=new Float32Array(2*(end-start));
  for(let i=start;i<end;i++){
   s.xy[2*(i-start)]=60+2*(i%320)+(live && i<count ? seed*4 : 0);
   s.xy[2*(i-start)+1]=50+2*Math.floor(i/320);
  }
 }
 if(live){
  s.steps++;
  const dt=Math.min(0.05,Math.max(0,t-(s.last??t)));
  s.last=t;
  if(!s.v)s.v=Float32Array.from({length:count},(_,i)=>15+(i%17));
  for(let j=0;j<count;j++){
   const i=mode===3?(j*7919)%100000:j;
   const mid=60+2*(i%320);
   const x=s.xy[2*i]+s.v[j]*dt;
   if(x>mid+6||x<mid-6)s.v[j]=-s.v[j];
   s.xy[2*i]=x>mid+6?2*(mid+6)-x:x<mid-6?2*(mid-6)-x:x;
  }
 }
 return {data:{steps:s.steps,t,seed,points:end-start},scene:[ui.points({key:'gas',xy:s.xy,color:'#ff00ff',diameter:1.7}),
 ...(live&&mode!==1?[ui.rect({key:'tick',x:60+Math.floor(t*75)%500,y:15,width:16,height:16,fill:'#00ff00'})]:[])]};
 }
})`;
  const ids = await run(`
const page=(await iron.index()).compositions.find(c=>c.dims==='2d').id;
const tx=await iron.tx(), mode=tx.createParam(page,'Mode',0),count=tx.createParam(page,'Count',1000),split=tx.createParam(page,'Split',false),seed=tx.createParam(page,'Seed',0),play=tx.createParam(page,'Play',${!process.env.CHECK && !process.env.MATRIX});
const clock=tx.place('std:clock',page,{inputs:{playing:play.out()}});
const fixed=tx.createCodeModel(page,{name:'Rest',inputs:{mode,count,split,seed},source:${JSON.stringify(source(false))}});
const live=tx.createCodeModel(page,{name:'Moving',inputs:{mode,count,split,seed,t:clock.out('seconds')},source:${JSON.stringify(source(true))}});
const cover=tx.createComposition('Cover','2d');
const r=await tx.commit('Seed');if(!r.ok) throw Error(JSON.stringify(r.errors));
return {page,mode:mode.id,count:count.id,split:split.id,play:play.id,seed:seed.id,live:live.id,fixed:fixed.id,cover:cover.id};`);
  const set = (values) =>
    run(
      `const tx=await iron.tx();${Object.entries(values)
        .map(
          ([k, v]) =>
            "tx.setParam('" + ids[k] + "'," + JSON.stringify(v) + ");",
        )
        .join(
          "",
        )}const r=await tx.commit("Configure");if(!r.ok) throw Error(JSON.stringify(r.errors));`,
    );
  const add = (id, source, referencePanel, direction) =>
    page.evaluate(
      ([id, source, referencePanel, direction]) =>
        window.__dock
          .addPanel({
            id,
            component: "view",
            title: id,
            params: { spec: { source, notation: "composition" } },
            position: { referencePanel, direction },
          })
          .api.setActive(),
      [id, source, referencePanel, direction],
    );
  await add("linked", ids.page, "viewer", "right");

  const stats = () => page.evaluate(() => window.__iron.timings(true));
  const inspect = () =>
    run(
      `return await Promise.all(['${ids.live}','${ids.fixed}'].map(async id=>(await iron.get(id)).data))`,
    );

  async function sample(count, split, mode = 0, label) {
    if (label)
      await worker.evaluate((name) => {
        globalThis.__offscreen = name === "offscreen" || name === "discard";
        globalThis.__skipSubmit = name === "discard";
      }, label);
    await set({ count, split, mode, play: true });
    await wait(700);
    const initial = await inspect();
    assert.equal(
      initial[0].points + initial[1].points,
      mode === 1 || mode === 2 ? 0 : n,
    );
    if (label)
      await worker.evaluate(() => {
        globalThis.__calls = [0, 0];
      });
    await worker.evaluate(() => globalThis.__ironModelTrace.start());
    await stats();
    if (process.env.THREADS)
      await page.evaluate(() => window.__frameHold?.reset());
    const a = await cpu();
    const ta = threads(a);
    await wait(Number(process.env.MS ?? 1200));
    const b = await cpu();
    const tb = threads(b);
    const hold = process.env.THREADS
      ? await page.evaluate(() => {
          const s = window.__frameHold?.stats();
          return s ? { mode: s.mode, held: s.held, ms: s.holdMs.total } : null;
        })
      : undefined;
    const calls = label
      ? await worker.evaluate(() => globalThis.__calls)
      : undefined;
    const { phases, schedules } = await stats();
    const events = await worker.evaluate(() => {
      globalThis.__ironModelTrace.stop();
      return globalThis.__ironModelTrace.take();
    });
    const rows = events.filter((e) => e.k === "eval" && e.node === ids.live);
    const deliveries = events.filter(
      (e) => e.k === "deliver" && e.node === ids.live && !e.dropped,
    );
    const fixed = events.filter(
      (e) => e.k === "eval" && e.node === ids.fixed,
    ).length;
    const ticks = deliveries.length;
    assert.ok(
      ticks > (process.env.PATH_ONLY ? 2 : 10),
      JSON.stringify({ ids, initial, ticks, events: events.slice(-3) }),
    );
    assert.equal(fixed, 0);
    const last = await inspect();
    assert.ok(last[0].steps - initial[0].steps >= ticks - 2);
    assert.ok(Math.abs(rows.length - ticks) <= 2);
    const avg = (k) => rows.reduce((a, r) => a + r[k], 0) / rows.length;
    assert.ok(
      avg("bytes") >= (split ? count : n) * 8 &&
        avg("bytes") < (split ? count : n) * 8 + 2000,
    );
    assert.ok(rows.length && rows.every((r) => r.stateful));
    const work = diff(a, b, ticks);

    console.log(
      JSON.stringify({
        label,
        hold,
        threads: costs(ta, tb, ticks),
        calls,
        count,
        split,
        ...(label
          ? { phases: means(phases, ticks), schedules: means(schedules, ticks) }
          : {}),
        ticks,
        frames: phases.frame.n,
        fixed,
        bytes: avg("bytes"),
        run: avg("runMs"),
        norm: avg("normaliseMs"),
        frame: phases.frame.total / ticks,
        cpu: work.cpu,
        million: work.million,
        processCpu: work.ms,
        processMillion: work.instructions,
      }),
    );
  }
  const shot = async () => page.screenshot();
  const masks = async (png) =>
    page.evaluate(
      async ([b, greenLimit]) => {
        const img = await createImageBitmap(
          await (await fetch("data:image/png;base64," + b)).blob(),
        );
        const c = new OffscreenCanvas(img.width, img.height).getContext("2d");
        c.drawImage(img, 0, 0);
        const { data } = c.getImageData(0, 0, img.width, img.height);
        const views = Array.from({ length: 2 }, () => ({
          dots: 0,
          marker: 0,
          x: 0,
          hash: 0,
        }));
        for (let i = 0; i < data.length; i += 4) {
          const x = (i / 4) % img.width;
          const v = views[+(x > img.width / 2)];
          if (data[i] > 200 && data[i + 1] < greenLimit && data[i + 2] > 200) {
            v.dots++;
            v.first ??= i;
            v.relative = (Math.imul(v.relative ?? 0, 31) + i - v.first) >>> 0;
            v.hash = (Math.imul(v.hash, 31) + i) >>> 0;
          }
          if (data[i] < 80 && data[i + 1] > 200 && data[i + 2] < 80) {
            v.marker++;
            v.x += x;
          }
        }
        return views.map((v) => ({ ...v, x: v.x / v.marker }));
      },
      [png.toString("base64"), process.env.PATH_ONLY ? 180 : 115],
    );
  const pixels = async () => masks(await shot());
  function means(table, n) {
    return Object.fromEntries(
      Object.entries(table ?? {})
        .map(([k, v]) => [k, { total: v.total ?? v.mean * v.n }])
        .filter(([, v]) => v.total / n > 0.03)
        .map(([k, v]) => [k, +(v.total / n).toFixed(3)]),
    );
  }
  if (process.env.MATRIX) {
    await worker.evaluate(() => {
      globalThis.__calls = [0, 0];
      const targets = new WeakMap();
      for (const [i, cls, key] of [
        [0, GPUQueue, "submit"],
        [1, GPUCanvasContext, "getCurrentTexture"],
      ]) {
        const orig = cls.prototype[key];
        cls.prototype[key] = function (...args) {
          globalThis.__calls[i]++;
          if (i === 0 && globalThis.__skipSubmit) return;
          // Diagnostic only, keep the same render passes without presenting.
          if (i === 1 && globalThis.__offscreen) {
            if (!targets.has(this)) {
              const { device, format, usage, viewFormats } =
                this.getConfiguration();
              targets.set(
                this,
                device.createTexture({
                  size: [this.canvas.width, this.canvas.height],
                  format,
                  usage,
                  viewFormats,
                }),
              );
            }
            return targets.get(this);
          }
          return orig.apply(this, args);
        };
      }
    });
    await set({ count: 960, split: true, play: false });
    await wait(3000);
    const proof = await pixels();
    assert.ok(
      proof.every((v) => v.dots > 350000 && v.marker > 100),
      JSON.stringify(proof),
    );
    await wait(900);
    await worker.evaluate(() => {
      globalThis.__calls = [0, 0];
    });
    await stats();
    if (process.env.THREADS)
      await page.evaluate(() => window.__frameHold?.reset());
    const a = await cpu();
    const ta = threads(a);
    await wait(1000);
    const b = await cpu();
    const tb = threads(b);
    const hold = process.env.THREADS
      ? await page.evaluate(() => {
          const s = window.__frameHold?.stats();
          return s ? { mode: s.mode, held: s.held, ms: s.holdMs.total } : null;
        })
      : undefined;
    const held = await stats();
    console.log(
      JSON.stringify({
        label: "paused",
        hold,
        threads: costs(ta, tb, 1),
        calls: await worker.evaluate(() => globalThis.__calls),
        schedules: means(held.schedules, 1),
        proof,
        frames: held.phases.frame?.n ?? 0,
        ...diff(a, b, 1),
      }),
    );
    await set({ play: true });
    await wait(3000);
    let cases = {
      data: [0, true, 1],
      marker: [0, true, 2],
      stationary: [0, true, 0],
      split: [960, true, 0],
      full: [960, false, 0],
      scatter: [960, false, 3],
      half: [49920, true, 0],
      dense: [100000, false, 0],
    };
    if (process.env.MATRIX !== "all") {
      cases.discard = [960, true, 0];
      cases.offscreen = [960, true, 0];
    }
    const keys =
      process.env.MATRIX === "all"
        ? Object.keys(cases)
        : process.env.MATRIX.split(",");
    for (const k of process.env.REVERSE ? keys.reverse() : keys)
      await sample(...cases[k], k);
  } else if (!process.env.CHECK) {
    // Keep startup work out of the first timed pair in either order.
    await wait(3000);
    for (const count of [960, 49920, 100000])
      for (const split of process.env.REVERSE ? [true, false] : [false, true])
        await sample(count, split);
  } else {
    await set({ count: 960, split: false, play: false });
    await wait(650);
    const control = await pixels();
    const save = () => page.evaluate(() => window.__iron.save());
    const original = await save();
    const projection = await page.evaluate(async (id) => {
      const leaf = (key) =>
        window.__iron.rawDocumentCall("leaf_json", [[id], key]);
      const full = await leaf("query.value");
      const data = await leaf("query.value.data");
      return {
        full: JSON.stringify(full).length,
        projected: JSON.stringify(data).length,
        same: JSON.stringify(full[id].data) === JSON.stringify(data[id]),
      };
    }, ids.live);
    assert.ok(
      projection.same && projection.full > 500000 && projection.projected < 512,
    );
    assert.ok(original.length < 200000);
    console.log({ projection, saved: original.length });
    const held = await inspect();
    await wait(220);
    assert.deepEqual(await inspect(), held);
    await set({ split: true });
    await wait(500);
    const split = await pixels();
    console.log({ control, split, held });
    assert.deepEqual(split, control);
    assert.ok(split.every((v) => v.dots > 350000 && v.marker > 100));
    await set({ play: true });
    await wait(600);
    const moving = await pixels();
    await add("cover", ids.cover, "linked", "within");
    await wait(300);
    const before = await inspect();
    const hidden = await pixels();
    await wait(800);
    const later = await inspect();
    assert.ok(later[0].steps > before[0].steps + 20);
    assert.equal(hidden[1].dots, 0);
    await set({ play: false });
    await wait(350);
    await page.evaluate(() => window.__dock.getPanel("linked").api.setActive());
    await wait(650);
    const awake = await pixels();
    console.log({ moving, hidden, before, later, awake });
    assert.ok(awake.every((v) => v.dots > 350000 && v.marker > 100));
    const paused = await inspect();
    for (let i = 0; i < 2; i++)
      assert.equal(
        awake[i].x - control[i].x,
        Math.floor(paused[0].t * 75) % 500,
      );
    assert.equal(awake[0].relative, awake[1].relative);
    assert.equal(awake[0].dots, awake[1].dots);
    await set({ seed: 1 });
    await wait(500);
    const reset = await inspect();
    const changed = await pixels();
    assert.equal(reset[0].steps, 1);
    assert.equal(reset[0].seed, 1);
    assert.ok(changed.every((v, i) => v.hash !== awake[i].hash));
    console.log({ reset, changed });
    const { image, ...preview } = await run(
      `const tx=await iron.tx();tx.setParam('${ids.seed}',0);const r=await tx.preview({composition:'${ids.page}',width:760,height:720});return {ok:r.ok,errors:r.errors,image:r.image?.data,bytes:r.image?.data.length};`,
    );
    assert.ok(preview.ok && preview.bytes > 1000, JSON.stringify(preview));
    const proof = await masks(Buffer.from(image, "base64"));
    console.log({ proof });
    assert.ok(proof[0].dots + proof[1].dots > 10000);
    assert.deepEqual(await inspect(), reset);
    assert.deepEqual(await pixels(), changed);
    const undo = await run("return await iron.undo()");
    assert.ok(undo.ok && !undo.timedOut, JSON.stringify(undo));
    await wait(400);
    const reverted = await inspect();
    assert.equal(reverted[0].seed, 0);
    assert.equal(reverted[0].steps, 1);

    assert.deepEqual(
      (await pixels()).map((v) => v.hash),
      control.map((v) => v.hash),
    );
    const snapshot = await save();
    assert.deepEqual(
      Object.keys(JSON.parse(snapshot).nodes).sort(),
      Object.keys(JSON.parse(original).nodes).sort(),
    );
    await page.evaluate((doc) => window.__iron.load(doc), snapshot);
    await wait(750);
    const reloaded = await inspect();
    assert.equal(reloaded[0].steps, 1);
    assert.equal(reloaded[0].points, 960);
    console.log({ preview, undo: undo.ok, reloaded });
  }
  assert.deepEqual(errors, []);
} finally {
  await browser.close();
}
