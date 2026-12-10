// Text measured before it is drawn (bitter-lesson BL-15): `ui.measure` and
// `ui.labels` in a code model, and a text item's anchor and bounds.
import { expect, test } from 'bun:test';
import { normaliseScene, ui } from '../src-ui/model/scene';

test('measure agrees with the engine layout', () => {
  // iron_text's layout: "0.075" is 262.9 px wide at 100 px, Inter 400 (tests/metrics.rs).
  expect(Math.abs(ui.measure('0.075', { size: 100 }).w - 262.9)).toBeLessThan(262.9 * 0.02);
  const two = ui.measure('a\nlonger line', { size: 10 });
  expect(two.lines).toBe(2);
  expect(two.w).toBe(ui.measure('longer line', { size: 10 }).w);
  expect(ui.measure('W', { size: 20, weight: 700 }).w).toBeGreaterThan(ui.measure('W', { size: 20 }).w);
});

test('a centred text is centred on its anchor by its measured width', () => {
  const { scene } = normaliseScene([ui.text({ key: 't', x: 100, y: 50, content: 'Cascade −3 dB', size: 16, align: 'center', baseline: 'top' })], []);
  const w = ui.measure('Cascade −3 dB', { size: 16 }).w;
  expect(scene[0].bb[0]).toBeCloseTo(100 - w / 2, 1);
  expect(scene[0].bb[2]).toBeCloseTo(100 + w / 2, 1);
});

test('labels overlap neither each other nor what they avoid', () => {
  const pins = [[100, 100], [104, 100], [108, 102], [100, 140]];
  const avoid: [number, number, number, number][] = [[90, 92, 118, 108]];   // the pins' own marks
  const items = ui.labels(pins.map(([x, y], i) => ({ key: `p${i}`, x, y, content: `pin ${i}` })), { avoid });
  const { scene } = normaliseScene(items, []);
  const boxes = scene.map((s) => s.bb);
  const hit = (a: number[], b: number[]) => Math.min(a[2], b[2]) > Math.max(a[0], b[0]) && Math.min(a[3], b[3]) > Math.max(a[1], b[1]);
  for (let i = 0; i < boxes.length; i++) {
    expect(hit(boxes[i], avoid[0])).toBe(false);
    for (let j = i + 1; j < boxes.length; j++) expect(hit(boxes[i], boxes[j])).toBe(false);
  }
});
