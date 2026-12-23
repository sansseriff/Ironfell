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
        document.querySelector("#engine-canvas") ?? document.querySelector("canvas")
      ).transferControlToOffscreen();
      await window.call({ viewport, doc, canvas }, [canvas]);
    },
    { viewport, doc },
  );
}
