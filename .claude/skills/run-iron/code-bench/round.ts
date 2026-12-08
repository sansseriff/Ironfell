/**
 * A red-team round's reports (plans/bitter-lesson/README.md, "Method"). A round folder
 * (plans/bitter-lesson/round-N/) holds round.json, naming the runs (one per task, from
 * run-round.sh or benchmark-code-model.ts) and the judging set-up. This script turns
 * those runs into the round's committed evidence:
 *
 *   bun round.ts report  <roundDir>   tasks/<task>.md, shots/ (JPEG), 1-cost.md
 *   bun round.ts judge   <roundDir>   blind pairs and briefs in .agents/judge/<round>/,
 *                                     key in .agents/judge-keys/ (never shown to judges)
 *   bun round.ts unblind <roundDir>   judging/ and 2-visual.md from the judges' scores
 *   bun round.ts check   <runDir> <a|b> <step> <name> <pass|fail|na> <re-verified|judged> <detail>
 *                                     record a re-verified or judged check (replay.ts
 *                                     re-runs a human step), then re-run report
 *   bun round.ts note    <runDir> <text>   a note for the run's log (interruptions, rewinds)
 *
 * The round's README.md (findings, caveats) and the plan it feeds are written by hand.
 */
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { report, summarise, type RunState } from "./report";
import { TASKS } from "./tasks";

const ROOT = resolve(import.meta.dir, "../../../..");
type Round = {
  round: string; date: string; model: string; effort: string;
  runs: Record<string, string>;
  judge: { seed: number; judges: string[]; turns?: Record<string, number[]> };
};
const json = (p: string) => JSON.parse(readFileSync(p, "utf8"));
const loadRound = (dir: string) => json(join(dir, "round.json")) as Round;
const stateOf = (run: string) => json(resolve(ROOT, run, "state.json")) as RunState & { notes?: string[]; arms: Record<string, any> };
const prompts = (task: string) => TASKS[task].filter((s) => s.kind === "prompt").map((s) => (s as { text: string }).text);
const py = (...args: string[]) => {
  const r = Bun.spawnSync(["python3", join(import.meta.dir, "images.py"), ...args]);
  if (r.exitCode) throw new Error(`images.py ${args[0]}: ${r.stderr.toString()}`);
};
const x = (n: number) => `${n.toFixed(2)}×`;
const usd = (n: number) => `$${n.toFixed(2)}`;
const k = (n: number) => (n >= 1e6 ? `${(n / 1e6).toFixed(2)}M` : `${(n / 1e3).toFixed(0)}k`);
const cell = (s: string) => s.replace(/\|/g, "\\|").replace(/\n+/g, " ");

// ---------------------------------------------------------------------------- report

function exportShots(run: string, task: string, shots: string) {
  const out: Record<string, string[]> = { a: [], b: [] };
  for (const arm of ["a", "b"]) {
    const dir = resolve(ROOT, run, `arm-${arm}`);
    if (!existsSync(dir)) continue;
    for (const f of readdirSync(dir).sort()) {
      if (!/^(turn-\d+|human-.*|paint-.*)\.png$/.test(f)) continue; // not captures, locator crops or scratch
      const name = `${arm}-${f.replace(/\.png$/, ".jpg")}`;
      py("shrink", join(dir, f), join(shots, name));
      if (!f.startsWith("turn-")) out[arm].push(name);
    }
  }
  return out;
}

function verificationLog(task: string, s: ReturnType<typeof stateOf>) {
  const L: string[] = [];
  for (const n of s.notes ?? []) L.push(`- ${task}: ${n}`);
  for (const arm of Object.keys(s.arms).sort()) {
    const A = s.arms[arm], who = `${task} ${arm.toUpperCase()}`;
    for (const n of A.notes ?? []) L.push(`- ${who}: ${n}`);
    for (const t of A.rateLimited ?? []) L.push(`- ${who} turn ${t.turn}: rate-limited after ${Math.round(t.ms / 1000)} s; rewound and re-run (the failed attempt's files are kept as ratelimited-turn-${t.turn}.*)`);
    for (const c of A.checks) {
      if (c.pass === null) L.push(`- ${who} ${c.step} "${c.name}": not scored automatically: ${cell(c.detail)}`);
      else if (/re-verif|re-judg|judged/i.test(c.detail + c.step)) L.push(`- ${who} ${c.step} "${c.name}": ${c.pass ? "pass" : "fail"}: ${cell(c.detail)}`);
    }
  }
  return L;
}

function reportRound(dir: string) {
  const R = loadRound(dir);
  rmSync(join(dir, "tasks"), { recursive: true, force: true });
  mkdirSync(join(dir, "tasks"), { recursive: true });
  const rows: string[] = [], log: string[] = [];
  const all = { a: { cost: 0, ms: 0, tokens: 0, lines: 0, pass: 0, of: 0 }, b: { cost: 0, ms: 0, tokens: 0, lines: 0, pass: 0, of: 0 } };
  for (const [task, run] of Object.entries(R.runs)) {
    const s = stateOf(run);
    const shots = join(dir, "shots", task);
    rmSync(shots, { recursive: true, force: true });
    mkdirSync(shots, { recursive: true });
    const human = exportShots(run, task, shots);
    let md = report(s, resolve(ROOT, run))
      .replace(/\]\(arm-([ab])\/turn-(\d+)\.png\)/g, `](../shots/${task}/$1-turn-$2.jpg)`)
      .replace(/ · \[B capture\]\(arm-b\/turn-\d+-capture\.png\)/g, "");
    md = md.replace(/^# .*\n/, `# ${R.round}, ${task}\n\nRun: \`${run}\` (gitignored; screenshots below are downsized copies).\n\n## Prompts\n\n${prompts(task).map((p, i) => `${i + 1}. ${p}`).join("\n")}\n`);
    md += `\n## Human-step screenshots\n\n${["a", "b"].map((a) => `- ${a.toUpperCase()}: ${human[a].map((n) => `[${n.slice(2, -4)}](../shots/${task}/${n})`).join(" · ") || "none"}`).join("\n")}\n`;
    writeFileSync(join(dir, "tasks", `${task}.md`), md);

    const { T, finalLines, passed } = summarise(s, resolve(ROOT, run));
    const tokens = (t: typeof T.a) => t.fresh + t.cached + t.output;
    const pa = passed("a"), pb = passed("b");
    rows.push(`| [${task}](tasks/${task}.md) | ${T.a.turns} | ${usd(T.a.cost)} / ${usd(T.b.cost)} (${x(T.b.cost / T.a.cost)}) | ${k(tokens(T.a))} / ${k(tokens(T.b))} (${x(tokens(T.b) / tokens(T.a))}) | ${Math.round(T.a.ms / 1000)} / ${Math.round(T.b.ms / 1000)} s (${x(T.b.ms / T.a.ms)}) | ${T.a.calls} / ${T.b.calls} | ${T.a.tools} (${T.a.toolErrors}) / ${T.b.tools} (${T.b.toolErrors}) | ${T.a.lines} / ${T.b.lines} (${x(T.b.lines / T.a.lines)}) | ${finalLines("a")} / ${finalLines("b")} | ${pa.pass}/${pa.of} | ${pb.pass}/${pb.of} |`);
    for (const [arm, t, p] of [["a", T.a, pa], ["b", T.b, pb]] as const) {
      const g = all[arm]; g.cost += t.cost; g.ms += t.ms; g.tokens += tokens(t); g.lines += t.lines; g.pass += p.pass; g.of += p.of;
    }
    log.push(...verificationLog(task, s));
  }
  const { a, b } = all;
  const L = [
    `# ${R.round}: cost and checks`, "",
    `Generated by \`.claude/skills/run-iron/code-bench/round.ts report\` from the runs in [\`round.json\`](round.json). Model \`${R.model}\` at \`${R.effort}\` effort on both arms. A = standalone HTML/SVG/JS, B = Iron code mode. Each cell reads A / B, with B/A in brackets (below 1 favours Iron).`, "",
    "| Task | Turns | Cost | All tokens | Wall clock | Model calls | Tool calls (errors) | Lines the agent wrote | Lines in the final artifact | Checks A | Checks B |",
    "|---|---|---|---|---|---|---|---|---|---|---|",
    ...rows,
    `| **All** | | ${usd(a.cost)} / ${usd(b.cost)} (${x(b.cost / a.cost)}) | ${k(a.tokens)} / ${k(b.tokens)} (${x(b.tokens / a.tokens)}) | ${Math.round(a.ms / 1000)} / ${Math.round(b.ms / 1000)} s (${x(b.ms / a.ms)}) | | | ${a.lines} / ${b.lines} (${x(b.lines / a.lines)}) | | ${a.pass}/${a.of} | ${b.pass}/${b.of} |`,
    "",
    "Lines in the final artifact: A's `index.html`; B's code model sources. Per-turn figures, every check and each turn's reply are in the task reports.",
    "", "## Re-verified, judged and unscored checks; interruptions", "",
    "Checks the run's harness got wrong were re-run offline with the fixed harness (`replay.ts`), and checks that need eyes were judged from screenshots; both were recorded with `round.ts check`.", "",
    ...(log.length ? log : ["- none"]),
  ];
  writeFileSync(join(dir, "1-cost.md"), L.join("\n") + "\n");
  console.log(`wrote ${join(dir, "1-cost.md")}, tasks/, shots/`);
}

// ---------------------------------------------------------------------------- judge

const judgeDir = (R: Round) => join(ROOT, ".agents/judge", R.round);
const keyPath = (R: Round) => join(ROOT, ".agents/judge-keys", `${R.round}.json`);

function turnsToJudge(R: Round, task: string) {
  const n = stateOf(R.runs[task]).arms.a.turns.length;
  return [...new Set(R.judge.turns?.[task] ?? [Math.ceil(n / 2), n])].sort((p, q) => p - q);
}

function judge(dir: string, force: boolean) {
  const R = loadRound(dir), out = judgeDir(R);
  if (existsSync(out) && readdirSync(out).some((f) => f.startsWith("scores-")) && !force) throw new Error(`${out} already holds judges' scores; pass --force to rebuild`);
  rmSync(out, { recursive: true, force: true });
  mkdirSync(out, { recursive: true });
  mkdirSync(join(ROOT, ".agents/judge-keys"), { recursive: true });
  const items = Object.keys(R.runs).sort().flatMap((task) => turnsToJudge(R, task).map((turn) => ({
    task, turn, a: resolve(ROOT, R.runs[task], "arm-a", `turn-${turn}.png`), b: resolve(ROOT, R.runs[task], "arm-b", `turn-${turn}.png`),
  })));
  const spec = join(ROOT, ".agents/judge-keys", `${R.round}-spec.json`);
  writeFileSync(spec, JSON.stringify({ seed: R.judge.seed, items }));
  py("pairs", spec, out, keyPath(R));
  const key = json(keyPath(R)) as Record<string, { task: string; turn: number; left: string }>;
  const md = ["# Blind visual judging: pairs", "", "Each pair shows two independent apps built from the same prompts by two different agent setups. Requests so far are listed oldest first; the screenshot is the state after the last one.", ""];
  for (const [n, p] of Object.entries(key)) md.push(`## Pair ${n}`, "", `Images: \`pair-${n}-left.png\`, \`pair-${n}-right.png\``, "", "Requests:", ...prompts(p.task).slice(0, p.turn).map((t, i) => `${i + 1}. ${t}`), "");
  md.push("Grey rectangles are masked areas; ignore them.");
  writeFileSync(join(out, "pairs.md"), md.join("\n") + "\n");
  const rel = `.agents/judge/${R.round}`;
  const brief = readFileSync(join(import.meta.dir, "judge-brief.md"), "utf8").replaceAll("{{DIR}}", rel).replaceAll("{{COUNT}}", String(Object.keys(key).length));
  for (const j of R.judge.judges) writeFileSync(join(out, `brief-${j}.md`), brief.replaceAll("{{JUDGE}}", j));
  console.log(`${Object.keys(key).length} pairs in ${rel}/ (key: .agents/judge-keys/${R.round}.json).`);
  console.log(`Start each judge with its brief, ${R.judge.judges.map((j) => `${rel}/brief-${j}.md`).join(" and ")}: the latest Claude Opus and GPT Sol at high effort through delegate_task (AGENTS.md, "Council review"). Then: bun round.ts unblind ${dir}`);
}

// ---------------------------------------------------------------------------- unblind

const AXES = ["legibility", "colour_semantics", "explanatory_value", "finish", "three_d", "requests_visible"] as const;
const QUALITY = AXES.filter((a) => a !== "requests_visible");

function unblind(dir: string) {
  const R = loadRound(dir), src = judgeDir(R);
  const key = json(keyPath(R)) as Record<string, { task: string; turn: number; left: "A" | "B" }>;
  const scores = Object.fromEntries(R.judge.judges.map((j) => [j, json(join(src, `scores-${j}.json`))]));
  const jd = join(dir, "judging");
  mkdirSync(jd, { recursive: true });
  copyFileSync(keyPath(R), join(jd, "key.json"));
  copyFileSync(join(src, "pairs.md"), join(jd, "pairs.md"));
  for (const j of R.judge.judges) for (const f of [`brief-${j}.md`, `scores-${j}.json`]) copyFileSync(join(src, f), join(jd, f)); // the briefs as the judges got them

  const order = Object.entries(key).sort(([, p], [, q]) => p.task.localeCompare(q.task) || p.turn - q.turn);
  const armOf = (n: string, side: string) => (side === "left" ? key[n].left : key[n].left === "A" ? "B" : "A");
  const mean = (xs: number[]) => (xs.length ? xs.reduce((s, v) => s + v, 0) / xs.length : NaN);
  const f2 = (v: number) => (Number.isNaN(v) ? "–" : v.toFixed(2));
  const sideScores = (j: string, arm: string, keep: (n: string) => boolean) =>
    order.filter(([n]) => keep(n)).map(([n]) => scores[j].pairs[n][key[n].left === arm ? "left" : "right"]);
  const L = [
    `# ${R.round}: blind visual judging`, "",
    `Generated by \`round.ts unblind\`. ${R.judge.judges.length} judges (${R.judge.judges.join(", ")}: the latest Claude Opus and GPT Sol at high effort), ${order.length} pairs, seed ${R.judge.seed}. Each judge saw only \`judging/pairs.md\` and the images, with Iron's chrome masked and sides randomised (B on the left in ${order.filter(([, p]) => p.left === "B").length} of ${order.length}). Briefs as given, key and raw scores: [\`judging/\`](judging/). Screenshots: each task's [shots](shots/).`, "",
    "## Preferences", "",
    `| Pair | Task, turn | ${R.judge.judges.map((j) => `${j} prefers (margin)`).join(" | ")} |`, `|---|---|${R.judge.judges.map(() => "---").join("|")}|`,
    ...order.map(([n, p]) => `| ${n} | ${p.task} t${p.turn} | ${R.judge.judges.map((j) => { const s = scores[j].pairs[n]; return s.preferred === "tie" ? "tie" : `${armOf(n, s.preferred)} (${s.margin})`; }).join(" | ")} |`),
    `| | **A / B / tie** | ${R.judge.judges.map((j) => { const w = { A: 0, B: 0, tie: 0 } as Record<string, number>; for (const [n] of order) { const s = scores[j].pairs[n]; w[s.preferred === "tie" ? "tie" : armOf(n, s.preferred)]++; } return `${w.A} / ${w.B} / ${w.tie}`; }).join(" | ")} |`,
    "", "## Mean scores (1–5)", "",
    `| Axis | ${R.judge.judges.map((j) => `A (${j}) | B (${j})`).join(" | ")} |`, `|---|${R.judge.judges.map(() => "---|---").join("|")}|`,
    ...AXES.map((ax) => `| ${ax.replace(/_/g, " ")} | ${R.judge.judges.map((j) => ["A", "B"].map((arm) => f2(mean(sideScores(j, arm, () => true).map((s: any) => s[ax]).filter((v: unknown) => typeof v === "number")))).join(" | ")).join(" | ")} |`),
    "", "## Mean quality per task", "", "Mean of the five quality axes (all but requests visible; 3D only where scored).", "",
    `| Task | ${R.judge.judges.map((j) => `A (${j}) | B (${j})`).join(" | ")} |`, `|---|${R.judge.judges.map(() => "---|---").join("|")}|`,
    ...Object.keys(R.runs).sort().map((task) => `| ${task} | ${R.judge.judges.map((j) => ["A", "B"].map((arm) => f2(mean(sideScores(j, arm, (n) => key[n].task === task).flatMap((s: any) => QUALITY.map((ax) => s[ax]).filter((v) => typeof v === "number"))))).join(" | ")).join(" | ")} |`),
    "", "## Reasons, unblinded", "",
    ...order.flatMap(([n, p]) => [`**Pair ${n}, ${p.task} turn ${p.turn}** (left = ${p.left}, right = ${p.left === "A" ? "B" : "A"})`, "", ...R.judge.judges.map((j) => `- ${j}: ${cell(scores[j].pairs[n].reason)}`), ""]),
    "## What each judge put down to the toolkit (Arm B)", "",
    ...R.judge.judges.flatMap((j) => [`- ${j}: ${[...new Set(sideScores(j, "B", () => true).flatMap((s: any) => s.toolkit_limits ?? []))].map(cell).join("; ") || "none"}`]),
    "", "## Overall, in each judge's words", "",
    ...R.judge.judges.map((j) => `- ${j}: ${cell(scores[j].overall)}`),
  ];
  writeFileSync(join(dir, "2-visual.md"), L.join("\n") + "\n");
  console.log(`wrote ${join(dir, "2-visual.md")} and judging/`);
}

// ---------------------------------------------------------------------------- check, note

function check(run: string, arm: string, step: string, name: string, verdict: string, kind: string, detail: string) {
  if (!["pass", "fail", "na"].includes(verdict) || !["re-verified", "judged"].includes(kind)) throw new Error("verdict is pass|fail|na; kind is re-verified|judged");
  const p = resolve(ROOT, run, "state.json"), s = json(p);
  const checks = s.arms[arm].checks as { step: string; name: string; pass: boolean | null; detail: string }[];
  const c = checks.find((c) => c.step === step && c.name === name) ?? (checks.push({ step, name, pass: null, detail: "" }), checks[checks.length - 1]);
  c.pass = verdict === "na" ? null : verdict === "pass";
  c.detail = `${kind}: ${detail}`;
  writeFileSync(p, JSON.stringify(s, null, 1));
  writeFileSync(resolve(ROOT, run, "comparison.md"), report(s, resolve(ROOT, run)));
  console.log(`${arm} ${step} "${name}": ${verdict} (${kind})`);
}

function note(run: string, text: string) {
  const p = resolve(ROOT, run, "state.json"), s = json(p);
  (s.notes ??= []).push(text);
  writeFileSync(p, JSON.stringify(s, null, 1));
}

const [cmd, ...a] = process.argv.slice(2);
const d = (p: string) => resolve(process.cwd(), p);
if (cmd === "report") reportRound(d(a[0]));
else if (cmd === "judge") judge(d(a[0]), a.includes("--force"));
else if (cmd === "unblind") unblind(d(a[0]));
else if (cmd === "check") check(a[0], a[1], a[2], a[3], a[4], a[5], a.slice(6).join(" "));
else if (cmd === "note") note(a[0], a.slice(1).join(" "));
else { console.error("usage: bun round.ts report|judge|unblind <roundDir> · check <runDir> <a|b> <step> <name> <pass|fail|na> <re-verified|judged> <detail> · note <runDir> <text>"); process.exit(1); }
