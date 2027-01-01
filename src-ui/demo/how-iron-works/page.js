import { blocks, flows, links, places } from 'iron parts';
import { room, story } from 'story';
import { diagram, wrap } from 'diagram';
import { player } from 'player';

// The page "How Iron works". Its inputs are params, which only a person's press or drag writes: which `flow` and `place`, and `at` where they put it.
defineModel(({ flow, place, at }, ui) => {
  const told = ui.derived(() => story({ blocks, flows }, flow(), place())), last = ui.derived(() => told().steps.length - 1);
  const chosen = ui.state(null), t = player(ui, { at, last });
  const d = diagram(ui, { blocks, links, places, room: room({ blocks, flows }) }, { steps: () => told().steps, at: t.p, place, press: 'about' });

  const actions = {
    ...t.actions, choose: (which) => t.from(which.flow ? 0 : t.p(), which),
    about: (it) => { if (it.phase === 'end') chosen.set(chosen() === d.pressed(it) ? null : d.pressed(it)); return {}; },
  };

  const name = (id) => blocks.find((b) => b.id === id).name, { k } = t, step = ui.derived(() => told().steps[k()]);
  const where = () => { const { go, in: inside } = step(); return [k() ? `Step ${k()} of ${last()}` : `${last()} step${last() > 1 ? 's' : ''}`, go ? go.map(name).join(' → ') : inside && `in ${name(inside)}`].filter(Boolean).join('   ·   '); };
  const text = (key, x, y, content, props) => ui.text({ key, x, y, content, fontSize: 14, fill: '@ink-2', dominantBaseline: 'middle', inert: true, ...props });
  const lines = (key, x, y, gap, width, content, props) => [0, 1, 2].map((i) => text(`${key}-${i}`, x, y + i * gap, () => wrap(ui, content(), width, props)[i] ?? '', props));
  const about = () => blocks.find((b) => b.id === chosen());
  const sign = (key, x, content, shape) => [shape, text(key, x + 24, 34, content, { fontSize: 13, fill: '@muted' })];
  return {
    outputs: {
      ...t.outputs, there: d.there, step: k, words: () => step().say, state: () => step(), layout: d.layout, packet: d.packet,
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
