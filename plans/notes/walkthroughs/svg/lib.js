// What a careful author writes once for hand-made SVG: elements, and a tween of numbers that others can be awaited with.
const NS = 'http://www.w3.org/2000/svg', svg = document.querySelector('svg'), state = new WeakMap();
export function set(e, a) {
  const s = Object.assign(state.get(e) ?? {}, a); state.set(e, s);
  for (const k in a) if (k === 'text') e.textContent = a[k]; else if (k === 'start') e.setAttribute('text-anchor', 'start'); else if (!(e.tagName === 'g' && 'xy'.includes(k))) e.setAttribute(k, a[k]);
  if (e.tagName === 'g') e.setAttribute('transform', `translate(${s.x ?? 0} ${s.y ?? 0})`);
}
export function el(tag, a, into = svg) { const e = document.createElementNS(NS, tag); if (tag === 'text') { e.setAttribute('text-anchor', 'middle'); e.setAttribute('dominant-baseline', 'middle'); } set(e, a); into.append(e); return e; }
export const wait = (ms) => tween([], ms);
export const tween = (list, ms, path) => new Promise((done) => {
  const t0 = performance.now(), from = list.map(([e, a]) => Object.fromEntries(Object.keys(a).map((k) => [k, state.get(e)[k] ?? 1])));
  const frame = (t) => {
    const f = Math.min(1, (t - t0) / ms), u = f * f * (3 - 2 * f);
    list.forEach(([e, a], i) => { const now = {}; for (const k in a) now[k] = from[i][k] + (a[k] - from[i][k]) * u; if (path) path(now, from[i], a, u); set(e, now); });
    if (f < 1) requestAnimationFrame(frame); else done();
  };
  requestAnimationFrame(frame);
});
