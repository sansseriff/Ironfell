/**
 * Re-runs one human step offline on a saved turn, with the current harness (human.ts),
 * and prints its checks: how a check the run's harness got wrong is re-verified.
 * Record the outcome with `bun round.ts check …` (round.ts).
 *
 *   bun replay.ts <runDir> <a|b> <turn> <stepId> [outDir]
 *
 * Arm A loads arm-a/turn-<turn>.html; Arm B loads arm-b/turn-<turn>.json into Iron (Vite
 * on :5173, or IRON_URL). Steps that build on an earlier step's memory start from an
 * empty one. Screenshots go to outDir (default /tmp/replay/<arm>-<turn>-<stepId>).
 */
import { mkdirSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { humanStep } from "./human";
import { PageHost } from "./page-host";

const [run, arm, turn, step, outArg] = process.argv.slice(2);
if (!run || !["a", "b"].includes(arm) || !turn || !step) { console.error("usage: bun replay.ts <runDir> <a|b> <turn> <stepId> [outDir]"); process.exit(1); }
const ROOT = resolve(import.meta.dir, "../../../..");
const dir = resolve(ROOT, run, `arm-${arm}`);
const out = outArg ?? `/tmp/replay/${arm}-${turn}-${step}`;
mkdirSync(out, { recursive: true });

let h: PageHost;
if (arm === "a") {
  h = await PageHost.launch({ size: "1600x1000@1" });
  await h.goto(`file://${join(dir, `turn-${turn}.html`)}`);
  await Bun.sleep(1500);
} else {
  h = await PageHost.launch({ size: "2240x1100@1" });
  await h.goto(process.env.IRON_URL ?? "http://localhost:5173/Ironfell/?gfx=webgl2&new=empty&showcase=0", "window.__iron && window.__iron.code");
  for (let i = 0; i < 60; i++) { if (await h.eval(`(await __iron.view({fidelity:'summary'})).includes('composition')`).catch(() => false)) break; await Bun.sleep(1000); }
  await h.ironStudy();
  await h.eval(`return await __iron.load(${JSON.stringify(readFileSync(join(dir, `turn-${turn}.json`), "utf8"))})`);
  await Bun.sleep(1500);
  await h.eval(`await __iron.code.mark()`);
}
const mem: any = { notes: [] };
for (const c of await humanStep(step, arm as "a" | "b", h, out, mem)) console.log(`${c.pass === true ? "pass" : c.pass === false ? "FAIL" : "n/a "}  ${c.name}: ${c.detail}${c.frames ? ` (frames p50 ${c.frames.p50} / p95 ${c.frames.p95} ms)` : ""}`);
console.log(`screenshots: ${out}`);
await h.close();
