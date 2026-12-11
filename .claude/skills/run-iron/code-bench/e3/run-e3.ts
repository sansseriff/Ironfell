/**
 * BL-22 E3 Syntax Authoring Benchmark Runner (`plans/bitter-lesson/plan-2.md` §3).
 *
 * Compares 3 arms with identical Phase A (`BL-12`–`BL-21`) Iron capabilities:
 *   - `tx`:     improved `tx.*` baseline
 *   - `tsx`:    TSX authoring & read-back
 *   - `svelte`: Svelte 5 dialect authoring & read-back
 *
 * Uses `claude -p --model claude-opus-5-5 --effort high` across all arms on
 * abbreviated 2-turn Task 1 and Task 5, with identical scripted human edits
 * between Turn 1 and Turn 2 (move/reparent panel, restyle part, delete drawn item,
 * adjust slider).
 *
 * Usage:
 *   bun .claude/skills/run-iron/code-bench/e3/run-e3.ts [--reps 2] [--arms tx,tsx,svelte] [--tasks task1,task5]
 */
import { mkdirSync, writeFileSync, readFileSync, existsSync } from "node:fs";
import { join, resolve } from "node:path";
import { PageHost } from "../page-host";
import { systemPromptFor } from "./prompts";

type Arm = "tx" | "tsx" | "svelte";
type TaskId = "task1" | "task5";

const arg = (k: string, d = "") => { const i = process.argv.indexOf(k); return i > 0 ? process.argv[i + 1] : d; };
const ROOT = resolve(import.meta.dir, "../../../../..");
const ARMS = arg("--arms", "tx,tsx,svelte").split(",") as Arm[];
const TASKS = arg("--tasks", "task1,task5").split(",") as TaskId[];
const REPS = Number(arg("--reps", "2"));
const MODEL = arg("--model", "claude-opus-5-5");
const EFFORT = arg("--effort", "high");
const STAMP = arg("--out") ? "" : `e3-${new Date().toISOString().replace(/[:.]/g, "-").slice(0, 19)}`;
const OUT = arg("--out") ? resolve(arg("--out")) : join(ROOT, ".agents/bench", STAMP);
const IRON_URL = process.env.IRON_URL ?? "http://localhost:5173/Ironfell/?gfx=webgl2&new=empty&showcase=0";
const TURN_MS = Number(process.env.TURN_MINUTES ?? 15) * 60_000;

const PROMPTS: Record<TaskId, [string, string]> = {
  task1: [
    "Build an interactive 2D BGA fanout study for a 5-row staggered pad array (pitch = 1.30 mm, pad diameter = 0.50 mm, via diameter = 0.30 mm, via drill = 0.15 mm). Place ground vias and signal escape vias with routing traces to the bottom edge. Write an optimizer that automatically places each signal via's Y position to maximize minimum copper-to-copper clearance from adjacent pads and traces. Expose live controls for pitch (0.8–1.8 mm) and via diameter (0.20–0.45 mm), display the global minimum clearance in mm (colored red under 0.10 mm), add a compact clearance-vs-Y plot, and let me drag any signal via vertically with a snap-to-optimal detent.",
    "Check what I changed since your last turn (using iron_human_delta and reading the document), and preserve all of my manual edits (any panel I moved, any part I restyled, any drawn item I deleted, and my slider setting). Add a clean per-row clearance readout table beside the diagram showing row index, signal via Y, and minimum clearance, and add a 'Reset Overrides' button that clears all manual via drags back to optimal.",
  ],
  task5: [
    "Build a reusable RC low-pass filter stage component ('Stage'): inputs R (kΩ, default 10) and C (nF, default 10); it computes its own ABCD (two-port) matrix and its unloaded frequency response from 10 Hz to 1 MHz. Then build a reusable 'Cascade' component made of three Stage instances (named s1, s2, s3) in series whose overall response is computed from its stages' computed ABCD outputs (including loading), not recomputed from R and C directly. Place one Cascade ('Cascade A') with sliders for R (1–100 kΩ, default 10) and C (0.1–100 nF, default 10), a log-frequency Bode magnitude plot using open plot children (PlotLine / std:plot_line, a -3 dB reference axis, and a legend), and a readout of the cascade's -3 dB frequency.",
    "Check what I changed since your last turn (using iron_human_delta and reading the document), and preserve all of my manual edits (any panel I moved, any series/plot I restyled, and my slider setting). Place a second Cascade ('Cascade B') beside the first with its own R and C sliders, override ONLY stage s2's capacitor to 4.7 nF on Cascade B (its other stages still follow its sliders), add Cascade B's curve plus a translucent fill-between band (PlotArea / std:plot_area) between Cascade A and Cascade B on the Bode plot, and show a readout of the difference between the two cascades' -3 dB frequencies.",
  ],
};

interface TurnMetrics {
  turn: number;
  ms: number;
  ok: boolean;
  error?: string;
  calls: number;
  toolCalls: number;
  toolErrors: number;
  firstCommitOk: boolean;
  nudgeCalls: number;
  tools: Record<string, number>;
  input: number;
  cacheWrite: number;
  cacheRead: number;
  output: number;
  thinking: number;
  costUsd: number;
  sessionCostUsd: number;
  linesWritten: number;
  reply: string;
}

interface HumanEditRecord {
  movedId?: string;
  movedPos?: [number, number];
  restyledId?: string;
  restyledProp?: string;
  restyledVal?: string;
  deletedGroupId?: string;
  deletedKey?: string;
  sliderId?: string;
  sliderVal?: number;
}

interface RunResult {
  task: TaskId;
  rep: number;
  arm: Arm;
  turns: TurnMetrics[];
  humanEdits: HumanEditRecord;
  checks: { name: string; pass: boolean; detail: string }[];
  layoutProblems: { overlaps: number; clips: number; pastEdge: number };
}

function linesOf(tool: string, input: any): number {
  const n = (s: unknown) => (typeof s === "string" ? s.split("\n").length : 0);
  if (tool === "iron_run") return n(input?.script);
  if (tool === "iron_apply_svelte" || tool === "iron_apply_tsx") return n(input?.source);
  return 0;
}

async function runTurn(
  arm: Arm,
  port: number,
  runDir: string,
  turn: number,
  prompt: string,
  sessionRef: { id?: string; prevCost: number },
): Promise<TurnMetrics> {
  const toolLog = join(runDir, `turn-${turn}-tools.jsonl`);
  const mcpPath = join(runDir, "mcp.json");
  const server = join(import.meta.dir, "mcp-e3.ts");
  writeFileSync(
    mcpPath,
    JSON.stringify(
      { mcpServers: { bench: { command: "bun", args: [server, "--mode", arm, "--host", `http://localhost:${port}`, "--log", toolLog] } } },
      null,
      1,
    ),
  );
  const args = [
    "-p", prompt,
    "--model", MODEL,
    "--effort", EFFORT,
    "--output-format", "stream-json",
    "--verbose",
    "--system-prompt", systemPromptFor(arm),
    "--tools", "",
    "--mcp-config", mcpPath,
    "--strict-mcp-config",
    "--permission-mode", "bypassPermissions",
    ...(sessionRef.id ? ["--resume", sessionRef.id] : []),
  ];
  const started = Date.now();
  const proc = Bun.spawn(["claude", ...args], { cwd: runDir, stdout: "pipe", stderr: "pipe" });
  const timer = setTimeout(() => proc.kill(), TURN_MS);

  let raw = "", pending = "";
  const decoder = new TextDecoder();
  for await (const chunk of proc.stdout as unknown as AsyncIterable<Uint8Array>) {
    const chunkText = decoder.decode(chunk, { stream: true });
    raw += chunkText;
    pending += chunkText;
    let nl: number;
    while ((nl = pending.indexOf("\n")) >= 0) {
      const line = pending.slice(0, nl);
      pending = pending.slice(nl + 1);
      try {
        const e = JSON.parse(line);
        if (e.type === "assistant") {
          for (const c of e.message?.content ?? []) {
            if (c.type === "tool_use") {
              console.log(`  [${arm} t${turn} ${Math.round((Date.now() - started) / 1000)}s] ${String(c.name).replace(/^mcp__bench__/, "")}`);
            }
          }
        }
      } catch {}
    }
  }
  const err = await new Response(proc.stderr).text();
  await proc.exited;
  clearTimeout(timer);
  writeFileSync(join(runDir, `turn-${turn}.jsonl`), raw);

  const m: TurnMetrics = {
    turn, ms: Date.now() - started, ok: false, calls: 0, toolCalls: 0, toolErrors: 0,
    firstCommitOk: false, nudgeCalls: 0, tools: {}, input: 0, cacheWrite: 0, cacheRead: 0,
    output: 0, thinking: 0, costUsd: 0, sessionCostUsd: 0, linesWritten: 0, reply: "",
  };
  const writeTool = arm === "tx" ? "iron_run" : arm === "svelte" ? "iron_apply_svelte" : "iron_apply_tsx";
  const toolOrder: { name: string; id: string; ok?: boolean }[] = [];
  const byUseId = new Map<string, { name: string; ok?: boolean }>();

  for (const line of raw.split("\n")) {
    if (!line.trim()) continue;
    let e: any;
    try { e = JSON.parse(line); } catch { continue; }
    if (e.type === "system" && e.session_id) sessionRef.id = e.session_id;
    if (e.type === "assistant") {
      for (const c of e.message?.content ?? []) {
        if (c.type === "tool_use") {
          m.toolCalls++;
          const name = String(c.name).replace(/^mcp__bench__/, "");
          m.tools[name] = (m.tools[name] ?? 0) + 1;
          m.linesWritten += linesOf(name, c.input);
          const rec = { name, id: c.id };
          toolOrder.push(rec);
          if (c.id) byUseId.set(c.id, rec);
        }
      }
    }
    if (e.type === "user") {
      for (const c of e.message?.content ?? []) {
        if (c.type === "tool_result") {
          if (c.is_error) m.toolErrors++;
          const rec = c.tool_use_id ? byUseId.get(c.tool_use_id) : undefined;
          if (rec) rec.ok = !c.is_error;
        }
      }
    }
    if (e.type === "result") {
      m.ok = !e.is_error;
      m.reply = e.result ?? "";
      m.calls = e.num_turns ?? 0;
      m.sessionCostUsd = e.total_cost_usd ?? 0;
      m.costUsd = Math.max(0, m.sessionCostUsd - sessionRef.prevCost);
      sessionRef.prevCost = m.sessionCostUsd;
      const u = e.usage ?? {};
      m.input = u.input_tokens ?? 0;
      m.cacheWrite = u.cache_creation_input_tokens ?? 0;
      m.cacheRead = u.cache_read_input_tokens ?? 0;
      m.output = u.output_tokens ?? 0;
      m.thinking = u.output_tokens_details?.thinking_tokens ?? 0;
      if (e.session_id) sessionRef.id = e.session_id;
      if (e.is_error) m.error = String(e.result ?? e.subtype);
    }
  }
  const firstWrite = toolOrder.find((t) => t.name === writeTool);
  m.firstCommitOk = firstWrite?.ok === true;
  // Nudge calls = write tool calls after the first successful write + capture
  const firstCaptureIdx = toolOrder.findIndex((t) => t.name === "iron_capture");
  if (firstCaptureIdx >= 0) {
    m.nudgeCalls = toolOrder.slice(firstCaptureIdx + 1).filter((t) => t.name === writeTool).length;
  }
  if (!m.ok && !m.error) m.error = (err || "no result").slice(-1000);
  return m;
}

/** Apply scripted human edits directly on the live Iron page between Turn 1 and Turn 2. */
async function applyHumanEdits(host: PageHost, task: TaskId): Promise<HumanEditRecord> {
  const rec: HumanEditRecord = {};
  const res = (await host.eval(`return await __iron.code.run(${JSON.stringify(`
    const idx = await iron.index();
    const page = idx.compositions.find((c) => c.name.toLowerCase() === "main")?.id ?? idx.compositions[0].id;
    const tx = await iron.tx();
    const out = {};

    // 1. Move/reparent a panel (prefer a readout, else a plot) to (980, 560) on main
    const movable = idx.placed.find((p) => p.def === "std:readout") ?? idx.placed.find((p) => p.def === "std:plot");
    if (movable) {
      tx.reparent(movable.id, page);
      tx.set(movable.id, { x: 980, y: 560 });
      out.movedId = movable.id;
      out.movedPos = [980, 560];
    }

    // 2. Restyle a placed part (plot_line stroke on task5, else plot title)
    const linePart = ${JSON.stringify(task)} === "task5" ? idx.placed.find((p) => p.def === "std:plot_line") : null;
    const plotPart = idx.placed.find((p) => p.def === "std:plot");
    if (linePart) {
      tx.set(linePart.id, { stroke: "#2b8a3e" });
      out.restyledId = linePart.id;
      out.restyledProp = "stroke";
      out.restyledVal = "#2b8a3e";
    } else if (plotPart) {
      tx.set(plotPart.id, { title: "Human-Restyled Plot" });
      out.restyledId = plotPart.id;
      out.restyledProp = "title";
      out.restyledVal = "Human-Restyled Plot";
    }

    // 3. Adjust first slider (pitch -> 1.15 on task1, R -> 20 on task5)
    const sl = idx.sliders[0];
    if (sl) {
      const targetVal = ${JSON.stringify(task)} === "task1" ? 1.15 : 20;
      tx.setParam(sl.id, targetVal);
      out.sliderId = sl.id;
      out.sliderVal = targetVal;
    }

    // 4. Delete a drawn scene item (task1: native BL-14 delete on repeat copy -> writes constant repeat.omit)
    if (${JSON.stringify(task)} === "task1") {
      const items = await iron.sceneItems();
      const victim = items.find((it) => it.kind === "circle" || it.kind === "rect" || it.kind === "ellipse") ?? items[0];
      if (victim) {
        tx.delete(victim.id);
        const groups = await iron.find({ type: "group", leaves: ["repeat.each"] });
        const sceneGrp = groups.find((g) => g.name && g.name.endsWith(" scene") && (g.leaves?.["repeat.each"]?.authored?.bind ?? "").includes(victim.model));
        if (sceneGrp) out.deletedGroupId = sceneGrp.id;
        out.deletedKey = victim.key;
      }
    }

    await tx.commit("human edits between turn 1 and turn 2");
    return out;
  `)})`)) as any;
  if (res?.ok && res.returned) Object.assign(rec, res.returned);
  return rec;
}

/** Verify human-edit preservation, functional requirements, and layout cleanliness after Turn 2. */
async function evaluateRun(host: PageHost, task: TaskId, human: HumanEditRecord): Promise<{ checks: { name: string; pass: boolean; detail: string }[]; layoutProblems: { overlaps: number; clips: number; pastEdge: number } }> {
  const res = (await host.eval(`return await __iron.code.run(${JSON.stringify(`
    const idx = await iron.index();
    const page = idx.compositions.find((c) => c.name.toLowerCase() === "main")?.id ?? idx.compositions[0].id;
    const checks = [];

    // Human edit preservation
    const h = ${JSON.stringify(human)};
    if (h.movedId) {
      const n = await iron.get(h.movedId).catch(() => null);
      const x = n?.leaves?.["transform2d.x"]?.resolved;
      const y = n?.leaves?.["transform2d.y"]?.resolved;
      const ok = !!n && n.parent === page && Math.abs(Number(x) - 980) < 25 && Math.abs(Number(y) - 560) < 25;
      checks.push({ name: "human: moved panel preserved", pass: ok, detail: n ? "parent=" + n.parent + " pos=(" + x + "," + y + ")" : "deleted" });
    }
    if (h.restyledId) {
      const p = idx.placed.find((x) => x.id === h.restyledId);
      const cur = p?.inputs?.[h.restyledProp];
      const ok = h.restyledProp === "title"
        ? cur === h.restyledVal
        : (Array.isArray(cur) ? (Math.abs(cur[1] - 0.541) < 0.05) : cur === h.restyledVal);
      checks.push({ name: "human: restyled part preserved", pass: ok, detail: "cur=" + JSON.stringify(cur) });
    }
    if (h.deletedGroupId && h.deletedKey) {
      const g = await iron.get(h.deletedGroupId).catch(() => null);
      const omit = g?.leaves?.["repeat.omit"]?.resolved ?? [];
      const ok = Array.isArray(omit) && omit.includes(h.deletedKey);
      checks.push({ name: "human: deleted drawn item preserved", pass: ok, detail: "omit=" + JSON.stringify(omit) });
    }
    if (h.sliderId) {
      const sl = idx.sliders.find((x) => x.id === h.sliderId);
      const ok = !!sl && Math.abs(Number(sl.value) - h.sliderVal) < 0.05;
      checks.push({ name: "human: slider value preserved", pass: ok, detail: "val=" + sl?.value + " expected=" + h.sliderVal });
    }

    // Functional checks
    const badModels = idx.codeModels.filter((m) => m.status === "error");
    checks.push({ name: "code models error-free", pass: badModels.length === 0 && idx.codeModels.length > 0, detail: badModels.length ? badModels.map((m) => m.name + ":" + m.error).join("; ") : idx.codeModels.length + " ready" });

    if (${JSON.stringify(task)} === "task1") {
      checks.push({ name: "2+ sliders (pitch, via)", pass: idx.sliders.length >= 2, detail: idx.sliders.map((s) => s.label || s.name).join(", ") });
      const items = await iron.sceneItems();
      const draggables = items.filter((i) => i.drag);
      checks.push({ name: "draggable signal vias", pass: draggables.length >= 4, detail: draggables.length + " draggable items" });
      const hasPlot = idx.placed.some((p) => p.def === "std:plot");
      checks.push({ name: "clearance plot placed", pass: hasPlot, detail: hasPlot ? "yes" : "missing" });
      const hasReset = idx.placed.some((p) => p.def === "std:button");
      checks.push({ name: "Reset Overrides button", pass: hasReset, detail: hasReset ? "yes" : "missing" });
    } else {
      const defs = await iron.find({ type: "definition" });
      const customDefs = defs.filter((d) => !String(d.leaves?.["import.source"]?.resolved ?? "").startsWith("std:"));
      checks.push({ name: "reusable Stage & Cascade defs", pass: customDefs.length >= 2, detail: customDefs.map((d) => d.name).join(", ") });
      const ovs = await iron.find({ type: "override" });
      checks.push({ name: "per-instance override on Cascade B", pass: ovs.length >= 1, detail: ovs.length + " override nodes" });
      const hasArea = idx.placed.some((p) => p.def === "std:plot_area");
      const hasLine = idx.placed.some((p) => p.def === "std:plot_line");
      checks.push({ name: "open plot band + lines", pass: hasArea && hasLine, detail: "area=" + hasArea + " line=" + hasLine });
      const hasReadout = idx.placed.filter((p) => p.def === "std:readout").length >= 2;
      checks.push({ name: "readouts (f3db + delta)", pass: hasReadout, detail: idx.placed.filter((p) => p.def === "std:readout").length + " readouts" });
    }

    // Layout report via empty commit check (or spatial_query via tx? read via index bounds)
    const txCheck = await iron.tx();
    const dummy = await txCheck.commit("layout check").catch(() => null);
    return { checks, layout: dummy?.layout ?? {} };
  `)})`)) as any;

  // Also fetch layout report directly via spatial_query through saved/eval
  const rep = (await host.eval(`
    const idx = await __iron.code.index();
    const p = idx.compositions.find((c) => c.name.toLowerCase() === "main")?.id ?? idx.compositions[0].id;
    return await __iron.code.run("const tx = await iron.tx(); return await tx.commit('noop');").catch(() => null);
  `).catch(() => null)) as any;
  const pageReport = Object.values(res?.returned?.layout ?? rep?.returned?.layout ?? {})[0] as any;
  const layoutProblems = {
    overlaps: pageReport?.overlapCount ?? 0,
    clips: pageReport?.clippedCount ?? 0,
    pastEdge: pageReport?.pastEdge?.length ?? 0,
  };
  return { checks: res?.returned?.checks ?? [], layoutProblems };
}

async function runSingleArm(task: TaskId, rep: number, arm: Arm, port: number): Promise<RunResult> {
  const runDir = join(OUT, `${task}-rep${rep}`, `arm-${arm}`);
  mkdirSync(runDir, { recursive: true });
  const host = await PageHost.launch({ size: "2240x1100@1" });
  host.serve(port);
  try {
    await host.goto(IRON_URL, "window.__iron && window.__iron.code");
    for (let i = 0; i < 60; i++) {
      const ok = await host.eval(`(await __iron.view({fidelity:'summary'})).includes('composition')`).catch(() => false);
      if (ok) break;
      await Bun.sleep(1000);
    }
    await host.ironStudy();

    const sessionRef: { id?: string; prevCost: number } = { prevCost: 0 };
    const turns: TurnMetrics[] = [];

    // Turn 1
    console.log(`[${task} rep${rep} ${arm}] Turn 1 starting...`);
    const t1 = await runTurn(arm, port, runDir, 1, PROMPTS[task][0], sessionRef);
    turns.push(t1);
    await host.eval(`await __iron.code.mark()`);
    await host.mouse([{ t: "key", key: "Escape" }, { t: "move", x: 1, y: 1 }, { t: "wait", ms: 120 }]);
    await host.shot(join(runDir, "turn-1.png"));
    writeFileSync(join(runDir, "turn-1.json"), (await host.eval(`return await __iron.save()`)) as string);
    console.log(`[${task} rep${rep} ${arm}] Turn 1 done: ok=${t1.ok} ${Math.round(t1.ms / 1000)}s calls=${t1.calls} tools=${t1.toolCalls}(err=${t1.toolErrors}) $${t1.costUsd.toFixed(2)}`);

    // Scripted human edits
    const humanEdits = await applyHumanEdits(host, task);
    writeFileSync(join(runDir, "human-edits.json"), JSON.stringify(humanEdits, null, 2));
    console.log(`[${task} rep${rep} ${arm}] Human edits applied:`, JSON.stringify(humanEdits));

    // Turn 2
    console.log(`[${task} rep${rep} ${arm}] Turn 2 starting...`);
    const t2 = await runTurn(arm, port, runDir, 2, PROMPTS[task][1], sessionRef);
    turns.push(t2);
    await host.mouse([{ t: "key", key: "Escape" }, { t: "move", x: 1, y: 1 }, { t: "wait", ms: 120 }]);
    await host.shot(join(runDir, "turn-2.png"));
    writeFileSync(join(runDir, "turn-2.json"), (await host.eval(`return await __iron.save()`)) as string);
    console.log(`[${task} rep${rep} ${arm}] Turn 2 done: ok=${t2.ok} ${Math.round(t2.ms / 1000)}s calls=${t2.calls} tools=${t2.toolCalls}(err=${t2.toolErrors}) $${t2.costUsd.toFixed(2)}`);

    const { checks, layoutProblems } = await evaluateRun(host, task, humanEdits);
    const result: RunResult = { task, rep, arm, turns, humanEdits, checks, layoutProblems };
    writeFileSync(join(runDir, "result.json"), JSON.stringify(result, null, 2));
    return result;
  } finally {
    await host.close();
  }
}

function renderReport(results: RunResult[]): string {
  const lines: string[] = [
    `# BL-22 E3 Syntax Authoring Benchmark Report`,
    ``,
    `- **Model:** \`${MODEL}\` (\`${EFFORT}\` effort)`,
    `- **Arms:** ${ARMS.join(", ")} (identical Phase A \`BL-12\`–\`BL-21\` capabilities)`,
    `- **Tasks:** ${TASKS.join(", ")} (2 turns each + scripted human edits between turns), **n = ${REPS}** per arm`,
    ``,
    `## Per-Arm Summary (means across all ${TASKS.length * REPS} runs per arm)`,
    ``,
    `| Arm | Mean calls | vs \`tx\` | Mean tool calls (errors) | First-pass T1 ok | Mean nudge calls | Mean tokens | Mean cost | Mean wall clock | Human edits preserved | Checks passed |`,
    `|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|`,
  ];

  const byArm = new Map<Arm, RunResult[]>();
  for (const a of ARMS) byArm.set(a, results.filter((r) => r.arm === a));
  const avg = (xs: number[]) => (xs.length ? xs.reduce((a, b) => a + b, 0) / xs.length : 0);
  const txMeanCalls = avg((byArm.get("tx") ?? []).map((r) => r.turns.reduce((s, t) => s + t.calls, 0)));

  for (const a of ARMS) {
    const rs = byArm.get(a) ?? [];
    const calls = avg(rs.map((r) => r.turns.reduce((s, t) => s + t.calls, 0)));
    const tools = avg(rs.map((r) => r.turns.reduce((s, t) => s + t.toolCalls, 0)));
    const errs = avg(rs.map((r) => r.turns.reduce((s, t) => s + t.toolErrors, 0)));
    const fp = rs.filter((r) => r.turns[0]?.firstCommitOk).length;
    const nudges = avg(rs.map((r) => r.turns.reduce((s, t) => s + t.nudgeCalls, 0)));
    const toks = avg(rs.map((r) => r.turns.reduce((s, t) => s + t.input + t.cacheWrite + t.cacheRead + t.output, 0)));
    const cost = avg(rs.map((r) => r.turns.reduce((s, t) => s + t.costUsd, 0)));
    const wall = avg(rs.map((r) => r.turns.reduce((s, t) => s + t.ms, 0))) / 1000;
    const humanChecks = rs.flatMap((r) => r.checks.filter((c) => c.name.startsWith("human:")));
    const humanPass = humanChecks.filter((c) => c.pass).length;
    const allChecks = rs.flatMap((r) => r.checks);
    const allPass = allChecks.filter((c) => c.pass).length;
    const deltaPct = txMeanCalls > 0 ? `${(((calls - txMeanCalls) / txMeanCalls) * 100).toFixed(1)}%` : "—";
    lines.push(
      `| **${a}** | ${calls.toFixed(1)} | ${a === "tx" ? "baseline" : deltaPct} | ${tools.toFixed(1)} (${errs.toFixed(1)}) | ${fp}/${rs.length} | ${nudges.toFixed(1)} | ${(toks / 1e6).toFixed(2)}M | $${cost.toFixed(2)} | ${Math.round(wall)}s | ${humanPass}/${humanChecks.length} | ${allPass}/${allChecks.length} |`,
    );
  }

  lines.push(``, `## Per-Run Details`, ``, `| Task | Rep | Arm | Calls (T1+T2) | Tools (err) | Cost | Wall | Human edits | Checks |`);
  lines.push(`|---|---:|---|---:|---:|---:|---:|---:|---:|`);
  for (const r of results) {
    const calls = r.turns.map((t) => t.calls).join("+");
    const tools = r.turns.reduce((s, t) => s + t.toolCalls, 0);
    const errs = r.turns.reduce((s, t) => s + t.toolErrors, 0);
    const cost = r.turns.reduce((s, t) => s + t.costUsd, 0);
    const wall = Math.round(r.turns.reduce((s, t) => s + t.ms, 0) / 1000);
    const hc = r.checks.filter((c) => c.name.startsWith("human:"));
    lines.push(`| ${r.task} | ${r.rep} | ${r.arm} | ${calls} | ${tools} (${errs}) | $${cost.toFixed(2)} | ${wall}s | ${hc.filter((c) => c.pass).length}/${hc.length} | ${r.checks.filter((c) => c.pass).length}/${r.checks.length} |`);
  }
  const totalCost = results.reduce((s, r) => s + r.turns.reduce((a, t) => a + t.costUsd, 0), 0);
  lines.push(``, `**Total spend:** $${totalCost.toFixed(2)}`);
  return lines.join("\n") + "\n";
}

async function main() {
  mkdirSync(OUT, { recursive: true });
  console.log(`BL-22 E3 output: ${OUT}`);
  const allResults: RunResult[] = [];
  let waveIdx = 0;
  for (const task of TASKS) {
    for (let rep = 1; rep <= REPS; rep++) {
      waveIdx++;
      console.log(`\n=== Wave ${waveIdx}: ${task} rep ${rep}/${REPS} (${ARMS.join(" | ")} in parallel) ===`);
      const wave = await Promise.all(
        ARMS.map(async (arm, idx) => {
          const existingPath = join(OUT, `${task}-rep${rep}`, `arm-${arm}`, "result.json");
          if (existsSync(existingPath)) {
            console.log(`[${task} rep${rep} ${arm}] Reusing completed result.json`);
            return JSON.parse(readFileSync(existingPath, "utf8")) as RunResult;
          }
          return runSingleArm(task, rep, arm, 5210 + waveIdx * 10 + idx);
        }),
      );
      allResults.push(...wave);
      writeFileSync(join(OUT, "results.json"), JSON.stringify(allResults, null, 2));
      writeFileSync(join(OUT, "report.md"), renderReport(allResults));
    }
  }
  console.log(`\n=== BL-22 E3 COMPLETE ===`);
  console.log(renderReport(allResults));
  process.exit(0);
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
