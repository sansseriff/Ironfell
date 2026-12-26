/**
 * What each kind of shape a program makes says to Iron, property by property
 * (plans/specs/one-graph.md, `OG-11`). A shape is a node of its own kind. For
 * each of the node's leaves (`drawn.json`, the same list the store reads) this
 * holds which of the program's properties it is worked out from, and how. The
 * model runtime makes one watcher of it, when the shape is made: what a
 * property changes is that leaf, and no other is looked at.
 */
import table from '../../core/iron_document/src/drawn.json';
import { hexColour as colourOf, indexedGeometry, INDEXED_MESH_SHAPE, MESH_SHAPES, type DragTarget, type Tokens } from './scene';
import { measureText } from './text-measure';

export type Props = Record<string, unknown>;
/** What encloses a shape: where, and how faded. */
export type Within = { x: number; y: number; opacity: number };
/** A shape's properties as they are now, read one at a time. */
export interface Now {
  get(k: string): unknown;
  within?: () => Within;
  tokens: Tokens;
}
export interface Leaf {
  /** The properties it is worked out from: with none of them given, the leaf stays as the document's. */
  of: string[];
  /** Said even so: Iron's own value for it is not the program's. */
  always?: boolean;
  /** Whether what encloses the shape moves it, or fades it. */
  within?: boolean;
  value(p: Now): unknown;
}
export interface Kind { type: keyof typeof table; at: number; leaves: (Leaf | undefined)[]; made?(p: Props, where: string): void }

const finite = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v);
const or = (v: unknown, d: number) => (finite(v) ? v : d);
const num = (p: Now, k: string): number => {
  const v = p.get(k);
  if (!finite(v)) throw new Error(`${k} must be a finite number, got ${JSON.stringify(v)}`);
  return v;
};
const place = (axis: 'x' | 'y', of: string[], value: (p: Now) => number, always = true): Leaf => ({ of, always, within: true, value: (p) => value(p) + (p.within?.()[axis] ?? 0) });
const colour = (of: string, fallback?: string): Leaf => ({ of: [of], always: fallback !== undefined, value: (p) => colourOf(p.get(of), fallback, p.tokens) });
/** A colour with what fades it in its alpha: 3D has no opacity of its own. */
const faded = (fallback: string): Leaf => ({
  of: ['color', 'opacity'], within: true, always: true,
  value: (p) => fade(colourOf(p.get('color'), fallback, p.tokens), or(p.get('opacity'), 1) * (p.within?.().opacity ?? 1)),
});
function fade(hex: string, k: number): string {
  if (k >= 1) return hex;
  const a = parseInt(hex.slice(7, 9), 16);
  return hex.slice(0, 7) + Math.round(a * Math.max(0, k)).toString(16).padStart(2, '0');
}
const opacity: Leaf = { of: ['opacity'], within: true, value: (p) => or(p.get('opacity'), 1) * (p.within?.().opacity ?? 1) };
/** Filled black and not stroked, as SVG has it, which is what the document's own shapes of the scene say too. */
const paint = {
  'fill.color': colour('fill'), 'stroke.color': colour('stroke'), 'appearance.opacity': opacity,
  'stroke.width': { of: ['strokeWidth'], value: (p) => or(p.get('strokeWidth'), 1) } as Leaf,
  'stroke.dash': { of: ['strokeDasharray'], value: (p) => { const v = p.get('strokeDasharray'); return typeof v === 'string' ? v.replace(/,/g, ' ') : Array.isArray(v) ? v.join(' ') : ''; } } as Leaf,
};
/** Drawn along and not filled. */
const along = { ...paint, 'fill.color': colour('fill', '#00000000'), 'stroke.color': colour('stroke', '#000000ff') };

/** A box from any two corners. */
const start = (p: Now, at: string, size: string) => { const s = num(p, size), v = num(p, at); return s < 0 ? v + s : v; };
const corner: Leaf = { of: ['borderRadius', 'rx'], value: (p) => or(p.get('borderRadius') ?? p.get('rx'), 0) };
const noShort = (p: Props) => { if ('w' in p || 'h' in p) throw new Error('use width / height, not w / h'); };

/** A path's points as they are, in an array of its own: the program may change its own in place. */
const points = (v: ArrayLike<number>) => (ArrayBuffer.isView(v) ? (v as Float32Array).slice() : Array.from(v, (x) => (finite(x) ? x : NaN)));

const measured = (p: Now) => measureText(String(p.get('content') ?? ''), { fontSize: or(p.get('fontSize'), 14), fontWeight: or(p.get('fontWeight'), 400) });
const box = ['content', 'fontSize', 'fontWeight'];

const triple = (k: string, i: number, d: number, less?: (p: Now, v: number) => number): Leaf => ({
  of: [k], always: !!less, value: (p) => { const v = p.get(k), x = Array.isArray(v) ? or(v[i], d) : d; return less ? less(p, x) : x; },
});
const unit = (k: string): Leaf => ({
  of: [k], value: (p) => {
    const v = p.get(k);
    if (v === undefined) return undefined;
    if (typeof v !== 'number' || !(v >= 0 && v <= 1)) throw new Error(`${k} must be a number from 0 to 1, got ${JSON.stringify(v)}`);
    if (p.get('unlit')) throw new Error(`unlit has no ${k}`);
    return v;
  },
});
const whole = (k: string): Leaf => ({ of: [k], always: true, value: (p) => {
  const n = Math.floor(or(p.get(k), 0));
  if (!(n >= 1 && n <= 4096)) throw new Error('cols and rows are whole numbers from 1 to 4096');
  return n;
} });

type Table = Record<string, { type: keyof typeof table; leaves: Record<string, Leaf>; made?: Kind['made'] }>;
const round = (rx: string, ry: string) => ({
  'transform2d.x': place('x', ['cx'], (p) => num(p, 'cx')), 'transform2d.y': place('y', ['cy'], (p) => num(p, 'cy')),
  'radius.rx': { of: [rx], always: true, value: (p) => Math.abs(num(p, rx)) } as Leaf, 'radius.ry': { of: [ry], always: true, value: (p) => Math.abs(num(p, ry)) } as Leaf, ...paint,
});
/** The place of what is drawn from an x and a y that need not be given. */
const loose = (axis: 'x' | 'y') => place(axis, [axis], (p) => or(p.get(axis), 0));
const kinds: Table = {
  rect: {
    type: 'rect', made: noShort, leaves: {
      'transform2d.x': place('x', ['x', 'width'], (p) => start(p, 'x', 'width')), 'transform2d.y': place('y', ['y', 'height'], (p) => start(p, 'y', 'height')),
      'size.w': { of: ['width'], always: true, value: (p) => Math.abs(num(p, 'width')) }, 'size.h': { of: ['height'], always: true, value: (p) => Math.abs(num(p, 'height')) },
      'corners.tl': corner, 'corners.tr': corner, 'corners.br': corner, 'corners.bl': corner, ...paint,
    },
  },
  circle: { type: 'ellipse', leaves: round('r', 'r') },
  ellipse: { type: 'ellipse', leaves: round('rx', 'ry') },
  line: {
    type: 'path', leaves: {
      'transform2d.x': place('x', ['x1'], (p) => num(p, 'x1')), 'transform2d.y': place('y', ['y1'], (p) => num(p, 'y1')),
      'path.d': { of: ['x1', 'y1', 'x2', 'y2'], always: true, value: (p) => [0, 0, num(p, 'x2') - num(p, 'x1'), num(p, 'y2') - num(p, 'y1')] }, ...along,
    },
  },
  polyline: {
    type: 'path', leaves: {
      'transform2d.x': place('x', [], () => 0), 'transform2d.y': place('y', [], () => 0),
      'path.d': {
        of: ['points', 'closed'], always: true, value: (p) => {
          const pts = p.get('points') as [number, number][];
          if (!Array.isArray(pts) || pts.length < 2) throw new Error('points must hold at least two [x, y] pairs');
          if (p.get('closed')) return pts.map(([x, y], i) => `${i ? 'L' : 'M'}${or(x, 0)} ${or(y, 0)}`).join('') + 'Z';
          return pts.flatMap(([x, y]) => [or(x, 0), or(y, 0)]);
        },
      },
      ...paint,
      // A closed one is a shape like another; an open one is a line.
      'fill.color': { of: ['fill', 'closed'], always: true, value: (p) => colourOf(p.get('fill'), p.get('closed') ? '#000000ff' : '#00000000', p.tokens) },
      'stroke.color': { of: ['stroke', 'closed'], always: true, value: (p) => colourOf(p.get('stroke'), p.get('closed') ? '#00000000' : '#000000ff', p.tokens) },
    },
  },
  points: {
    type: 'path', leaves: {
      'transform2d.x': loose('x'), 'transform2d.y': loose('y'),
      'path.d': {
        of: ['xy'], always: true, value: (p) => {
          const xy = p.get('xy');
          if (!(xy instanceof Float32Array) || xy.length % 2 || xy.length > 200_000) throw new Error('expected Float32Array XY pairs, at most 100000 points');
          if (!xy.every(Number.isFinite)) throw new Error('finite coordinates required');
          // With none left, nothing.
          if (!xy.length) return '';
          const column = (i: number) => { const out = new Float32Array(xy.length / 2); for (let k = 0; k < out.length; k++) out[k] = xy[2 * k + i]; return out; };
          return { series: { xs: column(0), ys: column(1), dots: true } };
        },
      },
      'fill.color': { of: [], always: true, value: () => '#00000000' }, 'stroke.color': colour('color', '#495057ff'),
      'stroke.width': { of: ['diameter'], always: true, value: (p) => { const d = p.get('diameter') ?? 3; if (!finite(d) || d <= 0) throw new Error('a positive finite diameter is required'); return d; } },
      'appearance.opacity': opacity,
    },
  },
  path: {
    type: 'path', leaves: {
      'transform2d.x': loose('x'), 'transform2d.y': loose('y'),
      'path.d': {
        of: ['d', 'xy'], always: true, value: (p) => {
          const xy = p.get('xy') as ArrayLike<number> | undefined, d = p.get('d');
          if (xy !== undefined) {
            if (typeof xy?.length !== 'number' || xy.length < 4 || xy.length % 2) throw new Error('xy holds x, y pairs, at least two');
            return points(xy);
          }
          if (typeof d !== 'string') throw new Error('a path needs d (SVG path data) or xy (x, y pairs)');
          return d;
        },
      }, ...paint,
    },
  },
  text: {
    type: 'text',
    made(p) {
      for (const [old, want] of [['size', 'fontSize'], ['weight', 'fontWeight'], ['family', 'fontFamily'], ['align', 'textAnchor / textAlign'], ['baseline', 'dominantBaseline']]) if (old in p) throw new Error(`use ${want}, not ${old}`);
    },
    leaves: {
      // Iron places a text by its top left. One anchored elsewhere is measured (BL-15).
      'transform2d.x': place('x', ['x', 'textAnchor', 'textAlign', ...box], (p) => {
        const middle = p.get('textAnchor') === 'middle' || p.get('textAlign') === 'center', end = p.get('textAnchor') === 'end' || p.get('textAlign') === 'right';
        return num(p, 'x') - (middle ? measured(p).width / 2 : end ? measured(p).width : 0);
      }),
      'transform2d.y': place('y', ['y', 'dominantBaseline', ...box], (p) => {
        const base = p.get('dominantBaseline') ?? 'alphabetic', y = num(p, 'y');
        if (base === 'hanging' || base === 'top') return y;
        const m = measured(p);
        return y - (base === 'middle' ? m.height / 2 : base === 'text-after-edge' || base === 'bottom' ? m.height : m.ascent);
      }),
      'text.content': { of: ['content'], value: (p) => String(p.get('content') ?? '') },
      'font.size': { of: ['fontSize'], value: (p) => or(p.get('fontSize'), 14) }, 'font.weight': { of: ['fontWeight'], value: (p) => or(p.get('fontWeight'), 400) },
      'fill.color': colour('fill', '#111111ff'), 'appearance.opacity': opacity,
    },
  },
  raster: {
    type: 'raster', made: noShort, leaves: {
      'transform2d.x': loose('x'), 'transform2d.y': loose('y'),
      'size.w': { of: ['width', 'cols'], always: true, value: (p) => or(p.get('width'), or(p.get('cols'), 1)) }, 'size.h': { of: ['height', 'rows'], always: true, value: (p) => or(p.get('height'), or(p.get('rows'), 1)) },
      'raster.cols': whole('cols'), 'raster.rows': whole('rows'),
      'raster.values': {
        of: ['values', 'cols', 'rows'], always: true, value: (p) => {
          const v = p.get('values') as ArrayLike<number>, n = Math.floor(or(p.get('cols'), 0)) * Math.floor(or(p.get('rows'), 0));
          if (!v || typeof v.length !== 'number' || v.length !== n) throw new Error(`values holds cols × rows = ${n} numbers, row by row`);
          return points(v);
        },
      },
      'raster.colormap': { of: ['colormap'], value: (p) => {
        const map = typeof p.get('colormap') === 'string' ? p.get('colormap') as string : 'viridis';
        if (!['viridis', 'magma', 'gray', 'rdbu'].includes(map)) throw new Error('colormap is viridis, magma, gray or rdbu (or give palette: colours)');
        return map;
      } },
      'raster.palette': { of: ['palette'], value: (p) => { const v = p.get('palette'); return Array.isArray(v) ? v.map((c) => colourOf(c, undefined, p.tokens)) : undefined; } },
      'raster.lo': { of: ['lo'], value: (p) => (finite(p.get('lo')) ? p.get('lo') : undefined) }, 'raster.hi': { of: ['hi'], value: (p) => (finite(p.get('hi')) ? p.get('hi') : undefined) },
      'appearance.opacity': opacity,
    },
  },
  mesh3d: {
    type: 'mesh', leaves: {
      'transform3d.x': triple('pos', 0, 0), 'transform3d.y': triple('pos', 1, 0), 'transform3d.z': triple('pos', 2, 0),
      'transform3d.rx': triple('rot', 0, 0), 'transform3d.ry': triple('rot', 1, 0), 'transform3d.rz': triple('rot', 2, 0),
      'transform3d.sx': triple('scale', 0, 1), 'transform3d.sy': { ...triple('scale', 1, 1, (p, y) => (p.get('shape') === 'plane' ? Math.min(y, 0.001) : y)), of: ['scale', 'shape'] }, 'transform3d.sz': triple('scale', 2, 1),
      'mesh.asset': {
        of: ['shape'], always: true, value: (p) => {
          const shape = p.get('shape') as (typeof MESH_SHAPES)[number];
          if (!MESH_SHAPES.includes(shape)) throw new Error('shape must be box, cylinder, sphere, plane, torus or indexed');
          return shape === 'box' || shape === 'plane' ? 'cube' : shape;
        },
      },
      'mesh.geometry': {
        of: ['geometry', 'clip', 'shape'], value: (p) => {
          const own = p.get('shape') === INDEXED_MESH_SHAPE, geometry = p.get('geometry'), clip = p.get('clip') as { plane?: number[]; cap?: unknown } | undefined;
          if (!own && geometry !== undefined) throw new Error(`geometry requires shape ${INDEXED_MESH_SHAPE}`);
          const columns = new Map(), surface = own ? indexedGeometry(geometry as never, '', columns) : null;
          if (clip === undefined) return surface ?? undefined;
          const plane = clip?.plane;
          if (!Array.isArray(plane) || plane.length !== 4 || !plane.every((v) => finite(v) && finite(Math.fround(v))) || !plane.slice(0, 3).some((v) => Math.fround(v) !== 0)) throw new Error('clip.plane needs four finite values and a nonzero normal');
          return { surface, clip: { plane: [...plane], ...(clip.cap !== undefined ? { cap: indexedGeometry(clip.cap as never, 'clip.cap: ', columns) } : {}) } };
        },
      },
      'mesh.look': { of: ['glass', 'unlit'], value: (p) => { if (p.get('glass') && p.get('unlit')) throw new Error('choose glass or unlit'); return p.get('glass') ? 'glass' : p.get('unlit') ? 'unlit' : 'matte'; } },
      'mesh.cast_shadow': { of: ['castShadow'], value: (p) => p.get('castShadow') !== false },
      'mesh.roughness': { ...unit('roughness'), of: ['roughness', 'unlit'] }, 'mesh.metallic': { ...unit('metallic'), of: ['metallic', 'unlit'] },
      'fill.color': faded('#b0b0b0ff'),
    },
  },
  polyline3: {
    type: 'line3', leaves: {
      'line3.points': {
        of: ['points'], always: true, value: (p) => {
          const pts = p.get('points') as [number, number, number][];
          if (!Array.isArray(pts) || pts.length < 2) throw new Error('points must hold at least two [x, y, z]');
          // A NaN point breaks the line.
          return pts.flatMap((q) => [0, 1, 2].map((k) => (finite(q?.[k]) ? q[k] : NaN)));
        },
      },
      'fill.color': faded('#495057ff'),
    },
  },
};

export const LEAVES = table as Record<string, string[]>;
const types = Object.keys(table);
export const KINDS: ReadonlyMap<string, Kind> = new Map(Object.entries(kinds).map(([k, { type, leaves, made }]) => {
  const names = LEAVES[type], lost = Object.keys(leaves).find((l) => !names.includes(l));
  if (lost) throw new Error(`drawn.json has no ${lost} for a ${type}`);
  return [k, { type, at: types.indexOf(type), leaves: names.map((l) => leaves[l]), made }];
}));

/** CSS's own spelling (`font-size`) as the one used here. */
export const camel = (k: string) => (k.includes('-') ? k.replace(/-([a-z])/g, (_, c) => c.toUpperCase()) : k);

/** What is said of a shape once, when it is made: that it can be drawn, and what may be done with it. */
export function checked(kind: string, key: string, p: Props, actions: Props): Kind {
  const it = KINDS.get(kind), where = `${kind} "${key}"`;
  if (!it) throw new Error(`${where}: unknown kind (${[...KINDS.keys()].join(', ')}, group)`);
  if ('dash' in p) throw new Error(`${where}: use strokeDasharray, not dash`);
  try { it.made?.(p, where); } catch (e) { throw new Error(`${where}: ${(e as Error).message}`); }
  const drag = p.drag as { action?: unknown; drives?: unknown } | undefined;
  if (drag && 'action' in drag) {
    const { action } = drag;
    if (typeof action !== 'string' || !action.trim()) throw new Error(`${where}: drag.action needs a nonempty action name`);
    if ('drives' in drag) throw new Error(`${where}: choose drag.action or drag.drives, not both`);
    if (!Object.hasOwn(actions, action) || typeof actions[action] !== 'function') throw new Error(`${where}: unknown drag.action ${JSON.stringify(action)}; available actions: ${Object.keys(actions).join(', ') || 'none'}`);
  }
  return it;
}

type Drag = { axis?: 'x' | 'y' | 'xy'; drives: DragTarget | { x: DragTarget; y: DragTarget }; value?: number | { x: number; y: number }; scale?: number; min?: number; max?: number; snap?: number[] };
/** Where a drag without a value starts from: the shape's own place, as the program gave it. */
const PLACE: Record<string, [string, string]> = { circle: ['cx', 'cy'], ellipse: ['cx', 'cy'], line: ['x1', 'y1'], mesh3d: ['pos', 'pos'], polyline: ['points', 'points'] };
export const dragFrom = (kind: string): string[] => PLACE[kind] ?? ['x', 'y'];

/** What a drag of the shape writes, as the store reads it. */
export function dragOf(kind: string, raw: unknown, p: Now, inputs: string[]): Props | undefined {
  if (!raw) return;
  // A stroke: the pointer's path goes to the model's action (BL-5), not to a value.
  if ('action' in (raw as object)) return { action: (raw as Props).action };
  const g = raw as Drag, target = (t: DragTarget | undefined) => {
    if (!t || typeof t !== 'object' || typeof t.input !== 'string') throw new Error('drag.drives must be ui.override(input, key, field) or ui.input(name)');
    if (!inputs.includes(t.input)) throw new Error(`drag.drives names input "${t.input}", which is not one of this model's inputs (${inputs.join(', ') || 'none'})`);
    return { input: t.input, key: t.key ?? '', field: t.field ?? (t.key ? 'v' : 'value') };
  };
  const axis = g.axis ?? (g.drives && 'x' in g.drives && 'y' in g.drives ? 'xy' : 'y'), both = axis === 'xy';
  const pick = (a: 'x' | 'y') => (both ? target((g.drives as { x: DragTarget; y: DragTarget })[a]) : axis === a ? target(g.drives as DragTarget) : undefined);
  const x = pick('x'), y = pick('y'), t = (x ?? y)!;
  if (x && y && (x.input !== y.input || x.key !== y.key)) throw new Error(`an 'xy' drag drives two fields of one entry`);
  const own = (i: 0 | 1) => { const v = p.get(dragFrom(kind)[i]), at = Array.isArray(v) ? (Array.isArray(v[0]) ? v[0][i] : v[i]) : v; return or(at, 0) + (p.within?.()[i ? 'y' : 'x'] ?? 0); };
  const at = (a: 'x' | 'y', i: 0 | 1) => { const v = typeof g.value === 'object' && g.value ? g.value[a] : g.value; return finite(v) ? v : own(i); };
  return {
    input: t.input, key: t.key, fx: x?.field ?? '', fy: y?.field ?? '', vx: at('x', 0), vy: at('y', 1), scale: or(g.scale, 1),
    minx: g.min ?? null, maxx: g.max ?? null, miny: g.min ?? null, maxy: g.max ?? null, snapx: x ? g.snap ?? [] : [], snapy: y ? g.snap ?? [] : [],
  };
}
