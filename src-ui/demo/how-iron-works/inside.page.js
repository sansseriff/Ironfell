import { insides, things } from 'edge told';
import { play } from 'graph in time';
import { head, on, path } from 'lines of iron';
import { H, PARAM, ROOM, ROW, W, bucket, column, slot } from 'rooms of iron';

// The second region of the map: the inside of `reactive`, with a small graph that stays in Rust. Over it the cells, by height; under them the buckets they
// wait in; at the bottom the list they are all in, where links are numbers. What they do was recorded from Iron (`graph/shown.rs`, `map/inside.ts`).
defineModel(({ inside, ...at }, ui) => {
  const tale = ui.derived(() => insides.find((s) => s.name === inside()) ?? insides[0]), time = ui.derived(() => at[tale().name]()), p = play(ui, tale, time);
  const text = (key, x, y, content, props) => ui.text({ key, x, y, content, fontSize: 15, fill: '@ink-2', dominantBaseline: 'middle', inert: true, ...props });
  const numbers = insides[0].at, NAMES = Object.keys(numbers), has = (id, x) => p.is(id).split(', ').includes(x), many = (id) => (p.is(id) ? p.is(id).split(', ') : []);
  const param = (c) => c === 'a' || c === 'b', X = Object.fromEntries(NAMES.map((c) => [c, ui.derived(() => param(c) ? PARAM : column(p.number(`${c}.height`)))]));
  const asleep = (c) => has(`${c}.flags`, 'ASLEEP');

  const box = (id, [x, y, w, h], name, says, props) => [ui.rect({ key: `room ${id}`, x, y, width: w, height: h, rx: 12, fill: () => ui.mix('@surface', '@grid', props?.much ?? 0), stroke: '@axis', strokeWidth: 1.5, ...props?.rect }),
    text(`room ${id} name`, x + 18, y + 26, name, { fontSize: props?.size ?? 20, fontWeight: 600, fill: '@ink' }), says && text(`room ${id} says`, x + w - 18, y + 26, says, { fontSize: 13, textAnchor: 'end', fill: '@muted' })];

  // A line between any two that ever read one another, there while they do.
  const pairs = [...new Set(insides.flatMap((s) => [s.rest, ...s.events.filter((e) => e.set?.endsWith('.readers')).map((e) => ({ [e.set]: e.to }))].flatMap((o) => Object.entries(o).filter(([k]) => k.endsWith('.readers')).flatMap(([k, v]) => v.split(', ').filter(Boolean).map((r) => `${k.slice(0, -8)} ${r}`)))))].map((s) => s.split(' '));
  const spot = (id) => { if (id === 'hand') return [PARAM, 1800, 0, 0]; const b = id.match(/^bucket\.(\d)$/); if (b) { const [x, y, w] = bucket(+b[1]); return [x + w / 2, y, w, 0]; } return [X[id](), ROW[id], W, H]; };
  const line = (a, b) => { const [ax, ay, aw, ah] = spot(a), [bx, by, bw, bh] = spot(b), up = /bucket|hand/.test(a + b) || Math.abs(ax - bx) < aw / 2;
    if (up) { const s = Math.sign(by - ay) || 1, y0 = ay + s * ah / 2, y1 = by - s * bh / 2, k = Math.min(90, Math.abs(y1 - y0) / 2); return [[ax, y0], [ax, y0 + s * k], [bx, y1 - s * k], [bx, y1]]; }
    const s = Math.sign(bx - ax), x0 = ax + s * aw / 2, x1 = bx - s * bw / 2, k = Math.min(160, Math.abs(x1 - x0) * 0.45); return [[x0, ay], [x0 + s * k, ay], [x1 - s * k, by], [x1, by]]; };
  const links = pairs.map(([a, b]) => { const l = ui.derived(() => line(a, b)), here = () => has(`${a}.readers`, b) ? 1 : 0; return [
    ui.path({ key: `link ${a} ${b}`, d: () => path(l()), fill: 'none', stroke: '@axis', strokeWidth: 2, opacity: here, inert: true }), ui.path({ key: `link ${a} ${b} head`, d: () => head(l()), fill: '@axis', stroke: 'none', opacity: here, inert: true })]; });

  const cell = (c) => { const y = ROW[c], x = X[c], dim = () => asleep(c) ? 0.5 : 1; return [
    ui.rect({ key: `cell ${c}`, x: () => x() - W / 2, y: y - H / 2, width: W, height: H, rx: 8, fill: () => ui.mix('@surface', p.lit(c) > 0 ? '@accent' : '@grid', p.lit(c) > 0 ? 0.2 * p.lit(c) + 0.06 : param(c) ? 0.5 : 0.12), stroke: () => p.lit(c) > 0 || has(`${c}.flags`, 'QUEUED') ? '@accent' : '@axis', strokeWidth: () => 1.5 + 3 * p.lit(c), strokeDasharray: () => asleep(c) ? '5 5' : '' }),
    text(`cell ${c} name`, 0, y - 14, () => param(c) ? c : `${c} = ${p.is(`${c}.formula`)}`, { x: () => x() - W / 2 + 11, fontSize: 14, opacity: dim }), text(`cell ${c} value`, 0, y + 12, () => p.is(c), { x: () => x() - W / 2 + 11, fontSize: 18, fontWeight: 600, fill: '@ink', opacity: dim }),
  ]; };

  const buckets = [0, 1, 2, 3].map((h) => { const [x, y, w, hh] = bucket(h); return [
    ui.path({ key: `shelf ${h}`, d: `M${x} ${y}V${y + hh}H${x + w}V${y}`, fill: 'none', stroke: () => p.is('lowest') === String(h) ? '@accent' : '@axis', strokeWidth: () => p.is('lowest') === String(h) ? 3 : 1.5, inert: true }), text(`shelf ${h} name`, x + w / 2, y + hh + 14, `[${h}]`, { textAnchor: 'middle', fontSize: 14 }),
    [0, 1, 2].map((i) => { const c = () => many(`bucket.${h}`)[i], there = () => c() ? 1 : 0; return [ui.rect({ key: `in ${h} ${i}`, x: x + 10, y: y + hh - 42 - 42 * i, width: w - 20, height: 36, rx: 6, fill: () => ui.mix('@surface', '@accent', 0.16), stroke: '@accent', strokeWidth: 1.5, opacity: there, inert: true }), text(`in ${h} ${i} name`, x + 24, y + hh - 24 - 42 * i, () => c() ? `${numbers[c()]}   ${c()}` : '', { fontWeight: 600, fill: '@ink' })]; }),
  ]; });
  const lowest = ui.derived(() => p.is('lowest') === '–' ? null : column(+p.is('lowest')));
  const slots = NAMES.map((c) => { const [x, y, w, h] = slot(numbers[c]), row = (k, i, says, props) => [text(`slot ${c} ${k}`, x + 14, y + 66 + 32 * i, k, { fontSize: 13.5, fill: '@muted' }), text(`slot ${c} ${k} is`, x + 82, y + 66 + 32 * i, says, { fontSize: 14, fontWeight: 600, fill: '@ink', ...props })]; return [
    ui.rect({ key: `slot ${c}`, x, y, width: w, height: h, rx: 8, fill: () => ui.mix('@surface', p.lit(c) > 0 || p.lit(`${c}.flags`) > 0 || p.lit(`${c}.height`) > 0 ? '@accent' : '@grid', p.lit(c) > 0 || p.lit(`${c}.flags`) > 0 || p.lit(`${c}.height`) > 0 ? 0.14 : 0.25), stroke: '@axis', strokeWidth: 1.5, inert: true }),
    text(`slot ${c} number`, x + 14, y + 26, `[${numbers[c]}]`, { fontSize: 16, fontWeight: 600, fill: '@ink' }), text(`slot ${c} name`, x + 52, y + 26, `${c}.${param(c) ? 'let.value' : 'size.w'}`, { fontSize: 15, fill: '@ink' }),
    row('height', 0, () => p.is(`${c}.height`)), row('readers', 1, () => many(`${c}.readers`).map((r) => numbers[r]).join(', ') || '–'), row('formula', 2, () => param(c) ? 'None' : 'Some'), row('flags', 3, () => many(`${c}.flags`)[0] ?? '–', { fill: () => p.is(`${c}.flags`) ? '@accent' : '@ink' }), text(`slot ${c} flag 2`, x + 82, y + 188, () => many(`${c}.flags`)[1] ?? '', { fontSize: 14, fontWeight: 600, fill: '@accent' }),
  ]; });

  const pulses = ui.each(p.along, (e) => e.key, (e, key) => { const { along: [a, b] } = ui.untrack(e), l = ui.derived(() => line(a, b)), q = ui.derived(() => on(l(), p.part(e()))); return [
    ui.path({ key: `${key} line`, d: () => path(l()), fill: 'none', stroke: '@accent', strokeWidth: 3.5, inert: true }), ui.circle({ key, cx: () => q()[0], cy: () => q()[1], r: 8, fill: '@accent', stroke: '@surface', strokeWidth: 2, inert: true })]; });
  const messages = ui.each(p.sends, (e) => e.key, (e, key) => { const { sends: [a, b], says: [says] } = ui.untrack(e), l = ui.derived(() => line(a, b)), q = ui.derived(() => on(l(), p.part(e()))), w = ui.measure(says, { fontSize: 17, fontWeight: 600 }).width + 32; return [
    ui.rect({ key, x: () => q()[0] - w / 2, y: () => q()[1] - 19, width: w, height: 38, rx: 9, fill: '@accent', stroke: '@surface', strokeWidth: 3, inert: true }), text(`${key} says`, 0, 0, says, { x: () => q()[0] - w / 2 + 16, y: () => q()[1], fontSize: 17, fontWeight: 600, fill: '@surface' })]; });

  return {
    outputs: { holds: p.all },
    scene: [
      ui.rect({ key: 'ground', x: 0, y: 1660, width: 2540, height: 1410, fill: () => ui.mix('@surface', '@grid', 0.3), inert: true }),
      box('graph', ROOM.graph, 'reactive: Reactive', `graph.rs, ${things.Reactive.of} fields`),
      box('another', ROOM.another, 'another page', '', { size: 14, much: 0.3, rect: { strokeDasharray: () => p.is('other') ? '' : '6 6' } }),
      [0, 1, 2, 3].map((h) => ui.path({ key: `over ${h}`, d: `M${column(h)} 1830V2440`, stroke: '@grid', strokeWidth: 1.5, fill: 'none', inert: true })), [0, 1, 2, 3].map((h) => text(`over ${h} name`, column(h), 1812, `height ${h}`, { fontSize: 14, textAnchor: 'middle', fill: '@muted' })),
      text('buckets name', 70, 2490, 'buckets', { fontSize: 18, fontWeight: 600, fill: '@ink' }), text('buckets type', 70, 2514, 'Vec<Vec<u32>>, by height', { fontSize: 13, fill: '@muted' }), text('lowest name', 70, 2562, () => `lowest: ${p.is('lowest')}`, { fontSize: 15, fontWeight: 600, fill: '@ink' }),
      text('cells name', 70, 2722, 'cells', { fontSize: 18, fontWeight: 600, fill: '@ink' }), text('cells type', 125, 2723, 'Vec<Cell>: a link is a number in this list', { fontSize: 13, fill: '@muted' }),
      buckets, ui.path({ key: 'lowest', d: () => { const x = lowest() ?? 0; return `M${x - 11} 2648H${x + 11}L${x} 2630Z`; }, fill: '@accent', stroke: 'none', opacity: () => lowest() === null ? 0 : 1, inert: true }),
      slots, links, NAMES.map(cell), pulses, messages,
    ],
  };
});
