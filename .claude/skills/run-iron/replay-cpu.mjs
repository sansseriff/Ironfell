// Optional macOS per-thread CPU snapshots. Keep raw thread identifiers local.
function snapshot(processes) {
  if (!process.env.THREAD_CPU) return new Map();
  const ids = processes.filter(p => ["GPU","renderer","browser"].includes(p.type)).map(p => String(p.id));
  const result = Bun.spawnSync([process.env.THREAD_CPU,...ids]);
  if (!result.success) throw Error(result.stderr.toString());
  const threads = new Map();
  for (const line of result.stdout.toString().trimEnd().split("\n")) {
    const [pid,id,ns,...name] = line.split(" ");
    const type = processes.find(p => p.id === Number(pid)).type;
    threads.set(pid+"/"+id, {type,name:name.join(" ") || "unnamed",ns:Number(ns)});
  }
  return threads;
}
export async function measure({page,control,cpu,duration,runs}) {
  const compare = process.env.CUTS === "compare";
  const cuts = compare ? ["full","javascript","fused","idle","quiet","graph","dynamic","livefused"] : ["full","idle","empty","camera","composite","present"];
  if (compare && process.env.CHECK) {
    let previous;
    for (const index of [0,24]) {
      let reference;
      for (const mode of ["full","javascript","fused"]) {
        await control("cut", mode, index);
        await page.waitForTimeout(350);
        const pixels = await page.locator('[data-panel-id="viewer"]').screenshot({
          path:process.env.CHECK+mode+"-"+index+".png",
        });
        reference ??= pixels;
        if (!reference.equals(pixels)) throw Error("Frame mismatch: "+mode+" "+index);
      }
      if (previous?.equals(reference)) throw Error("Unchanged pinned images");
      previous = reference;
    }
  }
  const processes = await cpu();
  for (let round=0;round<Number(process.env.RUNS ?? 3);round++) {
    const order = round%2 ? [...cuts].reverse() : cuts;
    for (const cut of order) {
      const live = ["graph","dynamic","livefused"].includes(cut);
      await control("cut",cut === "quiet" ? "idle" : cut);
      // Suspend page rAF chains only. Worker ticks and timer-based polls continue.
      if (cut === "quiet") await page.evaluate(() => {
        const saved = window.requestAnimationFrame;
        const deferred = [];
        window.requestAnimationFrame = fn => -deferred.push(fn);
        window.resumeFrames = () => {
          window.requestAnimationFrame = saved;
          for (const fn of deferred) window.requestAnimationFrame(fn);
          delete window.resumeFrames;
        };
      });
      await page.waitForTimeout(600);
      const before = await control();
      await page.evaluate(() => window.__iron.timings(true));
      const first = snapshot(processes);
      const start = performance.now();
      const initial = await cpu();
      await page.waitForTimeout(duration);
      const end = await cpu();
      const elapsed = performance.now()-start;
      const last = snapshot(end);
      const {schedules,phases} = await page.evaluate(() => window.__iron.timings(true));
      const after = await control();
      if (cut === "quiet") await page.evaluate(() => window.resumeFrames());
      const worker = live ? phases.frame : schedules["coax replay"];
      const ticks = worker.n;
      const bytes = after.bytes-before.bytes;
      if (live && (phases.advance.n !== ticks || !schedules["graph take_answer"]?.n)) throw Error("No live model");
      if (ticks<20 || Math.abs(after.submitted-before.submitted-ticks)>2 ||
          bytes !== (["full","camera","composite","javascript","fused","dynamic","livefused"].includes(cut) ? 640 : 0)*(after.submitted-before.submitted))
        throw Error(JSON.stringify({cut,ticks,bytes,before,after}));
      const ms = {}, threads = {};
      if (initial.length !== end.length) throw Error("Process count changed");
      for (const p of end) {
        const prior = initial.find(q => q.id === p.id);
        if (!prior) throw Error("Process replaced");
        ms[p.type] = (ms[p.type] ?? 0)+(p.cpuTime-prior.cpuTime)*1000;
      }
      for (const [id,t] of last) {
        const prior = first.get(id);
        if (!prior || t.ns < prior.ns) continue;
        const key = t.type+"/"+t.name;
        threads[key] = (threads[key] ?? 0)+(t.ns-prior.ns)/1e6;
      }
      const cpuPerTick = Object.values(ms).reduce((a,b) => a+b,0)/ticks;
      const answers = Object.fromEntries(Object.entries(after.answers)
        .map(([id,n]) => [id,n-(before.answers[id] ?? 0)]).filter(([,n]) => n));
      runs.push({round,cut,elapsed,ticks,bytes,worker,ms,threads,cpuPerTick,...(live && {schedules,phases,answers})});
      console.error(cut,ticks,cpuPerTick, Object.values(threads).reduce((a,b)=>a+b,0)/ticks);
    }
  }
  await control("cut","full");
}
