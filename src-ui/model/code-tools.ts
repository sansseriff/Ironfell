/**
 * The agent's TypeScript surface in code mode (plans/specs/code-model-experiment.md
 * §2.5): four tools — `index`, `run` (a script against the `iron` SDK),
 * `capture` and `humanDelta` — over one document, transport-agnostic. The
 * MCP server (.claude/skills/run-iron/code-bench/mcp-server.ts) and any
 * in-app loop call these; nothing here knows how the model is reached.
 *
 * Every write is one `tx.commit()`: one Iron transaction, one undo step.
 * The SDK writes Iron's edit markup underneath (`<edit>`); the agent never
 * sees it, nor the formula language, except through the raw escape hatches
 * (`tx.createNode`, `tx.set` with `{ formula }`).
 */
import type { ModelImage } from './images';

export interface CodeHost {
  edit(xml: string, label?: string): Promise<{ ok: boolean; version?: number; aliases?: Record<string, string>; failure?: string; errors?: string[] }>;
  call(fn: string, args: unknown[]): Promise<any>;
  save(): Promise<string>;
  view(q: object): Promise<string>;
  picture(source: string): Promise<ModelImage & { node?: string }>;
  selection(): string[];
  undo(): void;
}

type Raw = { order: string; parent: string | null; ty: string };
type Saved = { version: number; nodes: Record<string, Raw>; facets: Record<string, Record<string, Record<string, unknown>>> };

/** A node a transaction makes: `$alias` until committed, then its `#id`. */
export class Ref {
  id?: string;
  constructor(readonly alias: string, readonly type: string, readonly dims?: '2d' | '3d') {}
  toString() { return this.id ?? this.alias; }
  toJSON() { return this.toString(); }
}
type NodeRef = Ref | string;

const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/\n/g, '&#10;').replace(/\t/g, '&#9;');
const SCENE_CONTEXT = 'iron:scene';

/** A leaf value as markup writes it: a number, text, a bool, `{ formula }` for a binding. */
function attr(v: unknown): string {
  if (v instanceof Ref) return v.toString();
  if (v && typeof v === 'object' && 'formula' in (v as object)) return `{= ${(v as { formula: string }).formula}}`;
  if (Array.isArray(v)) return v.join(',');
  return String(v);
}

/** Make markup attributes of props: camelCase stays as written (`fill.color`, `x`, `font.size`). */
function attrs(props: Record<string, unknown>): string {
  return Object.entries(props).filter(([, v]) => v !== undefined && v !== null).map(([k, v]) => ` ${k}="${esc(attr(v))}"`).join('');
}

export function makeCodeTools(host: CodeHost) {
  let saved: Saved | null = null;
  let savedAt = -1;
  let baseline: Snapshot | null = null;
  let logs: string[] = [];

  async function version(): Promise<number> {
    return (await host.call('version', [])).version;
  }
  async function doc(): Promise<Saved> {
    const v = await version();
    if (!saved || savedAt !== v) {
      saved = JSON.parse(await host.save()) as Saved;
      savedAt = v;
    }
    return saved;
  }
  const facet = (d: Saved, kind: string, id: string) => d.facets[kind]?.[id] as Record<string, any> | undefined;
  const nameOf = (d: Saved, id: string) => (facet(d, 'name', id)?.text as string | undefined) ?? '';
  const children = (d: Saved, id: string) => Object.entries(d.nodes).filter(([, n]) => n.parent === id).sort((a, b) => (a[1].order < b[1].order ? -1 : 1)).map(([k]) => k);
  const compositionOf = (d: Saved, id: string): string | null => {
    for (let n: string | null = id; n; n = d.nodes[n]?.parent ?? null) if (d.nodes[n]?.ty === 'composition') return n;
    return null;
  };
  const dimsOf = (d: Saved, comp: string | null) => (comp ? ((facet(d, 'composition', comp)?.dims as any)?.enum ?? facet(d, 'composition', comp)?.dims ?? '2d') : '2d') as '2d' | '3d';
  const leaves = async (ids: string[], leaf: string): Promise<Record<string, any>> => (ids.length ? host.call('leaf_json', [ids, leaf]) : {});

  /** Scene groups (made by createCodeModel) and their template nodes: the SDK's own structure. */
  function internals(d: Saved): Set<string> {
    const out = new Set<string>();
    for (const [id, n] of Object.entries(d.nodes)) {
      if (n.ty === 'group' && facet(d, 'context', id)?.name === SCENE_CONTEXT) {
        out.add(id);
        for (const c of children(d, id)) out.add(c);
      }
      if (n.ty === 'context' && nameOf(d, id) === SCENE_CONTEXT) out.add(id);
    }
    return out;
  }
  /** Each code model's inputs: name -> node id, from its `query.input` binding. */
  function inputsOf(d: Saved, id: string): Record<string, string> {
    const bind = (facet(d, 'query', id)?.input as any)?.bind as string | undefined;
    const out: Record<string, string> = {};
    for (const m of (bind ?? '').matchAll(/(\w+): (?:get\()?(#[\w/~]+)/g)) out[m[1]] = m[2];
    return out;
  }
  const isOverrides = (v: unknown) => v === '{}' || (v !== null && typeof v === 'object' && !Array.isArray(v));

  async function index() {
    const d = await doc();
    const hidden = internals(d);
    const ids = Object.keys(d.nodes);
    const of = (ty: string) => ids.filter((i) => d.nodes[i].ty === ty);
    const lets = of('let'), sliders = of('slider'), models = of('code_model'), clocks = of('accumulate');
    const [letV, sliderV, modelV, status, error] = await Promise.all([
      leaves(lets, 'let.value'), leaves(sliders, 'slider.value'), leaves(models, 'query.value'), leaves(models, 'query.status'), leaves(models, 'query.error'),
    ]);
    const compositions = of('composition').map((id) => ({ id, name: nameOf(d, id), dims: dimsOf(d, id), children: children(d, id).filter((c) => !hidden.has(c)).length }));
    const params = lets.filter((id) => !isOverrides(letV[id])).map((id) => ({ id, name: nameOf(d, id), composition: compositionOf(d, id), value: letV[id] }));
    const overrides = lets.filter((id) => isOverrides(letV[id])).map((id) => ({ id, name: nameOf(d, id), composition: compositionOf(d, id), entries: letV[id] === '{}' ? {} : letV[id] }));
    const sliderInfo = sliders.map((id) => { const s = facet(d, 'slider', id) ?? {}; return { id, name: nameOf(d, id), composition: compositionOf(d, id), value: sliderV[id], min: s.min, max: s.max }; });
    const codeModels = models.map((id) => {
      const v = modelV[id] ?? {};
      const src = String((facet(d, 'query', id)?.source as string) ?? '');
      return {
        id, name: nameOf(d, id), composition: compositionOf(d, id), inputs: inputsOf(d, id), status: status[id], error: error[id] || undefined,
        dataKeys: v && typeof v === 'object' && v.data && typeof v.data === 'object' ? Object.keys(v.data) : [],
        sceneItems: Array.isArray(v?.scene) ? v.scene.length : 0, sourceLines: src.split('\n').length,
      };
    });
    const known = new Set([...lets, ...sliders, ...models, ...clocks, ...of('composition'), ...hidden]);
    const other = ids.filter((id) => !known.has(id) && compositionOf(d, id) && d.nodes[id].parent && !hidden.has(d.nodes[id].parent!))
      .filter((id) => !['library', 'model', 'palette', 'narrative'].includes(d.nodes[id].ty))
      .map((id) => ({ id, type: d.nodes[id].ty, name: nameOf(d, id) || undefined, parent: d.nodes[id].parent }));
    const clockV = await leaves(clocks, 'accumulate.value');
    const clockInfo = clocks.map((id) => ({ id, name: nameOf(d, id), seconds: clockV[id] }));
    return { version: d.version, compositions, clocks: clockInfo, params, sliders: sliderInfo, overrides, codeModels, otherNodes: other.slice(0, 60), otherNodesTotal: other.length, selection: host.selection() };
  }

  async function get(id: string) {
    const d = await doc();
    const n = d.nodes[id];
    if (!n) {
      // A code model's scene item: '#scene/~key'.
      const hit = (await query({ key: id })).find((s) => s.id === id);
      if (hit) return hit;
      throw new Error(`no node ${id}`);
    }
    const facets: Record<string, unknown> = {};
    for (const [kind, by] of Object.entries(d.facets)) if (by[id]) facets[kind] = by[id];
    const out: Record<string, unknown> = { id, type: n.ty, name: nameOf(d, id), parent: n.parent, children: children(d, id), facets };
    if (n.ty === 'code_model') {
      const [v, st, er] = await Promise.all([leaves([id], 'query.value'), leaves([id], 'query.status'), leaves([id], 'query.error')]);
      Object.assign(out, { source: (facet(d, 'query', id) as any)?.source, inputs: inputsOf(d, id), status: st[id], error: er[id] || undefined, data: v[id]?.data, sceneItems: v[id]?.scene?.length ?? 0, warnings: v[id]?.warnings });
      delete (out.facets as any).query;
    }
    if (n.ty === 'let') out.value = (await leaves([id], 'let.value'))[id];
    if (n.ty === 'slider') out.value = (await leaves([id], 'slider.value'))[id];
    return out;
  }

  /** Scene items of every code model (or one), with their bounds in composition px. */
  async function sceneItems(model?: string) {
    const d = await doc();
    const models = model ? [model] : Object.keys(d.nodes).filter((i) => d.nodes[i].ty === 'code_model');
    const values = await leaves(models, 'query.value');
    const groups = Object.entries(d.nodes).filter(([id, nd]) => nd.ty === 'group' && facet(d, 'context', id)?.name === SCENE_CONTEXT);
    const out: { id: string; model: string; composition: string | null; key: string; kind: string; name?: string; meta?: unknown; bounds: [number, number, number, number]; drag: boolean }[] = [];
    for (const m of models) {
      const group = groups.find(([gid]) => ((facet(d, 'repeat', gid)?.each as any)?.bind ?? '').includes(`${m}.query.value`))?.[0];
      for (const s of (values[m]?.scene ?? []) as any[]) {
        out.push({ id: group ? `${group}/~${s.id}` : s.id, model: m, composition: compositionOf(d, m), key: s.key, kind: s.kind, ...(s.name ? { name: s.name } : {}), ...(s.meta ? { meta: s.meta } : {}), bounds: s.bb, drag: !!s.drag });
      }
    }
    return out;
  }

  async function query(q: { in?: string; type?: string; name?: string; hasMeta?: Record<string, unknown>; key?: string } = {}) {
    const d = await doc();
    const hidden = internals(d);
    const under = (id: string, root: string) => { for (let n: string | null = id; n; n = d.nodes[n]?.parent ?? null) if (n === root) return true; return false; };
    const nodes = Object.entries(d.nodes)
      .filter(([id]) => !hidden.has(id))
      .filter(([id, n]) => (!q.type || n.ty === q.type) && (!q.in || under(id, q.in)) && (!q.name || nameOf(d, id).includes(q.name)) && !q.hasMeta && !q.key)
      .map(([id, n]) => ({ id, type: n.ty, name: nameOf(d, id), parent: n.parent }));
    const metaMatch = (m: any) => !q.hasMeta || (m && Object.entries(q.hasMeta).every(([k, v]) => v === undefined || m[k] === v));
    const items = (!q.type || q.type === 'scene') ? (await sceneItems(q.in && d.nodes[q.in]?.ty === 'code_model' ? q.in : undefined))
      .filter((s) => (!q.in || s.model === q.in || (s.composition === q.in)) && (!q.name || (s.name ?? s.key).includes(q.name)) && metaMatch(s.meta) && (!q.key || s.key === q.key || s.id === q.key))
      .map((s) => ({ ...s, type: 'scene' as const })) : [];
    return [...nodes, ...items];
  }

  // ---- What the person did ---------------------------------------------------

  type Snapshot = { version: number; nodes: Record<string, Raw>; values: Record<string, unknown>; scene: Awaited<ReturnType<typeof sceneItems>> };
  async function snapshot(): Promise<Snapshot> {
    const d = await doc();
    const ids = Object.keys(d.nodes);
    const lets = ids.filter((i) => d.nodes[i].ty === 'let'), sliders = ids.filter((i) => d.nodes[i].ty === 'slider');
    const [a, b] = await Promise.all([leaves(lets, 'let.value'), leaves(sliders, 'slider.value')]);
    return { version: d.version, nodes: { ...d.nodes }, values: { ...a, ...b }, scene: await sceneItems() };
  }
  /** Bounds of a drawn node, in its composition's px, from the view. */
  async function boundsOf(id: string): Promise<[number, number, number, number] | null> {
    const v = await host.view({ fidelity: 'full', scope: id, omit_defaults: false });
    const head = v.slice(v.indexOf(`id="${id}"`));
    const at = (k: string) => { const m = new RegExp(`\\s${k}="([^"]*)"`).exec(head.slice(0, head.indexOf('>'))); return m ? m[1] : undefined; };
    const x = +(at('x') ?? 0), y = +(at('y') ?? 0);
    const b = at('bounds');
    if (b) { const [l, t, r, bt] = b.split(/\s+/).map(Number); return [x + l, y + t, x + r, y + bt]; }
    // A pen path: its points, relative to it.
    const pts = [...head.matchAll(/<point [^>]*?\sx="([^"]*)" y="([^"]*)"/g)].map((m) => [x + +m[1], y + +m[2]]);
    if (pts.length) return [Math.min(...pts.map((p) => p[0])), Math.min(...pts.map((p) => p[1])), Math.max(...pts.map((p) => p[0])), Math.max(...pts.map((p) => p[1]))];
    if (at('w') !== undefined) return [x, y, x + +at('w')!, y + +(at('h') ?? 0)];
    if (at('rx') !== undefined) return [x - +at('rx')!, y - +(at('ry') ?? at('rx'))!, x + +at('rx')!, y + +(at('ry') ?? at('rx'))!];
    return null;
  }
  const overlap = (a: number[], b: number[]) => {
    const w = Math.min(a[2], b[2]) - Math.max(a[0], b[0]), h = Math.min(a[3], b[3]) - Math.max(a[1], b[1]);
    if (w <= 0 || h <= 0) return 0;
    const area = (r: number[]) => Math.max(1e-6, (r[2] - r[0]) * (r[3] - r[1]));
    // How much of b (an item) a (a mark) covers; an item far larger than the mark is not what it marks.
    return area(b) > 4 * area(a) ? 0 : (w * h) / area(b);
  };

  async function humanDelta() {
    const now = await snapshot();
    const was = baseline ?? now;
    const d = await doc();
    const hidden = internals(d);
    const changed: { id: string; name: string; before: unknown; after: unknown }[] = [];
    const overrides: { id: string; name: string; entries: Record<string, { before: unknown; after: unknown }> }[] = [];
    for (const [id, v] of Object.entries(now.values)) {
      const before = was.values[id];
      if (JSON.stringify(before) === JSON.stringify(v)) continue;
      if (isOverrides(v) || isOverrides(before)) {
        const b = (before === '{}' || !isOverrides(before) ? {} : before) as Record<string, unknown>;
        const a = (v === '{}' || !isOverrides(v) ? {} : v) as Record<string, unknown>;
        const entries: Record<string, { before: unknown; after: unknown }> = {};
        for (const k of new Set([...Object.keys(a), ...Object.keys(b)])) if (JSON.stringify(a[k]) !== JSON.stringify(b[k])) entries[k] = { before: b[k] ?? null, after: a[k] ?? null };
        overrides.push({ id, name: nameOf(d, id), entries });
      } else changed.push({ id, name: nameOf(d, id), before, after: v });
    }
    const made = Object.keys(now.nodes).filter((id) => !was.nodes[id] && !hidden.has(id));
    const shapes = new Set(['path', 'rect', 'ellipse', 'text']);
    const annotations = [];
    for (const id of made.filter((i) => shapes.has(now.nodes[i].ty))) {
      const bounds = await boundsOf(id);
      const comp = compositionOf(d, id);
      const fill = facet(d, 'fill', id)?.color, stroke = facet(d, 'stroke', id)?.color;
      const hits = bounds ? now.scene.filter((s) => s.composition === comp && s.bounds && overlap(bounds, s.bounds) > 0.25).map((s) => ({ id: s.id, model: s.model, key: s.key, kind: s.kind, meta: s.meta, overlap: Math.round(overlap(bounds!, s.bounds) * 100) / 100 })) : [];
      annotations.push({ id, type: now.nodes[id].ty, composition: comp, bounds, stroke, fill, content: facet(d, 'text', id)?.content, covers: hits });
    }
    const deleted = Object.keys(was.nodes).filter((id) => !now.nodes[id]).map((id) => ({ id, type: was.nodes[id].ty }));
    return { sinceVersion: was.version, version: now.version, paramChanges: changed, overrideChanges: overrides, annotations, deleted, selection: host.selection() };
  }

  /** The person's changes are measured from here (the harness calls this after each agent turn). */
  async function mark() {
    baseline = await snapshot();
    return baseline.version;
  }

  // ---- Writing ---------------------------------------------------------------

  class Tx {
    private parts: string[] = [];
    private refs: Ref[] = [];
    private models: NodeRef[] = [];
    private n = 0;
    private scene = false;
    constructor(private d: Saved) {}
    private ref(type: string, dims?: '2d' | '3d') { const r = new Ref(`$n${++this.n}`, type, dims); this.refs.push(r); return r; }
    private id(r: NodeRef) {
      const s = r.toString();
      if (!/^[#$]/.test(s)) throw new Error(`"${s}" is not a node: pass a Ref from this transaction or an id like "#12"`);
      return s;
    }
    private typeOf(r: NodeRef) { return r instanceof Ref ? r.type : this.d.nodes[r]?.ty; }
    private dimsOf(parent: NodeRef): '2d' | '3d' {
      if (parent instanceof Ref) return parent.dims ?? '2d';
      return dimsOf(this.d, compositionOf(this.d, parent));
    }
    /** The leaf an input reads, by what the node is. */
    private input(r: NodeRef) {
      const ty = this.typeOf(r);
      const s = this.id(r);
      switch (ty) {
        case 'let': return `${s}${s.startsWith('$') ? '' : '.let.value'}`;
        case 'slider': return `${s}.slider.value`;
        case 'code_model': return `get(${s}${s.startsWith('$') ? '' : '.query.value'}, 'data', 0)`;
        case 'accumulate': return `${s}.accumulate.value`;
        default: throw new Error(`input ${s} is a ${ty ?? 'missing node'}; inputs are params, overrides, sliders, clocks or other code models`);
      }
    }
    private inputs(inputs: Record<string, NodeRef>) {
      const parts = Object.entries(inputs).map(([k, r]) => {
        if (!/^[A-Za-z_]\w*$/.test(k)) throw new Error(`input name "${k}" must be an identifier`);
        return `${k}: ${this.input(r)}`;
      });
      return `{= record(${parts.join(', ')})}`;
    }

    createComposition(name: string, dims: '2d' | '3d' = '2d') {
      const r = this.ref('composition', dims);
      this.parts.push(`<composition id="${r.alias}"${attrs({ name, dims })}/>`);
      return r;
    }
    createParam(parent: NodeRef, name: string, value: number | string | boolean) {
      const r = this.ref('let');
      this.parts.push(`<let in="${this.id(parent)}" id="${r.alias}"${attrs({ name, value })}/>`);
      return r;
    }
    createOverrides(parent: NodeRef, name = 'overrides') {
      const r = this.ref('let');
      this.parts.push(`<let in="${this.id(parent)}" id="${r.alias}"${attrs({ name, value: '{}' })}/>`);
      return r;
    }
    /** A clock: seconds since it was made, advancing while its `playing` param is true (toggle it with a button). */
    createClock(parent: NodeRef, o: { name: string; playing?: boolean }) {
      const r = this.ref('accumulate') as Ref & { playing?: Ref };
      const p = this.ref('let');
      this.parts.push(`<let in="${this.id(parent)}" id="${p.alias}"${attrs({ name: `${o.name} playing`, value: o.playing ?? true })}/>`);
      this.parts.push(`<accumulate in="${this.id(parent)}" id="${r.alias}"${attrs({ name: o.name, initial: 0, next: { formula: `${p.alias} ? ${r.alias}.accumulate.value + ${r.alias}.accumulate.dt : ${r.alias}.accumulate.value` } })}/>`);
      r.playing = p;
      return r;
    }
    createSlider(parent: NodeRef, o: { name: string; label?: string; x: number; y: number; w?: number; min: number; max: number; value: number; step?: number; digits?: number; unit?: string }) {
      const r = this.ref('slider');
      const w = o.w ?? 200;
      const label = o.label ?? o.name;
      // The track is centred in a 20 px box at x, y; its label above, its value to the right.
      this.parts.push(`<text in="${this.id(parent)}"${attrs({ name: `${o.name} label`, x: o.x, y: o.y - 18, content: label, 'font.size': 13, 'fill.color': '#333333' })}/>`);
      this.parts.push(`<slider in="${this.id(parent)}" id="${r.alias}"${attrs({ name: o.name, x: o.x, y: o.y, 'size.w': w, 'size.h': 20, min: o.min, max: o.max, value: o.value, step: o.step ?? (o.max - o.min) / 100 })}/>`);
      this.parts.push(`<text in="${this.id(parent)}"${attrs({ name: `${o.name} value`, x: o.x + w + 12, y: o.y + 1, content: { formula: `fmt(${r.alias}.slider.value, '', ${o.digits ?? 2}) + '${(o.unit ? o.unit : '').replace(/'/g, '')}'` }, 'font.size': 13, 'fill.color': '#333333', 'font.tabular': true })}/>`);
      return r;
    }
    createButton(parent: NodeRef, o: { label: string; x: number; y: number; w?: number; h?: number; onClick: { reset: NodeRef } | { set: [NodeRef, number | string | boolean] } | { toggle: NodeRef } | { step: [NodeRef, number] } }) {
      const r = this.ref('group');
      const w = o.w ?? Math.max(80, o.label.length * 8 + 24), h = o.h ?? 30;
      const c = o.onClick as any;
      const write = c.reset ? { 'write.target': this.id(c.reset), 'write.to': '{}' }
        : c.set ? { 'write.target': this.id(c.set[0]), 'write.prop': this.typeOf(c.set[0]) === 'slider' ? 'slider.value' : 'let.value', 'write.to': c.set[1] }
          : c.toggle ? { 'write.target': this.id(c.toggle), 'write.verb': 'toggle' }
            : c.step ? { 'write.target': this.id(c.step[0]), 'write.verb': 'step', 'write.by': c.step[1] } : null;
      if (!write) throw new Error('onClick is { reset: overrides } | { set: [param, value] } | { toggle: param } | { step: [param, by] }');
      this.parts.push(`<group in="${this.id(parent)}" id="${r.alias}"${attrs({ name: o.label, x: o.x, y: o.y })}>` +
        `<rect${attrs({ name: 'button', x: 0, y: 0, w, h, 'corners.tl': 6, 'corners.tr': 6, 'corners.br': 6, 'corners.bl': 6, 'fill.color': '#f1f3f5', 'stroke.color': '#adb5bd', 'stroke.width': 1 })}/>` +
        `<text${attrs({ name: 'button label', x: 12, y: (h - 18) / 2, content: o.label, 'font.size': 14, 'fill.color': '#212529' })}/>` +
        `<on${attrs({ name: o.label, event: 'click', ...write })}/></group>`);
      return r;
    }
    /** A code model: `source` defines run(inputs, ui) returning { data, scene }; its scene is drawn in `parent`'s composition. */
    createCodeModel(parent: NodeRef, o: { name: string; inputs?: Record<string, NodeRef>; source: string }) {
      const m = this.ref('code_model');
      const s = this.ref('group');
      const p = this.id(parent);
      this.scene = true;
      this.parts.push(`<code_model in="${p}" id="${m.alias}"${attrs({ name: o.name, model: 'code:js', debounce: 0, source: o.source, initial: { formula: 'record(scene: list())' } })} input="${esc(this.inputs(o.inputs ?? {}))}"/>`);
      const item = `${s.alias}.repeat.item`;
      const template = this.dimsOf(parent) === '3d'
        ? `<mesh${attrs({ name: 'solid', asset: { formula: `${item}.shape` }, 'transform3d.pos': { formula: `${item}.p3` }, 'transform3d.rot': { formula: `${item}.r3` }, 'transform3d.scale': { formula: `${item}.s3` }, 'fill.color': { formula: `${item}.fill` } })}/>`
        : ['shape', 'decoration'].map((nm) => `<path${attrs({ name: nm, d: { formula: nm === 'shape' ? `${item}.inert ? '' : ${item}.d` : `${item}.inert ? ${item}.d : ''` }, x: { formula: `${item}.x` }, y: { formula: `${item}.y` }, 'fill.color': { formula: `${item}.fill` }, 'stroke.color': { formula: `${item}.stroke` }, 'stroke.width': { formula: `${item}.sw` }, 'stroke.dash': { formula: `${item}.dash` }, opacity: { formula: `${item}.op` }, ...(nm === 'decoration' ? { 'affords.style': 'select: inert' } : {}) })}/>`).join('') +
          `<text${attrs({ name: 'label', x: { formula: `${item}.tx` }, y: { formula: `${item}.ty` }, content: { formula: `${item}.text` }, 'font.size': { formula: `${item}.size` }, 'font.weight': { formula: `${item}.weight` }, 'fill.color': { formula: `${item}.tcolor` }, 'affords.style': 'select: inert' })}/>`;
      this.parts.push(`<group in="${p}" id="${s.alias}"${attrs({ name: `${o.name} scene`, 'repeat.each': { formula: `get(${m.alias}, 'scene', list())` }, 'repeat.max': 5000, 'context.name': SCENE_CONTEXT })}>${template}</group>`);
      this.models.push(m);
      return m;
    }
    setCodeModel(id: NodeRef, o: { source?: string; inputs?: Record<string, NodeRef> }) {
      this.parts.push(`<set id="${this.id(id)}"${attrs({ source: o.source })}${o.inputs ? ` input="${esc(this.inputs(o.inputs))}"` : ''}/>`);
      this.models.push(id);
    }
    setParam(id: NodeRef, value: number | string | boolean) {
      const prop = this.typeOf(id) === 'slider' ? 'slider.value' : 'let.value';
      this.parts.push(`<set id="${this.id(id)}"${attrs({ [prop]: value })}/>`);
    }
    /** Replace an overrides record's entries (`{}` clears it). */
    setOverrides(id: NodeRef, entries: Record<string, Record<string, number>>) {
      const keys = Object.keys(entries);
      const f = keys.length ? `record(${keys.map((k) => `${JSON.stringify(k).slice(1, -1).replace(/[^\w]/g, '_')}: record(${Object.entries(entries[k]).map(([f, v]) => `${f}: ${Number(v)}`).join(', ')})`).join(', ')})` : null;
      if (keys.some((k) => !/^[A-Za-z_]\w*$/.test(k))) throw new Error('override keys must be identifiers to be set from a script; drag-written keys are kept as they are');
      this.parts.push(`<set id="${this.id(id)}" value="${f ? esc(`{= ${f}}`) : '{}'}"/>`);
    }
    createNode(parent: NodeRef, type: string, props: Record<string, unknown> = {}) {
      const r = this.ref(type, type === 'composition' ? ((props.dims as '2d' | '3d') ?? '2d') : undefined);
      this.parts.push(`<${type} in="${this.id(parent)}" id="${r.alias}"${attrs(props)}/>`);
      return r;
    }
    set(id: NodeRef, props: Record<string, unknown>) { this.parts.push(`<set id="${this.id(id)}"${attrs(props)}/>`); }
    delete(id: NodeRef) { this.parts.push(`<delete id="${this.id(id)}"/>`); }
    reparent(id: NodeRef, parent: NodeRef) { this.parts.push(`<reparent id="${this.id(id)}" in="${this.id(parent)}"/>`); }
    /** Show a 3D composition inside a 2D one, at x, y, w × h. */
    embed(parent: NodeRef, source: NodeRef, o: { x: number; y: number; w: number; h: number; name?: string }) {
      const r = this.ref('embed');
      this.parts.push(`<embed in="${this.id(parent)}" id="${r.alias}"${attrs({ name: o.name ?? 'view', source: this.id(source), x: o.x, y: o.y, w: o.w, h: o.h })}/>`);
      return r;
    }

    async commit(label = 'agent script') {
      if (!this.parts.length) return { ok: true, version: await version(), ids: {} };
      const ctx = this.scene ? `<context name="${SCENE_CONTEXT}"><rule match="self" affords.select="through"/></context>` : '';
      const xml = `<edit>${ctx}${this.parts.join('')}</edit>`;
      const r = await host.edit(xml, label);
      if (!r.ok) {
        const errors = (r.errors ?? [r.failure ?? 'rejected']).map((e) => e.replace(/<[^>]+>/g, '').replace(/\$n(\d+)/g, 'the node made by call #$1'));
        return { ok: false, errors, version: r.version };
      }
      const ids: Record<string, string> = {};
      for (const ref of this.refs) { ref.id = r.aliases?.[ref.alias]; if (ref.id) ids[ref.alias] = ref.id; }
      this.parts = [];
      saved = null;
      const models = await settle(this.models.map((m) => m.toString()).filter((m) => m.startsWith('#')));
      return { ok: true, version: r.version, codeModels: models };
    }
  }

  /** Wait for code models to answer their newest input, then say how each stands. */
  async function settle(models: string[]) {
    if (!models.length) return [];
    let st: Record<string, string> = {};
    for (let i = 0; i < 60; i++) {
      await new Promise((r) => setTimeout(r, 50));
      st = await leaves(models, 'query.status');
      if (i > 1 && models.every((m) => st[m] !== 'pending' && st[m] !== 'idle')) break;
    }
    const [v, er] = await Promise.all([leaves(models, 'query.value'), leaves(models, 'query.error')]);
    return models.map((id) => ({ id, status: st[id], ...(er[id] ? { error: er[id] } : {}), sceneItems: v[id]?.scene?.length ?? 0, dataKeys: v[id]?.data && typeof v[id].data === 'object' ? Object.keys(v[id].data) : [], ...(v[id]?.warnings?.length ? { warnings: v[id].warnings } : {}) }));
  }

  const iron = {
    index, get, query, humanDelta,
    /** The scene items of the code models, with bounds (composition px). */
    sceneItems,
    async tx() { return new Tx(await doc()); },
    log: (...a: unknown[]) => { logs.push(a.map((x) => (typeof x === 'string' ? x : JSON.stringify(x, null, 1))).join(' ')); },
    undo: () => host.undo(),
  };

  /** Run an agent script: `iron` and `console` in scope, top-level await allowed. */
  async function run(script: string) {
    logs = [];
    const console = { log: iron.log, info: iron.log, warn: iron.log, error: iron.log };
    try {
      const AsyncFunction = Object.getPrototypeOf(async function () {}).constructor;
      const value = await new AsyncFunction('iron', 'console', script)(iron, console);
      return { ok: true, logs, returned: value === undefined ? undefined : JSON.parse(JSON.stringify(value)) };
    } catch (e) {
      return { ok: false, logs, error: e instanceof Error ? `${e.name}: ${e.message}` : String(e) };
    }
  }

  /** A content picture of a 2D composition, and whether it shows 3D (embeds of a
   *  3D composition draw blank in it: the caller adds a picture of the live view). */
  async function capture(source: string) {
    const d = await doc();
    const comp = Object.keys(d.nodes).find((id) => id === source || (d.nodes[id].ty === 'composition' && nameOf(d, id) === source));
    const is3d = !!comp && dimsOf(d, comp) === '3d';
    const shows3d = !!comp && Object.keys(d.nodes).some((id) => d.nodes[id].ty === 'embed' && compositionOf(d, id) === comp);
    const image = is3d ? null : await host.picture(source);
    return { image, is3d, shows3d };
  }

  return { index, run, capture, humanDelta, mark, get, query, sceneItems };
}
