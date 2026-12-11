#!/usr/bin/env bun
/**
 * Fair Virtual-FS Benchmark Runner: `vfs-svelte` (`.iron.svelte` + `models/*.ts`) vs `vfs-tx` (`tx.*` + `models/*.ts`).
 *
 * Measures BOTH:
 *   1. Efficiency & quality: calls, tool errors, tokens, cost, wall clock, human-edit preservation, functional checks, real layout report, big-write KB.
 *   2. Compositionality: user component definitions created, std:* library parts used, layout containers vs absolute placements, CodeModel LOC vs scene nodes, and tool-mix breakdown.
 *
 * Usage:
 *   bun run .claude/skills/run-iron/code-bench/vfs/run-vfs.ts \
 *     --arms vfs-svelte,vfs-tx --tasks task1,task5 --reps 1 --model claude-opus-5-5 --effort high
 */
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { spawn } from "node:child_process";
import { PageHost } from "../page-host";
import { TASKS } from "../tasks";
import { systemPromptForVfs } from "./prompts";
import type { VfsMode } from "./vfs-tools";

const arg = (k: string, d = "") => { const i = process.argv.indexOf(k); return i > 0 ? process.argv[i + 1] : d; };
type TaskId = "task1" | "task5";

const ARMS = arg("--arms", "vfs-svelte,vfs-tx").split(",") as VfsMode[];
const TASKS_ARG = arg("--tasks", "task1,task5").split(",") as TaskId[];
const REPS = Number(arg("--reps", "1"));
const MODEL = arg("--model", "claude-opus-5-5");
const EFFORT = arg("--effort", "high");
const BASE_URL = arg("--url", "http://localhost:5173/Ironfell/?gfx=webgl2&new=empty&showcase=0");
const STAMP = new Date().toISOString().replace(/[:.]/g, "-").slice(0, 19);
const OUT_ROOT = resolve(arg("--out", `.agents/bench/vfs-${STAMP}`));
const MCP_SCRIPT = resolve(import.meta.dir, "mcp-vfs.ts");
const MAX_TURNS = Number(arg("--max-turns", "45"));

const BENCH_TASKS: Record<TaskId, { name: string; turns: [string, string] }> = {
  task1: {
    name: "BGA Fanout Clearance Study (2-turn abbreviated)",
    turns: [
      "Build an interactive 2D BGA fanout study for a 5-row staggered pad array (pitch = 1.30 mm, pad diameter = 0.50 mm, via diameter = 0.30 mm, via drill = 0.15 mm). Place ground vias and signal escape vias with routing traces to the bottom edge. Write an optimizer that automatically places each signal via's Y position to maximize minimum copper-to-copper clearance from adjacent pads and traces. Expose live controls for pitch (0.8–1.8 mm) and via diameter (0.20–0.45 mm), display the global minimum clearance in mm (colored red under 0.10 mm), add a compact clearance-vs-Y plot, and let me drag any signal via vertically with a snap-to-optimal detent.",
      "Check what I changed since your last turn (using iron_human_delta and reading the document), and preserve all of my manual edits (any panel I moved, any part I restyled, any drawn item I deleted, and my slider setting). Add a clean per-row clearance readout table beside the diagram showing row index, signal via Y, and minimum clearance, and add a 'Reset Overrides' button that clears all manual via drags back to optimal.",
    ],
  },
  task5: {
    name: "Three-Stage RC Filter Cascade & Open Plot (2-turn abbreviated)",
    turns: [
      "Build a reusable RC low-pass filter stage component ('Stage'): inputs R (kΩ, default 10) and C (nF, default 10); it computes its own ABCD (two-port) matrix and its unloaded frequency response from 10 Hz to 1 MHz. Then build a reusable 'Cascade' component made of three Stage instances (named s1, s2, s3) in series whose overall response is computed from its stages' computed ABCD outputs (including loading), not recomputed from R and C directly. Place one Cascade ('Cascade A') with sliders for R (1–100 kΩ, default 10) and C (0.1–100 nF, default 10), a log-frequency Bode magnitude plot using open plot children (PlotLine / std:plot_line, a -3 dB reference axis, and a legend), and a readout of the cascade's -3 dB frequency.",
      "Check what I changed since your last turn (using iron_human_delta and reading the document), and preserve all of my manual edits (any panel I moved, any series/plot I restyled, and my slider setting). Place a second Cascade ('Cascade B') beside the first with its own R and C sliders, override ONLY stage s2's capacitor to 4.7 nF on Cascade B (its other stages still follow its sliders), add Cascade B's curve plus a translucent fill-between band (PlotArea / std:plot_area) between Cascade A and Cascade B on the Bode plot, and show a readout of the difference between the two cascades' -3 dB frequencies.",
    ],
  },
};

interface TurnMetrics {
  turn: number;
  ok: boolean;
  error?: string;
  numTurns: number;
  toolCalls: number;
  toolErrors: number;
  writeCalls: number;
  editCalls: number;
  patchCalls: number;
  runCalls: number;
  bigWriteCount: number;
  bigWriteKb: number;
  inputTokens: number;
  outputTokens: number;
  cacheReadTokens: number;
  cacheCreateTokens: number;
  costUsd: number;
  durationMs: number;
  firstPassOk: boolean;
}

interface CompositionalityMetrics {
  userDefs: string[];
  stdPartsCount: number;
  stdPartKinds: string[];
  layoutContainers: number;
  absoluteTopLevel: number;
  codeModelCount: number;
  codeModelLoc: number;
  totalSceneNodes: number;
}

interface RunResult {
  task: TaskId;
  rep: number;
  arm: VfsMode;
  model: string;
  effort: string;
  turns: TurnMetrics[];
  checks: { name: string; pass: boolean; detail: string }[];
  layoutProblems: { overlaps: number; clips: number; pastEdge: number };
  compositionality: CompositionalityMetrics;
  humanEditsPreserved: number;
  humanEditsTotal: number;
  totalCalls: number;
  totalToolCalls: number;
  totalToolErrors: number;
  totalTokens: number;
  totalCostUsd: number;
  totalDurationMs: number;
}

function claudeEnv(): NodeJS.ProcessEnv {
  const env = { ...process.env };
  delete env.CLAUDECODE;
  delete env.CLAUDE_CODE_ENTRYPOINT;
  return env;
}

async function runTurn(
  arm: VfsMode,
  port: number,
  prompt: string,
  systemPrompt: string,
  turnDir: string,
  turnNum: number,
  sessionId?: string,
): Promise<{ metrics: TurnMetrics; sessionId?: string }> {
  const toolLog = resolve(turnDir, `turn-${turnNum}-tools.jsonl`);
  const streamLog = resolve(turnDir, `turn-${turnNum}-stream.jsonl`);
  const mcpConfig = resolve(turnDir, `mcp-turn-${turnNum}.json`);
  writeFileSync(mcpConfig, JSON.stringify({
    mcpServers: {
      iron: {
        command: "bun",
        args: ["run", MCP_SCRIPT, "--mode", arm, "--host", `http://localhost:${port}`, "--log", toolLog],
      },
    },
  }, null, 2));

  const cliArgs = [
    "-p", prompt,
    "--output-format", "stream-json",
    "--verbose",
    "--model", MODEL,
    "--effort", EFFORT,
    "--mcp-config", mcpConfig,
    "--strict-mcp-config",
    "--permission-mode", "bypassPermissions",
    "--tools", "",
    "--max-turns", String(MAX_TURNS),
  ];
  if (sessionId) cliArgs.push("--resume", sessionId);
  else cliArgs.push("--system-prompt", systemPrompt);

  const started = Date.now();
  const child = spawn("claude", cliArgs, { cwd: turnDir, env: claudeEnv(), stdio: ["ignore", "pipe", "pipe"] });
  let rawOut = "", rawErr = "";
  child.stdout.on("data", (d) => { rawOut += d.toString(); });
  child.stderr.on("data", (d) => { rawErr += d.toString(); });
  const exitCode = await new Promise<number>((res) => child.on("close", (c) => res(c ?? 1)));
  writeFileSync(streamLog, rawOut + (rawErr ? `\n/* STDERR */\n${rawErr}` : ""));

  let finalSession = sessionId;
  let resultObj: any = null;
  let toolCalls = 0, toolErrors = 0;
  let writeCalls = 0, editCalls = 0, patchCalls = 0, runCalls = 0;
  let bigWriteCount = 0, bigWriteChars = 0;
  let firstWriteSeen = false, firstPassOk = false;
  const pendingWrites = new Set<string>();

  for (const line of rawOut.split("\n")) {
    if (!line.trim()) continue;
    let ev: any;
    try { ev = JSON.parse(line); } catch { continue; }
    if (ev.session_id) finalSession = ev.session_id;
    if (ev.type === "assistant" && Array.isArray(ev.message?.content)) {
      for (const blk of ev.message.content) {
        if (blk.type === "tool_use") {
          toolCalls++;
          const nm = String(blk.name ?? "").replace(/^mcp__iron__/, "");
          const inp = blk.input ?? {};
          const payload = String(inp.script ?? inp.content ?? inp.newString ?? "");
          if (nm === "iron_write") writeCalls++;
          else if (nm === "iron_edit") editCalls++;
          else if (nm === "iron_patch") patchCalls++;
          else if (nm === "iron_run") runCalls++;
          if ((nm === "iron_write" || nm === "iron_edit" || nm === "iron_run") && payload.length > 4000) {
            bigWriteCount++;
            bigWriteChars += payload.length;
          }
          if ((nm === "iron_write" || nm === "iron_edit" || nm === "iron_run") && !firstWriteSeen) {
            firstWriteSeen = true;
            pendingWrites.add(blk.id);
          }
        }
      }
    }
    if (ev.type === "user" && Array.isArray(ev.message?.content)) {
      for (const blk of ev.message.content) {
        if (blk.type === "tool_result") {
          const isErr = Boolean(blk.is_error);
          if (isErr) toolErrors++;
          if (pendingWrites.has(blk.tool_use_id)) {
            firstPassOk = !isErr;
            pendingWrites.delete(blk.tool_use_id);
          }
        }
      }
    }
    if (ev.type === "result") resultObj = ev;
  }

  const usage = resultObj?.usage ?? {};
  return {
    sessionId: finalSession,
    metrics: {
      turn: turnNum,
      ok: exitCode === 0 && !resultObj?.is_error,
      error: resultObj?.is_error ? String(resultObj.result ?? rawErr.slice(0, 300)) : exitCode !== 0 ? rawErr.slice(0, 300) : undefined,
      numTurns: resultObj?.num_turns ?? 0,
      toolCalls,
      toolErrors,
      writeCalls,
      editCalls,
      patchCalls,
      runCalls,
      bigWriteCount,
      bigWriteKb: Math.round(bigWriteChars / 1024),
      inputTokens: usage.input_tokens ?? 0,
      outputTokens: usage.output_tokens ?? 0,
      cacheReadTokens: usage.cache_read_input_tokens ?? 0,
      cacheCreateTokens: usage.cache_creation_input_tokens ?? 0,
      costUsd: resultObj?.total_cost_usd ?? 0,
      durationMs: Date.now() - started,
      firstPassOk,
    },
  };
}

interface HumanEditRecord {
  movedId?: string;
  restyledId?: string;
  restyledProp?: string;
  restyledVal?: unknown;
  deletedGroupId?: string;
  deletedKey?: string;
  sliderId?: string;
  sliderVal?: number;
}

async function applyHumanEdits(host: PageHost, task: TaskId): Promise<HumanEditRecord> {
  const rec = (await host.eval(`return await __iron.code.run(${JSON.stringify(`
    const idx = await iron.index();
    const page = idx.compositions.find((c) => c.name.toLowerCase() === "main")?.id ?? idx.compositions[0].id;
    const tx = await iron.tx();
    const rec = {};

    const readout = idx.placed.find((p) => p.def === "std:readout");
    if (readout) {
      tx.reparent(readout.id, page);
      tx.set(readout.id, { position: "absolute", x: 980, y: 560 });
      rec.movedId = readout.id;
    }

    const plot = idx.placed.find((p) => p.def === "std:plot");
    if (plot) {
      tx.set(plot.id, { title: "Human-Restyled Plot" });
      rec.restyledId = plot.id;
      rec.restyledProp = "title";
      rec.restyledVal = "Human-Restyled Plot";
    } else {
      const line = idx.placed.find((p) => p.def === "std:plot_line");
      if (line) {
        tx.set(line.id, { stroke: "#2b8a3e" });
        rec.restyledId = line.id;
        rec.restyledProp = "stroke";
        rec.restyledVal = "#2b8a3e";
      }
    }

    if (idx.sliders.length) {
      const sl = idx.sliders[0];
      const nextVal = ${JSON.stringify(task)} === "task1" ? 1.15 : 20;
      tx.setParam(sl.id, nextVal);
      rec.sliderId = sl.id;
      rec.sliderVal = nextVal;
    }

    if (${JSON.stringify(task)} === "task1") {
      const items = await iron.sceneItems();
      const victim = items.find((i) => !i.drag && i.type === "circle") ?? items.find((i) => !i.drag);
      if (victim) {
        tx.delete(victim.id);
        rec.deletedGroupId = victim.group;
        rec.deletedKey = victim.key;
      }
    }

    await tx.commit("human edits between turns");
    return rec;
  `)})`)) as any;
  return rec?.returned ?? {};
}

async function evaluateRun(host: PageHost, task: TaskId, human: HumanEditRecord) {
  const res = (await host.eval(`return await __iron.code.run(${JSON.stringify(`
    const idx = await iron.index();
    const mainComp = idx.compositions.find((c) => c.name.toLowerCase() === "main") ?? idx.compositions[0];
    const page = mainComp.id;
    const checks = [];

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
        : (Array.isArray(cur) ? Math.abs(cur[1] - 0.541) < 0.05 : cur === h.restyledVal);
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

    const badModels = idx.codeModels.filter((m) => m.status === "error");
    checks.push({ name: "code models error-free", pass: badModels.length === 0 && idx.codeModels.length > 0, detail: badModels.length ? badModels.map((m) => m.name + ":" + m.error).join("; ") : idx.codeModels.length + " ready" });

    const defs = await iron.find({ type: "definition" });
    const customDefs = defs.filter((d) => !String(d.leaves?.["import.source"]?.resolved ?? "").startsWith("std:"));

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
      checks.push({ name: "reusable Stage & Cascade defs", pass: customDefs.length >= 2, detail: customDefs.map((d) => d.name).join(", ") });
      const ovs = await iron.find({ type: "override" });
      checks.push({ name: "per-instance override on Cascade B", pass: ovs.length >= 1, detail: ovs.length + " override nodes" });
      const hasArea = idx.placed.some((p) => p.def === "std:plot_area");
      const hasLine = idx.placed.some((p) => p.def === "std:plot_line");
      checks.push({ name: "open plot band + lines", pass: hasArea && hasLine, detail: "area=" + hasArea + " line=" + hasLine });
      const hasReadout = idx.placed.filter((p) => p.def === "std:readout").length >= 2;
      checks.push({ name: "readouts (f3db + delta)", pass: hasReadout, detail: idx.placed.filter((p) => p.def === "std:readout").length + " readouts" });
    }

    // Real layout report (1 benign op so tx.commit actually invokes layoutReport()!)
    const txCheck = await iron.tx();
    txCheck.set(page, { name: mainComp.name });
    const lres = await txCheck.commit("eval layout check").catch(() => null);

    // Compositionality metrics
    const tree = await iron.tree(page, { depth: 4 });
    let layoutContainers = 0, absoluteTopLevel = 0;
    for (const n of tree.nodes) {
      const mode = n.leaves?.["layout.mode"]?.resolved;
      if (mode === "row" || mode === "column" || mode === "grid") layoutContainers++;
      if (n.parent === page && n.type !== "let" && n.type !== "code_model" && mode !== "row" && mode !== "column" && mode !== "grid") {
        const x = Number(n.leaves?.["transform2d.x"]?.resolved ?? 0);
        const y = Number(n.leaves?.["transform2d.y"]?.resolved ?? 0);
        if (x > 20 || y > 20) absoluteTopLevel++;
      }
    }
    let codeModelLoc = 0;
    for (const m of idx.codeModels) {
      const full = await iron.get(m.id).catch(() => null);
      const src = String(full?.source ?? full?.leaves?.["query.source"]?.resolved ?? "");
      codeModelLoc += src ? src.split("\\n").length : 0;
    }
    const stdParts = idx.placed.filter((p) => String(p.def).startsWith("std:"));
    const compositionality = {
      userDefs: customDefs.map((d) => d.name),
      stdPartsCount: stdParts.length,
      stdPartKinds: [...new Set(stdParts.map((p) => p.def))].sort(),
      layoutContainers,
      absoluteTopLevel,
      codeModelCount: idx.codeModels.length,
      codeModelLoc,
      totalSceneNodes: tree.total,
    };

    return { checks, layout: lres?.layout ?? {}, compositionality };
  `)})`)) as any;

  const pageReport = Object.values(res?.returned?.layout ?? {})[0] as any;
  const layoutProblems = {
    overlaps: pageReport?.overlapCount ?? 0,
    clips: pageReport?.clippedCount ?? 0,
    pastEdge: pageReport?.pastEdge?.length ?? 0,
  };
  return {
    checks: res?.returned?.checks ?? [],
    layoutProblems,
    compositionality: res?.returned?.compositionality ?? {
      userDefs: [], stdPartsCount: 0, stdPartKinds: [], layoutContainers: 0, absoluteTopLevel: 0, codeModelCount: 0, codeModelLoc: 0, totalSceneNodes: 0,
    },
  };
}

async function runSingleArm(task: TaskId, rep: number, arm: VfsMode, port: number): Promise<RunResult> {
  const dir = resolve(OUT_ROOT, `${task}-rep${rep}`, `arm-${arm}`);
  mkdirSync(dir, { recursive: true });
  const existingPath = resolve(dir, "result.json");
  if (existsSync(existingPath)) {
    const prev = JSON.parse(readFileSync(existingPath, "utf8")) as RunResult;
    if (prev.turns.every((t) => t.ok)) {
      console.log(`[VFS] ${task} rep${rep} ${arm}: resuming completed result (${prev.totalCalls} calls, $${prev.totalCostUsd.toFixed(2)})`);
      return prev;
    }
  }

  console.log(`[VFS] starting ${task} rep${rep} arm=${arm} on port ${port}...`);
  const host = await PageHost.launch({ size: "2240x1100@1" });
  host.serve(port);
  try {
    await host.goto(BASE_URL, "window.__iron && window.__iron.code");
    for (let i = 0; i < 60; i++) {
      const ok = await host.eval(`return (await window.__iron.view({ fidelity: "summary" })).includes("composition")`).catch(() => false);
      if (ok) break;
      await new Promise((r) => setTimeout(r, 200));
    }
    await host.ironStudy();
    const sys = systemPromptForVfs(arm);
    const t1 = await runTurn(arm, port, BENCH_TASKS[task].turns[0], sys, dir, 1);
    await host.eval(`await window.__iron.code.mark()`);
    await host.mouse([{ t: "key", key: "Escape" }, { t: "move", x: 1, y: 1 }, { t: "wait", ms: 120 }]);
    await host.shot(resolve(dir, "turn-1.png"));
    writeFileSync(resolve(dir, "turn-1.json"), (await host.eval(`return await window.__iron.save()`)) as string);

    const human = await applyHumanEdits(host, task);
    writeFileSync(resolve(dir, "human-edits.json"), JSON.stringify(human, null, 2));

    const t2 = await runTurn(arm, port, BENCH_TASKS[task].turns[1], sys, dir, 2, t1.sessionId);
    await host.mouse([{ t: "key", key: "Escape" }, { t: "move", x: 1, y: 1 }, { t: "wait", ms: 120 }]);
    await host.shot(resolve(dir, "turn-2.png"));

    const ev = await evaluateRun(host, task, human);
    const saved = (await host.eval(`return await __iron.save()`).catch(() => "")) as string;
    if (saved) writeFileSync(resolve(dir, "final.iron.json"), saved);

    const turns = [t1.metrics, t2.metrics];
    const humanChecks = ev.checks.filter((c: any) => c.name.startsWith("human:"));
    const result: RunResult = {
      task, rep, arm, model: MODEL, effort: EFFORT,
      turns,
      checks: ev.checks,
      layoutProblems: ev.layoutProblems,
      compositionality: ev.compositionality,
      humanEditsPreserved: humanChecks.filter((c: any) => c.pass).length,
      humanEditsTotal: humanChecks.length,
      totalCalls: turns.reduce((s, t) => s + t.numTurns, 0),
      totalToolCalls: turns.reduce((s, t) => s + t.toolCalls, 0),
      totalToolErrors: turns.reduce((s, t) => s + t.toolErrors, 0),
      totalTokens: turns.reduce((s, t) => s + t.inputTokens + t.outputTokens + t.cacheReadTokens + t.cacheCreateTokens, 0),
      totalCostUsd: turns.reduce((s, t) => s + t.costUsd, 0),
      totalDurationMs: turns.reduce((s, t) => s + t.durationMs, 0),
    };
    writeFileSync(existingPath, JSON.stringify(result, null, 2));
    console.log(
      `[VFS] DONE ${task} rep${rep} ${arm}: calls=${result.totalCalls} err=${result.totalToolErrors} cost=$${result.totalCostUsd.toFixed(2)} ` +
      `bigWrites=${turns.reduce((s, t) => s + t.bigWriteKb, 0)}KB defs=${ev.compositionality.userDefs.length} ` +
      `checks=${ev.checks.filter((c: any) => c.pass).length}/${ev.checks.length} layout=${JSON.stringify(ev.layoutProblems)}`,
    );
    return result;
  } finally {
    await host.close().catch(() => {});
  }
}

function renderReport(results: RunResult[]): string {
  const mean = (xs: number[]) => (xs.length ? xs.reduce((a, b) => a + b, 0) / xs.length : 0);
  const byArm = new Map<VfsMode, RunResult[]>();
  for (const r of results) {
    if (!byArm.has(r.arm)) byArm.set(r.arm, []);
    byArm.get(r.arm)!.push(r);
  }
  const txBase = mean((byArm.get("vfs-tx") ?? []).map((r) => r.totalCalls));

  const lines = [
    `# Fair Virtual-FS Comparison: \`vfs-svelte\` (\`.iron.svelte\`) vs \`vfs-tx\``,
    ``,
    `- **Model:** \`${MODEL}\` (\`${EFFORT}\` effort)`,
    `- **Arms:** ${ARMS.join(", ")} (both have identical \`models/*.ts\` VFS + \`iron_ls/read/edit/write/grep/inspect\`)`,
    `- **Tasks:** ${TASKS_ARG.join(", ")} (2 turns + human edits between turns), **n = ${REPS}**`,
    ``,
    `## Efficiency & Quality Summary`,
    ``,
    `| Arm | Mean calls | vs \`vfs-tx\` | Mean tools (err) | Big-write KB | Mean cost | Mean wall | Human edits | Checks | Layout (O/C/E) |`,
    `|---|---:|---:|---:|---:|---:|---:|---:|---:|---|`,
  ];
  for (const arm of ARMS) {
    const rs = byArm.get(arm) ?? [];
    if (!rs.length) continue;
    const mc = mean(rs.map((r) => r.totalCalls));
    const delta = arm === "vfs-tx" || !txBase ? "baseline" : `${(((mc - txBase) / txBase) * 100).toFixed(1)}%`;
    const mt = mean(rs.map((r) => r.totalToolCalls));
    const me = mean(rs.map((r) => r.totalToolErrors));
    const bk = mean(rs.map((r) => r.turns.reduce((s, t) => s + t.bigWriteKb, 0)));
    const cost = mean(rs.map((r) => r.totalCostUsd));
    const dur = mean(rs.map((r) => r.totalDurationMs / 1000));
    const hp = rs.reduce((s, r) => s + r.humanEditsPreserved, 0);
    const ht = rs.reduce((s, r) => s + r.humanEditsTotal, 0);
    const cp = rs.reduce((s, r) => s + r.checks.filter((c) => c.pass).length, 0);
    const ct = rs.reduce((s, r) => s + r.checks.length, 0);
    const lo = rs.reduce((s, r) => s + r.layoutProblems.overlaps, 0);
    const lc = rs.reduce((s, r) => s + r.layoutProblems.clips, 0);
    const le = rs.reduce((s, r) => s + r.layoutProblems.pastEdge, 0);
    lines.push(`| **${arm}** | ${mc.toFixed(1)} | ${delta} | ${mt.toFixed(1)} (${me.toFixed(1)}) | ${bk.toFixed(0)} KB | $${cost.toFixed(2)} | ${dur.toFixed(0)}s | ${hp}/${ht} | ${cp}/${ct} | ${lo}/${lc}/${le} |`);
  }

  lines.push(``, `## Compositionality & Tool-Mix Summary`, ``);
  lines.push(`| Task | Rep | Arm | User defs | std:* parts | Layout boxes | Abs top-level | CodeModels (LOC) | Tool mix (edit / write / patch / run) |`);
  lines.push(`|---|---:|---|---:|---:|---:|---:|---:|---|`);
  for (const r of results) {
    const c = r.compositionality;
    const ed = r.turns.reduce((s, t) => s + t.editCalls, 0);
    const wr = r.turns.reduce((s, t) => s + t.writeCalls, 0);
    const pa = r.turns.reduce((s, t) => s + t.patchCalls, 0);
    const rn = r.turns.reduce((s, t) => s + t.runCalls, 0);
    lines.push(`| ${r.task} | ${r.rep} | ${r.arm} | ${c.userDefs.length} (${c.userDefs.join(",") || "—"}) | ${c.stdPartsCount} | ${c.layoutContainers} | ${c.absoluteTopLevel} | ${c.codeModelCount} (${c.codeModelLoc} LOC) | ${ed} / ${wr} / ${pa} / ${rn} |`);
  }

  lines.push(``, `**Total spend:** $${results.reduce((s, r) => s + r.totalCostUsd, 0).toFixed(2)}`);
  return lines.join("\n");
}

async function main() {
  mkdirSync(OUT_ROOT, { recursive: true });
  const results: RunResult[] = [];
  let waveIdx = 0;
  for (const task of TASKS_ARG) {
    for (let rep = 1; rep <= REPS; rep++) {
      waveIdx++;
      const wave = await Promise.all(
        ARMS.map((arm, idx) => runSingleArm(task, rep, arm, 5310 + waveIdx * 10 + idx)),
      );
      results.push(...wave);
      writeFileSync(resolve(OUT_ROOT, "results.json"), JSON.stringify(results, null, 2));
      writeFileSync(resolve(OUT_ROOT, "report.md"), renderReport(results));
    }
  }
  console.log("\n" + renderReport(results));
  process.exit(0);
}

main().catch((e) => { console.error(e); process.exit(1); });
