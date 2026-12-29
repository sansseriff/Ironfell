// iron.trial's program beside the document (src-ui/model/trial.ts): any step, action or time, its shapes by key in the program's words.
import { expect, test } from 'bun:test';
import { trial, withModules } from '../src-ui/model/trial';

const ui = { tokens: [['series-1', '#0284c7']] as [string, string][] };
const SOURCE = `import { twice } from 'lib';
defineModel(({ k, at }, ui) => { const n = ui.state(0), t = ui.state(0); ui.tick((dt) => t.set(t() + dt), { while: () => t() < 0.5 });
  return { outputs: { v: () => twice(k()), n: () => n(), t: () => t() }, actions: { up: ({ by }) => { n.set(n() + by); return { set: { k: k() + by } }; } },
    scene: [ui.circle({ key: 'dot', cx: () => 10 * at(), cy: 5, r: 4, fill: '@series-1' }), ui.rect({ key: 'box', x: 1, y: 2, width: 30, height: 40, rx: 3 }), ui.text({ key: 'word', x: 0, y: 0, content: () => 'at ' + at() })] }; });`;

test('any inputs, an action, and time', () => {
  const t = trial(withModules(SOURCE, { lib: 'export const twice = (x) => 2 * x;' }), { k: 3, at: 0 }, ui);
  expect(t.outputs.v).toBe(6);
  expect(t.set({ at: 2.5 }).shapes.dot).toEqual({ kind: 'circle', opacity: 1, x: 25, y: 5, r: 4, fill: t.color('@series-1') });
  expect(t.shapes.box).toMatchObject({ kind: 'rect', x: 1, y: 2, width: 30, height: 40, rx: 3 });
  expect([t.shapes.word.content, Object.keys(t.shapes)]).toEqual(['at 2.5', ['dot', 'box', 'word']]);
  expect([t.act('up', { by: 2 }), t.outputs.v, t.outputs.n]).toEqual([{ k: 5 }, 10, 2]);
  expect([t.tick(0.25).outputs.t.toFixed(2), t.tick(9).outputs.t < 0.6]).toEqual(['0.25', true]);
});

test('what is wrong is thrown, and library code can be tried before it is written', () => {
  const lib = { lib: 'export const twice = (x) => { if (x > 4) throw new Error("too much"); return 2 * x; };' };
  const t = trial(withModules(SOURCE, lib), { k: 3, at: 0 }, ui);
  expect(() => t.set({ k: 5 })).toThrow('too much');
  expect(() => t.set({ K: 5 })).toThrow('no input is named "K"');
  expect(t.set({ k: 4 }).outputs.v).toBe(8);
  expect(() => trial(SOURCE, { k: 3, at: 0 }, ui)).toThrow("there is no 'lib'");
  const over = withModules(withModules(SOURCE, lib), { lib: 'export const twice = () => 0;' });
  expect(trial(over, { k: 9, at: 0 }, ui).outputs.v).toBe(0);
});
