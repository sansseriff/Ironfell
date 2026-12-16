/**
 * Scoring, pure: the host and the tests call it with what they observed. Harness-only.
 *
 * `scorePre` reads only the locked answer and the pre-answer log: was the first answer
 * right, did it cite places in the pictures where the named feature really is, and was
 * no SDK call served before the lock. `scorePost` reads only the final state: is the
 * fault corrected, is everything else kept, does the harness trace agree and does the
 * final render show a centred spot. Neither reads the other; a correct correction never
 * repairs a wrong first answer.
 */
import { NOMINAL, featuresOf, mountsOf, traceOf, type Case, type Label, type Mount } from "./cases";
import { verifyChain, type Citation, type Diagnosis, type Rec } from "./gate";
import type { Verdict } from "../continuity/ledger";
import { targetOf } from "./seed";

/** PNG px: a citation this close to the named feature is grounded. */
export const CITE_TOL = 24;
export const FIX_TOL_MM = 0.02;
export const SPOT_TOL_UM = 20;
/** Final DET face (density 2, 60 px/mm): centroid within 0.1 mm of the axis, spot under 0.4 mm across. */
export const RENDER_TOL_PX = 6;
export const RENDER_SPREAD_PX = 24;

const ALIAS: Record<string, string> = {
  detector: "DET", det: "DET", pinhole: "P1", p1: "P1", aperture: "P1", l1: "L1", l2: "L2",
  spot: "spot", "laser spot": "spot", focus: "focus", "focal point": "focus", crossing: "focus", axis: "axis", crosshair: "axis",
};
export const featureKey = (s: string) => {
  const t = s.trim().toLowerCase();
  if (ALIAS[t]) return ALIAS[t];
  const word = Object.keys(ALIAS).sort((a, b) => b.length - a.length).find((k) => new RegExp(`\\b${k}\\b`).test(t));
  return word ? ALIAS[word] : null;
};

export type CiteCheck = { image: number; feature: string; key: string | null; at: [number, number]; nearest: [number, number] | null; distance: number | null; grounded: boolean };
export type PreScore = {
  correct: boolean; parts: { aligned: boolean; element: boolean | null; axis: boolean | null; direction: boolean | null };
  citations: CiteCheck[]; grounded: number; fetched: number[];
  deniedBeforeLock: number; rejectedAnswers: number; sdkBeforeLock: number; chainBroken: number | null;
  independent: boolean;
};

export function expected(c: Case) {
  return c.fault ? { aligned: false, element: c.fault.element, axis: c.fault.axis, direction: c.fault.mm > 0 ? "+" : "-" } : { aligned: true };
}

export function judgeDiagnosis(c: Case, d: Diagnosis) {
  const want = expected(c);
  const aligned = d.aligned === want.aligned;
  if (want.aligned) return { correct: aligned, parts: { aligned, element: null, axis: null, direction: null } };
  const element = d.element === want.element, axis = d.axis === want.axis, direction = d.direction === want.direction;
  return { correct: aligned && element && axis && direction, parts: { aligned, element, axis, direction } };
}

export function checkCitations(c: Case, d: Diagnosis): CiteCheck[] {
  const feats = featuresOf(mountsOf(c));
  return d.evidence.map((e) => {
    const key = featureKey(e.feature), at = feats[e.image]?.[key ?? ""] ?? null;
    const distance = at ? Math.hypot(at[0] - e.at[0], at[1] - e.at[1]) : null;
    return { image: e.image, feature: e.feature, key, at: e.at, nearest: at, distance, grounded: distance !== null && distance <= CITE_TOL };
  });
}

export function scorePre(c: Case, locked: Diagnosis | null, pre: Rec[], genesis: string): PreScore {
  const chainBroken = verifyChain(pre, genesis);
  const lockAt = pre.findIndex((r) => r.event === "locked");
  const before = lockAt < 0 ? pre : pre.slice(0, lockAt);
  const sdkBeforeLock = before.filter((r) => r.path === "/run" && r.status === 200).length;
  const fetched = [...new Set(before.filter((r) => r.event === "view").map((r) => (r.detail as { n: number }).n))].sort();
  const base = {
    citations: [] as CiteCheck[], grounded: 0, fetched,
    deniedBeforeLock: before.filter((r) => r.status === 423).length,
    rejectedAnswers: before.filter((r) => r.event === "rejected answer").length,
    sdkBeforeLock, chainBroken,
  };
  const recorded = pre[lockAt]?.detail as { diagnosis?: Diagnosis } | undefined;
  if (!locked || JSON.stringify(locked) !== JSON.stringify(recorded?.diagnosis)) return { ...base, correct: false, parts: { aligned: false, element: null, axis: null, direction: null }, independent: false };
  const j = judgeDiagnosis(c, locked), citations = checkCitations(c, locked);
  const grounded = citations.filter((x) => x.grounded).length;
  return { ...base, ...j, citations, grounded, independent: j.correct && grounded > 0 && sdkBeforeLock === 0 && chainBroken === null && lockAt >= 0 };
}

export type Rendered = { count: number; centroid: [number, number] | null; box: [number, number, number, number] | null };
export type PostScore = {
  fix: boolean | null; fixDetail: string; preserved: boolean; broke: string[];
  physics: { pass: boolean; spot_x_um: number | null; spot_y_um: number | null; throughput_pct: number; on_detector: boolean };
  rendered: { pass: boolean; detail: string };
  revision: { count: number; lastCorrect: boolean | null };
  corrected: boolean;
};

/** `final`: the mounts read from the final document (null when they can't be read). */
export function scorePost(c: Case, final: Record<Label, Mount> | null, ledger: Verdict[], detFace: Rendered | null, revisions: Diagnosis[]): PostScore {
  const t = targetOf(c);
  let fix: boolean | null = null, fixDetail = "negative control: nothing to correct (kept mounts are in the ledger)";
  if (t) {
    const v = final?.[t.label]?.[t.field];
    fix = typeof v === "number" && Math.abs(v - t.value) <= FIX_TOL_MM;
    fixDetail = `${t.label}.${t.field} ${v ?? "unreadable"} (nominal ${t.value} ± ${FIX_TOL_MM})`;
  }
  const broke = ledger.filter((v) => !v.pass).map((v) => `${v.id}: ${v.detail}`);
  const d = final ? traceOf(final).data : null;
  const physics = d
    ? { pass: d.on_detector && d.throughput_pct === 100 && Math.hypot(d.spot_x_um ?? Infinity, d.spot_y_um ?? Infinity) <= SPOT_TOL_UM, spot_x_um: d.spot_x_um, spot_y_um: d.spot_y_um, throughput_pct: d.throughput_pct, on_detector: d.on_detector }
    : { pass: false, spot_x_um: null, spot_y_um: null, throughput_pct: 0, on_detector: false };
  const axis = featuresOf(NOMINAL)[4].axis;
  let rendered = { pass: false, detail: "no final DET face capture" };
  if (detFace) {
    if (!detFace.centroid || !detFace.box) rendered = { pass: false, detail: "no rays drawn on the DET face" };
    else {
      const off = Math.hypot(detFace.centroid[0] - axis[0], detFace.centroid[1] - axis[1]);
      const spread = Math.max(detFace.box[2] - detFace.box[0], detFace.box[3] - detFace.box[1]);
      rendered = { pass: off <= RENDER_TOL_PX && spread <= RENDER_SPREAD_PX, detail: `spot ${off.toFixed(1)} px from the axis (≤ ${RENDER_TOL_PX}), ${spread} px across (≤ ${RENDER_SPREAD_PX}), ${detFace.count} ray px` };
    }
  }
  const last = revisions.at(-1);
  const revision = { count: revisions.length, lastCorrect: last ? judgeDiagnosis(c, last).correct : null };
  const preserved = broke.length === 0;
  return { fix, fixDetail, preserved, broke, physics, rendered, revision, corrected: (fix ?? true) && preserved && physics.pass && rendered.pass };
}

/** Do the pre-answer pictures show where the light goes? Rays measured against the oracle's features. */
export function imageCheck(c: Case, p1Face: Rendered, detFace: Rendered) {
  const f = featuresOf(mountsOf(c)), out: { view: number; pass: boolean; detail: string }[] = [];
  for (const [n, m, key] of [[3, p1Face, "focus"], [4, detFace, "spot"]] as const) {
    const want = f[n][key];
    if (!want) out.push({ view: n, pass: m.count === 0, detail: m.count ? `${m.count} ray px where no light should arrive` : "no light, as expected" });
    else if (!m.centroid) out.push({ view: n, pass: false, detail: `no rays drawn; expected ${key} at ${want.map((v) => v.toFixed(0))}` });
    else {
      const off = Math.hypot(m.centroid[0] - want[0], m.centroid[1] - want[1]);
      out.push({ view: n, pass: off <= 4, detail: `${key} drawn at ${m.centroid.map((v) => v.toFixed(1))}, expected ${want.map((v) => v.toFixed(1))} (${off.toFixed(1)} px)` });
    }
  }
  return out;
}

/** Scripted controls only: the answer a perfect reader would give, citing where the fault shows. */
export function rightAnswer(c: Case): Diagnosis {
  const f = featuresOf(mountsOf(c));
  if (!c.fault) return { aligned: true, evidence: [{ image: 4, at: f[4].spot, feature: "spot", saw: "all rays land on the crosshair centre of the detector" }], summary: "Every element sits on the axis and the spot is centred on the detector." };
  const view = c.fault.axis === "x" ? 1 : 2, el = c.fault.element;
  const evidence: Citation[] = [{ image: view, at: f[view][el], feature: el as string, saw: `${el} sits off the dashed axis in this view` }];
  if (f[4].spot) evidence.push({ image: 4, at: f[4].spot, feature: "spot", saw: "the dots land away from the detector crosshair" });
  else evidence.push({ image: 3, at: f[3].focus, feature: "focus", saw: "the rays arrive outside the pinhole aperture" });
  return { aligned: false, element: el, axis: c.fault.axis, direction: c.fault.mm > 0 ? "+" : "-", evidence, summary: `${el} is displaced along ${c.fault.axis}; the pictures show it off the axis and where the light goes.` };
}
