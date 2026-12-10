/** comparison.md for one benchmark run (plans/specs/code-model-experiment.md §4.5). */
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";

type T = { step: number; turn: number; ms: number; ok: boolean; error?: string; calls: number; toolCalls: number; toolErrors: number; tools: Record<string, number>; input: number; cacheWrite: number; cacheRead: number; output: number; thinking: number; costUsd: number; linesWritten: number; reply: string };
type Ck = { step: string; name: string; pass: boolean | null; detail: string; frames?: { p50: number; p95: number; source: string } };

const sum = (xs: number[]) => xs.reduce((a, b) => a + b, 0);
const k = (n: number) => (n >= 1e6 ? `${(n / 1e6).toFixed(2)}M` : n >= 1e3 ? `${(n / 1e3).toFixed(1)}k` : String(n));

export type RunState = { task: string; model: string; effort: string; arms: Record<string, { turns: T[]; checks: Ck[] }> };
export type Totals = ReturnType<typeof summarise>["T"][string];

/** Per-arm totals for one run (turn costs differenced from the CLI's running session total). */
export function summarise(state: RunState, out: string) {
  const arms = Object.keys(state.arms).sort();
  // The CLI's total_cost_usd is the session's running total: each turn's own cost is the difference.
  for (const a of arms) {
    let prev = 0;
    for (const t of state.arms[a].turns) { const total = (t as any).sessionCostUsd ?? (t as any).sessionCost ?? t.costUsd; (t as any).sessionCost = total; t.costUsd = Math.max(0, total - prev); prev = total; }
  }
  const tot = (a: string) => {
    const ts = state.arms[a].turns;
    return {
      turns: ts.length, ok: ts.filter((t) => t.ok).length, ms: sum(ts.map((t) => t.ms)), calls: sum(ts.map((t) => t.calls)),
      tools: sum(ts.map((t) => t.toolCalls)), toolErrors: sum(ts.map((t) => t.toolErrors)),
      fresh: sum(ts.map((t) => t.input + t.cacheWrite)), cached: sum(ts.map((t) => t.cacheRead)), output: sum(ts.map((t) => t.output)), thinking: sum(ts.map((t) => t.thinking)),
      cost: sum(ts.map((t) => t.costUsd)), lines: sum(ts.map((t) => t.linesWritten)),
    };
  };
  const T = Object.fromEntries(arms.map((a) => [a, tot(a)]));
  const finalLines = (a: string) => {
    if (a === "a") { const p = join(out, "arm-a", `turn-${T.a.turns}.html`); return existsSync(p) ? readFileSync(p, "utf8").split("\n").length : 0; }
    const p = join(out, "arm-b", `turn-${T.b.turns}.json`);
    if (!existsSync(p)) return 0;
    const d = JSON.parse(readFileSync(p, "utf8"));
    return Object.values(d.facets?.query ?? {}).reduce((n: number, q: any) => n + String(q.source ?? "").split("\n").length, 0);
  };
  const passed = (a: string) => { const cs = state.arms[a].checks.filter((c) => c.pass !== null); return { pass: cs.filter((c) => c.pass).length, of: cs.length }; };
  return { arms, T, finalLines, passed };
}

export function report(state: RunState, out: string): string {
  const { arms, T, finalLines, passed } = summarise(state, out);
  const name = (a: string) => (a === "a" ? "Arm A (HTML/SVG/JS)" : "Arm B (Iron code mode)");
  type tot = Totals;
  const ratio = (f: (x: tot) => number) => (T.a && T.b && f(T.a) > 0 ? ` (B/A ${(f(T.b) / f(T.a)).toFixed(2)}×)` : "");
  const L: string[] = [];
  L.push(`# Code model benchmark: ${state.task}`, "", `Model \`${state.model}\`, effort \`${state.effort}\`, both arms through \`claude -p\` with a resumed session; only tools and system prompt differ (plans/specs/code-model-experiment.md §4).`, "");
  L.push("## Totals", "", `| Metric | ${arms.map(name).join(" | ")} |`, `|---|${arms.map(() => "---").join("|")}|`);
  const row = (label: string, f: (x: tot) => string, r?: (x: tot) => number) => L.push(`| ${label} | ${arms.map((a) => f(T[a])).join(" | ")}${r ? ratio(r) : ""} |`);
  row("Turns completed", (x) => `${x.ok}/${x.turns}`);
  row("Wall clock", (x) => `${Math.round(x.ms / 1000)} s`, (x) => x.ms);
  row("Model calls", (x) => String(x.calls), (x) => x.calls);
  row("Tool calls (errors)", (x) => `${x.tools} (${x.toolErrors})`, (x) => x.tools);
  row("Input tokens, uncached (incl. cache writes)", (x) => k(x.fresh), (x) => x.fresh);
  row("Input tokens, cache reads", (x) => k(x.cached), (x) => x.cached);
  row("Output tokens (of which thinking)", (x) => `${k(x.output)} (${k(x.thinking)})`, (x) => x.output);
  row("All tokens", (x) => k(x.fresh + x.cached + x.output), (x) => x.fresh + x.cached + x.output);
  row("Cost (USD, CLI's estimate)", (x) => `$${x.cost.toFixed(2)}`, (x) => x.cost);
  row("Lines of code the agent wrote (all writes/edits/scripts)", (x) => String(x.lines), (x) => x.lines);
  L.push(`| Lines in the final artifact (A: index.html; B: code model sources) | ${arms.map((a) => String(finalLines(a))).join(" | ")} |`);
  L.push("");
  L.push("## Per turn", "", "| Turn | Arm | s | calls | tools (err) | fresh in | cached in | out | $ | lines | tools used |", "|---|---|---|---|---|---|---|---|---|---|---|");
  const turns = Math.max(...arms.map((a) => state.arms[a].turns.length));
  for (let i = 0; i < turns; i++) for (const a of arms) {
    const t = state.arms[a].turns[i];
    if (!t) continue;
    L.push(`| ${t.turn}${t.ok ? "" : " ✗"} | ${a.toUpperCase()} | ${Math.round(t.ms / 1000)} | ${t.calls} | ${t.toolCalls} (${t.toolErrors}) | ${k(t.input + t.cacheWrite)} | ${k(t.cacheRead)} | ${k(t.output)} | ${t.costUsd.toFixed(2)} | ${t.linesWritten} | ${Object.entries(t.tools).map(([n, c]) => `${n}×${c}`).join(" ")} |`);
  }
  L.push("", "## Human checks", "", `| Step | Check | ${arms.map(name).join(" | ")} |`, `|---|---|${arms.map(() => "---").join("|")}|`);
  const keys: string[] = [];
  for (const a of arms) for (const c of state.arms[a].checks) { const key = `${c.step}\u0000${c.name}`; if (!keys.includes(key)) keys.push(key); }
  const mark = (c?: Ck) => (!c ? "–" : `${c.pass === true ? "✅" : c.pass === false ? "❌" : "➖"} ${c.detail.replace(/\|/g, "\\|").slice(0, 160)}${c.frames ? ` · frames p50 ${c.frames.p50} / p95 ${c.frames.p95} ms (${c.frames.source})` : ""}`);
  for (const key of keys) {
    const [step, nm] = key.split("\u0000");
    L.push(`| ${step} | ${nm} | ${arms.map((a) => mark(state.arms[a].checks.find((c) => c.step === step && c.name === nm))).join(" | ")} |`);
  }
  const passRate = (a: string) => { const p = passed(a); return `${p.pass}/${p.of}`; };
  L.push(`| | **passed** | ${arms.map(passRate).join(" | ")} |`);
  L.push("", "## Screenshots", "");
  for (let i = 1; i <= turns; i++) L.push(`- Turn ${i}: ${arms.map((a) => `[${a.toUpperCase()}](arm-${a}/turn-${i}.png)`).join(" · ")}${arms.includes("b") ? ` · [B capture](arm-b/turn-${i}-capture.png)` : ""}`);
  L.push("", "## Final replies", "");
  for (const a of arms) for (const t of state.arms[a].turns) L.push(`- **${a.toUpperCase()} turn ${t.turn}**${t.error ? ` (error: ${t.error.slice(0, 200)})` : ""}: ${t.reply.replace(/\n+/g, " ").slice(0, 600)}`);
  return L.join("\n") + "\n";
}
