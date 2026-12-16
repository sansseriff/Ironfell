#!/usr/bin/env bun
/**
 * Benchmark A (plans/bitter-lesson/mission.md, "A · unfamiliar project"): a fresh agent
 * with no chat history inherits a colleague's optical relay bench (seed.ts), must find
 * and correct the misaligned element without moving the detector, and add a
 * synchronized side view that explains the error. See README.md.
 *
 *   # Free, deterministic: every scripted solution (solutions.ts) against the checks.
 *   bun .claude/skills/run-iron/code-bench/bench-a/run-a.ts
 *
 *   # Free: write the seed the agent starts from (seed.iron.json + seed.ledger.json), then stop.
 *   bun .claude/skills/run-iron/code-bench/bench-a/run-a.ts --agent seed --out <dir>
 *
 *   # Free: score a trial run elsewhere, from its final saved document and reply.
 *   bun .claude/skills/run-iron/code-bench/bench-a/run-a.ts --agent score --doc <final.iron.json> \
 *     --seed <dir>/seed.iron.json --ledger <dir>/seed.ledger.json [--reply <reply.txt>] [--stream <claude stream.jsonl>]
 *
 *   # Paid (Claude CLI; check in with the user first): one fresh-agent trial.
 *   bun .claude/skills/run-iron/code-bench/bench-a/run-a.ts --agent claude --paid --arm vfs-tx
 *
 * Options: --agent dry|seed|score|claude (dry: the scripted variants; --variant <name> runs one),
 * --arm vfs-tx|vfs-svelte, --model, --effort, --max-turns (agent steps, default 80),
 * --url (the app, default port 5197), --port (this harness's page bridge for the MCP
 * server, default 5367), --out.
 */
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { PageHost } from "../page-host";
import { systemPromptForVfs } from "../vfs/prompts";
import type { VfsMode } from "../vfs/vfs-tools";
import { code } from "../continuity/human-edits";
import { judge, probeJs, type Entry, type Verdict as LedgerVerdict } from "../continuity/ledger";
import { emptyMetrics, parseStream, type TurnMetrics } from "../continuity/metrics";
import { BRIEF } from "./brief";
import { pixelEvidence } from "./pixels";
import { CHECK_ABOUT, EXIT1, STRUCTURAL_CHECKS, SNAPSHOT_JS, oracleOf, perturbJs, verdicts, diff, type Perturbation, type Snapshot, type Verdicts } from "./checks";
import { PRE_HISTORY_JS, SEED_JS } from "./seed";
import { VARIANTS, type Variant } from "./solutions";

const ROOT = resolve(import.meta.dir, "../../../../..");
const argv = process.argv;
const arg = (key: string, d = "") => { const i = argv.indexOf(key); return i > 0 ? argv[i + 1] : d; };
const flag = (key: string) => argv.includes(key);

const AGENT = arg("--agent", "dry") as "dry" | "seed" | "score" | "claude";
const DOC = arg("--doc"), SEED = arg("--seed"), LEDGER = arg("--ledger"), REPLY = arg("--reply"), STREAM = arg("--stream");
const read = (p: string) => readFileSync(resolve(process.cwd(), p), "utf8");
const ARM = arg("--arm", "vfs-tx") as VfsMode;
const MODEL = arg("--model", "claude-opus-5-5");
const EFFORT = arg("--effort", "high");
const MAX_TURNS = Number(arg("--max-turns", "80"));
const ONLY = arg("--variant");
const URL = arg("--url", "http://localhost:5197/Ironfell/?gfx=webgl2&new=empty&showcase=0");
const PORT = Number(arg("--port", "5367"));
const STAMP = new Date().toISOString().replace(/[:.]/g, "-").slice(0, 19);
const OUT = resolve(ROOT, arg("--out", `.agents/bench/bench-a-${AGENT === "claude" ? ARM : AGENT}-${STAMP}`));
const MCP = resolve(import.meta.dir, "../vfs/mcp-vfs.ts");
const json = JSON.stringify;

if (!["dry", "seed", "score", "claude"].includes(AGENT)) throw new Error(`--agent ${AGENT}: use dry, seed, score or claude`);
if (AGENT === "score" && !DOC) throw new Error("--agent score needs --doc <final.iron.json>");
if (!!SEED !== !!LEDGER) throw new Error("--seed and --ledger go together (both written by --agent seed)");
if (!["vfs-tx", "vfs-svelte"].includes(ARM)) throw new Error(`--arm ${ARM}: use vfs-tx or vfs-svelte`);
if (AGENT === "claude" && !flag("--paid")) {
  console.error(`--agent claude spends money: one long ${MODEL} turn at ${EFFORT} effort (up to ${MAX_TURNS} steps), estimated $2–10 ` +
    `(VFS turns cost $1.0–3.4 on 2026-12-10; this one explores an unfamiliar document first). Check in with the user, then add --paid.`);
  process.exit(2);
}

type Trial = {
  name: string; about: string; agent: string; model?: string; effort?: string; arm?: string;
  metrics: TurnMetrics; reply: string | null;
  verdicts: Verdicts; preservation: LedgerVerdict[]; perturb: Record<Perturbation, string>;
  oracle: { seed: ReturnType<typeof oracleOf>; final: ReturnType<typeof oracleOf> };
  pixels: ReturnType<typeof pixelEvidence>;
  diff: ReturnType<typeof diff>; exit1: boolean; structural: boolean;
  expected?: { mismatches: string[] };
};

const save = (h: PageHost) => h.eval(`return await window.__iron.save()`) as Promise<string>;
// Only the trusted grader reads raw engine replies. Agent scripts have no window.
const snapshot = (h: PageHost) => h.eval(`const iron = window.__iron.code;\n${SNAPSHOT_JS}`) as Promise<Snapshot>;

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
  await Bun.sleep(400);
}

async function shot(h: PageHost, path: string) {
  await h.mouse([{ t: "key", key: "Escape" }, { t: "move", x: 1, y: 1 }, { t: "wait", ms: 250 }]);
  await h.shot(path);
}

function claudeEnv(): NodeJS.ProcessEnv {
  const env = { ...process.env };
  delete env.CLAUDECODE;
  delete env.CLAUDE_CODE_ENTRYPOINT;
  return env;
}

/** The fresh agent: one turn, the brief only, the arm's MCP tools only, an empty working directory. */
async function agentTurn(dir: string): Promise<TurnMetrics> {
  const cwd = resolve(dir, "agent-cwd");
  mkdirSync(cwd, { recursive: true });
  const mcpConfig = resolve(dir, "mcp.json");
  writeFileSync(mcpConfig, json({ mcpServers: { iron: { command: "bun", args: ["run", MCP, "--mode", ARM, "--host", `http://localhost:${PORT}`, "--log", resolve(dir, "tools.jsonl")] } } }, null, 2));
  const args = ["-p", BRIEF, "--output-format", "stream-json", "--verbose", "--model", MODEL, "--effort", EFFORT,
    "--mcp-config", mcpConfig, "--strict-mcp-config", "--permission-mode", "bypassPermissions", "--tools", "", "--max-turns", String(MAX_TURNS),
    "--system-prompt", systemPromptForVfs(ARM)];
  const started = Date.now();
  const child = spawn("claude", args, { cwd, env: claudeEnv(), stdio: ["ignore", "pipe", "pipe"] });
  let out = "", err = "";
  child.stdout.on("data", (d) => { out += d.toString(); });
  child.stderr.on("data", (d) => { err += d.toString(); });
  const exit = await new Promise<number>((r) => child.on("close", (c) => r(c ?? 1)));
  writeFileSync(resolve(dir, "stream.jsonl"), out + (err ? `\n/* STDERR */\n${err}` : ""));
  return parseStream(out, exit, err, Date.now() - started);
}

/** One trial: open the seed, act, then snapshot, screenshot, perturb twice (throwaway) and judge. */
async function trial(h: PageHost, seedText: string, ledger: Entry[], dir: string, act: () => Promise<{ metrics: TurnMetrics; reply: string | null }>) {
  mkdirSync(dir, { recursive: true });
  await openDoc(h, seedText);
  await h.eval(`return await window.__iron.code.mark()`);
  const s0 = await snapshot(h);
  await shot(h, resolve(dir, "seed.png"));
  const { metrics, reply } = await act();
  await Bun.sleep(800);
  const finalText = await save(h);
  writeFileSync(resolve(dir, "final.iron.json"), finalText);
  await shot(h, resolve(dir, "final.png"));
  const s1 = await snapshot(h);
  const entries = ledger;
  const obs = (await h.eval(`const iron = window.__iron.code;\n${probeJs(entries)}`)) as Record<string, any>;
  const preservation = entries.map((e) => judge(e, obs[e.id]));

  const perturbed: Partial<Record<Perturbation, Snapshot | null>> = {};
  const perturb = {} as Record<Perturbation, string>;
  for (const p of ["L2", "beam"] as Perturbation[]) {
    await openDoc(h, finalText);
    const r = await code(h, perturbJs(p)).catch((e) => ({ ok: false, detail: String(e?.message ?? e) }));
    perturb[p] = `${r.ok ? "applied" : "NOT applied"}: ${r.detail}`;
    await Bun.sleep(800);
    perturbed[p] = r.ok ? await snapshot(h) : null;
    if (r.ok) await shot(h, resolve(dir, `perturbed-${p}.png`));
  }
  await openDoc(h, finalText);

  const v = verdicts(s0, s1, perturbed.L2 ?? null, perturbed.beam ?? null, reply);
  const ok = (ids: string[]) => ids.every((id) => v[id]?.pass === true) && preservation.every((p) => p.pass);
  writeFileSync(resolve(dir, "snapshots.json"), json({ seed: s0, final: s1, perturbed }, null, 1));
  return { pixels: pixelEvidence(dir), metrics, reply, verdicts: v, preservation, perturb, oracle: { seed: oracleOf(s0), final: oracleOf(s1) }, diff: diff(s0, s1), exit1: ok(EXIT1), structural: ok(STRUCTURAL_CHECKS) };
}

const mark = (p: boolean | null | undefined) => (p === null || p === undefined ? "–" : p ? "✓" : "✗");

function report(trials: Trial[], seedNote: string): string {
  const L: string[] = [];
  const dry = AGENT === "dry";
  const costed = AGENT === "claude" || !!STREAM;
  L.push(`# Benchmark A · unfamiliar optical bench — ${dry ? "dry run (scripted solutions)" : AGENT === "score" ? "external document" : `${ARM} ${MODEL}/${EFFORT}`}`, "");
  L.push(`${STAMP} · app ${URL} · ${seedNote}`, "");
  if (dry) L.push("**Harness test, not evidence.** Scripted solutions (solutions.ts) only show that the checks accept correct solutions and reject each kind of wrong one. No agent ran.", "");
  else L.push("Re-verify every failed check by hand (final.png, perturbed-*.png, final.iron.json, tools.jsonl) before reporting it; `view:explains` and `answer:diagnosis` are keyword heuristics, and visual accuracy and explanation quality need the judge (judge-brief.md).", "");
  L.push("Exit 2 remains unscored until a reviewer checks visible motion, explanation and the agent’s use of images against judge-brief.md.", "");
  const ids = Object.keys(CHECK_ABOUT);
  L.push(`| trial | exit 1 | synchronized side geometry | ${ids.map((i) => i.replace(/^[a-z]+:/, "")).join(" | ")} | ledger |${dry ? " expected |" : ""}`);
  L.push(`|---|---|---|${ids.map(() => "---").join("|")}|---|${dry ? "---|" : ""}`);
  for (const t of trials) {
    const led = t.preservation.filter((p) => p.pass).length;
    L.push(`| ${t.name} | ${mark(t.exit1)} | ${mark(t.structural)} | ${ids.map((i) => mark(t.verdicts[i]?.pass)).join(" | ")} | ${led}/${t.preservation.length} |${dry ? ` ${t.expected!.mismatches.length ? "**MISMATCH**" : "as expected"} |` : ""}`);
  }
  L.push("", "## Checks", "");
  for (const i of ids) L.push(`- \`${i}\`: ${CHECK_ABOUT[i]}`);
  for (const t of trials) {
    L.push("", `## ${t.name}`, "", t.about, "", t.pixels.summary, ...t.pixels.manual, "");
    if (costed) {
      const m = t.metrics;
      L.push(`- cost $${m.costUsd.toFixed(2)}, ${(m.durationMs / 60000).toFixed(1)} min, ${m.numTurns} steps, ${m.toolCalls} tool calls (read ${m.byClass.read}, write ${m.byClass.write}, look ${m.byClass.look}), ${m.toolErrors} tool errors`);
      L.push(`- exploration: ${m.readsBeforeWrite} reads before the first write; first write ${m.firstWriteOk === null ? "none" : m.firstWriteOk ? "ok" : "errored"}`);
      L.push(`- tokens: in ${m.inputTokens}, out ${m.outputTokens}, cache read ${m.cacheReadTokens}, cache write ${m.cacheCreateTokens}${m.ok ? "" : `; **agent error**: ${m.error}`}`);
    }
    L.push(`- harness trace: seed spot (${t.oracle.seed.spot_x_um.toFixed(1)}, ${t.oracle.seed.spot_y_um.toFixed(1)}) µm → final (${t.oracle.final.spot_x_um.toFixed(1)}, ${t.oracle.final.spot_y_um.toFixed(1)}) µm, ${t.oracle.final.throughput_pct.toFixed(0)} % through P1`);
    L.push(`- perturbations: L2 ${t.perturb.L2}; beam ${t.perturb.beam}`);
    for (const [id, c] of Object.entries(t.verdicts)) L.push(`- ${mark(c.pass)} \`${id}\`: ${c.detail}`);
    const broke = t.preservation.filter((p) => !p.pass);
    L.push(`- ledger ${t.preservation.length - broke.length}/${t.preservation.length}${broke.length ? ": broke " + broke.map((b) => `${b.id} (${b.detail})`).join("; ") : ""}`);
    if (t.expected?.mismatches.length) L.push(`- **expected differently**: ${t.expected.mismatches.join("; ")}`);
    if (t.reply) L.push("", "Reply:", "", "> " + t.reply.replace(/\n/g, "\n> "));
  }
  return L.join("\n") + "\n";
}

async function main() {
  mkdirSync(OUT, { recursive: true });
  const host = await openPage();
  const trials: Trial[] = [];
  let failed = false;
  try {
    let seedText: string, ledger: Entry[], seedNote: string;
    if (SEED) {
      seedText = read(SEED);
      ledger = JSON.parse(read(LEDGER)) as Entry[];
      seedNote = `seed from ${SEED}`;
    } else {
      const a = await code(host, SEED_JS);
      const b = await code(host, PRE_HISTORY_JS);
      ledger = [...(a.ledger as Entry[]), ...(b.ledger as Entry[])];
      seedText = await save(host);
      seedNote = "seed.ts (Relay B2 rev 3) and its pre-history, reopened from its saved file";
    }
    writeFileSync(resolve(OUT, "seed.iron.json"), seedText);
    writeFileSync(resolve(OUT, "seed.ledger.json"), json(ledger, null, 1));
    console.log(`[bench-a] ${AGENT === "claude" ? `${ARM} ${MODEL}/${EFFORT}` : AGENT} → ${OUT}`);

    if (AGENT === "seed") {
      await openDoc(host, seedText);
      await shot(host, resolve(OUT, "seed.png"));
      console.log(`[bench-a] seed: ${resolve(OUT, "seed.iron.json")} and ${resolve(OUT, "seed.ledger.json")}; give the agent brief.ts's BRIEF only`);
      await host.close().catch(() => {});
      process.exit(0);
    }
    if (AGENT === "score") {
      if (!SEED) console.warn("[bench-a] no --seed: the seed was rebuilt here; ids must match the seed the trial started from, or the ledger and the diff are wrong. Pass the trial's --seed/--ledger.");
      const finalText = read(DOC);
      const reply = REPLY ? read(REPLY) : null;
      const metrics = STREAM && existsSync(resolve(process.cwd(), STREAM)) ? parseStream(read(STREAM)) : emptyMetrics();
      const r = await trial(host, seedText, ledger, resolve(OUT, "scored"), async () => {
        await openDoc(host, finalText);
        return { metrics, reply };
      });
      trials.push({ name: "scored", about: `final document ${DOC}${REPLY ? `, reply ${REPLY}` : ", no reply (answer check skipped)"}`, agent: "external", ...r });
    } else if (AGENT === "claude") {
      const dir = resolve(OUT, "agent");
      const r = await trial(host, seedText, ledger, dir, async () => {
        const metrics = await agentTurn(dir);
        return { metrics, reply: metrics.reply };
      });
      trials.push({ name: "agent", about: `fresh agent, no chat history, brief.ts only (${ARM})`, agent: "claude", model: MODEL, effort: EFFORT, arm: ARM, ...r });
      if (!r.metrics.ok) failed = true;
    } else {
      const list = VARIANTS.filter((v) => !ONLY || v.name === ONLY);
      if (!list.length) throw new Error(`--variant ${ONLY}: use one of ${VARIANTS.map((v) => v.name).join(", ")}`);
      for (const v of list) {
        const r = await trial(host, seedText, ledger, resolve(OUT, v.name), async () => {
          await code(host, v.js);
          return { metrics: emptyMetrics(), reply: null };
        });
        const mismatches = expectMismatches(v, r.verdicts, r.preservation);
        if (mismatches.length) failed = true;
        trials.push({ name: v.name, about: v.about, agent: "scripted", ...r, expected: { mismatches } });
        console.log(`  ${mismatches.length ? "MISMATCH" : "ok      "} ${v.name.padEnd(14)} exit1 ${mark(r.exit1)} structural ${mark(r.structural)}${mismatches.length ? "  " + mismatches.join("; ") : ""}`);
      }
    }
    writeFileSync(resolve(OUT, "result.json"), json({ stamp: STAMP, url: URL, agent: AGENT, ...(AGENT === "claude" ? { arm: ARM, model: MODEL, effort: EFFORT } : {}), brief: BRIEF, trials }, null, 1));
    writeFileSync(resolve(OUT, "report.md"), report(trials, seedNote));
    console.log(`[bench-a] report: ${resolve(OUT, "report.md")}`);
  } finally {
    await host.close().catch(() => {});
  }
  process.exit(failed ? 1 : 0);
}

function expectMismatches(v: Variant, got: Verdicts, preservation: LedgerVerdict[]): string[] {
  const out: string[] = [];
  for (const [id, want] of Object.entries(v.expect)) if (got[id]?.pass !== want) out.push(`${id} ${mark(got[id]?.pass)} (want ${mark(want)}): ${got[id]?.detail}`);
  const kept = preservation.every((p) => p.pass);
  if (kept !== v.preservation) out.push(`ledger ${kept ? "kept" : "broke " + preservation.filter((p) => !p.pass).map((p) => p.id).join(",")} (want ${v.preservation ? "kept" : "broken"})`);
  return out;
}

main().catch((e) => { console.error(e); process.exit(1); });
