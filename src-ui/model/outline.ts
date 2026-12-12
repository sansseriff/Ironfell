/**
 * `iron.view(id)`: a scoped, read-only declarative outline of the live
 * document, one tag a node, for an agent to read what exists now (not the
 * transactions that made it). Writes stay `tx.*`; nothing here parses back.
 *
 * Built only on the SDK's public reads (`code-tools.ts`: `tree`, `get`,
 * `sceneItems`), so it reads the scope it is given and stops at its bounds:
 * `depth` levels, `limit` nodes, at most `maxRefs` references resolved,
 * `maxModels` code models asked for status, `sceneLimit` items a scene.
 *
 * What it shows:
 * - **Identity:** every node's id (`#…`, derived parts `#use/part`, scene
 *   items `#group/~key`) right after its type, so any line can be patched by id.
 * - **Values:** leaves written away from their default, as their live value;
 *   a binding as `{formula ⇒ value}`.
 * - **Instances:** a placed component's definition (`of=`), its entity's set
 *   inputs (`args.*`), and its overrides as `<override>` children (a template
 *   part's leaf on the use, a child part's input on the entity).
 * - **Models:** a code model's inputs, source size, status and data keys; a
 *   scene group as `scene-of=#model` with its items instead of its template.
 * - **References:** every `#id` a binding or override reads that the outline
 *   does not already show, listed under it with its type, name and page.
 * - **What was left out:** unread children, derived parts and truncation are
 *   said in comments that name the read that would show them.
 */

type Leaf = { authored: unknown; resolved: unknown };

/** A node as `iron.tree` answers it (`TreeNode`). `def` and `entity` are read
 *  when the SDK exposes them. */
export interface OutlineNode {
  readonly id: string;
  readonly type: string;
  readonly name: string;
  readonly page: string | null;
  readonly childCount: number;
  readonly derivedCount: number;
  readonly bounds: readonly number[] | null;
  readonly leaves: Record<string, Leaf>;
  readonly children: OutlineNode[];
  readonly def?: string | null;
  readonly entity?: string | null;
}
export type OutlineTree = OutlineNode & { truncated: boolean; total: number; nodes: OutlineNode[]; version?: number };

export interface OutlineReadOptions {
  depth?: number; includeDerived?: boolean; includeBounds?: boolean; leaves?: boolean | string[]; limit?: number;
}
type SceneItem = { id: string; key: string; kind: string; name?: string; bounds: readonly number[]; drag: boolean };

/** The part of the `iron` SDK the outline reads. */
export interface OutlineReads {
  tree(scope?: string, o?: OutlineReadOptions): Promise<OutlineTree>;
  /** A node's details; for a code model its status, error and data. */
  get?(id: string): Promise<Record<string, unknown>>;
  /** A code model's scene items, ids `#group/~key`. */
  sceneItems?(model?: string): Promise<SceneItem[]>;
}

export interface OutlineOptions {
  /** Levels below the scope to read (default 3). */
  depth?: number;
  /** Most nodes to read (default 200). */
  limit?: number;
  /** Go into derived children: instance parts, repeat items (default false). */
  derived?: boolean;
  /** Each node's bounds in its composition's px (default false). */
  bounds?: boolean;
  /** Most references outside the outline to resolve (default 24; 0: none). */
  maxRefs?: number;
  /** Most code models to ask for status (default 8; 0: none). */
  maxModels?: number;
  /** Most items to list for a scene group (default 12; 0: count only). */
  sceneLimit?: number;
  /** Longest value shown before it is cut, in characters (default 80). */
  maxValue?: number;
}

export interface OutlineRef { id: string; type: string; name: string; page: string | null; from: string[] }
export interface Outline {
  text: string;
  /** The scope (null: the document's roots). */
  root: string | null;
  version: number | null;
  /** Nodes shown, and how many the read would have returned without `limit`. */
  shown: number;
  total: number;
  truncated: boolean;
  /** Ids read by bindings and overrides that the outline does not show. */
  refs: OutlineRef[];
  toString(): string;
}

const ID = /#[\w~]+(?:\/[\w~]+)*/g;
/** A scene group repeats `get(#model, 'scene', list())` (code-tools.ts `sceneModel`). */
const SCENE = /^get\((#[^,.]+)(?:\.query\.value)?, 'scene'/;

const isBind = (v: unknown): v is { bind: string } => !!v && typeof v === 'object' && typeof (v as { bind?: unknown }).bind === 'string';
const round = (x: number) => (Number.isInteger(x) ? x : Math.round(x * 1e4) / 1e4);
const hex = (c: number) => Math.round(Math.max(0, Math.min(1, c)) * 255).toString(16).padStart(2, '0');

/** A value as it reads in a tag: numbers rounded, colours as hex, long ones cut. */
export function formatValue(v: unknown, leaf = '', max = 80): string {
  const cut = (s: string) => (s.length > max ? `${s.slice(0, max - 1)}…(${s.length})` : s);
  const inner = (x: unknown, depth: number): string => {
    if (x === null || x === undefined) return 'null';
    if (typeof x === 'number') return Number.isFinite(x) ? String(round(x)) : 'NaN';
    if (typeof x === 'string') return JSON.stringify(x);
    if (typeof x !== 'object') return String(x);
    if (Array.isArray(x)) {
      if (/color$/.test(leaf) && (x.length === 3 || x.length === 4) && x.every((c) => typeof c === 'number' && c >= 0 && c <= 1)) {
        return `"#${x.slice(0, 3).map(hex).join('')}${x.length === 4 && x[3] < 0.999 ? hex(x[3]) : ''}"`;
      }
      if (depth > 1) return `[…${x.length}]`;
      const head = x.slice(0, 6).map((y) => inner(y, depth + 1));
      return `[${head.join(', ')}${x.length > 6 ? `, …+${x.length - 6}` : ''}]`;
    }
    const entries = Object.entries(x as Record<string, unknown>);
    if (depth > 1) return `{…${entries.length}}`;
    const head = entries.slice(0, 6).map(([k, y]) => `${/^[A-Za-z_]\w*$/.test(k) ? k : JSON.stringify(k)}: ${inner(y, depth + 1)}`);
    return `{${head.join(', ')}${entries.length > 6 ? `, …+${entries.length - 6}` : ''}}`;
  };
  return cut(inner(v, 0));
}

/** One leaf as an attribute: a constant's live value, a binding `{formula ⇒ value}`. */
function attr(key: string, l: Leaf, max: number): string {
  if (key === 'query.source') return `${key}=⟨${String(l.resolved ?? '').split('\n').length} lines⟩`;
  if (isBind(l.authored)) {
    const f = l.authored.bind.length > max * 2 ? `${l.authored.bind.slice(0, max * 2 - 1)}…` : l.authored.bind;
    return l.resolved === null || l.resolved === undefined ? `${key}={${f}}` : `${key}={${f} ⇒ ${formatValue(l.resolved, key, max)}}`;
  }
  return `${key}=${formatValue(l.resolved ?? l.authored, key, max)}`;
}

/** The node ids a formula reads. Hex colours that look like ids are dropped later, when they do not resolve. */
export function formulaRefs(formula: string): string[] {
  return [...new Set(formula.replace(/'(?:[^'\\]|\\.)*'/g, "''").match(ID) ?? [])];
}

/** Read `id`'s subtree (the document's roots when null) as an outline. */
export async function outline(iron: OutlineReads, id: string | null = null, options: OutlineOptions = {}): Promise<Outline> {
  const o = { depth: 3, limit: 200, derived: false, bounds: false, maxRefs: 24, maxModels: 8, sceneLimit: 12, maxValue: 80, ...options };
  const tree = await iron.tree(id ?? undefined, {
    depth: o.depth, limit: o.limit, includeDerived: o.derived, includeBounds: o.bounds, leaves: ['-query.value'],
  });
  const shown = new Set(tree.nodes.map((n) => n.id));

  // What else the tags need, all read at once and each bounded.
  const uses = tree.nodes.filter((n) => n.type === 'use' && n.entity && !shown.has(n.entity));
  const models = tree.nodes.filter((n) => n.type === 'code_model').slice(0, Math.max(0, o.maxModels));
  const sceneOf = new Map<string, string>();
  for (const n of tree.nodes) {
    const each = n.leaves['repeat.each']?.authored;
    const m = isBind(each) ? SCENE.exec(each.bind)?.[1] : undefined;
    if (m) sceneOf.set(n.id, m);
  }
  const [entities, status, scenes] = await Promise.all([
    Promise.all(uses.map((u) => iron.tree(u.entity!, { depth: 1, leaves: ['args', 'override.target', 'override.leaf', 'override.value'], limit: 64 }).catch(() => null))),
    Promise.all(models.map((m) => (iron.get ? iron.get(m.id).catch(() => null) : Promise.resolve(null)))),
    Promise.all([...new Set(sceneOf.values())].map(async (m) => [m, iron.sceneItems ? await iron.sceneItems(m).catch(() => null) : null] as const)),
  ]);
  const entityOf = new Map(uses.map((u, i) => [u.id, entities[i]]));
  const statusOf = new Map(models.map((m, i) => [m.id, status[i]]));
  const itemsOf = new Map(scenes);

  // References: what bindings and overrides read that the outline does not show.
  const from = new Map<string, Set<string>>();
  const note = (ref: string, by: string) => { if (!shown.has(ref)) (from.get(ref) ?? from.set(ref, new Set()).get(ref)!).add(by); };
  const scanLeaves = (owner: string, leaves: Record<string, Leaf>) => {
    for (const [k, l] of Object.entries(leaves)) {
      if (isBind(l.authored)) for (const r of formulaRefs(l.authored.bind)) note(r, owner);
      else if (k === 'override.target' && typeof l.resolved === 'string') note(l.resolved, owner);
    }
  };
  for (const n of tree.nodes) {
    scanLeaves(n.id, n.leaves);
    if (n.def?.startsWith('#')) note(n.def, n.id);
  }
  for (const e of entities) for (const n of e?.nodes ?? []) scanLeaves(n.id, n.leaves);
  for (const [group, m] of sceneOf) note(m, group);
  const wanted = [...from.keys()].slice(0, Math.max(0, o.maxRefs));
  const resolved = await Promise.all(wanted.map((r) => iron.tree(r, { depth: 0, limit: 1 }).then((t) => t.nodes[0] ?? null, () => null)));
  const refs: OutlineRef[] = resolved.flatMap((n, i) => (n ? [{ id: wanted[i], type: n.type, name: n.name, page: n.page, from: [...from.get(wanted[i])!] }] : []));
  const known = new Map<string, { type: string; name: string }>([...tree.nodes, ...refs].map((n) => [n.id, n]));
  const label = (ref: string) => { const k = known.get(ref); return k?.name ? `${ref}(${JSON.stringify(k.name)})` : ref; };

  // The tags.
  const lines: string[] = [];
  const pad = (d: number) => '  '.repeat(d);
  const overrideTag = (n: OutlineNode) => {
    const leaf = n.leaves['override.leaf']?.resolved;
    const target = n.leaves['override.target']?.resolved;
    const value = n.leaves['override.value'] ?? { authored: 0, resolved: 0 };
    return `<override ${n.id} part=${typeof target === 'string' ? label(target) : '?'} ${attr(String(leaf ?? '?'), value, o.maxValue)} />`;
  };
  const open = (n: OutlineNode): string => {
    const parts = [n.type, n.id];
    if (n.name) parts.push(`name=${JSON.stringify(n.name)}`);
    if (n.def) parts.push(`of=${n.def.startsWith('#') ? label(n.def) : JSON.stringify(n.def)}`);
    const scene = sceneOf.get(n.id);
    if (scene) parts.push(`scene-of=${label(scene)}`);
    for (const [k, l] of Object.entries(n.leaves)) if (!(scene && k === 'repeat.each')) parts.push(attr(k, l, o.maxValue));
    const ent = entityOf.get(n.id)?.nodes[0];
    if (n.entity) parts.push(`entity=${n.entity}`);
    if (ent) for (const [k, l] of Object.entries(ent.leaves)) parts.push(attr(k, l, o.maxValue));
    const s = statusOf.get(n.id);
    if (s) {
      if (s.status !== undefined) parts.push(`status=${JSON.stringify(s.status)}`);
      if (s.error) parts.push(`error=${formatValue(s.error, '', o.maxValue)}`);
      if (s.data && typeof s.data === 'object') parts.push(`data-keys=${formatValue(Object.keys(s.data), '', o.maxValue)}`);
      if (typeof s.sceneItems === 'number' && s.sceneItems) parts.push(`scene-items=${s.sceneItems}`);
    }
    if (n.bounds) parts.push(`bounds=[${n.bounds.map((v) => Math.round(v)).join(', ')}]`);
    return parts.join(' ');
  };
  const walk = (n: OutlineNode, d: number) => {
    if (n.type === 'override') { lines.push(pad(d) + overrideTag(n)); return; }
    const scene = sceneOf.get(n.id);
    const body: (() => void)[] = [];
    if (scene) {
      // A scene group's children are its repeat template; its items are what it shows.
      const items = itemsOf.get(scene);
      if (items) {
        for (const it of items.slice(0, Math.max(0, o.sceneLimit))) {
          body.push(() => lines.push(`${pad(d + 1)}<item ${it.id} key=${JSON.stringify(it.key)} kind=${JSON.stringify(it.kind)}${it.name ? ` name=${JSON.stringify(it.name)}` : ''} bounds=[${it.bounds.map((v) => Math.round(v)).join(', ')}]${it.drag ? ' drag' : ''} />`));
        }
        if (items.length > o.sceneLimit) body.push(() => lines.push(`${pad(d + 1)}<!-- +${items.length - o.sceneLimit} more items: iron.sceneItems('${scene}') -->`));
      }
    } else {
      for (const c of n.children) body.push(() => walk(c, d + 1));
      const ent = entityOf.get(n.id);
      for (const c of ent?.nodes[0]?.children ?? []) if (c.type === 'override') body.push(() => lines.push(pad(d + 1) + overrideTag(c)));
      const expected = n.childCount + (o.derived ? n.derivedCount : 0);
      const missing = expected - n.children.length;
      if (missing > 0) {
        const why = n.children.length ? `+${missing} more children` : `${missing} children`;
        body.push(() => lines.push(`${pad(d + 1)}<!-- ${why} not read: iron.view('${n.id}') -->`));
      }
      if (!o.derived && n.derivedCount) body.push(() => lines.push(`${pad(d + 1)}<!-- +${n.derivedCount} derived: iron.view('${n.id}', { derived: true }) -->`));
    }
    if (!body.length) { lines.push(`${pad(d)}<${open(n)} />`); return; }
    lines.push(`${pad(d)}<${open(n)}>`);
    for (const b of body) b();
    lines.push(`${pad(d)}</${n.type}>`);
  };
  const tops = tree.type === 'document' && !tree.id ? tree.children : [tree];
  for (const t of tops) walk(t, 0);

  const version = typeof tree.version === 'number' ? tree.version : null;
  const head = `<!-- iron.view ${id ?? '(document)'}${version !== null ? ` v${version}` : ''}: ${tree.nodes.length} nodes, depth ${o.depth}; read-only, write with tx.* by id -->`;
  const tail: string[] = [];
  if (tree.truncated) tail.push(`<!-- truncated: ${tree.nodes.length} of ${tree.total} nodes; narrow the scope or pass { limit } -->`);
  if (refs.length) {
    tail.push('<!-- read from outside this view:');
    for (const r of refs) tail.push(`  ${r.id} ${r.type}${r.name ? ` ${JSON.stringify(r.name)}` : ''}${r.page ? ` on ${r.page}` : ''} <- ${r.from.join(', ')}`);
    tail.push('-->');
  }
  if (from.size > wanted.length) tail.push(`<!-- +${from.size - wanted.length} more references not resolved; pass { maxRefs } -->`);
  const text = [head, ...lines, ...tail].join('\n');
  return { text, root: id, version, shown: tree.nodes.length, total: tree.total, truncated: tree.truncated, refs, toString: () => text };
}
