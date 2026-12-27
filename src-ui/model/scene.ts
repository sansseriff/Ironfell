/**
 * A code model's scene (plans/specs/code-model-experiment.md §2.3): the keyed
 * shapes a program makes (`ui.circle({ key, cx, cy, r })`, or the same object
 * literal), and the helpers it makes them with. `drawn.ts` says what each
 * kind is in the document.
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
   *  paint(args) as it moves, args { key, start, current, delta, phase: 'move' | 'end' | 'cancel', points: [x, y][]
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
export const MESH_SHAPES = ['box', 'cylinder', 'sphere', 'plane', 'torus', INDEXED_MESH_SHAPE] as const;
export { INDEXED_MESH_SHAPE };
export type MeshShape = (typeof MESH_SHAPES)[number];

const isNumericBuffer = (data: unknown): data is ArrayLike<number> =>
  Array.isArray(data) || (ArrayBuffer.isView(data) && !(data instanceof DataView) && !(data instanceof BigInt64Array) && !(data instanceof BigUint64Array));

/** A solid's columns, checked and copied. `where` begins what is said of a wrong one. */
export function indexedGeometry(source: Geometry | undefined, where: string, cache: Map<ArrayLike<number>, Float32Array | Uint32Array>) {
  if (!source || typeof source !== 'object' || Array.isArray(source)) {
    throw new Error(`${where}indexed mesh requires geometry { positions, indices }`);
  }
  function read(name: keyof Geometry, min: number, max: number, stride: number, count = 0) {
    const data = source![name];
    if (!isNumericBuffer(data)) throw new Error(`${where}geometry.${name} must be an array or numeric typed array`);
    if (!Number.isInteger(data.length) || data.length < min || data.length > max || data.length % stride)
      throw new Error(`${where}invalid geometry.${name} length`);
    const index = name === 'indices';
    const cached = cache.get(data);
    const same = cached && (cached instanceof Uint32Array) === index;
    if (same && !index && name !== 'colors') return cached;
    const values = same ? cached : index ? new Uint32Array(data.length) : new Float32Array(data.length);
    for (let i = 0; i < data.length; i++) {
      const x = data[i];
      if (!Number.isFinite(x) || !Number.isFinite(Math.fround(x))) throw new Error(`${where}invalid geometry.${name} value`);
      if (index && (!Number.isInteger(x) || x < 0 || x >= count)) throw new Error(`${where}invalid vertex index`);
      if (name === 'colors' && (x < 0 || x > 1)) throw new Error(`${where}colors must be in [0,1]`);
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
  | ({ kind: 'text'; x: number; y: number; content: string; fontSize?: number; fill?: string; textAnchor?: 'start' | 'middle' | 'end'; textAlign?: 'left' | 'center' | 'right'; dominantBaseline?: 'hanging' | 'top' | 'middle' | 'capitals' | 'alphabetic' | 'text-after-edge' | 'bottom'; fontWeight?: number; fontFamily?: string; opacity?: number } & Interactive)
  | ({ kind: 'raster'; x: number; y: number; width?: number; height?: number; cols: number; rows: number; values: ArrayLike<number>;
       colormap?: 'viridis' | 'magma' | 'gray' | 'rdbu'; palette?: string[]; lo?: number; hi?: number } & Interactive)
  | ({ kind: 'mesh3d'; shape: MeshShape; geometry?: Geometry; clip?: Clip; pos: [number, number, number]; rot?: [number, number, number]; scale?: [number, number, number]; color?: string; opacity?: number; glass?: boolean; unlit?: boolean; castShadow?: boolean; roughness?: number; metallic?: number } & Interactive)
  | ({ kind: 'polyline3'; points: [number, number, number][]; color?: string; opacity?: number } & Interactive);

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

/** The colour `t` of the way between two `#rrggbbaa`. One that paints nothing has the other's hue, so that the way there is a fade. */
export function mixed(from: string, to: string, t: number): string {
  const [a, b] = [from, to].map((c) => [1, 3, 5, 7].map((i) => parseInt(c.slice(i, i + 2), 16))), [x, y] = [a[3] ? a : b, b[3] ? b : a];
  return '#' + [0, 1, 2, 3].map((i) => { const [p, q] = i < 3 ? [x[i], y[i]] : [a[3], b[3]]; return Math.round(p + (q - p) * t).toString(16).padStart(2, '0'); }).join('');
}

/** What each SVG word for a text's baseline is in Iron. */
const BASELINES: Record<string, string> = { hanging: 'top', top: 'top', middle: 'middle', capitals: 'capitals', alphabetic: 'alphabetic', 'text-after-edge': 'bottom', bottom: 'bottom' };

export function baseline(of: unknown): string {
  const word = BASELINES[of as string];
  if (!word) throw new Error(`dominantBaseline is ${Object.keys(BASELINES).join(', ')}, got ${JSON.stringify(of)}`);
  return word;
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

/** A key as a repeat item's id (`#group/~id`): itself when it is letters, digits,
 *  `_` and `-` (64 at most), else those characters and a hash of the whole, so two
 *  keys never share an id. The id is already a valid item key, so Rust keeps it. */
export function itemId(key: string): string {
  if (/^[A-Za-z0-9_-]{1,64}$/.test(key)) return key;
  let h = 0x811c9dc5;
  for (const b of new TextEncoder().encode(key)) h = Math.imul(h ^ b, 0x01000193) >>> 0;
  return `${key.replace(/[^A-Za-z0-9-]/g, '').slice(0, 24)}_${h.toString(36)}`;
}
