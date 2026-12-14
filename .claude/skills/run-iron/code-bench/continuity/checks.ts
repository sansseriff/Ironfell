/**
 * Turns script.ts's page checks into one read-only page script per turn. Each check body
 * sees `H` (helpers over the live document), `iron` (the read half of the code SDK) and
 * `memo` (what the person's edits observed, and earlier turns' readings), and returns
 * `{ pass, detail }`; `pass: null` means the check does not apply (its human edit skipped).
 */
import type { Check } from "./script";

export type CheckResult = { pass: boolean | null; detail: string };

/** Helpers every page check can use. Reads only. */
export const CHECK_LIB = String.raw`
const iron = window.__iron.code;
const idx = await iron.index();
const compId = (name) => idx.compositions.find((c) => c.name === name)?.id ?? null;
const main = compId('main');
const placedById = new Map(idx.placed.map((p) => [p.id, p]));
const sliders = idx.sliders.map((s) => ({ ...s, label: String(placedById.get(s.id)?.inputs?.label ?? s.name) }));
const models = [];
for (const m of idx.codeModels) {
  const full = await iron.get(m.id).catch(() => null);
  // composition is null for component kernels (the library's and the document's own); page models have one.
  models.push({ id: m.id, name: m.name, composition: m.composition, page: !!m.composition, status: m.status, error: m.error, src: String(full?.source ?? ''), data: full?.data ?? {} });
}
const values = await window.__iron.command({ op: 'leaf_json', nodes: idx.codeModels.map((m) => m.id), leaf: 'query.value' }).catch(() => ({}));
const flat = (recs) => (recs ?? []).flatMap((r) => [r, ...flat(r.children)]);
const recordsOf = (comp) => models.filter((m) => !comp || m.composition === comp).flatMap((m) => flat(values?.[m.id]?.scene));
let items = null;
const H = {
  idx, main, placed: idx.placed, sliders, models,
  slider: (re, not = /^$/) => sliders.find((s) => re.test(s.name + ' ' + s.label) && !not.test(s.name + ' ' + s.label)),
  async items() { return (items ??= await iron.sceneItems()); },
  drawn(key, comp = 'main') {
    const c = compId(comp);
    const s = (items ?? []).find((i) => i.key === key && (!c || i.composition === c));
    return s ? { id: s.id, cx: (s.bounds[0] + s.bounds[2]) / 2, cy: (s.bounds[1] + s.bounds[3]) / 2 } : undefined;
  },
  async sceneRecord(key, comp = 'main') { return recordsOf(compId(comp)).find((r) => r.key === key); },
  /** Every text a person can read on a composition (all when none): text nodes, drawn texts, part labels and titles. */
  async texts(comp) {
    const c = comp ? compId(comp) : null;
    if (comp && !c) return [];
    const nodes = await iron.find({ ...(c ? { in: c } : {}), type: 'text', leaves: ['text.content'] });
    const drawn = recordsOf(c).filter((r) => r.kind === 'text').map((r) => r.content ?? r.text ?? '');
    const parts = !comp || comp === 'main' ? idx.placed.flatMap((p) => [p.inputs?.label, p.inputs?.title]).filter((v) => typeof v === 'string') : [];
    return [...nodes.map((n) => n.leaves?.['text.content']?.resolved), ...drawn, ...parts].map((v) => String(v ?? '')).filter(Boolean);
  },
  /** Placed instances of a user component with a C_uF input (the decap bank, whatever it is now called). */
  async bankInstances() {
    const ents = await iron.find({ type: 'entity', leaves: ['args.C_uF', 'args.count'] });
    const useName = new Map(idx.placed.filter((p) => p.entity).map((p) => [p.entity, p.name]));
    return ents.filter((e) => e.leaves?.['args.C_uF'] !== undefined).map((e) => ({
      id: e.id, name: [e.name, useName.get(e.id)].filter(Boolean).join(' / '),
      C_uF: Number(e.leaves['args.C_uF'].resolved), count: Number(e.leaves?.['args.count']?.resolved),
    }));
  },
  /** VDD_CORE's worst-case |Z| in mΩ, from whichever main model computes it. */
  worst() {
    for (const m of models.filter((m) => m.composition === main)) {
      const d = m.data ?? {};
      const k = Object.keys(d).find((k) => /zmax|worst/i.test(k) && typeof d[k] === 'number');
      if (k) return d[k];
    }
    return undefined;
  },
  /** The engine's layout report for main, as the agent's commits see it (BL-16): overlapping texts, clipped texts, past the 1600×1000 view. Reads only. */
  async layout() {
    const r = await window.__iron.command({ op: 'spatial_query', query_json: JSON.stringify({ in: main, report: [1600, 1000] }) });
    return { overlaps: r?.overlapCount ?? 0, clipped: r?.clippedCount ?? 0, past: r?.pastEdge ?? [], examples: (r?.overlappingTexts ?? []).slice(0, 3).map((o) => o.texts) };
  },
};
await H.items();
`;

/** One page script running `checks` (page checks only) and returning results and readings. */
export function checksJs(checks: Check[], memo: Record<string, unknown>): string {
  const page = checks.filter((c): c is Extract<Check, { how: "page" }> => c.how === "page");
  const fns = page.map((c) => `  ${JSON.stringify(c.id)}: async () => { ${c.js} },`).join("\n");
  return `const memo = ${JSON.stringify(memo)};
${CHECK_LIB}
const fns = {
${fns}
};
const results = {};
for (const [id, fn] of Object.entries(fns)) {
  try { results[id] = await fn(); } catch (e) { results[id] = { pass: false, detail: 'check failed: ' + (e?.message ?? e) }; }
}
return { results, readings: { worst: H.worst() } };`;
}

/** An `answer` check against the agent's final reply. */
export function judgeAnswer(c: Extract<Check, { how: "answer" }>, reply: string): CheckResult {
  const miss = c.all.filter((src) => !new RegExp(src, "i").test(reply));
  return { pass: miss.length === 0, detail: miss.length ? `missing /${miss.join("/, /")}/` : `all ${c.all.length} found` };
}
