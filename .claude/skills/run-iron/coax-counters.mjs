import { execFileSync } from "node:child_process";

// Take both endpoints in the same process order. No joins across a process restart.
export async function counters(cpu) {
  const ps = await cpu();
  const rows = execFileSync(process.env.COUNTERS, [...ps.map((p) => String(p.id))], { encoding: "utf8" })
    .trim()
    .split("\n");
  return ps.map((p, i) => {
    const [id, ins, cycles, user, system, pu, psys, pins, pcycles, numer, denom] = rows[i].split(" ").map(Number);
    if (id !== p.id || !(ins > 0 && cycles > 0)) throw Error("Missing process counters");
    if (!denom) throw Error("Recompile counters.c for macOS RUSAGE_INFO_V6");
    const ms = numer / denom / 1e6;
    return { ...p, ins, cycles, os: (user + system) * ms, kernel: system * ms,
      perf: (pu + psys) * ms, pins, pcycles };
  });
}

export function diff(a, b, n) {
  if (a.length !== b.length) throw Error("Process count changed");
  const instructions = {},
    cycles = {},
    ms = {};
  const rates = { os: {}, kernel: {}, perf: {}, pins: {}, pcycles: {} };
  for (const p of b) {
    const q = a.find((x) => x.id === p.id);
    if (!q || q.type !== p.type) throw Error("Process changed");
    for (const [name, table, scale] of [
      ["cpuTime", ms, 1000],
      ["ins", instructions, 1e-6],
      ["cycles", cycles, 1e-6],
      ...Object.entries(rates).map(([k, table]) => [k, table, k === "pins" || k === "pcycles" ? 1e-6 : 1]),
    ]) {
      if (p[name] < q[name]) throw Error("Counter reset");
      table[p.type] = (table[p.type] ?? 0) + ((p[name] - q[name]) * scale) / n;
    }
  }
  const sum = (obj) => Object.values(obj).reduce((a, b) => a + b);
  return { ...rates, ms, instructions, cycles, cpu: sum(ms), million: sum(instructions) };
}

export async function install(page) {
  await page.addInitScript(() => {
    const WorkerClass = window.Worker;
    window.Worker = class extends WorkerClass {
      constructor(url, opts) {
        super(url, opts);
        if (String(url).includes("/src-ui/worker.ts")) window.engineWorker = this;
      }
    };
  });
}

export async function compare({ page, control, cpu, duration, runs, mode, fixture }) {
  const direct = process.env.SHIFT_BRIDGE
    ? ["direct", "hold1", "hold2", "hold3", "bridge", "repeat", "replacement"]
    : ["direct", "bridge", "replacement"];
  for (const path of mode === "bevy" ? ["stock"] : mode === "direct" ? direct : [mode]) {
    const swap = path === "replacement";
    if (path === "bridge") await control("experiment", "bridge");
    if (swap) {
      const original = page.workers().find((w) => w.url().includes("/src-ui/worker.ts"));
      if (!original) throw Error("Expected an engine worker");
      const closed = original.waitForEvent("close", { timeout: 5000 });
      await page.evaluate(() => {
        window.engineWorker.terminate();
        const old = document.getElementById("bevy-canvas");
        old.replaceWith(old.cloneNode(false));
      });
      await closed;
      const viewport = [340, 36, 960, 714];
      await start(page, viewport, fixture);
    }
    await page.waitForTimeout(
      swap ? 8000 : path === "stock" ? 4500 : ["hold2", "hold3"].includes(path) ? 0 : 600,
    );
    const get = () => page.evaluate(() => window.call({ mode: 4 }));
    if (swap) {
      if (page.workers().some((w) => w.url().includes("/src-ui/worker.ts"))) throw Error("Engine restarted");
      await get();
    }
    const before = swap ? null : await control();
    if (!swap) await page.evaluate(() => window.__iron.timings(true));
    const a = await counters(cpu);
    const startTime = performance.now();
    await page.waitForTimeout(duration);
    const elapsed = performance.now() - startTime;
    const b = await counters(cpu);
    let row;
    if (swap) {
      const { stats, times } = await get();
      const [n, queries, early, answers, late, patched, graph, bytes, presents] = stats;
      row = {
        path,
        n,
        queries,
        early,
        answers,
        late,
        patched,
        graph: graph / n,
        bytes,
        presents,
        worker: times.reduce((x, y) => x + y) / n,
      };
    } else {
      const { phases, schedules } = await page.evaluate(() => window.__iron.timings(true));
      const after = await control();
      const delta = (k) => after.graph[k] - before.graph[k];
      const n = phases.frame.n;
      const stage = (k) => schedules[k]?.mean ?? 0;
      row = {
        path,
        n,
        queries: delta("advance requests"),
        early: delta("early nodes"),
        answers: delta("after published"),
        late: delta("late nodes"),
        patched: delta("patched") || 0,
        bytes: after.bytes - before.bytes,
        worker: phases.frame.total / n,
        main: stage("PreUpdate") + stage("PostUpdate"),
        render: stage("render: extract") + stage("render: update"),
        calls: schedules["render: update"]?.n ?? 0,
        forward: schedules["coax forward"]?.n ?? 0,
      };
    }
    Object.assign(row, { elapsed }, diff(a, b, row.n));
    console.error(path, row.n, row.worker, row.cpu, row.million);
    runs.push(row);
  }
}

export async function start(page, viewport, doc) {
  await page.evaluate(
    async ({ viewport, doc }) => {
      const worker = new Worker("benchmarks/render/coax3d/standalone/worker.js", { type: "module" });
      window.call = (data, transfer = []) =>
        new Promise((resolve, reject) => {
          const timer = setTimeout(() => reject(Error("viewer timeout")), 12000);
          worker.onmessage = (e) => {
            clearTimeout(timer);
            resolve(e.data);
          };
          worker.onerror = (e) => reject(Error(e.message));
          worker.postMessage(data, transfer);
        });
      const canvas = (
        document.querySelector("#bevy-canvas") ?? document.querySelector("canvas")
      ).transferControlToOffscreen();
      await window.call({ viewport, doc, canvas }, [canvas]);
    },
    { viewport, doc },
  );
}
