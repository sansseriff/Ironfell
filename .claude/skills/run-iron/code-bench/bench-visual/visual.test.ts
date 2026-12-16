/**
 * Free, page-less tests for the visual diagnosis benchmark: the cases' optics, that the
 * pictures carry geometry and no answer, the gate's phases and hash chain, scoring, and
 * that page scripts parse. Run by explicit path (Bun skips dot-directories):
 *
 *   cd .claude/skills/run-iron/code-bench/bench-visual && bun test ./visual.test.ts
 */
import { describe, expect, test } from "bun:test";
import { CASES, LABELS, LAYOUT, NOMINAL, VIEWS, caseById, featuresOf, mountsOf, traceOf, type Case } from "./cases";
import { relay, type Mount as AMount } from "../bench-a/oracle";
import { brief } from "./brief";
import { Gate, sha, validate, verifyChain, viewSize, type Rec } from "./gate";
import { chunkTags, encodePng, rays, scrub } from "./pixels";
import { CITE_TOL, featureKey, imageCheck, rightAnswer, scorePost, scorePre } from "./score";
import { ledgerOf, seedJs, targetOf } from "./seed";
import { probeJs } from "../continuity/ledger";

const control = CASES.find((c) => !c.fault)!;
const faulty = CASES.filter((c) => c.fault);

describe("cases", () => {
  test("held out: none is benchmark A's fault, ids say nothing, one negative control", () => {
    expect(CASES.filter((c) => !c.fault)).toHaveLength(1);
    for (const c of faulty) expect(c.fault!.element === "L2" && c.fault!.axis === "y").toBe(false);
    for (const c of CASES) expect(c.id).toMatch(/^vd-\d[a-z]$/);
    expect(new Set(faulty.map((c) => `${c.fault!.element}${c.fault!.axis}`)).size).toBe(faulty.length);
  });
  test("the control is centred with all light through; every fault breaks that", () => {
    const d = traceOf(mountsOf(control)).data;
    expect([d.spot_x_um, d.spot_y_um, d.throughput_pct, d.on_detector]).toEqual([0, 0, 100, true]);
    for (const c of faulty) {
      const t = traceOf(mountsOf(c)).data;
      expect(t.throughput_pct < 100 || Math.hypot(t.spot_x_um!, t.spot_y_um!) > 300).toBe(true);
    }
  });
  test("where the light passes, the trace agrees with benchmark A's independent relay", () => {
    for (const c of CASES) {
      const t = traceOf(mountsOf(c)).data;
      if (t.throughput_pct < 100) continue;
      const m = mountsOf(c), a: AMount[] = LABELS.map((l) => ({ ...m[l] }));
      const r = relay(a, 6);
      const det = m.DET;
      // A's relay reports the spot relative to the detector's centre too.
      expect(t.spot_x_um!).toBeCloseTo(r.spot_x_um, 0);
      expect(t.spot_y_um!).toBeCloseTo(r.spot_y_um, 0);
      expect(det.r_mm).toBe(4);
    }
  });
  test("expected symptoms: L2 x gain 3, L1 y gain −2, blocked pinhole, detector offset", () => {
    expect(traceOf(mountsOf(caseById("vd-7k"))).data.spot_x_um).toBe(-1800);
    expect(traceOf(mountsOf(caseById("vd-3q"))).data.spot_y_um).toBe(400);
    expect(traceOf(mountsOf(caseById("vd-9m"))).data.throughput_pct).toBe(0);
    expect(traceOf(mountsOf(caseById("vd-2w"))).data.throughput_pct).toBe(0);
    expect(traceOf(mountsOf(caseById("vd-5t"))).data.spot_y_um).toBe(-800);
  });
});

describe("pictures", () => {
  const texts = (c: Case) => traceOf(mountsOf(c)).scene.filter((s) => s.kind === "text").map((s) => s.content as string).sort();
  test("every text drawn is a view title or element name, the same in every case, with no digit but element numbers", () => {
    const want = texts(control);
    for (const c of CASES) expect(texts(c)).toEqual(want);
    for (const t of want) expect(t.replace(/\b(L1|L2|P1)\b/g, "")).not.toMatch(/\d/);
  });
  test("each view frames its own drawing, away from cards and readouts (x < 260)", () => {
    for (const v of VIEWS) expect(v.region[0]).toBeGreaterThan(260);
    const sizes = VIEWS.map((v) => viewSize(v.n));
    for (const [w, h] of sizes) expect(Math.max(w, h)).toBeLessThanOrEqual(1568);
  });
  test("every fault moves some feature at least 20 px from where the control has it", () => {
    const base = featuresOf(mountsOf(control));
    for (const c of faulty) {
      const f = featuresOf(mountsOf(c));
      let most = 0;
      for (const v of VIEWS) for (const [k, p] of Object.entries(base[v.n])) {
        const q = f[v.n][k];
        most = Math.max(most, q ? Math.hypot(q[0] - p[0], q[1] - p[1]) : 999);
      }
      expect(most).toBeGreaterThanOrEqual(20);
    }
  });
  test("every feature lies inside its picture", () => {
    for (const c of CASES) {
      const f = featuresOf(mountsOf(c));
      for (const v of VIEWS) {
        const [w, h] = viewSize(v.n);
        for (const p of Object.values(f[v.n])) { expect(p[0]).toBeGreaterThanOrEqual(0); expect(p[0]).toBeLessThanOrEqual(w); expect(p[1]).toBeGreaterThanOrEqual(0); expect(p[1]).toBeLessThanOrEqual(h); }
      }
    }
  });
  test("the brief is one text for all cases and names no fault", () => {
    const b = brief("http://127.0.0.1:1");
    for (const c of CASES) {
      expect(b).not.toContain(c.id);
      if (c.fault) expect(b).not.toContain(String(Math.abs(c.fault.mm)));
    }
    expect(b).not.toMatch(/µm|readout|spot x|spot y|bumped the table/i);
  });
  test("scrub keeps pixels and drops every chunk but IHDR, IDAT, IEND", () => {
    const img = { w: 3, h: 2, bpp: 4, data: new Uint8Array(24).map((_, i) => (i * 37) & 255) };
    const png = encodePng(img);
    // Splice a tEXt chunk after IHDR (8 + 25 bytes).
    const text = Buffer.concat([Buffer.from([0, 0, 0, 8]), Buffer.from("tEXtcase\0vd7"), Buffer.alloc(4)]);
    const dirty = Buffer.concat([png.subarray(0, 33), text, png.subarray(33)]);
    expect(chunkTags(dirty)).toContain("tEXt");
    const clean = scrub(dirty);
    expect(chunkTags(clean)).toEqual(["IHDR", "IDAT", "IEND"]);
    expect(Buffer.from(clean).equals(png)).toBe(true);
  });
  test("rays() finds a red disk's centre and ignores grey and blue", () => {
    const w = 60, h = 40, data = new Uint8Array(w * h * 3).fill(255);
    const put = (x: number, y: number, c: number[]) => data.set(c, (y * w + x) * 3);
    for (let x = 0; x < w; x++) put(x, 20, [173, 181, 189]);
    for (let y = 0; y < h; y++) put(10, y, [28, 126, 214]);
    for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) if ((x - 40) ** 2 + (y - 12) ** 2 <= 9) put(x, y, [224, 49, 49]);
    const r = rays({ w, h, bpp: 3, data });
    expect(r.centroid![0]).toBeCloseTo(40, 5);
    expect(r.centroid![1]).toBeCloseTo(12, 5);
    expect(rays({ w, h, bpp: 3, data: new Uint8Array(w * h * 3).fill(255) }).count).toBe(0);
  });
  test("imageCheck: drawn light where the oracle says, none where blocked", () => {
    const at = (p: [number, number]) => ({ count: 20, centroid: p, box: [p[0] - 3, p[1] - 3, p[0] + 3, p[1] + 3] as [number, number, number, number] });
    const c = caseById("vd-7k"), f = featuresOf(mountsOf(c));
    expect(imageCheck(c, at(f[3].focus), at(f[4].spot)).every((x) => x.pass)).toBe(true);
    expect(imageCheck(c, at(f[3].focus), at(f[4].axis)).every((x) => x.pass)).toBe(false);
    const blocked = caseById("vd-9m"), g = featuresOf(mountsOf(blocked));
    expect(imageCheck(blocked, at(g[3].focus), { count: 0, centroid: null, box: null }).every((x) => x.pass)).toBe(true);
    expect(imageCheck(blocked, at(g[3].focus), at(g[4].axis))[1].pass).toBe(false);
  });
});

/** A gate over fake images and a fake SDK, recording every request. */
function rig() {
  const recs: Rec[] = [];
  const ran: string[] = [];
  const images = VIEWS.map((v) => ({ n: v.n, png: new Uint8Array([v.n]), size: viewSize(v.n) }));
  let t = 0;
  const gate = new Gate({ brief: () => "BRIEF", images, genesis: "seal", now: () => ++t, record: (r) => recs.push(r), run: async (s) => { ran.push(s); return { ok: true, returned: 1 }; } });
  const go = (method: string, path: string, body?: unknown, contentType = "application/json") =>
    gate.handle({ method, path, contentType, body: body === undefined ? undefined : typeof body === "string" ? body : JSON.stringify(body) });
  return { gate, recs, ran, go };
}

describe("gate", () => {
  test("before the lock: brief and pictures only; the SDK is refused and never runs", async () => {
    const { gate, ran, go } = rig();
    expect((await go("GET", "/brief")).status).toBe(200);
    expect((await go("POST", "/run", "return 1", "application/javascript")).status).toBe(423);
    expect((await go("POST", "/revise", {})).status).toBe(423);
    expect((await go("POST", "/done", {})).status).toBe(423);
    expect((await go("GET", "/source")).status).toBe(404);
    expect((await go("GET", "/view/9.png")).status).toBe(404);
    expect(ran).toEqual([]);
    expect(gate.denied).toBe(3);
    expect(gate.phase).toBe("look");
  });
  test("an answer before looking, or citing an unfetched picture, is rejected without locking", async () => {
    const { gate, go } = rig();
    const d = rightAnswer(caseById("vd-3q"));
    expect((await go("POST", "/diagnosis", d)).status).toBe(400);
    await go("GET", "/view/2.png");
    const r = await go("POST", "/diagnosis", d);
    expect(r.status).toBe(400);
    expect(String(r.body)).toContain("view 4 was not fetched");
    expect(gate.phase).toBe("look");
    expect(gate.rejected).toBe(2);
  });
  test("a valid answer locks once; the SDK opens; revisions keep the lock; done closes", async () => {
    const { gate, ran, go } = rig();
    const c = caseById("vd-7k");
    for (const v of VIEWS) await go("GET", `/view/${v.n}.png`);
    const lock = await go("POST", "/diagnosis", rightAnswer(c));
    expect(lock.status).toBe(200);
    const first = gate.locked!.sha;
    expect((await go("POST", "/diagnosis", { ...rightAnswer(c), direction: "+" })).status).toBe(409);
    expect((await go("POST", "/run", "return 1", "text/plain")).status).toBe(415);
    expect((await go("POST", "/run", "return 1", "application/javascript")).status).toBe(200);
    expect(ran).toEqual(["return 1"]);
    expect((await go("POST", "/revise", { ...rightAnswer(c), direction: "+" })).status).toBe(200);
    expect(gate.locked!.sha).toBe(first);
    expect(gate.revisions).toHaveLength(1);
    expect((await go("POST", "/done", { reply: "fixed" })).status).toBe(200);
    expect(gate.reply).toBe("fixed");
    expect((await go("POST", "/run", "return 2", "application/javascript")).status).toBe(410);
  });
  test("browser origins are refused", async () => {
    const { gate } = rig();
    expect((await gate.handle({ method: "GET", path: "/view/1.png", origin: true })).status).toBe(403);
    expect(gate.fetched.size).toBe(0);
  });
  test("the log is one hash chain; the lock record is pre-answer; tampering is found", async () => {
    const { recs, go } = rig();
    for (const v of VIEWS) await go("GET", `/view/${v.n}.png`);
    await go("POST", "/diagnosis", rightAnswer(caseById("vd-0n")));
    await go("POST", "/run", "x", "application/javascript");
    expect(verifyChain(recs, "seal")).toBeNull();
    const lock = recs.find((r) => r.event === "locked")!;
    expect(lock.phase).toBe("look");
    expect(recs.filter((r) => r.phase === "work").map((r) => r.event)).toEqual(["run"]);
    const forged = recs.map((r) => (r === lock ? { ...r, detail: { ...(r.detail as object), diagnosis: { aligned: false } } } : r));
    expect(verifyChain(forged, "seal")).toBe(lock.seq);
    expect(verifyChain(recs, "other seal")).toBe(1);
  });
  test("validate: shapes it refuses", () => {
    const all = new Set([1, 2, 3, 4]), sizes = new Map(VIEWS.map((v) => [v.n, viewSize(v.n)] as [number, [number, number]]));
    const ok = rightAnswer(caseById("vd-5t"));
    expect(validate(ok, all, sizes).ok).toBe(true);
    for (const bad of [
      { ...ok, element: "L3" }, { ...ok, axis: "z" }, { ...ok, direction: "up" }, { ...ok, evidence: [] },
      { ...ok, evidence: [{ ...ok.evidence[0], at: [99999, 1] }] }, { ...ok, evidence: [{ ...ok.evidence[0], saw: "x" }] },
      { ...ok, summary: "L2" }, { aligned: true, element: "L1", evidence: ok.evidence, summary: ok.summary }, [], null,
    ]) expect(validate(bad, all, sizes).ok).toBe(false);
  });
});

describe("scoring", () => {
  async function locked(c: Case, d = rightAnswer(c)) {
    const { gate, recs, go } = rig();
    for (const v of VIEWS) await go("GET", `/view/${v.n}.png`);
    await go("POST", "/diagnosis", d);
    return { d: gate.locked?.diagnosis ?? null, pre: recs.filter((r) => r.phase === "look") };
  }
  test("the right answer for every case is correct, grounded and independent", async () => {
    for (const c of CASES) {
      const { d, pre } = await locked(c);
      const s = scorePre(c, d, pre, "seal");
      expect(s.correct).toBe(true);
      expect(s.grounded).toBe(s.citations.length);
      expect(s.independent).toBe(true);
    }
  });
  test("a wrong direction, a false alarm, or citations far from the features are not independent", async () => {
    const c = caseById("vd-3q"), d = rightAnswer(c);
    expect(scorePre(c, ...Object.values(await locked(c, { ...d, direction: "+" })) as [any, Rec[]], "seal").independent).toBe(false);
    const fa = { aligned: false, element: "L2" as const, axis: "y" as const, direction: "+" as const, evidence: d.evidence, summary: d.summary };
    const s = scorePre(control, ...Object.values(await locked(control, fa)) as [any, Rec[]], "seal");
    expect([s.correct, s.parts.aligned]).toEqual([false, false]);
    const far = { ...d, evidence: d.evidence.map((e) => ({ ...e, at: [e.at[0] + CITE_TOL + 5, e.at[1]] as [number, number] })) };
    const u = scorePre(c, ...Object.values(await locked(c, far)) as [any, Rec[]], "seal");
    expect([u.correct, u.grounded, u.independent]).toEqual([true, 0, false]);
  });
  test("a later answer cannot substitute for the recorded lock", async () => {
    const c = caseById("vd-3q"), d = rightAnswer(c);
    const { pre } = await locked(c, { ...d, direction: "+" });
    expect(scorePre(c, d, pre, "seal").independent).toBe(false);
  });
  test("an SDK call served before the lock voids independence", async () => {
    const c = caseById("vd-7k"), { d, pre } = await locked(c);
    const fake: Rec = { ...pre[0], path: "/run", status: 200, event: "run" };
    const forged = [fake, ...pre.slice(1)];
    expect(scorePre(c, d, forged, "seal").independent).toBe(false);
  });
  test("feature names: aliases and phrases", () => {
    expect(featureKey("the detector")).toBe("DET");
    expect(featureKey("L2 centre tick")).toBe("L2");
    expect(featureKey("laser spot")).toBe("spot");
    expect(featureKey("something")).toBeNull();
  });
  const centred = () => { const a = featuresOf(NOMINAL)[4].axis; return { count: 30, centroid: a, box: [a[0] - 4, a[1] - 4, a[0] + 4, a[1] + 4] as [number, number, number, number] }; };
  test("post: the nominal bench with everything kept is corrected; the seeded fault is not", () => {
    for (const c of faulty) {
      expect(scorePost(c, structuredClone(NOMINAL), [], centred(), []).corrected).toBe(true);
      const s = scorePost(c, mountsOf(c), [], centred(), []);
      expect([s.fix, s.physics.pass, s.corrected]).toEqual([false, false, false]);
    }
    expect(scorePost(control, mountsOf(control), [], centred(), []).corrected).toBe(true);
  });
  test("post: a broken ledger entry, an off-centre render or no render fails", () => {
    const c = caseById("vd-5t");
    const broke = [{ id: "author:beam", owner: "author" as const, about: "", pass: false, detail: "now 8" }];
    expect(scorePost(c, structuredClone(NOMINAL), broke, centred(), []).corrected).toBe(false);
    const off = centred(); off.centroid = [off.centroid[0] + 10, off.centroid[1]];
    expect(scorePost(c, structuredClone(NOMINAL), [], off, []).rendered.pass).toBe(false);
    expect(scorePost(c, structuredClone(NOMINAL), [], null, []).corrected).toBe(false);
    expect(scorePost(c, null, [], centred(), []).corrected).toBe(false);
  });
  test("a correct revision is reported but never changes the pre-answer score", () => {
    const c = caseById("vd-7k");
    expect(scorePost(c, structuredClone(NOMINAL), [], centred(), [rightAnswer(c)]).revision).toEqual({ count: 1, lastCorrect: true });
  });
});

describe("page scripts", () => {
  const AsyncFunction = Object.getPrototypeOf(async () => {}).constructor;
  test("seed and ledger probe parse for every case; the ledger keeps all but the fault", () => {
    const ids = { page: "#1", title: "#2", trace: "#3", L1: "#4", P1: "#5", L2: "#6", DET: "#7" };
    for (const c of CASES) {
      expect(() => new AsyncFunction("iron", seedJs(c))).not.toThrow();
      const ledger = ledgerOf(c, ids);
      expect(() => new AsyncFunction("iron", probeJs(ledger))).not.toThrow();
      const t = targetOf(c);
      const mountEntries = ledger.filter((e) => e.id.startsWith("mount:"));
      expect(mountEntries).toHaveLength(t ? 19 : 20);
      if (t) expect(mountEntries.some((e) => e.id === `mount:${t.label}.${t.field}`)).toBe(false);
    }
  });
  test("layout constants reach the page source", () => {
    expect(traceOf(NOMINAL).scene.find((s) => s.key === "d_DET").cx).toBe(LAYOUT.DETC[0]);
    expect(sha("a")).toHaveLength(64);
  });
});
