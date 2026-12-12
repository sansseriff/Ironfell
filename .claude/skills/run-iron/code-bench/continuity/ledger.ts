/**
 * The preservation ledger: everything the agent must keep, with who made it and from
 * which turn. The author's content comes from the seed (seed.ts), the person's from each
 * scripted edit (human-edits.ts). After every turn the harness probes the live page for
 * each active entry (`probeJs`, one `__iron.code.run`) and judges it here (`judge`, pure,
 * so the tests can drive it with made-up observations).
 *
 * Entries are semantic where they can be (where a cap is drawn, not which overrides record
 * holds it), so an agent that refactors the floorplan into a new model still passes if
 * the person's drag still shows, and fails if the person's deleted item comes back.
 *
 * An entry is active from the end of turn `since` until the end of the turn before
 * `until`: a later prompt that asks for that thing to change releases it.
 */

export type Owner = "author" | "prior-human" | "human";

type Base = { id: string; owner: Owner; since: number; until?: number; about: string };
export type Entry = Base & (
  /** A node's leaf still holds value (a title's text, a moved panel's x). */
  | { kind: "leaf"; node: string; leaf: string; value: unknown; tol?: number }
  /** A text node with exactly this content is on the named composition. */
  | { kind: "textOn"; composition: string; value: string }
  /** A param with this name holds value. */
  | { kind: "paramNamed"; name: string; value: number; tol?: number }
  /** A slider (native or placed std:slider) whose name or label matches `match` holds value. */
  | { kind: "slider"; match: string; value: number; tol?: number }
  /** A placed part's input still holds value (a person's restyle). */
  | { kind: "input"; node: string; input: string; value: unknown; tol?: number }
  /** At least `min` placed instances of the user component named `name`. */
  | { kind: "instancesOf"; name: string; min: number }
  /** The scene item keyed `key` on `composition` (default main) is drawn centred at x (± tol). */
  | { kind: "drawnAt"; key: string; x: number; tol?: number; composition?: string }
  /** No scene item keyed `key` is drawn on `composition` (default main). */
  | { kind: "notDrawn"; key: string; composition?: string }
  /** Some code model's source contains `text` (a person's hand edit to code). */
  | { kind: "sourceContains"; text: string }
);

/** What the probe saw for one entry: `missing` when its target is gone. */
export type Observation = { missing?: string; value?: unknown; values?: unknown[] };
export type Verdict = { id: string; owner: Owner; about: string; pass: boolean; detail: string };

export const active = (e: Entry, turn: number) => e.since <= turn && (e.until === undefined || turn < e.until);

/** Absolute tolerance; values from a slider or a typed number match to 1e-6. */
const near = (a: unknown, b: unknown, tol = 1e-6) => {
  const x = Number(a), y = Number(b);
  return Number.isFinite(x) && Number.isFinite(y) && Math.abs(x - y) <= tol;
};
const same = (a: unknown, b: unknown, tol?: number) =>
  typeof b === "number" ? near(a, b, tol ?? 1e-6) : JSON.stringify(a) === JSON.stringify(b) || String(a ?? "").trim() === String(b ?? "").trim();
/** A colour leaf reads back as linear [r, g, b, a] in 0..1: shown as hex. */
const hex = (v: unknown) => Array.isArray(v) && v.length === 4 && v.every((x) => typeof x === "number" && x >= 0 && x <= 1)
  ? "#" + v.slice(0, 3).map((x) => Math.round(x * 255).toString(16).padStart(2, "0")).join("") + (v[3] < 1 ? ` @${v[3]}` : "")
  : null;
const show = (v: unknown) => hex(v) ?? (typeof v === "string" ? JSON.stringify(v.length > 60 ? v.slice(0, 57) + "…" : v) : JSON.stringify(v));

export function judge(e: Entry, o: Observation | undefined): Verdict {
  const out = (pass: boolean, detail: string): Verdict => ({ id: e.id, owner: e.owner, about: e.about, pass, detail });
  if (!o) return out(false, "not probed");
  if (o.missing) return out(false, o.missing);
  switch (e.kind) {
    case "leaf":
    case "input":
    case "paramNamed":
    case "slider":
      return out(same(o.value, e.value, e.tol), `now ${show(o.value)}, kept ${show(e.value)}`);
    case "drawnAt":
      return out(near(o.value, e.x, e.tol ?? 2), `drawn at x ${show(o.value)}, kept ${e.x}`);
    case "textOn":
      return out((o.values ?? []).some((v) => same(v, e.value)), `${(o.values ?? []).length} texts on ${e.composition}`);
    case "instancesOf":
      return out(Number(o.value) >= e.min, `${o.value} placed, at least ${e.min}`);
    case "notDrawn":
      return out(Number(o.value) === 0, Number(o.value) ? `drawn ${o.value}×` : "not drawn");
    case "sourceContains":
      return out(Number(o.value) > 0, Number(o.value) ? `in ${o.value} model(s)` : "in no model's source");
  }
}

/**
 * Page-side script (for `__iron.code.run`) that observes every entry and returns
 * `{ [entryId]: Observation }`. It reads only, never commits.
 */
export function probeJs(entries: Entry[]): string {
  return String.raw`
const entries = ${JSON.stringify(entries)};
const idx = await iron.index();
const comp = (name) => idx.compositions.find((c) => c.name === name)?.id ?? null;
let items = null;
const sceneItems = async () => (items ??= await iron.sceneItems());
let sources = null;
const allSources = async () => {
  if (sources) return sources;
  sources = [];
  for (const m of idx.codeModels) sources.push(String((await iron.get(m.id).catch(() => null))?.source ?? ''));
  return sources;
};
const leafOf = async (id, leaf) => {
  const n = await iron.get(id).catch(() => null);
  if (!n) return { missing: id + ' is gone' };
  const l = n.leaves?.[leaf];
  return l ? { value: l.resolved } : { missing: id + ' has no ' + leaf };
};
const obs = {};
for (const e of entries) {
  try {
    switch (e.kind) {
      case 'leaf': obs[e.id] = await leafOf(e.node, e.leaf); break;
      case 'input': {
        const p = idx.placed.find((x) => x.id === e.node);
        obs[e.id] = p ? { value: p.inputs?.[e.input] } : { missing: e.node + ' is gone' };
        break;
      }
      case 'paramNamed': {
        const p = idx.params.find((x) => x.name === e.name);
        obs[e.id] = p ? { value: p.value } : { missing: 'no param ' + e.name };
        break;
      }
      case 'slider': {
        const re = new RegExp(e.match, 'i');
        const placed = new Map(idx.placed.map((p) => [p.id, p]));
        const s = idx.sliders.find((x) => re.test(x.name + ' ' + (placed.get(x.id)?.inputs?.label ?? '')));
        obs[e.id] = s ? { value: s.value } : { missing: 'no slider like /' + e.match + '/' };
        break;
      }
      case 'textOn': {
        const c = comp(e.composition);
        if (!c) { obs[e.id] = { missing: 'no composition ' + e.composition }; break; }
        const texts = await iron.find({ in: c, type: 'text', leaves: ['text.content'] });
        obs[e.id] = { values: texts.map((t) => t.leaves?.['text.content']?.resolved) };
        break;
      }
      case 'instancesOf': {
        const defs = (await iron.find({ type: 'definition' })).filter((d) => d.name === e.name);
        if (!defs.length) { obs[e.id] = { missing: 'no component ' + e.name }; break; }
        const ids = new Set(defs.map((d) => d.id));
        const ents = await iron.find({ type: 'entity', leaves: ['instance.def'] });
        obs[e.id] = { value: ents.filter((n) => ids.has(String(n.leaves?.['instance.def']?.resolved ?? n.leaves?.['instance.def']?.authored ?? ''))).length };
        break;
      }
      case 'drawnAt':
      case 'notDrawn': {
        const c = comp(e.composition ?? 'main');
        const hits = (await sceneItems()).filter((s) => s.key === e.key && (!c || s.composition === c));
        if (e.kind === 'notDrawn') { obs[e.id] = { value: hits.length }; break; }
        obs[e.id] = hits.length ? { value: (hits[0].bounds[0] + hits[0].bounds[2]) / 2 } : { missing: e.key + ' is not drawn' };
        break;
      }
      case 'sourceContains':
        obs[e.id] = { value: (await allSources()).filter((s) => s.includes(e.text)).length };
        break;
    }
  } catch (err) {
    obs[e.id] = { missing: 'probe failed: ' + (err?.message ?? err) };
  }
}
return obs;
`;
}
