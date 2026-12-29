/**
 * How an agent writes a code model (plans/specs/one-graph.md §3.1): the part of the SDK text
 * (`code-prompt.ts`) between the transactions and the scene items, and the models its idioms use.
 * tests/live-model.test.ts runs every example here. ASCII only in LIVE_MODELS: Bun writes other
 * characters in a String.raw as escapes, Vite does not, and the SDK's hash is of this text.
 */
export const LIVE_MODELS = String.raw`// ---- CODE MODELS ------------------------------------------------------------
// source is plain JavaScript (no TypeScript, no DOM, timers or network) that calls defineModel once. It is an ES module, and may begin with
//   import { join, steps, trace } from 'std:motion';   // code Iron brings: iron.library.describe('std:motion') for anything that goes in steps
//   import { snell } from 'optics';                 // what a tx.createModule('optics', source) exports, or a component of that name
// Write once what two programs need, as a module. An edit of it reaches all that import it. No npm, no URLs. Then:
//   defineModel((inputs, ui) => {        // the setup: runs ONCE, when the model is made
//     return { outputs, actions, scene, size? };   // each may be left out
//   });
// Inputs are SIGNALS: functions you call for the value now. gap() is the number; gap is not.
// Setup runs once, so nothing read there would ever change. Wrap what should follow in a function:
//   ui.circle({ key: 'a', cx: () => 16 + gap(), cy: 60, r: 8 })     // cx is live, cy and r are constant
// Any property may be a function. Iron runs it again only when a signal it read changed, so
// write each property's function for that property alone, and share work with ui.derived.
//
//   gap()                 an input's value. An overrides input reads {} when empty: ov().dot3?.y ?? 60
//   ui.size()             { width, height }: the box the layout gave this model (0: none set). Draw to fill it.
//   ui.derived(() => ...)   a value worked out once from other signals and shared. Read it by calling it.
//   ui.state(first)       a value the model keeps: s(), s.set(v), s.update(v => ...). Replace it, never change it in place:
//                         xs.update(a => [...a, x]), not xs().push(x). Written in actions and ui.tick only.
//                         ui.state(() => fresh(seed())) starts again whenever a signal read there changes.
//   ui.buffer(array)      a big array changed in place (a lattice, particles, a mesh): b() reads it, b.edit(a => { a[i] = 1; }) changes it.
//   ui.tick(dt => { ... }, { while: running })   runs each frame while running() is true; dt in seconds. Simulations step here.
//   ui.each(() => list(), x => x.id, (x, key) => item)   items for a list that changes. Runs once for each new key;
//                         x is a signal too: x().y. Give an item key, or key + '-label' for more than one: return [a, b].
//                         A third argument, i, is a signal of the position. A list that never changes needs only list.map(...).
//   ui.items(() => [ui.rect({ ... }), ...])                  finished items worked out together, when each depends on the last
//                                                        (texts set after each other). All run again when any changes: else make them apart.
//   ui.when(() => on(), () => item, () => otherwise)     an item, or items, that come and go. Never put a bare function in scene.
//   ui.untrack(() => gap())   reads without following (rare)
//
// scene: items, ui.each, ui.when, and lists of them, nested as you like, drawn first to last. Every key is a constant string,
// unique in the whole scene. Under ui.group, x, y and opacity may be live and children is a list.
// outputs: { name: signal, function or constant }: plain data others read as model.out('name'), or whole as an input (the
// record of its outputs: m().spread), and you as iron.get(id).data. Models that read one another answer in the same frame.
// Many numbers come in two kinds, and each stays what it is for whoever reads it. A list ([1, 2, 3]) is for everyday values: formulas
// work with it, actions can set it. A typed array (Float32Array) is for heavy data, thousands of points and more: a formula only
// passes it on, or reads its len, min, max, first, last or at(...); compute on it in a model. An action cannot set one: Array.from(a).
// size: [width, height], or a function of it, when the model sits in a tx.stack or tx.grid, so the layout gives it the room it needs.
// actions: { name(args) { ... } }: what a press or a stroke does. Read signals, write state, and return { set: { input: value } } to
// change inputs (one undo step). During a stroke, set on 'move' is a preview: inputs read as they were BEFORE the stroke, so
// base() + delta[0] is right on every move. Clear what a stroke holds on 'end' and 'cancel'. Call an action from a
// std:button (inputs: { model: m, action: 'quench' }) or a stroke over an item (drag: { action: 'paint' }). Never bump a
// counter param to signal a model. A function that runs longer than 250 ms is stopped: do a long scan a piece a frame, in ui.tick.
//
// Inside a function, ui.plot, ui.labels and ui.lathe give plain values. In setup, give their options functions and what they return follows:
//   const plot = ui.plot({ key: 'p', box: [60, 40, 400, 200], x: { domain: [0, 10] }, y: { domain: () => [0, top()] } });
//   scene: [plot.grid, plot.curve('c', xs, () => ys(), { stroke: '@series-1' }), ui.text({ key: 't', x: () => plot.X(at()), y: 20, content: 'now' })]
//   ui.labels(() => pins().map(p => ({ key: p.id, x: p.x, y: p.y, content: p.name })))     geometry: ui.lathe({ profile: () => outline() })
//
// Mistakes to avoid. Iron names the first three when they happen. The rest just stand still: move each input and look.
//   cx: 16 + gap            a signal used as a number. Call it, in a function: () => 16 + gap()
//   const x = gap() * 2     read in setup, so it would stand still. const x = ui.derived(() => gap() * 2), then x()
//   key: () => 'dot' + i()  a key never changes
//   let best = 0; ...         a plain variable changed later: nothing follows it. Use ui.state, or ui.derived
//   xs().push(v)            changed in place: nothing follows. xs.update(a => [...a, v]), or ui.buffer
//   if (gap() > 3) return ... in setup: decides once. Use ui.when, or decide inside the function
//   Math.random()           seed your own generator and keep the seed in ui.state
`;

/** Worked examples: each is a whole source, with the inputs it is run on. */
export const LIVE_EXAMPLES: { title: string; inputs: Record<string, unknown>; source: string }[] = [
  {
    title: 'Live properties, a shared value, a native drag, and a list that changes',
    inputs: { gap: 30, n: 6, ov: { dot2: { y: 40 } } },
    source: String.raw`defineModel(({ gap, n, ov }, ui) => {
  const dots = ui.derived(() => Array.from({ length: n() }, (_, i) => ({ key: 'dot' + i, x: 16 + i * gap(), y: ov()['dot' + i]?.y ?? 60 })));
  const ys = () => dots().map(d => d.y);
  return {
    outputs: { spread: () => n() ? Math.max(...ys()) - Math.min(...ys()) : 0 },
    scene: [
      ui.line({ key: 'rest', x1: 0, y1: 60, x2: () => ui.size().width || 400, y2: 60, stroke: '@grid' }),
      ui.each(dots, d => d.key, (d, key) => [
        ui.circle({ key, cx: () => d().x, cy: () => d().y, r: 8, fill: () => d().y === 60 ? '@series-1' : '@series-2',
          drag: { axis: 'y', drives: ui.override('ov', key, 'y'), value: () => d().y, snap: [60] } }),
        ui.when(() => d().y !== 60, () => ui.text({ key: key + '-off', x: () => d().x + 12, y: () => d().y, content: () => ui.fmt(60 - d().y, 0), fontSize: 11, fill: '@muted' })),
      ]),
    ],
  };
});`,
  },
  {
    title: 'A simulation: state, a buffer changed in place, a clock, a button and a plot',
    inputs: { count: 40, speed: 60, running: true, seed: 1 },
    source: String.raw`const W = 400, H = 240;
defineModel(({ count, speed, running, seed }, ui) => {
  const start = () => { // x, y, vx, vy of each, from the seed
    let s = seed() * 7919 + 1;
    const rand = () => (s = (s * 48271) % 2147483647) / 2147483647;
    return Float32Array.from({ length: count() * 4 }, (_, i) => i % 4 === 0 ? rand() * W : i % 4 === 1 ? rand() * H : rand() * 2 - 1);
  };
  const ps = ui.buffer(start);                              // starts again when seed or count changes
  const history = ui.state(() => { seed(); count(); return [0]; });
  const hits = () => history()[history().length - 1];
  ui.tick(dt => {
    let n = 0;
    ps.edit(p => {
      for (let i = 0; i < p.length; i += 4) for (const [a, end] of [[0, W], [1, H]]) {
        p[i + a] += p[i + a + 2] * speed() * dt;
        if (p[i + a] < 0 || p[i + a] > end) { p[i + a] = Math.min(end, Math.max(0, p[i + a])); p[i + a + 2] *= -1; n++; }
      }
    });
    history.update(h => [...h, h[h.length - 1] + n].slice(-200));
  }, { while: running });
  const plot = ui.plot({ key: 'hits', box: [460, 20, 300, 200], x: { domain: [0, 200], label: 'frames' }, y: { domain: () => [0, Math.max(10, hits() * 1.1)], label: 'wall hits' } });
  return {
    outputs: { hits, label: () => running() ? 'Pause' : 'Play' },
    actions: {
      toggle() { return { set: { running: !running() } }; },
      stop() { ps.edit(p => { for (let i = 0; i < p.length; i += 4) p[i + 2] = p[i + 3] = 0; }); },
    },
    scene: [
      ui.rect({ key: 'box', x: 0, y: 0, width: W, height: H, fill: '@surface', stroke: '@line', inert: true }),
      ui.points({ key: 'particles', diameter: 5, color: '@series-1', xy: () => { const p = ps(); return Float32Array.from({ length: p.length / 2 }, (_, i) => p[(i >> 1) * 4 + i % 2]); } }),
      plot.grid,
      plot.curve('curve', () => history().map((_, i) => i), history, { stroke: '@series-1' }),
    ],
  };
});`,
  },
  {
    title: 'A programmable drag: one stroke action turns two dials, previewed until release',
    inputs: { tilt: 0.4, roll: 1.2 },
    source: String.raw`const center = { tilt: 120, roll: 320 }, y0 = 120;
defineModel((inputs, ui) => {
  const held = ui.state(null);                              // which dial the pointer has
  return {
    outputs: { sum: () => inputs.tilt() + inputs.roll() },
    actions: {
      turn({ key, current: [x, y], phase }) {
        held.set(phase === 'move' ? key : null);
        return { set: { [key]: Math.atan2(y - y0, x - center[key]) } };   // a preview on 'move', kept on 'end', dropped on 'cancel'
      },
    },
    scene: Object.keys(center).map(key => {                 // two dials, always: no ui.each needed
      const angle = inputs[key], x = () => center[key] + 70 * Math.cos(angle()), y = () => y0 + 70 * Math.sin(angle());
      return [
        ui.circle({ key: key + '-rim', cx: center[key], cy: y0, r: 70, fill: 'none', stroke: '@grid', inert: true }),
        ui.line({ key: key + '-arm', x1: center[key], y1: y0, x2: x, y2: y, stroke: '@accent', strokeWidth: 2, inert: true }),
        ui.circle({ key, cx: x, cy: y, r: () => held() === key ? 17 : 14, fill: '@accent', drag: { action: 'turn' } }),
        ui.text({ key: key + '-label', x: center[key], y: y0 + 100, textAnchor: 'middle', content: () => key + ' ' + ui.fmt(angle() * 180 / Math.PI, 0) + '°', fill: '@ink' }),
      ];
    }),
  };
});`,
  },
];
