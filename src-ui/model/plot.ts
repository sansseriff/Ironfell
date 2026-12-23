import type { SceneItem } from './scene';

type Style<K extends SceneItem['kind']> = Partial<Extract<SceneItem, { kind: K }>>;
type Axis = {
  domain: [number, number];
  scale?: 'linear' | 'log';
  ticks?: number[];
  step?: number;
  count?: number;
  label?: string;
  format?: (value: number) => string;
  minor?: boolean | string;
  labels?: boolean;
  grid?: string | false;
  zero?: string;
  color?: string;
  offset?: number;
  tickLength?: number;
  edge?: boolean;
  fontSize?: number;
};
type Panel = { key: string; box: [number, number, number, number]; x: Axis; y: Axis; right?: Axis; baseline?: boolean };
type Samples = ArrayLike<number>;

export function niceStep(span: number, count = 5) {
  const n = span / count;
  const e = 10 ** Math.floor(Math.log10(n)),
    f = n / e;
  return (f <= 1 ? 1 : f <= 2 ? 2 : f <= 5 ? 5 : 10) * e;
}

function axis(a: Axis, start: number, end: number) {
  const [lo, hi] = a.domain,
    log = a.scale === 'log';
  const f = log ? Math.log10 : (n: number) => n;
  const low = f(lo),
    span = f(hi) - low;
  if (!(span > 0 && Number.isFinite(span))) throw Error('plot needs increasing finite bounds, positive on log axes');
  const project = (v: number) =>
    !Number.isFinite(v) ? NaN : v === lo ? start : v === hi ? end : start + ((f(v) - low) / span) * (end - start);
  const step = a.step ?? (log && !a.count && span >= 1 ? 1 : niceStep(span, a.count));
  if (!(step > 0 && Number.isFinite(step)) || span / step > 2000) throw Error('invalid plot tick interval');
  const first = Math.ceil(low / step - 1e-9),
    last = Math.floor((low + span) / step + 1e-9);
  const ticks = a.ticks
    ? a.ticks.filter((v) => Number.isFinite(v) && v >= lo && v <= hi)
    : Array.from({ length: last - first + 1 }, (_, i) => (log ? 10 ** ((i + first) * step) : (i + first) * step));
  const minor: number[] = [];
  if (log && a.minor)
    for (let p = Math.floor(low); p < low + span; p++)
      for (let j = 2; j <= 9; j++) {
        const v = j * 10 ** p;
        if (v > lo && v < hi && !ticks.includes(v)) minor.push(v);
      }
  // Remove roundoff from multiples of the step without rounding 0.25 to 0.3.
  const label = (v: number) => Number(v.toPrecision(log ? 5 : 14)).toString();
  const format = a.format ?? ((v) => label(v).replace('-', '−'));
  return { project, format, ticks, minor };
}

/** Fixed plot areas for linked panels. Each panel publishes projections
 * so a kernel can interleave custom annotations with the ordinary layers. */
export function plot({ key, box: [x, y, w, h], x: horizontal, y: vertical, right, baseline = true }: Panel) {
  if (![x, y, w, h].every(Number.isFinite) || w <= 0 || h <= 0) throw Error('invalid plot box');
  const sx = axis(horizontal, x, x + w),
    sy = axis(vertical, y + h, y),
    sr = right && axis(right, y + h, y);
  const X = sx.project,
    Y = sy.project,
    R = sr?.project ?? Y;
  const grid: SceneItem[] = [];
  const line = (key: string, x1: number, y1: number, x2: number, y2: number, stroke: string): SceneItem => ({
    kind: 'line',
    key,
    x1,
    y1,
    x2,
    y2,
    stroke,
    inert: true,
  });
  const text = (key: string, x: number, y: number, content: string, style: Style<'text'>): SceneItem => ({
    kind: 'text',
    key,
    x,
    y,
    content,
    fill: '@muted',
    dominantBaseline: 'middle',
    fontSize: 11,
    inert: true,
    ...style,
  });
  function draw(a: Axis, s: ReturnType<typeof axis>, side: 'x' | 'y' | 'right') {
    const prefix = key + '-' + side,
      across = side === 'x',
      end = side === 'right';
    const stroke = a.grid ?? (end ? false : '@grid');
    const rule = (k: string, p: number, color: string) =>
      grid.push(across ? line(k, p, y, p, y + h, color) : line(k, x, p, x + w, p, color));
    if (stroke)
      for (const v of s.minor)
        rule(prefix + '-minor' + v, s.project(v), typeof a.minor === 'string' ? a.minor : '@grid');
    for (const v of s.ticks) {
      const p = s.project(v);
      if (!Number.isFinite(p)) continue;
      if (stroke) rule(prefix + '-grid' + v, p, v === 0 ? (a.zero ?? (across ? stroke : '@axis')) : stroke);
      if (across && a.tickLength) grid.push(line(prefix + '-tick' + v, p, y + h, p, y + h + a.tickLength, '@axis'));
      if (a.labels === false) continue;
      const style = { fontSize: a.fontSize ?? 11, fill: a.color ?? '@muted' };
      if (across)
        grid.push(
          text(prefix + '-label' + v, p, y + h + (a.offset ?? 14), s.format(v), {
            ...style,
            textAnchor: a.edge && v === a.domain[0] ? 'start' : a.edge && v === a.domain[1] ? 'end' : 'middle',
          }),
        );
      else
        grid.push(
          text(prefix + '-label' + v, end ? x + w + (a.offset ?? 8) : x - (a.offset ?? 8), p, s.format(v), {
            ...style,
            textAnchor: end ? 'start' : 'end',
          }),
        );
    }
    if (a.label)
      grid.push(
        text(prefix + '-title', across ? x + w / 2 : end ? x + w : x, across ? y + h + 32 : y - 12, a.label, {
          fontSize: 12,
          fontWeight: 600,
          fill: '@ink-2',
          textAnchor: across ? 'middle' : end ? 'end' : 'start',
        }),
      );
  }
  draw(vertical, sy, 'y');
  draw(horizontal, sx, 'x');
  if (right && sr) draw(right, sr, 'right');
  if (baseline) grid.push(line(key + '-base', x, y + h, x + w, y + h, '@axis'));
  const empty = (key: string): SceneItem => ({ kind: 'path', key, d: '', inert: true });
  function curve(key: string, xs: Samples, ys: Samples, style: Style<'path'> = {}, second = false): SceneItem {
    if (xs.length !== ys.length) throw Error('plot samples must have equal lengths');
    const xy: number[] = [];
    // Clip in projected space so a log line enters the viewport at the
    // same point as the original segment. Missing samples split a path.
    let connected = false;
    let px = NaN,
      py = NaN;
    for (let i = 0; i < xs.length; i++) {
      const a = X(xs[i]),
        b = (second ? R : Y)(ys[i]);
      const resume = connected;
      connected = false;
      if (Number.isFinite(px) && Number.isFinite(py) && Number.isFinite(a) && Number.isFinite(b)) {
        const dx = a - px,
          dy = b - py;
        const left = dx ? (x - px) / dx : -Infinity,
          right = dx ? (x + w - px) / dx : Infinity;
        const top = dy ? (y - py) / dy : -Infinity,
          bottom = dy ? (y + h - py) / dy : Infinity;
        const enter = Math.max(0, Math.min(left, right), Math.min(top, bottom));
        const exit = Math.min(1, Math.max(left, right), Math.max(top, bottom));
        if (enter < exit && (dx || (px >= x && px <= x + w)) && (dy || (py >= y && py <= y + h))) {
          const u = px + dx * enter,
            v = py + dy * enter;
          if (!resume || enter !== 0) {
            if (xy.length) xy.push(NaN, NaN);
            xy.push(u, v);
          }
          connected = exit === 1;
          xy.push(exit === 1 ? a : px + dx * exit, exit === 1 ? b : py + dy * exit);
        }
      }
      px = a;
      py = b;
    }
    if (!xy.length) return empty(key);
    return { kind: 'path', key, xy, fill: 'none', strokeWidth: 2.5, inert: true, ...style };
  }
  function band(
    key: string,
    xs: Samples,
    low: Samples | number,
    high: Samples,
    fill: string,
    opacity = 0.85,
  ): SceneItem {
    if (xs.length !== high.length || (typeof low !== 'number' && low.length !== xs.length))
      throw Error('plot samples must have equal lengths');
    type Point = [number, number];
    const upper: Point[] = [],
      lower: Point[] = [],
      paths: string[] = [];
    // Clip each continuous polygon against the four sides in screen space.
    function flush() {
      if (upper.length >= 2) {
        let polygon = upper.concat(lower.reverse());
        for (const [axis, edge, sign] of [
          [0, x, 1],
          [0, x + w, -1],
          [1, y, 1],
          [1, y + h, -1],
        ]) {
          if (!polygon.length) break;
          let prev = polygon[polygon.length - 1];
          const next: Point[] = [];
          for (const pt of polygon) {
            const inside = sign * (pt[axis] - edge) >= 0;
            if (inside !== sign * (prev[axis] - edge) >= 0) {
              const t = (edge - prev[axis]) / (pt[axis] - prev[axis]);
              const cross: Point = [0, 0];
              cross[axis] = edge;
              cross[1 - axis] = prev[1 - axis] + t * (pt[1 - axis] - prev[1 - axis]);
              next.push(cross);
            }
            if (inside) next.push(pt);
            prev = pt;
          }
          polygon = next;
        }
        if (polygon.length >= 3) paths.push('M' + polygon.join(' L') + ' Z');
      }
      upper.length = lower.length = 0;
    }
    for (let i = 0; i < xs.length; i++) {
      const px = X(xs[i]),
        a = Y(high[i]),
        b = Y(typeof low === 'number' ? low : low[i]);
      if (!Number.isFinite(px) || !Number.isFinite(a) || !Number.isFinite(b)) flush();
      else {
        upper.push([px, a]);
        lower.push([px, b]);
      }
    }
    flush();
    return { kind: 'path', key, d: paths.join(' '), fill, stroke: 'none', opacity, inert: true };
  }
  function reference(key: string, axis: 'x' | 'y', at: number, style: Style<'line'> = {}): SceneItem {
    const [lo, hi] = (axis === 'x' ? horizontal : vertical).domain;
    if (!Number.isFinite(at) || at < lo || at > hi) return empty(key);
    const rule =
      axis === 'x' ? line(key, X(at), y, X(at), y + h, '@accent') : line(key, x, Y(at), x + w, Y(at), '@accent');
    return { ...rule, strokeDasharray: '4 4', strokeWidth: 1.5, ...style } as SceneItem;
  }
  function point(key: string, u: number, v: number, style: Style<'circle'> = {}): SceneItem {
    if (!Number.isFinite(X(u)) || !Number.isFinite(Y(v))) return empty(key);
    return {
      kind: 'circle',
      key,
      cx: X(u),
      cy: Y(v),
      r: 4,
      fill: '@surface',
      stroke: '@accent',
      inert: !style.drag,
      ...style,
    };
  }
  function stack(xs: Samples, layers: [string, Samples, string][]) {
    let base = Array(xs.length).fill(0);
    return layers.map(([name, values, color]) => {
      if (values.length !== xs.length) throw Error('plot samples must have equal lengths');
      const top = base.map((v, i) => (Number.isFinite(values[i]) ? v + values[i] : NaN));
      const area = band(name, xs, base, top, color);
      base = top;
      return area;
    });
  }
  return { X, Y, R, grid, curve, band, reference, point, stack };
}
