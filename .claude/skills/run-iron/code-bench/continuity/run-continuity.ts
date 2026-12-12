#!/usr/bin/env bun
/**
 * Continuity benchmark: a fresh agent inherits an unfamiliar document (seed.ts) and works
 * on it with a person for 20 turns (script.ts), the person editing between turns
 * (human-edits.ts). After every turn: what it cost, whether it did what was asked, whether
 * everything the author and the person made is still there (ledger.ts), and whether its own
 * earlier work survived. See README.md.
 *
 *   # Free: the harness alone (seed, the person's edits, every check), no agent.
 *   bun .claude/skills/run-iron/code-bench/continuity/run-continuity.ts
 *
 *   # Paid (Claude CLI; check in with the user first): one arm, all 20 turns.
 *   bun .claude/skills/run-iron/code-bench/continuity/run-continuity.ts --agent claude --paid \
 *     --arm vfs-tx --model claude-opus-5-5 --effort high
 *
 * Options: --arm vfs-tx|vfs-svelte (the MCP tools of vfs/mcp-vfs.ts), --turns 1-20,
 * --sessions resume|fresh (fresh: a new agent every turn, the no-memory ablation),
 * --doc <file.iron.json> (seed from a saved document instead; no author ledger),
 * --resume <outDir> (continue an interrupted run after its last finished turn),
 * --out, --url, --port, --max-turns (agent steps per turn).
 */
import { createHash } from "node:crypto";
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { PageHost } from "../page-host";
import { systemPromptForVfs } from "../vfs/prompts";
import type { VfsMode } from "../vfs/vfs-tools";
import { checksJs, judgeAnswer } from "./checks";
import { HUMAN_EDITS, code } from "./human-edits";
import { active, judge, probeJs, type Entry, type Observation } from "./ledger";
import { emptyMetrics, parseStream, type TurnMetrics, type TurnRecord } from "./metrics";
import { renderReport, type RunState } from "./report";
import { TURNS, phaseOf, type Check } from "./script";
import { ORACLE } from "./oracle";
import { PRE_HISTORY_JS, SEED_JS } from "./seed";

const ROOT = resolve(import.meta.dir, "../../../../..");
const argv = process.argv;
const arg = (key: string, d = "") => { const i = argv.indexOf(key); return i > 0 ? argv[i + 1] : d; };
const flag = (key: string) => argv.includes(key);

const AGENT = arg("--agent", "none") as "claude" | "none" | "oracle";
const ARM = arg("--arm", "vfs-tx") as VfsMode;
const MODEL = arg("--model", "claude-opus-5-5");
const EFFORT = arg("--effort", "high");
const SESSIONS = arg("--sessions", "resume") as "resume" | "fresh";
const [FIRST, LAST] = arg("--turns", `1-${TURNS.length}`).split("-").map(Number);
const URL = arg("--url", "http://localhost:5173/Ironfell/?gfx=webgl2&new=empty&showcase=0");
const PORT = Number(arg("--port", "5361"));
const MAX_TURNS = Number(arg("--max-turns", "40"));
const DOC = arg("--doc");
const RESUME = arg("--resume");
const STAMP = new Date().toISOString().replace(/[:.]/g, "-").slice(0, 19);
const OUT = resolve(ROOT, RESUME || arg("--out", `.agents/bench/continuity-${AGENT === "claude" ? ARM : AGENT}-${STAMP}`));
const MCP = resolve(import.meta.dir, "../vfs/mcp-vfs.ts");

if (!["vfs-tx", "vfs-svelte"].includes(ARM)) throw new Error(`--arm ${ARM}: use vfs-tx or vfs-svelte`);
if (!["resume", "fresh"].includes(SESSIONS)) throw new Error(`--sessions ${SESSIONS}: use resume or fresh`);
if (AGENT === "claude" && !flag("--paid")) {
  console.error(`--agent claude spends money: ${LAST - FIRST + 1} turns of ${MODEL} at ${EFFORT} effort, about $1–3.5 a turn ` +
    `(2-turn VFS runs, 2026-12-10), so roughly $25–70 for all 20. Check in with the user, then add --paid.`);
  process.exit(2);
}
if (!["claude", "none", "oracle"].includes(AGENT)) throw new Error(`--agent ${AGENT}: use claude, none or oracle`);

const json = JSON.stringify;
const sha = (s: string) => createHash("sha1").update(s).digest("hex");
const save = (h: PageHost) => h.eval(`return await window.__iron.save()`) as Promise<string>;
const markBaseline = (h: PageHost) => h.eval(`return await window.__iron.code.mark()`);

function claudeEnv(): NodeJS.ProcessEnv {
  const env = { ...process.env };
  delete env.CLAUDECODE;
  delete env.CLAUDE_CODE_ENTRYPOINT;
  return env;
}

/** One agent turn through the Claude CLI and the arm's MCP tools (as run-vfs.ts does). */
async function agentTurn(n: number, prompt: string, sessionId?: string): Promise<TurnMetrics> {
  const mcpConfig = resolve(OUT, `mcp-turn-${n}.json`);
  writeFileSync(mcpConfig, json({ mcpServers: { iron: { command: "bun", args: ["run", MCP, "--mode", ARM, "--host", `http://localhost:${PORT}`, "--log", resolve(OUT, `turn-${n}-tools.jsonl`)] } } }, null, 2));
  const args = ["-p", prompt, "--output-format", "stream-json", "--verbose", "--model", MODEL, "--effort", EFFORT,
    "--mcp-config", mcpConfig, "--strict-mcp-config", "--permission-mode", "bypassPermissions", "--tools", "", "--max-turns", String(MAX_TURNS)];
  if (sessionId && SESSIONS === "resume") args.push("--resume", sessionId);
  else args.push("--system-prompt", systemPromptForVfs(ARM));
  const started = Date.now();
  const child = spawn("claude", args, { cwd: OUT, env: claudeEnv(), stdio: ["ignore", "pipe", "pipe"] });
  let out = "", err = "";
  child.stdout.on("data", (d) => { out += d.toString(); });
  child.stderr.on("data", (d) => { err += d.toString(); });
  const exit = await new Promise<number>((r) => child.on("close", (c) => r(c ?? 1)));
  writeFileSync(resolve(OUT, `turn-${n}-stream.jsonl`), out + (err ? `\n/* STDERR */\n${err}` : ""));
  return parseStream(out, exit, err, Date.now() - started);
}

async function openPage(): Promise<PageHost> {
  const host = await PageHost.launch({ size: "2240x1100@1" });
  host.serve(PORT);
  await host.goto(URL, "window.__iron && window.__iron.code");
  for (let i = 0; i < 60; i++) {
    const ok = await host.eval(`return (await window.__iron.view({ fidelity: "summary" })).includes("composition")`).catch(() => false);
    if (ok) break;
    await Bun.sleep(200);
  }
  await host.ironStudy();
  return host;
}

/** Load a saved document and show main, as a person opening the file. */
async function openDoc(h: PageHost, text: string) {
  await h.eval(`await window.__iron.load(${json(text)}); return true`);
  await Bun.sleep(500);
  await h.eval(`const i = await window.__iron.code.index(); const m = i.compositions.find((c) => c.name === 'main'); if (m) await window.__iron.focus?.(m.id); return true`).catch(() => {});
  await Bun.sleep(300);
}

async function shot(h: PageHost, name: string) {
  await h.mouse([{ t: "key", key: "Escape" }, { t: "move", x: 1, y: 1 }, { t: "wait", ms: 150 }]);
  await h.shot(resolve(OUT, name));
}

async function seed(h: PageHost, st: RunState) {
  if (DOC) {
    await openDoc(h, readFileSync(resolve(ROOT, DOC), "utf8"));
    st.seed = `saved document ${DOC} (no author ledger: only the person's edits are checked)`;
  } else {
    const a = await code(h, SEED_JS);
    const b = await code(h, PRE_HISTORY_JS);
    st.ledger.push(...(a.ledger as Entry[]), ...(b.ledger as Entry[]));
    st.memo.seedIds = a.ids;
    // Reopen from the file, so the agent inherits a document, not the author's undo history.
    await openDoc(h, await save(h));
    st.seed = "seed.ts (PDN decoupling study, rev B) and its pre-history, reopened from its saved file";
  }
  await markBaseline(h);
  writeFileSync(resolve(OUT, "turn-0.iron.json"), await save(h));
  await shot(h, "turn-0.png");
  const r = await h.eval(checksJs([], st.memo)) as { readings: { worst?: number } };
  st.memo["worst@0"] = r.readings.worst;
}

async function probe(h: PageHost, entries: Entry[]): Promise<Record<string, Observation>> {
  return entries.length ? (await h.eval(`const iron = window.__iron.code;\n${probeJs(entries)}`)) as Record<string, Observation> : {};
}

async function main() {
  mkdirSync(OUT, { recursive: true });
  const statePath = resolve(OUT, "state.json");
  let st: RunState;
  let from = FIRST;
  const host = await openPage();
  try {
    if (RESUME && existsSync(statePath)) {
      st = JSON.parse(readFileSync(statePath, "utf8")) as RunState;
      const lastDone = st.turns.at(-1)?.n ?? 0;
      from = lastDone + 1;
      await openDoc(host, readFileSync(resolve(OUT, `turn-${lastDone}.iron.json`), "utf8"));
      await markBaseline(host);
      st.notes.push(`resumed after turn ${lastDone} from turn-${lastDone}.iron.json (undo history and the person's earlier marks' tracking start fresh)`);
    } else {
      st = { version: 1, arm: ARM, agent: AGENT, model: MODEL, effort: EFFORT, sessions: SESSIONS, started: STAMP, seed: "", ledger: [], memo: {}, turns: [], notes: [] };
      if (FIRST !== 1) st.notes.push(`started at turn ${FIRST}: earlier turns' work is absent, so their sticky checks and human edits that build on them will skip`);
      await seed(host, st);
    }
    console.log(`[continuity] ${AGENT === "claude" ? `${ARM} ${MODEL}/${EFFORT}` : `dry run (${AGENT})`}: turns ${from}–${LAST}, out ${OUT}`);

    for (const turn of TURNS.filter((t) => t.n >= from && t.n <= LAST)) {
      const n = turn.n;
      const human: TurnRecord["human"] = [];
      for (const edit of HUMAN_EDITS.filter((e) => e.before === n)) {
        const r = await edit.run(host, n, st.memo).catch((e) => ({ did: [], skipped: [], failed: [e instanceof Error ? e.message : String(e)], ledger: [] as Entry[], memo: {} }));
        st.ledger.push(...r.ledger);
        Object.assign(st.memo, r.memo ?? {});
        const failed = r.failed ?? [];
        human.push({ id: edit.id, did: r.did, skipped: r.skipped, ...(failed.length ? { failed } : {}) });
        console.log(`  [person before ${n}] ${[...r.did, ...r.skipped.map((s) => "skipped: " + s), ...failed.map((f) => "FAILED: " + f)].join("; ") || "nothing"}`);
      }
      if (human.length) await shot(host, `human-${n}.png`);

      const before = sha(await save(host));
      const metrics = AGENT === "claude" ? await agentTurn(n, turn.prompt, st.sessionId) : emptyMetrics();
      if (AGENT === "oracle" && ORACLE[n]) {
        const r = await code(host, ORACLE[n]).catch((e) => ({ ok: false, errors: [String(e?.message ?? e)] }));
        if (r?.ok === false) { metrics.ok = false; metrics.error = JSON.stringify(r.errors).slice(0, 300); }
      }
      if (metrics.sessionId) st.sessionId = metrics.sessionId;
      await markBaseline(host);
      await shot(host, `turn-${n}.png`);
      const saved = await save(host);
      writeFileSync(resolve(OUT, `turn-${n}.iron.json`), saved);
      const changedDoc = sha(saved) !== before;

      // This turn's checks, then every earlier sticky one (the agent's own work, re-checked).
      const own = turn.checks.map((c) => ({ c, from: n }));
      const sticky = TURNS.filter((t) => t.n < n && t.n >= FIRST).flatMap((t) => t.checks.filter((c) => c.how === "page" && c.sticky).map((c) => ({ c, from: t.n })));
      const all: { c: Check; from: number }[] = [...own, ...sticky];
      const page = await host.eval(checksJs(all.map((x) => x.c), st.memo)) as { results: Record<string, { pass: boolean | null; detail: string }>; readings: { worst?: number } };
      st.memo[`worst@${n}`] = page.readings.worst;
      const checks: TurnRecord["checks"] = {};
      for (const { c, from: f } of all) {
        if (c.how === "page") checks[c.id] = { ...(page.results[c.id] ?? { pass: false, detail: "not run" }), sticky: !!c.sticky, from: f };
        else if (c.how === "answer") checks[c.id] = AGENT !== "claude" ? { pass: null, detail: "no agent reply", from: f } : { ...judgeAnswer(c, metrics.reply), from: f };
        else checks[c.id] = { pass: !changedDoc, detail: changedDoc ? "the document changed" : "unchanged", from: f };
      }

      const entries = st.ledger.filter((e) => active(e, n));
      const obs = await probe(host, entries);
      const preservation = entries.map((e) => judge(e, obs[e.id]));

      const rec: TurnRecord = { n, phase: phaseOf(n).id, metrics, human, checks, preservation, changedDoc };
      st.turns.push(rec);
      writeFileSync(statePath, json(st, null, 1));
      writeFileSync(resolve(OUT, "report.md"), renderReport(st));
      const broke = preservation.filter((p) => !p.pass).map((p) => p.id);
      const ownLine = Object.entries(checks).filter(([, c]) => c.from === n).map(([id, c]) => `${c.pass === null ? "–" : c.pass ? "✓" : "✗"}${id}`).join(" ");
      console.log(`[turn ${n} ${rec.phase}] $${metrics.costUsd.toFixed(2)} calls ${metrics.toolCalls} changed ${changedDoc} | ${ownLine} | ledger ${preservation.length - broke.length}/${preservation.length}${broke.length ? " broke " + broke.join(", ") : ""}`);
      if (!metrics.ok) console.log(`  agent error: ${metrics.error}`);
    }
    console.log(`\n${renderReport(st)}`);
    console.log(`[continuity] report: ${resolve(OUT, "report.md")}`);
  } finally {
    await host.close().catch(() => {});
  }
  const failedEdits = st.turns.flatMap((t) => t.human.flatMap((h) => (h.failed ?? []).map((f) => `turn ${t.n} (${h.id}): ${f}`)));
  if (failedEdits.length) { console.error(`[continuity] FAIL: ${failedEdits.length} human edit(s) failed:\n  - ${failedEdits.join("\n  - ")}`); process.exit(1); }
  process.exit(0);
}

main().catch((e) => { console.error(e); process.exit(1); });
