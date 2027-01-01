const tx = await iron.tx(), page = tx.createComposition('The transform');
tx.set(page, { background: 'custom', background_color: '#000000' });
tx.createNode(page, 'rect', { name: 'screen', x: 0, y: 0, width: 1600, height: 900, fill: '#000000' });

// What several things follow. Those with a pace go evenly.
const wound = tx.createParam(page, 'wound', 0);                         // seconds of the signal that are taken, green on the strip, and wound up
const whole = tx.createParam(page, 'whole', true);                      // at first all 4.4 s are wound, and nothing is taken
const winding = tx.createParam(page, 'winding', 2.05, { pace: 0.025 }); // turns a second
const room = tx.createParam(page, 'room', 4.5);                         // seconds that fit in the strip's usual width
const looking = tx.createParam(page, 'looking', 0, { pace: 0.5 });      // from 0 to 1 once: the eye is led to the centre of mass

const taken = tx.createCodeModel(page, { name: 'taken', inputs: { whole, wound }, source: `defineModel(({ whole, wound }) => ({ outputs: { seconds: () => whole() ? 4.4 : wound() } }));` }).out('seconds');

/** A kind of thing: its settings as they are at first, and what it draws of them. */
const kind = (name, inputs, draw) => tx.defineComponent(name, { width: 1600, height: 900, inputs, kernel: `
import { GREEN, RED, TEAL, mix, stage } from 'stage';
import { speed } from 'machine';
import * as things from 'things';
defineModel((its, ui) => { const M = stage(ui); return { scene: [${draw}] }; });` });
const place = (name, of, inputs) => tx.place(of, page, { name, x: 0, y: 0, inputs });
const thing = (name, settings, draw, follows = {}) => place(name, kind(name, { ...settings, ...Object.fromEntries(Object.keys(follows).map((k) => [k, 0])) }, draw), follows);

// The things, the lowest first.
thing('plane', {}, `things.ground(M)`);
thing('coil', {}, `things.coil(M, its)`, { winding, taken });
thing('look', {}, `things.look(M, its)`, { t: looking, winding, taken });
// The transform is the centre of mass so many times as far from zero. `slid`: how far each of the others has come out of the first, to the end of the one before it.
const Others = kind('others', { count: 2, slid: 0, winding: 0, taken: 0 }, `ui.when(() => its.slid() > 0, () => ui.each(() => Array.from({ length: its.count() }, (_, i) => i + 1), (n) => 'arrow ' + n, (n, key) => {
  const end = (more) => () => things.far(n() * its.slid() + more, its.winding, its.taken);
  return M.arrow(key, end(0), end(1), { color: () => ui.mix(RED, TEAL, its.slid()), w: 6, tip: 0.2 });
}))`);
place('two-more', Others, { count: 2, winding, taken });
place('five-more', Others, { count: 5, winding, taken });
const arrow = thing('arrow', { long: 1 }, `M.arrow('arrow', things.ZERO, () => things.far(its.long, its.winding, its.taken), { color: RED, w: 7, tip: 0.22 })`, { winding, taken });
tx.set(arrow, { opacity: 0 });
thing('centre', {}, `things.centre(M, { winding: its.winding, taken: its.taken })`, { winding, taken });
thing('speed', {}, `speed(M, 'speed', its.winding, { at: [2.605, -0.695], color: GREEN })`, { winding });
thing('strip', { lit: 1, edge: 1.378 }, `things.strip(M, { ...its, until: its.taken }).items`, { room, taken: wound });
thing('beats', { drawn: 0 }, `things.twoBeats(M, things.strip(M, { room: its.room }), { drawn: its.drawn, opacity: its.drawn })`, { room });
thing('formula', { y: 2.74, division: 1, framed: 0 }, `things.formula(M, its), things.strike(M, { opacity: its.division }), things.frame(M, { y: its.y, drawn: its.framed })`);
thing('name', { drawn: 0 }, `things.itsName(M, { drawn: its.drawn, opacity: its.drawn })`);
// The 2 of "2 beats per second" on its way to the 2 of "2.00 cycles/second". At both ends it is one with the 2 that stands there.
thing('two', { moved: 0 }, `ui.when(() => its.moved() > 0 && its.moved() < 1, () => M.text('two', '2', { at: () => mix([things.strip(M, { room: its.room }).X(1) + 0.085, 3.556], [2.605, -0.695], its.moved()), size: () => mix(0.386, 0.5, its.moved()), align: 'left' }))`, { room });
return await tx.commit('scene');
