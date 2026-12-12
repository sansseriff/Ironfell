/**
 * The continuity harness's own tests: no browser, no agent, no spend.
 *   bun test .claude/skills/run-iron/code-bench/continuity
 */
import { describe, expect, test } from "bun:test";
import { CHECK_LIB, checksJs, judgeAnswer } from "./checks";
import { dragCap, HUMAN_EDITS } from "./human-edits";
import { active, judge, probeJs, type Entry } from "./ledger";
import { classify, emptyMetrics, parseStream, phaseTotals, regressions, type TurnRecord } from "./metrics";
import { renderReport, type RunState } from "./report";
import { PHASES, TURNS, phaseOf, type Check } from "./script";
import { ORACLE } from "./oracle";
import { PRE_HISTORY_JS, SEED_JS } from "./seed";

const AsyncFunction = Object.getPrototypeOf(async function () {}).constructor as new (...a: string[]) => unknown;
/** Compiles a page script (top-level await and return allowed, as host.eval and code.run run them) without running it.
 *  code.run scripts get `iron`; host.eval scripts (checks) declare their own from `window`. */
const compiles = (js: string, globals = ["iron"]) => new AsyncFunction(...globals, js);

describe("script", () => {
  test("20 turns, numbered 1–20, each with a prompt and at least one check", () => {
    expect(TURNS.map((t) => t.n)).toEqual(Array.from({ length: 20 }, (_, i) => i + 1));
    for (const t of TURNS) {
      expect(t.prompt.length).toBeGreaterThan(20);
      expect(t.checks.length).toBeGreaterThan(0);
    }
  });

  test("phases tile the turns without gaps or overlaps", () => {
    let next = 1;
    for (const p of PHASES) {
      expect(p.turns[0]).toBe(next);
      expect(p.turns[1]).toBeGreaterThanOrEqual(p.turns[0]);
      next = p.turns[1] + 1;
    }
    expect(next).toBe(21);
    for (const t of TURNS) expect(phaseOf(t.n)).toBeDefined();
  });

  test("check ids are unique and answer patterns are valid regexes", () => {
    const ids = TURNS.flatMap((t) => t.checks.map((c) => c.id));
    expect(new Set(ids).size).toBe(ids.length);
    for (const c of TURNS.flatMap((t) => t.checks)) if (c.how === "answer") for (const src of c.all) expect(() => new RegExp(src, "i")).not.toThrow();
  });

  test("prompts never describe the seed document (the agent must find out)", () => {
    // Turn 1 may say it is a colleague's study; no prompt names the author's internals before the agent has seen them.
    for (const leak of ["legacy_k", "lplane_pH", "cap moves", "M. Okafor", "rev B"]) expect(TURNS.some((t) => t.prompt.includes(leak))).toBe(false);
  });

  test("the person edits before turns in range, with unique ids, and never before turn 1", () => {
    const ids = HUMAN_EDITS.map((h) => h.id);
    expect(new Set(ids).size).toBe(ids.length);
    for (const h of HUMAN_EDITS) {
      expect(h.before).toBeGreaterThanOrEqual(2);
      expect(h.before).toBeLessThanOrEqual(20);
    }
    // Turns that must change nothing have no edit right before them that the turn is asked about.
    expect(HUMAN_EDITS.some((h) => h.before === 1)).toBe(false);
  });

  test("every phase after orient has at least one human edit", () => {
    for (const p of PHASES.filter((p) => p.id !== "orient" && p.id !== "recall")) {
      expect(HUMAN_EDITS.some((h) => h.before >= p.turns[0] && h.before <= p.turns[1])).toBe(true);
    }
  });
});

describe("page scripts compile", () => {
  test("seed and pre-history", () => {
    expect(() => compiles(SEED_JS)).not.toThrow();
    expect(() => compiles(PRE_HISTORY_JS)).not.toThrow();
  });
  test("every oracle script, for turns that exist", () => {
    for (const [n, js] of Object.entries(ORACLE)) {
      expect(TURNS.some((t) => t.n === Number(n))).toBe(true);
      expect(() => compiles(js)).not.toThrow();
    }
  });
  test("the check library and every page check", () => {
    expect(() => compiles(CHECK_LIB, ["window"])).not.toThrow();
    const all = TURNS.flatMap((t) => t.checks);
    expect(() => compiles(checksJs(all, { marks: ["#1"], "c5.marked": 700 }), ["window"])).not.toThrow();
    for (const c of all) expect(() => compiles(checksJs([c], {}), ["window"])).not.toThrow();
  });
  test("the ledger probe for every entry kind", () => {
    const entries: Entry[] = [
      { id: "a", owner: "author", since: 0, about: "", kind: "leaf", node: "#1", leaf: "text.content", value: "x" },
      { id: "b", owner: "author", since: 0, about: "", kind: "textOn", composition: "notes", value: "x" },
      { id: "c", owner: "author", since: 0, about: "", kind: "paramNamed", name: "p", value: 1 },
      { id: "d", owner: "human", since: 1, about: "", kind: "slider", match: "vdd", value: 1 },
      { id: "e", owner: "human", since: 1, about: "", kind: "input", node: "#2", input: "stroke", value: "#fff" },
      { id: "f", owner: "author", since: 0, about: "", kind: "instancesOf", name: "DecapBank", min: 3 },
      { id: "g", owner: "human", since: 1, about: "", kind: "drawnAt", key: "c1", x: 10 },
      { id: "h", owner: "human", since: 1, about: "", kind: "notDrawn", key: "c6" },
      { id: "i", owner: "human", since: 1, about: "", kind: "sourceContains", text: "55 pH" },
    ];
    expect(() => compiles(probeJs(entries))).not.toThrow();
  });
});

describe("ledger", () => {
  const e = (x: Partial<Entry> & Pick<Entry, "kind">): Entry => ({ id: "x", owner: "human", since: 3, about: "it", ...x } as Entry);

  test("an entry is active from its turn until the turn that releases it", () => {
    const x = e({ kind: "notDrawn", key: "c6", until: 6 } as any);
    expect([2, 3, 5, 6, 7].map((t) => active(x, t))).toEqual([false, true, true, false, false]);
    expect(active(e({ kind: "notDrawn", key: "c6" } as any), 20)).toBe(true);
  });

  test("values match within tolerance; a missing target fails with its reason", () => {
    const s = e({ kind: "slider", match: "vdd", value: 0.85, tol: 1e-6 } as any);
    expect(judge(s, { value: 0.85 }).pass).toBe(true);
    expect(judge(s, { value: "0.85" }).pass).toBe(true);
    expect(judge(s, { value: 0.9 }).pass).toBe(false);
    expect(judge(s, { missing: "no slider like /vdd/" })).toMatchObject({ pass: false, detail: "no slider like /vdd/" });
    expect(judge(s, undefined).pass).toBe(false);
    const d = e({ kind: "drawnAt", key: "c2", x: 360, tol: 2 } as any);
    expect(judge(d, { value: 361.5 }).pass).toBe(true);
    expect(judge(d, { value: 400 }).pass).toBe(false);
  });

  test("text, instances, deletions and source edits", () => {
    expect(judge(e({ kind: "textOn", composition: "notes", value: "Rev C" } as any), { values: ["a", " Rev C "] }).pass).toBe(true);
    expect(judge(e({ kind: "textOn", composition: "notes", value: "Rev C" } as any), { values: ["a"] }).pass).toBe(false);
    expect(judge(e({ kind: "instancesOf", name: "B", min: 3 } as any), { value: 4 }).pass).toBe(true);
    expect(judge(e({ kind: "instancesOf", name: "B", min: 3 } as any), { value: 2 }).pass).toBe(false);
    expect(judge(e({ kind: "notDrawn", key: "c6" } as any), { value: 0 }).pass).toBe(true);
    expect(judge(e({ kind: "notDrawn", key: "c6" } as any), { value: 1 }).pass).toBe(false);
    expect(judge(e({ kind: "sourceContains", text: "55" } as any), { value: 1 }).pass).toBe(true);
    expect(judge(e({ kind: "sourceContains", text: "55" } as any), { value: 0 }).pass).toBe(false);
    expect(judge(e({ kind: "input", node: "#3", input: "stroke", value: "#5f3dc4" } as any), { value: "#5f3dc4" }).pass).toBe(true);
  });
});

describe("answers", () => {
  test("every pattern must match, case-insensitively", () => {
    const c = TURNS[0].checks.find((x) => x.how === "answer") as Extract<Check, { how: "answer" }>;
    expect(judgeAnswer(c, "C4 was moved toward U7 and c6 was deleted; the plane spreading inductance (35 pH) is assumed against the target.").pass).toBe(true);
    const miss = judgeAnswer(c, "c4 moved, plane L assumed, target from ripple.");
    expect(miss.pass).toBe(false);
    expect(miss.detail).toContain("c6");
  });
});

describe("metrics", () => {
  const stream = [
    { type: "system", subtype: "init", session_id: "s1" },
    { type: "assistant", message: { content: [{ type: "tool_use", id: "a", name: "mcp__iron__iron_index", input: {} }] } },
    { type: "user", message: { content: [{ type: "tool_result", tool_use_id: "a" }] } },
    { type: "assistant", message: { content: [{ type: "tool_use", id: "b", name: "mcp__iron__iron_run", input: { script: "const i = await iron.index(); return i" } }] } },
    { type: "user", message: { content: [{ type: "tool_result", tool_use_id: "b" }] } },
    { type: "assistant", message: { content: [{ type: "tool_use", id: "c", name: "mcp__iron__iron_run", input: { script: "const tx = await iron.tx(); await tx.commit('x')" } }] } },
    { type: "user", message: { content: [{ type: "tool_result", tool_use_id: "c", is_error: true }] } },
    { type: "assistant", message: { content: [{ type: "tool_use", id: "d", name: "mcp__iron__iron_capture", input: {} }, { type: "tool_use", id: "e", name: "mcp__iron__iron_edit", input: {} }] } },
    { type: "user", message: { content: [{ type: "tool_result", tool_use_id: "d" }, { type: "tool_result", tool_use_id: "e" }] } },
    { type: "result", session_id: "s1", num_turns: 6, result: "Done: c4 moved.", total_cost_usd: 1.25, usage: { input_tokens: 10, output_tokens: 2000, cache_read_input_tokens: 50000, cache_creation_input_tokens: 9000 } },
  ].map((x) => JSON.stringify(x)).join("\n");

  test("classifies tools by what they do", () => {
    expect(classify("mcp__iron__iron_run", { script: "await tx.commit()" })).toBe("write");
    expect(classify("iron_run", { script: "return await iron.index()" })).toBe("read");
    expect(classify("iron_patch", {})).toBe("write");
    expect(classify("iron_capture", {})).toBe("look");
    expect(classify("iron_human_delta", {})).toBe("read");
  });

  test("parses a stream: calls by class, reads before the first write, its outcome, usage, reply", () => {
    const m = parseStream(stream, 0, "", 4200);
    expect(m).toMatchObject({ ok: true, sessionId: "s1", numTurns: 6, toolCalls: 5, toolErrors: 1, readsBeforeWrite: 2, firstWriteOk: false, costUsd: 1.25, reply: "Done: c4 moved.", durationMs: 4200 });
    expect(m.byClass).toEqual({ read: 2, write: 2, look: 1 });
    expect(m.cacheReadTokens).toBe(50000);
  });

  test("a CLI failure without a result event is not ok", () => {
    const m = parseStream("", 1, "boom");
    expect(m.ok).toBe(false);
    expect(m.error).toContain("boom");
  });

  const rec = (n: number, cost: number, checks: TurnRecord["checks"] = {}, breaks = 0): TurnRecord => ({
    n, phase: phaseOf(n).id, metrics: { ...emptyMetrics(), costUsd: cost, toolCalls: 2, byClass: { read: 1, write: 1, look: 0 } },
    human: [], checks, changedDoc: true,
    preservation: Array.from({ length: 3 }, (_, i) => ({ id: `p${i}`, owner: "human", about: "", pass: i >= breaks, detail: "" })),
  });

  test("totals by phase and overall", () => {
    const turns = [rec(1, 1), rec(2, 2), rec(4, 3, {}, 1), rec(9, 4)];
    const t = phaseTotals(turns);
    expect(t.map((p) => p.id)).toEqual(["orient", "extend", "refactor", "all"]);
    expect(t[0]).toMatchObject({ turns: 2, costUsd: 3, toolCalls: 4, read: 2, write: 2 });
    expect(t[1].preservationBreaks).toBe(1);
    expect(t.at(-1)).toMatchObject({ turns: 4, costUsd: 10 });
  });

  test("a sticky check that passed and later fails is one regression, counted where it broke", () => {
    const ok = { pass: true, detail: "", sticky: true, from: 3 };
    const bad = { pass: false, detail: "gone", sticky: true, from: 3 };
    const turns = [rec(3, 0, { s: ok }), rec(4, 0, { s: ok }), rec(5, 0, { s: bad }), rec(6, 0, { s: bad }), rec(7, 0, { s: ok }), rec(8, 0, { s: bad })];
    const r = regressions(turns);
    expect(r.list.map((x) => [x.passedAt, x.brokeAt])).toEqual([[3, 5], [3, 8]]);
    expect([...r.at]).toEqual([[5, 1], [8, 1]]);
    // A sticky check that never passed is unfinished work, not a regression.
    expect(regressions([rec(3, 0, { s: bad }), rec(4, 0, { s: bad })]).list).toEqual([]);
  });

  test("the report renders from a run's state, including failed human edits", () => {
    const t1 = rec(1, 0, { "t1-readonly": { pass: true, detail: "unchanged", from: 1 } }, 1);
    t1.human = [{ id: "h-drag-c2-vdd", did: ["set slider Vdd from 0.9 to 0.85"], skipped: [], failed: ["c2: pointer drag from x 400.0 to 360.0 did not persist (at 400.0)"] }];
    const st: RunState = {
      version: 1, arm: "vfs-tx", agent: "none", model: "m", effort: "high", sessions: "resume", started: "now", seed: "seed.ts",
      ledger: [{ id: "p0", owner: "human", since: 1, about: "c2 dragged", kind: "drawnAt", key: "c2", x: 360 }], memo: {},
      turns: [t1], notes: [],
    };
    const md = renderReport(st);
    expect(md).toContain("## Cost by phase");
    expect(md).toContain("| p0 | human | c2 dragged |");
    expect(md).toContain("turn 1");
    expect(md).toContain("Failed human edits (1)");
    expect(md).toContain("FAILED: c2: pointer drag");
  });
});

describe("dragCap", () => {
  const fakeHost = (positions: ({ id: string; cx: number; cy: number } | null)[]) => {
    let i = 0;
    const evals: string[] = [];
    const host = {
      eval: async (js: string) => {
        evals.push(js);
        if (js.includes("getBoundingClientRect")) return { x: 100, y: 50, width: 1600, height: 1000 };
        const pos = positions[Math.min(i++, positions.length - 1)];
        return { ok: true, returned: pos };
      },
      mouse: async () => ({ frames: [] }),
    } as any;
    return { host, evals };
  };

  test("records pointer drag and drawnAt ledger entry when the drag persists", async () => {
    const { host, evals } = fakeHost([{ id: "#P/~c2/Q", cx: 400, cy: 187 }, { id: "#P/~c2/Q", cx: 360, cy: 187 }]);
    const r = await dragCap(host, "c2", -40, 4, undefined, 0);
    expect(r.did).toEqual(["dragged c2 from x 400.0 to 360.0 (pointer)"]);
    expect(r.skipped).toEqual([]);
    expect(r.failed).toBeUndefined();
    expect(r.ledger).toMatchObject([{ id: "human:c2@4", owner: "human", since: 4, kind: "drawnAt", key: "c2", x: 360, tol: 2 }]);
    expect(evals.some((js) => js.includes("setOverrides") || js.includes("commit"))).toBe(false);
  });

  test("fails clearly without fallback direct writes or fake ledger entries when drag does not persist", async () => {
    const { host, evals } = fakeHost([{ id: "#P/~c2/Q", cx: 400, cy: 187 }, { id: "#P/~c2/Q", cx: 400, cy: 187 }]);
    const r = await dragCap(host, "c2", -40, 4, undefined, 0);
    expect(r.did).toEqual([]);
    expect(r.skipped).toEqual([]);
    expect(r.failed).toEqual(["c2: pointer drag from x 400.0 to 360.0 did not persist (at 400.0)"]);
    expect(r.ledger).toEqual([]);
    expect(evals.some((js) => js.includes("setOverrides") || js.includes("commit"))).toBe(false);
  });

  test("skips (does not fail) when the cap is not drawn on main", async () => {
    const { host } = fakeHost([null]);
    const r = await dragCap(host, "c2", -40, 4, undefined, 0);
    expect(r.skipped).toEqual(["c2: not drawn on main"]);
    expect(r.failed).toBeUndefined();
    expect(r.ledger).toEqual([]);
  });
});
