// std:motion: anything that goes in steps, moved between them.
//   const say = trace({ A, stack });             // the variables to write down, each time you say something
//   say('Is 7 over 3?', { asked: A[i].id });     // a copy of them all, with the note and what else you name
//   scene: steps(ui, say.states, at, draw)       // at: a signal, how far along; 2.5 is halfway from the third state to the fourth
//   const draw = (s, k) => [ui.rect({ key: 'box' + id, x, y, … }), …]   // the whole picture of one state, in plain values
// What a shape does between two states follows from its key: one that is in both goes from place to place, one that comes or goes fades.
// Any `at` may be asked for in any order, so it can be dragged back. Colours and words are those of the state it is leaving.
// Give shapes that change places `pass: true`, and they go round each other.

/** Write down what `vars` hold each time something is said. `say.states` is the list. */
export const trace = (vars) => {
  const states = [], say = (note, now = {}) => { states.push(structuredClone({ ...vars, note, ...now })); };
  return Object.assign(say, { states });
};

const smooth = (f) => f * f * (3 - 2 * f), PLACE = ['x', 'y', 'cx', 'cy', 'x1', 'y1', 'x2', 'y2'];

/** The shapes of `draw` at `at`. `states` may be a signal. `move`: the part of a step that is spent moving, then it stands. */
export const steps = (ui, states, at, draw, { move = 0.6 } = {}) => {
  const all = typeof states === 'function' ? states : () => states, last = () => all().length - 1;
  const pictures = new WeakMap(), shape = new Map();
  const picture = (k) => {
    const s = all()[k];
    if (!pictures.has(s)) pictures.set(s, new Map([draw(s, k)].flat(9).filter(Boolean).map((it) => (shape.set(it.key, it), [it.key, it]))));
    return pictures.get(s);
  };
  const p = ui.derived(() => Math.min(last(), Math.max(0, at()))), k = ui.derived(() => Math.floor(p()));
  const u = ui.derived(() => smooth(Math.min(1, (p() - k()) / move)));
  const pair = ui.derived(() => [picture(k()), picture(Math.min(k() + 1, last()))]);
  // What moves goes over what stands.
  const keys = ui.derived(() => {
    const [a, b] = pair(), both = [...[...a.keys()].filter((key) => !b.has(key)), ...b.keys()];
    const moves = (key) => { const x = a.get(key), y = b.get(key); return !!x && !!y && PLACE.some((n) => x[n] !== y[n]); };
    return [...both.filter((key) => !moves(key)), ...both.filter(moves)];
  });
  // Each property by itself: only one that is another in the next state follows the time.
  const now = (key, name) => () => {
    const [a, b] = pair().map((m) => m.get(key)), of = (it) => (name === 'opacity' ? (it ? it.opacity ?? 1 : 0) : (it ?? a ?? b)?.[name]);
    const from = of(a), to = of(b), v = typeof from === 'number' && typeof to === 'number' && from !== to ? from + (to - from) * u() : from;
    if (!a?.pass || !b || (name !== 'y' && name !== 'cy')) return v;
    const along = (b.x ?? b.cx) - (a.x ?? a.cx);
    return along ? v - Math.sin(Math.PI * u()) * Math.sign(along) * Math.min(48, Math.max(28, Math.abs(along) / 4)) : v;
  };
  return ui.each(keys, (key) => key, (_, key) => {
    const { kind, pass, key: _key, ...props } = shape.get(key);
    return ui[kind]({ ...Object.fromEntries(Object.keys({ ...props, opacity: 1 }).map((name) => [name, now(key, name)])), key });
  });
};
