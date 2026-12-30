import { tales, things } from 'edge told';
import { play } from 'graph in time';
import { BOX, CELL, H, SIGNAL, SIZE, W, mid, size } from 'places of iron';

// The region of the map where the graph of Iron goes over into JavaScript and back. The boxes are things of the source, with their fields; the cells and
// lines are those of a small document (`programs_cases.rs#Told`), and what they do was recorded from Iron (`map/told.ts`).
defineModel(({ recording, ...at }, ui) => {
  const tale = ui.derived(() => tales.find((s) => s.name === recording()) ?? tales[0]), time = ui.derived(() => at[tale().name]()), p = play(ui, tale, time);
  const JS = '@series-2';
  const text = (key, x, y, content, props) => ui.text({ key, x, y, content, fontSize: 15, fill: '@ink-2', dominantBaseline: 'middle', inert: true, ...props });
  const tint = (of, much) => () => ui.mix('@surface', of, much);

  const box = (id, thing, field, props) => {
    const [x, y, w, h] = BOX[id], t = things[thing], js = t && t.file.endsWith('.ts'), narrow = w < 400;
    return [
      ui.rect({ key: `box ${id}`, x, y, width: w, height: h, rx: 12, fill: props?.fill ?? '@surface', stroke: js ? JS : '@axis', strokeWidth: 1.5 }),
      text(`name ${id}`, x + 18, props?.foot ? y + h - 24 : y + 28, [field, t?.name ?? props?.type].filter(Boolean).join(': '), { fontSize: props?.foot ? 15 : 20, fontWeight: 600, fill: '@ink' }),
      t && text(`where ${id}`, narrow ? x + 18 : x + w - 18, narrow ? y + 52 : y + 28, `${t.file.split('/').at(-1)}, ${t.of} fields`, { textAnchor: narrow ? 'start' : 'end', fontSize: 13, fill: '@muted' }),
    ];
  };
  /** A field with what it holds. */
  const field = (key, id, x, y, w, name = id) => [
    ui.rect({ key, x, y, width: w, height: 38, rx: 6, fill: () => ui.mix('@surface', p.lit(id) > 0 ? '@accent' : '@grid', p.lit(id) > 0 ? 0.12 + 0.2 * p.lit(id) : 0.4), stroke: '@accent', strokeWidth: () => 2 * p.lit(id) }),
    text(`${key} name`, x + 12, y + 19, name, { fill: '@muted' }), text(`${key} value`, x + 12 + ui.measure(name, { fontSize: 15 }).width + 14, y + 19, () => p.is(id), { fontWeight: 600, fill: '@ink' }),
  ];

  // Where a line ends that is no cell's.
  const PLACE = {
    hand: [2160, 268], press: [2300, 520], docs: [400, 330], gesture_preview: [545, 640], due: [860, 640], out: [860, 840], work: [700, 840], acts: [1350, 859], canvas: [2295, 610],
    'A.in': [685, 1190], 'B.in': [1375, 1190], 'A.told': [1060, 1190], 'B.told': [1675, 1190], 'given.A.v': [1195, 1395],
  };
  const upright = (id) => /\.(in|told)$/.test(id) || ['gesture_preview', 'due', 'out', 'work', 'canvas'].includes(id);
  /** A line from one to another, from edge to edge: [from, its handle, the other's handle, to]. It leaves a cell to the side, or up and down when that is nearer. */
  const line = (a, b) => {
    const [A, B] = [a, b].map((id) => mid(id) ?? PLACE[id]), wide = Math.abs(B[0] - A[0]) > ((size(a)?.[0] ?? 0) + (size(b)?.[0] ?? 0)) / 2 + 12, over = upright(a) && upright(b) || (CELL[a] && upright(b)) || (upright(a) && CELL[b]) || /\.in$/.test(a) || SIGNAL[a]?.[3] === 'signal' && b === 'A.v';
    const end = (id, [x, y], [X, Y]) => { const [w, h] = size(id) ?? (id === 'given.A.v' ? [170, 38] : [0, 0]), up = upright(id) || over || !wide, s = Math.sign(up ? Y - y : X - x) || 1; return up ? [[x, y + s * h / 2], [x, y + s * (h / 2 + Math.min(260, Math.abs(Y - y) * 0.45))]] : [[x + s * w / 2, y], [x + s * (w / 2 + Math.min(110, Math.abs(X - x) * 0.4)), y]]; };
    const [p, q] = end(a, A, B), [v, u] = end(b, B, A); return [p, q, u, v];
  };
  const on = ([a, b, c, d], u) => [0, 1].map((i) => (1 - u) ** 3 * a[i] + 3 * (1 - u) ** 2 * u * b[i] + 3 * (1 - u) * u * u * c[i] + u ** 3 * d[i]);
  const path = ([a, b, c, d]) => `M${a}C${b} ${c} ${d}`, head = ([, , c, d], n = 9) => { const t = Math.atan2(d[1] - c[1], d[0] - c[0]), q = (o) => `${d[0] - n * Math.cos(t + o)} ${d[1] - n * Math.sin(t + o)}`; return `M${d}L${q(0.42)}L${q(-0.42)}Z`; };

  // Who reads whom: in Rust as recorded, in JavaScript as the signals were watched.
  const EDGES = [...Object.entries(tales[0].readers).flatMap(([a, rs]) => rs.map((b) => [a, b])), ...tales[0].signals, ['A.out.v', 'given.A.v'], ['given.A.v', 'B.u'], ['A.in', 'A.pitch'], ['A.in', 'A.gap'], ['A.in', 'A.clicks'], ['A.out.v', 'A.told'], ['A.bar', 'A.told'], ['A.bar2', 'A.told'], ['B.in', 'B.u'], ['B.out.w', 'B.told'], ['B.label', 'B.told']];
  // Where the graph goes over: an input is read by a program, and what the program gives is a cell again.
  const OVER = [['A.query.input', 'A.in'], ['A.told', 'A.query.value'], ['B.query.input', 'B.in'], ['B.told', 'B.query.value']];
  const edge = ([a, b], over) => { const l = line(a, b), key = `${a} to ${b}`; return [ui.path({ key, d: path(l), fill: 'none', stroke: over ? JS : '@axis', strokeWidth: over ? 2.5 : 2, strokeDasharray: over ? '9 7' : '', inert: true }), ui.path({ key: `${key} head`, d: head(l), fill: over ? JS : '@axis', stroke: 'none', inert: true })]; };

  const ring = (id) => () => 1.5 + 3 * p.lit(id), rim = (id, calm) => () => (p.lit(id) > 0 ? '@accent' : calm);
  const cell = ([id, [x, y, name, formula, made]]) => [
    ui.rect({ key: id, x: x - W / 2, y: y - H / 2, width: W, height: H, rx: 8, fill: () => ui.mix('@surface', p.lit(id) > 0 ? '@accent' : made ? JS : '@grid', p.lit(id) > 0 ? 0.2 * p.lit(id) + 0.06 : made ? 0.1 : formula ? 0.12 : 0.5), stroke: rim(id, made ? JS : '@axis'), strokeWidth: ring(id) }),
    text(`${id} name`, x - W / 2 + 10, y - 13, name, { fontSize: 13.5 }), text(`${id} value`, x - W / 2 + 10, y + 11, () => p.is(id), { fontSize: 16, fontWeight: 600, fill: '@ink' }),
    formula && text(`${id} formula`, x, y - H / 2 - 14, `= ${formula}`, { fontSize: 13, textAnchor: 'middle', fill: '@muted' }),
  ];
  const signal = ([id, [x, y, name, kind]]) => { const [w, h] = SIZE[kind], bare = kind === 'effect'; return [
    ui.rect({ key: id, x: x - w / 2, y: y - h / 2, width: w, height: h, rx: kind === 'signal' ? 26 : 8, fill: () => ui.mix('@surface', p.lit(id) > 0 ? '@accent' : JS, p.lit(id) > 0 ? 0.2 * p.lit(id) + 0.06 : kind === 'signal' ? 0.2 : 0.08), stroke: rim(id, JS), strokeWidth: ring(id), strokeDasharray: bare ? '4 3' : '' }),
    bare ? text(`${id} name`, x, y, name, { textAnchor: 'middle', fontSize: 14 }) : [text(`${id} name`, x, y - 12, name, { fontSize: 13, textAnchor: 'middle' }), text(`${id} value`, x, y + 10, () => p.is(id), { fontSize: 16, fontWeight: 600, fill: '@ink', textAnchor: 'middle' })],
  ]; };

  // The page of that document, as it was last drawn.
  const [cx, cy, cw] = BOX.Canvas, n = (id) => ui.derived(() => p.number(id)), pitch = n('seen.pitch'), bar = n('seen.bar'), ruler = n('seen.ruler'), dot = n('seen.dot');
  const page = [
    ui.rect({ key: 'canvas', x: cx, y: cy, width: cw, height: BOX.Canvas[3], rx: 12, fill: '@surface', stroke: rim('canvas', '@axis'), strokeWidth: ring('canvas') }),
    text('canvas name', cx + 18, cy + 28, 'The page, as last drawn', { fontSize: 18, fontWeight: 600, fill: '@ink' }),
    text('pitch said', cx + 30, cy + 78, () => `pitch ${p.is('seen.pitch')}`), ui.rect({ key: 'track', x: cx + 30, y: cy + 104, width: cw - 60, height: 6, rx: 3, fill: '@grid', inert: true }),
    // The knob is under the hand, and a preview moves it at once.
    ui.circle({ key: 'knob', cx: () => cx + 30 + (cw - 60) * (pitch() - 1) / 5, cy: cy + 107, r: 11, fill: '@accent', inert: true }),
    text('ruler said', cx + 30, cy + 158, 'ruler'), ui.rect({ key: 'ruler drawn', x: cx + 30, y: cy + 172, width: () => ruler() * 1.7, height: 14, rx: 2, fill: '@muted', inert: true }),
    text('bar said', cx + 30, cy + 222, 'bar'), ui.rect({ key: 'bar drawn', x: cx + 30, y: cy + 236, width: () => bar() * 10, height: 26, rx: 3, fill: JS, inert: true }),
    text('label drawn', cx + 30, cy + 300, () => p.is('seen.label'), { fontSize: 18, fill: '@ink' }), ui.circle({ key: 'dot drawn', cx: () => cx + 30 + dot() * 6, cy: cy + 345, r: 8, fill: '@accent', inert: true }),
    ui.rect({ key: 'add', x: cx + 30, y: cy + 380, width: 90, height: 38, rx: 8, fill: '@surface', stroke: '@axis', strokeWidth: 1.5, inert: true }), text('add said', cx + 75, cy + 399, 'add', { textAnchor: 'middle', fill: '@ink' }),
  ];

  // Between the two threads.
  const LINE = 1040, port = ([a, b], name) => {
    const l = line(a, b), k = `port ${a}`; let lo = 0, hi = 1, down = l[3][1] > l[0][1]; for (let i = 0; i < 20; i++) { const m = (lo + hi) / 2; if ((on(l, m)[1] < LINE) === down) lo = m; else hi = m; } const [x] = on(l, lo);
    return [ui.rect({ key: k, x: x - 84, y: LINE - 17, width: 168, height: 34, rx: 17, fill: '@surface', stroke: JS, strokeWidth: 1.5, inert: true }), text(`${k} name`, x, LINE, name, { textAnchor: 'middle', fontSize: 14, fontWeight: 500 })];
  };
  const between = [
    ui.path({ key: 'boundary', d: `M40 ${LINE}H2500`, stroke: '@muted', strokeWidth: 2, strokeDasharray: '2 8', fill: 'none', inert: true }),
    text('above it', 60, LINE - 24, 'Worker 1: the engine, Rust', { fontSize: 18, fontWeight: 600 }), text('under it', 60, LINE + 26, 'Worker 2: the programs, JavaScript', { fontSize: 18, fontWeight: 600, fill: JS }),
  ];
  const waits = [ui.rect({ key: 'waits', x: 2150, y: LINE - 60, width: 300, height: 40, rx: 20, fill: '@accent', opacity: () => p.is('waits') ? 1 : 0, inert: true }), text('waits said', 2300, LINE - 40, 'Atomics.wait, 8 ms at most', { textAnchor: 'middle', fill: '@surface', fontWeight: 600, opacity: () => p.is('waits') ? 1 : 0 })];

  // What is on its way.
  const pulses = ui.each(p.along, (e) => e.key, (e, key) => { const { along: [a, b] } = ui.untrack(e), l = line(a, b), q = ui.derived(() => on(l, p.part(e()))); return [
    ui.path({ key: `${key} line`, d: path(l), fill: 'none', stroke: '@accent', strokeWidth: 3.5, inert: true }), ui.circle({ key, cx: () => q()[0], cy: () => q()[1], r: 8, fill: '@accent', stroke: '@surface', strokeWidth: 2, inert: true })]; });
  const messages = ui.each(p.sends, (e) => e.key, (e, key) => {
    const { sends: [a, b], says, bytes } = ui.untrack(e), l = line(a, b), q = ui.derived(() => on(l, p.part(e()))), lines = [...says, ...(bytes ? [`${bytes} bytes`] : [])], w = Math.max(...lines.map((s) => ui.measure(s, { fontSize: 17, fontWeight: 600 }).width)) + 32, h = 24 * lines.length + 14;
    return [
      ui.path({ key: `${key} line`, d: path(l), fill: 'none', stroke: '@accent', strokeWidth: 3.5, inert: true }), ui.rect({ key, x: () => q()[0] - w / 2, y: () => q()[1] - h / 2, width: w, height: h, rx: 9, fill: '@accent', stroke: '@surface', strokeWidth: 3, inert: true }),
      lines.map((s, i) => text(`${key} ${i}`, 0, 0, s, { x: () => q()[0] - w / 2 + 16, y: () => q()[1] - h / 2 + 19 + 24 * i, fontSize: 17, fontWeight: bytes && i === lines.length - 1 ? 400 : 600, fill: '@surface' })),
    ];
  });

  const docs = [['docs.pitch', 'pitch'], ['gap.let.value', 'gap']], written = [['ruler.size.w', '40 * pitch'], ['A.query.input', 'record(pitch, gap)'], ['B.query.input', 'record(u: A.v)'], ['total', '2 * B.w'], ['dot.x', 'total']];
  return {
    outputs: { tale: () => tale().name, holds: p.all },
    scene: [
      ui.rect({ key: 'ground', x: 0, y: 0, width: 2540, height: 1620, fill: tint('@grid', 0.3), inert: true }),
      between, box('StoreCore', 'StoreCore', '', { fill: tint('@grid', 0.16) }), box('Document', 'Document', 'docs.authored'), box('History', 'History', 'history'), box('Reactive', 'Reactive', 'reactive'), box('Programs', 'Programs', 'programs'),
      box('LiveModels', 'LiveModels', '', { fill: tint(JS, 0.06) }), box('HeldA', '', 'held.get(A)', { type: 'Held', foot: true }), box('HeldB', '', 'held.get(B)', { type: 'Held', foot: true }), page, waits,
docs.map(([id, name], i) => field(`doc ${name}`, id, 88, 206 + 44 * i, 294, name)), written.map(([name, f], i) => text(`doc ${name}`, 100, 314 + 30 * i, `${name} = ${f}`, { fontSize: 15 })),
      field('past', 'history.past', 88, 572, 294, 'past: transactions'),
      field('preview', 'gesture_preview', 455, 640, 320), field('due', 'due', 825, 640, 210), field('given', 'given', 1355, 640, 215),
      field('work', 'work', 455, 840, 320), field('out', 'out', 825, 840, 210), field('above', 'above', 1085, 840, 220), field('acts', 'acts', 1355, 840, 215),
      ['A', 'B'].map((q, i) => [`${q}.handed`, `${q}.answered`].map((id, k) => field(`all ${id}`, id, 1652 + 210 * k, 818 + 46 * i, 202, `all: ${id}`))),
      OVER.map((e) => edge(e, true)), EDGES.map((e) => edge(e)),
      OVER.map((e, i) => port(e, i % 2 ? 'SharedArrayBuffer' : 'postMessage')),
      Object.entries(CELL).map(cell), Object.entries(SIGNAL).map(signal),
      field('given js', 'given.A.v', 1110, 1376, 170, 'given: A.v'),
      Object.entries({ signal: 'a signal', computed: 'worked out from signals', effect: 'draws' }).map(([kind, says], i) => { const [w, h] = SIZE[kind], y = 1395 + 46 * i; return [ui.rect({ key: `legend ${kind}`, x: 1895, y: y - 11, width: 34, height: 22, rx: kind === 'signal' ? 11 : 4, fill: () => ui.mix('@surface', JS, kind === 'signal' ? 0.2 : 0.08), stroke: JS, strokeDasharray: kind === 'effect' ? '4 3' : '' , inert: true }), text(`legend ${kind} says`, 1938, y, says, { fontSize: 13 })]; }),
      pulses, messages,
    ],
  };
});
