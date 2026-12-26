import { expect, test } from 'bun:test';
import { drawn } from './draw-scene';

const actions = { turn() {} };
const dial = (drag: unknown) => ({ kind: 'circle', key: 'axis A', cx: 30, cy: 50, r: 20, drag });

test('a shared stroke handler keeps the original item key', () => {
  const scene = drawn([dial({ action: 'turn' }), { ...dial({ action: 'turn' }), key: 'axis B' }], { actions });
  expect(scene.map(item => [item.key, item.drag?.action])).toEqual([['axis A', 'turn'], ['axis B', 'turn']]);
});

test('stroke diagnostics identify the item and reject ambiguous or inherited handlers', () => {
  for (const action of ['spin', 'toString']) {
    expect(() => drawn([dial({ action })], { actions })).toThrow(/axis A.*unknown drag.action.*available actions: turn/);
  }
  expect(() => drawn([dial({ action: ' ' })], { actions })).toThrow(/nonempty/);
  expect(() => drawn([dial({ action: 'turn', drives: {} })], { actions })).toThrow(/not both/);
});
