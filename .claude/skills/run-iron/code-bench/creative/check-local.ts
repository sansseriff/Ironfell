#!/usr/bin/env bun
/**
 * Zero-spend, offline runnable local checks for the opt-in creative benchmark
 * suite (`code-bench/creative/`).
 *
 * Verifies:
 *  1. Opt-in isolation from core `../tasks.ts` (`TASKS`) and full case/step schema.
 *  2. Complete 1-to-1 coverage between creative human steps and `human.ts` handlers.
 *  3. Syntax validity of Arm A browser probe helpers (`CREATIVE_A_LIB`).
 *  4. End-to-end execution of every creative human step on BOTH Arm A and Arm B
 *     against a deterministic in-memory `PageDriver` mock, emitting valid `Check[]`.
 *  5. Drop-in compatibility with `../report.ts` (`RunState`, `summarise`, `report`).
 *  6. End-to-end blind judging pipeline (`judge.ts` + `../images.py`):
 *     chrome masking, key-outside-judge-dir invariant, zero blindness leaks,
 *     valid & invalid score validation, and unblinded Markdown generation.
 *
 * Usage:
 *   bun .claude/skills/run-iron/code-bench/creative/check-local.ts [--keep-tmp]
 */
import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import type { Check } from "../human";
import type { MouseStep } from "../page-host";
import { report, summarise, type RunState } from "../report";
import { TASKS } from "../tasks";
import {
  buildDragSteps,
  CREATIVE_A_LIB,
  CREATIVE_HUMAN_STEP_IDS,
  creativeHumanStep,
  sampleArcPoints,
  type CreativeArm,
  type PageDriver,
} from "./human";
import {
  ALL_AXES,
  assertNoBlindnessLeaks,
  prepareBlindBundle,
  unblindBundle,
  validateJudgeScores,
  type BlindKey,
  type CreativeRoundConfig,
  type JudgeScoreFile,
  type SideScore,
} from "./judge";
import { CREATIVE_CASES, CREATIVE_TASKS, listCreativeCases, promptsForCase } from "./tasks";

const KEEP_TMP = process.argv.includes("--keep-tmp");

let passed = 0;
function check(label: string, cond: unknown, detail = ""): asserts cond {
  if (!cond) {
    throw new Error(`FAIL [${label}]${detail ? `: ${detail}` : ""}`);
  }
  passed++;
  console.log(`  [PASS] ${label}${detail ? ` (${detail})` : ""}`);
}

/** Deterministic in-memory mock implementing `PageDriver` for zero-spend harness checks. */
class MockPageDriver implements PageDriver {
  private arm: CreativeArm;
  private sliderVal = 100;
  private handlePos: [number, number] = [520, 420];
  private toggleCount = 0;
  private history: { sliderVal: number; handlePos: [number, number]; toggleCount: number }[] = [];
  private pointerDown = false;
  private dragStart: [number, number] | null = null;
  private lastPos: [number, number] = [0, 0];

  constructor(arm: CreativeArm) {
    this.arm = arm;
  }

  private pushUndo() {
    this.history.push({
      sliderVal: this.sliderVal,
      handlePos: [...this.handlePos] as [number, number],
      toggleCount: this.toggleCount,
    });
  }

  private stateTag() {
    return `s=${this.sliderVal.toFixed(1)} h=(${this.handlePos[0].toFixed(1)},${this.handlePos[1].toFixed(1)}) t=${this.toggleCount}`;
  }

  async eval(js: string): Promise<unknown> {
    if (js.includes("getBoundingClientRect")) {
      return { x: 0, y: 0, width: 1600, height: 1000 };
    }
    if (js.includes("__iron.code.index()")) {
      return {
        i: {
          sliders: [
            { id: "#sl1", name: "time_of_flight_freq_trap_spread", label: "Time Frequency Traps Spread", value: this.sliderVal, min: 0, max: 300 },
          ],
          overrides: [{ id: "#ov1", name: "overrides", entries: { handle_1: { x: this.handlePos[0], y: this.handlePos[1] } } }],
          placed: [
            { id: "#btn1", def: "std:button", name: "action_btn", inputs: { label: "Fast Hohmann Reset Auto-Focus Optimize Play" } },
          ],
          codeModels: [{ id: "#m1", name: "study" }],
          otherNodes: [],
        },
        items: [
          {
            id: "#h1",
            model: "#m1",
            key: "mars_listener_mirror_vertex_bracket_crank_waypoint_w1",
            kind: "circle",
            drag: true,
            meta: { role: "handle" },
            bounds: [this.handlePos[0] - 10, this.handlePos[1] - 10, this.handlePos[0] + 10, this.handlePos[1] + 10],
          },
        ],
        data: {
          slider: this.sliderVal,
          handle: this.handlePos,
          toggle: this.toggleCount,
        },
      };
    }
    if (js.includes("__iron.code.tree(")) {
      if (js.includes("#sl1")) return [100, 100, 400, 124];
      if (js.includes("#btn1")) return [100, 200, 260, 240];
      return [0, 0, 100, 100];
    }
    if (js.includes("__iron.code.get(")) {
      return { leaves: { "size.w": { resolved: 300 }, "size.h": { resolved: 24 } } };
    }
    if (js.includes("__lastProbeStats")) {
      return { rafDeltaMs: { p50: 16.6, p95: 17.2 }, tickMs: { p50: 1.8 } };
    }
    if (js.includes("__creativeSlider(")) {
      return { sel: "#slider-mock", box: [100, 100, 400, 124], min: 0, max: 300, value: this.sliderVal };
    }
    if (js.includes("__creativeValue(")) {
      return this.sliderVal;
    }
    if (js.includes("__creativeHandles(")) {
      return [
        {
          sel: "#handle-mock",
          x: this.handlePos[0],
          y: this.handlePos[1],
          w: 20,
          h: 20,
          hint: "mars listener mirror vertex bracket crank waypoint w1 handle",
        },
      ];
    }
    if (js.includes("__creativeButton(")) {
      return [180, 220];
    }
    if (js.includes("__creativeStateText()")) {
      return `study ${this.arm} ${this.stateTag()}`;
    }
    if (js.includes("__creativeFrames")) {
      return [16.5, 16.6, 16.7, 16.8, 16.6, 16.9];
    }
    return true;
  }

  async shot(path: string): Promise<string> {
    writeFileSync(path, `MOCKPNG:${this.arm}:${this.stateTag()}`);
    return path;
  }

  async mouse(steps: MouseStep[]): Promise<{ frames: number[] }> {
    for (const s of steps) {
      if (s.t === "move") {
        this.lastPos = [s.x, s.y];
        if (this.pointerDown && this.dragStart) {
          if (this.dragStart[1] >= 90 && this.dragStart[1] <= 135) {
            const frac = Math.max(0, Math.min(1, (s.x - 100) / 300));
            this.sliderVal = Math.round(frac * 300);
          } else {
            this.handlePos = [s.x, s.y];
          }
        }
      } else if (s.t === "down") {
        this.pushUndo();
        this.pointerDown = true;
        this.dragStart = [...this.lastPos] as [number, number];
        if (this.lastPos[0] >= 100 && this.lastPos[0] <= 260 && this.lastPos[1] >= 195 && this.lastPos[1] <= 245) {
          this.toggleCount++;
        }
      } else if (s.t === "up") {
        this.pointerDown = false;
        this.dragStart = null;
      } else if (s.t === "click") {
        this.lastPos = [s.x, s.y];
        if (s.x >= 100 && s.x <= 260 && s.y >= 195 && s.y <= 245) {
          this.pushUndo();
          this.toggleCount++;
        }
      } else if (s.t === "key" && s.key === "Meta+z") {
        const prev = this.history.pop();
        if (prev) {
          this.sliderVal = prev.sliderVal;
          this.handlePos = prev.handlePos;
          this.toggleCount = prev.toggleCount;
        }
      }
    }
    return { frames: [16.6, 16.7, 16.5] };
  }
}

function makeSideScore(track: "visual-competition" | "novel-interaction", base: number): SideScore {
  const isIx = track === "novel-interaction";
  return {
    legibility: base,
    colour_semantics: base,
    explanatory_value: base,
    finish: base,
    three_d: null,
    requests_visible: 5,
    visual_craft: base,
    interaction_invention: isIx ? base : null,
    interaction_clarity: isIx ? base : null,
    toolkit_limits: base < 4 ? ["fixed label placement"] : [],
    author_choices: ["clean grid alignment"],
    invented_mechanisms: isIx ? ["direct spline handle drag", "receiver focus bracket"] : [],
  };
}

async function main() {
  const tmp = mkdtempSync(join(tmpdir(), "iron-creative-check-"));
  try {
    console.log("1. Case schema, opt-in isolation & step coverage");
    const visCases = listCreativeCases("visual-competition");
    const ixCases = listCreativeCases("novel-interaction");
    check("visual-competition track populated", visCases.length >= 2, `${visCases.length} cases`);
    check("novel-interaction track populated", ixCases.length >= 2, `${ixCases.length} cases`);

    const coreIds = new Set(Object.keys(TASKS));
    const referencedHumanIds = new Set<string>();
    for (const c of CREATIVE_CASES) {
      check(`case ${c.id} opt-in flag`, c.optIn === true);
      check(`case ${c.id} disjoint from core TASKS`, !coreIds.has(c.id));
      check(`case ${c.id} exported in CREATIVE_TASKS`, Array.isArray(CREATIVE_TASKS[c.id]));
      const prompts = promptsForCase(c.id);
      const humans = c.steps.filter((s) => s.kind === "human").map((s) => (s as { kind: "human"; id: string }).id);
      check(`case ${c.id} multi-turn`, prompts.length >= 2 && humans.length >= 2, `${prompts.length} prompts, ${humans.length} human steps`);
      for (const t of c.judgeTurns) {
        check(`case ${c.id} judge turn ${t} in range`, Number.isInteger(t) && t >= 1 && t <= prompts.length);
      }
      for (const hid of c.judgeInteractionSteps) {
        check(`case ${c.id} judgeInteractionStep ${hid} exists`, humans.includes(hid));
      }
      for (const hid of humans) referencedHumanIds.add(hid);
    }

    const registeredHumanIds = new Set<string>(CREATIVE_HUMAN_STEP_IDS);
    for (const hid of referencedHumanIds) {
      check(`human step ${hid} registered`, registeredHumanIds.has(hid));
    }
    for (const hid of registeredHumanIds) {
      check(`registered step ${hid} used by a case`, referencedHumanIds.has(hid));
    }

    console.log("\n2. Arm A helper syntax & gesture geometry");
    new Function(CREATIVE_A_LIB);
    check("CREATIVE_A_LIB parses cleanly", true);
    const arc = sampleArcPoints([100, 100], [200, 100], 20, 10);
    check("sampleArcPoints count and endpoint", arc.length === 10 && Math.abs(arc[9][0] - 200) < 1e-6 && Math.abs(arc[9][1] - 100) < 1e-6);
    check("sampleArcPoints bows mid-path", Math.abs(arc[4][1] - 100) > 5, `mid y=${arc[4][1].toFixed(1)}`);
    const dragSteps = buildDragSteps(arc, 15);
    check("buildDragSteps emits move/wait pairs", dragSteps.length === 20);

    console.log("\n3. Offline mock execution of all creative human steps (Arm A & Arm B)");
    const collectedChecks: Record<CreativeArm, Check[]> = { a: [], b: [] };
    for (const arm of ["a", "b"] as const) {
      const armDir = join(tmp, `mock-arm-${arm}`);
      mkdirSync(armDir, { recursive: true });
      const driver = new MockPageDriver(arm);
      const mem: { notes: string[]; [k: string]: unknown } = { notes: [] };
      for (const stepId of CREATIVE_HUMAN_STEP_IDS) {
        const res = await creativeHumanStep(stepId, arm, driver, armDir, mem);
        check(`step ${stepId} arm ${arm} emitted checks`, res.length >= 2, `${res.length} checks`);
        const failed = res.filter((c) => c.pass !== true);
        check(
          `step ${stepId} arm ${arm} all passed`,
          failed.length === 0,
          failed.length ? failed.map((f) => `${f.name}: ${f.detail}`).join("; ") : "all pass",
        );
        collectedChecks[arm].push(...res);
      }
      const bad = await creativeHumanStep("nonexistent-step", arm, driver, armDir, mem);
      check(`unknown step rejected cleanly (arm ${arm})`, bad.length === 1 && bad[0].pass === false);
    }

    console.log("\n4. Compatibility with existing code-bench/report.ts");
    const runOut = join(tmp, "report-test");
    mkdirSync(join(runOut, "arm-a"), { recursive: true });
    mkdirSync(join(runOut, "arm-b"), { recursive: true });
    writeFileSync(join(runOut, "arm-a", "turn-2.html"), "<html>\n<body>ok</body>\n</html>\n");
    writeFileSync(join(runOut, "arm-b", "turn-2.json"), JSON.stringify({ facets: { query: { q1: { source: "function run(){}\nreturn {};\n" } } } }));
    const mockState: RunState = {
      task: "ix-caustic-sculptor",
      model: "offline-mock",
      effort: "high",
      arms: {
        a: {
          turns: [
            { step: 0, turn: 1, ms: 12000, ok: true, calls: 4, toolCalls: 6, toolErrors: 0, tools: { Write: 1, screenshot: 2 }, input: 4000, cacheWrite: 1000, cacheRead: 2000, output: 1800, thinking: 500, costUsd: 0.12, linesWritten: 180, reply: "Built caustic sculptor" },
            { step: 2, turn: 2, ms: 10000, ok: true, calls: 3, toolCalls: 5, toolErrors: 0, tools: { Edit: 2, screenshot: 2 }, input: 3000, cacheWrite: 500, cacheRead: 4000, output: 1200, thinking: 300, costUsd: 0.22, linesWritten: 75, reply: "Added receiver bracket" },
          ],
          checks: collectedChecks.a.filter((c) => c.step.startsWith("ix1")),
        },
        b: {
          turns: [
            { step: 0, turn: 1, ms: 11000, ok: true, calls: 4, toolCalls: 7, toolErrors: 0, tools: { iron_run: 3, iron_capture: 2 }, input: 4200, cacheWrite: 1000, cacheRead: 2100, output: 1700, thinking: 450, costUsd: 0.11, linesWritten: 140, reply: "Built caustic sculptor in code mode" },
            { step: 2, turn: 2, ms: 9000, ok: true, calls: 3, toolCalls: 5, toolErrors: 0, tools: { iron_run: 2, iron_capture: 2 }, input: 3100, cacheWrite: 400, cacheRead: 4100, output: 1100, thinking: 280, costUsd: 0.20, linesWritten: 65, reply: "Added receiver bracket" },
          ],
          checks: collectedChecks.b.filter((c) => c.step.startsWith("ix1")),
        },
      },
    };
    const sum = summarise(mockState, runOut);
    check("report.summarise handles creative checks", sum.passed("a").of > 0 && sum.passed("b").of > 0, `A ${sum.passed("a").pass}/${sum.passed("a").of}, B ${sum.passed("b").pass}/${sum.passed("b").of}`);
    const mdReport = report(mockState, runOut);
    check("report.report renders Markdown cleanly", mdReport.includes("# Code model benchmark: ix-caustic-sculptor") && mdReport.includes("## Human checks"));

    console.log("\n5. Blind judging pipeline & images.py end-to-end verification");
    const runsRoot = join(tmp, "runs");
    const roundConfig: CreativeRoundConfig = {
      round: "creative-local-smoke",
      date: "2026-12-11",
      model: "offline-mock",
      effort: "high",
      runs: {},
      judge: { seed: 20261211, judges: ["opus", "sol"] },
    };

    const imgPlan: { path: string; rgb: [number, number, number] }[] = [];
    for (const c of CREATIVE_CASES) {
      const relRun = `runs/${c.id}`;
      roundConfig.runs[c.id] = relRun;
      const runDir = join(tmp, relRun);
      mkdirSync(join(runDir, "arm-a"), { recursive: true });
      mkdirSync(join(runDir, "arm-b"), { recursive: true });
      for (const turn of c.judgeTurns) {
        imgPlan.push({ path: join(runDir, "arm-a", `turn-${turn}.png`), rgb: [235, 244, 255] });
        imgPlan.push({ path: join(runDir, "arm-b", `turn-${turn}.png`), rgb: [255, 238, 224] });
      }
      for (const stepId of c.judgeInteractionSteps) {
        imgPlan.push({ path: join(runDir, "arm-a", `human-${stepId}-before.png`), rgb: [220, 236, 255] });
        imgPlan.push({ path: join(runDir, "arm-a", `human-${stepId}-after.png`), rgb: [195, 220, 255] });
        imgPlan.push({ path: join(runDir, "arm-b", `human-${stepId}-before.png`), rgb: [255, 226, 200] });
        imgPlan.push({ path: join(runDir, "arm-b", `human-${stepId}-after.png`), rgb: [255, 205, 170] });
      }
    }
    // Create all synthetic PNGs in one fast Python/Pillow invocation.
    const planPath = join(tmp, "img-plan.json");
    writeFileSync(planPath, JSON.stringify(imgPlan));
    const gen = spawnSync(
      "python3",
      [
        "-c",
        `import json; from PIL import Image
for it in json.load(open(${JSON.stringify(planPath)})):
    Image.new("RGB", (640, 400), tuple(it["rgb"])).save(it["path"])`,
      ],
      { encoding: "utf8" },
    );
    check("synthetic PNG generation via Pillow", gen.status === 0, `${imgPlan.length} images`);

    const judgeDir = join(tmp, "judge-bundle");
    const keyPath = join(tmp, "judge-keys", "creative-local-smoke.json");

    // Verify key-inside-judgeDir is refused
    let leakedKeyRejected = false;
    try {
      prepareBlindBundle({
        roundConfig,
        baseDir: tmp,
        judgeDir,
        keyPath: join(judgeDir, "key.json"),
      });
    } catch {
      leakedKeyRejected = true;
    }
    check("blindness guard refuses key inside judgeDir", leakedKeyRejected);

    const prep = prepareBlindBundle({
      roundConfig,
      baseDir: tmp,
      judgeDir,
      keyPath,
      displayDir: ".agents/judge/creative-local-smoke",
    });
    check("prepareBlindBundle builds all pairs", prep.pairCount === 8, `${prep.pairCount} pairs`);
    check("zero blindness leaks in generated briefs & pairs.md", assertNoBlindnessLeaks(judgeDir).length === 0);
    check("key.json stored outside judgeDir", existsSync(keyPath) && !existsSync(join(judgeDir, "key.json")));

    // Verify Arm B chrome mask was applied on the blinded side (top-right settings box = (128,128,128))
    const maskCheck = spawnSync(
      "python3",
      [
        "-c",
        `import json; from PIL import Image
key = json.load(open(${JSON.stringify(keyPath)}))
for n, e in key.items():
    b_side = "left" if e["left"] == "B" else "right"
    a_side = "right" if b_side == "left" else "left"
    pb = Image.open(f"${judgeDir}/pair-{n}-{b_side}.png").getpixel((630, 10))
    pa = Image.open(f"${judgeDir}/pair-{n}-{a_side}.png").getpixel((630, 10))
    assert pb == (128, 128, 128), f"pair {n} Arm B not masked: {pb}"
    assert pa != (128, 128, 128), f"pair {n} Arm A unexpectedly masked: {pa}"
print("OK")`,
      ],
      { encoding: "utf8" },
    );
    check("Arm B chrome masked & Arm A unmasked on randomized sides", maskCheck.status === 0);

    // Verify paired before/after interaction images exist for steps that had them
    let interactionPairsCount = 0;
    for (const [n, entry] of Object.entries(prep.key)) {
      if (entry.interactionStep) {
        interactionPairsCount++;
        for (const suffix of ["left-before", "left-after", "right-before", "right-after"]) {
          check(`pair ${n} has ${suffix}.png`, existsSync(join(judgeDir, `pair-${n}-${suffix}.png`)));
        }
      }
    }
    check("interaction before/after frames attached", interactionPairsCount >= 4, `${interactionPairsCount} pairs`);

    // Write valid scores for both judges and test validation + negative validation cases
    const key: BlindKey = prep.key;
    for (const j of ["opus", "sol"] as const) {
      const scoreFile: JudgeScoreFile = {
        judge: j,
        pairs: Object.fromEntries(
          Object.entries(key).map(([n, e]) => [
            n,
            {
              left: makeSideScore(e.track, j === "opus" ? 4 : 5),
              right: makeSideScore(e.track, 4),
              preferred: j === "opus" ? "tie" : "left",
              margin: j === "opus" ? 0 : 1,
              reason: `Synthetic local verification judgment for pair ${n}.`,
            },
          ]),
        ),
        overall: "Synthetic offline validation run confirming 9-axis creative judging schema.",
      };
      const val = validateJudgeScores(scoreFile, key);
      check(`validateJudgeScores accepts valid ${j} scores`, val.ok, val.errors.join("; "));
      writeFileSync(join(judgeDir, `scores-${j}.json`), JSON.stringify(scoreFile, null, 2));
    }

    // Negative validation checks
    const opusScores = JSON.parse(readFileSync(join(judgeDir, "scores-opus.json"), "utf8")) as JudgeScoreFile;
    const ixPairId = Object.entries(key).find(([, e]) => e.track === "novel-interaction")![0];
    const badNullIx = structuredClone(opusScores);
    badNullIx.pairs[ixPairId].left.interaction_invention = null;
    check("validateJudgeScores rejects null interaction_invention on novel-interaction", !validateJudgeScores(badNullIx, key).ok);

    const badRange = structuredClone(opusScores);
    badRange.pairs[ixPairId].right.visual_craft = 6;
    check("validateJudgeScores rejects out-of-range axis score", !validateJudgeScores(badRange, key).ok);

    const badMargin = structuredClone(opusScores);
    badMargin.pairs[ixPairId].preferred = "left";
    badMargin.pairs[ixPairId].margin = 0;
    check("validateJudgeScores rejects margin=0 on non-tie", !validateJudgeScores(badMargin, key).ok);

    // Unblind and inspect Markdown output
    const outDir = join(tmp, "unblind-out");
    mkdirSync(outDir, { recursive: true });
    const unblinded = unblindBundle({ roundConfig, judgeDir, keyPath, outDir });
    check("unblindBundle writes 2-visual-creative.md", existsSync(unblinded.reportPath));
    for (const ax of ALL_AXES) {
      check(`unblinded report includes axis "${ax}"`, unblinded.markdown.includes(ax.replace(/_/g, " ")));
    }
    check(
      "unblinded report includes both tracks & invented mechanisms",
      unblinded.markdown.includes("visual-competition") &&
        unblinded.markdown.includes("novel-interaction") &&
        unblinded.markdown.includes("## Invented interaction mechanisms observed"),
    );

    // Check every Markdown table row has matching pipe counts within each table block
    const lines = unblinded.markdown.split("\n");
    let expectedCols = 0;
    let tableRowsChecked = 0;
    for (const line of lines) {
      if (line.startsWith("|")) {
        const cols = line.split("|").length - 2;
        if (expectedCols === 0) expectedCols = cols;
        check(`markdown table column consistency (row ${tableRowsChecked + 1})`, cols === expectedCols, `${cols} cols`);
        tableRowsChecked++;
      } else {
        expectedCols = 0;
      }
    }

    console.log(`\nALL CHECKS PASSED (${passed} assertions; zero paid calls, zero repo edits).`);
  } finally {
    if (KEEP_TMP) console.log(`kept temp dir: ${tmp}`);
    else rmSync(tmp, { recursive: true, force: true });
  }
}

main().catch((e) => {
  console.error(e instanceof Error ? e.message : String(e));
  process.exit(1);
});
