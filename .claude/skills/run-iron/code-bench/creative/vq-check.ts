#!/usr/bin/env bun
/**
 * Offline, zero-spend end-to-end regression for the visual-quality benchmark
 * (`vq-cases.ts`, `vq-human.ts`, `vq-metrics.py`, `vq.ts`). No browser, server,
 * agent or judge call: pages are mocked, screenshots are synthesised with
 * Pillow, scores are generated. It proves the pipeline runs and rejects bad
 * input; it says nothing about anyone's visual quality.
 *
 *   bun .claude/skills/run-iron/code-bench/creative/vq-check.ts [--keep-tmp]
 */
import { spawnSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, unlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import type { Check } from "../human";
import { TASKS } from "../tasks";
import { creativeHumanStep } from "./human";
import { CREATIVE_CASES, CREATIVE_TASKS } from "./tasks";
import {
  DESIGN_CONTRACT,
  STACK_LINES,
  VQ_CASES,
  VQ_REVISION_PROMPT,
  VQ_SIZES,
  VQ_STAGES,
  VQ_VARIANTS,
  parseVqStep,
  vqBuildPrompt,
  vqJudgeBrief,
  vqShotName,
  type VqScheme,
  type VqStage,
  type VqWidth,
} from "./vq-cases";
import type { CaptureDriver } from "./vq-human";
import {
  VQ_AXES,
  vqLeaks,
  vqPrepare,
  vqStatus,
  vqUnblind,
  vqValidate,
  vqValidateText,
  type VqKey,
  type VqRoundConfig,
  type VqScores,
  type VqSide,
} from "./vq";

const HERE = dirname(fileURLToPath(import.meta.url));
const METRICS_PY = join(HERE, "vq-metrics.py");
const KEEP = process.argv.includes("--keep-tmp");
let passed = 0;
function check(label: string, cond: unknown, detail = ""): asserts cond {
  if (!cond) throw new Error(`FAIL [${label}]${detail ? `: ${detail}` : ""}`);
  passed++;
  console.log(`  [PASS] ${label}${detail ? ` (${detail})` : ""}`);
}
const throws = (f: () => unknown, re: RegExp) => {
  try { f(); return false; } catch (e) { return re.test(String(e instanceof Error ? e.message : e)); }
};

type Layout = "reflow" | "crop" | "nodark";
/** A page that can switch appearance and width; shots are synthetic PNGs of the chosen layout. */
class MockPage implements CaptureDriver {
  scheme: VqScheme | null = null;
  width: VqWidth = "wide";
  constructor(public arm: "a" | "b", public layout: Layout, public tone: "clean" | "noisy") {}
  async setScheme(s: VqScheme | null) { this.scheme = s; }
  async setWidth(w: VqWidth) { this.width = w; }
  async overflow() {
    if (this.arm === "b") return null;
    return { scrollWidth: this.layout === "crop" && this.width === "narrow" ? 1600 : VQ_SIZES[this.width].w, clientWidth: VQ_SIZES[this.width].w };
  }
  async shot(path: string) {
    const { w, h } = VQ_SIZES[this.width];
    const r = spawnSync("python3", [METRICS_PY, "synth", path, String(w), String(h), this.scheme ?? "light", this.layout, this.tone], { encoding: "utf8" });
    if (r.status !== 0) throw new Error(r.stderr);
    return path;
  }
  // PageDriver surface used by the `use` step: a page with no draggable handles.
  async eval(js: string): Promise<unknown> {
    if (js.includes("__creativeHandles")) return [];
    if (js.includes("__creativeStateText")) return "static";
    if (js.includes("getBoundingClientRect")) return { x: 0, y: 0, width: 1600, height: 1000 };
    if (js.includes("__iron.code.index")) return { i: { codeModels: [], sliders: [] }, items: [], data: {} };
    return null;
  }
  async mouse() { return { frames: [] as number[] }; }
}

function side(dim: "2d" | "3d", base: number, defects: VqSide["defects"]): VqSide {
  const s = Object.fromEntries(VQ_AXES.map((a) => [a, a === "three_d" && dim === "2d" ? null : a === "requests_visible" ? 5 : base])) as unknown as VqSide;
  s.defects = defects;
  return s;
}

/** Deterministic fake judge: web 4 / Iron 3 pre-refinement, both 4 post (ties), one axis per judge differs. */
function fakeScores(judge: string, key: VqKey): VqScores {
  const pairs: VqScores["pairs"] = {};
  for (const [n, e] of Object.entries(key)) {
    const a = 4, b = e.stage === "before" ? 3 : 4;
    const def = (arm: string) => e.stage === "before" || arm === "B"
      ? [{ view: "narrow-dark" as const, axis: "responsive_layout" as const, severity: (e.stage === "before" ? "major" : "minor") as "major" | "minor", issue: `${arm === "A" ? "legend" : "readout card"} clipped at the right edge`, fix: "wrap the card row below 1000 px" }]
      : [];
    const sA = side(e.dimension, a, def("A")), sB = side(e.dimension, b, def("B"));
    if (judge === "sol" && e.stage === "after") sB.draggable_affordance = 5;
    const [left, right] = e.left === "A" ? [sA, sB] : [sB, sA];
    // Opus ties equal composites; Sol prefers Iron post-refinement for its higher affordance score.
    const tie = a === b && judge === "opus";
    const winner = a > b ? "A" : "B";
    pairs[n] = {
      left, right,
      preferred: tie ? "tie" : winner === e.left ? "left" : "right",
      margin: tie ? 0 : 1,
      reason: `synthetic reason for ${n}`,
    };
  }
  return { judge, pairs, overall: "Synthetic overall statement for the offline regression only." };
}

async function main() {
  const tmp = mkdtempSync(join(tmpdir(), "iron-vq-check-"));
  try {
    console.log("1. Cases, matched briefs and isolation");
    check("four cases", VQ_CASES.length === 4);
    check("stacks cover html, react, three", new Set(VQ_CASES.map((c) => c.webStack)).size === 3);
    check("dimensions cover 2d and 3d", new Set(VQ_CASES.map((c) => c.dimension)).size === 2);
    const core = new Set(Object.keys(TASKS)), creative = new Set(CREATIVE_CASES.map((c) => c.id));
    for (const c of VQ_CASES) {
      check(`${c.id} disjoint from default and creative cases`, !core.has(c.id) && !creative.has(c.id));
      check(`${c.id} runnable through CREATIVE_TASKS`, JSON.stringify(CREATIVE_TASKS[c.id]?.map((s) => s.kind)) === JSON.stringify(["prompt", "human", "prompt", "human", "human"]));
      const p = vqBuildPrompt(c);
      check(`${c.id} build prompt has brief, design contract and its stack line`, p.includes(c.brief) && p.includes(DESIGN_CONTRACT) && p.endsWith(STACK_LINES[c.webStack]));
      check(`${c.id} judge brief omits the stack line`, !vqJudgeBrief(c).includes("Toolkit"));
      for (const ph of ["before", "after", "use"]) check(`${c.id}-${ph} parses`, parseVqStep(`${c.id}-${ph}`)?.c.id === c.id);
    }
    check("existing creative cases untouched", CREATIVE_CASES.length === 4 && CREATIVE_CASES.every((c) => Array.isArray(CREATIVE_TASKS[c.id])));
    check("default run-round task list untouched", readFileSync(join(HERE, "../run-round.sh"), "utf8").includes("TASKS=(task1 task2 task3 task4 task5)"));
    check("refinement prompt adds no content", !VQ_CASES.some((c) => VQ_REVISION_PROMPT.includes(c.brief.slice(0, 30))) && /do not add features/.test(VQ_REVISION_PROMPT));
    check("unknown vq step id rejected", parseVqStep("vq-nope-before") === null && parseVqStep("vq-html-filter-sideways") === null);

    console.log("\n2. Capture steps on mock pages (both arms) and measured notes");
    const runsRoot = join(tmp, "runs");
    // Arm A ignores dark pre-refinement; arm B crops at 900 px pre-refinement; both fixed post.
    const layoutOf = (arm: "a" | "b", stage: VqStage): Layout => (stage === "after" ? "reflow" : arm === "a" ? "nodark" : "crop");
    const allChecks: Record<string, Record<"a" | "b", Check[]>> = {};
    const notes: Record<string, Record<"a" | "b", string[]>> = {};
    for (const c of VQ_CASES) {
      allChecks[c.id] = { a: [], b: [] };
      notes[c.id] = { a: [], b: [] };
      for (const arm of ["a", "b"] as const) {
        const dir = join(runsRoot, c.id, `arm-${arm}`);
        mkdirSync(dir, { recursive: true });
        const mem = { notes: [] as string[] };
        for (const stage of VQ_STAGES) {
          const page = new MockPage(arm, layoutOf(arm, stage), arm === "b" && stage === "before" ? "noisy" : "clean");
          const res = await creativeHumanStep(`${c.id}-${stage}`, arm, page as never, dir, mem);
          allChecks[c.id][arm].push(...res);
          if (stage === "before") notes[c.id][arm] = mem.notes.splice(0);
          check(`${c.id} ${arm} ${stage}: no harness error`, !res.some((k) => k.name === "step ran"), res.find((k) => k.name === "step ran")?.detail ?? "");
          check(`${c.id} ${arm} ${stage}: page restored to wide, default appearance`, page.width === "wide" && page.scheme === null);
          check(`${c.id} ${arm} ${stage}: metrics written`, existsSync(join(dir, `vq-${stage}-metrics.json`)));
        }
        const use = await creativeHumanStep(`${c.id}-use`, arm, new MockPage(arm, "reflow", "clean") as never, dir, mem);
        allChecks[c.id][arm].push(...use);
        check(`${c.id} ${arm} use step reports a missing handle cleanly`, use.some((k) => k.name === "discoverable canvas handle" && k.pass === false) && !use.some((k) => k.name === "step ran"));
      }
    }
    const c0 = VQ_CASES[0].id;
    const get = (arm: "a" | "b", name: string, i = 0) => allChecks[c0][arm].filter((k) => k.name === name)[i];
    check("detects a page that ignores dark appearance (A pre)", get("a", "follows system dark appearance").pass === false, get("a", "follows system dark appearance").detail);
    check("detects a narrow crop (B pre)", get("b", "narrow window reflows").pass === false, get("b", "narrow window reflows").detail);
    check("detects horizontal scroll only where measurable", get("a", "no horizontal scroll at 900 px").pass === true && get("b", "no horizontal scroll at 900 px").pass === null);
    check("refined pages pass appearance and reflow (post)", get("a", "follows system dark appearance", 1).pass === true && get("b", "narrow window reflows", 1).pass === true);
    check("A's refinement prompt names its measured dark problem", notes[c0].a.join().includes("follows system dark appearance: no"));
    check("B's refinement prompt names its measured crop", notes[c0].b.join().includes("narrow window reflows: no"));
    check("unknown vq step reported, not thrown", (await creativeHumanStep("vq-nope-use", "a", new MockPage("a", "reflow", "clean") as never, tmp, { notes: [] })).some((k) => k.pass === false));

    console.log("\n3. Synthetic round: completeness and fairness");
    const model = "offline-synthetic", effort = "high";
    for (const c of VQ_CASES) {
      const turn = (i: number, arm: "a" | "b") => ({
        step: i * 2, turn: i + 1, ok: true, ms: 60_000 * (i + 2), calls: 3, toolCalls: 5 + i, toolErrors: 0, tools: {},
        input: 1000, cacheWrite: 0, cacheRead: 0, output: arm === "a" ? 2000 : 1500, thinking: 0, costUsd: arm === "a" ? 0.5 : 0.4, linesWritten: 100, reply: "synthetic",
        prompt: i === 0 ? vqBuildPrompt(c) : `${VQ_REVISION_PROMPT}\n\n${notes[c.id][arm].join("\n")}`,
      });
      const state = { task: c.id, model, effort, next: 5, arms: Object.fromEntries((["a", "b"] as const).map((arm) => [arm, { turns: [turn(0, arm), turn(1, arm)], checks: allChecks[c.id][arm], notes: [] }])) };
      writeFileSync(join(runsRoot, c.id, "state.json"), JSON.stringify(state));
    }
    const R: VqRoundConfig = {
      round: "vq-synthetic", date: "2026-12-15", model, effort, synthetic: true,
      budget: { turnMinutes: 20, turns: 2 },
      runs: Object.fromEntries(VQ_CASES.map((c) => [c.id, join(runsRoot, c.id)])),
      judge: { seed: 4242, judges: ["opus", "sol"] },
    };
    const ok = vqStatus(R);
    check("complete round has no errors", ok.errors.length === 0, ok.errors.join("; "));
    check("complete round lists 8 arm rows", ok.rows.length === 8 && ok.rows.every((r) => r.shots === 8));
    const victim = join(runsRoot, c0, "arm-b", vqShotName("after", "narrow-dark"));
    const saved = readFileSync(victim);
    unlinkSync(victim);
    check("missing capture is an error", vqStatus(R).errors.some((e) => e.includes("missing vq-after-narrow-dark.png")));
    check("prepare refuses an incomplete round", throws(() => vqPrepare({ R, judgeDir: join(tmp, "j0"), keyPath: join(tmp, "k0.json") }), /incomplete/));
    writeFileSync(victim, saved);
    check("wrong model is an error", vqStatus({ ...R, model: "other" }).errors.some((e) => e.includes("round says other")));
    check("over-budget turn count is an error", vqStatus({ ...R, budget: { turnMinutes: 20, turns: 3 } }).errors.some((e) => e.includes("budget is 3")));
    check("missing case is a visible warning", vqStatus({ ...R, runs: { [c0]: R.runs[c0] } }).warnings.length === 3);
    check("unknown case is an error", vqStatus({ ...R, runs: { ...R.runs, "vq-bogus": runsRoot } }).errors.some((e) => e.includes("vq-bogus")));
    const badDir = join(tmp, "bad-run");
    cpSync(join(runsRoot, c0), badDir, { recursive: true });
    writeFileSync(join(badDir, "state.json"), "{ not json");
    check("malformed state.json is an error, not a crash", vqStatus({ ...R, runs: { [c0]: badDir } }).errors.some((e) => e.includes("not valid JSON")));
    const st = JSON.parse(readFileSync(join(runsRoot, c0, "state.json"), "utf8"));
    st.arms.b.turns[0].prompt = "a different brief";
    writeFileSync(join(badDir, "state.json"), JSON.stringify(st));
    check("unmatched brief is an error", vqStatus({ ...R, runs: { [c0]: badDir } }).errors.some((e) => e.includes("differs from the matched brief")));
    check("malformed round config is an error", vqStatus({ round: "x" } as never).errors.length > 0);

    console.log("\n4. Blind bundle");
    const judgeDir = join(tmp, "judge", R.round), keyPath = join(tmp, "keys", `${R.round}.json`);
    check("key inside judge dir refused", throws(() => vqPrepare({ R, judgeDir, keyPath: join(judgeDir, "key.json") }), /outside/));
    const prep = vqPrepare({ R, judgeDir, keyPath });
    const files = readdirSync(judgeDir);
    check("8 pairs (4 cases × 2 stages)", prep.pairCount === 8);
    check("64 images + pairs.md + 2 briefs", files.filter((f) => f.endsWith(".png")).length === 64 && files.includes("pairs.md") && files.filter((f) => f.startsWith("brief-")).length === 2);
    check("no blindness leaks", vqLeaks(judgeDir).length === 0, vqLeaks(judgeDir).join("; "));
    const key = prep.key;
    const lefts = Object.values(key).map((e) => e.left);
    check("sides randomised (both arms appear on the left)", lefts.includes("A") && lefts.includes("B"), `B left in ${lefts.filter((l) => l === "B").length}/8`);
    const pairsMd = readFileSync(join(judgeDir, "pairs.md"), "utf8");
    check("pairs.md gives 3D flag and brief, not stack or stage", pairsMd.includes("3D view requested: yes") && pairsMd.includes(VQ_CASES[0].brief) && !/Toolkit|before|after/i.test(pairsMd));
    const again = vqPrepare({ R, judgeDir: join(tmp, "judge2"), keyPath: join(tmp, "keys2.json") }).key;
    check("same seed rebuilds the same key", JSON.stringify(again) === JSON.stringify(key));
    const other = vqPrepare({ R: { ...R, judge: { ...R.judge, seed: 7 } }, judgeDir: join(tmp, "judge3"), keyPath: join(tmp, "keys3.json") }).key;
    check("another seed shuffles differently", JSON.stringify(other) !== JSON.stringify(key));
    const masked = vqPrepare({ R: { ...R, judge: { ...R.judge, mask: "both" } }, judgeDir: join(tmp, "judge4"), keyPath: join(tmp, "keys4.json") });
    const corner = spawnSync("python3", ["-c", `from PIL import Image\nfor s in ("left","right"):\n  im=Image.open("${join(tmp, "judge4")}/pair-01-"+s+"-wide-light.png").convert("RGB"); print(im.getpixel((im.width-5,5)))`], { encoding: "utf8" }).stdout.trim().split("\n");
    check("mask \"both\" greys both sides alike", masked.pairCount === 8 && corner.length === 2 && corner.every((l) => l === "(128, 128, 128)"), corner.join(" "));
    const leakDir = join(tmp, "leaky");
    cpSync(judgeDir, leakDir, { recursive: true });
    writeFileSync(join(leakDir, "pairs.md"), pairsMd + "\nBuilt with React and the revision pass.\n");
    writeFileSync(join(leakDir, "vq-before-wide-light.png"), "");
    const leaks = vqLeaks(leakDir);
    check("leak scan catches stack, stage and file-name leaks", leaks.some((l) => l.includes("stack leak")) && leaks.some((l) => l.includes("stage leak")) && leaks.some((l) => l.includes("unexpected file name")), leaks.join("; "));
    check("rebuild over scores refused without --force", (() => { writeFileSync(join(leakDir, "scores-x.json"), "{}"); return throws(() => vqPrepare({ R, judgeDir: leakDir, keyPath: join(tmp, "k5.json") }), /--force/); })());

    console.log("\n5. Score validation, including malformed input");
    const good = { opus: fakeScores("opus", key), sol: fakeScores("sol", key) };
    for (const j of ["opus", "sol"] as const) {
      const v = vqValidate(good[j], key);
      check(`valid ${j} scores accepted`, v.ok, v.errors.join("; "));
    }
    const n2d = Object.keys(key).find((n) => key[n].dimension === "2d")!, n3d = Object.keys(key).find((n) => key[n].dimension === "3d")!;
    const mut = (f: (s: any) => void) => { const s = structuredClone(good.opus) as any; f(s); return vqValidate(s, key); };
    const bad: [string, ReturnType<typeof vqValidate>, RegExp][] = [
      ["non-JSON text", vqValidateText("{ pairs: oops", key), /not valid JSON/],
      ["top-level array", vqValidate([], key), /JSON object/],
      ["missing overall", mut((s) => delete s.overall), /overall/],
      ["missing pair", mut((s) => delete s.pairs["01"]), /pair 01: missing/],
      ["extra pair", mut((s) => (s.pairs["99"] = s.pairs["01"])), /pair 99: not in key/],
      ["score 6", mut((s) => (s.pairs["01"].left.layout = 6)), /layout: must be an integer 1\.\.5/],
      ["score 3.5", mut((s) => (s.pairs["01"].right.finish = 3.5)), /finish: must be an integer/],
      ["score as string", mut((s) => (s.pairs["01"].right.design_quality = "4")), /design_quality/],
      ["3D score on a 2D pair", mut((s) => (s.pairs[n2d].left.three_d = 3)), /three_d: must be null/],
      ["null 3D on a 3D pair", mut((s) => (s.pairs[n3d].left.three_d = null)), /three_d: must be an integer/],
      ["tie with margin", mut((s) => { s.pairs["01"].preferred = "tie"; s.pairs["01"].margin = 1; }), /margin must be 0 for a tie/],
      ["preference with margin 0", mut((s) => { s.pairs["01"].preferred = "left"; s.pairs["01"].margin = 0; }), /integer 1\.\.3/],
      ["unknown preference", mut((s) => (s.pairs["01"].preferred = "both")), /preferred must be/],
      ["defects not an array", mut((s) => (s.pairs["01"].left.defects = "none")), /defects: must be an array/],
      ["defect bad severity, axis, view, empty fix", mut((s) => (s.pairs["01"].left.defects = [{ view: "tablet", axis: "vibes", severity: "awful", issue: "x", fix: "" }])), /severity[\s\S]*|axis/],
      ["missing side", mut((s) => delete s.pairs["01"].right), /right: missing side/],
    ];
    for (const [label, v, re] of bad) check(`rejects ${label}`, !v.ok && v.errors.some((e) => re.test(e)), v.errors.slice(0, 2).join("; "));
    const allErr = mut((s) => (s.pairs["01"].left.defects = [{ view: "tablet", axis: "vibes", severity: "awful", issue: "x", fix: "" }])).errors.join("\n");
    check("defect errors name each bad field", ["view", "axis", "severity", "fix"].every((f) => allErr.includes(`.${f}:`)));
    for (const j of ["opus", "sol"]) writeFileSync(join(judgeDir, `scores-${j}.json`), JSON.stringify(good[j as "opus" | "sol"]));
    const cli = (args: string[]) => spawnSync("bun", [join(HERE, "vq.ts"), ...args], { encoding: "utf8" });
    check("CLI validate exit 0 on valid scores", cli(["validate", join(judgeDir, "scores-opus.json"), keyPath]).status === 0);
    writeFileSync(join(tmp, "broken.json"), "{");
    check("CLI validate exit 1 on malformed JSON", cli(["validate", join(tmp, "broken.json"), keyPath]).status === 1);
    writeFileSync(join(tmp, "round.json"), JSON.stringify(R));
    check("CLI status exit 0 on complete round", cli(["status", join(tmp, "round.json")]).status === 0);
    writeFileSync(join(tmp, "round-bad.json"), JSON.stringify({ ...R, model: "other" }));
    check("CLI status exit 1 on unfair round", cli(["status", join(tmp, "round-bad.json")]).status === 1);

    console.log("\n6. Unblind report");
    const outDir = join(tmp, "out");
    const { markdown: md, summary } = vqUnblind({ R, judgeDir, keyPath, outDir });
    check("synthetic banner present", md.includes("SYNTHETIC FIXTURE") && md.includes("Nothing below is evidence"));
    check("no parity or win claim language", !/\bparity\b|\bbeats\b|\boutperform/i.test(md));
    for (const h of ["## Completeness", "## Preferences (A / B / tie)", "## Per-axis scores, post-refinement", "## Refinement gains", "## Actionable defects", "## Functional checks", "## Effort (separate from quality)", "## Limits of this report"]) check(`section ${h}`, md.includes(h));
    const prefs = summary.preferences as Record<string, Record<string, { A: number; B: number; tie: number }>>;
    check("ties counted (opus ties every post-refinement pair)", prefs["post-refinement, all"].opus.tie === 4, JSON.stringify(prefs["post-refinement, all"]));
    check("pre-refinement preferences unblinded to A", prefs["pre-refinement, all"].opus.A === 4 && prefs["pre-refinement, all"].sol.A === 4);
    check("per-stack and per-dimension subsets", "post, stack react" in prefs && "post, 3d" in prefs);
    const gains = summary.gains as Record<string, number | null>;
    check("refinement gain: B +1 composite, A 0", Math.abs((gains["composite:opus:B"] ?? 0) - 1) < 1e-9 && Math.abs(gains["composite:opus:A"] ?? 1) < 1e-9);
    check("per-axis wins and ties counted", md.includes("| 0 / 0 / 4 |") || md.includes("0 / 0 / 4"));
    check("defects carry fixes and fall after refinement", md.includes("→ fix: wrap the card row") && (summary.defects as any).A.before > (summary.defects as any).A.after);
    check("functional table shows measured failures", md.includes("follows system dark appearance") && md.includes("narrow window reflows"));
    check("effort ratio reported", /Iron \/ web: cost 0\.80×/.test(md), md.match(/Iron \/ web.*$/m)?.[0] ?? "");
    check("judge agreement reported", typeof summary.agreement === "number");
    check("judging copies and summary written", existsSync(join(outDir, "judging", "key.json")) && existsSync(join(outDir, "vq-summary.json")) && JSON.parse(readFileSync(join(outDir, "vq-summary.json"), "utf8")).synthetic === true);
    writeFileSync(join(judgeDir, "scores-sol.json"), JSON.stringify({ ...good.sol, pairs: { "01": good.sol.pairs["01"] } }));
    check("unblind refuses invalid scores", throws(() => vqUnblind({ R, judgeDir, keyPath, outDir }), /invalid judge scores/));
    rmSync(join(judgeDir, "scores-sol.json"));
    check("unblind refuses missing scores", throws(() => vqUnblind({ R, judgeDir, keyPath, outDir }), /missing judge scores/));

    console.log("\n7. Existing creative suite still passes");
    const legacy = spawnSync("bun", [join(HERE, "check-local.ts")], { encoding: "utf8" });
    check("check-local.ts exit 0", legacy.status === 0, (legacy.stdout.trim().split("\n").at(-1) ?? "") + legacy.stderr.slice(-300));

    console.log(`\nALL VQ CHECKS PASSED (${passed} assertions; synthetic fixtures, zero paid calls, no browser).`);
  } finally {
    if (KEEP) console.log(`kept ${tmp}`);
    else rmSync(tmp, { recursive: true, force: true });
  }
}

main().catch((e) => {
  console.error(e instanceof Error ? e.message : e);
  process.exit(1);
});
