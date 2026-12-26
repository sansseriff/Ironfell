#!/usr/bin/env bun
/**
 * Opt-in scale & continuous-time benchmark using real PageHost + iron SDK.
 * Sweeps increasing counts of clock-driven 3D meshes and/or 2D marks and
 * reports directly observed rAF timing, engine phase timing, item count,
 * clock advancement, and saved document UTF-8 bytes.
 */
import { PageHost } from "../page-host";
import { wired } from "../wired";

const USAGE = `Usage: bun run .claude/skills/run-iron/code-bench/scale/run-scale.ts [options]
  --mode <3d|2d|both>  Workload: 3D meshes, 2D marks, or both (default: both)
  --counts <csv>       Increasing counts <=5000 (default: 10,50,150)
  --ms <number>        Continuous-time sample window per count in ms (default: 1500)
  --warmup <number>    Warmup wait per count in ms (default: 400)
  --url <url>          Iron URL (default: $IRON_URL or http://localhost:5173/Ironfell/?gfx=webgl2&new=empty)
  --json               Emit JSON rows instead of a text table
  -h, --help           Print this usage message`;

type Mode = "3d" | "2d";
interface PhaseStats { n: number; p50: number; p95: number; max: number }
interface Row {
  mode: Mode;
  requested: number;
  observed: number;
  dt_s: number;
  raf_n: number;
  raf_p50_ms: number;
  raf_p95_ms: number;
  raf_max_ms: number;
  eng_n: number;
  eng_p50_ms: number;
  eng_p95_ms: number;
  eng_max_ms: number;
  adv_p50_ms: number;
  kwait_p50_ms: number;
  save_bytes: number;
}

const argv = process.argv.slice(2);
if (argv.includes("-h") || argv.includes("--help")) { console.log(USAGE); process.exit(0); }
const flag = (k: string, d: string) => { const i = argv.indexOf(k); return i >= 0 && argv[i + 1] ? argv[i + 1] : d; };
const url = flag("--url", process.env.IRON_URL ?? "http://localhost:5173/Ironfell/?gfx=webgl2&new=empty");
const modeArg = flag("--mode", "both");
const modes: Mode[] = modeArg === "both" ? ["3d", "2d"] : modeArg === "3d" || modeArg === "2d" ? [modeArg] : (() => { throw new Error(`bad --mode: ${modeArg}`); })();
const counts = flag("--counts", "10,50,150").split(",").map((s) => Number(s.trim())).filter((n) => Number.isInteger(n) && n >= 0 && n <= 5000);
if (!counts.length) throw new Error("empty or invalid --counts (integers 0..5000)");
const sampleMs = Number(flag("--ms", "1500"));
const warmupMs = Number(flag("--warmup", "400"));
if (!(sampleMs > 0 && Number.isFinite(sampleMs) && warmupMs >= 0 && Number.isFinite(warmupMs))) throw new Error("invalid --ms or --warmup");
const asJson = argv.includes("--json");

const round2 = (x: number) => Math.round(x * 100) / 100;
const pct = (xs: number[], q: number) => xs.length ? xs[Math.min(xs.length - 1, Math.floor(xs.length * q))] : 0;

const SRC_3D = wired(`function draw(inputs, ui) {
  const n = Math.max(0, Math.floor(inputs.n || 0));
  const t = Number(inputs.t || 0);
  const cols = Math.max(1, Math.ceil(Math.sqrt(n)));
  const scene = [];
  for (let i = 0; i < n; i++) {
    const r = Math.floor(i / cols), c = i % cols;
    scene.push(ui.mesh3d({
      key: "m" + i,
      shape: i % 3 === 0 ? "box" : i % 3 === 1 ? "cylinder" : "sphere",
      pos: [(c - (cols - 1) / 2) * 1.4, Math.sin(t * 2 + i * 0.25) * 0.6, (r - (cols - 1) / 2) * 1.4],
      rot: [0, t + i * 0.1, 0],
      scale: [0.6, 0.6, 0.6],
      color: i % 2 ? "#3b82f6" : "#f59e0b",
    }));
  }
  return { data: { t, n }, scene };
}`, ["t", "n"]);

const SRC_2D = wired(`function draw(inputs, ui) {
  const n = Math.max(0, Math.floor(inputs.n || 0));
  const t = Number(inputs.t || 0);
  const cols = Math.max(1, Math.ceil(Math.sqrt(n)));
  const rows = Math.max(1, Math.ceil(n / cols));
  const dx = 920 / cols, dy = 600 / rows;
  const scene = [];
  for (let i = 0; i < n; i++) {
    const r = Math.floor(i / cols), c = i % cols;
    const ph = t * 2.5 + i * 0.2;
    scene.push(ui.circle({
      key: "k" + i,
      cx: 60 + (c + 0.5) * dx + Math.cos(ph) * 6,
      cy: 60 + (r + 0.5) * dy + Math.sin(ph) * 6,
      r: Math.max(2, Math.min(dx, dy) * 0.25),
      fill: i % 2 ? "#0ea5e9" : "#ef4444",
    }));
  }
  return { data: { t, n }, scene };
}`, ["t", "n"]);

async function runSdk(host: PageHost, script: string): Promise<any> {
  const res = (await host.eval(`return await window.__iron.code.run(${JSON.stringify(script)})`)) as any;
  if (!res?.ok) throw new Error(res?.error ?? JSON.stringify(res));
  return res.returned;
}

async function sampleRaf(host: PageHost, durationMs: number): Promise<number[]> {
  return (await host.eval(`
    return await new Promise((resolve) => {
      const ds = [];
      let start = 0, last = 0;
      const step = (now) => {
        if (!start) { start = now; last = now; requestAnimationFrame(step); return; }
        ds.push(now - last);
        last = now;
        if (now - start < ${durationMs}) requestAnimationFrame(step);
        else resolve(ds);
      };
      requestAnimationFrame(step);
    });
  `)) as number[];
}

async function benchMode(host: PageHost, mode: Mode): Promise<Row[]> {
  await host.goto(url, "window.__iron?.code");
  await host.page.waitForSelector(".loading", { state: "detached", timeout: 60_000 }).catch(() => {});
  await host.page.waitForFunction(() => (globalThis as any).__documentOpened !== undefined, null, { timeout: 60_000 });
  await Bun.sleep(400);
  host.takeLogs(); // clear pre-boot noise (e.g. optional local-agent probe) before measuring

  const ids = await runSdk(host, `
    const idx = await iron.index();
    const page = (idx.compositions.find((c) => c.name === "main") ?? idx.compositions[0]).id;
    const tx = await iron.tx();
    const clock = tx.place("std:clock", page, { name: "benchClock", inputs: { playing: true } });
    const count = tx.createParam(page, "count", ${counts[0]});
    let sceneId = page;
    let model;
    if (${JSON.stringify(mode)} === "3d") {
      const s = tx.createComposition("Scale3D", "3d");
      const cam = tx.camera(s, { name: "Cam", position: [0, 8, 22], rotation: [-0.32, 0, 0] });
      tx.embed(page, s, { name: "view3d", x: 40, y: 40, width: 960, height: 640, camera: cam });
      model = tx.createCodeModel(s, { name: "ScaleMeshes", inputs: { t: clock.out("seconds"), n: count }, source: ${JSON.stringify(SRC_3D)} });
      const r = await tx.commit("scale 3d setup");
      if (!r.ok) throw new Error(JSON.stringify(r.errors));
      sceneId = s.id;
    } else {
      model = tx.createCodeModel(page, { name: "ScaleMarks", inputs: { t: clock.out("seconds"), n: count }, source: ${JSON.stringify(SRC_2D)} });
      const r = await tx.commit("scale 2d setup");
      if (!r.ok) throw new Error(JSON.stringify(r.errors));
    }
    return { countId: count.id, modelId: model.id, sceneId };
  `);

  const rows: Row[] = [];
  for (const n of counts) {
    await runSdk(host, `const tx = await iron.tx(); tx.setParam(${JSON.stringify(ids.countId)}, ${n}); const r = await tx.commit("count=${n}"); if (!r.ok) throw new Error(JSON.stringify(r.errors));`);
    await Bun.sleep(warmupMs);
    const t0 = Number((await runSdk(host, `return (await iron.get(${JSON.stringify(ids.modelId)})).data?.t ?? 0`)) ?? 0);
    await host.eval("return await window.__iron.timings(true)");
    const raf = (await sampleRaf(host, sampleMs)).sort((a, b) => a - b);
    const timings = (await host.eval("return await window.__iron.timings(true)")) as { phases?: Record<string, PhaseStats> };
    const snap = await runSdk(host, `
      const m = await iron.get(${JSON.stringify(ids.modelId)});
      const obs = ${JSON.stringify(mode)} === "3d" ? (await iron.scene3d(${JSON.stringify(ids.sceneId)})).length : (await iron.sceneItems(${JSON.stringify(ids.modelId)})).length;
      return { t: Number(m.data?.t ?? 0), obs };
    `);
    const saveBytes = Number(await host.eval("return new TextEncoder().encode(await window.__iron.save()).length"));
    const p = timings.phases ?? {};
    const f = p.frame ?? { n: 0, p50: 0, p95: 0, max: 0 };
    rows.push({
      mode, requested: n, observed: snap.obs, dt_s: round2(snap.t - t0),
      raf_n: raf.length, raf_p50_ms: round2(pct(raf, 0.5)), raf_p95_ms: round2(pct(raf, 0.95)), raf_max_ms: round2(raf[raf.length - 1] ?? 0),
      eng_n: f.n, eng_p50_ms: f.p50, eng_p95_ms: f.p95, eng_max_ms: f.max,
      adv_p50_ms: p.advance?.p50 ?? 0, kwait_p50_ms: p.kernel_wait?.p50 ?? 0,
      save_bytes: saveBytes,
    });
  }
  return rows;
}

const host = await PageHost.launch({ size: "1600x1000@1" });
try {
  const rows: Row[] = [];
  for (const m of modes) rows.push(...(await benchMode(host, m)));
  if (asJson) {
    console.log(JSON.stringify(rows, null, 2));
  } else {
    console.log("mode req  obs   dt_s  raf_n raf_p50 raf_p95 raf_max eng_n eng_p50 eng_p95 eng_max adv_p50 kw_p50  save_bytes");
    for (const r of rows) {
      console.log(
        `${r.mode.padEnd(4)} ${String(r.requested).padStart(4)} ${String(r.observed).padStart(4)} ${r.dt_s.toFixed(2).padStart(6)} ` +
        `${String(r.raf_n).padStart(5)} ${r.raf_p50_ms.toFixed(2).padStart(7)} ${r.raf_p95_ms.toFixed(2).padStart(7)} ${r.raf_max_ms.toFixed(2).padStart(7)} ` +
        `${String(r.eng_n).padStart(5)} ${r.eng_p50_ms.toFixed(2).padStart(7)} ${r.eng_p95_ms.toFixed(2).padStart(7)} ${r.eng_max_ms.toFixed(2).padStart(7)} ` +
        `${r.adv_p50_ms.toFixed(2).padStart(7)} ${r.kwait_p50_ms.toFixed(2).padStart(6)} ${String(r.save_bytes).padStart(11)}`
      );
    }
  }
  if (host.errors.length) { console.error("page errors:", host.errors.slice(0, 5)); process.exitCode = 1; }
} finally {
  await host.close();
}
