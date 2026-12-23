import { expect, test } from 'bun:test';
import { normaliseScene } from '../src-ui/model/scene';

const actions = { turn() {} };
const dial = (drag: unknown) => ({ kind: 'circle', key: 'axis A', cx: 30, cy: 50, r: 20, drag });

test('a shared stroke handler keeps the original item key', () => {
  const { scene } = normaliseScene([dial({ action: 'turn' }), { ...dial({ action: 'turn' }), key: 'axis B' }], [], actions);
  expect(scene.map(item => [item.key, item.drag?.action])).toEqual([['axis A', 'turn'], ['axis B', 'turn']]);
});

test('stroke diagnostics identify the item and reject ambiguous or inherited handlers', () => {
  for (const action of ['spin', 'toString']) {
    expect(() => normaliseScene([dial({ action })], [], actions)).toThrow(/axis A.*unknown drag.action.*available actions: turn/);
  }
  expect(() => normaliseScene([dial({ action: ' ' })], [], actions)).toThrow(/nonempty/);
  expect(() => normaliseScene([dial({ action: 'turn', drives: {} })], [], actions)).toThrow(/not both/);
});

import { StrokeInputs } from '../src-ui/runtime/stroke_inputs';

test('moves preview across ticks, cancel clears and release draws the submitted value', () => {
  const strokes = new StrokeInputs();
  const job = { node: '#1', source: 'a' };
  const action = (phase: string, x: number) => strokes.apply(job, { preview: phase !== 'end', args: { phase } }, { x });
  expect(action('move', 1)).toBeUndefined();
  expect(strokes.current(job)).toEqual({ x: 1 });
  expect(strokes.current(job)).toEqual({ x: 1 });
  expect(action('cancel', 2)).toBeUndefined();
  expect(strokes.current(job)).toBeUndefined();
  action('move', 3);
  expect(action('end', 4)).toEqual({ x: 4 });
  expect(strokes.current(job)).toBeUndefined();
  action('move', 5);
  expect(strokes.current({ ...job, source: 'b' })).toBeUndefined();
});
