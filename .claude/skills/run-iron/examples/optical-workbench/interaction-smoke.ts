/**
 * Focused live interaction regression for the optical workbench:
 *   1. Real pointer drag on the lens carrier updates `lens` mid-drag and after release.
 *   2. Real Cmd+Z undo restores `lens`.
 *   3. Real pointer click on "Focus the screen" focuses the bench (`verdict.level === "ok"`).
 *
 * Usage:
 *   URL=http://localhost:5196/Ironfell/?gfx=webgl2&new=empty&showcase=0 \
 *     bun .claude/skills/run-iron/examples/optical-workbench/interaction-smoke.ts
 */
import { PageHost } from "../../code-bench/page-host";
import { buildScript, checkScript } from "./build";

const arg = (k: string) => { const i = process.argv.indexOf(k); return i >= 0 ? process.argv[i + 1] : undefined; };
const url = arg("--url") ?? process.env.URL ?? "http://localhost:5173/Ironfell/?gfx=webgl2&new=empty&showcase=0";

type CheckState = {
  models: { name: string; status?: string; missing?: boolean; error?: string }[];
  sliders: Record<string, number>;
  verdict: { level: string; status: string; spot_um: number | null; best_screen_mm: number | null } | null;
};

const h = await PageHost.launch({ url, size: "1600x1000@1" });
const results: { name: string; pass: boolean; detail: string }[] = [];
const record = (name: string, pass: boolean, detail: string) => {
  results.push({ name, pass, detail });
  console.log(`${pass ? "PASS" : "FAIL"}  ${name}: ${detail}`);
};
const runCode = async (src: string) => {
  const r = (await h.eval(`return await window.__iron.code.run(${JSON.stringify(src)})`)) as any;
  if (!r?.ok) throw new Error(`iron.code.run failed: ${r?.error ?? JSON.stringify(r)}`);
  return r.returned;
};
const check = () => runCode(checkScript()) as Promise<CheckState>;
const viewer = () => h.eval(
  `const r = document.querySelector('[data-panel-id="viewer"]').getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width, h: r.height };`,
) as Promise<{ x: number; y: number; w: number; h: number }>;

async function main() {
  await h.page.waitForSelector(".loading", { state: "detached", timeout: 120_000 });
  await h.page.waitForFunction(() => (globalThis as any).__documentOpened !== undefined, undefined, { timeout: 120_000 });
  await h.page.waitForSelector('[data-panel-id="viewer"]', { timeout: 120_000 });
  await Bun.sleep(500);
  await h.ironStudy(1600, 1000);

  const built = await runCode(buildScript());
  if (!built?.ok) {
    record("build optical workbench", false, JSON.stringify(built?.errors ?? built));
    return;
  }

  let s0 = await check();
  for (let i = 0; i < 20 && (!s0.verdict || s0.models.some((m) => m.missing || m.status !== "ready")); i++) {
    await Bun.sleep(250);
    s0 = await check();
  }
  const bad = s0.models.filter((m) => m.missing || m.status !== "ready");
  record("workbench ready", bad.length === 0 && !!s0.verdict && s0.verdict.level !== "ok",
    bad.length ? `not ready: ${bad.map((m) => `${m.name}(${m.status ?? "missing"})`).join(", ")}`
      : `lens=${s0.sliders.lens}, screen=${s0.sliders.screen}, level=${s0.verdict?.level}, best=${s0.verdict?.best_screen_mm?.toFixed(1)}`);

  // 1. Real pointer drag on 2D lensCarrier: check slider updates mid-drag and after release.
  const getCarrier = () => h.eval(
    `return (await __iron.code.sceneItems(${JSON.stringify(built.ids.diagram)})).find((x) => x.key === "lensCarrier" && x.drag && x.kind !== "mesh3d") ?? null;`,
  ) as Promise<{ bounds: number[] } | null>;
  const carrier = await getCarrier();
  if (!carrier?.bounds) { record("locate lensCarrier", false, "2D draggable lensCarrier not found"); return; }

  const v = await viewer();
  const c0x = (carrier.bounds[0] + carrier.bounds[2]) / 2;
  const cx = v.x + c0x;
  const cy = v.y + (carrier.bounds[1] + carrier.bounds[3]) / 2;
  const dx = -80; // ~ -75.5 mm from 300 mm -> ~224.5 mm, clear of snap detents
  const beforeLens = s0.sliders.lens;

  await h.mouse([{ t: "move", x: cx, y: cy }, { t: "wait", ms: 150 }, { t: "down" }, { t: "wait", ms: 100 }]);
  for (let i = 1; i <= 10; i++) await h.mouse([{ t: "move", x: cx + (dx * i) / 20, y: cy }, { t: "wait", ms: 30 }]);
  await h.mouse([{ t: "wait", ms: 250 }]);
  const midLens = (await check()).sliders.lens;
  const midC = await getCarrier();
  const midDx = midC?.bounds ? (midC.bounds[0] + midC.bounds[2]) / 2 - c0x : NaN;

  for (let i = 11; i <= 20; i++) await h.mouse([{ t: "move", x: cx + (dx * i) / 20, y: cy }, { t: "wait", ms: 30 }]);
  await h.mouse([{ t: "wait", ms: 100 }, { t: "up" }, { t: "wait", ms: 500 }]);
  const sAfter = await check();
  const afterLens = sAfter.sliders.lens;
  const afterC = await getCarrier();
  const afterDx = afterC?.bounds ? (afterC.bounds[0] + afterC.bounds[2]) / 2 - c0x : NaN;

  const movedDuring = Math.abs(midLens - beforeLens) > 5;
  const movedAfter = Math.abs(afterLens - beforeLens) > 10;
  record("carrier drag updates slider during drag", movedDuring,
    `lens ${beforeLens} -> ${midLens} (delta ${(midLens - beforeLens).toFixed(2)} mm, carrier dx ${midDx.toFixed(1)}px; at ${cx.toFixed(1)},${cy.toFixed(1)})`);
  record("carrier drag updates slider after release", movedAfter,
    `lens ${beforeLens} -> ${afterLens} (delta ${(afterLens - beforeLens).toFixed(2)} mm, carrier dx ${afterDx.toFixed(1)}px)`);

  // 2. Real Cmd+Z undo restores the dragged slider (skip if drag didn't persist so build isn't undone).
  let sBeforeFocus = sAfter;
  if (!movedAfter) {
    record("undo restores carrier drag", false, `skipped undo: drag did not persist (lens=${afterLens})`);
  } else {
    await h.mouse([{ t: "click", x: v.x + v.w - 24, y: v.y + v.h - 24 }, { t: "key", key: "Escape" }, { t: "key", key: "Meta+z" }, { t: "wait", ms: 600 }]);
    sBeforeFocus = await check();
    record("undo restores carrier drag", Math.abs(sBeforeFocus.sliders.lens - beforeLens) < 0.5,
      `lens ${afterLens} -> ${sBeforeFocus.sliders.lens} (expected ${beforeLens})`);
  }

  // 3. Real pointer click on "Focus the screen" focuses the bench.
  const btn = (await h.eval(`
    const idx = await __iron.code.index();
    const n = (idx.placed ?? []).find((p) => p.def === "std:button" && (p.name === "Focus the screen" || p.inputs?.label === "Focus the screen"));
    return n ? { id: n.id, bounds: (await __iron.code.tree(n.id, { depth: 0, includeBounds: true }))?.bounds ?? null } : null;
  `)) as { id: string; bounds: number[] | null } | null;
  if (!btn?.bounds) { record("locate Focus the screen button", false, "button bounds not found"); return; }

  const bx = v.x + (btn.bounds[0] + btn.bounds[2]) / 2;
  const by = v.y + (btn.bounds[1] + btn.bounds[3]) / 2;
  await h.mouse([{ t: "move", x: bx, y: by }, { t: "wait", ms: 150 }, { t: "down" }, { t: "wait", ms: 80 }, { t: "up" }, { t: "wait", ms: 700 }]);
  const post = await check();
  const opt = post.models.find((m) => m.name === "optics");
  const best = post.verdict?.best_screen_mm;
  const focusOk = opt?.status === "ready" && post.verdict?.level === "ok" && best != null
    && Math.abs(post.sliders.screen - best) <= 0.5 && Math.abs(post.sliders.screen - sBeforeFocus.sliders.screen) > 1;
  record("Focus the screen button click focuses", focusOk,
    `screen ${sBeforeFocus.sliders.screen} -> ${post.sliders.screen} (best ${best?.toFixed(2)}, level ${sBeforeFocus.verdict?.level} -> ${post.verdict?.level}, optics=${opt?.status ?? "missing"}${opt?.error ? `: ${opt.error}` : ""}, at ${bx.toFixed(1)},${by.toFixed(1)})`);
}

try {
  await main();
  const { errors } = h.takeLogs();
  if (errors.length) console.error(`page/console errors (${errors.length}):\n  ${errors.slice(0, 10).join("\n  ")}`);
  if (results.some((r) => !r.pass)) process.exitCode = 1;
} finally {
  await h.close();
}
