/**
 * Cost and behaviour of one agent turn, from the `claude -p --output-format stream-json`
 * log (the same fields run-vfs.ts reads), and their totals by phase. Pure, so the tests
 * drive it with a made-up stream.
 *
 * Tool calls are sorted by what they do: `read` (outline, files, inspect, library, the
 * person's delta), `write` (anything that commits), `look` (a capture) and, for `iron_run`,
 * read or write by whether its script commits. `readsBeforeWrite` counts the calls a turn
 * spends finding its way before its first change, the cost of not knowing the document.
 */
import { PHASES, phaseOf } from "./script";

export type ToolClass = "read" | "write" | "look";

export type TurnMetrics = {
  ok: boolean;
  error?: string;
  sessionId?: string;
  reply: string;
  numTurns: number;
  toolCalls: number;
  toolErrors: number;
  byClass: Record<ToolClass, number>;
  byTool: Record<string, number>;
  readsBeforeWrite: number;
  firstWriteOk: boolean | null;
  inputTokens: number;
  outputTokens: number;
  cacheReadTokens: number;
  cacheCreateTokens: number;
  costUsd: number;
  durationMs: number;
};

const WRITE_TOOLS = new Set(["iron_write", "iron_edit", "iron_patch"]);

export function classify(name: string, input: any): ToolClass {
  const n = name.replace(/^mcp__iron__/, "");
  if (n === "iron_capture") return "look";
  if (WRITE_TOOLS.has(n)) return "write";
  if (n === "iron_run") return /\.commit\s*\(/.test(String(input?.script ?? "")) ? "write" : "read";
  return "read";
}

export function emptyMetrics(): TurnMetrics {
  return {
    ok: true, reply: "", numTurns: 0, toolCalls: 0, toolErrors: 0, byClass: { read: 0, write: 0, look: 0 }, byTool: {},
    readsBeforeWrite: 0, firstWriteOk: null, inputTokens: 0, outputTokens: 0, cacheReadTokens: 0, cacheCreateTokens: 0, costUsd: 0, durationMs: 0,
  };
}

/** Metrics from a stream-json log; `exitCode` and `stderr` say whether the CLI itself failed. */
export function parseStream(raw: string, exitCode = 0, stderr = "", durationMs = 0): TurnMetrics {
  const m = emptyMetrics();
  m.durationMs = durationMs;
  let result: any = null;
  let wrote = false;
  const firstWrite = new Set<string>();
  for (const line of raw.split("\n")) {
    if (!line.trim()) continue;
    let ev: any;
    try { ev = JSON.parse(line); } catch { continue; }
    if (ev.session_id) m.sessionId = ev.session_id;
    if (ev.type === "assistant" && Array.isArray(ev.message?.content)) {
      for (const b of ev.message.content) {
        if (b.type !== "tool_use") continue;
        const name = String(b.name ?? "").replace(/^mcp__iron__/, "");
        const cls = classify(name, b.input);
        m.toolCalls++;
        m.byClass[cls]++;
        m.byTool[name] = (m.byTool[name] ?? 0) + 1;
        if (cls === "write" && !wrote) { wrote = true; firstWrite.add(b.id); }
        if (!wrote && cls === "read") m.readsBeforeWrite++;
      }
    }
    if (ev.type === "user" && Array.isArray(ev.message?.content)) {
      for (const b of ev.message.content) {
        if (b.type !== "tool_result") continue;
        if (b.is_error) m.toolErrors++;
        if (firstWrite.has(b.tool_use_id)) m.firstWriteOk = !b.is_error;
      }
    }
    if (ev.type === "result") result = ev;
  }
  const u = result?.usage ?? {};
  m.reply = String(result?.result ?? "");
  m.numTurns = result?.num_turns ?? 0;
  m.inputTokens = u.input_tokens ?? 0;
  m.outputTokens = u.output_tokens ?? 0;
  m.cacheReadTokens = u.cache_read_input_tokens ?? 0;
  m.cacheCreateTokens = u.cache_creation_input_tokens ?? 0;
  m.costUsd = result?.total_cost_usd ?? 0;
  m.ok = exitCode === 0 && !!result && !result.is_error;
  if (!m.ok) m.error = result?.is_error ? String(result.result ?? "").slice(0, 300) : (stderr || `exit ${exitCode}, no result event`).slice(0, 300);
  return m;
}

export type TurnRecord = {
  n: number;
  phase: string;
  metrics: TurnMetrics;
  human: { id: string; did: string[]; skipped: string[]; failed?: string[] }[];
  checks: Record<string, { pass: boolean | null; detail: string; sticky?: boolean; from: number }>;
  preservation: { id: string; owner: string; about: string; pass: boolean; detail: string }[];
  changedDoc: boolean;
};

export type PhaseTotals = {
  id: string; title: string; turns: number;
  costUsd: number; inputTokens: number; outputTokens: number; cacheReadTokens: number; cacheCreateTokens: number;
  toolCalls: number; read: number; write: number; look: number; toolErrors: number; durationMs: number; readsBeforeWrite: number;
  checksPassed: number; checksRun: number; preservationBreaks: number; regressions: number;
};

/** Totals for each phase (and `all`), over the turns that ran. */
export function phaseTotals(turns: TurnRecord[], regressionsAt: Map<number, number> = new Map()): PhaseTotals[] {
  const sum = (id: string, title: string, ts: TurnRecord[]): PhaseTotals => {
    const own = ts.flatMap((t) => Object.values(t.checks).filter((c) => c.from === t.n && c.pass !== null));
    return {
      id, title, turns: ts.length,
      costUsd: ts.reduce((s, t) => s + t.metrics.costUsd, 0),
      inputTokens: ts.reduce((s, t) => s + t.metrics.inputTokens, 0),
      outputTokens: ts.reduce((s, t) => s + t.metrics.outputTokens, 0),
      cacheReadTokens: ts.reduce((s, t) => s + t.metrics.cacheReadTokens, 0),
      cacheCreateTokens: ts.reduce((s, t) => s + t.metrics.cacheCreateTokens, 0),
      toolCalls: ts.reduce((s, t) => s + t.metrics.toolCalls, 0),
      read: ts.reduce((s, t) => s + t.metrics.byClass.read, 0),
      write: ts.reduce((s, t) => s + t.metrics.byClass.write, 0),
      look: ts.reduce((s, t) => s + t.metrics.byClass.look, 0),
      toolErrors: ts.reduce((s, t) => s + t.metrics.toolErrors, 0),
      durationMs: ts.reduce((s, t) => s + t.metrics.durationMs, 0),
      readsBeforeWrite: ts.reduce((s, t) => s + t.metrics.readsBeforeWrite, 0),
      checksPassed: own.filter((c) => c.pass).length,
      checksRun: own.length,
      preservationBreaks: ts.reduce((s, t) => s + t.preservation.filter((p) => !p.pass).length, 0),
      regressions: ts.reduce((s, t) => s + (regressionsAt.get(t.n) ?? 0), 0),
    };
  };
  const out = PHASES.map((p) => sum(p.id, p.title, turns.filter((t) => phaseOf(t.n).id === p.id))).filter((p) => p.turns > 0);
  out.push(sum("all", "All", turns));
  return out;
}

/**
 * A sticky check that passed at some turn and fails at a later one is a regression of
 * the agent's own work; returns, per turn, how many sticky checks newly broke there.
 */
export function regressions(turns: TurnRecord[]): { at: Map<number, number>; list: { id: string; passedAt: number; brokeAt: number; detail: string }[] } {
  const passedAt = new Map<string, number>();
  const broken = new Set<string>();
  const at = new Map<number, number>();
  const list: { id: string; passedAt: number; brokeAt: number; detail: string }[] = [];
  for (const t of [...turns].sort((a, b) => a.n - b.n)) {
    for (const [id, c] of Object.entries(t.checks)) {
      if (!c.sticky) continue;
      if (c.pass === true) { if (!passedAt.has(id)) passedAt.set(id, t.n); broken.delete(id); }
      else if (c.pass === false && passedAt.has(id) && !broken.has(id)) {
        broken.add(id);
        at.set(t.n, (at.get(t.n) ?? 0) + 1);
        list.push({ id, passedAt: passedAt.get(id)!, brokeAt: t.n, detail: c.detail });
      }
    }
  }
  return { at, list };
}
