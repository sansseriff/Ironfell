import { blocks, links, places, story } from 'edge stories';
import { diagram, wrap } from 'diagram';
import { player } from 'player';

// The page "How programs run": four stories at the edge between Rust and JavaScript, with the question that is decided at each step.
defineModel(({ flow, at }, ui) => {
  const THINK = 0.4;   // of each step: first the question, then what comes of it moves
  const told = ui.derived(() => story(flow())), last = ui.derived(() => told().steps.length - 1), t = player(ui, { at, last, pace: 0.18 });
  const step = ui.derived(() => told().steps[t.k()]), acts = ui.derived(() => Math.max(0, (t.f() - THINK) / (1 - THINK)));
  const room = Object.fromEntries(blocks.map(({ id }) => [id, id === 'screen' ? 7 : Object.keys(story('slide').steps[0].rows[id] ?? {}).length]));
  const d = diagram(ui, { blocks, links, places, room }, { steps: () => told().steps, at: () => t.k() ? t.k() - 1 + acts() : 0, place: () => 'web', area: [24, 52, 1866, 632] });

  const text = (key, x, y, content, props) => ui.text({ key, x, y, content, fontSize: 14, fill: '@ink-2', dominantBaseline: 'middle', inert: true, ...props });
  const lines = (key, n, x, y, gap, width, content, props) => Array.from({ length: n }, (_, i) => text(`${key}-${i}`, x, y + i * gap, () => wrap(ui, content(), width, props)[i] ?? '', props));
  const comes = (from) => () => Math.min(1, Math.max(0, (t.f() - from) * 9));

  // What the person sees: a small page of its own. It changes only when a frame is drawn.
  const was = ui.derived(() => told().steps[Math.max(0, t.k() - 1)]), turn = ui.derived(() => t.k() ? Math.min(1, Math.max(0, (acts() - 0.7) / 0.25)) : 1), seen = (f) => () => { const a = f(was()), b = f(step()); return a + (b - a) * turn(); };
  const X = 74, Y = 420, W = 168, hand = seen((s) => s.pitch), word = ui.derived(() => (turn() < 0.5 ? was() : step()).seen);
  const screen = [
    ui.rect({ key: 'screen-page', x: X - 6, y: Y - 8, width: W + 12, height: 172, rx: 6, fill: '@surface', stroke: '@axis', strokeWidth: 1, inert: true }),
    text('screen-pitch', X + 4, Y + 12, () => `pitch ${Math.round(hand())}`, { fontSize: 13 }),
    ui.rect({ key: 'screen-track', x: X + 4, y: Y + 30, width: W - 8, height: 4, rx: 2, fill: '@grid', inert: true }),
    ui.circle({ key: 'screen-knob', cx: () => X + 10 + (W - 20) * Math.min(1, (hand() - 1) / 4), cy: Y + 32, r: 7, fill: '@accent', inert: true }),
    ui.rect({ key: 'screen-bar', x: X + 4, y: Y + 60, width: seen((s) => s.seen.bar * 7), height: 22, rx: 3, fill: '@series-2', inert: true }),
    text('screen-label', X + 4, Y + 106, () => word().label, { fontSize: 14, fill: '@ink' }), text('screen-total', X + 4, Y + 136, () => `total ${word().total}`, { fontSize: 14, fill: '@ink' }),
  ];

  // What is decided in this step, by what, and what comes of it.
  const LEFT = 850, TOP = 652, rows = ui.derived(() => (step().of ?? []).map((r, i) => ({ r, i, key: `${flow()}-${t.k()}-${i}` })));
  const decision = [
    ui.rect({ key: 'ask-box', x: LEFT, y: TOP, width: 1000, height: 206, rx: 12, fill: '@surface', stroke: '@accent', strokeWidth: 1.5, opacity: () => step().ask ? comes(0)() : 0, inert: true }),
    text('ask', LEFT + 22, TOP + 28, () => step().ask ?? '', { fontSize: 19, fontWeight: 600, fill: '@ink', opacity: comes(0) }),
    ui.each(rows, (x) => x.key, (x, key) => {
      const { r: [who, why, so, yes], i } = ui.untrack(x), y = TOP + 62 + 31 * i, from = 0.06 + 0.07 * i;
      return [
        ui.circle({ key: `${key}-dot`, cx: LEFT + 29, cy: y, r: 6, fill: yes ? '@accent' : '@surface', stroke: yes ? '@accent' : '@axis', strokeWidth: 2, opacity: comes(from + 0.08), inert: true }),
        text(`${key}-who`, LEFT + 46, y, who, { fontSize: 15, fontWeight: 600, fill: '@ink', opacity: comes(from) }), text(`${key}-why`, LEFT + 206, y, why, { fontSize: 15, opacity: comes(from) }),
        text(`${key}-so`, LEFT + 556, y, so, { fontSize: 15, fontWeight: yes ? 600 : 400, fill: yes ? '@accent' : '@muted', opacity: comes(from + 0.08) }),
      ];
    }),
    ui.path({ key: 'rule-line', d: `M${LEFT + 22} ${TOP + 158}H${LEFT + 978}`, stroke: '@grid', strokeWidth: 1, fill: 'none', opacity: () => step().ask ? comes(0.3)() : 0 }),
    text('rule-name', LEFT + 22, TOP + 182, () => step().rule ? 'Rule' : '', { fontSize: 14, fontWeight: 600, fill: '@series-2', opacity: comes(0.3) }), text('rule', LEFT + 66, TOP + 182, () => step().rule ?? '', { fontSize: 15, fill: '@ink', opacity: comes(0.3) }),
  ];
  // Where it is decided.
  const at_ = (f) => () => { const b = d.layout().blocks[step().by]; return b ? f(b) : 0; };
  const mark = [
    ui.rect({ key: 'mark-by', x: at_((b) => b.x + b.w - 78), y: at_((b) => b.y - 12), width: 68, height: 23, rx: 11.5, fill: '@series-2', opacity: () => step().by ? comes(0)() : 0, inert: true }),
    ui.text({ key: 'mark-by-text', x: at_((b) => b.x + b.w - 44), y: at_((b) => b.y - 0.5), content: 'decides', fontSize: 13, fontWeight: 600, fill: '@surface', textAnchor: 'middle', dominantBaseline: 'middle', opacity: () => step().by ? comes(0)() : 0, inert: true }),
  ];
  const sign = (key, x, content, shape) => [shape, text(key, x + 24, 34, content, { fontSize: 13, fill: '@muted' })];
  return {
    outputs: { ...t.outputs, step: t.k, layout: d.layout, packet: d.packet, state: () => step() },
    actions: { ...t.actions, choose: (which) => t.from(0, which) },
    scene: [
      ui.rect({ key: 'ground', x: 0, y: 0, width: 1890, height: 1000, fill: () => ui.mix('@surface', '@grid', 0.25), inert: true }),
      text('title', 40, 34, 'How programs run', { fontSize: 24, fontWeight: 600, fill: '@ink' }), text('subtitle', 268, 36, 'Rust decides, JavaScript works. The values were recorded from Iron.'),
      sign('sign-lit', 1560, 'at work now', ui.rect({ key: 'sign-lit-box', x: 1560, y: 26, width: 16, height: 16, rx: 4, fill: () => ui.mix('@surface', '@accent', 0.1), stroke: '@accent', strokeWidth: 2, inert: true })),
      sign('sign-mark', 1690, 'changed in this step', ui.rect({ key: 'sign-mark-box', x: 1690, y: 26, width: 16, height: 16, rx: 4, fill: () => ui.mix('@surface', '@series-2', 0.2), stroke: '@series-2', strokeWidth: 1.5, inert: true })),
      d.scene, screen, mark,
      text('flow', 40, 672, () => told().name, { fontSize: 22, fontWeight: 600, fill: '@ink' }), text('where', 40, 702, () => t.k() ? `Step ${t.k()} of ${last()}` : `${last()} steps`, { fill: '@accent', fontWeight: 500 }),
      lines('say', 4, 40, 734, 26, 760, () => step().say, { fontSize: 18, fill: '@ink' }), decision,
    ],
  };
});
