// Text measured before it is drawn (BL-15) and CSS/SVG property names (BL-19).
import { expect, test } from 'bun:test';
import { cssProps } from '../src-ui/model/code-tools';
import { ui } from '../src-ui/model/scene';
import { drawn } from './draw-scene';

test('measure agrees with the engine layout', () => {
  // iron_text's layout: "0.075" is 262.9 px wide at 100 px, Inter 400 (tests/metrics.rs).
  expect(Math.abs(ui.measure('0.075', { fontSize: 100 }).width - 262.9)).toBeLessThan(262.9 * 0.02);
  const two = ui.measure('a\nlonger line', { fontSize: 10 });
  expect(two.lines).toBe(2);
  expect(two.width).toBe(ui.measure('longer line', { fontSize: 10 }).width);
  expect(ui.measure('W', { fontSize: 20, fontWeight: 700 }).width).toBeGreaterThan(ui.measure('W', { fontSize: 20 }).width);
});

test('a text says the point it is placed by, and the engine measures it', () => {
  const [t, base, end] = drawn([
    ui.text({ key: 't', x: 100, y: 50, content: 'Cascade −3 dB', fontSize: 16, textAnchor: 'middle', dominantBaseline: 'hanging' }),
    ui.text({ key: 'base', x: 1, y: 2, content: 'a' }), ui.text({ key: 'end', x: 1, y: 2, content: 'a', textAlign: 'right', dominantBaseline: 'capitals' }),
  ]);
  expect(t).toMatchObject({ 'transform2d.x': 100, 'transform2d.y': 50, 'text.anchor': 'middle', 'text.baseline': 'top' });
  expect(base).toMatchObject({ 'transform2d.y': 2, 'text.baseline': 'alphabetic' });
  expect(end).toMatchObject({ 'text.anchor': 'end', 'text.baseline': 'capitals' });
  expect(() => drawn([ui.text({ key: 't', x: 0, y: 0, content: 'x', dominantBaseline: 'under' as never })])).toThrow(/hanging/);
  expect(cssProps({ textAnchor: 'middle', dominantBaseline: 'hanging' })).toEqual({ 'text.anchor': 'middle', 'text.baseline': 'top' });
});

test('labels overlap neither each other nor what they avoid', () => {
  const pins = [[100, 100], [104, 100], [108, 102], [100, 140]];
  const avoid: [number, number, number, number][] = [[90, 92, 118, 108]];   // the pins' own marks
  const items = ui.labels(pins.map(([x, y], i) => ({ key: `p${i}`, x, y, content: `pin ${i}` })), { avoid });
  const boxes = drawn(items).map((t) => { const [x, y] = [t['transform2d.x'], t['transform2d.y']], m = ui.measure(t['text.content'], { fontSize: t['font.size'] }); return [x, y, x + m.width, y + m.height]; });
  const hit = (a: number[], b: number[]) => Math.min(a[2], b[2]) > Math.max(a[0], b[0]) && Math.min(a[3], b[3]) > Math.max(a[1], b[1]);
  for (let i = 0; i < boxes.length; i++) {
    expect(hit(boxes[i], avoid[0])).toBe(false);
    for (let j = i + 1; j < boxes.length; j++) expect(hit(boxes[i], boxes[j])).toBe(false);
  }
});

test('CSS and SVG property names map cleanly and old Iron names are rejected', () => {
  const scene = drawn([
    { kind: 'rect', key: 'r', x: 0, y: 0, width: 120, height: 40, 'border-radius': 8, fill: '#fff', stroke: '#222', 'stroke-width': 2, 'stroke-dasharray': '6 3' } as any,
    { kind: 'text', key: 't', x: 10, y: 10, content: 'hi', 'font-size': 18, 'font-weight': 600, 'text-anchor': 'end', 'dominant-baseline': 'middle' } as any,
  ]);
  expect(scene[0]).toMatchObject({ 'size.w': 120, 'corners.tl': 8, 'corners.bl': 8, 'stroke.width': 2, 'stroke.dash': '6 3' });
  expect(scene[1]).toMatchObject({ 'font.size': 18, 'font.weight': 600 });
  expect(() => drawn([{ kind: 'rect', key: 'r', x: 0, y: 0, w: 10, h: 10 }])).toThrow(/width/);
  expect(() => drawn([{ kind: 'text', key: 't', x: 0, y: 0, content: 'x', size: 14 }])).toThrow(/fontSize/);
  expect(cssProps({ width: 200, 'border-radius': 6, 'font-size': 16, 'align-items': 'flex-end', padding: [8, 12], 'flex-grow': 1, 'grid-column': '1 / span 2' }, { parentLayout: 'row' })).toEqual({
    'size.w': 200, 'corners.tl': 6, 'corners.tr': 6, 'corners.br': 6, 'corners.bl': 6,
    'font.size': 16, 'layout.align': 'end', 'layout.pad_t': 8, 'layout.pad_r': 12, 'layout.pad_b': 8, 'layout.pad_l': 12,
    'layout_item.w': 'fill', 'layout_item.column': 1, 'layout_item.span_x': 2,
  });
  expect(cssProps({ width: 300, 'font-size': 24, level: 5 }, { isUse: true })).toEqual({ 'size.w': 300, fontSize: 24, level: 5 });
  expect(() => cssProps({ pad: 8 })).toThrow(/padding/);
});
