/**
 * Head-to-head benchmark of Iron's code mode against standalone HTML/SVG/JS
 * (plans/specs/code-model-experiment.md §4). Both arms are the same agent CLI
 * (`claude -p`, same model and effort, a session resumed turn to turn); only
 * the tools and the system prompt differ:
 *
 *   Arm A  writes index.html in its own empty directory (Read/Write/Edit) and
 *          has `screenshot` (the page as a headless browser shows it).
 *   Arm B  has iron_run / iron_capture / iron_index / iron_library / iron_human_delta over
 *          an Iron page (`?new=empty`), and the code-mode prompt (code-prompt.ts).
 *
 * Between turns, automated human steps act on each arm's page with the real
 * pointer and keyboard (drag a slider, drag a via, Cmd+Z, draw X marks, click
 * a reset button) and record what happened. Everything lands in
 * .agents/bench/<stamp>/<task>/ with comparison.md at the end.
 *
 *   bun .claude/skills/run-iron/benchmark-code-model.ts --task task1 [--arms a,b] [--model claude-opus-5-5] [--effort high]
 *     [--steps 0-3]  run only these steps (the run's state file lets a later call continue: --resume <dir>)
 *
 * Needs Vite on :5173 (serve.sh start) for Arm B. Ports: 5198 (A), 5199 (B).
 */
import { mkdirSync, writeFileSync, readFileSync, existsSync, copyFileSync, appendFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { PageHost } from "./code-bench/page-host";
import { codePrompt } from "../../../src-ui/model/code-prompt";
import { TASKS as standardTasks, type Step } from "./code-bench/tasks";
import { CREATIVE_TASKS } from "./code-bench/creative/tasks";
import { creativeHumanStep } from "./code-bench/creative/human";
import { humanStep, type Check } from "./code-bench/human";

const arg = (k: string, d = "") => { const i = process.argv.indexOf(k); return i > 0 ? process.argv[i + 1] : d; };
const ROOT = resolve(import.meta.dir, "../../..");
const TASK = arg("--task", "task1");
const TASKS = { ...standardTasks, ...CREATIVE_TASKS };
if (!Object.hasOwn(TASKS, TASK)) throw new Error(`Unknown task: ${TASK}`);
const ARMS = arg("--arms", "a,b").split(",") as ("a" | "b")[];
const MODEL = arg("--model", "claude-opus-5-5");
const EFFORT = arg("--effort", "high");
const STAMP = arg("--resume") ? "" : new Date().toISOString().replace(/[:.]/g, "-").slice(0, 19);
const OUT = arg("--resume") ? resolve(arg("--resume")) : join(ROOT, ".agents/bench", STAMP, TASK);
const WORK = join("/tmp/iron-bench", OUT.split("/").slice(-2).join("-"));
const IRON_URL = process.env.IRON_URL ?? "http://localhost:5173/Ironfell/?gfx=webgl2&new=empty&showcase=0";
const TURN_MS = Number(process.env.TURN_MINUTES ?? 20) * 60_000;
const [first, last] = arg("--steps", `0-${TASKS[TASK].length - 1}`).split("-").map(Number);

export type TurnMetrics = {
  step: number; turn: number; prompt: string; ms: number; ok: boolean; error?: string;
  calls: number; toolCalls: number; toolErrors: number; tools: Record<string, number>;
  input: number; cacheWrite: number; cacheRead: number; output: number; thinking: number; costUsd: number;
  /** The CLI's total_cost_usd: the session's running total since a resumed session carries it (2026-12). */
  sessionCostUsd?: number;
  linesWritten: number; reply: string;
};
type ArmState = { session?: string; turns: TurnMetrics[]; checks: Check[]; notes: string[] };
type RunState = { task: string; model: string; effort: string; next: number; arms: Record<string, ArmState> };

const statePath = join(OUT, "state.json");
const state: RunState = existsSync(statePath) ? JSON.parse(readFileSync(statePath, "utf8")) : { task: TASK, model: MODEL, effort: EFFORT, next: 0, arms: Object.fromEntries(ARMS.map((a) => [a, { turns: [], checks: [], notes: [] }])) };
const save = () => writeFileSync(statePath, JSON.stringify(state, null, 1));

for (const a of ARMS) { mkdirSync(join(OUT, `arm-${a}`), { recursive: true }); mkdirSync(join(WORK, `arm-${a}`), { recursive: true }); }

const PREAMBLE = `You are working over several turns with a person (a hardware engineer) on an interactive engineering study. Between your turns the person uses what you built: they move sliders, drag things, press Cmd+Z, and may draw on it. Each message from them is a request; do it fully, then end your turn with a short note of what you did.`;
const SYSTEM = {
  a: `${PREAMBLE}

You build the study as ONE self-contained web page, index.html, in your working directory (HTML + SVG + JavaScript; CSS inline; you may load libraries from a CDN such as https://cdn.jsdelivr.net/npm/three@0.160.0/build/three.module.js). The person opens it in a desktop browser window of about 1600×1000 and reloads it after each of your turns. Use the Read, Write and Edit tools for the file. Use the screenshot tool to see the page as it renders (and its console errors); check your work visually before finishing a turn and fix what looks wrong.`,
  b: `${PREAMBLE}

${codePrompt()}

The person's window shows the composition named "main" at 1:1 in an area 1600×1000 px from its top left (the same window the HTML arm gets); keep the study inside it.`,
};

/** One agent turn through the CLI, resuming the arm's session. */
async function agentTurn(arm: "a" | "b", step: number, turn: number, prompt: string): Promise<TurnMetrics> {
  const s = state.arms[arm];
  const dir = join(WORK, `arm-${arm}`);
  const toolLog = join(OUT, `arm-${arm}`, "tool-calls.jsonl");
  const mcp = join(OUT, `arm-${arm}`, "mcp.json");
  const server = join(import.meta.dir, "code-bench/mcp-server.ts");
  writeFileSync(mcp, JSON.stringify({ mcpServers: { bench: { command: "bun", args: [server, "--mode", arm === "a" ? "html" : "iron", "--host", `http://localhost:${arm === "a" ? 5198 : 5199}`, "--dir", dir, "--log", toolLog] } } }, null, 1));
  const args = ["-p", prompt, "--model", MODEL, "--effort", EFFORT, "--output-format", "stream-json", "--verbose",
    "--system-prompt", SYSTEM[arm], "--tools", arm === "a" ? "Read,Write,Edit" : "", "--mcp-config", mcp, "--strict-mcp-config",
    "--permission-mode", "bypassPermissions", ...(s.session ? ["--resume", s.session] : [])];
  const started = Date.now();
  const proc = Bun.spawn(["claude", ...args], { cwd: dir, stdout: "pipe", stderr: "pipe" });
  const timer = setTimeout(() => proc.kill(), TURN_MS);
  // Stream: each tool call is printed as it happens, so a long turn is never silent.
  let raw = "", pending = "";
  const decoder = new TextDecoder();
  for await (const chunk of proc.stdout as unknown as AsyncIterable<Uint8Array>) {
    const text = decoder.decode(chunk, { stream: true });
    raw += text;
    pending += text;
    let nl: number;
    while ((nl = pending.indexOf("\n")) >= 0) {
      const line = pending.slice(0, nl);
      pending = pending.slice(nl + 1);
      try {
        const e = JSON.parse(line);
        if (e.type === "assistant") for (const c of e.message?.content ?? []) if (c.type === "tool_use") console.log(`    [${arm} t${turn} ${Math.round((Date.now() - started) / 1000)}s] ${String(c.name).replace(/^mcp__bench__/, "")}`);
      } catch { /* a partial line */ }
    }
  }
  const err = await new Response(proc.stderr).text();
  await proc.exited;
  clearTimeout(timer);
  writeFileSync(join(OUT, `arm-${arm}`, `turn-${turn}.jsonl`), raw);
  const m: TurnMetrics = { step, turn, prompt, ms: Date.now() - started, ok: false, calls: 0, toolCalls: 0, toolErrors: 0, tools: {}, input: 0, cacheWrite: 0, cacheRead: 0, output: 0, thinking: 0, costUsd: 0, linesWritten: 0, reply: "" };
  for (const line of raw.split("\n")) {
    if (!line.trim()) continue;
    let e: any;
    try { e = JSON.parse(line); } catch { continue; }
    if (e.type === "system" && e.session_id) s.session = e.session_id;
    if (e.type === "assistant") {
      for (const c of e.message?.content ?? []) {
        if (c.type === "tool_use") {
          m.toolCalls++;
          const name = String(c.name).replace(/^mcp__bench__/, "");
          m.tools[name] = (m.tools[name] ?? 0) + 1;
          m.linesWritten += linesOf(name, c.input);
        }
      }
    }
    if (e.type === "user") for (const c of e.message?.content ?? []) if (c.type === "tool_result" && c.is_error) m.toolErrors++;
    if (e.type === "result") {
      m.ok = !e.is_error;
      m.reply = e.result ?? "";
      m.calls = e.num_turns ?? 0;
      // total_cost_usd is the session's running total: this turn's cost is the change since the last turn.
      m.sessionCostUsd = e.total_cost_usd ?? 0;
      m.costUsd = Math.max(0, m.sessionCostUsd - (s.turns.at(-1)?.sessionCostUsd ?? 0));
      const u = e.usage ?? {};
      m.input = u.input_tokens ?? 0; m.cacheWrite = u.cache_creation_input_tokens ?? 0; m.cacheRead = u.cache_read_input_tokens ?? 0;
      m.output = u.output_tokens ?? 0; m.thinking = u.output_tokens_details?.thinking_tokens ?? 0;
      if (e.session_id) s.session = e.session_id;
      if (e.is_error) m.error = String(e.result ?? e.subtype);
    }
  }
  if (!m.ok && !m.error) m.error = (err || "no result").slice(-2000);
  return m;
}

/** Lines of code an agent wrote in a tool call: whole files and edits (A), scripts and model sources (B). */
function linesOf(tool: string, input: any): number {
  const n = (s: unknown) => (typeof s === "string" ? s.split("\n").length : 0);
  if (tool === "Write") return n(input?.content);
  if (tool === "Edit") return n(input?.new_string);
  if (tool === "iron_run") return n(input?.script);
  return 0;
}

let hosts: Partial<Record<"a" | "b", PageHost>> = {};
async function startHosts() {
  if (ARMS.includes("a")) {
    hosts.a = await PageHost.launch({ size: "1600x1000@1" });
    hosts.a.serve(5198);
  }
  if (ARMS.includes("b")) {
    hosts.b = await PageHost.launch({ size: "2240x1100@1" });
    hosts.b.serve(5199);
    await hosts.b.goto(IRON_URL, "window.__iron && window.__iron.code");
    for (let i = 0; i < 60; i++) {
      const ok = await hosts.b.eval(`(await __iron.view({fidelity:'summary'})).includes('composition')`).catch(() => false);
      if (ok) break;
      await Bun.sleep(1000);
    }
    await hosts.b.ironStudy();
    if (state.next > 0) {
      const snap = join(OUT, "arm-b", "latest.json");
      if (existsSync(snap)) await hosts.b.eval(`return await __iron.load(${JSON.stringify(readFileSync(snap, "utf8"))})`);
    }
  }
}

/** What each arm looks like after a turn: screenshots, the page or document saved. */
async function record(arm: "a" | "b", turn: number) {
  const dir = join(OUT, `arm-${arm}`);
  const h = hosts[arm]!;
  if (arm === "a") {
    const html = join(WORK, "arm-a", "index.html");
    if (existsSync(html)) copyFileSync(html, join(dir, `turn-${turn}.html`));
    await h.goto(`file://${html}`);
    await Bun.sleep(1200);
    await h.shot(join(dir, `turn-${turn}.png`));
  } else {
    await h.eval(`await __iron.code.mark()`);
    // Clear any stray canvas selection/focus outline left by a prior human step (BL-18).
    await h.mouse([{ t: "key", key: "Escape" }, { t: "move", x: 1, y: 1 }, { t: "wait", ms: 120 }]);
    await h.shot(join(dir, `turn-${turn}.png`)); // the viewer alone (PageHost.ironStudy)
    const saved = await h.eval(`return await __iron.save()`) as string;
    writeFileSync(join(dir, `turn-${turn}.json`), saved);
    writeFileSync(join(dir, "latest.json"), saved);
    writeFileSync(join(dir, `turn-${turn}-index.json`), JSON.stringify(await h.eval(`return await __iron.code.index()`), null, 1));
    const cap = await h.eval(`return (await __iron.code.capture('main')).data`).catch(() => null) as string | null;
    if (cap) writeFileSync(join(dir, `turn-${turn}-capture.png`), Buffer.from(cap, "base64"));
  }
}

async function main() {
  await startHosts();
  const steps = TASKS[TASK];
  let turn = state.arms[ARMS[0]].turns.length;
  for (let i = Math.max(first, state.next); i <= Math.min(last, steps.length - 1); i++) {
    const step: Step = steps[i];
    console.log(`step ${i}: ${step.kind}${step.kind === "prompt" ? ` turn ${turn + 1}` : ` ${step.id}`}`);
    if (step.kind === "prompt") {
      turn++;
      await Promise.all(ARMS.map(async (arm) => {
        const extra = state.arms[arm].notes.splice(0).join("\n");
        const prompt = extra ? `${step.text}\n\n${extra}` : step.text;
        const m = await agentTurn(arm, i, turn, prompt);
        state.arms[arm].turns.push(m);
        console.log(`  arm ${arm}: ${m.ok ? "ok" : "FAILED " + m.error?.slice(0, 200)} ${Math.round(m.ms / 1000)} s, ${m.calls} calls, ${m.toolCalls} tools (${m.toolErrors} errors), out ${m.output}, $${m.costUsd.toFixed(2)}`);
        await record(arm, turn);
      }));
      // An API failure (rate limit, overload) is the harness's fault, not the participant's:
      // grading a half-built page or resuming a cut-off session would both be unfair, so
      // stop and leave the case to be rerun from scratch in a fresh directory.
      const infra = ARMS.filter((arm) => /API Error/.test(state.arms[arm].turns.at(-1)?.error ?? ""));
      if (infra.length) {
        save();
        console.error(`ABORTED: API failure on arm ${infra.join(", ")} at turn ${turn}; rerun ${TASK} from scratch (no --resume of ${OUT})`);
        for (const h of Object.values(hosts)) await h?.close();
        process.exit(3);
      }
    } else {
      for (const arm of ARMS) {
        const perform = Object.hasOwn(CREATIVE_TASKS, TASK) ? creativeHumanStep : humanStep;
        const checks = await perform(step.id, arm, hosts[arm]!, join(OUT, `arm-${arm}`), state.arms[arm]);
        state.arms[arm].checks.push(...checks);
        for (const c of checks) console.log(`  arm ${arm} ${c.pass ? "PASS" : c.pass === null ? "N/A " : "FAIL"} ${c.name}: ${c.detail}`);
        if (arm === "b") writeFileSync(join(OUT, "arm-b", "latest.json"), await hosts.b!.eval(`return await __iron.save()`) as string);
      }
    }
    state.next = i + 1;
    save();
  }
  const { report } = await import("./code-bench/report");
  writeFileSync(join(OUT, "comparison.md"), report(state, OUT));
  console.log(`report: ${join(OUT, "comparison.md")}`);
  for (const h of Object.values(hosts)) await h?.close();
  process.exit(0);
}

main().catch(async (e) => {
  console.error(e);
  save();
  for (const h of Object.values(hosts)) await h?.close().catch(() => {});
  process.exit(1);
});
