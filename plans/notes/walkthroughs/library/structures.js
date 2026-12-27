// Data structures as they are drawn. Each takes the data and how to colour an entry by its part in the step, and gives shapes with keys.
const ROLE = { idle: '@ink-2', compared: '@series-1', refused: '@series-2', settled: '@series-3', pivot: '@series-4' };
const label = (ui, key, x, y, content, fill = '@surface', o = {}) => ui.text({ key, x, y, content: String(content), textAnchor: 'middle', dominantBaseline: 'middle', fill, ...o });
const box = (ui, id, x, y, text, role) => [ui.rect({ key: 'box' + id, x, y, pass: true, width: 52, height: 52, rx: 6, fill: ROLE[role] ?? role }), label(ui, 'value' + id, x + 26, y + 26, text, '@surface', { pass: true })];
/** Values in a row of memory, with pointers over it and the part being worked on behind it. */
const row = (ui, cells, { at: [x, y] = [60, 120], role = () => 'idle', marks = {}, range } = {}) => { const X = (i) => x + i * 62; return [
  range?.[0] !== undefined && ui.rect({ key: 'range', x: X(range[0]) - 6, y: y - 6, width: (range[1] - range[0] + 1) * 62 + 2, height: 64, rx: 9, fill: '@grid' }),
  cells.map((c, i) => box(ui, c.id ?? i, X(i), y, c.v ?? c, role(c, i))),
  Object.entries(marks).map(([name, i], m) => i !== undefined && label(ui, name, X(i) + 18 + 16 * m, y - 18, name + ' ▾', '@series-' + (m + 1))),
]; };
/** The first `size` of the same cells as the tree that a heap is. */
const heap = (ui, cells, size, { at: [x, y] = [60, 190], width = 500, role = () => 'idle' } = {}) => { const T = (i) => { const d = Math.floor(Math.log2(i + 1)); return [x + width * (i + 1.5 - 2 ** d) / 2 ** d, y + d * 58]; }; return tree(ui, cells.slice(0, size).map((c, i) => ({ id: c.id, text: c.v, at: T(i), role: role(c, i) })), Array.from({ length: Math.max(0, size - 1) }, (_, i) => ({ id: i + 1, from: T((i) >> 1), to: T(i + 1) }))); };
/** Circles with a word in them (and one below), and lines between. */
const tree = (ui, nodes, edges) => [
  edges.map((e) => [ui.line({ key: 'edge' + e.id, x1: e.from[0], y1: e.from[1], x2: e.to[0], y2: e.to[1], stroke: ROLE[e.role] ?? '@muted', strokeWidth: e.role ? 5 : 2 }), e.text !== undefined && label(ui, 'weight' + e.id, (e.from[0] + e.to[0]) / 2, (e.from[1] + e.to[1]) / 2 - 9, e.text, '@muted')]),
  nodes.map((n) => [ui.circle({ key: 'node' + n.id, cx: n.at[0], cy: n.at[1], r: 22, fill: ROLE[n.role] }), label(ui, 'name' + n.id, ...n.at, n.text), n.below !== undefined && label(ui, 'below' + n.id, n.at[0], n.at[1] + 34, n.below, '@ink')]),
];
/** A stack or a queue: an entry a line, each with its `id`. */
const list = (ui, entries, { at: [x, y] = [740, 70], up = false, text = String, role = () => '@muted' } = {}) => entries.map((e, i) => { const Y = y + (up ? -i : i) * 32, id = e.id ?? e; return [ui.rect({ key: 'row' + id, x, y: Y, width: 150, height: 27, rx: 5, fill: ROLE[role(e, i)] ?? role(e, i) }), label(ui, 'entry' + id, x + 75, Y + 14, text(e, i))]; });
const note = (ui, content, [x, y] = [60, 350]) => ui.text({ key: 'note', x, y, content, fill: '@ink' });
