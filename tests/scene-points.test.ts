import { expect, test } from 'bun:test';
import { ui } from '../src-ui/model/scene';
import { DOTS } from '../src-ui/model/drawn';
import { drawn } from './draw-scene';

test('points are an array of their own, in paint order', () => {
  const xy = new Float32Array([3, 4, 8, 9]);
  const scene = drawn([ui.points({ key: 'a', xy, diameter: 4 }), ui.points({ key: 'empty', xy: new Float32Array() }), ui.points({ key: 'b', xy: xy.subarray(2) })]);
  xy.fill(0);
  expect(scene.map((r) => r['path.d'])).toEqual([
    { dots: Float32Array.of(3, 4, 8, 9) }, '', { dots: Float32Array.of(8, 9) },
  ]);
  expect(scene[0]).toMatchObject({ 'stroke.width': 4, 'fill.color': '#00000000' });
});

test('points that cannot be drawn say so', () => {
  const batch = (xy: unknown, diameter = 3) => [{ kind: 'points', key: 'a', xy, diameter }];
  for (const xy of [[1, 2], new Float32Array(1), new Float32Array([0, NaN]), new Float32Array([0, -Infinity]), new Float32Array(2 * DOTS + 2)]) expect(() => drawn(batch(xy))).toThrow(/points "a"/);
  expect(() => drawn(batch(new Float32Array(2), 0))).toThrow(/diameter/);
});
