// steps: the states of an algorithm, and `draw`, the picture of one of them, as shapes with keys. What an item does between two states follows
// from its key. Only what is another in the next state is worked out as time goes on: each property is a function of its own.
const steps = (ui, states, at, draw, { move = 0.6 } = {}) => {
  const all = typeof states === 'function' ? states : () => states, seen = new WeakMap(), shape = new Map(), last = () => all().length - 1;
  const picture = (s, k) => { if (!seen.has(s)) seen.set(s, new Map([draw(s, k)].flat(9).filter(Boolean).map((it) => (shape.set(it.key, it), [it.key, it])))); return seen.get(s); };
  const p = ui.derived(() => Math.min(last(), Math.max(0, at()))), k = ui.derived(() => Math.floor(p()));
  const u = ui.derived(() => { const f = Math.min(1, (p() - k()) / move); return f * f * (3 - 2 * f); });
  const pair = ui.derived(() => { const a = picture(all()[k()], k()), n = Math.min(k() + 1, last()); return [a, picture(all()[n], n)]; });
  const both = ui.derived(() => { const [a, b] = pair(); return [...[...a.values()].filter((it) => !b.has(it.key)), ...b.values()]; });
  const now = (key, name) => () => {
    const [a, b] = pair().map((x) => x.get(key)), of = (it) => (name === 'opacity' ? (it ? it.opacity ?? 1 : 0) : (it ?? a ?? b)?.[name]), x = of(a), y = of(b);
    const v = typeof x === 'number' && typeof y === 'number' && x !== y ? x + (y - x) * u() : x;
    return name === 'y' && a?.pass && b && a.x !== b.x ? v - Math.sin(Math.PI * u()) * Math.sign(b.x - a.x) * Math.min(48, Math.abs(b.x - a.x) / 4) : v; // two that change places go round each other
  };
  return ui.each(both, (it) => it.key, (_, key) => { const { kind, pass, key: _k, ...rest } = shape.get(key); return ui[kind]({ ...Object.fromEntries([...Object.keys(rest), 'opacity'].map((n) => [n, now(key, n)])), key }); });
};
// trace: what is written down of the algorithm's own variables each time it says something.
const trace = (vars) => { const states = []; return Object.assign((note, now = {}) => states.push(structuredClone({ ...vars, note, ...now })), { states }); };
