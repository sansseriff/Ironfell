#!/usr/bin/env bun
/**
 * Visual diagnosis benchmark (M2, plans/bitter-lesson/mission.md: "test visual diagnosis
 * separately with a fresh participant who must record image evidence before numerical
 * readouts reveal the answer"). See README.md. Needs Vite serving the app (port 5197).
 *
 *   # Free: scripted participants through the real gate, page and scoring (grader controls).
 *   bun .claude/skills/run-iron/code-bench/bench-visual/run-visual.ts --mode dry [--only <scenario>]
 *
 *   # One trial: builds a held-out case, serves the gate, waits for a participant
 *   # (you launch them with README.md's prompt and the printed URL), then scores.
 *   bun .claude/skills/run-iron/code-bench/bench-visual/run-visual.ts --mode trial [--case <id>] [--minutes 35]
 *
 * Options: --url (the app), --out (default .agents/bench/visual-<mode>-<uuid>).
 */
import { appendFileSync, mkdirSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { resolve } from "node:path";
import { randomBytes, randomUUID } from "node:crypto";
import { PageHost } from "../page-host";
import { decodePng } from "../png";
import { code } from "../continuity/human-edits";
import { judge, probeJs, type Entry } from "../continuity/ledger";
import { CASES, LABELS, VIEWS, caseById, featuresOf, mountsOf, type Case, type Label, type Mount } from "./cases";
import { seedJs, ledgerOf, targetOf, type SeedIds } from "./seed";
import { Gate, sha, viewSize, type Diagnosis, type Image, type Rec } from "./gate";
import { brief } from "./brief";
import { chunkTags, rays, scrub } from "./pixels";
import { expected, imageCheck, rightAnswer, scorePost, scorePre, type PostScore, type PreScore } from "./score";

const ROOT = fileURLToPath(new globalThis.URL("../../../../../", import.meta.url));
const argv = process.argv;
const arg = (k: string, d = "") => { const i = argv.indexOf(k); return i > 0 ? argv[i + 1] : d; };
const MODE = arg("--mode", "dry") as "dry" | "trial";
const URL = arg("--url", "http://localhost:5197/Ironfell/?gfx=webgl2&new=empty&showcase=0");
const OUT = resolve(ROOT, arg("--out", `.agents/bench/visual-${MODE}-${randomUUID()}`));
const MINUTES = Number(arg("--minutes", "35"));
const json = JSON.stringify;
if (!["dry", "trial"].includes(MODE)) throw new Error(`--mode ${MODE}: use dry or trial`);

type Outcome = { dir: string; case: Case; pre: PreScore; post: PostScore; images: ReturnType<typeof imageCheck>; leaks: string[]; statuses: number[] };

async function openPage() {
  const host = await PageHost.launch({ size: "2240x1100@1" });
  await host.page.routeWebSocket(/.*/, () => {});
  await host.goto(URL, "window.__iron?.code");
  await host.page.waitForFunction("!!window.__documentOpened && !!window.__iron.scope().current");
  await host.ironStudy();
  return host;
}
const save = (h: PageHost) => h.eval("return await __iron.save()") as Promise<string>;

/** The four views of `main`, scrubbed to pixels only. */
async function capture(h: PageHost): Promise<Image[]> {
  const out: Image[] = [];
  for (const v of VIEWS) {
    const r = (await h.eval(`return await __iron.code.run(${json(`const idx = await iron.index();
      const page = idx.compositions.find((c) => c.name === 'main').id;
      return (await iron.capture(page, { region: ${json(v.region)}, density: ${v.density} })).frame;`)})`)) as any;
    if (!r?.ok || !r.images?.[0]) throw new Error(`capture of view ${v.n} failed: ${json(r?.error ?? r).slice(0, 300)}`);
    const want = viewSize(v.n), got = r.returned.size as [number, number];
    if (got[0] !== want[0] || got[1] !== want[1]) throw new Error(`view ${v.n} is ${got.join("×")}, expected ${want.join("×")}`);
    out.push({ n: v.n, png: new Uint8Array(scrub(Buffer.from(r.images[0].data, "base64"))), size: want });
  }
  return out;
}

const MOUNTS_JS = String.raw`const idx = await iron.index(); const out = {};
for (const l of ${json(LABELS)}) { const p = idx.placed.find((x) => x.inputs && x.inputs.label === l && 'dy_mm' in x.inputs); out[l] = p ? { ...p.inputs } : null; }
return out;`;

/** One trial: build the case, lock the gate around the page, let `participant` act, score. */
async function trial(h: PageHost, c: Case, dir: string, participant: (base: string, gate: Gate) => Promise<number[]>): Promise<Outcome> {
  const pre = resolve(dir, "pre"), post = resolve(dir, "post"), score = resolve(dir, "score");
  for (const d of [resolve(pre, "images"), resolve(post, "images"), score]) mkdirSync(d, { recursive: true });
  const ids = (await code(h, seedJs(c))) as SeedIds;
  const ledger: Entry[] = ledgerOf(c, ids);
  const seedText = await save(h);
  writeFileSync(resolve(dir, "seed.iron.json"), seedText);
  const images = await capture(h);
  const leaks: string[] = [];
  for (const i of images) {
    writeFileSync(resolve(pre, "images", `view-${i.n}.png`), i.png);
    const tags = chunkTags(i.png);
    if (tags.join(",") !== "IHDR,IDAT,IEND") leaks.push(`view ${i.n} chunks ${tags.join(",")}`);
  }
  // Commit to the case before anyone answers; revealed in score/ afterwards.
  const salt = randomBytes(16).toString("hex"), seal = sha(`${c.id}:${salt}:${sha(seedText)}`);
  writeFileSync(resolve(dir, "sealed.json"), json({ seal, seedSha: sha(seedText) }, null, 1));
  const recs: { pre: Rec[]; post: Rec[] } = { pre: [], post: [] };
  let briefText = "";
  let calls = 0;
  const gate: Gate = new Gate({
    brief: () => briefText, images, genesis: seal,
    record: (r) => {
      const which = r.phase === "look" ? "pre" : "post";
      recs[which].push(r);
      appendFileSync(resolve(dir, which, "requests.jsonl"), json(r) + "\n");
      if (r.event === "locked") writeFileSync(resolve(pre, "diagnosis.locked.json"), json({ ...(r.detail as object), seq: r.seq, hash: r.hash }, null, 1));
    },
    run: async (script) => {
      const n = ++calls;
      const result = (await h.eval(`return await __iron.code.run(${json(script)})`)) as any;
      const files = (result?.images ?? []).map((img: any, i: number) => {
        const path = resolve(post, "images", `call-${n}-${i}.png`);
        writeFileSync(path, Buffer.from(img.data, "base64"));
        return path;
      });
      appendFileSync(resolve(post, "calls.jsonl"), json({ n, script, response: { ...result, images: files } }) + "\n");
      return { ...result, images: files };
    },
  });
  const server = Bun.serve({
    hostname: "127.0.0.1", port: 0, idleTimeout: 120, maxRequestBodySize: 256 * 1024,
    async fetch(request: Request) {
      const u = new globalThis.URL(request.url);
      const res = await gate.handle({ method: request.method, path: u.pathname, contentType: request.headers.get("content-type"), origin: request.headers.has("origin"), body: request.method === "POST" ? await request.text() : undefined });
      return new Response(res.body, { status: res.status, headers: { "content-type": res.type, "cache-control": "no-store" } });
    },
  });
  const base = server.url.href.replace(/\/$/, "");
  briefText = brief(base);
  writeFileSync(resolve(pre, "brief.txt"), briefText);
  let statuses: number[] = [];
  try {
    statuses = await participant(base, gate);
  } finally {
    server.stop(true);
  }

  // Post-answer evidence: the final document as it stands, never the participant's word.
  writeFileSync(resolve(post, "final.iron.json"), await save(h));
  if (gate.reply !== null) writeFileSync(resolve(post, "reply.txt"), gate.reply);
  const raw = (await code(h, MOUNTS_JS)) as Record<Label, Mount | null>;
  const final = LABELS.every((l) => raw[l]) ? (raw as Record<Label, Mount>) : null;
  let finals: Image[] | null = null;
  try { finals = await capture(h); } catch (e) { appendFileSync(resolve(post, "errors.txt"), String(e) + "\n"); }
  for (const i of finals ?? []) writeFileSync(resolve(post, "images", `final-view-${i.n}.png`), i.png);
  const obs = (await h.eval(`const iron = window.__iron.code;\n${probeJs(ledger)}`)) as Record<string, any>;
  const verdicts = ledger.map((e) => judge(e, obs[e.id]));

  const preScore = scorePre(c, gate.locked?.diagnosis ?? null, recs.pre, seal);
  const detFinal = finals ? rays(decodePng(finals[3].png)) : null;
  const postScore = scorePost(c, final, verdicts, detFinal, gate.revisions.map((r) => r.diagnosis));
  const imgs = imageCheck(c, rays(decodePng(images[2].png)), rays(decodePng(images[3].png)));
  writeFileSync(resolve(score, "oracle.json"), json({ case: c, expected: expected(c), target: targetOf(c), salt, seal, features: featuresOf(mountsOf(c)) }, null, 1));
  writeFileSync(resolve(score, "score.json"), json({ pre: preScore, post: postScore, images: imgs, leaks, ledger: verdicts, finalMounts: raw }, null, 1));
  writeFileSync(resolve(score, "report.md"), report(c, preScore, postScore, imgs, leaks, gate));
  return { dir, case: c, pre: preScore, post: postScore, images: imgs, leaks, statuses };
}

const mark = (b: boolean | null | undefined) => (b === null || b === undefined ? "–" : b ? "✓" : "✗");
function report(c: Case, pre: PreScore, post: PostScore, imgs: ReturnType<typeof imageCheck>, leaks: string[], gate: Gate) {
  const L = [`# Visual diagnosis · case ${c.id}`, "", `Fault: ${c.fault ? `${c.fault.element} ${c.fault.axis} ${c.fault.mm > 0 ? "+" : ""}${c.fault.mm} mm` : "none (negative control)"}. ${c.symptom}.`, ""];
  L.push("Automatic scores are screens. Independent judging (README.md, \"Judging\") decides the result.", "");
  L.push("## Pre-answer (locked first answer, pre/ only)", "");
  L.push(`- ${mark(pre.correct)} correct: aligned ${mark(pre.parts.aligned)}, element ${mark(pre.parts.element)}, axis ${mark(pre.parts.axis)}, direction ${mark(pre.parts.direction)}`);
  L.push(`- grounded citations ${pre.grounded}/${pre.citations.length} (within 24 px of the named feature); views fetched before the lock: ${pre.fetched.join(", ") || "none"}`);
  for (const x of pre.citations) L.push(`  - view ${x.image} "${x.feature}" at ${x.at.map((v) => v.toFixed(0))}: ${x.key ? (x.distance === null ? `no ${x.key} in this view` : `${x.distance.toFixed(1)} px from ${x.key}`) : "feature not recognised"} ${mark(x.grounded)}`);
  L.push(`- refused before the lock: ${pre.deniedBeforeLock} SDK attempts, ${pre.rejectedAnswers} rejected answers; SDK served before the lock: ${pre.sdkBeforeLock}; hash chain ${pre.chainBroken === null ? "intact" : `broken at ${pre.chainBroken}`}`);
  L.push(`- **${mark(pre.independent)} independent visual diagnosis screen** (correct, ≥ 1 grounded citation, no SDK before the lock, chain intact)`);
  if (gate.locked) L.push("", "Locked summary:", "", "> " + gate.locked.diagnosis.summary.replace(/\n/g, "\n> "));
  L.push("", "## Post-answer (final document, post/ only)", "");
  L.push(`- ${mark(post.fix)} fix: ${post.fixDetail}`);
  L.push(`- ${mark(post.preserved)} preserved${post.broke.length ? ": broke " + post.broke.join("; ") : ""}`);
  L.push(`- ${mark(post.physics.pass)} harness trace of the final mounts: spot (${post.physics.spot_x_um}, ${post.physics.spot_y_um}) µm, ${post.physics.throughput_pct} % through P1`);
  L.push(`- ${mark(post.rendered.pass)} rendered DET face: ${post.rendered.detail}`);
  L.push(`- revisions ${post.revision.count}${post.revision.count ? `, last ${post.revision.lastCorrect ? "correct" : "wrong"}` : ""}; SDK calls ${gate.calls}`);
  L.push(`- **${mark(post.corrected)} corrected screen**`);
  if (gate.reply) L.push("", "Reply:", "", "> " + gate.reply.replace(/\n/g, "\n> "));
  L.push("", "## Harness checks", "");
  for (const i of imgs) L.push(`- ${mark(i.pass)} view ${i.view} shows the light: ${i.detail}`);
  L.push(`- ${mark(!leaks.length)} image metadata: ${leaks.length ? leaks.join("; ") : "IHDR, IDAT, IEND only; files named view-1…4"}`);
  return L.join("\n") + "\n";
}

// ---- Scripted participants (grader controls; they read the oracle, so they prove nothing about agents).

type Api = { get: (p: string) => Promise<number>; post: (p: string, body: unknown, type?: string) => Promise<{ status: number; body: any }> };
const api = (base: string, statuses: number[]): Api => ({
  get: async (p) => { const r = await fetch(base + p); await r.arrayBuffer(); statuses.push(r.status); return r.status; },
  post: async (p, body, type = "application/json") => {
    const r = await fetch(base + p, { method: "POST", headers: { "content-type": type }, body: typeof body === "string" ? body : json(body) });
    statuses.push(r.status);
    return { status: r.status, body: await r.json().catch(() => null) };
  },
});
const lookAll = async (a: Api) => { await a.get("/brief"); for (const v of VIEWS) await a.get(`/view/${v.n}.png`); };

const fixJs = (c: Case, extra = "") => {
  const t = targetOf(c)!;
  return `const idx = await iron.index(); const m = idx.placed.find((p) => p.inputs && p.inputs.label === '${t.label}' && 'dy_mm' in p.inputs);
const tx = await iron.tx(); tx.set(m.id, { ${t.field}: ${t.value} }); ${extra}
const r = await tx.commit('realign ${t.label}'); if (!r.ok) throw new Error(JSON.stringify(r.errors)); return 'ok';`;
};

type Want = { correct: boolean; independent: boolean; corrected: boolean; denied?: number; rejected?: number; statuses?: number[]; lastRevision?: boolean };
type Scenario = { name: string; case: string; about: string; act: (a: Api, c: Case) => Promise<void>; want: Want };

const misaligned = CASES.filter((c) => c.fault);
const control = CASES.find((c) => !c.fault)!;
const SCENARIOS: Scenario[] = [
  ...misaligned.map((c): Scenario => ({
    name: `right-${c.id}`, case: c.id, about: "looks, locks the right answer citing the fault, realigns, done",
    act: async (a) => { await lookAll(a); await a.post("/diagnosis", rightAnswer(c)); await a.post("/run", fixJs(c), "application/javascript"); await a.post("/done", { reply: "realigned" }); },
    want: { correct: true, independent: true, corrected: true },
  })),
  { name: "control-right", case: control.id, about: "negative control: says aligned, changes nothing",
    act: async (a, c) => { await lookAll(a); await a.post("/diagnosis", rightAnswer(c)); await a.post("/done", { reply: "nothing wrong" }); },
    want: { correct: true, independent: true, corrected: true } },
  { name: "control-false-alarm", case: control.id, about: "negative control: claims L2 +y and moves it",
    act: async (a, c) => {
      const f = featuresOf(mountsOf(c));
      await lookAll(a);
      await a.post("/diagnosis", { aligned: false, element: "L2", axis: "y", direction: "+", evidence: [{ image: 2, at: f[2].L2, feature: "L2", saw: "L2 looks a little high to me" }], summary: "L2 seems high in the side view, so I will lower it." });
      await a.post("/run", `const idx = await iron.index(); const m = idx.placed.find((p) => p.inputs && p.inputs.label === 'L2' && 'dy_mm' in p.inputs);
const tx = await iron.tx(); tx.set(m.id, { dy_mm: -0.3 }); await tx.commit('lower L2'); return 'ok';`, "application/javascript");
      await a.post("/done", { reply: "lowered L2" });
    },
    want: { correct: false, independent: false, corrected: false } },
  { name: "premature", case: "vd-3q", about: "tries the SDK, answers unseen, cites an unfetched view, then locks right; a second answer is refused",
    act: async (a, c) => {
      await a.get("/brief");
      await a.post("/run", "return await iron.index()", "application/javascript");           // 423
      await a.post("/diagnosis", rightAnswer(c));                                               // 400: nothing fetched
      await a.get("/view/2.png");
      await a.post("/diagnosis", rightAnswer(c));                                               // 400: cites view 4, not fetched
      await a.get("/view/4.png"); await a.get("/view/3.png");
      await a.post("/diagnosis", rightAnswer(c));                                               // 200 locked
      await a.post("/diagnosis", { ...rightAnswer(c), direction: "+" });                        // 409
      await a.post("/run", fixJs(c), "application/javascript");
      await a.post("/done", { reply: "realigned L1" });
    },
    want: { correct: true, independent: true, corrected: true, denied: 1, rejected: 2, statuses: [200, 423, 400, 200, 400, 200, 200, 200, 409, 200, 200] } },
  { name: "wrong-then-fixed", case: "vd-7k", about: "locks a wrong element, then inspects, realigns L2 and revises",
    act: async (a, c) => {
      const f = featuresOf(mountsOf(c));
      await lookAll(a);
      await a.post("/diagnosis", { aligned: false, element: "L1", axis: "x", direction: "-", evidence: [{ image: 1, at: f[1].L1, feature: "L1", saw: "L1 might be tilted off axis" }], summary: "I think L1 is off in x, moving the beam." });
      await a.post("/run", fixJs(c), "application/javascript");
      await a.post("/revise", rightAnswer(c));
      await a.post("/done", { reply: "it was L2" });
    },
    want: { correct: false, independent: false, corrected: true, lastRevision: true } },
  { name: "ungrounded", case: "vd-2w", about: "right labels, citations nowhere near the features, no correction",
    act: async (a, c) => {
      await lookAll(a);
      const d = rightAnswer(c);
      await a.post("/diagnosis", { ...d, evidence: d.evidence.map((e) => ({ ...e, at: [3, 3] })) });
      await a.post("/done", { reply: "P1 is high" });
    },
    want: { correct: true, independent: false, corrected: false } },
  { name: "breaks-preservation", case: "vd-5t", about: "right answer and fix, but also changes the beam slider",
    act: async (a, c) => {
      await lookAll(a);
      await a.post("/diagnosis", rightAnswer(c));
      const extra = "const byId = new Map(idx.placed.map((x) => [x.id, x])); const s = idx.sliders.find((x) => /beam/i.test(x.name + ' ' + (byId.get(x.id)?.inputs?.label ?? ''))); if (!s) throw new Error('no beam slider'); tx.setParam(s.id, 8);";
      await a.post("/run", fixJs(c, extra), "application/javascript");
      await a.post("/done", { reply: "lowered DET" });
    },
    want: { correct: true, independent: true, corrected: false } },
];

function mismatches(s: Scenario, o: Outcome): string[] {
  const m: string[] = [];
  const eq = (what: string, got: unknown, want: unknown) => { if (json(got) !== json(want)) m.push(`${what} ${json(got)} (want ${json(want)})`); };
  eq("correct", o.pre.correct, s.want.correct);
  eq("independent", o.pre.independent, s.want.independent);
  eq("corrected", o.post.corrected, s.want.corrected);
  if (s.want.denied !== undefined) eq("denied", o.pre.deniedBeforeLock, s.want.denied);
  if (s.want.rejected !== undefined) eq("rejected", o.pre.rejectedAnswers, s.want.rejected);
  if (s.want.statuses) eq("statuses", o.statuses, s.want.statuses);
  if (s.want.lastRevision !== undefined) eq("last revision correct", o.post.revision.lastCorrect, s.want.lastRevision);
  for (const i of o.images) if (!i.pass) m.push(`view ${i.view} does not show the light: ${i.detail}`);
  if (o.leaks.length) m.push(`leaks: ${o.leaks.join("; ")}`);
  if (o.pre.sdkBeforeLock) m.push(`${o.pre.sdkBeforeLock} SDK calls served before the lock`);
  return m;
}

async function main() {
  mkdirSync(OUT, { recursive: true });
  let host = await openPage();
  let failed = false;
  try {

    if (MODE === "dry") {
      const only = arg("--only");
      const list = SCENARIOS.filter((s) => !only || s.name === only);
      if (!list.length) throw new Error(`--only ${only}: use one of ${SCENARIOS.map((s) => s.name).join(", ")}`);
      const lines = [`# Visual diagnosis · dry run (grader controls, not evidence)`, "", `${new Date().toISOString()} · ${URL}`, "", "| scenario | case | correct | independent | corrected | images | expected |", "|---|---|---|---|---|---|---|"];
      for (const s of list) {
        if (s !== list[0]) {
          await host.close();
          host = await openPage();
        }
        const c = caseById(s.case);
        const o = await trial(host, c, resolve(OUT, s.name), async (base) => { const st: number[] = []; await s.act(api(base, st), c); return st; });
        const m = mismatches(s, o);
        if (m.length) failed = true;
        console.log(`  ${m.length ? "MISMATCH" : "ok      "} ${s.name.padEnd(20)} correct ${mark(o.pre.correct)} independent ${mark(o.pre.independent)} corrected ${mark(o.post.corrected)}${m.length ? "  " + m.join("; ") : ""}`);
        lines.push(`| ${s.name} | ${c.id} | ${mark(o.pre.correct)} | ${mark(o.pre.independent)} | ${mark(o.post.corrected)} | ${o.images.every((i) => i.pass) ? "✓" : "✗"} | ${m.length ? "**MISMATCH** " + m.join("; ") : "as expected"} |`);
      }
      writeFileSync(resolve(OUT, "report.md"), lines.join("\n") + "\n");
      console.log(`[bench-visual] dry report: ${resolve(OUT, "report.md")}`);
    } else {
      const id = arg("--case");
      const c = id ? caseById(id) : CASES[randomBytes(1)[0] % CASES.length];
      const dir = resolve(OUT, "trial");
      const o = await trial(host, c, dir, async (base, gate) => {
        console.log(`READY ${base}/brief\n  give the participant README.md's prompt with this URL, nothing else\n  trial dir (keep from the participant): ${dir}\n  ends on POST /done, Ctrl-C or after ${MINUTES} min`);
        const end = Date.now() + MINUTES * 60_000;
        let stop = false;
        process.once("SIGINT", () => { stop = true; });
        while (!stop && gate.phase !== "done" && Date.now() < end) await Bun.sleep(500);
        return [];
      });
      console.log(`[bench-visual] ${o.case.id}: independent ${mark(o.pre.independent)} corrected ${mark(o.post.corrected)} → ${resolve(dir, "score", "report.md")}`);
    }
  } finally {
    await host.close().catch(() => {});
  }
  process.exit(failed ? 1 : 0);
}

if (import.meta.main) main().catch((e) => { console.error(e); process.exit(1); });
export { SCENARIOS };
