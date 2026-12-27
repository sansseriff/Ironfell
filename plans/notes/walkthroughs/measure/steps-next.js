// The one helper proposed. `steps`: a list of states, or a signal of one (states that follow what the reader sets). `at`: a signal, how far along (2.5 is halfway from the third to the fourth).
// `draw(state, k)`: the whole picture of one state, as plain items with keys. Between two states an item with the same key goes from one
// place to the other, one that is only in the next fades in, one that is only in this one fades out. Any `at` can be asked for, in any order.
const makeSteps = (ui) => (steps, at, draw, { move = 0.6 } = {}) => {
  const all = typeof steps === 'function' ? steps : () => steps, last = () => all().length - 1, seen = new WeakMap();
  const picture = (k) => { const s = all()[k]; if (!seen.has(s)) seen.set(s, new Map([draw(s, k)].flat(9).filter(Boolean).map((it) => [it.key, it]))); return seen.get(s); };
  const p = ui.derived(() => Math.min(last(), Math.max(0, at()))), k = ui.derived(() => Math.floor(p()));
  const u = ui.derived(() => { const f = Math.min(1, (p() - k()) / move); return f * f * (3 - 2 * f); });
  const pair = ui.derived(() => {
    const a = picture(k()), b = picture(Math.min(k() + 1, last())), moved = (x, y) => x && y && ['x', 'y', 'cx', 'cy'].some((n) => x[n] !== y[n]);
    const both = [...[...a.values()].filter((it) => !b.has(it.key)), ...b.values()].map((it) => [a.get(it.key), b.get(it.key)]);
    return [...both.filter(([x, y]) => !moved(x, y)), ...both.filter(([x, y]) => moved(x, y))]; // what moves goes over what stands
  });
  const mix = (a, b, f) => {
    if (!a) return { ...b, opacity: (b.opacity ?? 1) * f };
    if (!b) return { ...a, opacity: (a.opacity ?? 1) * (1 - f) };
    const out = { ...b };
    for (const n in b) if (typeof b[n] === 'number' && typeof a[n] === 'number') out[n] = a[n] + (b[n] - a[n]) * f;
    if (a.pass && a.x !== b.x) out.y -= Math.sin(Math.PI * f) * Math.sign(b.x - a.x) * Math.min(48, Math.abs(b.x - a.x) / 4); // two that change places go round each other
    delete out.pass;
    return out;
  };
  return ui.items(() => { const f = u(); return pair().map(([a, b]) => (f === 0 && a ? mix(a, a, 0) : mix(a, b, f))).filter((it) => it.opacity !== 0); });
};
