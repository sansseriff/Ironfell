/**
 * The agent's TypeScript surface in code mode (plans/specs/code-model-experiment.md
 * §2.5; bitter-lesson plan 1, `BL-10`): `index`, `run` (a script against the
 * `iron` SDK), `capture` and `humanDelta` over one document, transport-agnostic.
 * The MCP server (.claude/skills/run-iron/code-bench/mcp-server.ts) and any
 * in-app loop call these; nothing here knows how the model is reached.
 *
 * Reads are scoped RPCs that answer plain DTOs (`doc_tree`, `doc_find`,
 * `spatial_query`, `doc_changes`, `settled`; `iron_document::agent_api`),
 * wrapped here in local objects. Every write is one `tx.commit()`: typed
 * intents (`tx_apply`) planned by Rust's edit planner, one transaction, one
 * undo step. Nothing here saves the whole document or writes markup.
 */
import type { ModelImage } from './images';
import type { DocumentCommand } from '../runtime/protocol.generated';

export interface CodeHost {
  /** A document RPC by name, answering JSON. */
  call(fn: string, args: unknown[]): Promise<any>;
  /** Read `command` now and again whenever what it reads changes; returns stop. */
  subscribe(command: DocumentCommand, value: (result: any) => void): () => void;
  picture(source: string): Promise<ModelImage & { node?: string }>;
  selection(): string[];
  undo(): void;
}

// ---- What the engine answers ----------------------------------------------------

type Leaf = { authored: unknown; resolved: unknown };
interface NodeDto {
  id: string; type: string; name?: string; parent: string | null; page?: string;
  children?: string[]; childCount: number; derivedCount: number;
  leaves?: Record<string, Leaf>; bounds?: Box | null;
}
interface TreeAnswer { version: number; nodes: NodeDto[]; truncated: boolean; total: number }
type Box = [number, number, number, number];
type LeafFilter = boolean | string[];
interface ReadOptions { depth?: number; includeDerived?: boolean; includeBounds?: boolean; leaves?: LeafFilter; authoredOnly?: boolean; limit?: number }

/** A node a read returned: plain data, with its loaded neighbours at hand. */
export class TreeNode {
  constructor(private readonly dto: NodeDto, private readonly all: Map<string, TreeNode>) {}
  get id() { return this.dto.id; }
  get type() { return this.dto.type; }
  get name() { return this.dto.name ?? ''; }
  get page() { return this.dto.page ?? null; }
  get childCount() { return this.dto.childCount; }
  get derivedCount() { return this.dto.derivedCount; }
  /** Bounds in its composition's px, when the read asked for them. */
  get bounds() { return this.dto.bounds ?? null; }
  /** Leaves written away from their default: `{ authored, resolved }`; authored is `{ bind }` for a formula. */
  get leaves() { return this.dto.leaves ?? {}; }
  /** A leaf's current value. */
  value(leaf: string) { return this.dto.leaves?.[leaf]?.resolved; }
  get parent(): TreeNode | null { return (this.dto.parent && this.all.get(this.dto.parent)) || null; }
  /** Its children, when the read went into them (else [] while `childCount` says how many). */
  get children(): TreeNode[] { return (this.dto.children ?? []).flatMap((c) => this.all.get(c) ?? []); }
  findAll(pred: (n: TreeNode) => boolean): TreeNode[] {
    const out: TreeNode[] = [];
    const walk = (n: TreeNode) => { for (const c of n.children) { if (pred(c)) out.push(c); walk(c); } };
    walk(this);
    return out;
  }
  find(pred: (n: TreeNode) => boolean) { return this.findAll(pred)[0] ?? null; }
  /** One line per node, indented: what to show a model instead of JSON. */
  outline(): string {
    const lines: string[] = [];
    const walk = (n: TreeNode, depth: number) => {
      lines.push('  '.repeat(depth) + n.line());
      for (const c of n.children) walk(c, depth + 1);
    };
    if (this.dto.type === 'document') for (const c of this.children) walk(c, 0);
    else walk(this, 0);
    return lines.join('\n');
  }
  private line(): string {
    const short = (v: unknown) => { const s = typeof v === 'string' ? v : JSON.stringify(v); return s.length > 60 ? `${s.slice(0, 57)}...` : s; };
    const leaves = Object.entries(this.leaves).map(([k, l]) => {
      const bind = l.authored && typeof l.authored === 'object' && 'bind' in (l.authored as object) ? (l.authored as { bind: string }).bind : null;
      return bind ? `${k}=${short(l.resolved)} (= ${short(bind)})` : `${k}=${short(l.resolved)}`;
    });
    const unread = this.dto.children ? 0 : this.dto.childCount;
    return [this.id, this.type, this.name && JSON.stringify(this.name), ...leaves,
      unread ? `[${unread} children]` : '', this.derivedCount ? `[+${this.derivedCount} derived]` : '',
      this.bounds ? `bounds=${this.bounds.map((v) => Math.round(v)).join(',')}` : ''].filter(Boolean).join(' ');
  }
}

/** A read's nodes, linked: the scope (or the document) at the top. */
export type Tree = TreeNode & { truncated: boolean; total: number; nodes: TreeNode[] };
function linked(a: TreeAnswer, root?: string): Tree {
  const all = new Map<string, TreeNode>();
  for (const d of a.nodes) all.set(d.id, new TreeNode(d, all));
  const tops = a.nodes.filter((d) => !d.parent || !all.has(d.parent)).map((d) => d.id);
  const top = (root && all.get(root)) || new TreeNode({ id: '', type: 'document', parent: null, children: tops, childCount: tops.length, derivedCount: 0 }, all);
  return Object.assign(top, { truncated: a.truncated, total: a.total, nodes: [...all.values()] }) as Tree;
}

/** A node a transaction makes: `$alias` until committed, then its `#id`. */
export class Ref {
  id?: string;
  constructor(readonly alias: string, readonly type: string, readonly dims?: '2d' | '3d') {}
  toString() { return this.id ?? this.alias; }
  toJSON() { return this.toString(); }
}
type NodeRef = Ref | string;
type Intent = Record<string, unknown>;
/** A formula, for a prop. */
const bind = (formula: string) => ({ bind: formula });

const SHAPES = new Set(['path', 'rect', 'ellipse', 'text']);
/** A scene group repeats `get(#model, 'scene', list())`: its model, from the binding the SDK wrote. */
const sceneModel = (n: NodeDto) => {
  const each = n.leaves?.['repeat.each']?.authored as { bind?: string } | undefined;
  return each?.bind ? /^get\((#[^,.]+)(?:\.query\.value)?, 'scene'/.exec(each.bind)?.[1] ?? null : null;
};

export function makeCodeTools(host: CodeHost) {
  let baseline: number | null = null;
  let logs: string[] = [];

  const json = (q: object) => JSON.stringify(q);
  const failed = (r: any) => r && typeof r === 'object' && !Array.isArray(r) && r.ok === false;
  async function rpc<T>(fn: string, args: unknown[]): Promise<T> {
    const r = await host.call(fn, args);
    if (failed(r)) throw new Error(r.error ?? JSON.stringify(r.errors));
    return r as T;
  }
  const version = async (): Promise<number> => (await host.call('version', [])).version;
  const readTree = (q: object) => rpc<TreeAnswer>('doc_tree', [json(q)]);
  const readFind = (q: object) => rpc<TreeAnswer>('doc_find', [json(q)]);
  const leaves = async (ids: string[], leaf: string): Promise<Record<string, any>> => (ids.length ? host.call('leaf_json', [ids, leaf]) : {});
  const status = async (models: string[]) => (models.length ? (await rpc<{ done: boolean; models: any[] }>('settled', [models])).models : []);

  /** A subtree: `scope` (or the whole document) to `depth`, at most `limit` nodes (500). */
  async function tree(scope?: string, o: ReadOptions = {}): Promise<Tree> {
    return linked(await readTree({ scope, ...o }), scope);
  }
  /** Nodes matching every filter, searched in Rust. */
  async function find(q: { in?: string; type?: string; name?: string; def?: string } & ReadOptions = {}): Promise<TreeNode[]> {
    return linked(await readFind(q)).nodes;
  }
  /** What drives a node and what it drives (bindings, producers, relations), and why each leaf has its value. */
  const connections = (id: string) => host.call('connections', [id]);
  const drivenBy = async (id: string) => (await connections(id))?.driven_by ?? [];
  const drives = async (id: string) => (await connections(id))?.drives ?? [];
  /** The figures that show an entity (or the entity a figure shows, and its other figures). */
  const figures = (id: string) => host.call('counterparts', [id]);
  /** 2D spatial reads in a composition's px, current as of the last commit. */
  const inRect = (comp: string, rect: Box): Promise<{ id: string; bounds: Box }[]> => rpc('spatial_query', [json({ in: comp, rect })]);
  const atPoint = (comp: string, point: [number, number]): Promise<{ id: string; bounds: Box }[]> => rpc('spatial_query', [json({ in: comp, point })]);
  const near = (comp: string, point: [number, number], radius: number): Promise<{ id: string; bounds: Box }[]> => rpc('spatial_query', [json({ in: comp, point, radius })]);
  const bounds = (ids: string[]): Promise<Record<string, Box | null>> => rpc('spatial_query', [json({ ids })]);

  /** Every code model's scene group: model id -> group id. */
  async function sceneGroups(): Promise<Map<string, string>> {
    const groups = await readFind({ type: 'group', leaves: ['repeat.each'], authoredOnly: true });
    return new Map(groups.nodes.flatMap((g) => { const m = sceneModel(g); return m ? [[m, g.id] as [string, string]] : []; }));
  }
  /** Each code model's inputs: name -> node id, from its `query.input` binding. */
  function inputsOf(n: NodeDto): Record<string, string> {
    const b = (n.leaves?.['query.input']?.authored as { bind?: string } | undefined)?.bind ?? '';
    const out: Record<string, string> = {};
    for (const m of b.matchAll(/(\w+): (?:get\()?(#[\w/~]+)/g)) out[m[1]] = m[2];
    return out;
  }
  const isOverrides = (v: unknown) => v === '{}' || (v !== null && typeof v === 'object' && !Array.isArray(v));

  async function index() {
    const [comps, lets, sliders, models, clocks, groups] = await Promise.all([
      readFind({ type: 'composition', leaves: ['composition.dims'] }), readFind({ type: 'let', leaves: ['let.value'] }),
      readFind({ type: 'slider', leaves: ['slider.value', 'slider.min', 'slider.max'] }), readFind({ type: 'code_model', leaves: ['query.input', 'query.source'] }),
      readFind({ type: 'accumulate', leaves: ['accumulate.value'] }), sceneGroups(),
    ]);
    const scene = new Set(groups.values());
    const known = new Set(['let', 'slider', 'code_model', 'accumulate', 'library', 'model', 'palette', 'narrative']);
    const st = new Map((await status(models.nodes.map((m) => m.id))).map((s) => [s.id, s]));
    const dims = (c: NodeDto) => (c.leaves?.['composition.dims']?.resolved as '2d' | '3d') ?? '2d';
    // Each composition's own children, one level: what else is on the page.
    const pages = await Promise.all(comps.nodes.map((c) => readTree({ scope: c.id, depth: 1 })));
    const other = pages.flatMap((p) => p.nodes.slice(1)).filter((n) => !known.has(n.type) && !scene.has(n.id))
      .map((n) => ({ id: n.id, type: n.type, name: n.name, parent: n.parent, ...(n.childCount ? { children: n.childCount } : {}) }));
    const value = (n: NodeDto, l: string) => n.leaves?.[l]?.resolved;
    return {
      version: comps.version,
      compositions: comps.nodes.map((c) => ({ id: c.id, name: c.name ?? '', dims: dims(c), children: c.childCount - pages.find((p) => p.nodes[0]?.id === c.id)!.nodes.filter((n) => scene.has(n.id)).length })),
      clocks: clocks.nodes.map((n) => ({ id: n.id, name: n.name ?? '', seconds: value(n, 'accumulate.value') })),
      params: lets.nodes.filter((n) => !isOverrides(value(n, 'let.value'))).map((n) => ({ id: n.id, name: n.name ?? '', composition: n.page ?? null, value: value(n, 'let.value') })),
      sliders: sliders.nodes.map((n) => ({ id: n.id, name: n.name ?? '', composition: n.page ?? null, value: value(n, 'slider.value'), min: value(n, 'slider.min'), max: value(n, 'slider.max') })),
      overrides: lets.nodes.filter((n) => isOverrides(value(n, 'let.value'))).map((n) => ({ id: n.id, name: n.name ?? '', composition: n.page ?? null, entries: value(n, 'let.value') === '{}' ? {} : value(n, 'let.value') })),
      codeModels: models.nodes.map((m) => {
        const s = st.get(m.id) ?? {};
        return { id: m.id, name: m.name ?? '', composition: m.page ?? null, inputs: inputsOf(m), status: s.status, ...(s.error ? { error: s.error } : {}), dataKeys: s.dataKeys ?? [], sceneItems: s.sceneItems ?? 0, sourceLines: String(value(m, 'query.source') ?? '').split('\n').length };
      }),
      otherNodes: other.slice(0, 60), otherNodesTotal: other.length, selection: host.selection(),
    };
  }

  async function get(id: string) {
    if (/\/~/.test(id)) {
      // A code model's scene item: '#scene/~key'.
      const hit = (await sceneItems()).find((s) => s.id === id);
      if (hit) return hit;
    }
    const a = await readTree({ scope: id, depth: 1, leaves: ['-query.value'] }).catch(() => null);
    const n = a?.nodes[0];
    if (!n) throw new Error(`no node ${id}`);
    const out: Record<string, unknown> = { id, type: n.type, name: n.name ?? '', parent: n.parent, composition: n.page ?? null, children: n.children ?? [], leaves: n.leaves ?? {} };
    if (n.type === 'code_model') {
      const [v, [s]] = await Promise.all([leaves([id], 'query.value'), status([id])]);
      const l = { ...(n.leaves ?? {}) };
      Object.assign(out, { source: l['query.source']?.resolved, inputs: inputsOf(n), status: s?.status, ...(s?.error ? { error: s.error } : {}), data: v[id]?.data, sceneItems: s?.sceneItems ?? 0, warnings: s?.warnings });
      for (const k of Object.keys(l)) if (k.startsWith('query.')) delete l[k];
      out.leaves = l;
    }
    if (n.type === 'let') out.value = n.leaves?.['let.value']?.resolved;
    if (n.type === 'slider') out.value = n.leaves?.['slider.value']?.resolved;
    return out;
  }

  type SceneItemInfo = { id: string; model: string; composition: string | null; key: string; kind: string; name?: string; meta?: unknown; bounds: Box; drag: boolean };
  /** Scene items of every code model (or one), with their bounds in composition px. */
  async function sceneItems(model?: string): Promise<SceneItemInfo[]> {
    const [groups, models] = await Promise.all([sceneGroups(), model ? readTree({ scope: model, depth: 0 }) : readFind({ type: 'code_model' })]);
    const ms = models.nodes.filter((m) => m.type === 'code_model');
    const values = await leaves(ms.map((m) => m.id), 'query.value');
    return ms.flatMap((m) => {
      const group = groups.get(m.id);
      return ((values[m.id]?.scene ?? []) as any[]).map((s) => ({
        id: group ? `${group}/~${s.id}` : s.id, model: m.id, composition: m.page ?? null, key: s.key, kind: s.kind,
        ...(s.name ? { name: s.name } : {}), ...(s.meta ? { meta: s.meta } : {}), bounds: s.bb, drag: !!s.drag,
      }));
    });
  }

  /** Nodes (searched in Rust) and code models' scene items (`type: 'scene'`) matching every filter. */
  async function query(q: { in?: string; type?: string; name?: string; hasMeta?: Record<string, unknown>; key?: string } = {}) {
    const items = !q.type || q.type === 'scene';
    const groups = [...(await sceneGroups()).values()];
    const nodes = q.hasMeta || q.key || q.type === 'scene' ? [] : (await readFind({ in: q.in, type: q.type, name: q.name })).nodes
      .filter((n) => !groups.some((g) => n.id === g || n.parent === g))
      .map((n) => ({ id: n.id, type: n.type, name: n.name ?? '', parent: n.parent }));
    const metaMatch = (m: any) => !q.hasMeta || (m && Object.entries(q.hasMeta).every(([k, v]) => v === undefined || m[k] === v));
    const scene = items ? (await sceneItems()).filter((s) => (!q.in || s.model === q.in || s.composition === q.in) && (!q.name || (s.name ?? s.key).includes(q.name)) && metaMatch(s.meta) && (!q.key || s.key === q.key || s.id === q.key))
      .map((s) => ({ ...s, type: 'scene' as const })) : [];
    return [...nodes, ...scene];
  }

  // ---- What the person did ---------------------------------------------------

  const overlap = (a: Box, b: Box) => {
    const w = Math.min(a[2], b[2]) - Math.max(a[0], b[0]), h = Math.min(a[3], b[3]) - Math.max(a[1], b[1]);
    if (w <= 0 || h <= 0) return 0;
    const area = (r: Box) => Math.max(1e-6, (r[2] - r[0]) * (r[3] - r[1]));
    // How much of b (an item) a (a mark) covers; an item far larger than the mark is not what it marks.
    return area(b) > 4 * area(a) ? 0 : (w * h) / area(b);
  };

  /** What changed since `mark()` (the harness marks after each agent turn), from the log. */
  async function humanDelta() {
    const since = baseline ?? await version();
    const c = await rpc<{ since: number; version: number; gap: boolean; leaves: any[]; created: any[]; deleted: any[] }>('doc_changes', [since]);
    const values = c.leaves.filter((l) => l.leaf === 'let.value' || l.leaf === 'slider.value');
    const paramChanges = values.filter((l) => !isOverrides(l.before) && !isOverrides(l.after)).map((l) => ({ id: l.id, name: l.name ?? '', before: l.before, after: l.after }));
    const overrideChanges = values.filter((l) => isOverrides(l.before) || isOverrides(l.after)).map((l) => {
      const b = (isOverrides(l.before) && l.before !== '{}' ? l.before : {}) as Record<string, unknown>;
      const a = (isOverrides(l.after) && l.after !== '{}' ? l.after : {}) as Record<string, unknown>;
      const entries: Record<string, { before: unknown; after: unknown }> = {};
      for (const k of new Set([...Object.keys(a), ...Object.keys(b)])) if (JSON.stringify(a[k]) !== JSON.stringify(b[k])) entries[k] = { before: b[k] ?? null, after: a[k] ?? null };
      return { id: l.id, name: l.name ?? '', entries };
    });
    const groups = new Set((await sceneGroups()).values());
    const marks = c.created.filter((m) => SHAPES.has(m.type) && !groups.has(m.parent));
    const annotations = [];
    if (marks.length) {
      const [box, items] = await Promise.all([bounds(marks.map((m) => m.id)), sceneItems()]);
      const byId = new Map(items.map((s) => [s.id, s]));
      const detail = new Map((await Promise.all(marks.map((m) => readTree({ scope: m.id, depth: 0, leaves: ['stroke.color', 'fill.color', 'text.content'] })))).map((t) => [t.nodes[0].id, t.nodes[0]]));
      for (const m of marks) {
        const b = box[m.id] ?? null;
        // What lies under it (Rust's spatial index), as scene items: a hit inside an item is that item.
        const hits = b && m.page ? await inRect(m.page, b) : [];
        const under = [...new Set(hits.map((h) => /^(.*?\/~[^/]+)/.exec(h.id)?.[1]).filter((i): i is string => !!i && byId.has(i)))].map((i) => byId.get(i)!);
        const covers = b ? under.map((s) => ({ s, k: overlap(b, s.bounds) })).filter(({ k }) => k > 0.25)
          .map(({ s, k }) => ({ id: s.id, model: s.model, key: s.key, kind: s.kind, meta: s.meta, overlap: Math.round(k * 100) / 100 })) : [];
        const d = detail.get(m.id);
        annotations.push({ id: m.id, type: m.type, composition: m.page ?? null, bounds: b, stroke: d?.leaves?.['stroke.color']?.resolved, fill: d?.leaves?.['fill.color']?.resolved, content: d?.leaves?.['text.content']?.resolved, covers });
      }
    }
    return { sinceVersion: c.since, version: c.version, ...(c.gap ? { gap: true } : {}), paramChanges, overrideChanges, annotations, deleted: c.deleted, selection: host.selection() };
  }

  /** The person's changes are measured from here (the harness calls this after each agent turn). */
  async function mark() {
    baseline = await version();
    return baseline;
  }

  // ---- Writing ---------------------------------------------------------------

  class Tx {
    private intents: Intent[] = [];
    /** Which call wrote each intent, for errors. */
    private calls: string[] = [];
    private refs: Ref[] = [];
    private models: NodeRef[] = [];
    private n = 0;
    private call = '';
    constructor(private types: Map<string, { type: string; dims: '2d' | '3d' }>) {}
    private ref(type: string, dims?: '2d' | '3d') { const r = new Ref(`$n${++this.n}`, type, dims); this.refs.push(r); return r; }
    private push(...intents: Intent[]) { for (const i of intents) { this.intents.push(i); this.calls.push(this.call); } }
    private begin(call: string) { this.call = call; }
    private id(r: NodeRef) {
      const s = r.toString();
      if (!/^[#$]/.test(s)) throw new Error(`"${s}" is not a node: pass a Ref from this transaction or an id like "#12"`);
      return s;
    }
    private typeOf(r: NodeRef) { return r instanceof Ref ? r.type : this.types.get(r)?.type; }
    private dimsOf(parent: NodeRef): '2d' | '3d' { return parent instanceof Ref ? parent.dims ?? '2d' : this.types.get(parent)?.dims ?? '2d'; }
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
      return bind(`record(${parts.join(', ')})`);
    }
    private create(parent: NodeRef | null, type: string, r: Ref | null, props: Record<string, unknown>, children?: Intent[]) {
      this.push({ op: 'create', type, ...(parent ? { in: this.id(parent) } : {}), ...(r ? { id: r.alias } : {}), props, ...(children ? { children } : {}) });
    }

    createComposition(name: string, dims: '2d' | '3d' = '2d') {
      this.begin(`createComposition ${JSON.stringify(name)}`);
      const r = this.ref('composition', dims);
      this.create(null, 'composition', r, { name, dims });
      return r;
    }
    createParam(parent: NodeRef, name: string, value: number | string | boolean) {
      this.begin(`createParam ${JSON.stringify(name)}`);
      const r = this.ref('let');
      this.create(parent, 'let', r, { name, value });
      return r;
    }
    createOverrides(parent: NodeRef, name = 'overrides') {
      this.begin(`createOverrides ${JSON.stringify(name)}`);
      const r = this.ref('let');
      this.create(parent, 'let', r, { name, value: '{}' });
      return r;
    }
    /** A clock: seconds since it was made, advancing while its `playing` param is true (toggle it with a button). */
    createClock(parent: NodeRef, o: { name: string; playing?: boolean }) {
      this.begin(`createClock ${JSON.stringify(o.name)}`);
      const r = this.ref('accumulate') as Ref & { playing?: Ref };
      const p = this.ref('let');
      this.create(parent, 'let', p, { name: `${o.name} playing`, value: o.playing ?? true });
      this.create(parent, 'accumulate', r, { name: o.name, initial: 0, next: bind(`${p.alias} ? ${r.alias}.accumulate.value + ${r.alias}.accumulate.dt : ${r.alias}.accumulate.value`) });
      r.playing = p;
      return r;
    }
    createSlider(parent: NodeRef, o: { name: string; label?: string; x: number; y: number; w?: number; min: number; max: number; value: number; step?: number; digits?: number; unit?: string }) {
      this.begin(`createSlider ${JSON.stringify(o.name)}`);
      const r = this.ref('slider');
      const w = o.w ?? 200;
      // The track is centred in a 20 px box at x, y; its label above, its value to the right.
      this.create(parent, 'text', null, { name: `${o.name} label`, x: o.x, y: o.y - 18, content: o.label ?? o.name, 'font.size': 13, 'fill.color': '#333333' });
      this.create(parent, 'slider', r, { name: o.name, x: o.x, y: o.y, 'size.w': w, 'size.h': 20, min: o.min, max: o.max, value: o.value, step: o.step ?? (o.max - o.min) / 100 });
      this.create(parent, 'text', null, { name: `${o.name} value`, x: o.x + w + 12, y: o.y + 1, content: bind(`fmt(${r.alias}.slider.value, '', ${o.digits ?? 2}) + '${(o.unit ?? '').replace(/'/g, '')}'`), 'font.size': 13, 'fill.color': '#333333', 'font.tabular': true });
      return r;
    }
    createButton(parent: NodeRef, o: { label: string; x: number; y: number; w?: number; h?: number; onClick: { reset: NodeRef } | { set: [NodeRef, number | string | boolean] } | { toggle: NodeRef } | { step: [NodeRef, number] } }) {
      this.begin(`createButton ${JSON.stringify(o.label)}`);
      const r = this.ref('group');
      const w = o.w ?? Math.max(80, o.label.length * 8 + 24), h = o.h ?? 30;
      const c = o.onClick as any;
      const write = c.reset ? { 'write.target': this.id(c.reset), 'write.to': '{}' }
        : c.set ? { 'write.target': this.id(c.set[0]), 'write.prop': this.typeOf(c.set[0]) === 'slider' ? 'slider.value' : 'let.value', 'write.to': c.set[1] }
          : c.toggle ? { 'write.target': this.id(c.toggle), 'write.verb': 'toggle' }
            : c.step ? { 'write.target': this.id(c.step[0]), 'write.verb': 'step', 'write.by': c.step[1] } : null;
      if (!write) throw new Error('onClick is { reset: overrides } | { set: [param, value] } | { toggle: param } | { step: [param, by] }');
      this.create(parent, 'group', r, { name: o.label, x: o.x, y: o.y }, [
        { type: 'rect', props: { name: 'button', x: 0, y: 0, w, h, 'corners.tl': 6, 'corners.tr': 6, 'corners.br': 6, 'corners.bl': 6, 'fill.color': '#f1f3f5', 'stroke.color': '#adb5bd', 'stroke.width': 1 } },
        { type: 'text', props: { name: 'button label', x: 12, y: (h - 18) / 2, content: o.label, 'font.size': 14, 'fill.color': '#212529' } },
        { type: 'on', props: { name: o.label, event: 'click', ...write } },
      ]);
      return r;
    }
    /** A code model: `source` defines run(inputs, ui) returning { data, scene }; its scene is drawn in `parent`'s composition. */
    createCodeModel(parent: NodeRef, o: { name: string; inputs?: Record<string, NodeRef>; source: string }) {
      this.begin(`createCodeModel ${JSON.stringify(o.name)}`);
      const m = this.ref('code_model');
      const s = this.ref('group');
      this.create(parent, 'code_model', m, { name: o.name, model: 'code:js', debounce: 0, source: o.source, initial: bind('record(scene: list())'), input: this.inputs(o.inputs ?? {}) });
      const item = `${s.alias}.repeat.item`;
      const f = (field: string) => bind(`${item}.${field}`);
      const template: Intent[] = this.dimsOf(parent) === '3d'
        ? [{ type: 'mesh', props: { name: 'solid', asset: f('shape'), 'transform3d.pos': f('p3'), 'transform3d.rot': f('r3'), 'transform3d.scale': f('s3'), 'fill.color': f('fill') } }]
        : [
          ...['shape', 'decoration'].map((nm) => ({ type: 'path', props: {
            name: nm, d: bind(nm === 'shape' ? `${item}.inert ? '' : ${item}.d` : `${item}.inert ? ${item}.d : ''`), x: f('x'), y: f('y'),
            'fill.color': f('fill'), 'stroke.color': f('stroke'), 'stroke.width': f('sw'), 'stroke.dash': f('dash'), opacity: f('op'),
            ...(nm === 'decoration' ? { 'affords.style': 'select: inert' } : {}),
          } })),
          { type: 'text', props: { name: 'label', x: f('tx'), y: f('ty'), content: f('text'), 'font.size': f('size'), 'font.weight': f('weight'), 'fill.color': f('tcolor'), 'affords.style': 'select: inert' } },
        ];
      // Presses go through the group to the item under them.
      this.create(parent, 'group', s, { name: `${o.name} scene`, 'repeat.each': bind(`get(${m.alias}, 'scene', list())`), 'repeat.max': 5000, 'affords.style': 'select: through' }, template);
      this.models.push(m);
      return m;
    }
    setCodeModel(id: NodeRef, o: { source?: string; inputs?: Record<string, NodeRef> }) {
      this.begin(`setCodeModel ${id}`);
      this.push({ op: 'set', id: this.id(id), props: { source: o.source, ...(o.inputs ? { input: this.inputs(o.inputs) } : {}) } });
      this.models.push(id);
    }
    setParam(id: NodeRef, value: number | string | boolean) {
      this.begin(`setParam ${id}`);
      this.push({ op: 'set', id: this.id(id), props: { [this.typeOf(id) === 'slider' ? 'slider.value' : 'let.value']: value } });
    }
    /** Replace an overrides record's entries (`{}` clears it). */
    setOverrides(id: NodeRef, entries: Record<string, Record<string, number>>) {
      this.begin(`setOverrides ${id}`);
      const keys = Object.keys(entries);
      if (keys.some((k) => !/^[A-Za-z_]\w*$/.test(k))) throw new Error('override keys must be identifiers to be set from a script; drag-written keys are kept as they are');
      const value = keys.length ? bind(`record(${keys.map((k) => `${k}: record(${Object.entries(entries[k]).map(([f, v]) => `${f}: ${Number(v)}`).join(', ')})`).join(', ')})`) : '{}';
      this.push({ op: 'set', id: this.id(id), props: { value } });
    }
    createNode(parent: NodeRef, type: string, props: Record<string, unknown> = {}) {
      this.begin(`createNode ${type}`);
      const r = this.ref(type, type === 'composition' ? ((props.dims as '2d' | '3d') ?? '2d') : undefined);
      this.create(parent, type, r, formulas(props));
      return r;
    }
    set(id: NodeRef, props: Record<string, unknown>) { this.begin(`set ${id}`); this.push({ op: 'set', id: this.id(id), props: formulas(props) }); }
    delete(id: NodeRef) { this.begin(`delete ${id}`); this.push({ op: 'delete', id: this.id(id) }); }
    reparent(id: NodeRef, parent: NodeRef) { this.begin(`reparent ${id}`); this.push({ op: 'reparent', id: this.id(id), in: this.id(parent) }); }
    /** Show a 3D composition inside a 2D one, at x, y, w × h. */
    embed(parent: NodeRef, source: NodeRef, o: { x: number; y: number; w: number; h: number; name?: string }) {
      this.begin('embed');
      const r = this.ref('embed');
      this.create(parent, 'embed', r, { name: o.name ?? 'view', source: this.id(source), x: o.x, y: o.y, w: o.w, h: o.h });
      return r;
    }

    async commit(label = 'agent script') {
      if (!this.intents.length) return { ok: true, version: await version(), ids: {} };
      const r = await host.call('tx_apply', [json({ label, intents: this.intents })]);
      if (!r.ok) {
        const say = (m: string) => m.replace(/\$n(\d+)/g, 'the node made by call #$1');
        const errors = (r.errors ?? [{ message: r.error ?? 'rejected' }]).map((e: { op?: number | null; message: string }) =>
          say(e.op === null || e.op === undefined ? e.message : `${this.calls[e.op] ?? `intent ${e.op}`}: ${e.message}`));
        return { ok: false, errors: [...new Set(errors)], version: r.version };
      }
      const ids: Record<string, string> = {};
      for (const ref of this.refs) { ref.id = r.aliases?.[ref.alias]; if (ref.id) ids[ref.alias] = ref.id; }
      this.intents = [];
      this.calls = [];
      const models = await settle(this.models.map((m) => m.toString()).filter((m) => m.startsWith('#')));
      return { ok: true, version: r.version, codeModels: models };
    }
  }
  /** `{ formula }` props (the raw escape hatch) as the intent's `{ bind }`. */
  const formulas = (props: Record<string, unknown>) => Object.fromEntries(Object.entries(props).map(([k, v]) =>
    [k, v instanceof Ref ? v.toString() : v && typeof v === 'object' && 'formula' in (v as object) ? bind((v as { formula: string }).formula) : v]));

  /** Wait until code models have answered their newest input (`settled`, asked
   *  again as their leaves change), then say how each stands. */
  async function settle(models: string[], timeoutMs = 10_000) {
    if (!models.length) return [];
    const result = await new Promise<{ done: boolean; models: any[] }>((resolve) => {
      let last: { done: boolean; models: any[] } | null = null;
      let stop: (() => void) | null = null;
      const finish = (r: { done: boolean; models: any[] } | null) => {
        clearTimeout(timer);
        stop?.();
        if (r) resolve(r); else rpc<{ done: boolean; models: any[] }>('settled', [models]).then(resolve);
      };
      const timer = setTimeout(() => finish(last), timeoutMs);
      stop = host.subscribe({ op: 'settled', nodes: models }, (r) => { last = r; if (r?.done) finish(r); });
    });
    return result.models;
  }

  /** The node types the transaction's calls check against: the document's compositions and value nodes. */
  async function types() {
    const out = new Map<string, { type: string; dims: '2d' | '3d' }>();
    const [comps, nodes] = await Promise.all([
      readFind({ type: 'composition', leaves: ['composition.dims'] }),
      Promise.all(['let', 'slider', 'code_model', 'accumulate'].map((type) => readFind({ type }))),
    ]);
    const dims = new Map(comps.nodes.map((c) => [c.id, (c.leaves?.['composition.dims']?.resolved as '2d' | '3d') ?? '2d']));
    for (const c of comps.nodes) out.set(c.id, { type: 'composition', dims: dims.get(c.id)! });
    for (const n of nodes.flatMap((a) => a.nodes)) out.set(n.id, { type: n.type, dims: (n.page && dims.get(n.page)) || '2d' });
    return out;
  }

  const iron = {
    index, get, query, humanDelta,
    tree, find, connections, drives, drivenBy, figures, inRect, atPoint, near, bounds,
    /** The scene items of the code models, with bounds (composition px). */
    sceneItems,
    async tx() { return new Tx(await types()); },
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
    const comps = (await readFind({ type: 'composition', leaves: ['composition.dims'] })).nodes;
    const comp = comps.find((c) => c.id === source || c.name === source);
    const is3d = comp?.leaves?.['composition.dims']?.resolved === '3d';
    const shows3d = !!comp && (await readFind({ in: comp.id, type: 'embed', limit: 1 })).total > 0;
    const image = is3d ? null : await host.picture(source);
    return { image, is3d, shows3d };
  }

  return { index, run, capture, humanDelta, mark, get, query, sceneItems, tree, find };
}
