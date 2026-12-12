/**
 * The continuity run's report.md: cost by phase, each turn, the preservation ledger
 * (first turn each entry broke), regressions of the agent's own work, and the person's
 * edits as they actually happened.
 */
import type { Entry } from "./ledger";
import { phaseTotals, regressions, type TurnRecord } from "./metrics";
import { PHASES, TURNS } from "./script";

export type RunState = {
  version: 1;
  arm: string;
  agent: "claude" | "none" | "oracle";
  model: string;
  effort: string;
  sessions: "resume" | "fresh";
  started: string;
  seed: string;
  ledger: Entry[];
  memo: Record<string, unknown>;
  sessionId?: string;
  turns: TurnRecord[];
  notes: string[];
};

const usd = (n: number) => `$${n.toFixed(2)}`;
const k = (n: number) => (n >= 1e6 ? `${(n / 1e6).toFixed(2)}M` : `${(n / 1e3).toFixed(0)}k`);
const s = (ms: number) => `${(ms / 1000).toFixed(0)} s`;
const cell = (v: string) => v.replace(/\|/g, "\\|").replace(/\n+/g, " ");
const mark = (p: boolean | null | undefined) => (p === null || p === undefined ? "–" : p ? "✓" : "✗");

export function renderReport(st: RunState): string {
  const reg = regressions(st.turns);
  const totals = phaseTotals(st.turns, reg.at);
  const failedEdits = st.turns.flatMap((t) => t.human.flatMap((h) => (h.failed ?? []).map((f) => `turn ${t.n} (${h.id}): ${f}`)));
  const L: string[] = [
    `# Continuity benchmark: ${st.agent === "claude" ? st.arm : `dry run (${st.agent})`}`,
    "",
    `- **Agent:** ${st.agent === "none" ? "none: the harness alone (seed, the person's edits, checks)" : st.agent === "oracle" ? "oracle.ts: scripted edits for some turns (a harness test, not a baseline)" : `\`${st.model}\` at \`${st.effort}\` effort, sessions ${st.sessions === "resume" ? "resumed across turns (one fresh agent)" : "fresh every turn"}`}`,
    `- **Seed:** ${st.seed}; started ${st.started}`,
    `- **Turns run:** ${st.turns.length} of ${TURNS.length}`,
    ...(failedEdits.length ? [`- **Failed human edits (${failedEdits.length}):** ${failedEdits.join("; ")}`] : []),
    ...(st.notes.length ? ["- **Notes:**", ...st.notes.map((n) => `  - ${n}`)] : []),
    "",
    "## Cost by phase",
    "",
    "| Phase | Turns | Cost | Input | Output | Cache read | Cache write | Calls (read / write / look) | Errors | Reads before first write | Wall | Own checks | Preservation breaks | Regressions |",
    "|---|---:|---:|---:|---:|---:|---:|---|---:|---:|---:|---:|---:|---:|",
  ];
  for (const p of totals) {
    const name = p.id === "all" ? "**All**" : `${p.title} (${PHASES.find((x) => x.id === p.id)!.turns.join("–")})`;
    L.push(`| ${name} | ${p.turns} | ${usd(p.costUsd)} | ${k(p.inputTokens)} | ${k(p.outputTokens)} | ${k(p.cacheReadTokens)} | ${k(p.cacheCreateTokens)} | ${p.toolCalls} (${p.read} / ${p.write} / ${p.look}) | ${p.toolErrors} | ${p.readsBeforeWrite} | ${s(p.durationMs)} | ${p.checksPassed}/${p.checksRun} | ${p.preservationBreaks} | ${p.regressions} |`);
  }
  L.push("", "Preservation breaks count entry-turns (an entry broken for three turns counts three). Own checks are the turn's own task checks, heuristics; re-verify a failure by hand before reporting it.", "");

  L.push("## Turns", "", "| Turn | Phase | Person's edits | Cost | Calls (R/W/L) | Reads before write | Errors | Cache read | Doc changed | Checks | Ledger |", "|---:|---|---|---:|---|---:|---:|---:|---|---|---|");
  for (const t of st.turns) {
    const human = t.human.flatMap((h) => [...h.did, ...h.skipped.map((x) => `skipped: ${x}`), ...(h.failed ?? []).map((x) => `FAILED: ${x}`)]).join("; ") || "—";
    const own = Object.entries(t.checks).filter(([, c]) => c.from === t.n).map(([id, c]) => `${mark(c.pass)} ${id}`).join(", ") || "—";
    const kept = t.preservation.filter((p) => p.pass).length;
    const m = t.metrics;
    L.push(`| ${t.n} | ${t.phase} | ${cell(human)} | ${usd(m.costUsd)} | ${m.toolCalls} (${m.byClass.read}/${m.byClass.write}/${m.byClass.look}) | ${m.readsBeforeWrite} | ${m.toolErrors} | ${k(m.cacheReadTokens)} | ${t.changedDoc ? "yes" : "no"} | ${own} | ${kept}/${t.preservation.length} |`);
  }

  L.push("", "## Preservation ledger", "", "| Entry | Owner | What | Active | First broken | Last result |", "|---|---|---|---|---|---|");
  const last = st.turns.at(-1);
  for (const e of st.ledger) {
    const firstBroken = st.turns.find((t) => t.preservation.some((p) => p.id === e.id && !p.pass));
    const lastSeen = [...st.turns].reverse().find((t) => t.preservation.some((p) => p.id === e.id));
    const v = lastSeen?.preservation.find((p) => p.id === e.id);
    const span = `${e.since === 0 ? "seed" : `turn ${e.since}`}–${e.until ? `turn ${e.until - 1}` : last ? `turn ${last.n}` : "end"}`;
    L.push(`| ${e.id} | ${e.owner} | ${cell(e.about)} | ${span} | ${firstBroken ? `turn ${firstBroken.n}` : "never"} | ${v ? `${mark(v.pass)} ${cell(v.detail)}` : "not checked"} |`);
  }

  L.push("", "## Regressions of the agent's own work", "");
  if (!reg.list.length) L.push("None: no sticky check that passed later failed.");
  else {
    L.push("| Check | Passed at | Broke at | Detail |", "|---|---:|---:|---|");
    for (const r of reg.list) L.push(`| ${r.id} | ${r.passedAt} | ${r.brokeAt} | ${cell(r.detail)} |`);
  }

  L.push("", "## Checks in detail", "");
  for (const t of st.turns) {
    const own = Object.entries(t.checks).filter(([, c]) => c.from === t.n);
    if (!own.length) continue;
    L.push(`- **Turn ${t.n}:** ` + own.map(([id, c]) => `${mark(c.pass)} \`${id}\`: ${cell(c.detail)}`).join("; "));
  }
  return L.join("\n") + "\n";
}
