// Kernel latency in frames (plans/bitter-lesson/plan-1.md, BL-11): how many
// frames from a code model's input changing to its answer being published,
// which is the frame it is drawn in (`motion::advance` runs in PreUpdate,
// before the scene syncs). The engine counts it (`query_lags`); this drives
// inputs two ways and prints a histogram per model:
//   tx:   a param set through the engine call, at random points in the frame;
//   drag: a mouse drag on a std:slider feeding a code model and a plot's cursor.
// 0 = drawn in the frame the input changed in; 1 = the next frame.
//   bun run .claude/skills/run-iron/kernel-latency.ts        (URL= for another server)
import { PageHost } from "./code-bench/page-host";

const url = process.env.URL ?? "http://localhost:5173/Ironfell/?gfx=webgl2&new=empty";
const h = await PageHost.launch({ url, size: "1600x1000@1" });
const run = async (src: string) => {
  const r = (await h.eval(`return await window.__iron.code.run(${JSON.stringify(src)})`)) as any;
  if (!r?.ok) throw new Error(JSON.stringify(r));
  return r.returned;
};
try {
  // The document must be open first: building before it opens loses the bench.
  await h.page.waitForSelector(".loading", { state: "detached", timeout: 120_000 });
  await h.page.waitForFunction(() => (globalThis as any).__documentOpened !== undefined, undefined, { timeout: 120_000 });
  await Bun.sleep(500);
  const ids = await run(`
    // The page on screen: code models on hidden pages do not run.
    const c = (await iron.index()).compositions.find((k) => k.shown)?.id ?? (await iron.index()).compositions[0].id;
    const tx = await iron.tx();
    const n = tx.createParam(c, 'n', 1);
    const a = tx.createCodeModel(c, { name: 'A', inputs: { n }, source: 'defineModel(({ n }, ui) => ({ outputs: { v: () => n() * 2 }, scene: [ui.circle({ key: "a", cx: () => 40 + n(), cy: 600, r: 6 })] }))' });
    const b = tx.createCodeModel(c, { name: 'B', inputs: { v: a.out('v') }, source: 'defineModel(({ v }) => ({ outputs: { w: () => v() + 1 } }))' });
    const s = tx.place('std:slider', c, { x: 60, y: 40, width: 400, name: 'drive', inputs: { min: 0, max: 10, unit: 1 } });
    const k = tx.createCodeModel(c, { name: 'C', inputs: { v: s.out('value') }, source: 'defineModel(({ v }, ui) => ({ outputs: { v }, scene: [ui.rect({ key: "c", x: () => 40 + v() * 30, y: 650, width: 10, height: 10 })] }))' });
    tx.place('std:plot', c, { x: 60, y: 160, width: 500, height: 300, name: 'plot', inputs: { cursor: s.out('value') } });
    const r = await tx.commit('latency bench');
    if (!r.ok) throw new Error(JSON.stringify(r.errors));
    return { n: n.id, A: a.id, B: b.id, C: k.id };
  `);
  const label = (node: string) => Object.entries(ids).find(([, v]) => v === node)?.[0] ?? (node.includes("/") ? "plot kernel" : node);
  let late = 0;
  const take = async () => {
    const r = (await h.eval(`return await window.__iron.command({ op: 'query_lags' })`)) as { lags: [string, number][]; late: number };
    late = r.late;
    return r.lags;
  };
  const report = (phase: string, lags: [string, number][]) => {
    const by = new Map<string, number[]>();
    for (const [n, f] of lags) by.set(label(n), [...(by.get(label(n)) ?? []), f]);
    for (const [name, fs] of [...by].sort()) {
      const hist = new Map<number, number>();
      for (const f of fs) hist.set(f, (hist.get(f) ?? 0) + 1);
      console.log(`${phase.padEnd(5)} ${name.padEnd(12)} n=${String(fs.length).padStart(3)}  ` + [...hist].sort((a, b) => a[0] - b[0]).map(([f, c]) => `${f} frame${f === 1 ? "" : "s"}: ${c}`).join(", "));
    }
    // Asked after the tools, in the frame the input changed (a drag's).
    console.log(`${phase.padEnd(5)} asked in the input's own frame, after the tools: ${late} request(s)`);
  };
  // What waiting for answers inside the frame costs (BL-11 step 3): the
  // engine's \`kernel_wait\` phase, against its whole frames, since the last reset.
  const timings = async (phase: string) => {
    const t = (await h.eval(`return await window.__iron.command({ op: 'timings', reset: true })`)) as any;
    const p = t.phases ?? t;
    const f = (x: any) => `n=${x.n} p50 ${x.p50} p95 ${x.p95} max ${x.max} ms`;
    console.log(`${phase.padEnd(5)} kernel wait ${f(p.kernel_wait)}; frame ${f(p.frame)}`);
  };
  await Bun.sleep(800);
  const first = await take();
  await timings("setup");
  if (process.env.DEBUG) console.log("ids", ids, "first", first);

  // tx: set the param at random points in the frame.
  for (let k = 2; k < 32; k++) {
    await Bun.sleep(Math.floor(Math.random() * 17));
    await run(`const t = await iron.tx(); t.setParam(${JSON.stringify(ids.n)}, ${k}); await t.commit('n');`);
    await Bun.sleep(120);
  }
  const txLags = await take();
  if (process.env.DEBUG) console.log("tx raw", txLags);
  report("tx", txLags);
  await timings("tx");

  // drag: the slider's track, in the viewer (the composition at 1:1 from its corner).
  const r = (await h.eval(`return JSON.parse(JSON.stringify(document.querySelector('[data-panel-id="viewer"]').getBoundingClientRect()))`)) as any;
  const y = r.y + 40 + 12;
  await h.mouse([{ t: "move", x: r.x + 80, y }, { t: "wait", ms: 150 }, { t: "down" }, { t: "wait", ms: 80 }]);
  for (let i = 1; i <= 40; i++) await h.mouse([{ t: "move", x: r.x + 80 + i * 9, y }, { t: "wait", ms: 25 + Math.floor(Math.random() * 17) }]);
  await h.mouse([{ t: "up" }, { t: "wait", ms: 400 }]);
  if (process.env.SHOT) await h.shot(process.env.SHOT);
  report("drag", await take());
  await timings("drag");
  if (h.errors.length) console.log("page errors:", h.errors.slice(0, 5));
} finally {
  await h.browser.close();
}
