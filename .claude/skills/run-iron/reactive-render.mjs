// Called by coax-cpu.mjs within its existing private, disposable browser.
export async function matrix({ page, control, cpu, duration, runs, mode, pins }) {
  const replay = mode === "hosted" || mode === "bare";
  const tasks = [["coax", false]];
  if (mode !== "bevy") tasks.push(["coax", true]);
  if (replay) {
    for (const name of ["assembly", "field"]) tasks.push([name, false], [name, true]);
    if (mode === "bare") tasks.push(["coax", false, "camera"], ["coax", false, "present"]);
  }
  for (let round = 0; round < Number(process.env.RUNS ?? 2); round++) {
    for (const [name, cache, cut = "full"] of (round + Number(process.env.REVERSE ?? 0)) % 2
      ? [...tasks].reverse()
      : tasks) {
      if (cut === "present") {
        await control("workload", "coax");
        await control("cut", "full");
        await page.waitForTimeout(150);
      }
      if (mode === "bare") await control("cut", cut);
      if (replay) await control("workload", name);
      if (mode !== "bevy") await control("background", cache);
      await page.waitForTimeout(400);
      const before = await control();
      await page.evaluate(() => window.__iron.timings(true));
      const a = await cpu();
      await page.waitForTimeout(duration);
      const b = await cpu();
      const { phases, schedules } = await page.evaluate(() => window.__iron.timings(true));
      const after = await control();
      const worker = replay ? schedules["coax replay"] : phases.frame;
      const ticks = worker.n;
      const delta = (k) => after[k] - before[k];
      if (ticks < 20 || (mode !== "bevy" && Math.abs(delta("submitted") - ticks) > 2))
        throw Error("Lost ticks " + mode);
      const ms = {};
      if (a.length !== b.length) throw Error("Process count changed");
      for (const p of b) {
        const start = a.find((x) => x.id === p.id);
        if (!start) throw Error("Process replaced");
        ms[p.type] = (ms[p.type] ?? 0) + ((p.cpuTime - start.cpuTime) * 1000) / ticks;
      }
      const row = {
        mode,
        name,
        cache,
        cut,
        round,
        ticks,
        worker,
        ms,
        cpu: Object.values(ms).reduce((a, b) => a + b, 0),
        bytes: delta("bytes"),
        hits: delta("hits"),
        builds: delta("builds"),
        allocation: cache ? after.allocation : 0,
      };
      if (cache && (name === "coax" ? !row.hits : !row.builds)) throw Error(JSON.stringify(row));
      console.error(mode, name, cache, cut, row.cpu, row.hits, row.builds);
      runs.push(row);
    }
  }
  if (replay) {
    if (mode === "bare") await control("cut", "full");
    for (const name of ["coax", "assembly", "field"]) {
      await control("workload", name);
      for (const index of [0, 17]) {
        const key = name + index;
        await control("pin", index);
        for (const cache of [false, true]) {
          await control("background", cache);
          await page.waitForTimeout(300);
          const shot = await page.locator('[data-panel-id="viewer"]').screenshot();
          if (pins.has(key) && !pins.get(key).equals(shot))
            throw Error("Pinned mismatch " + mode + " " + name + " " + cache);
          pins.set(key, shot);
        }
      }
    }
    if (new Set([...pins.values()].map((x) => x.toString("base64"))).size !== 6)
      throw Error("Missing workloads");
    await control("workload", "coax");
    await control("background", false);
  }
}
