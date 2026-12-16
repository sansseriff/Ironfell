#!/usr/bin/env bun
/**
 * Opt-in blind judging pipeline for creative visual-competition and
 * novel-interaction invention benchmark rounds.
 *
 * Reuses `../images.py` for deterministic seeded shuffling and Iron chrome
 * masking, keeps `key.json` strictly outside the judge directory, verifies
 * zero blindness leaks in generated briefs/pairs, validates judge JSON outputs,
 * and unblinds results with per-track (`visual-competition` vs
 * `novel-interaction`) and 9-axis (6 baseline + 3 creative) summaries.
 *
 * Usage:
 *   bun judge.ts prepare  <roundJson> [--judge-dir <dir>] [--key-path <file>] [--force]
 *   bun judge.ts validate <scoresJson> <keyJson>
 *   bun judge.ts unblind  <roundJson> [--judge-dir <dir>] [--key-path <file>] [--out-dir <dir>]
 */
import { spawnSync } from "node:child_process";
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  readFileSync,
  readdirSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { getCreativeCase, promptsForCase, type CreativeTrack } from "./tasks";

export const BASELINE_AXES = [
  "legibility",
  "colour_semantics",
  "explanatory_value",
  "finish",
  "three_d",
  "requests_visible",
] as const;

export const CREATIVE_AXES = [
  "visual_craft",
  "interaction_invention",
  "interaction_clarity",
] as const;

export const ALL_AXES = [...BASELINE_AXES, ...CREATIVE_AXES] as const;
export const NULLABLE_AXES = new Set<string>([
  "three_d",
  "interaction_invention",
  "interaction_clarity",
]);
export const QUALITY_AXES = ALL_AXES.filter((a) => a !== "requests_visible");

export type AxisName = (typeof ALL_AXES)[number];

export interface CreativeRoundConfig {
  round: string;
  date: string;
  model: string;
  effort: string;
  /** Map from creative case ID (in `CREATIVE_CASES`) to its run directory path. */
  runs: Record<string, string>;
  judge: {
    seed: number;
    judges: string[];
    turns?: Record<string, number[]>;
  };
}

export interface BlindKeyEntry {
  task: string;
  track: CreativeTrack;
  turn: number;
  left: "A" | "B";
  interactionStep?: string;
}

export type BlindKey = Record<string, BlindKeyEntry>;

export interface SideScore {
  legibility: number;
  colour_semantics: number;
  explanatory_value: number;
  finish: number;
  three_d: number | null;
  requests_visible: number;
  visual_craft: number;
  interaction_invention: number | null;
  interaction_clarity: number | null;
  toolkit_limits: string[];
  author_choices: string[];
  invented_mechanisms: string[];
}

export interface PairScore {
  left: SideScore;
  right: SideScore;
  preferred: "left" | "right" | "tie";
  margin: number;
  reason: string;
}

export interface JudgeScoreFile {
  judge: string;
  pairs: Record<string, PairScore>;
  overall: string;
}

const CREATIVE_DIR = dirname(fileURLToPath(import.meta.url));
const CODE_BENCH_DIR = resolve(CREATIVE_DIR, "..");
const IMAGES_PY = join(CODE_BENCH_DIR, "images.py");
const BRIEF_TEMPLATE = join(CREATIVE_DIR, "judge-brief.md");

const cell = (s: string) => s.replace(/\|/g, "\\|").replace(/\n+/g, " ");
const mean = (xs: number[]) => (xs.length ? xs.reduce((a, b) => a + b, 0) / xs.length : NaN);
const f2 = (v: number) => (Number.isNaN(v) ? "–" : v.toFixed(2));

export function assertKeyOutsideJudgeDir(judgeDir: string, keyPath: string) {
  const rel = relative(resolve(judgeDir), resolve(keyPath));
  if (!rel.startsWith("..") && rel !== "") {
    throw new Error(
      `Blindness invariant violated: keyPath (${keyPath}) must lie outside judgeDir (${judgeDir})`,
    );
  }
  if (rel === "") {
    throw new Error(`Blindness invariant violated: keyPath equals judgeDir (${judgeDir})`);
  }
}

function runPython(args: string[]) {
  const r = spawnSync("python3", args, { encoding: "utf8" });
  if (r.status !== 0) {
    throw new Error(`python3 ${args[0]} failed: ${(r.stderr ?? "").trim()}`);
  }
}

/** Mask Arm B Chrome on an arbitrary interaction frame using `../images.py`'s `mask_iron`. */
function copyWithOptionalIronMask(src: string, dst: string, isArmB: boolean) {
  if (!isArmB) {
    copyFileSync(src, dst);
    return;
  }
  const py = [
    "import sys",
    `sys.path.insert(0, ${JSON.stringify(CODE_BENCH_DIR)})`,
    "from PIL import Image",
    "import images",
    `im = Image.open(${JSON.stringify(src)}).convert('RGB')`,
    "images.mask_iron(im).save(" + JSON.stringify(dst) + ")",
  ].join("; ");
  runPython(["-c", py]);
}

/**
 * Scan generated blind-judging text files for unresolved placeholders or
 * arm-identity leaks ("Iron", "Arm A", "Arm B", "standalone HTML").
 */
export function assertNoBlindnessLeaks(judgeDir: string): string[] {
  const errors: string[] = [];
  const leakPatterns: [string, RegExp][] = [
    ["unresolved template placeholder", /\{\{[A-Z_]+\}\}/],
    ["arm label leak", /\bArm\s+[AB]\b/i],
    ["Iron identity leak", /\bIron\b/],
    ["HTML arm leak", /\bstandalone\s+HTML\b/i],
    ["judge-keys path leak", /judge-keys/i],
  ];
  for (const file of readdirSync(judgeDir).sort()) {
    if (!file.endsWith(".md")) continue;
    const text = readFileSync(join(judgeDir, file), "utf8");
    for (const [label, re] of leakPatterns) {
      if (re.test(text)) {
        errors.push(`${file}: ${label} matched ${re}`);
      }
    }
  }
  return errors;
}

export interface PrepareOptions {
  roundConfig: CreativeRoundConfig;
  /** Base directory for resolving relative run paths in `roundConfig.runs`. */
  baseDir: string;
  judgeDir: string;
  keyPath: string;
  /** Display path shown inside `brief-*.md` (defaults to `judgeDir`). */
  displayDir?: string;
  force?: boolean;
}

export function prepareBlindBundle(opts: PrepareOptions): {
  key: BlindKey;
  pairCount: number;
  briefPaths: string[];
} {
  const { roundConfig: R, baseDir, judgeDir, keyPath, force = false } = opts;
  assertKeyOutsideJudgeDir(judgeDir, keyPath);

  if (
    existsSync(judgeDir) &&
    readdirSync(judgeDir).some((f) => f.startsWith("scores-")) &&
    !force
  ) {
    throw new Error(`${judgeDir} already holds judges' scores; pass --force to rebuild`);
  }

  rmSync(judgeDir, { recursive: true, force: true });
  mkdirSync(judgeDir, { recursive: true });
  mkdirSync(dirname(keyPath), { recursive: true });

  const items: {
    task: string;
    track: CreativeTrack;
    turn: number;
    a: string;
    b: string;
    interactionStep?: string;
    beforeA?: string;
    afterA?: string;
    beforeB?: string;
    afterB?: string;
  }[] = [];

  for (const task of Object.keys(R.runs).sort()) {
    const c = getCreativeCase(task);
    if (!c) throw new Error(`Unknown creative case in round.runs: "${task}"`);
    const runDir = resolve(baseDir, R.runs[task]);
    const turns = [...new Set(R.judge.turns?.[task] ?? [...c.judgeTurns])].sort((p, q) => p - q);
    for (const turn of turns) {
      const a = join(runDir, "arm-a", `turn-${turn}.png`);
      const b = join(runDir, "arm-b", `turn-${turn}.png`);
      if (!existsSync(a)) throw new Error(`Missing Arm A screenshot: ${a}`);
      if (!existsSync(b)) throw new Error(`Missing Arm B screenshot: ${b}`);

      // Attach paired human interaction before/after frames when present for this turn.
      const candidateStep = c.judgeInteractionSteps[turn - 1];
      let interactionStep: string | undefined;
      let beforeA: string | undefined;
      let afterA: string | undefined;
      let beforeB: string | undefined;
      let afterB: string | undefined;
      if (candidateStep) {
        const bA = join(runDir, "arm-a", `human-${candidateStep}-before.png`);
        const aA = join(runDir, "arm-a", `human-${candidateStep}-after.png`);
        const bB = join(runDir, "arm-b", `human-${candidateStep}-before.png`);
        const aB = join(runDir, "arm-b", `human-${candidateStep}-after.png`);
        if (existsSync(bA) && existsSync(aA) && existsSync(bB) && existsSync(aB)) {
          interactionStep = candidateStep;
          beforeA = bA;
          afterA = aA;
          beforeB = bB;
          afterB = aB;
        }
      }
      items.push({ task, track: c.track, turn, a, b, interactionStep, beforeA, afterA, beforeB, afterB });
    }
  }

  const specPath = join(dirname(keyPath), `${R.round}-creative-spec.json`);
  writeFileSync(
    specPath,
    JSON.stringify({ seed: R.judge.seed, items: items.map(({ task, turn, a, b }) => ({ task, turn, a, b })) }),
  );
  runPython([IMAGES_PY, "pairs", specPath, judgeDir, keyPath]);

  const rawKey = JSON.parse(readFileSync(keyPath, "utf8")) as Record<
    string,
    { task: string; turn: number; left: "A" | "B" }
  >;
  const itemLookup = new Map(items.map((it) => [`${it.task}:${it.turn}`, it]));

  const key: BlindKey = {};
  for (const [n, entry] of Object.entries(rawKey)) {
    const it = itemLookup.get(`${entry.task}:${entry.turn}`)!;
    key[n] = {
      task: entry.task,
      track: it.track,
      turn: entry.turn,
      left: entry.left,
      ...(it.interactionStep ? { interactionStep: it.interactionStep } : {}),
    };
    if (it.interactionStep && it.beforeA && it.afterA && it.beforeB && it.afterB) {
      const leftIsA = entry.left === "A";
      copyWithOptionalIronMask(leftIsA ? it.beforeA : it.beforeB, join(judgeDir, `pair-${n}-left-before.png`), !leftIsA);
      copyWithOptionalIronMask(leftIsA ? it.afterA : it.afterB, join(judgeDir, `pair-${n}-left-after.png`), !leftIsA);
      copyWithOptionalIronMask(leftIsA ? it.beforeB : it.beforeA, join(judgeDir, `pair-${n}-right-before.png`), leftIsA);
      copyWithOptionalIronMask(leftIsA ? it.afterB : it.afterA, join(judgeDir, `pair-${n}-right-after.png`), leftIsA);
    }
  }
  writeFileSync(keyPath, JSON.stringify(key, null, 2));

  // Build neutral pairs.md (zero arm/toolkit identity leaks)
  const md: string[] = [
    "# Blind visual & novel-interaction judging: pairs",
    "",
    "Each pair shows two independent apps built from the same requests by two different agent setups. Requests so far are listed oldest first; the primary screenshots show the state after the last listed request.",
    "",
  ];
  for (const [n, p] of Object.entries(key).sort(([a], [b]) => a.localeCompare(b))) {
    const imageList = [`\`pair-${n}-left.png\``, `\`pair-${n}-right.png\``];
    if (p.interactionStep) {
      imageList.push(
        `\`pair-${n}-left-before.png\``,
        `\`pair-${n}-left-after.png\``,
        `\`pair-${n}-right-before.png\``,
        `\`pair-${n}-right-after.png\``,
      );
    }
    md.push(
      `## Pair ${n}`,
      "",
      `Track: \`${p.track}\``,
      `Images: ${imageList.join(", ")}`,
      "",
      "Requests:",
      ...promptsForCase(p.task)
        .slice(0, p.turn)
        .map((t, i) => `${i + 1}. ${t}`),
      "",
    );
  }
  md.push("Grey rectangles are masked chrome areas; ignore them.");
  writeFileSync(join(judgeDir, "pairs.md"), md.join("\n") + "\n");

  const displayDir = opts.displayDir ?? judgeDir;
  const tpl = readFileSync(BRIEF_TEMPLATE, "utf8")
    .replaceAll("{{DIR}}", displayDir)
    .replaceAll("{{COUNT}}", String(Object.keys(key).length));
  const briefPaths: string[] = [];
  for (const j of R.judge.judges) {
    const bp = join(judgeDir, `brief-${j}.md`);
    writeFileSync(bp, tpl.replaceAll("{{JUDGE}}", j));
    briefPaths.push(bp);
  }

  const leaks = assertNoBlindnessLeaks(judgeDir);
  if (leaks.length) {
    throw new Error(`Blindness leak detected in generated judge bundle:\n  ${leaks.join("\n  ")}`);
  }

  return { key, pairCount: Object.keys(key).length, briefPaths };
}

export function validateJudgeScores(
  scores: unknown,
  key: BlindKey,
): { ok: boolean; errors: string[] } {
  const errors: string[] = [];
  if (!scores || typeof scores !== "object") {
    return { ok: false, errors: ["scores payload must be a JSON object"] };
  }
  const s = scores as Partial<JudgeScoreFile>;
  if (typeof s.judge !== "string" || !s.judge.trim()) {
    errors.push("missing non-empty string field `judge`");
  }
  if (typeof s.overall !== "string" || s.overall.trim().length < 10) {
    errors.push("missing substantive string field `overall`");
  }
  if (!s.pairs || typeof s.pairs !== "object") {
    return { ok: false, errors: [...errors, "missing object field `pairs`"] };
  }

  const expectedIds = Object.keys(key).sort();
  for (const id of expectedIds) {
    const pair = s.pairs[id];
    const meta = key[id];
    if (!pair) {
      errors.push(`pair ${id}: missing from scores.pairs`);
      continue;
    }
    if (!["left", "right", "tie"].includes(pair.preferred)) {
      errors.push(`pair ${id}: preferred must be "left" | "right" | "tie"`);
    }
    if (pair.preferred === "tie") {
      if (typeof pair.margin !== "number" || pair.margin < 0 || pair.margin > 3) {
        errors.push(`pair ${id}: margin must be 0..3 when tie`);
      }
    } else if (!Number.isInteger(pair.margin) || pair.margin < 1 || pair.margin > 3) {
      errors.push(`pair ${id}: margin must be integer 1..3 when preferred is "${pair.preferred}"`);
    }
    if (typeof pair.reason !== "string" || !pair.reason.trim()) {
      errors.push(`pair ${id}: missing non-empty reason`);
    }

    for (const sideName of ["left", "right"] as const) {
      const side = pair[sideName] as unknown as Record<string, unknown> | undefined;
      if (!side || typeof side !== "object") {
        errors.push(`pair ${id}.${sideName}: missing side object`);
        continue;
      }
      for (const ax of ALL_AXES) {
        const val = side[ax];
        if (val === null) {
          if (!NULLABLE_AXES.has(ax)) {
            errors.push(`pair ${id}.${sideName}.${ax}: non-nullable axis cannot be null`);
          } else if (
            meta.track === "novel-interaction" &&
            (ax === "interaction_invention" || ax === "interaction_clarity")
          ) {
            errors.push(
              `pair ${id}.${sideName}.${ax}: must be scored 1..5 (not null) for novel-interaction pair`,
            );
          }
        } else if (typeof val !== "number" || !Number.isInteger(val) || val < 1 || val > 5) {
          errors.push(`pair ${id}.${sideName}.${ax}: must be integer 1..5${NULLABLE_AXES.has(ax) ? " or null" : ""}`);
        }
      }
      for (const listField of ["toolkit_limits", "author_choices", "invented_mechanisms"] as const) {
        const arr = side[listField];
        if (!Array.isArray(arr) || arr.some((x) => typeof x !== "string")) {
          errors.push(`pair ${id}.${sideName}.${listField}: must be string[]`);
        }
      }
    }
  }

  for (const extra of Object.keys(s.pairs)) {
    if (!key[extra]) errors.push(`pair ${extra}: unexpected pair id not present in key`);
  }

  return { ok: errors.length === 0, errors };
}

export interface UnblindOptions {
  roundConfig: CreativeRoundConfig;
  judgeDir: string;
  keyPath: string;
  outDir: string;
}

export function unblindBundle(opts: UnblindOptions): {
  reportPath: string;
  markdown: string;
} {
  const { roundConfig: R, judgeDir, keyPath, outDir } = opts;
  const key = JSON.parse(readFileSync(keyPath, "utf8")) as BlindKey;
  const scores: Record<string, JudgeScoreFile> = {};
  for (const j of R.judge.judges) {
    const p = join(judgeDir, `scores-${j}.json`);
    const parsed = JSON.parse(readFileSync(p, "utf8"));
    const check = validateJudgeScores(parsed, key);
    if (!check.ok) {
      throw new Error(`Invalid judge scores in ${p}:\n  ${check.errors.join("\n  ")}`);
    }
    scores[j] = parsed as JudgeScoreFile;
  }

  const jd = join(outDir, "judging");
  mkdirSync(jd, { recursive: true });
  copyFileSync(keyPath, join(jd, "key.json"));
  copyFileSync(join(judgeDir, "pairs.md"), join(jd, "pairs.md"));
  for (const j of R.judge.judges) {
    for (const f of [`brief-${j}.md`, `scores-${j}.json`]) {
      copyFileSync(join(judgeDir, f), join(jd, f));
    }
  }

  const order = Object.entries(key).sort(
    ([, p], [, q]) => p.track.localeCompare(q.track) || p.task.localeCompare(q.task) || p.turn - q.turn,
  );
  const armOf = (n: string, side: "left" | "right") =>
    side === "left" ? key[n].left : key[n].left === "A" ? "B" : "A";
  const sideScores = (j: string, arm: "A" | "B", keep: (n: string, e: BlindKeyEntry) => boolean) =>
    order
      .filter(([n, e]) => keep(n, e))
      .map(([n]) => scores[j].pairs[n][key[n].left === arm ? "left" : "right"]);

  const tallyRow = (trackCol: string, label: string, subset: [string, BlindKeyEntry][]) =>
    `| | ${trackCol} | **${label} (A / B / tie)** | ${R.judge.judges
      .map((j) => {
        const w = { A: 0, B: 0, tie: 0 };
        for (const [n] of subset) {
          const s = scores[j].pairs[n];
          if (s.preferred === "tie") w.tie++;
          else w[armOf(n, s.preferred)]++;
        }
        return `${w.A} / ${w.B} / ${w.tie}`;
      })
      .join(" | ")} |`;

  const tracks: CreativeTrack[] = ["visual-competition", "novel-interaction"];
  const L: string[] = [
    `# ${R.round}: blind visual competition & novel-interaction judging`,
    "",
    `Generated by \`code-bench/creative/judge.ts unblind\`. ${R.judge.judges.length} judges (${R.judge.judges.join(", ")}), ${order.length} pairs, seed ${R.judge.seed}. Each judge saw only \`judging/pairs.md\` and masked images with randomized sides (B on left in ${order.filter(([, p]) => p.left === "B").length} of ${order.length}).`,
    "",
    "## Preferences",
    "",
    `| Pair | Track | Case, turn | ${R.judge.judges.map((j) => `${j} prefers (margin)`).join(" | ")} |`,
    `|---|---|---|${R.judge.judges.map(() => "---").join("|")}|`,
    ...order.map(
      ([n, p]) =>
        `| ${n} | ${p.track} | ${p.task} t${p.turn} | ${R.judge.judges
          .map((j) => {
            const s = scores[j].pairs[n];
            return s.preferred === "tie" ? "tie" : `${armOf(n, s.preferred)} (${s.margin})`;
          })
          .join(" | ")} |`,
    ),
    ...tracks
      .filter((tr) => order.some(([, p]) => p.track === tr))
      .map((tr) => tallyRow(`\`${tr}\``, tr, order.filter(([, p]) => p.track === tr))),
    tallyRow("**all**", "All", order),
    "",
    "## Mean scores (1–5)",
    "",
    `| Axis | ${R.judge.judges.map((j) => `A (${j}) | B (${j})`).join(" | ")} |`,
    `|---|${R.judge.judges.map(() => "---|---").join("|")}|`,
    ...ALL_AXES.map(
      (ax) =>
        `| ${ax.replace(/_/g, " ")} | ${R.judge.judges
          .map((j) =>
            (["A", "B"] as const)
              .map((arm) =>
                f2(
                  mean(
                    sideScores(j, arm, () => true)
                      .map((s) => s[ax])
                      .filter((v): v is number => typeof v === "number"),
                  ),
                ),
              )
              .join(" | "),
          )
          .join(" | ")} |`,
    ),
    "",
    "## Mean quality per case",
    "",
    "Mean across all scored quality axes (excluding `requests_visible`; nullable axes included only where scored).",
    "",
    `| Case | Track | ${R.judge.judges.map((j) => `A (${j}) | B (${j})`).join(" | ")} |`,
    `|---|---|${R.judge.judges.map(() => "---|---").join("|")}|`,
    ...Object.keys(R.runs)
      .sort()
      .map((task) => {
        const c = getCreativeCase(task)!;
        return `| ${task} | ${c.track} | ${R.judge.judges
          .map((j) =>
            (["A", "B"] as const)
              .map((arm) =>
                f2(
                  mean(
                    sideScores(j, arm, (_n, e) => e.task === task).flatMap((s) =>
                      QUALITY_AXES.map((ax) => s[ax]).filter((v): v is number => typeof v === "number"),
                    ),
                  ),
                ),
              )
              .join(" | "),
          )
          .join(" | ")} |`;
      }),
    "",
    "## Reasons, unblinded",
    "",
    ...order.flatMap(([n, p]) => [
      `**Pair ${n}, ${p.task} (${p.track}) turn ${p.turn}** (left = ${p.left}, right = ${p.left === "A" ? "B" : "A"})`,
      "",
      ...R.judge.judges.map((j) => `- ${j}: ${cell(scores[j].pairs[n].reason)}`),
      "",
    ]),
    "## Toolkit limits noted (Arm B)",
    "",
    ...R.judge.judges.map(
      (j) =>
        `- ${j}: ${
          [...new Set(sideScores(j, "B", () => true).flatMap((s) => s.toolkit_limits))].map(cell).join("; ") ||
          "none"
        }`,
    ),
    "",
    "## Invented interaction mechanisms observed",
    "",
    ...R.judge.judges.flatMap((j) => [
      `- ${j} (Arm A): ${
        [...new Set(sideScores(j, "A", () => true).flatMap((s) => s.invented_mechanisms))].map(cell).join("; ") ||
        "none"
      }`,
      `- ${j} (Arm B): ${
        [...new Set(sideScores(j, "B", () => true).flatMap((s) => s.invented_mechanisms))].map(cell).join("; ") ||
        "none"
      }`,
    ]),
    "",
    "## Overall, in each judge's words",
    "",
    ...R.judge.judges.map((j) => `- ${j}: ${cell(scores[j].overall)}`),
  ];

  const markdown = L.join("\n") + "\n";
  const reportPath = join(outDir, "2-visual-creative.md");
  writeFileSync(reportPath, markdown);
  return { reportPath, markdown };
}

// ---- CLI --------------------------------------------------------------------

if (import.meta.main) {
  const args = process.argv.slice(2);
  const cmd = args[0];
  const flag = (k: string, d = "") => {
    const i = args.indexOf(k);
    return i > 0 ? args[i + 1] : d;
  };
  const root = resolve(CREATIVE_DIR, "../../../../..");

  if (!cmd || cmd === "--help" || cmd === "-h") {
    console.log(
      [
        "Opt-in creative blind judging pipeline (no paid runs; zero-spend CLI).",
        "Usage:",
        "  bun judge.ts prepare  <roundJson> [--judge-dir <dir>] [--key-path <file>] [--force]",
        "  bun judge.ts validate <scoresJson> <keyJson>",
        "  bun judge.ts unblind  <roundJson> [--judge-dir <dir>] [--key-path <file>] [--out-dir <dir>]",
      ].join("\n"),
    );
    process.exit(0);
  }

  if (cmd === "prepare") {
    const cfgPath = resolve(args[1]);
    const roundConfig = JSON.parse(readFileSync(cfgPath, "utf8")) as CreativeRoundConfig;
    const judgeDir = resolve(flag("--judge-dir", join(root, ".agents/judge", roundConfig.round)));
    const keyPath = resolve(flag("--key-path", join(root, ".agents/judge-keys", `${roundConfig.round}.json`)));
    const res = prepareBlindBundle({
      roundConfig,
      baseDir: root,
      judgeDir,
      keyPath,
      displayDir: relative(root, judgeDir) || judgeDir,
      force: args.includes("--force"),
    });
    console.log(`prepared ${res.pairCount} blind pairs in ${judgeDir} (key: ${keyPath})`);
    console.log(`briefs: ${res.briefPaths.join(", ")}`);
  } else if (cmd === "validate") {
    const scores = JSON.parse(readFileSync(resolve(args[1]), "utf8"));
    const key = JSON.parse(readFileSync(resolve(args[2]), "utf8")) as BlindKey;
    const res = validateJudgeScores(scores, key);
    if (!res.ok) {
      console.error("INVALID judge scores:\n  " + res.errors.join("\n  "));
      process.exit(1);
    }
    console.log(`VALID judge scores for ${Object.keys(key).length} pairs`);
  } else if (cmd === "unblind") {
    const cfgPath = resolve(args[1]);
    const roundConfig = JSON.parse(readFileSync(cfgPath, "utf8")) as CreativeRoundConfig;
    const judgeDir = resolve(flag("--judge-dir", join(root, ".agents/judge", roundConfig.round)));
    const keyPath = resolve(flag("--key-path", join(root, ".agents/judge-keys", `${roundConfig.round}.json`)));
    const outDir = resolve(flag("--out-dir", dirname(cfgPath)));
    const res = unblindBundle({ roundConfig, judgeDir, keyPath, outDir });
    console.log(`wrote ${res.reportPath}`);
  } else {
    console.error(`unknown command: ${cmd}`);
    process.exit(1);
  }
}
