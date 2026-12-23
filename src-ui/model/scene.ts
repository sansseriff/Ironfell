/**
 * A code model's scene (plans/specs/code-model-experiment.md §2.3): what its
 * program returns as `scene`, and the flat records Iron draws it from. The
 * program writes keyed shapes (`ui.circle({ key, cx, cy, r })`, or the same
 * object literal); `normaliseScene` turns each into one record of a path's
 * outline (or a text), placed at an anchor, in document px, so one template
 * (a path and a text, in the scene group's repeat) draws every kind. Groups
 * are flattened into their children, offset and faded by the group.
 *
 * Generic 2D/3D primitives only: nothing here knows any domain.
 */
import { plot, niceStep } from './plot';
import { arrow, lathe, tube, tubeColors } from './revolve';
import { measureText } from './text-measure';

export type DragTarget = { input: string; key?: string; field?: string };

export interface Interactive {
  key: string;
  name?: string;
  /** Anything to read back later (iron.query({ hasMeta })), e.g. { net: 'S3', row: 2 }. */
  meta?: Record<string, unknown>;
  /** A native drag: Iron previews it live and commits one undo step on release.
   *  Or a stroke, { action: 'paint' }: the pointer's path goes to the model's action
   *  paint(args, inputs, state) as it moves, args { key, start, current, delta, phase: 'move' | 'end' | 'cancel', points: [x, y][]
   *  (new ones on a move, all at the end), shift, alt, meta }; what the end's action
   *  returns as set: { input: value } is one undo step. */
  drag?: { action: string } | {
    axis?: 'x' | 'y' | 'xy';
    /** What the drag writes: ui.override('overrides', key, 'y') or ui.input('pitch'). */
    drives: DragTarget | { x: DragTarget; y: DragTarget };
    /** The driven field's current value (per axis for 'xy': { x, y }). Default: the item's position. */
    value?: number | { x: number; y: number };
    /** Field units per document px (default 1: the field is in px). */
    scale?: number;
    min?: number;
    max?: number;
    /** Values the field snaps to when dragged within 6 px of one. */
    snap?: number[];
  };
  /** Not hit by the pointer: presses go through to what is under it. Default: true
   *  unless the item has a drag (a drill hole drawn over a via must not catch the
   *  press meant for the via); false makes it selectable. */
  inert?: boolean;
}

type Paint = { fill?: string; stroke?: string; strokeWidth?: number; strokeDasharray?: string; opacity?: number };

type Clip = { plane: [number, number, number, number]; cap?: Geometry };
type Geometry = { positions: ArrayLike<number>; indices: ArrayLike<number>; normals?: ArrayLike<number>; colors?: ArrayLike<number>; uvs?: ArrayLike<number> };

import { INDEXED_MESH_LIMITS, INDEXED_MESH_SHAPE } from '../runtime/protocol.generated';
const MESH_SHAPES = ['box', 'cylinder', 'sphere', 'plane', 'torus', INDEXED_MESH_SHAPE] as const;
export type MeshShape = (typeof MESH_SHAPES)[number];

const isNumericBuffer = (data: unknown): data is ArrayLike<number> =>
  Array.isArray(data) || (ArrayBuffer.isView(data) && !(data instanceof DataView) && !(data instanceof BigInt64Array) && !(data instanceof BigUint64Array));

function indexedGeometry(source: Geometry | undefined, where: string, cache: Map<ArrayLike<number>, Float32Array | Uint32Array>) {
  if (!source || typeof source !== 'object' || Array.isArray(source)) {
    throw new Error(`${where}: indexed mesh requires geometry { positions, indices }`);
  }
  function read(name: keyof Geometry, min: number, max: number, stride: number, count = 0) {
    const data = source![name];
    if (!isNumericBuffer(data)) throw new Error(`${where}: geometry.${name} must be an array or numeric typed array`);
    if (!Number.isInteger(data.length) || data.length < min || data.length > max || data.length % stride)
      throw new Error(`${where}: invalid geometry.${name} length`);
    const index = name === 'indices';
    const cached = cache.get(data);
    const same = cached && (cached instanceof Uint32Array) === index;
    if (same && !index && name !== 'colors') return cached;
    const values = same ? cached : index ? new Uint32Array(data.length) : new Float32Array(data.length);
    for (let i = 0; i < data.length; i++) {
      const x = data[i];
      if (!Number.isFinite(x) || !Number.isFinite(Math.fround(x))) throw new Error(`${where}: invalid geometry.${name} value`);
      if (index && (!Number.isInteger(x) || x < 0 || x >= count)) throw new Error(`${where}: invalid vertex index`);
      if (name === 'colors' && (x < 0 || x > 1)) throw new Error(`${where}: colors must be in [0,1]`);
      if (!same) values[i] = x;
    }
    cache.set(data, values);
    return values;
  }
  const positions = read('positions', INDEXED_MESH_LIMITS.minPositions, INDEXED_MESH_LIMITS.maxPositions, 3);
  const count = positions.length / 3;
  const indices = read('indices', INDEXED_MESH_LIMITS.minIndices, INDEXED_MESH_LIMITS.maxIndices, 3, count);
  const result: Geometry = { positions, indices };
  if (source.normals !== undefined) result.normals = read('normals', positions.length, positions.length, 3);
  if (source.colors !== undefined) result.colors = read('colors', count * 4, count * 4, 4);
  if (source.uvs !== undefined) result.uvs = read('uvs', count * 2, count * 2, 2);
  return result;
}

export type SceneItem =
  | ({ kind: 'group'; x?: number; y?: number; opacity?: number; children?: SceneItem[] } & Interactive)
  | ({ kind: 'rect'; x: number; y: number; width: number; height: number; rx?: number; borderRadius?: number } & Paint & Interactive)
  | ({ kind: 'circle'; cx: number; cy: number; r: number } & Paint & Interactive)
  | ({ kind: 'ellipse'; cx: number; cy: number; rx: number; ry: number } & Paint & Interactive)
  | ({ kind: 'line'; x1: number; y1: number; x2: number; y2: number } & Paint & Interactive)
  | ({ kind: 'polyline'; points: [number, number][]; closed?: boolean } & Paint & Interactive)
  | ({ kind: 'points'; xy: Float32Array; x?: number; y?: number; diameter?: number; color?: string; opacity?: number } & Interactive)
  | ({ kind: 'path'; d?: string; xy?: ArrayLike<number>; x?: number; y?: number } & Paint & Interactive)
  | ({ kind: 'text'; x: number; y: number; content: string; fontSize?: number; fill?: string; textAnchor?: 'start' | 'middle' | 'end'; textAlign?: 'left' | 'center' | 'right'; dominantBaseline?: 'hanging' | 'top' | 'middle' | 'alphabetic' | 'text-after-edge' | 'bottom'; fontWeight?: number; fontFamily?: string; opacity?: number } & Interactive)
  | ({ kind: 'raster'; x: number; y: number; width?: number; height?: number; cols: number; rows: number; values: ArrayLike<number>;
       colormap?: 'viridis' | 'magma' | 'gray' | 'rdbu'; palette?: string[]; lo?: number; hi?: number } & Interactive)
  | ({ kind: 'mesh3d'; shape: MeshShape; geometry?: Geometry; clip?: Clip; pos: [number, number, number]; rot?: [number, number, number]; scale?: [number, number, number]; color?: string; opacity?: number; glass?: boolean; unlit?: boolean; castShadow?: boolean; roughness?: number; metallic?: number } & Interactive)
  | ({ kind: 'polyline3'; points: [number, number, number][]; color?: string; opacity?: number } & Interactive);

/** What the scene group's template reads: one record per drawn item. */
export interface SceneRecord {
  id: string;
  key: string;
  kind: string;
  x: number; y: number;
  /** SVG path data, or points as x, y interleaved (a path's `xy`, BL-6). */
  d: string | number[] | Float32Array;
  fill: string; stroke: string; sw: number; dash: string; op: number;
  text: string; tx: number; ty: number; size: number; weight: number; family: string; tcolor: string;
  /** 3D: position, rotation (radians), scale, colour, primitive; null geometry means no custom buffers. */
  x3?: number; y3?: number; z3?: number; rx3?: number; ry3?: number; rz3?: number; sx3?: number; sy3?: number; sz3?: number; shape?: string; look?: 'matte' | 'glass' | 'unlit'; geometry?: Geometry | { surface: Geometry | null; clip: Clip } | null;
  /** 3D: roughness and metallic, 0..1; null keeps the look's own. */
  rough?: number | null; metal?: number | null; castShadow?: boolean;
  drag?: Record<string, unknown>;
  meta?: Record<string, unknown>;
  inert: boolean;
  /** Bounds in the scene's px: left, top, right, bottom. */
  bb: [number, number, number, number];
}

type Make<K extends SceneItem['kind']> = (p: Omit<Extract<SceneItem, { kind: K }>, 'kind'>) => Extract<SceneItem, { kind: K }>;
const make = <K extends SceneItem['kind']>(kind: K): Make<K> => (p) => ({ kind, ...p }) as Extract<SceneItem, { kind: K }>;

/** The helpers a program gets as its second argument. */
export const ui = {
  arrow, lathe, tube, tubeColors, plot, niceStep,
  /** Each copy remains a scene item with its own key, material and drag. */
  copies: (geometry: Geometry, items: Omit<Extract<SceneItem, { kind: 'mesh3d' }>, 'kind'|'shape'|'geometry'>[]) =>
    items.map(item => ({ ...item, kind: 'mesh3d' as const, shape: 'indexed' as const, geometry })),
  group: make('group'), rect: make('rect'), circle: make('circle'), ellipse: make('ellipse'), line: make('line'),
  points: make('points'), polyline: make('polyline'), path: make('path'), text: make('text'), mesh3d: make('mesh3d'), raster: make('raster'), polyline3: make('polyline3'),
  /** A drag target: entry `key`'s `field` in the overrides input named `input`. */
  override: (input: string, key: string, field: string): DragTarget => ({ input, key, field }),
  /** A drag target: the number input named `input` itself. */
  input: (input: string): DragTarget => ({ input }),
  /** A text's box before drawing it (BL-15): { width, height, ascent, lines }, as Iron will lay it out. */
  measure: (content: string, o: { fontSize?: number; fontWeight?: number } = {}) => measureText(content, o),
  /** Text items placed so none overlaps another or an `avoid` box: each tries right of its anchor, then
   *  left, above, below and the corners, `gap` px off (then further out), inside `within` when given. */
  labels: (items: LabelSpec[], o: { avoid?: Box[]; gap?: number; within?: Box } = {}): SceneItem[] => placeLabels(items, o),
  /** Formats a number: fmt(0.1234, 3) is "0.123". */
  fmt: (x: number, digits = 3) => (Number.isFinite(x) ? x.toFixed(digits) : '–'),
  /** Where items of `sizes` (widths in a row, heights in a column) start, `gap` apart from x, y. */
  stack: (o: { x?: number; y?: number; flexDirection?: 'row' | 'column'; gap?: number; sizes: number[] }): { x: number; y: number }[] => {
    if ('dir' in o) throw new Error('ui.stack: use flexDirection, not dir');
    const dir = o.flexDirection ?? (o as Record<string, unknown>)['flex-direction'];
    let at = 0;
    return o.sizes.map((size) => {
      const p = dir === 'row' ? { x: (o.x ?? 0) + at, y: o.y ?? 0 } : { x: o.x ?? 0, y: (o.y ?? 0) + at };
      at += size + (o.gap ?? 16);
      return p;
    });
  },
  /** n cells of a grid `width` wide, `columns` across, row by row from x, y: each { x, y, width, height } (`height`: square unless given). */
  grid: (o: { x?: number; y?: number; width: number; columns: number; n: number; gap?: number; height?: number }): { x: number; y: number; width: number; height: number }[] => {
    if ('w' in o || 'h' in o) throw new Error('ui.grid: use width / height, not w / h');
    const cols = Math.max(1, Math.round(o.columns)), gap = o.gap ?? 16;
    const cw = (o.width - gap * (cols - 1)) / cols, ch = o.height ?? cw;
    return Array.from({ length: Math.max(0, o.n) }, (_, k) => ({ x: (o.x ?? 0) + (k % cols) * (cw + gap), y: (o.y ?? 0) + Math.floor(k / cols) * (ch + gap), width: cw, height: ch }));
  },
};

type Box = [number, number, number, number];
type LabelSpec = { key: string; x: number; y: number; content: string; fontSize?: number; fontWeight?: number; fill?: string; meta?: Record<string, unknown> };

/** `ui.labels`: greedy, in the order given; a label that fits nowhere takes the place it overlaps least. */
function placeLabels(items: LabelSpec[], o: { avoid?: Box[]; gap?: number; within?: Box }): SceneItem[] {
  const gap = o.gap ?? 4;
  const taken: Box[] = [...(o.avoid ?? [])];
  const area = (a: Box, b: Box) => Math.max(0, Math.min(a[2], b[2]) - Math.max(a[0], b[0])) * Math.max(0, Math.min(a[3], b[3]) - Math.max(a[1], b[1]));
  const outside = (b: Box) => (o.within ? Math.max(0, o.within[0] - b[0]) + Math.max(0, b[2] - o.within[2]) + Math.max(0, o.within[1] - b[1]) + Math.max(0, b[3] - o.within[3]) : 0);
  return items.map((it) => {
    const raw = it as Record<string, unknown>;
    if ('size' in raw) throw new Error(`ui.labels "${it.key}": use fontSize, not size`);
    if ('weight' in raw) throw new Error(`ui.labels "${it.key}": use fontWeight, not weight`);
    const fontSize = (it.fontSize ?? raw['font-size'] ?? 12) as number;
    const fontWeight = (it.fontWeight ?? raw['font-weight']) as number | undefined;
    const m = measureText(it.content, { fontSize, fontWeight });
    const { x, y } = it;
    // Eight places around the anchor, then the same further out (a leader-less second and third ring).
    const spots: [number, number][] = [0, 1, 2].flatMap((ring) => {
      const g = gap + ring * m.height;
      return [
        [x + g, y - m.height / 2], [x - g - m.width, y - m.height / 2], [x - m.width / 2, y - g - m.height], [x - m.width / 2, y + g],
        [x + g, y - g - m.height], [x - g - m.width, y - g - m.height], [x + g, y + g], [x - g - m.width, y + g],
      ] as [number, number][];
    });
    let best = spots[0], cost = Infinity;
    for (const [sx, sy] of spots) {
      const b: Box = [sx, sy, sx + m.width, sy + m.height];
      const c = taken.reduce((t, a) => t + area(a, b), 0) + outside(b) * m.height;
      if (c < cost) { best = [sx, sy]; cost = c; }
      if (c === 0) break;
    }
    taken.push([best[0], best[1], best[0] + m.width, best[1] + m.height]);
    return ui.text({ key: it.key, x: r(best[0]), y: r(best[1]), content: it.content, fontSize, dominantBaseline: 'hanging', ...(fontWeight ? { fontWeight } : {}), ...(it.fill ? { fill: it.fill } : {}), ...(it.meta ? { meta: it.meta } : {}) });
  });
}

const n = (v: unknown, d = 0) => (typeof v === 'number' && Number.isFinite(v) ? v : d);
const r = (x: number) => Math.round(x * 1000) / 1000;

/** A theme token's colour by name, as the model's `_ui.tokens` input carries it for the theme shown. */
export type Tokens = ReadonlyMap<string, string>;

/** `_ui.tokens` ([name, colour] pairs; a colour as Iron passes it, [r, g, b, a] in 0..1) as `Tokens`. */
export function tokensOf(pairs: unknown): Tokens {
  const out = new Map<string, string>();
  if (!Array.isArray(pairs)) return out;
  const b = (x: unknown) => Math.max(0, Math.min(255, Math.round(n(x) * 255))).toString(16).padStart(2, '0');
  for (const p of pairs) {
    if (!Array.isArray(p) || typeof p[0] !== 'string') continue;
    const c = p[1];
    if (Array.isArray(c) && c.length >= 3) out.set(p[0], `#${b(c[0])}${b(c[1])}${b(c[2])}${b(c.length > 3 ? c[3] : 1)}`);
    else if (typeof c === 'string') out.set(p[0], hexColour(c));
  }
  return out;
}

/** CSS-ish colours to `#rrggbbaa`: hex (3, 4, 6, 8 digits), rgb()/rgba(), a few names, 'none',
 *  and a theme token `'@name'` from `tokens` (its colour in the theme shown). */
export function hexColour(c: unknown, fallback = '#00000000', tokens?: Tokens): string {
  if (typeof c !== 'string' || !c.trim()) return fallback;
  const s = c.trim().toLowerCase();
  // As in SVG: 'none' paints nothing, whatever the default would have been.
  if (s === 'none' || s === 'transparent') return '#00000000';
  if (s.startsWith('@')) {
    const got = tokens?.get(s.slice(1));
    if (got) return got;
    throw new Error(`"${c}" is not a theme token${tokens?.size ? ` (tokens: ${[...tokens.keys()].map((k) => '@' + k).join(', ')})` : ''}; make one with tx.token(name, { light, dark })`);
  }
  const named: Record<string, string> = { black: '#000000', white: '#ffffff', red: '#ff0000', green: '#008000', blue: '#0000ff', gray: '#808080', grey: '#808080', orange: '#ffa500', amber: '#ffbf00', yellow: '#ffff00', purple: '#800080', cyan: '#00ffff', magenta: '#ff00ff', teal: '#008080', navy: '#000080', gold: '#ffd700', silver: '#c0c0c0', brown: '#a52a2a', pink: '#ffc0cb', lime: '#00ff00', maroon: '#800000', olive: '#808000', crimson: '#dc143c', coral: '#ff7f50', darkgray: '#a9a9a9', lightgray: '#d3d3d3', dimgray: '#696969' };
  const h = named[s] ?? s;
  let m = /^#([0-9a-f]{3,4})$/.exec(h);
  if (m) return `#${[...m[1]].map((ch) => ch + ch).join('')}${m[1].length === 3 ? 'ff' : ''}`;
  m = /^#([0-9a-f]{6})([0-9a-f]{2})?$/.exec(h);
  if (m) return `#${m[1]}${m[2] ?? 'ff'}`;
  m = /^rgba?\(\s*([\d.]+)[ ,]+([\d.]+)[ ,]+([\d.]+)(?:[ ,/]+([\d.]+%?))?\s*\)$/.exec(h);
  if (m) {
    const a = m[4] === undefined ? 1 : m[4].endsWith('%') ? parseFloat(m[4]) / 100 : parseFloat(m[4]);
    const b = (x: number) => Math.max(0, Math.min(255, Math.round(x))).toString(16).padStart(2, '0');
    return `#${b(+m[1])}${b(+m[2])}${b(+m[3])}${b(a * 255)}`;
  }
  m = /^hsla?\(\s*([\d.]+)(?:deg)?[ ,]+([\d.]+)%[ ,]+([\d.]+)%(?:[ ,/]+([\d.]+%?))?\s*\)$/.exec(h);
  if (m) {
    const [H, S, L] = [+m[1] / 360, +m[2] / 100, +m[3] / 100];
    const q = L < 0.5 ? L * (1 + S) : L + S - L * S, p = 2 * L - q;
    const t = (x: number) => { x = (x + 1) % 1; return x < 1 / 6 ? p + (q - p) * 6 * x : x < 0.5 ? q : x < 2 / 3 ? p + (q - p) * (2 / 3 - x) * 6 : p; };
    const a = m[4] === undefined ? 1 : m[4].endsWith('%') ? parseFloat(m[4]) / 100 : parseFloat(m[4]);
    const b = (x: number) => Math.round(Math.max(0, Math.min(1, x)) * 255).toString(16).padStart(2, '0');
    return `#${b(t(H + 1 / 3))}${b(t(H))}${b(t(H - 1 / 3))}${b(a)}`;
  }
  // Any other CSS colour, as a canvas reads it.
  const parsed = cssColour(s);
  if (parsed) return parsed;
  throw new Error(`"${c}" is not a CSS colour`);
}

let probe: OffscreenCanvasRenderingContext2D | null | undefined;
function cssColour(c: string): string | null {
  if (probe === undefined) probe = typeof OffscreenCanvas === 'undefined' ? null : new OffscreenCanvas(1, 1).getContext('2d');
  if (!probe) return null;
  probe.fillStyle = '#010203';
  probe.fillStyle = c;
  const got = String(probe.fillStyle);
  if (got === '#010203' && c !== '#010203') return null;
  return got.startsWith('#') ? hexColour(got) : hexColour(got.replace(/^rgba?/, 'rgba'));
}

/** An item's bounds: its outline's points (control points for curves), or a text's measured box. */
function bounds(rec: SceneRecord, where: string): [number, number, number, number] {
  const wh = (rec as any)._wh as [number, number] | undefined;
  if (rec.kind === 'text') { delete (rec as any)._wh; return [r(rec.tx), r(rec.ty), r(rec.tx + wh![0]), r(rec.ty + wh![1])]; }
  if (rec.kind === 'mesh3d') return [rec.x, rec.y, rec.x, rec.y];
  if (wh) { delete (rec as any)._wh; const h = rec.stroke.endsWith('00') ? 0 : rec.sw / 2; return [r(rec.x - h), r(rec.y - h), r(rec.x + wh[0] + h), r(rec.y + wh[1] + h)]; }
  const k = typeof rec.d === 'string' && (rec.kind === 'circle' || rec.kind === 'ellipse') ? /A ([\d.]+) ([\d.]+)/.exec(rec.d) : null;
  if (k) return [r(rec.x - +k[1]), r(rec.y - +k[2]), r(rec.x + +k[1]), r(rec.y + +k[2])];
  const nums = typeof rec.d === 'string' ? (rec.d.match(/-?\d*\.?\d+(?:e-?\d+)?/gi) ?? []).map(Number) : rec.d;
  let [l, t, rr, b] = [Infinity, Infinity, -Infinity, -Infinity];
  for (let i = 0; i + 1 < nums.length; i += 2) {
    if (!Number.isFinite(nums[i]) || !Number.isFinite(nums[i + 1])) {
      if (rec.kind === 'points') throw new Error(`${where}: finite coordinates required`);
      continue;   // a gap in path xy
    }
    l = Math.min(l, nums[i]); rr = Math.max(rr, nums[i]); t = Math.min(t, nums[i + 1]); b = Math.max(b, nums[i + 1]);
  }
  if (!Number.isFinite(l)) return [rec.x, rec.y, rec.x, rec.y];
  const h = rec.stroke.endsWith('00') ? 0 : rec.sw / 2;
  return [r(rec.x + l - h), r(rec.y + t - h), r(rec.x + rr + h), r(rec.y + b + h)];
}

/** Multiply a colour's alpha. */
function fade(hex: string, k: number): string {
  if (k >= 1) return hex;
  const a = parseInt(hex.slice(7, 9), 16);
  return hex.slice(0, 7) + Math.round(a * Math.max(0, k)).toString(16).padStart(2, '0');
}

/** A key as a repeat item's id (`#group/~id`): itself when it is letters, digits,
 *  `_` and `-` (64 at most), else those characters and a hash of the whole, so two
 *  keys never share an id. The id is already a valid item key, so Rust keeps it. */
export function itemId(key: string): string {
  if (/^[A-Za-z0-9_-]{1,64}$/.test(key)) return key;
  let h = 0x811c9dc5;
  for (const b of new TextEncoder().encode(key)) h = Math.imul(h ^ b, 0x01000193) >>> 0;
  return `${key.replace(/[^A-Za-z0-9-]/g, '').slice(0, 24)}_${h.toString(36)}`;
}

/**
 * Flatten and normalise a scene. `inputs` are the model's input names, which
 * a drag may drive (Iron finds the leaf each reads). Throws on a malformed item, so
 * the code model shows the error rather than drawing half a scene.
 *
 * An item's key is what the program gave it, exactly: a group does not prefix
 * its children's keys and nothing is rewritten or suffixed, so regrouping or
 * reordering items never changes a key that overrides or a selection hold
 * (`itemId` makes its repeat id). Two items with one key are an error.
 */
/** A raster item as its own repeat group draws it (BL-6): one image of cols × rows cells. */
export interface RasterRecord {
  id: string; key: string; x: number; y: number; w: number; h: number; cols: number; rows: number;
  values: number[]; colormap: string; palette: string[] | null; lo: number | null; hi: number | null;
  drag?: Record<string, unknown>; meta?: Record<string, unknown>;
}

/** A 3D line as its own repeat group draws it (BL-6): points x, y, z interleaved. */
export interface LineRecord { id: string; key: string; points: number[]; color: string }

export function normaliseScene(scene: unknown, inputs: string[], actions?: Record<string, unknown>, tokens?: Tokens): { columns: Map<ArrayLike<number>, Float32Array | Uint32Array>; pointXY?: Float32Array; scene: SceneRecord[]; rasters: RasterRecord[]; lines: LineRecord[]; warnings: string[] } {
  const colour = (c: unknown, fallback: string) => hexColour(c, fallback, tokens);
  const columns = new Map<ArrayLike<number>, Float32Array | Uint32Array>();
  const batches: SceneRecord[] = [];
  let pointFloats = 0;
  const out: SceneRecord[] = [];
  const rasters: RasterRecord[] = [];
  const lines: LineRecord[] = [];
  const warnings: string[] = [];
  const seen = new Set<string>();
  /** Item id -> key: two keys may not share an id (`itemId` shortens and hashes odd ones). */
  const ids = new Map<string, string>();
  if (scene === undefined || scene === null) return { columns, scene: out, rasters, lines, warnings };
  if (!Array.isArray(scene)) throw new Error('scene must be an array of items');
  const target = (t: DragTarget | undefined, where: string) => {
    if (!t || typeof t !== 'object' || typeof t.input !== 'string') throw new Error(`${where}: drag.drives must be ui.override(input, key, field) or ui.input(name)`);
    if (!inputs.includes(t.input)) throw new Error(`${where}: drag.drives names input "${t.input}", which is not one of this model's inputs (${inputs.join(', ') || 'none'})`);
    return { input: t.input, key: t.key ?? '', field: t.field ?? (t.key ? 'v' : 'value') };
  };
  /** Accept CSS/SVG kebab-case spellings (`font-size`, `stroke-width`, …) as their camelCase form. */
  const kebab = (raw: Record<string, unknown>) => {
    const o: Record<string, unknown> = {};
    for (const [k, v] of Object.entries(raw)) o[k.includes('-') ? k.replace(/-([a-z])/g, (_, c) => c.toUpperCase()) : k] = v;
    return o;
  };
  const walk = (items: unknown[], ox: number, oy: number, op: number) => {
    for (const raw of items) {
      if (raw === null || raw === undefined || raw === false) continue;
      if (typeof raw !== 'object' || typeof (raw as { kind?: unknown }).kind !== 'string') throw new Error(`scene item ${JSON.stringify(raw)?.slice(0, 80)} has no kind`);
      const it = kebab(raw as Record<string, unknown>) as SceneItem & Record<string, unknown>;
      const key = it.key === undefined || it.key === null ? '' : String(it.key);
      if (!key) throw new Error(`a ${it.kind} has no key: every scene item needs a stable, unique key`);
      const where = `${it.kind} "${key}"`;
      if (it.drag && 'action' in it.drag) {
        const { action } = it.drag;
        if (typeof action !== 'string' || !action.trim()) throw new Error(`${where}: drag.action needs a nonempty action name`);
        if ('drives' in it.drag) throw new Error(`${where}: choose drag.action or drag.drives, not both`);
        if (actions && (!Object.hasOwn(actions, action) || typeof actions[action] !== 'function')) {
          throw new Error(`${where}: unknown drag.action ${JSON.stringify(action)}; available actions: ${Object.keys(actions).join(', ') || 'none'}`);
        }
      }
      if (seen.has(key)) throw new Error(`two scene items share the key "${key}": keys are unique across the whole scene (a group does not prefix its children's)`);
      seen.add(key);
      const id = itemId(key);
      if (ids.has(id)) throw new Error(`the keys "${ids.get(id)}" and "${key}" name one item (${id}); use letters, digits, _ and - in keys`);
      ids.set(id, key);
      if ('dash' in it) throw new Error(`${where}: use strokeDasharray, not dash`);
      if (it.kind === 'group') {
        walk((it as any).children ?? [], ox + n((it as any).x), oy + n((it as any).y), op * n((it as any).opacity, 1));
        continue;
      }
      if (it.kind === 'polyline3') {
        const pts = (it as any).points as [number, number, number][];
        if (!Array.isArray(pts) || pts.length < 2) throw new Error(`${where}: points must hold at least two [x, y, z]`);
        // A NaN point breaks the line; JSON carries it as null.
        lines.push({ id, key, points: pts.flatMap((p) => [0, 1, 2].map((k) => (Number.isFinite(p?.[k]) ? r(p[k]) : NaN))), color: fade(colour((it as any).color, '#495057ff'), n((it as any).opacity, 1) * op) });
        continue;
      }
      if (it.kind === 'raster') {
        const g = it as any;
        if ('w' in g || 'h' in g) throw new Error(`${where}: use width / height, not w / h`);
        const cols = Math.floor(n(g.cols)), rows = Math.floor(n(g.rows));
        if (!(cols >= 1 && rows >= 1 && cols <= 4096 && rows <= 4096)) throw new Error(`${where}: cols and rows are whole numbers from 1 to 4096`);
        if (!g.values || typeof g.values.length !== 'number' || g.values.length !== cols * rows) throw new Error(`${where}: values holds cols × rows = ${cols * rows} numbers, row by row`);
        const palette = Array.isArray(g.palette) ? g.palette.map((c: unknown) => colour(c as string, '#00000000')) : null;
        const map = typeof g.colormap === 'string' ? g.colormap : 'viridis';
        if (!['viridis', 'magma', 'gray', 'rdbu'].includes(map)) throw new Error(`${where}: colormap is viridis, magma, gray or rdbu (or give palette: colours)`);
        const rec: RasterRecord = {
          id, key, x: r(n(g.x) + ox), y: r(n(g.y) + oy), w: n(g.width, cols), h: n(g.height, rows), cols, rows,
          // A Float32Array too (JSON would make it a record); NaN (a clear cell) goes as null.
          values: Array.from(g.values as ArrayLike<number>, (v) => (Number.isFinite(v) ? v : NaN)),
          colormap: map, palette, lo: Number.isFinite(g.lo) ? g.lo : null, hi: Number.isFinite(g.hi) ? g.hi : null,
        };
        if (g.drag && typeof g.drag.action === 'string') rec.drag = { action: g.drag.action };
        if (g.meta !== undefined) rec.meta = g.meta;
        rasters.push(rec);
        continue;
      }
      const rec: SceneRecord = { id, key, kind: it.kind, x: 0, y: 0, d: '', fill: '#00000000', stroke: '#00000000', sw: 1, dash: '', op: r(op * n((it as any).opacity, 1)), text: '', tx: 0, ty: 0, size: 14, weight: 400, family: 'Inter', tcolor: '#00000000', inert: it.inert ?? false, bb: [0, 0, 0, 0] };
      const paint = (defFill: string, defStroke: string) => {
        const p = it as Paint;
        rec.fill = colour(p.fill, defFill);
        rec.stroke = colour(p.stroke, defStroke);
        rec.sw = n(p.strokeWidth, 1);
        rec.dash = typeof p.strokeDasharray === 'string' ? p.strokeDasharray.replace(/,/g, ' ') : Array.isArray(p.strokeDasharray) ? (p.strokeDasharray as number[]).join(' ') : '';
      };
      const num = (k: string) => {
        const v = (it as any)[k];
        if (typeof v !== 'number' || !Number.isFinite(v)) throw new Error(`${where}: ${k} must be a finite number, got ${JSON.stringify(v)}`);
        return v;
      };
      switch (it.kind) {
        case 'circle': {
          const R = Math.abs(num('r'));
          rec.x = num('cx'); rec.y = num('cy');
          rec.d = `M ${-R} 0 A ${R} ${R} 0 1 0 ${R} 0 A ${R} ${R} 0 1 0 ${-R} 0 Z`;
          paint('#000000ff', '#00000000');
          break;
        }
        case 'ellipse': {
          const a = Math.abs(num('rx')), b = Math.abs(num('ry'));
          rec.x = num('cx'); rec.y = num('cy');
          rec.d = `M ${-a} 0 A ${a} ${b} 0 1 0 ${a} 0 A ${a} ${b} 0 1 0 ${-a} 0 Z`;
          paint('#000000ff', '#00000000');
          break;
        }
        case 'rect': {
          if ('w' in it || 'h' in it) throw new Error(`${where}: use width / height, not w / h`);
          let w = num('width'), h = num('height'), x = num('x'), y = num('y');
          if (w < 0) { x += w; w = -w; }
          if (h < 0) { y += h; h = -h; }
          const k = Math.min(n((it as any).borderRadius ?? (it as any).rx), w / 2, h / 2);
          rec.x = x; rec.y = y;
          (rec as any)._wh = [w, h];
          rec.d = k > 0
            ? `M ${k} 0 H ${w - k} A ${k} ${k} 0 0 1 ${w} ${k} V ${h - k} A ${k} ${k} 0 0 1 ${w - k} ${h} H ${k} A ${k} ${k} 0 0 1 0 ${h - k} V ${k} A ${k} ${k} 0 0 1 ${k} 0 Z`
            : `M 0 0 H ${w} V ${h} H 0 Z`;
          paint('#000000ff', '#00000000');
          break;
        }
        case 'line': {
          rec.x = num('x1'); rec.y = num('y1');
          rec.d = `M 0 0 L ${r(num('x2') - rec.x)} ${r(num('y2') - rec.y)}`;
          paint('#00000000', '#000000ff');
          break;
        }
        case 'polyline': {
          const pts = (it as any).points as [number, number][];
          if (!Array.isArray(pts) || pts.length < 2) throw new Error(`${where}: points must hold at least two [x, y] pairs`);
          rec.x = n(pts[0][0]); rec.y = n(pts[0][1]);
          rec.d = pts.map(([x, y], i) => `${i ? 'L' : 'M'} ${r(n(x) - rec.x)} ${r(n(y) - rec.y)}`).join(' ') + ((it as any).closed ? ' Z' : '');
          paint((it as any).closed ? '#000000ff' : '#00000000', (it as any).closed ? '#00000000' : '#000000ff');
          break;
        }
        case 'points': {
          const { xy, diameter = 3 } = it;
          if (!(xy instanceof Float32Array) || xy.length % 2 || (pointFloats += xy.length) > 200_000)
            throw new Error(`${where}: expected Float32Array XY pairs, at most 100000 points per scene`);
          if (!Number.isFinite(diameter) || diameter <= 0)
            throw new Error(`${where}: a positive finite diameter is required`);
          rec.x = n(it.x); rec.y = n(it.y);
          rec.d = xy;
          batches.push(rec);
          rec.stroke = colour(it.color, '#495057ff');
          rec.sw = diameter;
          break;
        }
        case 'path': {
          const xy = (it as any).xy as ArrayLike<number> | undefined;
          rec.x = n((it as any).x); rec.y = n((it as any).y);
          if (xy !== undefined) {
            // Points as numbers (a Float32Array too, which JSON would turn into a record): no SVG text.
            if (typeof xy.length !== 'number' || xy.length < 4 || xy.length % 2) throw new Error(`${where}: xy holds x, y pairs, at least two`);
            rec.d = Array.from(xy, (v) => (Number.isFinite(v) ? r(v) : NaN));
          } else if (typeof (it as any).d === 'string') rec.d = (it as any).d;
          else throw new Error(`${where}: a path needs d (SVG path data) or xy (x, y pairs)`);
          paint('#000000ff', '#00000000');
          break;
        }
        case 'text': {
          for (const [old, want] of [['size', 'fontSize'], ['weight', 'fontWeight'], ['family', 'fontFamily'], ['align', 'textAnchor / textAlign'], ['baseline', 'dominantBaseline']]) {
            if (old in it) throw new Error(`${where}: use ${want}, not ${old}`);
          }
          const t = it as Extract<SceneItem, { kind: 'text' }>;
          rec.x = num('x'); rec.y = num('y');
          rec.text = String(t.content ?? '');
          rec.size = n(t.fontSize, 14);
          rec.weight = n(t.fontWeight, 400);
          rec.family = typeof t.fontFamily === 'string' ? t.fontFamily : 'Inter';
          rec.tcolor = colour(t.fill, '#111111ff');
          // Iron places a text by its top left: measured (BL-15), so an anchor and its bounds match the drawing.
          const m = measureText(rec.text, { fontSize: rec.size, fontWeight: rec.weight });
          const centered = t.textAnchor === 'middle' || t.textAlign === 'center';
          const right = t.textAnchor === 'end' || t.textAlign === 'right';
          rec.tx = rec.x - (centered ? m.width / 2 : right ? m.width : 0);
          const base = t.dominantBaseline ?? 'alphabetic';
          rec.ty = rec.y - (base === 'hanging' || base === 'top' ? 0 : base === 'middle' ? m.height / 2 : base === 'text-after-edge' || base === 'bottom' ? m.height : m.ascent);
          (rec as any)._wh = [m.width, m.height];
          break;
        }
        case 'mesh3d': {
          const m = it as Extract<SceneItem, { kind: 'mesh3d' }>;
          const v3 = (v: unknown, d: number): [number, number, number] => (Array.isArray(v) ? [n(v[0], d), n(v[1], d), n(v[2], d)] : [d, d, d]);
          if (!MESH_SHAPES.includes(m.shape)) throw new Error(`${where}: shape must be box, cylinder, sphere, plane, torus or indexed`);
          if (m.shape !== INDEXED_MESH_SHAPE && m.geometry !== undefined) throw new Error(`${where}: geometry requires shape ${INDEXED_MESH_SHAPE}`);
          rec.geometry = m.shape === INDEXED_MESH_SHAPE ? indexedGeometry(m.geometry, where, columns) : null;
          if (m.clip !== undefined) {
            const plane = m.clip?.plane;
            if (!Array.isArray(plane) || plane.length !== 4 || !plane.every(v => Number.isFinite(v) && Number.isFinite(Math.fround(v))) ||
                !plane.slice(0,3).some(v => Math.fround(v) !== 0)) throw Error(`${where}: clip.plane needs four finite values and a nonzero normal`);
            const clip: Clip = { plane: [...plane] };
            if (m.clip.cap !== undefined) clip.cap = indexedGeometry(m.clip.cap, where + '.clip.cap', columns);
            rec.geometry = { surface: rec.geometry, clip };
          }
          rec.shape = m.shape === 'box' || m.shape === 'plane' ? 'cube' : m.shape;
          [rec.x3, rec.y3, rec.z3] = v3(m.pos, 0);
          [rec.rx3, rec.ry3, rec.rz3] = v3(m.rot, 0);
          [rec.sx3, rec.sy3, rec.sz3] = v3(m.scale, 1);
          if (m.shape === 'plane') rec.sy3 = Math.min(rec.sy3, 0.001);
          // The 3D template draws no separate opacity: it goes in the colour's alpha.
          rec.fill = fade(colour(m.color, '#b0b0b0ff'), n((m as { opacity?: number }).opacity, 1));
          if (m.glass && m.unlit) throw new Error(`${where}: choose glass or unlit`);
          rec.castShadow = m.castShadow !== false;
          rec.look = m.glass ? 'glass' : m.unlit ? 'unlit' : 'matte';
          const unit = (name: 'roughness' | 'metallic') => {
            const v = m[name];
            if (v === undefined) return null;
            if (typeof v !== 'number' || !(v >= 0 && v <= 1)) throw new Error(`${where}: ${name} must be a number from 0 to 1, got ${JSON.stringify(v)}`);
            if (m.unlit) throw new Error(`${where}: unlit has no ${name}`);
            return v;
          };
          rec.rough = unit('roughness'); rec.metal = unit('metallic');
          rec.x = rec.x3; rec.y = rec.y3;
          break;
        }
        default:
          throw new Error(`${where}: unknown kind (circle, ellipse, rect, line, polyline, points, path, text, group, mesh3d)`);
      }
      rec.x = r(rec.x + ox); rec.y = r(rec.y + oy); rec.tx = r(rec.tx + ox); rec.ty = r(rec.ty + oy);
      rec.bb = bounds(rec, where);
      rec.fill = fade(rec.fill, op); rec.stroke = fade(rec.stroke, op); rec.tcolor = fade(rec.tcolor, op);
      if (it.meta !== undefined) rec.meta = it.meta;
      if (it.name) (rec as any).name = it.name;
      if (it.drag && 'action' in it.drag) {
        // A stroke: the pointer's path goes to the model's action (BL-5), not to a value.
        rec.drag = { action: it.drag.action };
        rec.inert = false;
      } else if (it.drag) {
        const g = it.drag;
        const axis = g.axis ?? (g.drives && 'x' in (g.drives as object) && 'y' in (g.drives as object) ? 'xy' : 'y');
        const both = axis === 'xy';
        const dx = both ? (g.drives as { x: DragTarget }).x : axis === 'x' ? (g.drives as DragTarget) : undefined;
        const dy = both ? (g.drives as { y: DragTarget }).y : axis === 'y' ? (g.drives as DragTarget) : undefined;
        const tx = dx && target(dx, where), ty = dy && target(dy, where);
        if (tx && ty && (tx.input !== ty.input || tx.key !== ty.key)) throw new Error(`${where}: an 'xy' drag drives two fields of one entry`);
        const t = tx ?? ty!;
        const val = (a: 'x' | 'y') => (typeof g.value === 'number' ? g.value : g.value && typeof g.value === 'object' ? n(g.value[a], a === 'x' ? rec.x : rec.y) : a === 'x' ? rec.x : rec.y);
        rec.drag = {
          input: t.input, key: t.key,
          fx: tx ? tx.field : '', fy: ty ? ty.field : '', vx: val('x'), vy: val('y'), scale: n(g.scale, 1),
          minx: g.min ?? null, maxx: g.max ?? null, miny: g.min ?? null, maxy: g.max ?? null,
          snapx: tx ? (g.snap ?? []) : [], snapy: ty ? (g.snap ?? []) : [],
        };
        rec.inert = false;
      }
      out.push(rec);
    }
  };
  walk(scene, 0, 0, 1);
  if (out.length > 5000) throw new Error(`the scene has ${out.length} items; at most 5000 (draw a lattice or heatmap as one raster)`);
  if (rasters.length > 64) throw new Error(`the scene has ${rasters.length} rasters; at most 64`);
  if (lines.length > 2000) throw new Error(`the scene has ${lines.length} 3D lines; at most 2000`);
  // Snapshot reusable model memory once, in painter order, after bounds.
  if (!batches.length) return { columns, scene: out, rasters, lines, warnings };
  const pointXY = new Float32Array(pointFloats);
  let offset = 0;
  for (const item of batches) {
    const xy = item.d as Float32Array;
    pointXY.set(xy, offset);
    offset += xy.length;
    Object.assign(item, { pointCount: xy.length / 2, d: '' });
  }
  return { columns, scene: out, rasters, lines, warnings, pointXY };
}
