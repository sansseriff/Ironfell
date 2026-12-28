import { blocks, flows, links, places } from 'iron parts';
import { room, story } from 'story';
import { diagram, wrap } from 'diagram';

// The page "How Iron works". Its inputs are params, which only a person's press or drag writes: which `flow` and `place`, `at` where they put it, and
// `run`, one more with each press of Play. at + played is how far along the flow is.
defineModel(({ flow, place, at, run }, ui) => {
  const PACE = 0.32;   // steps a second
  const told = ui.derived(() => story({ blocks, flows }, flow(), place())), last = ui.derived(() => told().steps.length - 1);
  const over = ui.state(ui.untrack(run)), played = ui.state(0), chosen = ui.state(null), p = ui.derived(() => Math.min(last(), Math.max(0, at() + played())));
  const plays = ui.derived(() => run() !== over() && p() < last()), stop = () => over.set(run());
  ui.tick((dt) => played.update((s) => s + dt * PACE), { while: plays });
  const d = diagram(ui, { blocks, links, places, room: room({ blocks, flows }) }, { steps: () => told().steps, at: p, place, press: 'about' });

  const go = (to, more) => { played.set(0); return { set: { at: Math.min(last(), Math.max(0, to)), ...more } }; };
  const actions = {
    choose: (which) => { stop(); return go(which.flow ? 0 : p(), which); },
    on: () => { stop(); return go(Math.floor(p() + 1.001)); },
    back: () => { stop(); return go(Math.ceil(p() - 1.001)); },
    play: () => { if (plays()) { stop(); return go(p()); } return go(p() < last() ? p() : 0, { run: run() + 1 }); },
    about: ({ meta, phase }) => { if (phase === 'end') chosen.set(chosen() === meta.block ? null : meta.block); return {}; },
  };

  const name = (id) => blocks.find((b) => b.id === id).name, k = ui.derived(() => Math.ceil(p() - 1e-9)), step = ui.derived(() => told().steps[k()]);
  const where = () => { const { go, in: inside } = step(); return [k() ? `Step ${k()} of ${last()}` : `${last()} step${last() > 1 ? 's' : ''}`, go ? go.map(name).join(' → ') : inside && `in ${name(inside)}`].filter(Boolean).join('   ·   '); };
  const text = (key, x, y, content, props) => ui.text({ key, x, y, content, fontSize: 14, fill: '@ink-2', dominantBaseline: 'middle', inert: true, ...props });
  const lines = (key, x, y, gap, width, content, props) => [0, 1, 2].map((i) => text(`${key}-${i}`, x, y + i * gap, () => wrap(ui, content(), width, props)[i] ?? '', props));
  const about = () => blocks.find((b) => b.id === chosen());
  const sign = (key, x, content, shape) => [shape, text(key, x + 24, 34, content, { fontSize: 13, fill: '@muted' })];
  return {
    outputs: {
      last, played, done: () => plays() ? -1 : run(), there: d.there, step: k, label: () => plays() ? 'Pause' : 'Play', words: () => step().say, state: () => step(), layout: d.layout, packet: d.packet,
    },
    actions,
    scene: [
      ui.rect({ key: 'ground', x: 0, y: 0, width: 1600, height: 1000, fill: () => ui.mix('@surface', '@grid', 0.25), inert: true }),
      text('title', 60, 34, 'How Iron works', { fontSize: 24, fontWeight: 600, fill: '@ink' }), text('subtitle', 262, 36, 'What each part holds, and what one event touches of it'),
      sign('sign-lit', 760, 'at work now', ui.rect({ key: 'sign-lit-box', x: 760, y: 26, width: 16, height: 16, rx: 4, fill: () => ui.mix('@surface', '@accent', 0.1), stroke: '@accent', strokeWidth: 2, inert: true })),
      sign('sign-mark', 884, 'changed in this step', ui.rect({ key: 'sign-mark-box', x: 884, y: 26, width: 16, height: 16, rx: 4, fill: () => ui.mix('@surface', '@series-2', 0.2), stroke: '@series-2', strokeWidth: 1.5, inert: true })),
      sign('sign-quiet', 1062, 'not touched', ui.rect({ key: 'sign-quiet-box', x: 1062, y: 26, width: 16, height: 16, rx: 4, fill: '@surface', stroke: '@axis', strokeWidth: 1, inert: true })),
      d.scene,
      text('flow', 60, 790, () => told().name, { fontSize: 20, fontWeight: 600, fill: '@ink' }), text('kind', () => 72 + ui.measure(told().name, { fontSize: 20, fontWeight: 600 }).width, 792, () => told().kind ?? ''),
      text('where', 60, 815, where, { fill: '@accent', fontWeight: 500 }), lines('say', 60, 841, 23, 900, () => step().say, { fontSize: 17, fill: '@ink' }),
      text('about-name', 1040, 790, () => about()?.name ?? '', { fontSize: 17, fontWeight: 600, fill: '@ink' }), lines('about', 1040, 815, 20, 520, () => about()?.about ?? 'Press a block to read more about it.', { fontSize: 14 }),
    ],
  };
});
