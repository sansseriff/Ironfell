// std:motion: anything that goes in steps, moved between them.
//   const say = trace({ A, stack });             // the variables to write down, each time you say something
//   say('Is 7 over 3?', { asked: A[i].id });     // a copy of them all, with the note and what else you name
//   const draw = (s, k) => [ui.text({ key: 'note', …, content: s.note }), join('n1', 'n2', { stroke }), ui.circle({ key: 'n1', … }), …]
//   scene: steps(ui, say.states, at, draw)       // at: a signal, how far along; 2.5 is halfway from the third state to the fourth
// draw gives the whole picture of one state, in plain values, what lies under first. What a shape does between two states follows from
// its key: one that is in both goes from place to place, its size and colours with it, and other words fade in; one that comes or goes fades.
// A join is a line between two shapes, from edge to edge, and stays at them as they move. It needs no key: which line became which,
// when a tree turns or a list is linked anew, is found from what they join.
// Any `at` may be asked for in any order, so it can be dragged back.

/** Write down what `vars` hold each time something is said. `say.states` is the list, `say.at(x)` the state that is reached at x. */
export const trace = (vars) => {
  const states = [], say = (note, now = {}) => { states.push(structuredClone({ ...vars, note, ...now })); };
  return Object.assign(say, { states, at: (x) => states[Math.max(0, Math.min(states.length - 1, Math.floor(x)))] });
};

/** A line from the shape with one key to that with another. arrow: a head at its end; side: so far to its left, for two that go both
 *  ways; bend: how far it curves aside; name: which kind of line it is, where two shapes have more than one. */
export const join = (from, to, { name = '', ...props } = {}) => ({ kind: 'join', from, to, name, ...props });

const smooth = (f) => f * f * (3 - 2 * f), NUMBER = /-?\d*\.?\d+(?:e[-+]?\d+)?/gi, COLOUR = ['fill', 'stroke', 'color'];
/** A path's pieces, a letter and its numbers each: the fourth and fifth of an arc's seven say which way it goes, and are 0 or 1. */
const ONE = '(-?\\d*\\.?\\d+(?:e[-+]?\\d+)?)', ARC = new RegExp([ONE, ONE, ONE, '([01])', '([01])', ONE, ONE].join('[\\s,]*'), 'gi');
/** With a space between the seven numbers of an arc: its flags may stand together, as in `0 0120`. */
const apart = (s) => (/a/i.test(s) ? s.replace(/a[^mlhvcsqtaz]*/gi, (arc) => arc.replace(ARC, '$1 $2 $3 $4 $5 $6 $7')) : s);
const flag = (piece, i) => /^a/i.test(piece) && (i % 7 === 3 || i % 7 === 4);
/** What is between two values: numbers, lists of them, and strings that differ only in their numbers, such as a path. Else the one, and from halfway the other. */
const between = (a, b, u) => {
  if (a === b || u === 0) return a;
  if (typeof a === 'number' && typeof b === 'number') return a + (b - a) * u;
  const list = (x) => Array.isArray(x) || ArrayBuffer.isView(x);
  if (list(a) && list(b) && a.length === b.length) return a.map((x, i) => between(x, b[i], u));
  if (typeof a === 'string' && typeof b === 'string' && (a = apart(a), b = apart(b), true) && a.replace(NUMBER, '#') === b.replace(NUMBER, '#')) {
    const pieces = (s) => s.split(/(?=[mlhvcsqtaz])/i), to = pieces(b);
    return pieces(a).map((piece, n) => { const then = to[n].match(NUMBER); let i = 0; return piece.replace(NUMBER, (x) => { const y = then[i]; return flag(piece, i++) ? (u < 0.5 ? x : y) : +x + (y - x) * u; }); }).join('');
  }
  return u < 0.5 ? a : b;
};
/** What a property is that a shape does not give (`drawn.ts`). */
const plain = ({ kind, closed, cols, rows }, name) => {
  const open = kind === 'line' || (kind === 'polyline' && !closed), join = kind === 'join';
  if (name === 'fill') return kind === 'text' ? '#111111' : open || join ? 'none' : '#000000';
  if (name === 'stroke') return join ? '@muted' : open ? '#000000' : 'none';
  if (name === 'color') return kind === 'mesh3d' ? '#b0b0b0' : '#495057';
  return { x: 0, y: 0, rx: 0, borderRadius: 0, width: cols, height: rows, diameter: 3, strokeWidth: join ? 2 : 1, fontSize: 14, fontWeight: 400, pos: [0, 0, 0], rot: [0, 0, 0], scale: [1, 1, 1] }[name];
};
/** What has nothing between: words, and how many columns and rows a raster's values stand in. */
const WHOLE = ['content', 'cols', 'rows'];
const WITHOUT = ['line', 'polyline', 'path', 'points'];
/** A shape's middle, and how far it reaches to each side. */
const middle = (it) => WITHOUT.includes(it.kind) ? [0, 0, 0, 0, 0] : it.r !== undefined ? [it.cx, it.cy, it.r, it.r, 1] : it.width !== undefined ? [it.x + it.width / 2, it.y + it.height / 2, it.width / 2, it.height / 2, 0] : [it.x ?? it.cx, it.y ?? it.cy, it.rx ?? 0, it.ry ?? 0, 0];
/** How far it is from beside a shape's middle to its edge, going [X, Y]. */
const edge = ([, , w, h, round], X, Y, side) => round ? Math.sqrt(Math.max(0, w * w - side * side))
  : Math.max(0, Math.min(X ? (w - side * Y * Math.sign(X)) / Math.abs(X) : Infinity, Y ? (h + side * X * Math.sign(Y)) / Math.abs(Y) : Infinity));

/** The shapes of `draw` at `at`. `states` may be a signal. `move`: the part of a step that is spent moving, then it stands.
 *  A shape with `pass: true` goes over the others and round those that come the other way. */
export const steps = (ui, states, at, draw, { move = 0.6 } = {}) => {
  const all = typeof states === 'function' ? states : () => states, last = () => all().length - 1, pictures = [], first = new Map();
  // Drawn once each, and again when the state, or anything else that `draw` reads, is another.
  const picture = (k) => (pictures[k] ??= ui.derived(() => {
    const shapes = new Map();
    for (const one of [draw(all()[k], k)].flat(9).filter(Boolean)) {
      const it = one.kind === 'join' ? { ...one, from: String(one.from), to: String(one.to) } : one;
      if (it.kind === 'group') throw new Error('steps moves shapes, and no groups: give what is in it, each with a key');
      if (it.kind !== 'join' && it.key === undefined) throw new Error(`a ${it.kind} has no key: its key is what says which shape it is in the next state`);
      const key = it.kind === 'join' ? `${it.name || 'join'}-${it.from}-${it.to}` : String(it.key);
      if (shapes.has(key)) throw new Error(`two shapes of one state have the key "${key}"${it.kind === 'join' ? ': give one of the joins a name' : ''}`);
      shapes.set(key, it);
    }
    return shapes;
  }))();
  const p = ui.derived(() => Math.min(last(), Math.max(0, at()))), k = ui.derived(() => Math.floor(p())), rests = ui.derived(() => p() === k());
  const u = ui.derived(() => smooth(Math.min(1, (p() - k()) / move)));
  /** [key, the shape in this state, in the next], what lies under first. */
  const pairs = ui.derived(() => {
    const a = picture(k()), b = rests() ? a : picture(k() + 1), then = new Map(), free = new Set([...b.keys()].filter((key) => b.get(key).kind === 'join'));
    for (const [key, x] of a) if (b.has(key) && b.get(key).kind !== x.kind) throw new Error(`"${key}" is a ${x.kind} and then a ${b.get(key).kind}: give each a key of its own`);
    for (const key of a.keys()) if (b.has(key)) { then.set(key, key); free.delete(key); }
    // Which line is which: the same two, else one that has kept an end.
    const like = [(x, y) => !x.arrow && x.from === y.to && x.to === y.from, (x, y) => x.from === y.from, (x, y) => x.to === y.to];
    for (const same of like) for (const [key, x] of a) if (x.kind === 'join' && !then.has(key)) for (const other of free) if (x.name === b.get(other).name && same(x, b.get(other))) { then.set(key, other); free.delete(other); break; }
    const was = new Map([...then].map(([x, y]) => [y, x])), out = [...b].map(([key, y]) => [was.get(key) ?? key, a.get(was.get(key)), y]);
    // One that goes keeps its place over the one it was drawn after.
    let after = -1;
    for (const [key, x] of a) if (then.has(key)) after = out.findIndex((o) => o[0] === key); else out.splice(++after, 0, [key, x, undefined]);
    const passes = ([, x, y]) => !!x?.pass && !!y && middle(x).some((n, i) => n !== middle(y)[i]);
    // A shape is made with every property it had so far, and again when it gets another.
    for (const [key, x, y] of out) { const kind = (x ?? y).kind, had = first.get(key), all = { ...(had?.kind === kind ? had : {}), ...y, ...x }; if (had?.kind !== kind || Object.keys(all).length > Object.keys(had).length) first.set(key, all); }
    return [...out.filter((o) => !passes(o)), ...out.filter(passes)];
  });
  const byKey = ui.derived(() => new Map(pairs().map((o) => [o[0], o])));
  /** Where a shape is now, going round another if it has to. */
  const lift = (a, b) => { const along = a?.pass && b ? middle(b)[0] - middle(a)[0] : 0; return along ? Math.sin(Math.PI * u()) * Math.sign(along) * Math.min(48, Math.max(28, Math.abs(along) / 4)) : 0; };
  const place = (key) => { const [, a, b] = byKey().get(key) ?? (() => { throw new Error(`a join goes to "${key}", and no shape has that key`); })(), at = between(middle(a ?? b), middle(b ?? a), u()); at[1] -= lift(a, b); if (WITHOUT.includes((a ?? b).kind)) throw new Error(`a join goes to "${key}", a ${(a ?? b).kind}: it goes between shapes that have a middle`); return at; };
  const shown = (a, b) => between(a ? a.opacity ?? 1 : 0, b ? b.opacity ?? 1 : 0, u());
  const props = (key, names) => Object.fromEntries(names.map((name) => [name, () => {
    const [, a, b] = byKey().get(key), x = a ?? b, y = b ?? a, from = x[name] ?? plain(x, name), to = y[name] ?? plain(y, name);
    if (name === 'opacity') return shown(a, b) * (x.content === y.content ? 1 : Math.abs(1 - 2 * u()));
    const now = WHOLE.includes(name) ? (u() < 0.5 ? from : to) : from !== to && COLOUR.includes(name) ? ui.mix(from, to, u()) : between(from, to, u());
    return name === 'y' || name === 'cy' ? now - lift(a, b) : now;
  }]));
  const line = (key) => () => {
    const [, a, b] = byKey().get(key), x = a ?? b, y = b ?? a, turned = !!a && !!b && !x.arrow && x.from === y.to && x.to === y.from;
    const P = between(place(x.from), place(turned ? y.to : y.from), u()), Q = between(place(x.to), place(turned ? y.from : y.to), u());
    // The other way round, a line's other side is the same side. One that turns round and gets an arrow goes the other way from half way.
    const arrow = u() < 0.5 ? x.arrow : y.arrow, flip = turned && arrow, [A, B] = flip ? [Q, P] : [P, Q];
    const [side, bend] = ['side', 'bend'].map((n) => (flip ? -1 : 1) * between(x[n] ?? 0, (turned ? -1 : 1) * (y[n] ?? 0), u())), L = Math.hypot(B[0] - A[0], B[1] - A[1]) || 1, X = (B[0] - A[0]) / L, Y = (B[1] - A[1]) / L;
    const s = edge(A, X, Y, side), e = L - edge(B, -X, -Y, -side) - (arrow ? 2 : 0), at = (d, off) => [A[0] + X * d + Y * off, A[1] + Y * d - X * off];
    if (e <= s) return 'M0 0';
    const [S, E, C] = [at(s, side), at(e, side), at((s + e) / 2, side + bend)], t = Math.atan2(E[1] - C[1], E[0] - C[0]), barb = (q) => `${E[0] - 8 * Math.cos(t + q)} ${E[1] - 8 * Math.sin(t + q)}`;
    return `M${S.join(' ')}Q${C.join(' ')} ${E.join(' ')}${arrow ? `M${barb(0.5)}L${E.join(' ')}L${barb(-0.5)}` : ''}`;
  };
  return ui.each(pairs, ([key]) => `${first.get(key).kind}${Object.keys(first.get(key)).length} ${key}`, (_, id) => {
    const key = id.slice(id.indexOf(' ') + 1), { kind, pass, key: _key, from, to, name, arrow, side, bend, ...own } = first.get(key);
    if (kind === 'join') return ui.path({ stroke: '@muted', strokeWidth: 2, fill: 'none', ...props(key, [...Object.keys(own), 'opacity']), d: line(key), key });
    return ui[kind]({ ...props(key, [...Object.keys(own), 'opacity']), key });
  });
};
