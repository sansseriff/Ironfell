import { test, expect } from 'bun:test';
import { boxInView, guestHue, guestName, sameView, toComposition, toView } from '../src-ui/views/presence_map';

const size = { width: 800, height: 600 };

test('a composition point maps to the same place under differing cameras', () => {
  const a = { composition: 'c', x: 100, y: 50, zoom: 1 };
  const b = { composition: 'c', x: -40, y: 300, zoom: 2.5 };
  const p = { x: 130, y: 20 };
  expect(toView(p, a, size)).toEqual({ x: 430, y: 270 });
  expect(toView({ x: a.x, y: a.y }, a, size)).toEqual({ x: 400, y: 300 }); // the centre is the view's middle
  for (const cam of [a, b]) {
    const back = toComposition(toView(p, cam, size), cam, size);
    expect(back.x).toBeCloseTo(p.x, 9);
    expect(back.y).toBeCloseTo(p.y, 9);
  }
  // Another client's cursor at the same composition point lands where its
  // own view would draw it in this one.
  const theirs = toComposition({ x: 10, y: 590 }, b, { width: 300, height: 600 });
  const here = toView(theirs, a, size);
  expect(toComposition(here, a, size).x).toBeCloseTo(theirs.x, 9);
});

test('selection bounds scale with zoom', () => {
  const cam = { composition: 'c', x: 0, y: 0, zoom: 2 };
  expect(boxInView([10, 20, 30, 60], cam, size)).toEqual({ left: 420, top: 340, width: 40, height: 80 });
});

test('views within half a pixel are the same, so mutual followers settle', () => {
  const v = { composition: 'c', x: 10, y: 10, zoom: 2 };
  expect(sameView(v, { ...v, x: 10.2 })).toBe(true);
  expect(sameView(v, { ...v, x: 10.3 })).toBe(false);
  expect(sameView(v, { ...v, zoom: 2.01 })).toBe(false);
  expect(sameView(v, { ...v, composition: 'd' })).toBe(false);
  expect(sameView(null, null)).toBe(true);
  expect(sameView(v, null)).toBe(false);
});

test('guests are named by client and coloured apart', () => {
  expect(guestName(3)).toBe('Guest 3');
  expect(guestHue(1)).not.toBe(guestHue(2));
  expect(guestHue(7)).toBeGreaterThanOrEqual(0);
  expect(guestHue(7)).toBeLessThan(360);
});
