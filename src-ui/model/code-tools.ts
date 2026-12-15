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
import type { Picture } from './api';
import { fromPixel, toPixel, type CaptureOptions } from './capture-frame';
import { discovery } from './discovery';
import { lookAt } from './look-at';

import type { ModelInput, NodeOwner as Owner, CameraView, Vec3, MeshHit, MeshInfo, Visibility } from './discovery.generated';
import { explain, type ExplainOptions } from './explain';
import type { DocumentCommand } from '../runtime/protocol.generated';
import type { PreviewAnswer, PreviewRequest, PreviewBatchRequest, PreviewBatchAnswer } from '../runtime/preview';

type ViewOptions = { depth?: number; fidelity?: 'summary' | 'skeleton' | 'full'; expand?: string[]; connections?: string[] };
export interface CodeHost {
  /** Changes on document replacement, including another scope at the same version. */
  documentSignal?(): AbortSignal;
  view(query: ViewOptions & { scope: string | null; fidelity: 'summary' | 'skeleton' | 'full'; omit_defaults: boolean }): Promise<string>;
  command<C extends CodeCommand>(command: C): Promise<CodeReplies[C["op"]]>;
  /** Read `command` now and again whenever what it reads changes; returns stop. */
  subscribe(command: Extract<DocumentCommand, { op: 'settled' }>, value: (result: Settled) => void): () => void;
  /** A content picture of a composition, its id and its pixel mapping (model/capture-frame.ts). */
  picture(source: string, options?: CaptureOptions): Promise<Picture>;
  /** Intents applied to a throwaway copy of the document, and a picture (runtime/preview.ts). */
  preview(request: PreviewRequest | PreviewBatchRequest): Promise<PreviewAnswer | PreviewBatchAnswer>;
  selection(): string[];
}

// ---- What the engine answers ----------------------------------------------------

type Leaf = { authored: unknown; resolved: unknown };
interface NodeDto {
  sceneOf?: string; inputs?: ModelInput[]; owners?: Owner[];
  id: string; type: string; name?: string; parent: string | null; page?: string;
  /** A placed picture's or entity's definition (`std:<key>` or an id), and a picture's entity. */
  def?: string; entity?: string;
  children?: string[]; childCount: number; derivedCount: number;
  leaves?: Record<string, Leaf>; bounds?: Box | null;
}
interface TreeAnswer { version: number; nodes: NodeDto[]; truncated: boolean; total: number }
type Box = [number, number, number, number];
type SceneItem = { id: string; key: string; kind: string; name?: string; meta?: unknown; bounds: Box; drag: boolean };
type SceneView = { group: string; model: string; composition: string; items: SceneItem[] };
type ChangeNode = { id: string; type: string; name?: string; parent: string; page?: string };
type SpatialHit = { id: string; bounds: Box; sceneItem?: string };
export type LayoutReport = { ok?: boolean; overlapCount: number; clippedCount: number; pastEdge?: unknown[]; largestEmpty?: unknown };
export type ApplyReply = { ok: boolean; error?: string; errors?: { op?: number | null; message: string }[]; aliases?: Record<string, string>; models?: string[]; version: number };
interface CodeReplies {
  /** `scope` is the stored document an installed instance came from, when it has one. */
  version: { version: number; instance: string; scope: string | null };
  doc_tree: TreeAnswer;
  doc_find: TreeAnswer;
  scene_views: SceneView[];
  doc_changes: { since: number; version: number; gap: boolean; leaves: (ChangeNode & { leaf: string; before: unknown; after: unknown })[]; created: ChangeNode[]; deleted: ChangeNode[] };
  leaf_json: Record<string, unknown>;
  settled: { done: boolean; models: { id: string; status: string; error?: string; warnings?: string[]; dataKeys: string[]; sceneItems: number }[] };
  library_list: { name: string; title: string; about: string }[];
  library_describe: { text: string };
  connections: { driven_by?: unknown[]; drives?: unknown[] } | null;
  counterparts: { entity: string | null; figures: { node: string; composition: string | null; name: string | null }[] };
  spatial_query: LayoutReport | SpatialHit[] | Record<string, Box | null> | MeshInfo[] | MeshHit[] | Visibility | Vec3;
  tx_apply: ApplyReply;
  /** Undo the newest step, only on `instance`; the engine refuses another. */
  agent_undo: { ok: boolean; error?: string };
}
type CodeCommand = Extract<DocumentCommand, {op: keyof CodeReplies}>;
/** The person's view of a page at 1:1, px (the code-mode prompt says the same). */
const VIEW: [number, number] = [1600, 1000];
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
type PortSpecDef = { type?: string; default: unknown; group?: string; show?: 'pin' | 'auto' | 'settings' };
interface ComponentSpec {
  width?: number; height?: number;
  inputs?: Record<string, PortSpecDef | number | string | boolean>;
  outputs?: Record<string, string>;
  kernel?: string;
  slots?: string[];
  build?: (c: ComponentBuilder) => void;
}
interface ComponentBuilder {
  in(name: string): Out;
  size: { width: Out; height: Out };
  stack(parentOrOpts?: NodeRef | (BoxOpts & { flexDirection?: 'row' | 'column'; gap?: number; padding?: Padding; alignItems?: Align; justifyContent?: Justify }), opts?: BoxOpts & { flexDirection?: 'row' | 'column'; gap?: number; padding?: Padding; alignItems?: Align; justifyContent?: Justify }): Ref;
  grid(parentOrOpts: NodeRef | (BoxOpts & { gridTemplateColumns: number | string; gridTemplateRows?: string; gap?: number; rowGap?: number; padding?: Padding; alignItems?: Align; justifyContent?: Justify }), opts?: BoxOpts & { gridTemplateColumns: number | string; gridTemplateRows?: string; gap?: number; rowGap?: number; padding?: Padding; alignItems?: Align; justifyContent?: Justify }): Ref;
  slot(parentOrName?: NodeRef | string, name?: string): Ref;
  node(parent: NodeRef, type: string, props?: Record<string, unknown>): Ref;
  place(def: string | Ref, parent: NodeRef, o?: BoxOpts & { inputs?: Record<string, unknown> }): Ref;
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
    ...(o.width !== undefined ? { 'layout.sizing_w': 'fixed', w: o.width } : {}),
    ...(o.height !== undefined ? { 'layout.sizing_h': 'fixed', h: o.height } : {}),
    ...layoutItemProps(o, parentLayout),
  };
}
function stackMode(o: Record<string, unknown>): ['row' | 'column', Record<string, unknown>] {
  const dir = o.flexDirection === 'row' ? 'row' : 'column';
  return [dir, { 'layout.mode': dir === 'row' ? 'stack_x' : 'stack_y', 'layout.align': normAlign(o.alignItems ?? 'start'), ...(o.justifyContent !== undefined ? { 'layout.justify': normJustify(o.justifyContent) } : {}) }];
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
function scene2dChildren(sgAlias: string): Intent[] {
  const item = `${sgAlias}.repeat.item`, f = (field: string) => bind(`${item}.${field}`);
  return [
    ...['shape', 'decoration'].map((nm) => ({ type: 'path', props: {
      name: nm, d: bind(nm === 'shape' ? `${item}.inert ? '' : ${item}.d` : `${item}.inert ? ${item}.d : ''`), x: f('x'), y: f('y'),
      'fill.color': f('fill'), 'stroke.color': f('stroke'), 'stroke.width': f('sw'), 'stroke.dash': f('dash'), opacity: f('op'),
      ...(nm === 'decoration' ? { 'affords.style': 'select: inert' } : {}),
    } })),
    { type: 'text', props: { name: 'label', x: f('tx'), y: f('ty'), content: f('text'), 'font.size': f('size'), 'font.weight': f('weight'), 'fill.color': f('tcolor') } },
  ];
}
/** Map CSS/SVG property names on `createNode` / `set` to Iron's internal leaves (`BL-19`). */
export function cssProps(raw: Record<string, unknown>, opts: { isUse?: boolean; parentLayout?: 'row' | 'column' | 'grid' } = {}): Record<string, unknown> {
  const o = normKeys(raw);
  checkRemoved('props', o, [['w', 'width'], ['h', 'height'], ['pad', 'padding'], ['dir', 'flexDirection']]);
  const out: Record<string, unknown> = {};
  const BOX: Record<string, string> = { width: 'size.w', height: 'size.h' };
  const CSS: Record<string, string> = {
    ...BOX, fill: 'fill.color', fillOpacity: 'fill.opacity', stroke: 'stroke.color', strokeWidth: 'stroke.width',
    strokeDasharray: 'stroke.dash', strokeOpacity: 'stroke.opacity', opacity: 'appearance.opacity',
    fontSize: 'font.size', fontWeight: 'font.weight', fontFamily: 'font.family', textAlign: 'font.align',
    gap: 'layout.gap', rowGap: 'layout.row_gap', gridTemplateColumns: 'layout.columns', gridTemplateRows: 'layout.rows',
  };
  for (const [k, v] of Object.entries(o)) {
    if (v === undefined) continue;
    if (k === 'flexGrow' || k === 'alignSelf' || k === 'position' || k === 'gridColumn' || k === 'gridRow' || k === 'slot') {
      Object.assign(out, layoutItemProps({ [k]: v }, opts.parentLayout));
    } else if (opts.isUse) {
      out[BOX[k] ?? k] = v;
    } else if (k === 'padding') {
      const [t, r, b, l] = pad4(v as Padding);
      Object.assign(out, { 'layout.pad_t': t, 'layout.pad_r': r, 'layout.pad_b': b, 'layout.pad_l': l });
    } else if (k === 'borderRadius' || k === 'rx') {
      const [tl, tr, br, bl] = rad4(v);
      Object.assign(out, { 'corners.tl': tl, 'corners.tr': tr, 'corners.br': br, 'corners.bl': bl });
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
  if (typeof v === 'string') return /^#[\w/~]+$/.test(v) && !/^#[0-9a-fA-F]{6}([0-9a-fA-F]{2})?$/.test(v) ? v : `'${v.replace(/\\/g, '\\\\').replace(/'/g, "\\'")}'`;
  if (Array.isArray(v)) return v.length && v.every((x) => typeof x === 'number') ? `series(${v.map(formula).join(', ')})` : `list(${v.map(formula).join(', ')})`;
  if (v && typeof v === 'object') {
    const entries = Object.entries(v as Record<string, unknown>).filter(([, x]) => x !== undefined);
    if (entries.some(([k]) => !/^[A-Za-z_]\w*$/.test(k))) throw new Error(`record field names are identifiers: ${entries.map(([k]) => k).join(', ')}`);
    return `record(${entries.map(([k, x]) => `${k}: ${formula(x)}`).join(', ')})`;
  }
  throw new Error(`cannot use ${JSON.stringify(v)} as an input`);
}
type Intent = Record<string, unknown>;
/** A formula, for a prop. */
const bind = (formula: string) => ({ bind: formula });

const SHAPES = new Set(['path', 'rect', 'ellipse', 'text']);
const PLOT_LAYERS = new Set(['std:plot_line', 'std:plot_area', 'std:plot_grid', 'std:plot_axis', 'std:plot_legend']);


/** A `settled` answer: the newest query request made, and how each code model stands. */
export type Settled = { done: boolean; seq: number; models: { busy: boolean; published: number | null }[] };
/** Whether each code model in a `settled` answer has published an answer to its input as of the first
 *  answer this rule saw: at rest, or, when a clock keeps one busy, an answer to a request made after
 *  that first ask (`done` never holds while a clock runs). `tx.commit` and `tx.preview` share it. */
export function caughtUpRule() {
  let since: number | null = null;
  return (r: Settled) => { since ??= r.seq; return r.models.every((m) => !m.busy || (m.published ?? 0) > since!); };
}

/** The write has already succeeded. A deadline must neither imply readiness
 *  nor invite a retry of the transaction. Keep the last observed busy models. */
export async function waitForModels(host: Pick<CodeHost, 'subscribe'>, nodes: string[] | undefined, timeoutMs = 10_000, signal?: AbortSignal) {
  // No commit targets means no work. Capture requests all live models.
  if (nodes?.length === 0) return { codeModels: [], timedOut: false };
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
      stop = host.subscribe({ op: 'settled', nodes: nodes ?? [] }, (r) => {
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
export type DocumentIdentity = CodeReplies['version'];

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
}
/** What the person did is measured per installed document: `mark`'s baseline and the marks
 *  `humanDelta` reported. Another instance starts afresh. */
interface History { instance: string | null; baseline: number | null; reported: Map<string, any> }

export class DocumentReplaced extends Error {
  name = 'DocumentReplaced';
  constructor() { super('the document was replaced since this run began; nothing more was read or written'); }
}

export function makeCodeTools(host: CodeHost) {
  let history: History = { instance: null, baseline: null, reported: new Map() };
  /** The history of `at`'s instance, replacing another instance's. */
  const historyOf = (at: DocumentIdentity) => {
    if (history.instance !== at.instance) history = { instance: at.instance, baseline: null, reported: new Map() };
    return history;
  };
  const open = (bindReads: boolean): Session => ({ signal: host.documentSignal?.(), bindReads, logs: [], images: [] });
  /** A one-shot read outside a script: its own session. */
  const once = () => session(host, open(false), historyOf);

  /** Run an agent script: `iron` and `console` in scope, top-level await allowed. Each run has its
   *  own logs and pictures and is bound to the document it began on. */
  async function run(script: string) {
    const ctx = open(true);
    const { iron, shown, bind } = session(host, ctx, historyOf);
    // Bind as the run starts, before the script's first await: a replacement after
    // this point, seen by the host or not, can't redirect its reads or writes.
    bind();
    const console = { log: iron.log, info: iron.log, warn: iron.log, error: iron.log };
    const pictures = () => (ctx.images.length ? { images: ctx.images } : {});
    try {
      const AsyncFunction = Object.getPrototypeOf(async function () {}).constructor;
      // Shadow common host globals as a lightweight hint (not a JS sandbox boundary;
      // supervised/auto-edit security relies on gating iron_run behind user approval).
      const value = await new AsyncFunction(
        'iron', 'console', 'window', 'globalThis', 'self', 'document', '__TAURI__', '__TAURI_INTERNALS__', 'fetch', 'WebSocket',
        script,
      )(iron, console, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined);
      return { ok: true, logs: ctx.logs, returned: value === undefined ? undefined : JSON.parse(JSON.stringify(value, shown)), ...pictures() };
    } catch (e) {
      return { ok: false, logs: ctx.logs, error: e instanceof Error ? `${e.name}: ${e.message}` : String(e), ...pictures() };
    }
  }

  /** A content picture of a 2D or 3D composition (by name or `#id`, with any 3D
   *  embeds drawn) or of a 3D composition through a camera node (`#id`). */
  const capture = (source: string, options?: CaptureOptions) => host.picture(source, options);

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
  };
}

function session(host: CodeHost, ctx: Session, historyOf: (at: DocumentIdentity) => History) {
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
  async function rpc<C extends CodeCommand>(command: C): Promise<CodeReplies[C['op']]> {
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
  /** A JSON replacer naming this session's pictures instead of inlining them. */
  const shown = (_: string, v: unknown) => {
    const i = ctx.images.indexOf(v as ModelImage);
    return i < 0 ? v : `[${(v as ModelImage).name}: image ${i + 1}, attached]`;
  };
  const readTree = (q: object) => rpc({ op: 'doc_tree', query_json: json(q) });
  const readFind = (q: object) => rpc({ op: 'doc_find', query_json: json(q) });
  // Internal inventories must see every match. Public tree/find keep the interactive default.
  const inventory = (q: object) => readFind({ limit: 0xffffffff, ...q });
  const leaves = (nodes: string[], leaf: string) => rpc({ op: 'leaf_json', nodes, leaf });
  const status = async (nodes: string[]) => nodes.length ? (await rpc({ op: 'settled', nodes })).models : [];
  const spatial = <T extends CodeReplies['spatial_query']>(query: object) => rpc({ op: 'spatial_query', query_json: json(query) }) as Promise<T>;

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

  const sceneViews = (include_items = false, model_id: string | null = null) => rpc({ op: 'scene_views', include_items, model_id });
  const placedItems = (views: SceneView[]) => views.flatMap(({ items, ...view }) => items.map(item => ({ ...view, ...item })));

  const isOverrides = (v: unknown) => v === '{}' || (v !== null && typeof v === 'object' && !Array.isArray(v));

  async function index() {
    const [comps, lets, sliders, models, clocks, groups] = await Promise.all([
      inventory({ type: 'composition', leaves: ['composition.dims'] }), inventory({ type: 'let', leaves: ['let.value'] }),
      inventory({ type: 'slider', leaves: ['slider.value', 'slider.min', 'slider.max'] }), inventory({ type: 'code_model', leaves: ['query.input', 'query.source'] }),
      inventory({ type: 'accumulate', leaves: ['accumulate.value'] }), sceneViews(),
    ]);
    // Placed library components, and each one's inputs (its entity's args).
    const [uses, entities] = await Promise.all([inventory({ type: 'use' }), inventory({ type: 'entity', leaves: ['args'] })]);
    const argsOf = new Map(entities.nodes.map((e) => [e.id, Object.fromEntries(Object.entries(e.leaves ?? {}).map(([k, l]) => [k.replace(/^args\./, ''), l.resolved]))]));
    const placed = uses.nodes.filter((u) => u.def).map((u) => ({ id: u.id, def: u.def!, name: u.name ?? '', composition: u.page ?? null, entity: u.entity ?? null, inputs: (u.entity && argsOf.get(u.entity)) || {} }));
    const scene = new Set(groups.map(v => v.group));
    const known = new Set(['let', 'slider', 'code_model', 'accumulate', 'library', 'model', 'palette', 'narrative', 'use']);
    const st = new Map((await status(models.nodes.map((m) => m.id))).map((s) => [s.id, s]));
    const dims = (c: NodeDto) => (c.leaves?.['composition.dims']?.resolved as '2d' | '3d') ?? '2d';
    // Each composition's own children, one level: what else is on the page.
    const pages = await Promise.all(comps.nodes.map((c) => readTree({ scope: c.id, depth: 1, limit: 0xffffffff })));
    const other = pages.flatMap((p) => p.nodes.slice(1)).filter((n) => !known.has(n.type) && !scene.has(n.id))
      .map((n) => ({ id: n.id, type: n.type, name: n.name, parent: n.parent, ...(n.childCount ? { children: n.childCount } : {}) }));
    const value = (n: NodeDto, l: string) => n.leaves?.[l]?.resolved;
    return {
      version: comps.version,
      compositions: comps.nodes.map((c) => ({ id: c.id, name: c.name ?? '', dims: dims(c), children: c.childCount - pages.find((p) => p.nodes[0]?.id === c.id)!.nodes.filter((n) => scene.has(n.id)).length })),
      clocks: clocks.nodes.map((n) => ({ id: n.id, name: n.name ?? '', seconds: value(n, 'accumulate.value') })),
      params: lets.nodes.filter((n) => !isOverrides(value(n, 'let.value'))).map((n) => ({ id: n.id, name: n.name ?? '', composition: n.page ?? null, value: value(n, 'let.value') })),
      sliders: [
        ...sliders.nodes.filter((n) => n.page).map((n) => ({ id: n.id, name: n.name ?? '', composition: n.page ?? null, value: value(n, 'slider.value'), min: value(n, 'slider.min'), max: value(n, 'slider.max') })),
        ...placed.filter((p) => p.def === 'std:slider').map((p) => ({ id: p.id, name: p.name, ...(p.inputs.label ? { label: p.inputs.label } : {}), composition: p.composition, value: p.inputs.level, min: p.inputs.min, max: p.inputs.max })),
      ],
      placed: placed.filter((p) => p.def !== 'std:slider').slice(0, 60),
      overrides: lets.nodes.filter((n) => isOverrides(value(n, 'let.value'))).map((n) => ({ id: n.id, name: n.name ?? '', composition: n.page ?? null, entries: value(n, 'let.value') === '{}' ? {} : value(n, 'let.value') })),
      codeModels: models.nodes.map((m) => {
        const s = st.get(m.id);
        return { id: m.id, name: m.name ?? '', composition: m.page ?? null, inputs: m.inputs ?? [], status: s?.status, ...(s?.error ? { error: s.error } : {}), dataKeys: s?.dataKeys ?? [], sceneItems: s?.sceneItems ?? 0, sourceLines: String(value(m, 'query.source') ?? '').split('\n').length };
      }),
      otherNodes: other.slice(0, 60), otherNodesTotal: other.length, selection: selection(),
    };
  }

  async function get(id: string) {
    const a = await readTree({ scope: id, depth: 1, leaves: ['-query.value'] }).catch(() => null);
    const n = a?.nodes[0];
    if (!n) throw new Error(`no node ${id}`);
    const item = n.owners?.find(o => o.kind === 'item' && o.model && o.item === id);
    if (item?.kind === 'item') {
      const hit = (await sceneItems(item.model)).find(s => s.id === id);
      if (hit) return hit;
    }
    const out: Record<string, unknown> = { id, type: n.type, name: n.name ?? '', parent: n.parent, composition: n.page ?? null, children: n.children ?? [], leaves: n.leaves ?? {} };
    if (n.type === 'code_model') {
      const [v, [s]] = await Promise.all([leaves([id], 'query.value'), status([id])]);
      const l = { ...(n.leaves ?? {}) };
      Object.assign(out, { source: l['query.source']?.resolved, inputs: n.inputs ?? [], status: s?.status, ...(s?.error ? { error: s.error } : {}), data: (v[id] as { data?: unknown } | null)?.data, sceneItems: s?.sceneItems ?? 0, warnings: s?.warnings });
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
    const views = await sceneViews(items);
    const groups = new Set(views.map(v => v.group));
    const nodes = q.hasMeta || q.key || q.type === 'scene' ? [] : (await readFind({ in: q.in, type: q.type, name: q.name })).nodes
      .filter((n) => !groups.has(n.id) && !groups.has(n.parent ?? ""))
      .map((n) => ({ id: n.id, type: n.type, name: n.name ?? '', parent: n.parent }));
    const metaMatch = (m: any) => !q.hasMeta || (m && Object.entries(q.hasMeta).every(([k, v]) => v === undefined || m[k] === v));
    const scene = items ? placedItems(views).filter((s) => (!q.in || s.model === q.in || s.group === q.in || s.composition === q.in) && (!q.name || (s.name ?? s.key).includes(q.name)) && metaMatch(s.meta) && (!q.key || s.key === q.key || s.id === q.key))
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
    const byGroup = new Map((await sceneViews()).map(v => [v.group, v.model]));
    const groups = new Set(byGroup.keys());
    // Drawn items the person deleted (BL-14): their keys in the scene's repeat.omit.
    const list = (v: unknown) => (Array.isArray(v) ? v.map(String) : []);
    const deletedItems = c.leaves.filter((l) => l.leaf === 'repeat.omit' && byGroup.has(l.id)).flatMap((l) => {
      const was = new Set(list(l.before)), now = list(l.after);
      return [...now.filter((k) => !was.has(k)).map((key) => ({ group: l.id, model: byGroup.get(l.id)!, key, restored: false })),
        ...[...was].filter((k) => !now.includes(k)).map((key) => ({ group: l.id, model: byGroup.get(l.id)!, key, restored: true }))];
    });
    const marks = c.created.filter((m) => SHAPES.has(m.type) && !groups.has(m.parent));
    const annotations: any[] = [];
    if (marks.length) {
      const [box, items] = await Promise.all([bounds(marks.map((m) => m.id)), sceneItems()]);
      const byId = new Map(items.map((s) => [s.id, s]));
      const detail = new Map((await Promise.all(marks.map((m) => readTree({ scope: m.id, depth: 0, leaves: ['stroke.color', 'fill.color', 'text.content'] })))).map((t) => [t.nodes[0].id, t.nodes[0]]));
      for (const m of marks) {
        const b = box[m.id] ?? null;
        // What lies under it (Rust's spatial index), as scene items: a hit inside an item is that item.
        const hits = b && m.page ? await inRect(m.page, b) : [];
        const under = [...new Set(hits.map((h) => h.sceneItem).filter((i): i is string => !!i && byId.has(i)))].map((i) => byId.get(i)!);
        // Nearest the mark's centre first: an X over a via names the via before the traces its box also touches.
        const centre = (r: Box) => [(r[0] + r[2]) / 2, (r[1] + r[3]) / 2];
        const away = (r: Box) => { const [a, c] = [centre(b!), centre(r)]; return Math.hypot(a[0] - c[0], a[1] - c[1]); };
        const inside = (r: Box) => { const [x, y] = centre(r); return x >= b![0] && x <= b![2] && y >= b![1] && y <= b![3]; };
        const covers = b ? under.map((s) => ({ s, k: overlap(b, s.bounds) })).filter(({ k }) => k > 0.25)
          .sort((p, q) => Number(inside(q.s.bounds)) - Number(inside(p.s.bounds)) || away(p.s.bounds) - away(q.s.bounds))
          .map(({ s, k }) => ({ id: s.id, model: s.model, key: s.key, kind: s.kind, meta: s.meta, overlap: Math.round(k * 100) / 100 })) : [];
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
    ) {
      this.libraryId = libraryId;
      this.defs = defs;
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
        case 'code_model': return `get(${s}${s.startsWith('$') ? '' : '.query.value'}, 'data', 0)`;
        case 'accumulate': return `${s}.accumulate.value`;
        default: throw new Error(`input ${s} is a ${ty ?? 'missing node'}; inputs are params, overrides, sliders, clocks or other code models`);
      }
    }
    private inputs(inputs: Record<string, NodeRef | Out>) {
      const parts = Object.entries(inputs).map(([k, r]) => {
        if (!/^[A-Za-z_]\w*$/.test(k)) throw new Error(`input name "${k}" must be an identifier`);
        return `${k}: ${r instanceof Out ? r.formula : this.input(r)}`;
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
    /** The live value of `node` as an input elsewhere (see Ref.out). */
    out(node: NodeRef, name?: string): Out {
      const s = this.id(node);
      switch (this.typeOf(node)) {
        case 'code_model': {
          const data = `get(${s}${s.startsWith('$') ? '' : '.query.value'}, 'data', record())`;
          return new Out(name ? `get(${data}, '${name}', 0)` : data);
        }
        case 'use':
          if (!name) throw new Error(`${s} is a placed component: name the output, out('value')`);
          return new Out(`${s}.${name}`);
        case 'let': return new Out(`${s}${s.startsWith('$') ? '' : '.let.value'}`);
        case 'slider': return new Out(`${s}.slider.value`);
        case 'accumulate': return new Out(`${s}.accumulate.value`);
        default: throw new Error(`${s} is a ${this.typeOf(node) ?? 'missing node'}: out() reads placed components, code models and params`);
      }
    }
    /** Place a library component (`iron.library.list()`; its inputs from
     *  `iron.library.describe(def)`). An input is a constant, a node (a button's
     *  target), or another node's live value: `model.out('x')`, `slider.out('value')`.
     *  A second place with the same name of the same part in the same parent
     *  is refused with the first's id (`edit::existing_names`); set patches it. */
    place(def: string | Ref, parent: NodeRef, o: BoxOpts & { inputs?: Record<string, unknown>; overrides?: Record<string, Record<string, unknown>> } = {}) {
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
      const r = this.ref('use');
      r.out = (port?: string) => this.out(r, port);
      const props: Record<string, unknown> = {
        name, x: opts.x ?? 0, y: opts.y ?? 0,
        ...(opts.width !== undefined ? { w: opts.width } : {}),
        ...(opts.height !== undefined ? { h: opts.height } : {}),
        ...(isLayer ? { 'layout_item.column': 1, 'layout_item.row': 1, 'layout_item.w': 'fill', 'layout_item.h': 'fill' } : {}),
        ...layoutItemProps(opts, this.layoutOf(parent)),
      };
      for (const [rawKey, v] of Object.entries(inputs)) {
        if (v === undefined) continue;
        const k = camel(rawKey);
        props[k] = typeof v === 'number' || typeof v === 'boolean' || (typeof v === 'string' && !/^#[\w/~]+$/.test(v)) ? v : bind(formula(v));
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
      this.push({ op: 'override', of: this.id(of), part, props: formulas(cssProps(props, { isUse: true })) });
    }
    /** Define a reusable component in the document's library (`BL-20`): typed ports, optional JS kernel,
     *  child parts, and slots. Place with `tx.place(comp, parent, { inputs, overrides })`. */
    defineComponent(name: string, spec: ComponentSpec) {
      this.begin(`defineComponent ${JSON.stringify(name)}`);
      if (!this.libraryId) {
        const lib = this.ref('library');
        this.create(null, 'library', lib, { name: 'library' });
        this.libraryId = lib;
      }
      const def = this.ref('definition');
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
        body.push({
          type: 'port_spec', id: pr.alias, props: {
            name: k, kind: 'value', dir: 'in', signal: toSlot(p.default),
            ...(p.type ? { datatype: p.type } : {}), ...(p.group ? { group: p.group } : {}), ...(p.show ? { show: p.show } : {}),
          },
        });
      }
      for (const [k, dtype] of Object.entries(spec.outputs ?? {})) {
        const pr = this.ref('port_spec');
        def.outSpecs[k] = pr.alias;
        const node: Intent = { type: 'port_spec', id: pr.alias, props: { name: k, kind: 'value', dir: 'out', ...(dtype ? { datatype: dtype } : {}), signal: 0 } };
        outNodes.set(k, node);
        body.push(node);
      }
      const tmplRef = this.ref('template');
      const tmplIntent: Intent = {
        type: 'template', id: tmplRef.alias,
        props: { notation: 'free', ...(spec.width !== undefined || spec.height !== undefined ? { 'size.w': spec.width ?? 0, 'size.h': spec.height ?? 0 } : {}) },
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
        body.push({ type: 'code_model', id: m.alias, props: { name: o.name ?? 'kernel', model: 'code:js', debounce: 0, source: o.source, initial: bind('record(data: record(), scene: list())'), input: this.inputs(o.inputs ?? {}) } });
        if (o.draw !== false) {
          const sg = this.ref('group');
          tmplChildren.push({ type: 'group', id: sg.alias, props: { name: `${name} scene`, x: 0, y: 0, 'repeat.each': bind(`get(${m.alias}, 'scene', list())`), 'repeat.max': 5000, 'affords.style': 'select: through' }, children: scene2dChildren(sg.alias) });
        }
        return m;
      };
      if (spec.kernel) {
        const kIn: Record<string, Out> = Object.fromEntries([...inAliases].map(([k, alias]) => [k, new Out(alias)]));
        const kRef = makeKernel({ name: 'kernel', inputs: kIn, source: spec.kernel });
        for (const [k, node] of outNodes) (node.props as Record<string, unknown>).signal = bind(kRef.out(k).formula);
      }
      for (const sName of spec.slots ?? []) {
        const sr = this.ref('group');
        addTmpl(tmplRef, { type: 'group', id: sr.alias, props: { name: sName, x: 0, y: 0, 'slot.name': sName } }, sr);
      }
      const addBox = (parent: NodeRef, boxName: string, o: Record<string, unknown>, layout: 'row' | 'column' | 'grid', mode: Record<string, unknown>) => {
        const r = this.ref('group', undefined, layout);
        addTmpl(parent, { type: 'group', id: r.alias, props: boxProps(boxName, o, mode, this.layoutOf(parent)) }, r);
        return r;
      };
      const builder: ComponentBuilder = {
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
          const sr = this.ref('group');
          addTmpl(parent, { type: 'group', id: sr.alias, props: { name: sName, x: 0, y: 0, 'slot.name': sName } }, sr);
          return sr;
        },
        node: (parent, type, props = {}) => {
          const nr = this.ref(type);
          addTmpl(parent, { type, id: nr.alias, props: formulas(cssProps(props, { parentLayout: this.layoutOf(parent) })) }, nr);
          return nr;
        },
        place: (childDef, parent, o = {}) => {
          const opts = normKeys(o as Record<string, unknown>);
          const meta = childDef instanceof Ref
            ? { id: childDef.toString(), inDefaults: childDef.inDefaults ?? {}, outSpecs: childDef.outSpecs ?? {}, size: childDef.defaultSize, label: childDef.defName ?? childDef.alias }
            : (() => { const found = this.defs.get(childDef); if (!found) throw new Error(`defineComponent ${name}: unknown child component ${JSON.stringify(childDef)}`); return { ...found, size: undefined as [number, number] | undefined, label: childDef }; })();
          const partName = (opts.name as string | undefined) ?? meta.label, eRef = this.ref('entity'), uRef = this.ref('use');
          const eProps: Record<string, unknown> = { name: partName, 'instance.def': meta.id, 'instance.mode': 'linked' };
          const given = (opts.inputs ?? {}) as Record<string, unknown>;
          for (const [k, defVal] of Object.entries(meta.inDefaults)) eProps[`args.${k}`] = toSlot(k in given ? given[k] : defVal);
          for (const [k, v] of Object.entries(given)) if (!(k in meta.inDefaults) && v !== undefined) eProps[`args.${camel(k)}`] = toSlot(v);
          body.push({ type: 'entity', id: eRef.alias, props: eProps });
          const bw = opts.width ?? meta.size?.[0], bh = opts.height ?? meta.size?.[1];
          addTmpl(parent, { type: 'use', id: uRef.alias, props: { name: partName, notation: 'free', x: opts.x ?? 0, y: opts.y ?? 0, ...(bw !== undefined ? { 'size.w': bw } : {}), ...(bh !== undefined ? { 'size.h': bh } : {}), ...layoutItemProps(opts, this.layoutOf(parent)) } }, uRef);
          links.push([uRef.alias, eRef.alias]);
          uRef.out = (port?: string) => { if (!port) throw new Error(`child part ${partName}: name the output port`); const specId = meta.outSpecs[port]; return new Out(specId ? `${eRef.alias}/${specId}.port.signal` : `${eRef.alias}.${port}`); };
          return uRef;
        },
        kernel: makeKernel,
        output: (outName, val) => { const node = outNodes.get(outName); if (!node) throw new Error(`defineComponent ${name}: declare output ${JSON.stringify(outName)} first`); (node.props as Record<string, unknown>).signal = bind(val.formula); },
      };
      if (spec.build) spec.build(builder);
      body.push(tmplIntent);
      this.create(this.libraryId, 'definition', def, { name }, body);
      for (const [from, to] of links) this.push({ op: 'link', from, to, rel: 'figures' });
      this.defs.set(name, { id: def.alias, inDefaults: def.inDefaults, outSpecs: def.outSpecs });
      return def;
    }
    /** A code model: `source` defines run(inputs, ui) returning { data, scene }; its scene is drawn in `parent`'s composition. */
    createCodeModel(parent: NodeRef, o: { name: string; inputs?: Record<string, NodeRef | Out>; source: string }) {
      this.begin(`createCodeModel ${JSON.stringify(o.name)}`);
      const m = this.ref('code_model');
      const s = this.ref('group');
      this.create(parent, 'code_model', m, { name: o.name, model: 'code:js', debounce: 0, source: o.source, initial: bind('record(scene: list())'), input: this.inputs(o.inputs ?? {}) });
      const item = `${s.alias}.repeat.item`, f = (field: string) => bind(`${item}.${field}`);
      const template: Intent[] = this.dimsOf(parent) === '3d'
        ? [{ type: 'mesh', props: { name: 'solid', asset: f('shape'), 'mesh.geometry': f('geometry'), 'mesh.look': f('look'), 'mesh.roughness': f('rough'), 'mesh.metallic': f('metal'), 'transform3d.pos': f('p3'), 'transform3d.rot': f('r3'), 'transform3d.scale': f('s3'), 'fill.color': f('fill') } }]
        : scene2dChildren(s.alias);
      // Presses go through the group to the item under them; x/y gives it Transform2d so stacks/grids place it.
      this.create(parent, 'group', s, { name: `${o.name} scene`, x: 0, y: 0, 'repeat.each': bind(`get(${m.alias}, 'scene', list())`), 'repeat.max': 5000, 'affords.style': 'select: through' }, template);
      // 3D lines (BL-6) in their own group, so meshes carry no line node each.
      if (this.dimsOf(parent) === '3d') {
        const g = this.ref('group');
        const li = `${g.alias}.repeat.item`;
        this.create(parent, 'group', g, { name: `${o.name} lines`, 'repeat.each': bind(`get(${m.alias}, 'lines', list())`), 'repeat.max': 2000, 'layout_item.absolute': true }, [
          { type: 'line3', props: { name: 'line', 'line3.points': bind(`${li}.points`), 'fill.color': bind(`${li}.color`) } },
        ]);
      }
      // Rasters (BL-6) in their own group, so other items carry no raster node each.
      if (this.dimsOf(parent) !== '3d') {
        const g = this.ref('group');
        const ri = `${g.alias}.repeat.item`;
        const rf = (field: string) => bind(`${ri}.${field}`);
        this.create(parent, 'group', g, { name: `${o.name} rasters`, 'repeat.each': bind(`get(${m.alias}, 'rasters', list())`), 'repeat.max': 64, 'affords.style': 'select: through', 'layout_item.absolute': true }, [
          { type: 'raster', props: { name: 'raster', x: rf('x'), y: rf('y'), w: rf('w'), h: rf('h'), 'raster.cols': rf('cols'), 'raster.rows': rf('rows'), 'raster.values': rf('values'),
            // A null (no palette, no lo or hi) arrives as NaN: none.
            'raster.colormap': rf('colormap'), 'raster.palette': rf('palette'), 'raster.lo': rf('lo'), 'raster.hi': rf('hi') } },
        ]);
      }
      return m;
    }
    setCodeModel(id: NodeRef, o: { source?: string; inputs?: Record<string, NodeRef | Out> }) {
      this.begin(`setCodeModel ${id}`);
      this.push({ op: 'set', id: this.id(id), props: { source: o.source, ...(o.inputs ? { input: this.inputs(o.inputs) } : {}) } });
    }
    editModel(id: string, old: string, replacement: string) {
      this.begin(`editModel ${id}`);
      this.push({ op: 'editModel', id, old, new: replacement });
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
      const r = this.ref(type, type === 'composition' ? ((props.dims as '2d' | '3d') ?? '2d') : undefined);
      this.create(parent, type, r, formulas(cssProps(props, { parentLayout: this.layoutOf(parent) })));
      return r;
    }
    set(id: NodeRef, props: Record<string, unknown>) {
      this.begin(`set ${id}`);
      const parentId = id instanceof Ref ? undefined : this.types.get(id)?.parent ?? undefined;
      this.push({ op: 'set', id: this.id(id), props: formulas(cssProps(props, { isUse: this.typeOf(id) === 'use', parentLayout: this.layoutOf(parentId) })) });
    }
    delete(id: NodeRef) { this.begin(`delete ${id}`); this.push({ op: 'delete', id: this.id(id) }); }
    reparent(id: NodeRef, parent: NodeRef) { this.begin(`reparent ${id}`); this.push({ op: 'reparent', id: this.id(id), in: this.id(parent) }); }
    camera(parent: NodeRef, options: { name: string; position: number[]; rotation?: number[]; fov?: number; aspect?: number }) {
      const { name, position, rotation = [0, 0, 0], fov = 0.8, aspect = 1.5 } = options;
      if (![position, rotation].every(vector => vector.length === 3 && vector.every(Number.isFinite)) ||
          !(fov > 0 && fov < Math.PI && aspect > 0 && Number.isFinite(aspect))) throw new Error('camera: expected finite XYZ, 0 < fov < π and positive aspect');
      this.begin(`camera ${name}`);
      const camera = this.ref('camera');
      this.create(parent, 'camera', camera, { name, 'transform3d.pos': position, 'transform3d.rot': rotation, 'camera.fov': fov, 'camera.aspect': aspect });
      return camera;
    }
    embed(parent: NodeRef, source: NodeRef, o: BoxOpts & { view?: keyof typeof VIEWS; camera?: NodeRef } = {}) {
      if (o.camera && o.view) throw new Error('embed: choose a camera or an orbit preset, not both');
      const opts = normKeys(o as Record<string, unknown>);
      checkRemoved('embed', opts, [['w', 'width'], ['h', 'height'], ['fill', 'flexGrow']]);
      this.begin('embed');
      const r = this.ref('embed');
      const [yaw, pitch] = VIEWS[(opts.view as keyof typeof VIEWS | undefined) ?? 'iso'];
      this.create(parent, 'embed', r, {
        name: opts.name ?? 'view', source: this.id(source), x: opts.x ?? 0, y: opts.y ?? 0,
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

    /** `tx_apply` to the bound instance; the engine refuses another. Nothing is sent once replaced. */
    private async apply(request: object) {
      live();
      return host.command({ op: 'tx_apply', instance: this.instance, request_json: json(request) });
    }
    async plan() {
      const r = await this.apply({ planIntents: this.intents });
      live();
      return r;
    }
    /** `tx_apply`'s errors, each named by the call that wrote its intent. */
    private say(errors: { op?: number | null; message: string }[]) {
      const say = (m: string) => m.replace(/\$n(\d+)/g, 'the node made by call #$1');
      return [...new Set(errors.map((e) => say(e.op === null || e.op === undefined ? e.message : `${this.calls[e.op] ?? `intent ${e.op}`}: ${e.message}`)))];
    }
    /** Apply once in a throwaway worker. Preview aliases never bind live refs. */
    async preview(o: { composition?: NodeRef; shots?: ({ source: NodeRef } & Pick<CaptureOptions, 'region' | 'density'>)[]; width?: number; height?: number }) {
      if (!!o?.composition === (o?.shots !== undefined)) throw new Error('preview: pass { composition } or { shots }');
      const common = { intents: JSON.stringify(this.intents), width: o.width, height: o.height };
      await ready();
      const r = await host.preview(o.composition
        ? { ...common, composition: String(o.composition) }
        : { ...common, shots: o.shots!.map(s => ({ ...s, source: String(s.source) })) });
      // Preserve an explicit cancellation without attaching any obsolete shots.
      if (ctx.signal?.aborted && !r.ok && r.errors?.length)
        return { ok: false, version: r.version, errors: this.say(r.errors) };
      // A preview of a replaced document is not this run's to show.
      live();
      const attach = (shot: Omit<PreviewAnswer, 'shots' | 'version'>) => {
        if (!shot.ok) return { ok: false, errors: this.say(shot.errors ?? [{ message: 'preview failed' }]) };
        if (shot.image) ctx.images.push(shot.image);
        return shot;
      };
      if ('shots' in r) return { ok: r.ok, version: r.version, shots: r.shots.map(attach), ...(r.errors ? { errors: this.say(r.errors) } : {}) };
      return { ...attach(r), version: r.version };
    }
    async commit(label = 'agent script', expectVersion?: number) {
      if (!this.intents.length) return { ok: true, version: await version(), ids: {} };
      const r = await this.apply({ label, intents: this.intents, expectVersion });
      if (!r.ok) return { ok: false, errors: this.say(r.errors ?? [{ message: r.error ?? 'rejected' }]), version: r.version };
      const ids: Record<string, string> = {};
      for (const ref of this.refs) { ref.id = r.aliases?.[ref.alias]; if (ref.id) ids[ref.alias] = ref.id; }
      this.intents = [];
      this.calls = [];
      // The write succeeded. Observations of another instance are discarded without
      // telling the caller to retry an already committed transaction. Peer edits
      // to the same instance keep the feedback, labelled with the version observed.
      const stale = { ok: true, version: r.version, stale: true, codeModels: [], timedOut: false };
      const replaced = () => ctx.signal?.aborted;
      try {
        const readiness = await waitForModels(host, r.models, 10000, ctx.signal);
        if (replaced()) return stale;
        const layout = await layoutReport();
        // Read after the observations, so they reflect no edit later than `observedVersion`.
        const now = await identify();
        if (now.instance !== this.instance) return stale;
        return { ok: true, version: r.version, observedVersion: now.version, ...readiness, ...(layout ? { layout } : {}) };
      } catch (error) {
        if (replaced() || error instanceof DocumentReplaced) return stale;
        throw error;
      }
    }
  }

  /** What each 2D page's layout gets wrong, as the person's view shows it (BL-16): overlapping
   *  texts, texts running past their container, what runs past the view's edge, a large empty part
   *  of the view. Only pages with a finding. */
  async function layoutReport(): Promise<Record<string, unknown> | null> {
    const comps = (await readFind({ type: 'composition', leaves: ['composition.dims'] })).nodes
      .filter((c) => c.leaves?.['composition.dims']?.resolved !== '3d' && c.childCount > 0);
    const out: Record<string, unknown> = {};
    for (const c of comps) {
      const r = await spatial<LayoutReport>({ in: c.id, report: VIEW });
      if (r.overlapCount || r.clippedCount || r.pastEdge?.length || r.largestEmpty) out[`${c.name ?? c.id} (${c.id})`] = r;
    }
    return Object.keys(out).length ? out : null;
  }
  /** `{ formula }` props (the raw escape hatch) as the intent's `{ bind }`. */
  const formulas = (props: Record<string, unknown>) => Object.fromEntries(Object.entries(props).map(([k, v]) =>
    [k, v instanceof Out ? bind(v.formula) : v instanceof Ref ? (v.id ?? bind(`${v.alias}.node`)) : v && typeof v === 'object' && 'formula' in (v as object) ? bind((v as { formula: string }).formula) : v]));

  /** The node types, library root, and existing definitions' port metadata the transaction needs. */
  async function txMeta() {
    const out = new Map<string, { type: string; dims: '2d' | '3d'; layout?: 'row' | 'column' | 'grid'; parent?: string | null }>();
    const [comps, groups, libs, defs, nodes] = await Promise.all([
      inventory({ type: 'composition', leaves: ['composition.dims'] }),
      inventory({ type: 'group', leaves: ['layout.mode'] }),
      inventory({ type: 'library' }),
      inventory({ type: 'definition' }),
      Promise.all(['let', 'slider', 'code_model', 'accumulate', 'use'].map((type) => inventory({ type }))),
    ]);
    const dims = new Map(comps.nodes.map((c) => [c.id, (c.leaves?.['composition.dims']?.resolved as '2d' | '3d') ?? '2d']));
    for (const c of comps.nodes) out.set(c.id, { type: 'composition', dims: dims.get(c.id)!, parent: c.parent });
    for (const g of groups.nodes) {
      const m = g.leaves?.['layout.mode']?.resolved;
      const layout = m === 'stack_x' ? 'row' : m === 'stack_y' ? 'column' : m === 'grid' ? 'grid' : undefined;
      out.set(g.id, { type: 'group', dims: (g.page && dims.get(g.page)) || '2d', layout, parent: g.parent });
    }
    for (const n of nodes.flatMap((a) => a.nodes)) out.set(n.id, { type: n.type, dims: (n.page && dims.get(n.page)) || '2d', parent: n.parent });
    const defMap = new Map<string, { id: string; inDefaults: Record<string, unknown>; outSpecs: Record<string, string> }>();
    const trees = await Promise.all(defs.nodes.map((d) => readTree({ scope: d.id, depth: 1, leaves: ['port.dir', 'port.signal'] })));
    for (const t of trees) {
      const d = t.nodes[0];
      if (!d) continue;
      const inDefaults: Record<string, unknown> = {}, outSpecs: Record<string, string> = {};
      for (const p of t.nodes.slice(1)) {
        if (p.type !== 'port_spec' || !p.name) continue;
        if (p.leaves?.['port.dir']?.resolved === 'out') outSpecs[p.name] = p.id;
        else inDefaults[p.name] = p.leaves?.['port.signal']?.resolved ?? 0;
      }
      const entry = { id: d.id, inDefaults, outSpecs };
      if (d.name) defMap.set(d.name, entry);
      defMap.set(d.id, entry);
    }
    return { types: out, libraryId: libs.nodes[0]?.id ?? null, defs: defMap };
  }

  const cameraQuery = <T extends Vec3 | MeshHit[] | Visibility>({ comp, camera, viewport }: CameraView, operation: object) =>
    spatial<T>({ in: comp, scene3d: true, camera, viewport, ...operation });
  const iron = {
    ...discovery,
    async view(scope: string | null = null, options: ViewOptions = {}) {
      // Read the version first so a concurrent edit can only make a later commit stale.
      const at = await version();
      const text = await host.view({ depth: 3, fidelity: 'summary', omit_defaults: true, ...options, scope });
      live();
      return { text, version: at };
    },
    explain: (id: string, options?: ExplainOptions) => explain({ tree, get, sceneItems }, id, options),
    layoutIssues: layoutReport,
    project: (view: CameraView, point: number[]) => cameraQuery<Vec3>(view, { project: point }),
    unproject: (view: CameraView, pixel: [number, number], depth: number) => cameraQuery<Vec3>(view, { pixel, depth }),
    pick: (view: CameraView, pixel: [number, number]) => cameraQuery<MeshHit[]>(view, { pixel }),
    scene3d: (comp: string) => spatial<MeshInfo[]>({ in: comp, scene3d: true }),
    lookAt,
    visibility: (view: CameraView, target: string, { grid, near }: { grid?: number; near?: number } = {}) =>
      cameraQuery<Visibility>(view, { visibility: target, grid, near }),
    raycast: (comp: string, origin: number[], direction: number[]) => spatial<MeshHit[]>({ in: comp, scene3d: true, ray: { origin, direction } }),
    index, get, query, humanDelta,
    library, tree, find, connections, drives, drivenBy, figures, inRect, atPoint, near, bounds,
    /** The scene items of the code models, with bounds (composition px). */
    sceneItems,
    /** Bound before its first read (`txMeta`): it writes only the instance it read. */
    async tx() {
      const { instance } = await bound();
      const m = await txMeta();
      return new Tx(instance, m.types, m.libraryId, m.defs);
    },
    log: (...a: unknown[]) => { ctx.logs.push(a.map((x) => (typeof x === 'string' ? x : JSON.stringify(x, shown, 1))).join(' ')); },
    /** Undo is a write, sent only to the bound instance: never after a replacement. */
    async undo(): Promise<{ ok: boolean; error?: string }> {
      const { instance } = await bound();
      live();
      return host.command({ op: 'agent_undo', instance });
    },
    /** A content picture of a composition (attached like a preview's), its id and how its
     *  pixels map to the composition: pass `frame` to fromPixel / toPixel. `options`
     *  crop a 2D one to a region or a panel's view (capture-frame.ts `CaptureOptions`). */
    async capture(source: string, options: CaptureOptions = {}) {
      const unknown = Object.keys(options ?? {}).filter((k) => !['region', 'density', 'panel'].includes(k));
      if (unknown.length) throw new Error(`capture: unknown option ${unknown.join(', ')}; expected region, density or panel`);
      await ready();
      const { node, frame, pixels, version, ...image } = await host.picture(String(source), options ?? {});
      live();
      ctx.images.push(image);
      return { node, frame, pixels, version, image };
    },
    fromPixel,
    toPixel,
  };

  return { iron, shown, bind: bound, index, humanDelta, mark, get, query, sceneItems, tree, find, library };
}
