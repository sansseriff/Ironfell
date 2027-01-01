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
import { baseline } from './scene';
import { bind, definition, input as inputPort, output as outputPort, node as componentNode, repeat, kernel, drawn } from '../../core/iron_document/src/std/component';
import type { ModelImage } from './images';
import type { Picture } from './api';
import { fromPixel, toPixel, presentationOf, PRESENTATION, PRESENTATION_SIZE, type CaptureFrame, type CaptureOptions } from './capture-frame';
import { discovery } from './discovery';
import { FEED } from '../runtime/feeds';
import { lookAt } from './look-at';

import type { CameraView } from './discovery.generated';
import { explain, type ExplainOptions } from './explain';
import { checkEdits, describe, readLines, sourceRev, search as searchSources, type PendingEdit, type ReadRange, type SearchOptions, type SourceEntry, type SourceOwner } from './source-workspace';
import type { DocumentCommand, DocumentReplies, ReplyOf, NodeDto, TreeAnswer, SceneView, SpatialHit, SpatialQuery } from '../runtime/protocol.generated';
import type { PreviewAnswer, PreviewRequest, PreviewBatchRequest, PreviewBatchAnswer } from '../runtime/preview';

type ViewOptions = { depth?: number; fidelity?: 'summary' | 'skeleton' | 'full'; expand?: string[]; connections?: string[] };
export interface CodeHost {
  /** Changes on document replacement, including another scope at the same version. */
  documentSignal?(): AbortSignal;
  view(query: ViewOptions & { scope: string | null; fidelity: 'summary' | 'skeleton' | 'full'; omit_defaults: boolean }): Promise<string>;
  command<C extends CodeCommand>(command: C): Promise<ReplyOf<C>>;
  /** Read `command` now and again whenever what it reads changes; returns stop. */
  subscribe(command: Extract<DocumentCommand, { op: 'settled' | 'settled_page' }>, value: (result: Settled) => void): () => void;
  /** A content picture of a composition, its id and its pixel mapping (model/capture-frame.ts). */
  picture(source: string, options?: CaptureOptions): Promise<Picture>;
  /** Intents applied to a throwaway copy of the document, and a picture (runtime/preview.ts). */
  preview(request: PreviewRequest | PreviewBatchRequest): Promise<PreviewAnswer | PreviewBatchAnswer>;
  selection(): string[];
}

// ---- What the engine answers ----------------------------------------------------

type Box = [number, number, number, number];
export type LayoutReport = import('../runtime/protocol.generated').LayoutReport;
export type ApplyReply = DocumentReplies['tx_apply'];
type CodeCommand = Extract<DocumentCommand, { op: 'version' | 'doc_tree' | 'doc_find' | 'scene_views' | 'doc_changes' | 'leaf_json' | 'settled' | 'model_status' | 'settled_page' | 'library_list' | 'library_describe' | 'trial_source' | 'tokens' | 'contexts' | 'connections' | 'counterparts' | 'spatial_query' | 'tx_apply' | 'tx_plan' | 'agent_undo' | 'narrative_list' | 'narrative_read' | 'narrative_markdown' }>;
/** The person's view of a page at 1:1, px: the presentation frame (capture-frame.ts). */
const VIEW = PRESENTATION_SIZE;
type LeafFilter = boolean | string[];
type QueryOptions = { in?: string; type?: string; name?: string; hasMeta?: Record<string, unknown>; key?: string };
type FindOptions = { in?: string; type?: string; name?: string; def?: string } & ReadOptions;
interface ReadOptions { depth?: number; includeDerived?: boolean; includeBounds?: boolean; leaves?: LeafFilter; authoredOnly?: boolean; limit?: number }

/** A node a read returned: plain data, with its loaded neighbours at hand. */
export class TreeNode {
  constructor(private readonly dto: NodeDto, private readonly all: Map<string, TreeNode>) {}
  get id() { return this.dto.id; }
  get owners() { return this.dto.owners ?? []; }
  get inputs() { return this.dto.inputs ?? []; }
  get sceneModels() { return this.dto.sceneModels ?? []; }
  get sceneOf() { return this.dto.sceneOf; }
  get def() { return this.dto.def ?? null; }
  get entity() { return this.dto.entity ?? null; }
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
export type Tree = TreeNode & { version: number; truncated: boolean; total: number; nodes: TreeNode[] };
function linked(a: TreeAnswer, root?: string): Tree {
  const all = new Map<string, TreeNode>();
  for (const d of a.nodes) all.set(d.id, new TreeNode(d, all));
  const tops = a.nodes.filter((d) => !d.parent || !all.has(d.parent)).map((d) => d.id);
  const top = (root && all.get(root)) || new TreeNode({ id: '', type: 'document', parent: null, children: tops, childCount: tops.length, derivedCount: 0 }, all);
  return Object.assign(top, { version: a.version, truncated: a.truncated, total: a.total, nodes: [...all.values()] }) as Tree;
}

/** A live value another node reads: a placed component's output port, a code
 *  model's data field, a param's value. As an input it becomes a binding. */
export class Out {
  constructor(readonly formula: string) {}
}

/** A node a transaction makes: `$alias` until committed, then its `#id`. */
export class Ref {
  id?: string;
  /** Its live value as an input elsewhere: a placed component's output port by
   *  name, a code model's data field (all of its data without one), a param's value. */
  out: (name?: string) => Out = () => { throw new Error('out() is for nodes a transaction made; use tx.out(id, name)'); };
  /** For a `definition` ref from `tx.defineComponent`: input defaults and output port_spec aliases. */
  inDefaults?: Record<string, unknown>;
  outSpecs?: Record<string, string>;
  defaultSize?: [number, number];
  defName?: string;
  constructor(readonly alias: string, readonly type: string, readonly dims?: '2d' | '3d', readonly layout?: 'row' | 'column' | 'grid') {}
  toString() { return this.id ?? this.alias; }
  toJSON() { return this.toString(); }
}
type NodeRef = Ref | string;

/** A script value as a formula: arrays of numbers are series, other arrays
 *  lists, objects records, a Ref the node itself, an Out its binding. */
/** An embed's camera presets: yaw and pitch (radians) its orbit starts at. */
const VIEWS = { iso: [0.785, 0.5743], front: [0, 0.05], side: [1.5708, 0.05], top: [0, 1.5] } as const;

type Padding = number | [number, number] | [number, number, number, number];
type Align = 'flex-start' | 'start' | 'center' | 'flex-end' | 'end' | 'stretch';
type Justify = 'flex-start' | 'start' | 'center' | 'flex-end' | 'end' | 'space-between';
type LayoutItemOpts = { flexGrow?: number; alignSelf?: Align | 'auto'; position?: 'absolute'; gridColumn?: number | string; gridRow?: number | string; slot?: string };
type BoxOpts = { x?: number; y?: number; width?: number; height?: number; name?: string } & LayoutItemOpts;
type PortSpecDef = { type?: string; default: unknown; group?: string; show?: 'pin' | 'auto' | 'settings'; names?: Record<string, number | string>; pace?: number };
type Pose3 = { position?: number[]; rotation?: number[]; scale?: number[] };
type PlacementOpts = Omit<BoxOpts, 'position'> & (Pose3 | { position?: 'absolute' });
interface ComponentSpec {
  dims?: '2d' | '3d';
  width?: number; height?: number;
  inputs?: Record<string, PortSpecDef | number | string | boolean>;
  outputs?: Record<string, string>;
  kernel?: string;
  slots?: string[];
  build?: (c: ComponentBuilder) => void;
}
interface ComponentBuilder {
  root: Ref;
  repeat(parent: Ref, each: Out, build: (row: Ref, item: Out, index: Out) => void, options?: {name?:string; key?:string}): Ref;
  in(name: string): Out;
  size: { width: Out; height: Out };
  stack(parentOrOpts?: NodeRef | (BoxOpts & { flexDirection?: 'row' | 'column'; gap?: number; padding?: Padding; alignItems?: Align; justifyContent?: Justify }), opts?: BoxOpts & { flexDirection?: 'row' | 'column'; gap?: number; padding?: Padding; alignItems?: Align; justifyContent?: Justify }): Ref;
  grid(parentOrOpts: NodeRef | (BoxOpts & { gridTemplateColumns: number | string; gridTemplateRows?: string; gap?: number; rowGap?: number; padding?: Padding; alignItems?: Align; justifyContent?: Justify }), opts?: BoxOpts & { gridTemplateColumns: number | string; gridTemplateRows?: string; gap?: number; rowGap?: number; padding?: Padding; alignItems?: Align; justifyContent?: Justify }): Ref;
  slot(parentOrName?: NodeRef | string, name?: string): Ref;
  group(parent: NodeRef, props?: Record<string, unknown>): Ref;
  mesh(parent: NodeRef, props?: Record<string, unknown>): Ref;
  line3(parent: NodeRef, props?: Record<string, unknown>): Ref;
  light(parent: NodeRef, props?: Record<string, unknown>): Ref;
  node(parent: NodeRef, type: string, props?: Record<string, unknown>): Ref;
  place(def: string | Ref, parent: NodeRef, o?: PlacementOpts & { inputs?: Record<string, unknown> }): Ref;
  kernel(o: { name?: string; inputs?: Record<string, NodeRef | Out>; source: string; draw?: boolean }): Ref;
  output(name: string, value: Out): void;
}

const camel = (k: string) => (k.includes('-') ? k.replace(/-([a-z])/g, (_, c) => c.toUpperCase()) : k);
const normAlign = (v: unknown) => (v === 'flex-start' ? 'start' : v === 'flex-end' ? 'end' : v);
const normJustify = (v: unknown) => (v === 'flex-start' ? 'start' : v === 'flex-end' ? 'end' : v === 'space-between' ? 'between' : v);
const pad4 = (p: Padding): [number, number, number, number] =>
  typeof p === 'number' ? [p, p, p, p] : p.length === 2 ? [p[0], p[1], p[0], p[1]] : p;
const rad4 = (v: unknown): [unknown, unknown, unknown, unknown] =>
  Array.isArray(v) ? (v.length === 2 ? [v[0], v[1], v[0], v[1]] : [v[0], v[1], v[2], v[3]]) : [v, v, v, v];
function gridLine(v: unknown, axis: 'x' | 'y'): Record<string, number> {
  const [pos, span] = axis === 'x' ? ['layout_item.column', 'layout_item.span_x'] : ['layout_item.row', 'layout_item.span_y'];
  if (typeof v === 'number') return { [pos]: v };
  const s = String(v).trim();
  const parts = s.split('/').map((x) => x.trim());
  const out: Record<string, number> = {};
  const m0 = /^span\s+(\d+)$/.exec(parts[0]);
  if (m0) return { [span]: +m0[1] };
  const start = +parts[0];
  if (Number.isFinite(start)) out[pos] = start;
  if (parts[1]) {
    const m1 = /^span\s+(\d+)$/.exec(parts[1]);
    if (m1) out[span] = +m1[1];
    else if (Number.isFinite(+parts[1]) && Number.isFinite(start)) out[span] = Math.max(1, +parts[1] - start);
  }
  return out;
}
function checkRemoved(where: string, o: Record<string, unknown>, map: [string, string][]) {
  for (const [old, want] of map) if (old in o) throw new Error(`${where}: use ${want}, not ${old}`);
}
function normKeys(o: Record<string, unknown>): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(o)) out[camel(k)] = v;
  return out;
}
function layoutItemProps(o: Record<string, unknown>, parentLayout?: 'row' | 'column' | 'grid'): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  if (typeof o.flexGrow === 'number' && o.flexGrow > 0) out[parentLayout === 'column' ? 'layout_item.h' : 'layout_item.w'] = 'fill';
  if (o.alignSelf !== undefined) out['layout_item.align'] = normAlign(o.alignSelf);
  if (o.position === 'absolute') out['layout_item.absolute'] = true;
  if (o.gridColumn !== undefined) Object.assign(out, gridLine(o.gridColumn, 'x'));
  if (o.gridRow !== undefined) Object.assign(out, gridLine(o.gridRow, 'y'));
  if (typeof o.slot === 'string' && o.slot) out['slot.name'] = o.slot;
  return out;
}
function boxProps(name: string, o: Record<string, unknown>, mode: Record<string, unknown>, parentLayout?: 'row' | 'column' | 'grid'): Record<string, unknown> {
  const [pt, pr, pb, pl] = pad4((o.padding as Padding | undefined) ?? 0);
  return {
    name, x: o.x ?? 0, y: o.y ?? 0, ...mode, 'layout.gap': o.gap ?? 16,
    'layout.pad_t': pt, 'layout.pad_r': pr, 'layout.pad_b': pb, 'layout.pad_l': pl,
    // A box either way: fixed when given, else the size the layout gives it, published (iron.tree reads it).
    ...(o.width !== undefined ? { 'layout.sizing_w': 'fixed', w: o.width } : { w: 0 }),
    ...(o.height !== undefined ? { 'layout.sizing_h': 'fixed', h: o.height } : { h: 0 }),
    ...limits(o),
    ...layoutItemProps(o, parentLayout),
  };
}
/** CSS min/max sizes of a laid-out box (`layout.min_w` …). */
const LIMITS: Record<string, string> = { minWidth: 'layout.min_w', maxWidth: 'layout.max_w', minHeight: 'layout.min_h', maxHeight: 'layout.max_h' };
function limits(o: Record<string, unknown>): Record<string, unknown> {
  return Object.fromEntries(Object.entries(LIMITS).filter(([k]) => o[k] !== undefined).map(([k, leaf]) => [leaf, o[k]]));
}
function stackMode(o: Record<string, unknown>): ['row' | 'column', Record<string, unknown>] {
  const dir = o.flexDirection === 'row' ? 'row' : 'column';
  // alignItems defaults to CSS's 'stretch': children without a width take the stack's.
  return [dir, { 'layout.mode': dir === 'row' ? 'stack_x' : 'stack_y', 'layout.align': normAlign(o.alignItems ?? 'stretch'), ...(o.justifyContent !== undefined ? { 'layout.justify': normJustify(o.justifyContent) } : {}) }];
}
function gridMode(o: Record<string, unknown>): Record<string, unknown> {
  const cols = o.gridTemplateColumns;
  const columns = typeof cols === 'number' ? Array(Math.max(1, Math.round(cols))).fill(o.width ? '1fr' : 'auto').join(' ') : String(cols ?? 'auto');
  return {
    'layout.mode': 'grid', 'layout.columns': columns, 'layout.row_gap': o.rowGap ?? o.gap ?? 16,
    ...(o.gridTemplateRows !== undefined ? { 'layout.rows': o.gridTemplateRows } : {}),
    ...(o.alignItems !== undefined ? { 'layout.align': normAlign(o.alignItems) } : {}),
    ...(o.justifyContent !== undefined ? { 'layout.justify': normJustify(o.justifyContent) } : {}),
  };
}
const triples = { position: '', rotation: 'r', scale: 's' };
function pose3(raw: Record<string, unknown>, place = false) {
  const out: Record<string, unknown> = {};
  for (const [key, prefix] of Object.entries(triples)) {
    const v = raw[key];
    if (v === undefined) continue;
    if (!Array.isArray(v) || v.length !== 3 || !v.every(n => Number.isFinite(n) || (!place && n instanceof Out))) {
      throw Error(key + ' needs three numbers');
    }
    if (place) out[key] = v;
    else for (const [i, axis] of ['x', 'y', 'z'].entries()) out['transform3d.' + prefix + axis] = v[i];
  }
  return out;
}

/** Map CSS/SVG property names on `createNode` / `set` to Iron's internal leaves (`BL-19`). */
export function cssProps(raw: Record<string, unknown>, opts: { three?: boolean; isUse?: boolean; parentLayout?: 'row' | 'column' | 'grid' } = {}): Record<string, unknown> {
  const o = normKeys(raw);
  checkRemoved('props', o, [['w', 'width'], ['h', 'height'], ['pad', 'padding'], ['dir', 'flexDirection']]);
  const out: Record<string, unknown> = {};
  const BOX: Record<string, string> = { width: 'size.w', height: 'size.h' };
  const CSS: Record<string, string> = {
    ...BOX, castShadow: 'mesh.cast_shadow', fill: 'fill.color', fillOpacity: 'fill.opacity', stroke: 'stroke.color', strokeWidth: 'stroke.width',
    strokeDasharray: 'stroke.dash', strokeOpacity: 'stroke.opacity', opacity: 'appearance.opacity',
    fontSize: 'font.size', fontWeight: 'font.weight', fontFamily: 'font.family', textAlign: 'font.align', textAnchor: 'text.anchor',
    gap: 'layout.gap', rowGap: 'layout.row_gap', gridTemplateColumns: 'layout.columns', gridTemplateRows: 'layout.rows', ...LIMITS,
  };
  for (const [k, v] of Object.entries(o)) {
    if (v === undefined) continue;
    if (opts.three && Object.hasOwn(triples, k)) {
      Object.assign(out, pose3({ [k]: v }));
    } else if (opts.three && k === 'rx') {
      out.rx = v;
    } else if (k === 'flexGrow' || k === 'alignSelf' || k === 'position' || k === 'gridColumn' || k === 'gridRow' || k === 'slot') {
      Object.assign(out, layoutItemProps({ [k]: v }, opts.parentLayout));
    } else if (opts.isUse) {
      out[BOX[k] ?? k] = v;
    } else if (k === 'padding') {
      const [t, r, b, l] = pad4(v as Padding);
      Object.assign(out, { 'layout.pad_t': t, 'layout.pad_r': r, 'layout.pad_b': b, 'layout.pad_l': l });
    } else if (k === 'borderRadius' || k === 'rx') {
      const [tl, tr, br, bl] = rad4(v);
      Object.assign(out, { 'corners.tl': tl, 'corners.tr': tr, 'corners.br': br, 'corners.bl': bl });
    } else if (k === 'dominantBaseline') {
      out['text.baseline'] = v instanceof Out ? v : baseline(v);
    } else if (k === 'flexDirection') {
      out['layout.mode'] = v === 'row' ? 'stack_x' : 'stack_y';
    } else if (k === 'alignItems') {
      out['layout.align'] = normAlign(v);
    } else if (k === 'justifyContent') {
      out['layout.justify'] = normJustify(v);
    } else {
      out[CSS[k] ?? k] = v;
    }
  }
  return out;
}

function formula(v: unknown): string {
  if (v instanceof Out) return v.formula;
  if (v instanceof Ref) return v.id ?? `${v.alias}.node`;
  if (typeof v === 'number') return Number.isFinite(v) ? String(v) : '0 / 0';
  if (typeof v === 'boolean') return String(v);
  if (typeof v === 'string') {
    // A theme token reads the theme's colour; a hex colour is a colour, even inside a list or record.
    if (/^@[A-Za-z][\w-]*$/.test(v)) return v;
    const hex = /^#([0-9a-fA-F]{6})([0-9a-fA-F]{2})?$/.exec(v);
    if (hex) {
      const [r, g, b] = [0, 2, 4].map((i) => parseInt(hex[1].slice(i, i + 2), 16));
      return hex[2] ? `rgb(${r}, ${g}, ${b}, ${Math.round((parseInt(hex[2], 16) / 255) * 1000) / 1000})` : `rgb(${r}, ${g}, ${b})`;
    }
    return /^#[\w/~]+$/.test(v) ? v : `'${v.replace(/\\/g, '\\\\').replace(/'/g, "\\'")}'`;
  }
  if (Array.isArray(v)) return v.length && v.every((x) => typeof x === 'number') ? `series(${v.map(formula).join(', ')})` : `list(${v.map(formula).join(', ')})`;
  if (v && typeof v === 'object') {
    const entries = Object.entries(v as Record<string, unknown>).filter(([, x]) => x !== undefined);
    if (entries.some(([k]) => !/^[A-Za-z_]\w*$/.test(k))) throw new Error(`record field names are identifiers: ${entries.map(([k]) => k).join(', ')}`);
    return `record(${entries.map(([k, x]) => `${k}: ${formula(x)}`).join(', ')})`;
  }
  throw new Error(`cannot use ${JSON.stringify(v)} as an input`);
}
type Intent = Record<string, unknown>;

const SHAPES = new Set(['path', 'rect', 'ellipse', 'text']);
const PLOT_LAYERS = new Set(['std:plot_line', 'std:plot_area', 'std:plot_grid', 'std:plot_axis', 'std:plot_legend']);


/** A `settled` answer: the newest query request made, and how each code model stands. */
export type Settled = DocumentReplies['settled'];
/** Whether each code model in a `settled` answer has published an answer to its input as of the first
 *  answer this rule saw: at rest, or, when a clock keeps one busy, an answer to a request made after
 *  that first ask (`done` never holds while a clock runs). `tx.commit` and `tx.preview` share it. */
export function caughtUpRule() {
  let since: number | null = null;
  return (r: Settled) => { since ??= r.seq; return r.models.every((m) => !m.busy || (m.published ?? 0) > since!); };
}

/** The write has already succeeded. A deadline must neither imply readiness
 *  nor invite a retry of the transaction. Keep the last observed busy models. */
export async function waitForModels(host: Pick<CodeHost, 'subscribe'>, target: string[] | string | undefined, timeoutMs = 10_000, signal?: AbortSignal) {
  // An empty commit has no work. An unscoped scene read asks for every model.
  if (Array.isArray(target) && !target.length) return { codeModels: [], timedOut: false };
  const caughtUp = caughtUpRule();
  let abort: (() => void) | undefined;
  let codeModels: Settled['models'] = [];
  let stop: (() => void) | undefined;
  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    const timedOut = await new Promise<boolean>((resolve, reject) => {
      signal?.throwIfAborted();
      abort = () => reject(signal?.reason);
      signal?.addEventListener('abort', abort, { once: true });
      timer = setTimeout(() => resolve(true), timeoutMs);
      stop = host.subscribe(typeof target === 'string' ? { op: 'settled_page', source: target } : { op: 'settled', nodes: target ?? [] }, (r) => {
        if (!Array.isArray(r?.models)) return;
        codeModels = r.models;
        if (caughtUp(r)) resolve(false);
      });
    });
    return { codeModels, timedOut };
  } finally {
    if (abort) signal?.removeEventListener('abort', abort);
    clearTimeout(timer);
    stop?.();
  }
}

/** Which installed document answered: `instance` is fresh on every install, even of the same scope at the same version. */
export type DocumentIdentity = DocumentReplies['version'];

/** One run of the agent's tools: its output, and the document it is bound to.
 *  A script run binds before its first read; a write goes only to that instance. */
interface Session {
  /** Aborts when the host replaces the document (`CodeHost.documentSignal`), as of the session's start. */
  signal?: AbortSignal;
  /** Bind before the first read (a script run). One-shot reads only watch the signal. */
  bindReads: boolean;
  identity?: Promise<DocumentIdentity>;
  logs: string[];
  /** Pictures the run took: sent as images, not as base64 in the text. */
  images: ModelImage[];
  /** This run wrote (a commit or an undo); the last commit's layout report, when it read one. */
  wrote?: { layout: Record<string, unknown> | null };
  /** This run ran `iron.verify`, stale or not. */
  verified?: { version: number; ok: boolean; failing: string[] } | null;
}
/** What the person did is measured per installed document: `mark`'s baseline and the marks
 *  `humanDelta` reported. Another instance starts afresh. */
interface History {
  instance: string | null; baseline: number | null; reported: Map<string, any>;
  /** The version the agent's last write (commit or undo) left. */
  wrote: number | null;
  /** Each narrative as the agent read it last, by its id: only that is replaced by what it writes. */
  texts: Map<string, { name: string; markdown: string }>;
}

export class DocumentReplaced extends Error {
  name = 'DocumentReplaced';
  constructor() { super('the document was replaced since this run began; nothing more was read or written'); }
}

export function makeCodeTools(host: CodeHost) {
  const fresh = (instance: string | null): History => ({ instance, baseline: null, reported: new Map(), wrote: null, texts: new Map() });
  let history: History = fresh(null);
  /** The history of `at`'s instance, replacing another instance's. */
  const historyOf = (at: DocumentIdentity) => {
    if (history.instance !== at.instance) history = fresh(at.instance);
    return history;
  };
  const open = (bindReads: boolean): Session => ({ signal: host.documentSignal?.(), bindReads, logs: [], images: [] });
  /** A one-shot read outside a script: its own session. */
  const once = () => session(host, open(false), historyOf, presented);

  /** Run an agent script: `iron` and `console` in scope, top-level await allowed. Each run has its
   *  own logs and pictures and is bound to the document it began on. */
  async function run(script: string) {
    const ctx = open(true);
    const { iron, shown, bind } = session(host, ctx, historyOf, presented);
    // Bind as the run starts, before the script's first await: a replacement after
    // this point, seen by the host or not, can't redirect its reads or writes.
    bind();
    const console = { log: iron.log, info: iron.log, warn: iron.log, error: iron.log };
    const pictures = () => (ctx.images.length ? { images: ctx.images } : {});
    const status = () => { const p = presentationStatus(ctx); return p ? { presentation: p } : {}; };
    try {
      const AsyncFunction = Object.getPrototypeOf(async function () {}).constructor;
      // Shadow common host globals as a lightweight hint (not a JS sandbox boundary;
      // supervised/auto-edit security relies on gating iron_run behind user approval).
      const value = await new AsyncFunction(
        'iron', 'console', 'window', 'globalThis', 'self', 'document', '__TAURI__', '__TAURI_INTERNALS__', 'fetch', 'WebSocket',
        script,
      )(iron, console, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined);
      return { ok: true, logs: ctx.logs, returned: value === undefined ? undefined : JSON.parse(JSON.stringify(value, shown)), ...status(), ...pictures() };
    } catch (e) {
      return { ok: false, logs: ctx.logs, error: e instanceof Error ? `${e.name}: ${e.message}` : String(e), ...status(), ...pictures() };
    }
  }

  /** After a run that wrote or verified: whether the presentation frame was checked since the
   *  agent's last write. Read from what the run already observed; nothing is captured here. */
  function presentationStatus(ctx: Session) {
    if (!ctx.wrote && ctx.verified === undefined) return null;
    if (ctx.signal?.aborted) return null;
    const v = ctx.verified;
    if (v && (history.wrote === null || v.version >= history.wrote)) {
      return { verified: true, version: v.version, ok: v.ok, ...(v.failing.length ? { failing: v.failing, next: 'Fix what iron.verify() reported, then verify again.' } : {}) };
    }
    return {
      verified: false, version: history.wrote,
      ...(ctx.wrote?.layout ? { layout: ctx.wrote.layout } : {}),
      next: 'Nothing has checked the presentation frame since your last edit. Before finishing, run await iron.verify() and fix what it reports.',
    };
  }

  /** A 2D capture's frame, with how it relates to the presentation frame. */
  const presented = <F extends CaptureFrame | undefined>(frame: F): F =>
    (frame?.dims === '2d' ? { ...frame, presentation: presentationOf(frame) } : frame);

  /** A content picture of a 2D or 3D composition (by name or `#id`, with any 3D
   *  embeds drawn) or of a 3D composition through a camera node (`#id`). */
  const capture = async (source: string, options?: CaptureOptions) => {
    const picture = await host.picture(source, options);
    return picture.frame?.dims === '2d' ? { ...picture, frame: presented(picture.frame) } : picture;
  };

  return {
    run, capture,
    ...discovery,
    undo: () => once().iron.undo(),
    index: () => once().index(),
    humanDelta: () => once().humanDelta(),
    mark: () => once().mark(),
    get: (id: string) => once().get(id),
    query: (q?: QueryOptions) => once().query(q),
    sceneItems: (model?: string) => once().sceneItems(model),
    tree: (scope?: string, o?: ReadOptions) => once().tree(scope, o),
    find: (q?: FindOptions) => once().find(q),
    library: {
      list: () => once().library.list(),
      describe: (name: string) => once().library.describe(name),
    },
    source: {
      list: (o?: { in?: string; name?: string; offset?: number; limit?: number }) => once().source.list(o),
      read: (id: string, range?: ReadRange) => once().source.read(id, range),
      search: (pattern: string | RegExp, o?: SearchOptions) => once().source.search(pattern, o),
    },
  };
}

function session(host: CodeHost, ctx: Session, historyOf: (at: DocumentIdentity) => History, presented: <F extends CaptureFrame | undefined>(frame: F) => F) {
  // Resolve participant context once per run, only when requested.
  let selected: string[] | undefined;
  const selection = () => [...(selected ??= [...host.selection()])];
  const json = (q: object) => JSON.stringify(q);
  const failed = (r: any) => r && typeof r === 'object' && !Array.isArray(r) && r.ok === false;
  /** Throws once the document this session began on is replaced. */
  const live = () => { if (ctx.signal?.aborted) throw new DocumentReplaced(); };
  /** The engine's identity, read now. */
  async function identify(): Promise<DocumentIdentity> {
    live();
    const at = await host.command({ op: 'version' });
    live();
    return at;
  }
  /** The instance this session is bound to: the first identity it read. */
  const bound = () => {
    if (!ctx.identity) {
      ctx.identity = identify();
      // Whoever awaits it sees the failure; a run that never reads must not leave it unhandled.
      ctx.identity.catch(() => {});
    }
    return ctx.identity;
  };
  /** Before a read: bound, when the session binds its reads, and not replaced. */
  async function ready() {
    live();
    if (ctx.bindReads) await bound();
    live();
  }
  async function rpc<C extends CodeCommand>(command: C): Promise<ReplyOf<C>> {
    await ready();
    const r = await host.command(command);
    live();
    if (failed(r)) {
      const error = r as { error?: string; errors?: unknown };
      throw new Error(error.error ?? JSON.stringify(error.errors));
    }
    return r;
  }
  /** The current identity. The session's first read binds it; a later one must name the same instance. */
  async function current(): Promise<DocumentIdentity> {
    if (!ctx.identity) return bound();
    const [at, now] = [await ctx.identity, await identify()];
    if (now.instance !== at.instance) throw new DocumentReplaced();
    return now;
  }
  const version = async () => (await current()).version;
  /** Record an agent write: the version it left, and its layout report when one was read. */
  const wrote = (at: DocumentIdentity, made: number, layout: Record<string, unknown> | null = null) => {
    const h = historyOf(at);
    h.wrote = Math.max(h.wrote ?? 0, made);
    ctx.wrote = { layout };
  };
  /** A JSON replacer naming this session's pictures instead of inlining them. */
  const shown = (_: string, v: unknown) => {
    const i = ctx.images.indexOf(v as ModelImage);
    return i < 0 ? v : `[${(v as ModelImage).name}: image ${i + 1}, attached]`;
  };
  const readTree = (q: object) => rpc({ op: 'doc_tree', query_json: json(q) });
  const readFind = (q: object) => rpc({ op: 'doc_find', query_json: json(q) });
  // Internal inventories must see every match. Public tree/find keep the interactive default.
  const inventory = (q: object) => readFind({ all: true, ...q });
  const leaves = (nodes: string[], leaf: string) => rpc({ op: 'leaf_json', nodes, leaf });
  const status = async (nodes: string[]) => nodes.length ? (await rpc({ op: 'model_status', nodes })).models : [];
  async function readyModels(target: string[] | string | undefined) {
    await ready();
    const result = await waitForModels(host, target, 10_000, ctx.signal);
    if (result.timedOut) throw new Error('Models did not settle before reading their output');
    return result.codeModels;
  }
  const spatial = <Q extends SpatialQuery>(query: Q) => rpc({ op: 'spatial_query', query });

  /** A subtree: `scope` (or the whole document) to `depth`, at most `limit` nodes (500). */
  async function tree(scope?: string, o: ReadOptions = {}): Promise<Tree> {
    return linked(await readTree({ scope, ...o }), scope);
  }
  /** Nodes matching every filter, searched in Rust. */
  async function find(q: FindOptions = {}): Promise<TreeNode[]> {
    return linked(await readFind(q)).nodes;
  }
  /** The component library: what can be placed, and each one's inputs and outputs as TypeScript. */
  const library = {
    list: (): Promise<{ name: string; title: string; about: string }[]> => rpc({ op: 'library_list' }),
    async describe(name: string): Promise<string> { return (await rpc({ op: 'library_describe', name })).text; },
  };
  /** What drives a node and what it drives (bindings, producers, relations), and why each leaf has its value. */
  const connections = (id: string) => rpc({ op: 'connections', node: id });
  const drivenBy = async (id: string) => (await connections(id))?.driven_by ?? [];
  const drives = async (id: string) => (await connections(id))?.drives ?? [];
  /** The figures that show an entity (or the entity a figure shows, and its other figures). */
  const figures = (id: string) => rpc({ op: 'counterparts', node: id });
  /** 2D spatial reads in a composition's px, current as of the last commit. */
  const inRect = (comp: string, rect: Box): Promise<SpatialHit[]> => spatial({ in: comp, rect });
  const atPoint = (comp: string, point: [number, number]): Promise<SpatialHit[]> => spatial({ in: comp, point });
  const near = (comp: string, point: [number, number], radius: number): Promise<SpatialHit[]> => spatial({ in: comp, point, radius });
  const bounds = (ids: string[]): Promise<Record<string, Box | null>> => spatial({ ids });

  async function sceneViews(include_items = false, scope: string | null = null) {
    if (include_items) await readyModels(scope ?? undefined);
    return rpc({ op: 'scene_views', include_items, scope });
  }
  const placedItems = (views: SceneView[]) => views.flatMap(({ items, ...view }) => items.map(item => ({ ...view, ...item })));

  const isOverrides = (v: unknown) => v === '{}' || (v !== null && typeof v === 'object' && !Array.isArray(v));

  /** A code model or a feed, whose source is JavaScript of the document. */
  const runsCode = (n: NodeDto) => { const model = ({ code_model: 'code:js', query: FEED } as Record<string, string>)[n.type]; return !!model && n.leaves?.['query.model']?.resolved === model; };

  // ---- Sources (AF-48): code models and kernels, read from the document each time ----

  /** Every authored code model's source, with who owns it, read in one document version. */
  async function sourceEntries(): Promise<{ version: number; entries: SourceEntry[] }> {
    const data = await inventory({ types: ['code_model', 'query', 'definition', 'template', 'library'], leaves: ['query.source', 'query.model', 'import.source'] });
    const byId = new Map(data.nodes.map((n) => [n.id, n]));
    const entries: SourceEntry[] = [];
    for (const n of data.nodes) {
      const source = n.leaves?.['query.source']?.authored;
      if (typeof source !== 'string' || !runsCode(n)) continue;
      // A kernel sits in its definition, or in the definition's template.
      let up = n.parent ? byId.get(n.parent) : undefined;
      const module = up?.type === 'library';
      if (up?.type === 'template') up = up.parent ? byId.get(up.parent) : undefined;
      const imported = up?.type === 'definition' ? up.leaves?.['import.source']?.resolved : undefined;
      const owner: SourceOwner = up?.type === 'definition'
        ? { kind: 'definition', definition: up.id, name: up.name ?? '', ...(typeof imported === 'string' && imported ? { imported } : {}) }
        : { kind: 'page', composition: n.page ?? null };
      const locked = owner.kind === 'definition' && owner.imported;
      entries.push({
        id: n.id, name: n.name ?? '', kind: module ? 'module' : owner.kind === 'definition' ? 'kernel' : n.type === 'query' ? 'feed' : 'model', owner, source,
        editable: !locked,
        ...(locked ? { why: `${n.id} is the kernel of imported ${owner.imported}: tx.fork(${JSON.stringify(owner.definition)}, name) makes a local copy to edit` } : {}),
      });
    }
    return { version: data.version, entries };
  }
  /** The source workspace: bounded listing, numbered reads and search, each with revisions for guarded edits. */
  const source = {
    async list(o: { in?: string; name?: string; offset?: number; limit?: number } = {}) {
      const { version, entries } = await sourceEntries();
      const filtered = entries.filter((e) => (!o.in || (e.owner.kind === 'page' ? e.owner.composition : e.owner.definition) === o.in) && (!o.name || e.name.includes(o.name)));
      const offset = Math.max(0, Math.floor(o.offset ?? 0));
      const limit = Math.max(1, Math.min(200, Math.floor(o.limit ?? 50)));
      if (!Number.isFinite(offset) || !Number.isFinite(limit)) throw new Error('source.list: invalid offset or limit');
      const shown = filtered.slice(offset, offset + limit);
      const live = shown.filter((e) => e.kind === 'model' || e.kind === 'feed').map((e) => e.id);
      const st = new Map((await status(live).catch(() => [])).map((m) => [m.id, m]));
      return { version, total: filtered.length, ...(offset + limit < filtered.length ? { next: offset + limit } : {}), sources: shown.map((e) => {
        const s = st.get(e.id);
        return { ...describe(e), ...(s?.status ? { status: s.status } : {}), ...(s?.error ? { error: String(s.error).slice(0, 400) } : {}) };
      }) };
    },
    async read(id: string, range: ReadRange = {}) {
      // One numbered read should not pull every other model across the bridge.
      const { version, nodes } = await readTree({ scope: String(id), depth: 0, leaves: ['query.source', 'query.model'] });
      const node = nodes[0];
      const text = node?.leaves?.['query.source']?.authored;
      if (!node || !runsCode(node) || typeof text !== 'string')
        throw new Error(`${id} is not a code model, feed or kernel with a literal source; iron.source.list() lists them`);
      return { id: node.id, name: node.name ?? '', rev: sourceRev(text), version, bytes: new TextEncoder().encode(text).length, ...readLines(text, range) };
    },
    async search(pattern: string | RegExp, o: SearchOptions = {}) {
      const { version, entries } = await sourceEntries();
      return { version, ...searchSources(entries, pattern, o) };
    },
  };

  async function index() {
    const [data, groups, texts] = await Promise.all([
      inventory({ types: ['composition', 'let', 'slider', 'code_model', 'query', 'accumulate', 'use', 'entity'], pageChildren: true,
        leaves: ['composition.dims', 'let.value', 'slider.value', 'slider.min', 'slider.max', 'query.source', 'query.model', 'accumulate.value', 'args'] }),
      sceneViews(),
      rpc({ op: 'narrative_list' }),
    ]);
    const [comps, lets, sliders, clocks, uses, entities] = ['composition', 'let', 'slider', 'accumulate', 'use', 'entity']
      .map(type => ({ nodes: data.nodes.filter(n => n.type === type) }));
    const models = { nodes: data.nodes.filter(runsCode) };
    const argsOf = new Map(entities.nodes.map((e) => [e.id, Object.fromEntries(Object.entries(e.leaves ?? {}).map(([k, l]) => [k.replace(/^args\./, ''), l.resolved]))]));
    const placed = uses.nodes.filter((u) => u.def).map((u) => ({ id: u.id, def: u.def!, name: u.name ?? '', composition: u.page ?? null, entity: u.entity ?? null, inputs: (u.entity && argsOf.get(u.entity)) || {} }));
    const scene = new Set(groups.map(v => v.group));
    const known = new Set(['let', 'slider', 'code_model', 'accumulate', 'library', 'model', 'palette', 'narrative', 'use']);
    const st = new Map((await status(models.nodes.map((m) => m.id))).map((s) => [s.id, s]));
    const dims = (c: NodeDto) => (c.leaves?.['composition.dims']?.resolved as '2d' | '3d') ?? '2d';
    // Each composition's own children, one level: what else is on the page.
    const pages = new Map(comps.nodes.map(c => [c.id, c.childCount]));
    const other = data.nodes.filter(n => {
      if (!n.parent || !pages.has(n.parent)) return false;
      if (!scene.has(n.id)) return !known.has(n.type) && !runsCode(n);
      pages.set(n.parent, pages.get(n.parent)! - 1);
      return false;
    })
      .map((n) => ({ id: n.id, type: n.type, name: n.name, parent: n.parent, ...(n.childCount ? { children: n.childCount } : {}) }));
    const value = (n: NodeDto, l: string) => n.leaves?.[l]?.resolved;
    return {
      version: data.version,
      compositions: comps.nodes.map((c) => ({ id: c.id, name: c.name ?? '', dims: dims(c), children: pages.get(c.id)! })),
      clocks: clocks.nodes.map((n) => ({ id: n.id, name: n.name ?? '', seconds: value(n, 'accumulate.value') })),
      params: lets.nodes.filter((n) => !isOverrides(value(n, 'let.value'))).map((n) => ({ id: n.id, name: n.name ?? '', composition: n.page ?? null, value: value(n, 'let.value') })),
      sliders: [
        ...sliders.nodes.filter((n) => n.page).map((n) => ({ id: n.id, name: n.name ?? '', composition: n.page ?? null, value: value(n, 'slider.value'), min: value(n, 'slider.min'), max: value(n, 'slider.max') })),
        ...placed.filter((p) => p.def === 'std:slider').map((p) => ({ id: p.id, name: p.name, ...(p.inputs.label ? { label: p.inputs.label } : {}), composition: p.composition, value: p.inputs.level, min: p.inputs.min, max: p.inputs.max })),
      ],
      placed: placed.filter((p) => p.def !== 'std:slider'),
      overrides: lets.nodes.filter((n) => isOverrides(value(n, 'let.value'))).map((n) => ({ id: n.id, name: n.name ?? '', composition: n.page ?? null, entries: value(n, 'let.value') === '{}' ? {} : value(n, 'let.value') })),
      codeModels: models.nodes.map((m) => {
        const s = st.get(m.id);
        return { id: m.id, name: m.name ?? '', composition: m.page ?? null, inputs: m.inputs ?? [], status: s?.status, ...(s?.error ? { error: s.error } : {}), dataKeys: s?.dataKeys ?? [], sceneItems: s?.sceneItems ?? 0, sourceLines: String(value(m, 'query.source') ?? '').split('\n').length };
      }),
      narratives: texts.ok ? texts.narratives : [],
      otherNodes: other, otherNodesTotal: other.length, selection: selection(),
    };
  }

  async function get(id: string) {
    const a = await readTree({ scope: id, depth: 1, leaves: ['-query.value'] });
    const n = a?.nodes[0];
    if (!n) throw new Error(`no node ${id}`);
    const item = n.owners?.find(o => o.kind === 'item' && o.models?.length && o.item === id);
    if (item?.kind === 'item') {
      const hit = (await sceneItems(item.model ?? undefined)).find(s => s.id === id);
      if (hit) return hit;
    }
    const out: Record<string, unknown> = { id, type: n.type, name: n.name ?? '', parent: n.parent, composition: n.page ?? null, children: n.children ?? [], leaves: n.leaves ?? {} };
    if (runsCode(n)) {
      const result = await waitForModels(host, [id], 10_000, ctx.signal);
      const s = result.codeModels.find(m => m.id === id);
      const v = result.timedOut ? {} : await leaves([id], 'query.value.data');
      if (result.timedOut) out.error = 'Timed out waiting for model output';
      const l = { ...(n.leaves ?? {}) };
      Object.assign(out, { source: l['query.source']?.resolved, inputs: n.inputs ?? [], status: s?.status, ...(s?.error ? { error: s.error } : {}), data: v[id], sceneItems: s?.sceneItems ?? 0, warnings: s?.warnings });
      for (const k of Object.keys(l)) if (k.startsWith('query.')) delete l[k];
      out.leaves = l;
    }
    if (n.type === 'let') out.value = n.leaves?.['let.value']?.resolved;
    if (n.type === 'slider') out.value = n.leaves?.['slider.value']?.resolved;
    return out;
  }

  async function sceneItems(model?: string) {
    return placedItems(await sceneViews(true, model));
  }

  /** Nodes (searched in Rust) and code models' scene items (`type: 'scene'`) matching every filter. */
  async function query(q: QueryOptions = {}) {
    const items = !q.type || q.type === 'scene';
    const views = items || q.type === 'group' ? await sceneViews(items, q.in) : [];
    const groups = new Set(views.map(v => v.group));
    const nodes = q.hasMeta || q.key || q.type === 'scene' ? [] : (await inventory({ in: q.in, type: q.type, name: q.name })).nodes
      .filter((n) => !groups.has(n.id) && !groups.has(n.parent ?? ""))
      .map((n) => ({ id: n.id, type: n.type, name: n.name ?? '', parent: n.parent }));
    const metaMatch = (m: any) => !q.hasMeta || (m && Object.entries(q.hasMeta).every(([k, v]) => v === undefined || m[k] === v));
    const scene = items ? placedItems(views).filter((s) => (!q.in || s.models.includes(q.in) || s.group === q.in || s.composition === q.in) && (!q.name || (s.name ?? s.key).includes(q.name)) && metaMatch(s.meta) && (!q.key || s.key === q.key || s.id === q.key))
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
    // One identity read binds the session and says whose baseline and marks apply.
    const at = await current();
    const { baseline, reported } = historyOf(at);
    const c = await rpc({ op: 'doc_changes', since: baseline ?? at.version });
    // Params and sliders, and a placed component's inputs (a std:slider's drag writes its entity's args.level).
    const values = c.leaves.filter((l) => l.leaf === 'let.value' || l.leaf === 'slider.value' || (l.type === 'entity' && l.leaf.startsWith('args.')))
      .map((l) => (l.type === 'entity' ? { ...l, name: `${l.name ?? l.id}.${l.leaf.slice(5)}` } : l));
    const paramChanges = values.filter((l) => !isOverrides(l.before) && !isOverrides(l.after)).map((l) => ({ id: l.id, name: l.name ?? '', before: l.before, after: l.after }));
    const overrideChanges = values.filter((l) => isOverrides(l.before) || isOverrides(l.after)).map((l) => {
      const b = (isOverrides(l.before) && l.before !== '{}' ? l.before : {}) as Record<string, unknown>;
      const a = (isOverrides(l.after) && l.after !== '{}' ? l.after : {}) as Record<string, unknown>;
      const entries: Record<string, { before: unknown; after: unknown }> = {};
      for (const k of new Set([...Object.keys(a), ...Object.keys(b)])) if (JSON.stringify(a[k]) !== JSON.stringify(b[k])) entries[k] = { before: b[k] ?? null, after: a[k] ?? null };
      return { id: l.id, name: l.name ?? '', entries };
    });
    const groupIds = new Set([...c.leaves.filter(l => l.leaf === 'repeat.omit').map(l => l.id),
      ...c.created.flatMap(m => m.parent ? [m.parent] : [])]);
    const views = (await Promise.all([...groupIds].map(id => sceneViews(false, id)))).flat();
    const byGroup = new Map(views.map(v => [v.group, { model: v.model, models: v.models }]));
    const groups = new Set(byGroup.keys());
    // Drawn items the person deleted (BL-14): their keys in the scene's repeat.omit.
    const list = (v: unknown) => (Array.isArray(v) ? v.map(String) : []);
    const deletedItems = c.leaves.filter((l) => l.leaf === 'repeat.omit' && byGroup.has(l.id)).flatMap((l) => {
      const was = new Set(list(l.before)), now = list(l.after);
      return [...now.filter((k) => !was.has(k)).map((key) => ({ group: l.id, ...byGroup.get(l.id)!, key, restored: false })),
        ...[...was].filter((k) => !now.includes(k)).map((key) => ({ group: l.id, ...byGroup.get(l.id)!, key, restored: true }))];
    });
    const marks = c.created.filter((m) => SHAPES.has(m.type) && !groups.has(m.parent ?? ""));
    const annotations: any[] = [];
    if (marks.length) {
      const pages = new Set(marks.flatMap(m => m.page ? [m.page] : []));
      const items = placedItems((await Promise.all([...pages].map(id => sceneViews(true, id)))).flat());
      const box = await bounds(marks.map(m => m.id));
      const byId = new Map(items.map((s) => [s.id, s]));
      const detail = new Map((await Promise.all(marks.map((m) => readTree({ scope: m.id, depth: 0, leaves: ['stroke.color', 'fill.color', 'text.content'] })))).map((t) => [t.nodes[0].id, t.nodes[0]]));
      for (const m of marks) {
        const b = box[m.id] ?? null;
        // What lies under it (Rust's spatial index), as scene items: a hit inside an item is that item.
        const hits = b && m.page ? await inRect(m.page, b) : [];
        const under = [...new Set(hits.map((h) => h.sceneItem).filter((i): i is string => !!i && byId.has(i)))].map((i) => byId.get(i)!).filter((s): s is typeof s & { bounds: Box } => !!s.bounds);
        // Nearest the mark's centre first: an X over a via names the via before the traces its box also touches.
        const centre = (r: Box) => [(r[0] + r[2]) / 2, (r[1] + r[3]) / 2];
        const away = (r: Box) => { const [a, c] = [centre(b!), centre(r)]; return Math.hypot(a[0] - c[0], a[1] - c[1]); };
        const inside = (r: Box) => { const [x, y] = centre(r); return x >= b![0] && x <= b![2] && y >= b![1] && y <= b![3]; };
        const covers = b ? under.map((s) => ({ s, k: overlap(b, s.bounds) })).filter(({ k }) => k > 0.25)
          .sort((p, q) => Number(inside(q.s.bounds)) - Number(inside(p.s.bounds)) || away(p.s.bounds) - away(q.s.bounds))
          .map(({ s, k }) => ({ id: s.id, model: s.model, models: s.models, key: s.key, kind: s.kind, meta: s.meta, overlap: Math.round(k * 100) / 100 })) : [];
        const target = b ? under.filter((s) => inside(s.bounds) && overlap(b, s.bounds) > 0.25).sort((p, q) => away(p.bounds) - away(q.bounds))[0]?.key ?? null : null;
        const d = detail.get(m.id);
        annotations.push({ id: m.id, type: m.type, composition: m.page ?? null, bounds: b, stroke: d?.leaves?.['stroke.color']?.resolved, fill: d?.leaves?.['fill.color']?.resolved, content: d?.leaves?.['text.content']?.resolved, target, covers });
      }
    }
    // Marks from earlier turns still on the page: they were reported once and not removed.
    const gone = new Set(c.deleted.map((d: { id: string }) => d.id));
    const earlier = [...reported.keys()].filter((id) => !gone.has(id) && !annotations.some((a) => a.id === id));
    const still = earlier.length ? await bounds(earlier) : {};
    const outstanding = earlier.filter((id) => still[id]).map((id) => ({ ...reported.get(id), bounds: still[id] }));
    for (const id of earlier) if (!still[id]) reported.delete(id);
    for (const id of gone) reported.delete(id);
    for (const a of annotations) reported.set(a.id, a);
    return { sinceVersion: c.since, version: c.version, ...(c.gap ? { gap: true } : {}), paramChanges, overrideChanges, deletedItems, annotations, outstanding, deleted: c.deleted, selection: selection() };
  }

  /** The person's changes are measured from here (the harness calls this after each agent turn). */
  async function mark() {
    const at = await current();
    historyOf(at).baseline = at.version;
    return at.version;
  }

  // ---- Writing ---------------------------------------------------------------

  class Tx {
    private intents: Intent[] = [];
    /** The source edits among the intents, checked against the document before planning (`checkEdits`). */
    private edits: PendingEdit[] = [];
    /** Which call wrote each intent, for errors. */
    private calls: string[] = [];
    private refs: Ref[] = [];
    private n = 0;
    private call = '';
    private libraryId: string | Ref | null = null;
    private plotCols = new Map<string, { props: Record<string, unknown>; cols: string[] }>();
    private defs: Map<string, { id: string; inDefaults: Record<string, unknown>; outSpecs: Record<string, string> }>;
    constructor(
      /** The installed document the transaction read, and the only one it may write. */
      private instance: string,
      private types: Map<string, { type: string; dims: '2d' | '3d'; layout?: 'row' | 'column' | 'grid'; parent?: string | null }>,
      libraryId: string | null = null,
      defs: Map<string, { id: string; inDefaults: Record<string, unknown>; outSpecs: Record<string, string> }> = new Map(),
      /** Each code model's scene group (`_ui.size`), this transaction's included. */
      private scenes = new Map<string, string>(),
      /** Every token name `@name` reads: the document's and the built-ins (`iron.tokens()`). */
      private tokenNames: string[] = [],
    ) {
      this.libraryId = libraryId;
      this.defs = defs;
    }
    /** Iron's own input to a code model (`_ui`, code_model_worker.ts): every token's colour in the theme
     *  shown, for `'@name'` scene colours, and the box `size` reads (`ui.size`). As an input, a theme
     *  switch or a resize reruns the model the way any input change does. */
    private uiInput(size?: string) {
      const names = [...new Set(this.tokenNames)];
      const tokens = names.length ? `list(${names.map((t) => `list('${t}', @${t})`).join(', ')})` : 'list()';
      return `record(tokens: ${tokens}${size ? `, size: list(${size}.size.w, ${size}.size.h)` : ''})`;
    }
    defineContext(name: string, spec: { extends?: string; for?: string; rules: Record<string, string | number>[] }) {
      this.begin(`defineContext ${JSON.stringify(name)}`);
      if (!spec || Object.keys(spec).some(k => !['extends','for','rules'].includes(k))) throw Error('defineContext expects {extends?, for?, rules}');
      this.push({op:'context', name, ...spec});
    }
    setViewContext(page: NodeRef, name: string) {
      if (this.typeOf(page) !== 'composition') throw Error('setViewContext needs a composition');
      this.set(page, { 'composition.notation': name });
    }
    /** Make (or recolour) a theme token: '@name' then reads light or dark as the theme shown. */
    token(name: string, o: { light: string; dark: string }) {
      this.begin(`token ${JSON.stringify(name)}`);
      if (!o || typeof o.light !== 'string' || typeof o.dark !== 'string') throw new Error("token: pass { light: '#rrggbb', dark: '#rrggbb' }");
      this.push({ op: 'token', name, light: o.light, dark: o.dark });
      if (!this.tokenNames.includes(name)) this.tokenNames.push(name);
    }
    private ref(type: string, dims?: '2d' | '3d', layout?: 'row' | 'column' | 'grid') {
      const r = new Ref(`$n${++this.n}`, type, dims, layout);
      r.out = (name?: string) => this.out(r, name);
      this.refs.push(r);
      return r;
    }
    private push(...intents: Intent[]) { for (const i of intents) { this.intents.push(i); this.calls.push(this.call); } }
    private begin(call: string) { this.call = call; }
    private id(r: NodeRef) {
      const s = r.toString();
      if (!/^[#$]/.test(s)) throw new Error(`"${s}" is not a node: pass a Ref from this transaction or an id like "#12"`);
      return s;
    }
    private typeOf(r: NodeRef) { return r instanceof Ref ? r.type : this.types.get(r)?.type; }
    private dimsOf(parent: NodeRef): '2d' | '3d' { return parent instanceof Ref ? parent.dims ?? '2d' : this.types.get(parent)?.dims ?? '2d'; }
    private layoutOf(parent: NodeRef | undefined): 'row' | 'column' | 'grid' | undefined {
      if (!parent) return undefined;
      return parent instanceof Ref ? parent.layout : this.types.get(parent)?.layout;
    }
    /** The leaf an input reads, by what the node is. */
    private input(r: NodeRef) {
      const ty = this.typeOf(r);
      const s = this.id(r);
      switch (ty) {
        case 'let': return `${s}${s.startsWith('$') ? '' : '.let.value'}`;
        case 'slider': return `${s}.slider.value`;
        case 'code_model': case 'query': return `get(${s}${s.startsWith('$') ? '' : '.query.value'}, 'data', 0)`;
        case 'accumulate': return `${s}.accumulate.value`;
        case 'token': return `${s}.token.color`;
        default: throw new Error(`input ${s} is a ${ty ?? 'missing node'}; inputs are params, overrides, sliders, clocks, tokens, feeds or other code models`);
      }
    }
    /** A code model's input record, with Iron's `_ui` (`uiInput`) when `ui` is given. */
    private inputs(inputs: Record<string, NodeRef | Out>, ui?: string) {
      const parts = Object.entries(inputs).map(([k, r]) => {
        if (!/^[A-Za-z_]\w*$/.test(k) || k === '_ui' || k === '_kinds') throw new Error(`input name "${k}" must be an identifier (not _ui or _kinds)`);
        return `${k}: ${r instanceof Out ? r.formula : this.input(r)}`;
      });
      if (ui !== undefined) parts.push(`_ui: ${ui}`);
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
    createParam(parent: NodeRef, name: string, value: number | string | boolean, o: { names?: Record<string, number | string>; pace?: number } = {}) {
      this.begin(`createParam ${JSON.stringify(name)}`);
      const r = this.ref('let');
      this.create(parent, 'let', r, { name, value, ...(o.names ? { names: JSON.stringify(o.names) } : {}), ...(o.pace ? { pace: o.pace } : {}) });
      return r;
    }
    /** A text that walks through pages: markdown whose words change what is shown (narrative-panel.md §10). */
    createNarrative(name: string, markdown: string) {
      this.begin(`createNarrative ${JSON.stringify(name)}`);
      const r = this.ref('narrative');
      this.create(null, 'narrative', r, { name });
      this.push({ op: 'narrate', narrative: r.alias, text: markdown });
      return r;
    }
    /** Replace all that a narrative says. */
    setNarrative(narrative: NodeRef, markdown: string) {
      this.begin(`setNarrative ${narrative}`);
      this.push({ op: 'narrate', narrative: narrative.toString(), text: markdown });
    }
    createOverrides(parent: NodeRef, name = 'overrides') {
      this.begin(`createOverrides ${JSON.stringify(name)}`);
      const r = this.ref('let');
      this.create(parent, 'let', r, { name, value: '{}' });
      return r;
    }
    /** The live value of `node` as an input elsewhere (see Ref.out). */
    out(node: NodeRef, name?: string): Out {
      const s = this.id(node);
      switch (this.typeOf(node)) {
        // A feed's frame is read as a model's outputs are.
        case 'code_model': case 'query': {
          const data = `get(${s}${s.startsWith('$') ? '' : '.query.value'}, 'data', record())`;
          return new Out(name ? `get(${data}, '${name}', 0)` : data);
        }
        case 'use':
          if (!name) throw new Error(`${s} is a placed component: name the output, out('value')`);
          return new Out(`${s}.${name}`);
        case 'let': return new Out(`${s}${s.startsWith('$') ? '' : '.let.value'}`);
        case 'slider': return new Out(`${s}.slider.value`);
        case 'accumulate': return new Out(`${s}.accumulate.value`);
        case 'token': return new Out(`${s}.token.color`);
        default: throw new Error(`${s} is a ${this.typeOf(node) ?? 'missing node'}: out() reads placed components, code models, feeds, params and tokens`);
      }
    }
    /** Place a library component (`iron.library.list()`; its inputs from
     *  `iron.library.describe(def)`). An input is a constant, a node (a button's
     *  target), or another node's live value: `model.out('x')`, `slider.out('value')`.
     *  A second place with the same name of the same part in the same parent
     *  is refused with the first's id (`edit::existing_names`); set patches it. */
    place(def: string | Ref, parent: NodeRef, o: PlacementOpts & { inputs?: Record<string, unknown>; overrides?: Record<string, Record<string, unknown>> } = {}) {
      const defRef = def instanceof Ref ? def.toString() : def;
      const defLabel = def instanceof Ref ? (def.defName ?? def.alias) : def.replace(/^std:/, '');
      const opts = normKeys(o as Record<string, unknown>);
      checkRemoved(`place ${defLabel}`, opts, [['w', 'width'], ['h', 'height'], ['fill', 'flexGrow']]);
      const inputs: Record<string, unknown> = { ...((opts.inputs ?? {}) as Record<string, unknown>) };
      const isLayer = PLOT_LAYERS.has(defRef) && this.typeOf(parent) === 'use';
      if (isLayer && !('frame' in inputs)) inputs.frame = this.out(parent, 'frame');
      const hint = inputs.label ?? inputs.dataKey ?? (inputs.high ? `${inputs.low ?? 0}-${inputs.high}` : undefined) ?? inputs.axis;
      const name = (opts.name as string | undefined) ?? (typeof hint === 'string' && hint ? hint : defLabel);
      this.begin(`place ${defLabel} ${JSON.stringify(name)}`);
      const r = this.ref('use', this.dimsOf(parent));
      r.out = (port?: string) => this.out(r, port);
      const props: Record<string, unknown> = {
        name, ...(r.dims === '3d' ? pose3(opts, true) : { x: opts.x ?? 0, y: opts.y ?? 0 }),
        ...(opts.width !== undefined ? { w: opts.width } : {}),
        ...(opts.height !== undefined ? { h: opts.height } : {}),
        ...(isLayer ? { 'layout_item.column': 1, 'layout_item.row': 1, 'layout_item.w': 'fill', 'layout_item.h': 'fill' } : {}),
        ...layoutItemProps(opts, this.layoutOf(parent)),
      };
      // A param given to an input of the document's own components that holds a value is that value, as for a code model. An input of the library can want the node itself (a button's target).
      const holds = (def instanceof Ref ? def : this.defs.get(def))?.inDefaults ?? {}, value = (v: unknown) => v !== null && ['number', 'boolean', 'string'].includes(typeof v);
      for (const [rawKey, given] of Object.entries(inputs)) {
        if (given === undefined) continue;
        const k = camel(rawKey), isParam = given instanceof Ref || (typeof given === 'string' && /^#[\w/~]+$/.test(given)), v = isParam && this.typeOf(given as NodeRef) === 'let' && value(holds[rawKey]) ? this.out(given as NodeRef) : given;
        if (v && typeof v === 'object' && 'bind' in v) throw new Error(`place ${defLabel}: ${rawKey}: { bind } is for the properties of a shape. An input takes a value, a param, or what a part or a program gives out: part.out('name')`);
        const field = r.dims === '3d' && (Object.hasOwn(triples, k) || ['x','y','rot'].includes(k)) ? 'args.' + k : k;
        props[field] = typeof v === 'number' || typeof v === 'boolean' || (typeof v === 'string' && !/^#[\w/~]+$/.test(v)) ? v : bind(formula(v));
      }
      if (defRef === 'std:plot' && 'data' in inputs && !('columns' in inputs)) this.plotCols.set(r.alias, { props, cols: [] });
      if (isLayer) {
        const host = this.plotCols.get(this.id(parent));
        if (host) {
          for (const k of ['dataKey', 'low', 'high']) {
            const col = inputs[k];
            if (typeof col === 'string' && col && !host.cols.includes(col)) host.cols.push(col);
          }
          if (host.cols.length) host.props.columns = bind(formula(host.cols));
        }
      }
      this.push({ op: 'place', def: defRef, in: this.id(parent), id: r.alias, props });
      if (o.overrides) {
        for (const [part, patch] of Object.entries(o.overrides)) this.override(r, part, patch);
      }
      return r as Ref & { out: (name?: string) => Out };
    }
    /** Copy a library or placed component into the document's library under `name` so it can be edited
     *  (`BL-21`). Forking a placed instance rebinds it to the copy while keeping ports, overrides and undo. */
    fork(part: string | Ref, name: string) {
      this.begin(`fork ${part} -> ${JSON.stringify(name)}`);
      const r = this.ref('definition');
      r.defName = name;
      this.push({ op: 'fork', of: part instanceof Ref ? part.toString() : part, name, id: r.alias });
      return r;
    }
    /** Override a child part's input port or template leaf on one placed component instance (`BL-20`). */
    override(of: NodeRef, part: string, props: Record<string, unknown>) {
      this.begin(`override ${of} ${JSON.stringify(part)}`);
      this.push({ op: 'override', of: this.id(of), part, props: formulas(cssProps(props, { three: this.dimsOf(of) === '3d', isUse: true })) });
    }
    private library() {
      if (this.libraryId) return this.libraryId;
      const lib = this.libraryId = this.ref('library');
      this.create(null, 'library', lib, { name: 'library' });
      return lib;
    }
    /** Code in the document's library, which any model, kernel or feed imports by this name (`link.ts`). */
    createModule(name: string, source: string) {
      this.begin(`createModule ${JSON.stringify(name)}`);
      if (/^std:|['"\n]/.test(name) || !name) throw new Error('createModule: a name without quotes that does not begin with std:');
      const m = this.ref('code_model');
      this.create(this.library(), 'code_model', m, { name, model: 'code:js', source });
      return m;
    }
    /** Define a reusable component in the document's library (`BL-20`): typed ports, optional JS kernel,
     *  child parts, and slots. Place with `tx.place(comp, parent, { inputs, overrides })`. */
    defineComponent(name: string, spec: ComponentSpec) {
      this.begin(`defineComponent ${JSON.stringify(name)}`);
      const library = this.library();
      const dims = spec.dims ?? '2d', three = dims === '3d';
      const def = this.ref('definition', dims);
      def.defName = name;
      def.inDefaults = {};
      def.outSpecs = {};
      if (spec.width !== undefined || spec.height !== undefined) def.defaultSize = [spec.width ?? 0, spec.height ?? 0];
      const body: Intent[] = [];
      const tmplChildren: Intent[] = [];
      const links: [string, string][] = [];
      const inAliases = new Map<string, string>();
      const outNodes = new Map<string, Intent>();
      const toSlot = (v: unknown) => (typeof v === 'number' || typeof v === 'boolean' || (typeof v === 'string' && !/^#[\w/~]+$/.test(v)) ? v : bind(formula(v)));
      for (const [k, raw] of Object.entries(spec.inputs ?? {})) {
        const p: PortSpecDef = raw && typeof raw === 'object' && 'default' in (raw as object) ? (raw as PortSpecDef) : { default: raw };
        const pr = this.ref('port_spec');
        inAliases.set(k, pr.alias);
        def.inDefaults[k] = p.default;
        body.push(inputPort(k, toSlot(p.default), {
          id: pr.alias, ...(p.type ? { datatype: p.type } : {}), ...(p.group ? { group: p.group } : {}), ...(p.show ? { show: p.show } : {}), ...(p.names ? { names: JSON.stringify(p.names) } : {}), ...(p.pace ? { pace: p.pace } : {}),
        }));
      }
      for (const [k, dtype] of Object.entries(spec.outputs ?? {})) {
        const pr = this.ref('port_spec');
        def.outSpecs[k] = pr.alias;
        const node = outputPort(k, 0, { id: pr.alias, ...(dtype ? { datatype: dtype } : {}) });
        outNodes.set(k, node);
        body.push(node);
      }
      const tmplRef = this.ref('template', dims);
      const tmplIntent: Intent = {
        type: 'template', id: tmplRef.alias,
        props: { notation: 'free', dims, ...(spec.width !== undefined || spec.height !== undefined ? { 'size.w': spec.width ?? 0, 'size.h': spec.height ?? 0 } : {}) },
        children: tmplChildren,
      };
      const parentKids = new Map<string, Intent[]>([[tmplRef.alias, tmplChildren]]);
      const addTmpl = (parent: NodeRef, node: Intent, r: Ref) => {
        const list = parentKids.get(parent.toString());
        if (!list) throw new Error(`defineComponent ${name}: parent ${parent} is not inside this component's template`);
        list.push(node);
        const kids: Intent[] = [];
        node.children = kids;
        parentKids.set(r.alias, kids);
      };
      const makeKernel = (o: { name?: string; inputs?: Record<string, NodeRef | Out>; source: string; draw?: boolean }) => {
        const m = this.ref('code_model');
        // A kernel that reads the box (c.size) runs per picture, in the template, so each reads the box
        // its own picture was given (a stretch, a flexGrow), as std:plot's does; one that only reads ports
        // runs once for the instance, where output ports can read its data.
        const sized = !!def.defaultSize && Object.values(o.inputs ?? {}).some((v) => v instanceof Out && v.formula.includes(`${tmplRef.alias}.size`));
        (sized ? tmplChildren : body).push(kernel(m.alias, o.source, {
          name: o.name ?? 'kernel', initial: bind('record(data: record(), scene: list())'),
          input: this.inputs(o.inputs ?? {}, this.uiInput(sized ? tmplRef.alias : undefined)),
        }));
        if (o.draw !== false) {
          const sg = this.ref('group', dims);
          tmplChildren.push(repeat(sg.alias, `get(${m.alias}, 'scene', list())`, { name: `${name} scene`, ...(three ? {} : { x: 0, y: 0 }), 'repeat.max': 5000, 'affords.style': 'select: through' }, drawn(three ? '3d' : '2d')));
        }
        return m;
      };
      if (spec.kernel) {
        const kIn: Record<string, Out> = Object.fromEntries([...inAliases].map(([k, alias]) => [k, new Out(alias)]));
        const kRef = makeKernel({ name: 'kernel', inputs: kIn, source: spec.kernel });
        for (const [k, node] of outNodes) (node.props as Record<string, unknown>).signal = bind(kRef.out(k).formula);
      }
      for (const sName of spec.slots ?? []) {
        const sr = this.ref('group', dims);
        addTmpl(tmplRef, { type: 'group', id: sr.alias, props: { name: sName, x: 0, y: 0, 'slot.name': sName } }, sr);
      }
      const addBox = (parent: NodeRef, boxName: string, o: Record<string, unknown>, layout: 'row' | 'column' | 'grid', mode: Record<string, unknown>) => {
        const r = this.ref('group', undefined, layout);
        addTmpl(parent, { type: 'group', id: r.alias, props: boxProps(boxName, o, mode, this.layoutOf(parent)) }, r);
        return r;
      };
      const builder: ComponentBuilder = {
        root: tmplRef,
        repeat: (parent, each, build, options = {}) => {
          const row = this.ref('group', dims);
          const props = { name: options.name ?? 'rows', ...(options.key ? { 'repeat.key': bind(options.key) } : {}) };
          addTmpl(parent, repeat(row.alias, each.formula, props, []), row);
          build(row, new Out(row.alias+'.repeat.item'), new Out(row.alias+'.repeat.index'));
          return row;
        },
        in: (p) => { const a = inAliases.get(p); if (!a) throw new Error(`defineComponent ${name}: no input port ${JSON.stringify(p)}`); return new Out(a); },
        size: { width: new Out(`${tmplRef.alias}.size.w`), height: new Out(`${tmplRef.alias}.size.h`) },
        stack: (a, b) => {
          const [parent, raw] = a instanceof Ref ? [a, b ?? {}] : [tmplRef, a ?? {}];
          const opts = normKeys(raw as Record<string, unknown>), [dir, mode] = stackMode(opts);
          return addBox(parent, (opts.name as string | undefined) ?? dir, opts, dir, mode);
        },
        grid: (a, b) => {
          const [parent, raw] = a instanceof Ref ? [a, b!] : [tmplRef, a];
          const opts = normKeys(raw as Record<string, unknown>);
          return addBox(parent, (opts.name as string | undefined) ?? 'grid', opts, 'grid', gridMode(opts));
        },
        slot: (a, b) => {
          const [parent, sName] = a instanceof Ref ? [a, b ?? 'default'] : [tmplRef, a ?? 'default'];
          const sr = this.ref('group', dims);
          addTmpl(parent, { type: 'group', id: sr.alias, props: { name: sName, x: 0, y: 0, 'slot.name': sName } }, sr);
          return sr;
        },
        mesh: (p, o) => builder.node(p, 'mesh', o),
        group: (p, o) => builder.node(p, 'group', o),
        line3: (p, o) => builder.node(p, 'line3', o),
        light: (p, o) => builder.node(p, 'light', o),
        node: (parent, type, props = {}) => {
          const nr = this.ref(type, dims);
          addTmpl(parent, componentNode(type, { ...formulas(cssProps(props, { three, parentLayout: this.layoutOf(parent) })), id: nr.alias }), nr);
          return nr;
        },
        place: (childDef, parent, o = {}) => {
          const opts = normKeys(o as Record<string, unknown>);
          const meta = childDef instanceof Ref
            ? { id: childDef.toString(), inDefaults: childDef.inDefaults ?? {}, outSpecs: childDef.outSpecs ?? {}, size: childDef.defaultSize, label: childDef.defName ?? childDef.alias }
            : (() => { const found = this.defs.get(childDef); if (!found) throw new Error(`defineComponent ${name}: unknown child component ${JSON.stringify(childDef)}`); return { ...found, size: undefined as [number, number] | undefined, label: childDef }; })();
          const partName = (opts.name as string | undefined) ?? meta.label, eRef = this.ref('entity'), uRef = this.ref('use', dims);
          const eProps: Record<string, unknown> = { name: partName, 'instance.def': meta.id, 'instance.mode': 'linked' };
          const given = (opts.inputs ?? {}) as Record<string, unknown>;
          for (const [k, defVal] of Object.entries(meta.inDefaults)) eProps[`args.${k}`] = toSlot(k in given ? given[k] : defVal);
          for (const [k, v] of Object.entries(given)) if (!(k in meta.inDefaults) && v !== undefined) eProps[`args.${camel(k)}`] = toSlot(v);
          body.push({ type: 'entity', id: eRef.alias, props: eProps });
          const bw = opts.width ?? meta.size?.[0], bh = opts.height ?? meta.size?.[1];
          addTmpl(parent, { type: 'use', id: uRef.alias, props: { name: partName, notation: 'free', ...(three ? formulas(pose3(opts)) : { x: opts.x ?? 0, y: opts.y ?? 0 }), ...(bw !== undefined ? { 'size.w': bw } : {}), ...(bh !== undefined ? { 'size.h': bh } : {}), ...layoutItemProps(opts, this.layoutOf(parent)) } }, uRef);
          links.push([uRef.alias, eRef.alias]);
          uRef.out = (port?: string) => { if (!port) throw new Error(`child part ${partName}: name the output port`); const specId = meta.outSpecs[port]; return new Out(specId ? `${eRef.alias}/${specId}.port.signal` : `${eRef.alias}.${port}`); };
          return uRef;
        },
        kernel: makeKernel,
        output: (outName, val) => { const node = outNodes.get(outName); if (!node) throw new Error(`defineComponent ${name}: declare output ${JSON.stringify(outName)} first`); (node.props as Record<string, unknown>).signal = bind(val.formula); },
      };
      if (spec.build) spec.build(builder);
      body.push(tmplIntent);
      this.push({ op: 'create', in: this.id(library), id: def.alias, ...definition(name, body) });
      for (const [from, to] of links) this.push({ op: 'link', from, to, rel: 'figures' });
      this.defs.set(name, { id: def.alias, inDefaults: def.inDefaults, outSpecs: def.outSpecs });
      return def;
    }
    /** A code model: `source` calls defineModel (live-prompt.ts); its scene is drawn in `parent`'s composition. */
    createCodeModel(parent: NodeRef, o: BoxOpts & { name: string; inputs?: Record<string, NodeRef | Out>; source: string }) {
      this.begin(`createCodeModel ${JSON.stringify(o.name)}`);
      const opts = normKeys(o as Record<string, unknown>);
      checkRemoved('createCodeModel', opts, [['w', 'width'], ['h', 'height'], ['fill', 'flexGrow']]);
      const m = this.ref('code_model');
      const s = this.ref('group');
      const flat = this.dimsOf(parent) !== '3d';
      this.scenes.set(m.alias, s.alias);
      this.create(parent, 'code_model', m, { name: o.name, model: 'code:js', debounce: 0, source: o.source, initial: bind('record(scene: list())'), input: this.inputs(o.inputs ?? {}, this.uiInput(flat ? s.alias : undefined)) });
      // Presses go through the group to the item under them; x/y gives it Transform2d so stacks/grids place it.
      // In 2D its box (size.w/h, 0: the size it returns) is what a stack or grid sizes, and what ui.size reads.
      this.create(parent, 'group', s, {
        name: `${o.name} scene`, ...(flat ? { x: opts.x ?? 0, y: opts.y ?? 0 } : {}), 'repeat.each': bind(`get(${m.alias}, 'scene', list())`), 'repeat.max': 5000, 'affords.style': 'select: through',
        ...(flat ? { 'size.w': opts.width ?? 0, 'size.h': opts.height ?? 0, ...layoutItemProps(opts, this.layoutOf(parent)) } : {}),
      }, drawn(flat ? '2d' : '3d'));
      return m;
    }
    /** A Model that goes on giving frames (feeds.ts): `source` calls defineFeed. Never drawn: something reads its outputs. */
    createFeed(parent: NodeRef, o: { name: string; inputs?: Record<string, NodeRef | Out>; source: string }) {
      this.begin(`createFeed ${JSON.stringify(o.name)}`);
      const m = this.ref('query');
      this.create(parent, 'query', m, { name: o.name, model: FEED, debounce: 0, source: o.source, initial: bind('record(data: record())'), input: this.inputs(o.inputs ?? {}) });
      return m;
    }
    /** Points drawn straight from an output that is a Float32Array of XY pairs, which the graphics card gets as it is. */
    createPoints(parent: NodeRef, o: { name: string; xy: Out; diameter?: number; color?: string; opacity?: number; x?: number; y?: number }) {
      if (!(o.xy instanceof Out)) throw new Error("createPoints: xy is a feed's or a model's output: feed.out('xy')");
      const xy = o.xy.formula;
      // Nothing is there before the first frame, and what is no Float32Array is an error of the shape's.
      return this.createNode(parent, 'path', {
        name: o.name, x: o.x ?? 0, y: o.y ?? 0, d: new Out(`kind(${xy}) == 'number' ? '' : len(${xy}) == 0 ? '' : record(dots: ${xy})`),
        'fill.opacity': 0, 'stroke.color': o.color ?? '@ink', 'stroke.width': o.diameter ?? 3, 'appearance.opacity': o.opacity ?? 1,
      });
    }
    setCodeModel(id: NodeRef, o: { source?: string; inputs?: Record<string, NodeRef | Out>; rev?: string }) {
      this.begin(`setCodeModel ${id}`);
      if (o.rev !== undefined && typeof o.source !== 'string') throw new Error('setCodeModel: rev guards a source replacement; pass source with it');
      if (typeof o.source === 'string' && !id.toString().startsWith('$')) {
        if (o.rev !== undefined) this.push({ op: 'sourceRev', id: this.id(id), rev: String(o.rev) });
        this.edits.push({ kind: 'replace', id: this.id(id), source: o.source, rev: o.rev, call: this.call });
      }
      const scene = this.scenes.get(id.toString());
      this.push({ op: 'set', id: this.id(id), props: { source: o.source, ...(o.inputs ? { input: this.inputs(o.inputs, this.typeOf(id) === 'query' ? undefined : this.uiInput(scene)) } : {}) } });
    }
    /** Splice one unique literal match of a model's or kernel's source. With `rev` (from iron.source),
     *  the whole commit is refused if that source changed since it was read. */
    editModel(id: string, old: string, replacement: string, o: { rev?: string } = {}) {
      this.begin(`editModel ${id}`);
      if (typeof old !== 'string' || typeof replacement !== 'string') throw new Error('editModel(id, old, replacement): old and replacement are strings');
      const node = this.id(String(id));
      if (o?.rev !== undefined) this.push({ op: 'sourceRev', id: node, rev: String(o.rev) });
      this.edits.push({ kind: 'edit', id: node, old, new: replacement, rev: o?.rev, call: this.call });
      this.push({ op: 'editModel', id: node, old, new: replacement });
    }
    /** The source edits applied to the sources as the document holds them now: diffs, or every problem. */
    private async checkSources(): Promise<{ diffs: import('./source-workspace').SourceDiff[] } | { errors: string[] } | null> {
      const edits = this.edits.filter((e) => !e.id.startsWith('$'));
      if (!edits.length) return null;
      const { entries } = await sourceEntries();
      return checkEdits(edits, new Map(entries.map((e) => [e.id, e])));
    }
    setParam(id: NodeRef, value: number | string | boolean) {
      this.begin(`setParam ${id}`);
      const ty = this.typeOf(id);
      this.push({ op: 'set', id: this.id(id), props: { [ty === 'slider' ? 'slider.value' : ty === 'use' ? 'level' : 'let.value']: value } });
    }
    /** Replace an overrides record's entries as a constant record (`{}` clears it). */
    setOverrides(id: NodeRef, entries: Record<string, Record<string, number>>) {
      this.begin(`setOverrides ${id}`);
      const isPlain = (v: unknown): v is Record<string, unknown> => typeof v === 'object' && v !== null && !Array.isArray(v) && [Object.prototype, null].includes(Object.getPrototypeOf(v));
      const checkKey = (k: string, what: string) => { if (!k || k.length > 1024 || /[\x00-\x1f\x7f]/.test(k) || k === '__proto__' || k === 'prototype' || k === 'constructor') throw new Error(`setOverrides: invalid ${what} ${JSON.stringify(k)}`); };
      if (!isPlain(entries)) throw new Error('setOverrides: entries must be an object');
      const clean: Record<string, Record<string, number>> = Object.create(null);
      for (const [k, raw] of Object.entries(entries)) {
        checkKey(k, 'item key');
        if (!isPlain(raw)) throw new Error(`setOverrides: entry ${JSON.stringify(k)} must be an object of numeric fields`);
        const fields: Record<string, number> = Object.create(null);
        for (const [f, v] of Object.entries(raw)) {
          checkKey(f, 'field name');
          if (typeof v !== 'number' || !Number.isFinite(v)) throw new Error(`setOverrides: ${JSON.stringify(k)}.${JSON.stringify(f)} must be a finite number`);
          fields[f] = v === 0 ? 0 : v;
        }
        clean[k] = fields;
      }
      this.push({ op: 'set', id: this.id(id), props: { 'let.value': { record: clean } } });
    }
    createNode(parent: NodeRef, type: string, props: Record<string, unknown> = {}) {
      this.begin(`createNode ${type}`);
      const r = this.ref(type, type === 'composition' ? ((props.dims as '2d' | '3d') ?? '2d') : this.dimsOf(parent));
      const fields = cssProps(props, { three: r.dims === '3d', parentLayout: this.layoutOf(parent) });
      // Uncoloured text takes the theme's ink, as CSS text takes the colour scheme's.
      if (type === 'text' && fields['fill.color'] === undefined) fields['fill.color'] = '@ink';
      this.create(parent, type, r, formulas(fields));
      return r;
    }
    set(id: NodeRef, props: Record<string, unknown>) {
      this.begin(`set ${id}`);
      const parentId = id instanceof Ref ? undefined : this.types.get(id)?.parent ?? undefined;
      const type = this.typeOf(id);
      // An entity has component arguments only. Even width and padding are port names here.
      const fields = type === 'entity' ? props : cssProps(props, { three: this.dimsOf(id) === '3d', isUse: type === 'use', parentLayout: this.layoutOf(parentId) });
      this.push({ op: 'set', id: this.id(id), props: formulas(fields) });
    }
    delete(id: NodeRef) { this.begin(`delete ${id}`); this.push({ op: 'delete', id: this.id(id) }); }
    reparent(id: NodeRef, parent: NodeRef) { this.begin(`reparent ${id}`); this.push({ op: 'reparent', id: this.id(id), in: this.id(parent) }); }
    camera(parent: NodeRef, options: { name: string; position: number[]; rotation?: number[]; fov?: number; aspect?: number }) {
      const { name, position, rotation = [0, 0, 0], fov = 0.8, aspect = 1.5 } = options;
      if (![position, rotation].every(vector => vector.length === 3 && vector.every(Number.isFinite)) ||
          !(fov > 0 && fov < Math.PI && aspect > 0 && Number.isFinite(aspect))) throw new Error('camera: expected finite XYZ, 0 < fov < π and positive aspect');
      this.begin(`camera ${name}`);
      const camera = this.ref('camera', '3d');
      this.create(parent, 'camera', camera, { name, ...pose3({ position, rotation }), 'camera.fov': fov, 'camera.aspect': aspect });
      return camera;
    }
    embed(parent: NodeRef, source: NodeRef, o: PlacementOpts & { view?: keyof typeof VIEWS; camera?: NodeRef } = {}) {
      if (o.camera && o.view) throw new Error('embed: choose a camera or an orbit preset, not both');
      const opts = normKeys(o as Record<string, unknown>);
      checkRemoved('embed', opts, [['w', 'width'], ['h', 'height'], ['fill', 'flexGrow']]);
      this.begin('embed');
      const r = this.ref('embed', this.dimsOf(parent));
      const [yaw, pitch] = VIEWS[(opts.view as keyof typeof VIEWS | undefined) ?? 'iso'];
      this.create(parent, 'embed', r, {
        name: opts.name ?? 'view', source: this.id(source),
        ...(r.dims === '3d' ? pose3(opts) : { x: opts.x ?? 0, y: opts.y ?? 0 }),
        w: opts.width ?? 480, h: opts.height ?? 360,
        ...(o.camera ? { 'embed_camera.camera': this.id(o.camera) } : { 'orbit.yaw': yaw, 'orbit.pitch': pitch }),
        ...layoutItemProps(opts, this.layoutOf(parent)),
      });
      return r;
    }
    /** A flex row or column that lays out what is placed in it, in order, `gap` apart (the
     *  children's own x and y are ignored). A width fixes it, and children with `flexGrow: 1`
     *  share what is left. Stacks nest. */
    stack(parent: NodeRef, o: BoxOpts & { flexDirection?: 'row' | 'column'; gap?: number; padding?: Padding; alignItems?: Align; justifyContent?: Justify } = {}) {
      const opts = normKeys(o as Record<string, unknown>);
      checkRemoved('stack', opts, [['dir', 'flexDirection'], ['pad', 'padding'], ['align', 'alignItems'], ['justify', 'justifyContent'], ['w', 'width'], ['h', 'height'], ['fill', 'flexGrow']]);
      const [dir, mode] = stackMode(opts);
      return this.box(parent, (opts.name as string | undefined) ?? dir, opts, dir, mode);
    }
    /** A CSS grid: what is placed in it flows into `gridTemplateColumns` (a count of equal columns,
     *  or tracks like '280px 1fr'), row by row, `gap` apart. */
    grid(parent: NodeRef, o: BoxOpts & { gridTemplateColumns: number | string; gridTemplateRows?: string; gap?: number; rowGap?: number; padding?: Padding; alignItems?: Align; justifyContent?: Justify }) {
      const opts = normKeys(o as Record<string, unknown>);
      checkRemoved('grid', opts, [['columns', 'gridTemplateColumns'], ['rows', 'gridTemplateRows'], ['pad', 'padding'], ['align', 'alignItems'], ['justify', 'justifyContent'], ['w', 'width'], ['h', 'height'], ['fill', 'flexGrow']]);
      return this.box(parent, (opts.name as string | undefined) ?? 'grid', opts, 'grid', gridMode(opts));
    }
    private box(parent: NodeRef, name: string, o: Record<string, unknown>, layout: 'row' | 'column' | 'grid', mode: Record<string, unknown>) {
      this.begin(`${mode['layout.mode']} ${JSON.stringify(name)}`);
      const r = this.ref('group', undefined, layout);
      this.create(parent, 'group', r, boxProps(name, o, mode, this.layoutOf(parent)));
      return r;
    }

    async plan() {
      const checked = await this.checkSources();
      if (checked && 'errors' in checked) return { ok: false, version: await version(), errors: checked.errors };
      live();
      const r = await host.command({ op: 'tx_plan', instance: this.instance, intents: this.intents });
      live();
      return checked && r.ok ? { ...r, sources: checked.diffs } : r;
    }
    /** `tx_apply`'s errors, each named by the call that wrote its intent. */
    private say(errors: { op?: number | null; message: string }[]) {
      const say = (m: string) => m.replace(/\$n(\d+)/g, 'the node made by call #$1');
      return [...new Set(errors.map((e) => say(e.op === null || e.op === undefined ? e.message : `${this.calls[e.op] ?? `intent ${e.op}`}: ${e.message}`)))];
    }
    /** The intents, with what the agent read of each narrative it writes anew: another by now is refused, and one it did not read since it wrote it. */
    private async asRead() {
      const { texts } = historyOf(await bound()), told = new Set<string>(), unread: string[] = [];
      const intents = this.intents.map((i) => {
        // By its name it is the one that was read, if others are called so too.
        const [read, more] = i.op === 'narrate' ? [...texts].filter(([id, t]) => id === i.narrative || t.name === i.narrative) : [];
        if (more) { unread.push(`${i.narrative}, one of several of that name,`); return i; }
        // One that is made here, or written twice here, is nobody else's.
        if (!read && i.op === 'narrate' && !this.refs.some((r) => r.alias === i.narrative)) unread.push(String(i.narrative));
        if (!read) return i;
        if (told.has(read[0])) return { ...i, narrative: read[0] };
        told.add(read[0]);
        return { ...i, narrative: read[0], was: read[1].markdown };
      });
      return unread.length ? { errors: unread.map((n) => `setNarrative ${n}: read it first, const { id, markdown } = await iron.narrative(…), and pass that back changed, by its id. Someone may have written in it since you did, and its steps have ids`) } : { intents, told };
    }
    /** Apply once in a throwaway worker. Preview aliases never bind live refs. */
    async preview(o: { composition?: NodeRef; theme?: 'light' | 'dark'; shots?: ({ source: NodeRef; narrative?: NodeRef; step?: number } & Pick<CaptureOptions, 'region' | 'density' | 'theme'>)[]; width?: number; height?: number }) {
      if (!!o?.composition === (o?.shots !== undefined)) throw new Error('preview: pass { composition } or { shots }');
      if (o.shots && o.theme !== undefined) throw new Error('preview: give each shot its theme');
      const texts = await this.asRead();
      if ('errors' in texts) return { ok: false, version: await version(), errors: texts.errors };
      const common = { intents: JSON.stringify(texts.intents), width: o.width, height: o.height };
      const checked = await this.checkSources();
      if (checked && 'errors' in checked) return { ok: false, version: await version(), errors: checked.errors };
      const sources = checked ? { sources: checked.diffs } : {};
      await ready();
      const r = await host.preview(o.composition
        ? { ...common, composition: String(o.composition), ...(o.theme !== undefined ? { theme: o.theme } : {}) }
        : { ...common, shots: o.shots!.map(({ narrative, ...s }) => ({ ...s, source: String(s.source), ...(narrative !== undefined ? { narrative: String(narrative) } : {}) })) });
      // Preserve an explicit cancellation without attaching any obsolete shots.
      if (ctx.signal?.aborted && !r.ok && r.errors?.length)
        return { ok: false, version: r.version, errors: this.say(r.errors) };
      // A preview of a replaced document is not this run's to show.
      live();
      const attach = (shot: Omit<PreviewAnswer, 'shots' | 'version'>) => {
        if (!shot.ok) return { ok: false, errors: this.say(shot.errors ?? [{ message: 'preview failed' }]) };
        if (shot.image) ctx.images.push(shot.image);
        return shot.frame ? { ...shot, frame: presented(shot.frame) } : shot;
      };
      if ('shots' in r) return { ok: r.ok, version: r.version, shots: r.shots.map(attach), ...(r.errors ? { errors: this.say(r.errors) } : {}), ...sources };
      return { ...attach(r), version: r.version, ...sources };
    }
    async commit(label = 'agent script', expectVersion?: number) {
      if (!this.intents.length) return { ok: true, version: await version(), ids: {} };
      // Caught here with lines; the planner checks the same again, atomically, with any revisions.
      const checked = await this.checkSources();
      if (checked && 'errors' in checked) return { ok: false, errors: checked.errors, version: await version() };
      const sources: { sources?: unknown; stepsWithoutWords?: string[] } = checked ? { sources: checked.diffs } : {};
      live();
      const texts = await this.asRead();
      if ('errors' in texts) return { ok: false, version: await version(), errors: texts.errors };
      const { intents, told } = texts;
      const r = await host.command({ op: 'tx_apply', instance: this.instance, request: { label, intents, expect_version: expectVersion ?? null } });
      // It is another now, and so is what the agent thinks of it.
      if (r.ok) for (const id of told) historyOf(await bound()).texts.delete(id);
      if (!r.ok) return { ok: false, errors: this.say(r.errors ?? [{ message: r.error ?? 'rejected' }]), version: r.version };
      const ids: Record<string, string> = {};
      for (const ref of this.refs) { ref.id = r.aliases?.[ref.alias]; if (ref.id) ids[ref.alias] = ref.id; }
      this.intents = [];
      this.calls = [];
      this.edits = [];
      if (r.silent) sources.stepsWithoutWords = r.silent;
      // The write succeeded. Observations of another instance are discarded without
      // telling the caller to retry an already committed transaction. Peer edits
      // to the same instance keep the feedback, labelled with the version observed.
      const stale = { ok: true, version: r.version, stale: true, codeModels: [], timedOut: false, ...sources };
      const replaced = () => ctx.signal?.aborted;
      try {
        const readiness = await waitForModels(host, r.models, 10000, ctx.signal);
        if (replaced()) return stale;
        const layout = readiness.timedOut ? null : await layoutReport(r.layout_pages, readiness);
        const parts = await partsWanted(readiness.codeModels);
        // Read after the observations, so they reflect no edit later than `observedVersion`.
        const now = await identify();
        if (now.instance !== this.instance) return stale;
        wrote(now, r.version, layout);
        return { ok: true, version: r.version, observedVersion: now.version, ...readiness, ...(layout ? { layout } : {}), ...(parts.length ? { parts } : {}), ...sources };
      } catch (error) {
        if (replaced() || error instanceof DocumentReplaced) return stale;
        throw error;
      }
    }
  }

  /** The programs that draw a whole page out of many params of their own: from outside such a page is one thing (the guide's PARTS). */
  async function partsWanted(ran: { id: string; sceneItems: number }[]): Promise<string[]> {
    const draws = new Set(ran.filter((m) => m.sceneItems > 0).map((m) => m.id));
    if (!draws.size) return [];
    const models = (await inventory({ type: 'code_model' })).nodes, lets = (m: NodeDto) => (m.inputs ?? []).filter((i) => i.source?.type === 'let'), readers = new Map<string, number>();
    for (const m of models) for (const id of new Set(lets(m).map((i) => i.source!.id))) readers.set(id, (readers.get(id) ?? 0) + 1);
    return models.filter((m) => draws.has(m.id) && m.page && m.parent === m.page).flatMap((m) => {
      const own = lets(m).filter((i) => readers.get(i.source!.id) === 1).map((i) => i.name);
      return own.length < 6 ? [] : [`${m.name || m.id} draws its page as one program, out of ${own.length} params that no other uses (${own.slice(0, 6).join(', ')}${own.length > 6 ? ', …' : ''}). Nobody can take hold of what it draws by a name. Make the things on the page parts, each with its own settings (PARTS in the guide)`];
    });
  }

  /** What each 2D page's layout gets wrong, as the person's view shows it (BL-16): overlapping
   *  texts, texts running past their container, what runs past the view's edge, a large empty part
   *  of the view. Only pages with a finding. */
  async function layoutReport(affected?: Record<string, string>, commit?: { timedOut: boolean }): Promise<Record<string, unknown> | null> {
    const out: Record<string, unknown> = {};
    const targets = affected ? Object.entries(affected).map(([id, name]) => ({ id, name })) : await pages();
    for (const c of targets) {
      if (commit) {
        const result = await waitForModels(host, c.id, 10_000, ctx.signal);
        if (result.timedOut) { commit.timedOut = true; break; }
      } else await readyModels(c.id);
      const r = await spatial({ in: c.id, report: VIEW });
      if (r.overlapCount || r.clippedCount || r.pastEdge?.length || r.largestEmpty) out[`${c.name ?? c.id} (${c.id})`] = r;
    }
    return Object.keys(out).length ? out : null;
  }
  /** The 2D pages with something on them: what the layout report and `iron.verify` look at. */
  async function pages() {
    return (await inventory({ type: 'composition', leaves: ['composition.dims'] })).nodes
      .filter((c) => c.leaves?.['composition.dims']?.resolved !== '3d' && c.childCount > 0);
  }

  /** The final check after the last edit (`iron.verify`): each 2D page (or `page`) captured at exactly
   *  the presentation frame, with the layout report for that frame, what runs past it and which code
   *  model's item that is, and whether the picture is blank. Recorded only if no edit landed meanwhile. */
  async function verify(page?: string) {
    ctx.verified = null;
    const at = await current();
    const comps = await pages();
    const names = new Map(comps.map((c) => [c.id, c.name || c.id]));
    const ids = page === undefined ? comps.map((c) => c.id) : [String(page)];
    const out: Record<string, unknown>[] = [];
    if (!ids.length) return { ok: false, version: at.version, pages: out, next: 'No non-empty 2D pages to verify. Use iron.capture for 3D compositions.' };
    // Layout reports identify drawn leaves, which can be children of the scene item.
    const ownerOf = async (id: string) => {
      const node = (await readTree({ scope: id, depth: 0, leaves: [] })).nodes[0];
      const item = node?.owners?.find(o => o.kind === 'item' && o.models?.length);
      return item?.kind === 'item' ? { model: item.model, key: item.key } : {};
    };
    const versions = new Set<number>([at.version]);
    for (const id of ids) {
      const { node: _node, frame, pixels, version: shot, ...image } = await host.picture(id, { region: PRESENTATION });
      live();
      if (frame?.dims !== '2d') throw new Error(`verify: ${id} is not a 2D page; look at a 3D composition with iron.capture`);
      if (shot !== undefined) versions.add(shot);
      ctx.images.push(image);
      const report = await spatial({ in: frame.composition, report: VIEW }) as LayoutReport & Record<string, any>;
      // What runs past the frame, each example located: its bounds and the code model and key that draw it.
      const edges = (report.pastEdge ?? []) as { side: string; by: number; items: number; examples: string[] }[];
      const located = edges.length ? await bounds([...new Set(edges.flatMap((p) => p.examples.map((e) => e.split(' ')[0])))]) : {};
      const past = await Promise.all(edges.map(async (p) => {
        const examples = await Promise.all(p.examples.map(async (e) => {
          const [id, ...rest] = e.split(' ');
          const text = rest.join(' ').replace(/^"|"$/g, '');
          return { id, ...(text ? { text } : {}), bounds: located[id] ?? null, ...(await ownerOf(id)) };
        }));
        const limit = { left: 'x ≥ 0', top: 'y ≥ 0', right: `x ≤ ${PRESENTATION[2]}`, bottom: `y ≤ ${PRESENTATION[3]}` }[p.side] ?? '';
        return { side: p.side, by: p.by, items: p.items, examples, fix: `${p.items} item(s) end ${p.by} px past the ${p.side} edge: keep them within ${limit}, shrink or rearrange the page` };
      }));
      const blank = !!pixels?.uniform;
      const problems = [blank && 'blank', past.length && 'past the frame', report.clippedCount && 'clipped text', report.overlapCount && 'overlapping text'].filter(Boolean) as string[];
      out.push({
        page: names.get(frame.composition) ?? frame.composition, id: frame.composition, ok: !problems.length, ...(problems.length ? { problems } : {}),
        image, frame: presented(frame), pixels,
        ...(past.length ? { outside: past } : {}),
        ...(report.clippedCount ? { clippedTexts: report.clippedTexts, clippedCount: report.clippedCount } : {}),
        ...(report.overlapCount ? { overlappingTexts: report.overlappingTexts, overlapCount: report.overlapCount } : {}),
        ...(report.largestEmpty ? { largestEmpty: report.largestEmpty } : {}),
      });
    }
    const now = await current();
    versions.add(now.version);
    if (versions.size > 1) {
      return { ok: false, stale: true, version: now.version, pages: out, next: 'The document changed while verifying: run iron.verify() again.' };
    }
    const failing = out.filter((p) => !p.ok).map((p) => String(p.page));
    ctx.verified = { version: now.version, ok: !failing.length, failing };
    return { ok: !failing.length, version: now.version, frame: PRESENTATION, pages: out,
      ...(failing.length ? { next: 'Fix what each failing page reports, commit, then run iron.verify() again.' } : {}) };
  }
  /** `{ formula }` props (the raw escape hatch) as the intent's `{ bind }`. */
  const formulas = (props: Record<string, unknown>) => Object.fromEntries(Object.entries(props).map(([k, v]) =>
    [k, v instanceof Out ? bind(v.formula) : v instanceof Ref ? (v.id ?? bind(`${v.alias}.node`)) : v && typeof v === 'object' && 'formula' in (v as object) ? bind((v as { formula: string }).formula) : v]));

  /** The node types, library root, and existing definitions' port metadata the transaction needs. */
  async function txMeta() {
    const out = new Map<string, { type: string; dims: '2d' | '3d'; layout?: 'row' | 'column' | 'grid'; parent?: string | null }>();
    const [data, theme] = await Promise.all([
      inventory({ types: ['composition', 'group', 'mesh', 'line3', 'camera', 'light', 'empty', 'embed', 'library', 'definition', 'port_spec', 'let', 'slider', 'query', 'code_model', 'accumulate', 'use', 'entity', 'token'],
        // Identifying a model's group needs its binding. Resolving repeat.each
        // would copy all live point coordinates across the bridge on every tx.
        leaves: ['composition.dims', 'layout.mode', 'port.dir', 'port.signal', 'repeat.each'],
        authoredFields: ['repeat.each'] }),
      // A host without a theme (a test double) has no tokens to offer `_ui`.
      (rpc({ op: 'tokens' }) as Promise<{ tokens?: { name: string }[] }>).catch(() => ({ tokens: [] })),
    ]);
    /** Each code model's scene group, which layout sizes (`_ui.size`). */
    const scenes = new Map<string, string>();
    const [comps, groups, libs, defs] = ['composition', 'group', 'library', 'definition'].map(type => ({ nodes: data.nodes.filter(n => n.type === type) }));
    const dims = new Map(comps.nodes.map((c) => [c.id, (c.leaves?.['composition.dims']?.resolved as '2d' | '3d') ?? '2d']));
    for (const c of comps.nodes) out.set(c.id, { type: 'composition', dims: dims.get(c.id)!, parent: c.parent });
    for (const g of groups.nodes) {
      const m = g.leaves?.['layout.mode']?.resolved;
      const layout = m === 'stack_x' ? 'row' : m === 'stack_y' ? 'column' : m === 'grid' ? 'grid' : undefined;
      out.set(g.id, { type: 'group', dims: (g.page && dims.get(g.page)) || '2d', layout, parent: g.parent });
      const each = (g.leaves?.['repeat.each']?.authored as { bind?: string } | undefined)?.bind;
      const model = typeof each === 'string' ? /^get\((#[\w/~]+), 'scene'/.exec(each)?.[1] : undefined;
      if (model) scenes.set(model, g.id);
    }
    for (const n of data.nodes) if (!['port_spec', 'definition', 'library'].includes(n.type) && !out.has(n.id)) out.set(n.id, { type: n.type, dims: (n.page && dims.get(n.page)) || '2d', parent: n.parent });
    const defMap = new Map<string, { id: string; inDefaults: Record<string, unknown>; outSpecs: Record<string, string> }>();
    const ports = new Map<string, NodeDto[]>();
    for (const p of data.nodes) if (p.type === 'port_spec' && p.parent) {
      if (!ports.has(p.parent)) ports.set(p.parent, []);
      ports.get(p.parent)!.push(p);
    }
    for (const d of defs.nodes) {
      const inDefaults: Record<string, unknown> = {}, outSpecs: Record<string, string> = {};
      for (const p of ports.get(d.id) ?? []) {
        if (p.type !== 'port_spec' || !p.name) continue;
        if (p.leaves?.['port.dir']?.resolved === 'out') outSpecs[p.name] = p.id;
        else inDefaults[p.name] = p.leaves?.['port.signal']?.resolved ?? 0;
      }
      const entry = { id: d.id, inDefaults, outSpecs };
      if (d.name) defMap.set(d.name, entry);
      defMap.set(d.id, entry);
    }
    return { types: out, libraryId: libs.nodes[0]?.id ?? null, defs: defMap, scenes, tokens: (theme.tokens ?? []).map((t) => t.name) };
  }

  const cameraQuery = ({ comp, camera, viewport }: CameraView) => ({ in: comp, scene3d: true as const, camera, viewport });
  const iron = {
    ...discovery,
    async runIdentity() {
      const { instance, version } = await bound();
      return { instance, version };
    },
    async view(scope: string | null = null, options: ViewOptions = {}) {
      // Read the version first so a concurrent edit can only make a later commit stale.
      const at = await version();
      const text = await host.view({ depth: 3, fidelity: 'summary', omit_defaults: true, ...options, scope });
      live();
      return { text, version: at };
    },
    explain: (id: string, options?: ExplainOptions) => explain({ tree, get, sceneItems }, id, options),
    layoutIssues: () => layoutReport(),
    verify,
    project: (view: CameraView, point: number[]) => spatial({ ...cameraQuery(view), project: point }),
    unproject: (view: CameraView, pixel: [number, number], depth: number) => spatial({ ...cameraQuery(view), pixel, depth }),
    pick: (view: CameraView, pixel: [number, number]) => spatial({ ...cameraQuery(view), pixel }),
    scene3d: (comp: string) => spatial({ in: comp, scene3d: true }),
    lookAt,
    visibility: (view: CameraView, target: string, { grid, near }: { grid?: number; near?: number } = {}) =>
      spatial({ ...cameraQuery(view), visibility: target, grid, near }),
    raycast: (comp: string, origin: number[], direction: number[]) => spatial({ in: comp, scene3d: true, ray: { origin, direction } }),
    index, get, query, humanDelta, source,
    library, tree, find, connections, drives, drivenBy, figures, inRect, atPoint, near, bounds,
    async contexts() {
      const r = await rpc({ op: 'contexts' }) as { catalog?: unknown };
      if (!r.catalog) throw Error('This host does not expose the context catalog');
      return r.catalog;
    },
    /** Every theme token '@name' reads, with its light and dark colour: the document's, then the
     *  built-ins (id null until a first use adds the theme to the document), and the theme shown. */
    async tokens(): Promise<{ theme: 'light' | 'dark'; tokens: { name: string; light: string; dark: string; id: string | null }[] }> {
      const r = (await rpc({ op: 'tokens' })) as { dark?: boolean; tokens?: { name: string; light: string; dark: string; id: string | null }[] };
      const hex = (h: string) => (/^#[0-9a-f]{6}ff$/i.test(h) ? h.slice(0, 7) : h);
      return { theme: r.dark ? 'dark' : 'light', tokens: (r.tokens ?? []).map((t) => ({ name: t.name, light: hex(t.light), dark: hex(t.dark), id: t.id })) };
    },
    /** The scene items of the code models, with bounds (composition px). */
    sceneItems,
    /** Run a program beside the document (`trial.ts`): one that is there, with its inputs as they are, or a text. */
    async trial(what: NodeRef | { source: string }, o: { inputs?: Record<string, unknown>; modules?: Record<string, string> } = {}) {
      const own = typeof what === 'object' && 'source' in what, unknown = Object.keys(o).filter((k) => !['inputs', 'modules'].includes(k));
      if (unknown.length) throw new Error(`trial: unknown option ${unknown.join(', ')}; expected inputs or modules`);
      const node = own ? '' : typeof what === 'string' ? what : what.id;
      if (!node && !own) throw new Error('trial: commit it first, or give its source: iron.trial({ source }, { inputs })');
      const [r, theme, { foundIn, trial, withModules }] = await Promise.all([rpc({ op: 'trial_source', node: node ?? '', source: own ? what.source : '' }), rpc({ op: 'tokens' }), import('./trial')]);
      const missing = (r.held ?? []).filter((k) => !(k in (o.inputs ?? {})));
      if (missing.length) throw new Error(`trial: ${missing.join(', ')} of ${node} is what another program gives, which stays there. Give it: iron.trial(id, { inputs: { ${missing[0]}: … } }), from (await iron.get('#that')).data`);
      // What the library has, that only the modules to be tried import.
      const more = o.modules ? (await rpc({ op: 'trial_source', node: '', source: Object.values(o.modules).join('\n') })).source : '';
      const { _ui, ...inputs } = (r.input ?? {}) as Record<string, unknown> & { _ui?: { size?: unknown } };
      const tokens = (theme.tokens ?? []).map((t) => [t.name, theme.dark ? t.dark : t.light] as [string, string]);
      return trial(withModules(r.source, { ...foundIn(more), ...o.modules }), { ...inputs, ...o.inputs }, { tokens, size: _ui?.size });
    },
    /** Bound before its first read (`txMeta`): it writes only the instance it read. */
    async tx() {
      const { instance } = await bound();
      const m = await txMeta();
      return new Tx(instance, m.types, m.libraryId, m.defs, m.scenes, m.tokens);
    },
    log: (...a: unknown[]) => { ctx.logs.push(a.map((x) => (typeof x === 'string' ? x : JSON.stringify(x, shown, 1))).join(' ')); },
    /** Undo is a write, sent only to the bound instance: never after a replacement. */
    async undo(): Promise<{ ok: boolean; error?: string; timedOut?: boolean; stale?: boolean }> {
      const { instance } = await bound();
      live();
      const r = await host.command({ op: 'agent_undo', instance });
      if (!r.ok) return r;
      // Like a commit, undo changes sources before the worker publishes geometry.
      // The write landed even if the document changes during observation.
      const stale = { ok: true, stale: true };
      const now = await identify().catch(() => null);
      if (now?.instance !== instance || ctx.signal?.aborted) return stale;
      wrote(now, r.version);
      try {
        const { timedOut } = await waitForModels(host, r.models, 10000, ctx.signal);
        if (ctx.signal?.aborted || (await identify()).instance !== instance) return stale;
        return { ok: true, timedOut };
      } catch {
        return stale;
      }
    },
    /** A content picture of a composition (attached like a preview's), its id and how its
     *  pixels map to the composition: pass `frame` to fromPixel / toPixel. `options`
     *  crop a 2D one to a region or a panel's view (capture-frame.ts `CaptureOptions`). */
    async capture(source: string, options: CaptureOptions = {}) {
      const unknown = Object.keys(options ?? {}).filter((k) => !['region', 'density', 'panel', 'theme'].includes(k));
      if (unknown.length) throw new Error(`capture: unknown option ${unknown.join(', ')}; expected region, density, panel or theme`);
      if (options?.theme !== undefined && options.theme !== 'light' && options.theme !== 'dark') throw new Error("capture: theme is 'light' or 'dark'");
      await ready();
      const { node, frame, pixels, version, ...image } = await host.picture(String(source), options ?? {});
      live();
      ctx.images.push(image);
      return { node, frame: presented(frame), pixels, version, image };
    },
    /** A narrative as it is written, and its steps in the order they are read. */
    async narrative(name: NodeRef) {
      const text = await rpc({ op: 'narrative_markdown', source: String(name), ids: true });
      const r = await rpc({ op: 'narrative_read', source: String(name) });
      if (!text.ok) throw new Error(text.error);
      if (!r.ok) throw new Error(r.error);
      historyOf(await bound()).texts.set(r.id, { name: r.name, markdown: text.markdown });
      return { id: r.id, name: r.name, line: r.line, markdown: text.markdown, steps: r.steps.map((s, i) => ({ step: i + 1, id: s.id, words: s.words, changes: s.says, ...(s.errors.length ? { errors: s.errors } : {}) })),
        changes: r.changes.filter((c) => c.end > c.start).map((c) => ({ what: c.what, to: c.to, steps: [c.start + 1, c.end] })) };
    },
    fromPixel,
    toPixel,
  };

  return { iron, shown, bind: bound, index, humanDelta, mark, get, query, sceneItems, tree, find, library, source };
}
