#!/usr/bin/env bun
/**
 * Blind judging for the visual-quality cases (`./vq-cases.ts`): Iron (arm B) vs a
 * named web stack (arm A), each case judged twice (pre- and post-refinement) in
 * four views. Zero spend: it prepares, validates and unblinds; judges are run
 * separately (README, "Visual-quality benchmark").
 *
 *   bun vq.ts status   <round.json>                 completeness and fairness, exit 1 if incomplete
 *   bun vq.ts prepare  <round.json> [--judge-dir d] [--key-path f] [--force]
 *   bun vq.ts validate <scores.json> <key.json>
 *   bun vq.ts unblind  <round.json> [--judge-dir d] [--key-path f] [--out-dir d]
 *
 * Reuses `./judge.ts` (key-outside-judge-dir invariant, leak scan) and
 * `../images.py` (`mask_iron`, through `vq-metrics.py mask`). Unlike
 * `images.py pairs`, masking is symmetric (`judge.mask`: "none" by default,
 * since `PageHost.ironStudy` already hides Iron's overlays, or "both"), so a
 * grey box can never mark which side is which.
 */
import { spawnSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import type { Check } from "../human";
import { assertKeyOutsideJudgeDir, assertNoBlindnessLeaks } from "./judge";
import {
  VQ_CASES,
  VQ_REVISION_PROMPT,
  VQ_STAGES,
  VQ_VARIANTS,
  getVqCase,
  vqBuildPrompt,
  vqJudgeBrief,
  vqShotName,
  type Dimension,
  type VqStage,
  type WebStack,
} from "./vq-cases";

export const VQ_AXES = [
  "design_quality",
  "layout",
  "theme_light_dark",
  "colour_choices",
  "colour_consistency",
  "draggable_affordance",
  "responsive_layout",
  "finish",
  "three_d",
  "requests_visible",
] as const;
export type VqAxis = (typeof VQ_AXES)[number];
/** Axes averaged into a composite quality score (requests_visible is fidelity, not craft). */
export const VQ_QUALITY_AXES = VQ_AXES.filter((a) => a !== "requests_visible");
const VIEWS = [...VQ_VARIANTS, "all"] as const;
const SEVERITIES = ["minor", "major", "blocking"] as const;

export interface VqRoundConfig {
  round: string;
  date: string;
  model: string;
  effort: string;
  /** Same for both arms: the driver's TURN_MINUTES and the number of agent turns per case. */
  budget: { turnMinutes: number; turns: number };
  /** Set for offline fixtures: the report then says so and claims nothing. */
  synthetic?: boolean;
  /** Case id → benchmark run directory (holds state.json, arm-a/, arm-b/). */
  runs: Record<string, string>;
  judge: { seed: number; judges: string[]; mask?: "none" | "both" };
}

export interface VqKeyEntry {
  task: string;
  stage: VqStage;
  left: "A" | "B";
  dimension: Dimension;
  webStack: WebStack;
}
export type VqKey = Record<string, VqKeyEntry>;

export interface VqDefect {
  view: (typeof VIEWS)[number];
  axis: VqAxis;
  severity: (typeof SEVERITIES)[number];
  issue: string;
  fix: string;
}
export type VqSide = Record<VqAxis, number | null> & { defects: VqDefect[] };
export interface VqPair {
  left: VqSide;
  right: VqSide;
  preferred: "left" | "right" | "tie";
  margin: number;
  reason: string;
}
export interface VqScores {
  judge: string;
  pairs: Record<string, VqPair>;
  overall: string;
}

type Turn = { turn: number; prompt: string; ok: boolean; ms: number; costUsd: number; output: number; toolCalls: number; toolErrors: number; linesWritten: number };
type ArmRun = { turns: Turn[]; checks: Check[] };
type RunState = { task: string; model: string; effort: string; arms: Record<string, ArmRun> };

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, "../../../../..");
const METRICS_PY = join(HERE, "vq-metrics.py");
const BRIEF = join(HERE, "vq-brief.md");

// ---- completeness and fairness ----------------------------------------------

export interface VqStatus {
  errors: string[];
  warnings: string[];
  rows: { task: string; webStack: WebStack; dimension: Dimension; arm: "A" | "B"; turns: number; shots: number; checks: string }[];
  states: Record<string, RunState>;
}

export function vqStatus(R: VqRoundConfig, baseDir = ROOT): VqStatus {
  const st: VqStatus = { errors: [], warnings: [], rows: [], states: {} };
  const err = (s: string) => st.errors.push(s);
  if (!R || typeof R !== "object") return { ...st, errors: ["round config is not an object"] };
  for (const f of ["round", "date", "model", "effort"] as const) if (typeof R[f] !== "string" || !R[f]) err(`round.${f} missing`);
  if (!R.budget || !(R.budget.turnMinutes > 0) || !(R.budget.turns >= 2)) err("round.budget needs turnMinutes > 0 and turns >= 2");
  if (!R.judge || !Number.isInteger(R.judge.seed) || !Array.isArray(R.judge.judges) || !R.judge.judges.length) err("round.judge needs an integer seed and judges[]");
  if (R.judge?.mask && !["none", "both"].includes(R.judge.mask)) err(`round.judge.mask must be "none" or "both"`);
  if (!R.runs || typeof R.runs !== "object" || !Object.keys(R.runs).length) return { ...st, errors: [...st.errors, "round.runs is empty"] };
  for (const c of VQ_CASES) if (!(c.id in R.runs)) st.warnings.push(`case ${c.id} (${c.webStack}, ${c.dimension}) not run: missing from this round`);

  for (const task of Object.keys(R.runs).sort()) {
    const c = getVqCase(task);
    if (!c) { err(`unknown visual-quality case "${task}"`); continue; }
    const dir = resolve(baseDir, R.runs[task]);
    const sp = join(dir, "state.json");
    if (!existsSync(sp)) { err(`${task}: no state.json in ${dir}`); continue; }
    let s: RunState;
    try { s = JSON.parse(readFileSync(sp, "utf8")); } catch (e) { err(`${task}: state.json is not valid JSON (${(e as Error).message})`); continue; }
    if (!s?.arms?.a || !s?.arms?.b) { err(`${task}: state.json must hold both arms a and b`); continue; }
    st.states[task] = s;
    if (s.task !== task) err(`${task}: state.json is for task "${s.task}"`);
    if (s.model !== R.model || s.effort !== R.effort) err(`${task}: ran ${s.model}/${s.effort}, round says ${R.model}/${R.effort}`);
    const expected = [vqBuildPrompt(c), VQ_REVISION_PROMPT];
    for (const arm of ["a", "b"] as const) {
      const run = s.arms[arm];
      const turns = Array.isArray(run.turns) ? run.turns : [];
      if (turns.length !== R.budget.turns) err(`${task} arm ${arm}: ${turns.length} turns, budget is ${R.budget.turns}`);
      turns.forEach((t, i) => {
        if (!t.ok) err(`${task} arm ${arm}: turn ${i + 1} failed`);
        if (expected[i] && !String(t.prompt ?? "").startsWith(expected[i])) err(`${task} arm ${arm}: turn ${i + 1} prompt differs from the matched brief`);
        if (t.ms > R.budget.turnMinutes * 60_000 + 30_000) st.warnings.push(`${task} arm ${arm}: turn ${i + 1} ran past the ${R.budget.turnMinutes}-minute budget`);
      });
      let shots = 0;
      for (const stage of VQ_STAGES) for (const v of VQ_VARIANTS) {
        if (existsSync(join(dir, `arm-${arm}`, vqShotName(stage, v)))) shots++;
        else err(`${task} arm ${arm}: missing ${vqShotName(stage, v)}`);
      }
      const checks = Array.isArray(run.checks) ? run.checks : [];
      const pass = checks.filter((k) => k.pass === true).length;
      st.rows.push({ task, webStack: c.webStack, dimension: c.dimension, arm: arm === "a" ? "A" : "B", turns: turns.length, shots, checks: `${pass}/${checks.filter((k) => k.pass !== null).length}` });
    }
  }
  return st;
}

// ---- prepare -----------------------------------------------------------------

/** mulberry32: small, seeded, deterministic. */
function rng(seed: number) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const VQ_LEAKS: [string, RegExp][] = [
  ["stack leak", /\bReact\b|three\.js|three\.module|esm\.sh|jsdelivr|\bhtm\b|vanilla JavaScript/i],
  ["stage leak", /\brevision\b|refinement pass|\bpre-?refine|\bpost-?refine/i],
  ["arm leak", /\bweb ?stack\b|\barm-[ab]\b/i],
];
const JUDGE_FILE = /^(pair-\d{2}-(left|right)-(wide|narrow)-(light|dark)\.png|pairs\.md|brief-[\w.-]+\.md|scores-[\w.-]+\.json)$/;

export function vqLeaks(judgeDir: string): string[] {
  const out = assertNoBlindnessLeaks(judgeDir);
  for (const f of readdirSync(judgeDir).sort()) {
    if (!JUDGE_FILE.test(f)) out.push(`${f}: unexpected file name in judge dir`);
    if (!f.endsWith(".md")) continue;
    const text = readFileSync(join(judgeDir, f), "utf8");
    for (const [label, re] of VQ_LEAKS) if (re.test(text)) out.push(`${f}: ${label} matched ${re}`);
  }
  return out;
}

export function vqPrepare(o: { R: VqRoundConfig; judgeDir: string; keyPath: string; baseDir?: string; displayDir?: string; force?: boolean }) {
  const { R, judgeDir, keyPath, baseDir = ROOT, force = false } = o;
  const st = vqStatus(R, baseDir);
  if (st.errors.length) throw new Error(`round is incomplete; fix before judging:\n  ${st.errors.join("\n  ")}`);
  assertKeyOutsideJudgeDir(judgeDir, keyPath);
  if (existsSync(judgeDir) && readdirSync(judgeDir).some((f) => f.startsWith("scores-")) && !force) {
    throw new Error(`${judgeDir} already holds judges' scores; pass --force to rebuild`);
  }
  rmSync(judgeDir, { recursive: true, force: true });
  mkdirSync(judgeDir, { recursive: true });
  mkdirSync(dirname(keyPath), { recursive: true });

  const items = Object.keys(R.runs).sort().flatMap((task) => VQ_STAGES.map((stage) => ({ task, stage })));
  const rand = rng(R.judge.seed);
  for (let i = items.length - 1; i > 0; i--) {
    const j = Math.floor(rand() * (i + 1));
    [items[i], items[j]] = [items[j], items[i]];
  }
  const key: VqKey = {};
  const mask = R.judge.mask ?? "none";
  items.forEach((it, i) => {
    const n = String(i + 1).padStart(2, "0");
    const c = getVqCase(it.task)!;
    const left: "A" | "B" = rand() < 0.5 ? "A" : "B";
    key[n] = { task: it.task, stage: it.stage, left, dimension: c.dimension, webStack: c.webStack };
    const dir = resolve(baseDir, R.runs[it.task]);
    for (const side of ["left", "right"] as const) {
      const arm = (side === "left") === (left === "A") ? "a" : "b";
      for (const v of VQ_VARIANTS) {
        const src = join(dir, `arm-${arm}`, vqShotName(it.stage, v));
        const dst = join(judgeDir, `pair-${n}-${side}-${v}.png`);
        if (mask === "both") {
          const r = spawnSync("python3", [METRICS_PY, "mask", src, dst], { encoding: "utf8" });
          if (r.status !== 0) throw new Error(`mask failed: ${r.stderr}`);
        } else copyFileSync(src, dst);
      }
    }
  });
  writeFileSync(keyPath, JSON.stringify(key, null, 1));

  const md = [
    "# Blind visual design judging: pairs",
    "",
    "Each pair shows two independent apps built from the same request by two different setups, each in four views.",
    "",
  ];
  for (const [n, p] of Object.entries(key)) {
    md.push(
      `## Pair ${n}`,
      "",
      `Images: ${(["left", "right"] as const).flatMap((s) => VQ_VARIANTS.map((v) => `\`pair-${n}-${s}-${v}.png\``)).join(", ")}`,
      "",
      `3D view requested: ${p.dimension === "3d" ? "yes" : "no"}`,
      "",
      `Request: ${vqJudgeBrief(getVqCase(p.task)!)}`,
      "",
    );
  }
  writeFileSync(join(judgeDir, "pairs.md"), md.join("\n"));
  const display = o.displayDir ?? judgeDir;
  const tpl = readFileSync(BRIEF, "utf8").replaceAll("{{DIR}}", display).replaceAll("{{COUNT}}", String(items.length));
  const briefs = R.judge.judges.map((j) => {
    const p = join(judgeDir, `brief-${j}.md`);
    writeFileSync(p, tpl.replaceAll("{{JUDGE}}", j));
    return p;
  });
  const leaks = vqLeaks(judgeDir);
  if (leaks.length) throw new Error(`blindness leak in judge bundle:\n  ${leaks.join("\n  ")}`);
  return { key, pairCount: items.length, briefs, warnings: st.warnings };
}

// ---- validate ----------------------------------------------------------------

export function vqValidate(scores: unknown, key: VqKey): { ok: boolean; errors: string[] } {
  const errors: string[] = [];
  if (!scores || typeof scores !== "object" || Array.isArray(scores)) return { ok: false, errors: ["scores must be a JSON object"] };
  const s = scores as Partial<VqScores>;
  if (typeof s.judge !== "string" || !s.judge.trim()) errors.push("missing non-empty string `judge`");
  if (typeof s.overall !== "string" || s.overall.trim().length < 10) errors.push("missing substantive string `overall`");
  if (!s.pairs || typeof s.pairs !== "object") return { ok: false, errors: [...errors, "missing object `pairs`"] };
  for (const id of Object.keys(key).sort()) {
    const p = s.pairs[id] as Partial<VqPair> | undefined;
    const meta = key[id];
    if (!p || typeof p !== "object") { errors.push(`pair ${id}: missing`); continue; }
    if (!["left", "right", "tie"].includes(p.preferred as string)) errors.push(`pair ${id}: preferred must be "left" | "right" | "tie"`);
    if (p.preferred === "tie" ? p.margin !== 0 : !(Number.isInteger(p.margin) && p.margin! >= 1 && p.margin! <= 3)) {
      errors.push(`pair ${id}: margin must be 0 for a tie, else an integer 1..3`);
    }
    if (typeof p.reason !== "string" || !p.reason.trim()) errors.push(`pair ${id}: missing reason`);
    for (const sideName of ["left", "right"] as const) {
      const side = p[sideName] as Record<string, unknown> | undefined;
      if (!side || typeof side !== "object") { errors.push(`pair ${id}.${sideName}: missing side`); continue; }
      for (const ax of VQ_AXES) {
        const v = side[ax];
        if (ax === "three_d" && meta.dimension === "2d") {
          if (v !== null) errors.push(`pair ${id}.${sideName}.three_d: must be null (no 3D view requested)`);
        } else if (!(typeof v === "number" && Number.isInteger(v) && v >= 1 && v <= 5)) {
          errors.push(`pair ${id}.${sideName}.${ax}: must be an integer 1..5`);
        }
      }
      const d = side.defects;
      if (!Array.isArray(d)) { errors.push(`pair ${id}.${sideName}.defects: must be an array`); continue; }
      d.forEach((x: any, i) => {
        const at = `pair ${id}.${sideName}.defects[${i}]`;
        if (!x || typeof x !== "object") return errors.push(`${at}: must be an object`);
        if (!VIEWS.includes(x.view)) errors.push(`${at}.view: must be one of ${VIEWS.join(", ")}`);
        if (!VQ_AXES.includes(x.axis)) errors.push(`${at}.axis: unknown axis "${x.axis}"`);
        if (!SEVERITIES.includes(x.severity)) errors.push(`${at}.severity: must be minor | major | blocking`);
        for (const f of ["issue", "fix"]) if (typeof x[f] !== "string" || !x[f].trim()) errors.push(`${at}.${f}: must be a non-empty string`);
      });
    }
  }
  for (const extra of Object.keys(s.pairs)) if (!key[extra]) errors.push(`pair ${extra}: not in key`);
  return { ok: errors.length === 0, errors };
}

/** Parse and validate a scores file's text; malformed JSON is an error, not a crash. */
export function vqValidateText(text: string, key: VqKey) {
  let parsed: unknown;
  try { parsed = JSON.parse(text); } catch (e) { return { ok: false, errors: [`not valid JSON: ${(e as Error).message}`], parsed: null }; }
  return { ...vqValidate(parsed, key), parsed };
}

// ---- unblind -----------------------------------------------------------------

const mean = (xs: number[]) => (xs.length ? xs.reduce((a, b) => a + b, 0) / xs.length : NaN);
const f2 = (v: number) => (Number.isNaN(v) ? "–" : v.toFixed(2));
const sgn = (v: number) => (Number.isNaN(v) ? "–" : `${v > 0 ? "+" : ""}${v.toFixed(2)}`);
const cell = (s: string) => s.replace(/\|/g, "\\|").replace(/\n+/g, " ");
const nums = (xs: (number | null | undefined)[]) => xs.filter((v): v is number => typeof v === "number");
const composite = (s: VqSide) => mean(nums(VQ_QUALITY_AXES.map((a) => s[a])));

export function vqUnblind(o: { R: VqRoundConfig; judgeDir: string; keyPath: string; outDir: string; baseDir?: string }) {
  const { R, judgeDir, keyPath, outDir, baseDir = ROOT } = o;
  const st = vqStatus(R, baseDir);
  if (st.errors.length) throw new Error(`round is incomplete:\n  ${st.errors.join("\n  ")}`);
  const key = JSON.parse(readFileSync(keyPath, "utf8")) as VqKey;
  const J = R.judge.judges;
  const scores: Record<string, VqScores> = {};
  for (const j of J) {
    const p = join(judgeDir, `scores-${j}.json`);
    if (!existsSync(p)) throw new Error(`missing judge scores: ${p}`);
    const v = vqValidateText(readFileSync(p, "utf8"), key);
    if (!v.ok) throw new Error(`invalid judge scores in ${p}:\n  ${v.errors.join("\n  ")}`);
    scores[j] = v.parsed as VqScores;
  }
  const side = (j: string, n: string, arm: "A" | "B") => scores[j].pairs[n][key[n].left === arm ? "left" : "right"];
  const prefArm = (j: string, n: string): "A" | "B" | "tie" => {
    const p = scores[j].pairs[n].preferred;
    return p === "tie" ? "tie" : p === "left" ? key[n].left : key[n].left === "A" ? "B" : "A";
  };
  const ids = Object.keys(key).sort((a, b) => {
    const p = key[a], q = key[b];
    return p.task.localeCompare(q.task) || VQ_STAGES.indexOf(p.stage) - VQ_STAGES.indexOf(q.stage);
  });
  const byStage = (stage: VqStage) => ids.filter((n) => key[n].stage === stage);
  const tally = (j: string, sub: string[]) => {
    const t = { A: 0, B: 0, tie: 0 };
    for (const n of sub) t[prefArm(j, n)]++;
    return t;
  };
  const fmtT = (t: { A: number; B: number; tie: number }) => `${t.A} / ${t.B} / ${t.tie}`;

  const L: string[] = [];
  const summary: Record<string, unknown> = { round: R.round, synthetic: !!R.synthetic, judges: J, pairs: ids.length };
  L.push(`# ${R.round}: visual-quality benchmark (Iron vs web stacks)`, "");
  if (R.synthetic) {
    L.push(
      "> **SYNTHETIC FIXTURE.** Images, scores and run states were generated offline to test the pipeline. Nothing below is evidence about Iron's or any web stack's visual quality.",
      "",
    );
  }
  L.push(
    `Generated by \`code-bench/creative/vq.ts unblind\`. Model ${R.model} at ${R.effort} effort for both arms, ${R.budget.turns} turns of at most ${R.budget.turnMinutes} min each. ${J.length} blind judge(s) (${J.join(", ")}), ${ids.length} pairs, seed ${R.judge.seed}, mask ${R.judge.mask ?? "none"}; Iron on the left in ${ids.filter((n) => key[n].left === "B").length} of ${ids.length}.`,
    "",
    "A = the web arm, built with the stack named per case; B = Iron. Quality comes only from the blind judges' screenshots; functional checks and effort are measured separately below and are not folded into any quality number.",
    "",
    "## Completeness",
    "",
    "| Case | Stack | Dim | Arm | Turns | Captures | Functional checks |",
    "|---|---|---|---|---|---|---|",
    ...st.rows.map((r) => `| ${r.task} | ${r.webStack} | ${r.dimension} | ${r.arm} | ${r.turns} | ${r.shots}/8 | ${r.checks} |`),
    "",
    ...(st.warnings.length ? ["Not run or out of budget:", "", ...st.warnings.map((w) => `- ${w}`), ""] : ["All cases ran within budget.", ""]),
  );

  // Preferences
  L.push("## Preferences (A / B / tie)", "", `| Subset | ${J.join(" | ")} |`, `|---|${J.map(() => "---").join("|")}|`);
  const subsets: [string, string[]][] = [
    ["post-refinement, all", byStage("after")],
    ["pre-refinement, all", byStage("before")],
    ...(["html", "react", "three"] as const).map((s) => [`post, stack ${s}`, byStage("after").filter((n) => key[n].webStack === s)] as [string, string[]]),
    ...(["2d", "3d"] as const).map((d) => [`post, ${d}`, byStage("after").filter((n) => key[n].dimension === d)] as [string, string[]]),
  ];
  const prefSummary: Record<string, Record<string, unknown>> = {};
  for (const [label, sub] of subsets) {
    if (!sub.length) continue;
    L.push(`| ${label} | ${J.map((j) => fmtT(tally(j, sub))).join(" | ")} |`);
    prefSummary[label] = Object.fromEntries(J.map((j) => [j, tally(j, sub)]));
  }
  summary.preferences = prefSummary;
  if (J.length > 1) {
    const agree = ids.filter((n) => new Set(J.map((j) => prefArm(j, n))).size === 1).length;
    L.push("", `Judges agree on ${agree} of ${ids.length} pairs (a tie counts as its own answer).`);
    summary.agreement = agree / ids.length;
  }
  L.push("", "| Pair | Case | Stage | " + J.map((j) => `${j} (margin)`).join(" | ") + " |", `|---|---|---|${J.map(() => "---").join("|")}|`);
  for (const n of ids) L.push(`| ${n} | ${key[n].task} | ${key[n].stage} | ${J.map((j) => { const a = prefArm(j, n); return a === "tie" ? "tie" : `${a} (${scores[j].pairs[n].margin})`; }).join(" | ")} |`);

  // Per axis
  const axisRows = (stage: VqStage) => {
    const sub = byStage(stage);
    const rows: string[] = [`| Axis | ${J.map((j) => `A (${j}) | B (${j}) | A>B / B>A / =`).join(" | ")} |`, `|---|${J.map(() => "---|---|---").join("|")}|`];
    const out: Record<string, unknown> = {};
    for (const ax of VQ_AXES) {
      const cells = J.map((j) => {
        let w = 0, l = 0, t = 0;
        const a: number[] = [], b: number[] = [];
        for (const n of sub) {
          const x = side(j, n, "A")[ax], y = side(j, n, "B")[ax];
          if (typeof x === "number") a.push(x);
          if (typeof y === "number") b.push(y);
          if (typeof x === "number" && typeof y === "number") x > y ? w++ : x < y ? l++ : t++;
        }
        out[`${ax}:${j}`] = { A: mean(a), B: mean(b), AoverB: w, BoverA: l, ties: t };
        return `${f2(mean(a))} | ${f2(mean(b))} | ${w} / ${l} / ${t}`;
      });
      rows.push(`| ${ax.replace(/_/g, " ")} | ${cells.join(" | ")} |`);
    }
    return { rows, out };
  };
  const post = axisRows("after"), pre = axisRows("before");
  L.push("", "## Per-axis scores, post-refinement (1–5; per-pair side comparisons with ties)", "", ...post.rows, "", "## Per-axis scores, pre-refinement", "", ...pre.rows);
  summary.axes = { after: post.out, before: pre.out };

  // Refinement gains
  const cases = Object.keys(R.runs).sort();
  const pairOf = (task: string, stage: VqStage) => ids.find((n) => key[n].task === task && key[n].stage === stage)!;
  L.push("", "## Refinement gains (post − pre, same case, same judge)", "", `| Axis | ${J.map((j) => `A (${j}) | B (${j})`).join(" | ")} |`, `|---|${J.map(() => "---|---").join("|")}|`);
  const gains: Record<string, unknown> = {};
  for (const ax of [...VQ_AXES, "composite" as const]) {
    L.push(`| ${ax.replace(/_/g, " ")} | ${J.map((j) => (["A", "B"] as const).map((arm) => {
      const d = cases.flatMap((t) => {
        const b = side(j, pairOf(t, "before"), arm), a = side(j, pairOf(t, "after"), arm);
        const x = ax === "composite" ? composite(b) : b[ax], y = ax === "composite" ? composite(a) : a[ax];
        return typeof x === "number" && typeof y === "number" && !Number.isNaN(x) && !Number.isNaN(y) ? [y - x] : [];
      });
      gains[`${ax}:${j}:${arm}`] = mean(d);
      return sgn(mean(d));
    }).join(" | ")).join(" | ")} |`);
  }
  summary.gains = gains;
  L.push("", "Composite = mean of all scored axes except requests visible. Per case (improved / unchanged / worse composite):", "");
  for (const j of J) for (const arm of ["A", "B"] as const) {
    let up = 0, same = 0, down = 0;
    for (const t of cases) {
      const d = composite(side(j, pairOf(t, "after"), arm)) - composite(side(j, pairOf(t, "before"), arm));
      Math.abs(d) < 1e-9 ? same++ : d > 0 ? up++ : down++;
    }
    L.push(`- ${j}, ${arm}: ${up} / ${same} / ${down}`);
  }

  // Defects
  L.push("", "## Actionable defects (unblinded)", "");
  const defectSummary: Record<string, unknown> = {};
  for (const arm of ["A", "B"] as const) {
    const all = (stage: VqStage) => J.flatMap((j) => byStage(stage).flatMap((n) => side(j, n, arm).defects.map((d) => ({ ...d, j, task: key[n].task }))));
    const pre = all("before"), postD = all("after");
    const count = (xs: typeof pre, sev: string) => xs.filter((d) => d.severity === sev).length;
    L.push(
      `### ${arm === "A" ? "A (web)" : "B (Iron)"}: ${pre.length} pre-refinement → ${postD.length} post-refinement (blocking ${count(pre, "blocking")} → ${count(postD, "blocking")}, major ${count(pre, "major")} → ${count(postD, "major")})`,
      "",
    );
    const byAxis: Record<string, number> = {};
    for (const d of postD) byAxis[d.axis] = (byAxis[d.axis] ?? 0) + 1;
    if (postD.length) L.push(`Remaining by axis: ${Object.entries(byAxis).sort((a, b) => b[1] - a[1]).map(([a, k]) => `${a} ${k}`).join(", ")}`, "");
    for (const d of [...postD].sort((x, y) => SEVERITIES.indexOf(y.severity) - SEVERITIES.indexOf(x.severity))) {
      L.push(`- **${d.severity}** ${d.task} [${d.view}, ${d.axis}] (${d.j}): ${cell(d.issue)} → fix: ${cell(d.fix)}`);
    }
    if (!postD.length) L.push("- none reported post-refinement");
    L.push("");
    defectSummary[arm] = { before: pre.length, after: postD.length, byAxis };
  }
  summary.defects = defectSummary;

  // Functional (separate from quality)
  L.push("## Functional checks (harness, not judges)", "", "| Case | Arm | Passed | Failed checks |", "|---|---|---|---|");
  const fn: Record<string, unknown> = {};
  for (const t of cases) for (const arm of ["a", "b"] as const) {
    const ch = st.states[t].arms[arm].checks ?? [];
    const scored = ch.filter((k) => k.pass !== null);
    const failed = ch.filter((k) => k.pass === false);
    fn[`${t}:${arm}`] = { pass: scored.length - failed.length, of: scored.length };
    L.push(`| ${t} | ${arm.toUpperCase()} | ${scored.length - failed.length}/${scored.length} | ${failed.map((k) => cell(`${k.step}: ${k.name} (${k.detail})`)).join("; ") || "–"} |`);
  }
  summary.functional = fn;

  // Effort (separate)
  L.push("", "## Effort (separate from quality)", "", "| Case | Arm | Build $ | Refine $ | Total $ | Minutes | Output tokens | Tool calls (errors) | Lines written |", "|---|---|---|---|---|---|---|---|---|");
  const eff: Record<string, { cost: number; ms: number }> = {};
  for (const t of cases) for (const arm of ["a", "b"] as const) {
    const ts = st.states[t].arms[arm].turns;
    const sum = (f: (x: Turn) => number) => ts.reduce((a, x) => a + (f(x) || 0), 0);
    const cost = sum((x) => x.costUsd), ms = sum((x) => x.ms);
    const e = (eff[arm] ??= { cost: 0, ms: 0 });
    e.cost += cost; e.ms += ms;
    L.push(`| ${t} | ${arm.toUpperCase()} | ${(ts[0]?.costUsd ?? 0).toFixed(2)} | ${(ts[1]?.costUsd ?? 0).toFixed(2)} | ${cost.toFixed(2)} | ${(ms / 60000).toFixed(1)} | ${sum((x) => x.output)} | ${sum((x) => x.toolCalls)} (${sum((x) => x.toolErrors)}) | ${sum((x) => x.linesWritten)} |`);
  }
  if (eff.a && eff.b) L.push("", `Iron / web: cost ${(eff.b.cost / (eff.a.cost || NaN)).toFixed(2)}×, wall clock ${(eff.b.ms / (eff.a.ms || NaN)).toFixed(2)}×.`);
  summary.effort = eff;

  L.push("", "## Reasons, unblinded", "");
  for (const n of ids) {
    L.push(`**Pair ${n}, ${key[n].task} (${key[n].webStack}, ${key[n].dimension}), ${key[n].stage}** (left = ${key[n].left})`, "");
    for (const j of J) L.push(`- ${j}: ${cell(scores[j].pairs[n].reason)}`);
    L.push("");
  }
  L.push("## Overall, in each judge's words", "", ...J.map((j) => `- ${j}: ${cell(scores[j].overall)}`), "");
  L.push(
    "## Limits of this report",
    "",
    "- Judges see static captures only: motion, hover cues and drag feel are not judged (the functional checks cover live drags and Cmd+Z).",
    "- Appearance and width heuristics (`vq-metrics.py`) are proxies; a failure is a prompt to look, not a verdict.",
    "- The web arm's handle finder sees SVG and `data-*` elements only, so canvas or WebGL handles can read as missing in the functional check.",
    ...(R.synthetic ? ["- This round is synthetic: it proves only that the pipeline runs end to end."] : []),
  );

  const jd = join(outDir, "judging");
  mkdirSync(jd, { recursive: true });
  copyFileSync(keyPath, join(jd, "key.json"));
  copyFileSync(join(judgeDir, "pairs.md"), join(jd, "pairs.md"));
  for (const j of J) for (const f of [`brief-${j}.md`, `scores-${j}.json`]) copyFileSync(join(judgeDir, f), join(jd, f));
  const markdown = L.join("\n") + "\n";
  const reportPath = join(outDir, "vq-report.md");
  writeFileSync(reportPath, markdown);
  writeFileSync(join(outDir, "vq-summary.json"), JSON.stringify(summary, (_k, v) => (typeof v === "number" && Number.isNaN(v) ? null : v), 1));
  return { reportPath, markdown, summary };
}

// ---- CLI ---------------------------------------------------------------------

if (import.meta.main) {
  const args = process.argv.slice(2);
  const cmd = args[0];
  const flag = (k: string, d: string) => { const i = args.indexOf(k); return i > 0 ? args[i + 1] : d; };
  const load = (p: string) => JSON.parse(readFileSync(resolve(p), "utf8")) as VqRoundConfig;
  try {
    if (!cmd || cmd === "-h" || cmd === "--help") {
      console.log(readFileSync(fileURLToPath(import.meta.url), "utf8").split("\n").slice(2, 12).map((l) => l.replace(/^ \* ?/, "")).join("\n"));
    } else if (cmd === "status") {
      const st = vqStatus(load(args[1]));
      for (const r of st.rows) console.log(`${r.task.padEnd(20)} ${r.webStack.padEnd(6)} ${r.dimension} ${r.arm} turns ${r.turns} captures ${r.shots}/8 checks ${r.checks}`);
      for (const w of st.warnings) console.log(`warning: ${w}`);
      for (const e of st.errors) console.error(`error: ${e}`);
      console.log(st.errors.length ? `INCOMPLETE (${st.errors.length} errors)` : "COMPLETE");
      process.exit(st.errors.length ? 1 : 0);
    } else if (cmd === "prepare" || cmd === "unblind") {
      const R = load(args[1]);
      const judgeDir = resolve(flag("--judge-dir", join(ROOT, ".agents/judge", R.round)));
      const keyPath = resolve(flag("--key-path", join(ROOT, ".agents/judge-keys", `${R.round}.json`)));
      if (cmd === "prepare") {
        const r = vqPrepare({ R, judgeDir, keyPath, displayDir: relative(ROOT, judgeDir) || judgeDir, force: args.includes("--force") });
        for (const w of r.warnings) console.log(`warning: ${w}`);
        console.log(`prepared ${r.pairCount} blind pairs in ${judgeDir} (key: ${keyPath})\nbriefs: ${r.briefs.join(", ")}`);
      } else {
        const r = vqUnblind({ R, judgeDir, keyPath, outDir: resolve(flag("--out-dir", dirname(resolve(args[1])))) });
        console.log(`wrote ${r.reportPath}`);
      }
    } else if (cmd === "validate") {
      const key = JSON.parse(readFileSync(resolve(args[2]), "utf8")) as VqKey;
      const r = vqValidateText(readFileSync(resolve(args[1]), "utf8"), key);
      if (!r.ok) { console.error("INVALID judge scores:\n  " + r.errors.join("\n  ")); process.exit(1); }
      console.log(`VALID judge scores for ${Object.keys(key).length} pairs`);
    } else {
      console.error(`unknown command: ${cmd}`);
      process.exit(2);
    }
  } catch (e) {
    console.error(e instanceof Error ? e.message : String(e));
    process.exit(1);
  }
}
