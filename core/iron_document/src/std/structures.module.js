// std:structures: data structures drawn from their data. Each gives shapes with keys, for a scene, or for `draw` of std:motion.
// An entry is { id, v } (or a plain value): its id is its shape's identity, so that a value is the same box wherever it goes.
// role(entry, i) says what part it has now: 'idle', 'compared', 'refused', 'settled', 'pivot', or any colour.

export const ROLES = { idle: '@ink-2', compared: '@series-1', refused: '@series-2', settled: '@series-3', pivot: '@series-4' };
const colour = (role) => ROLES[role] ?? role, id = (entry, i) => entry?.id ?? i, idle = () => 'idle';
/** Words, centred on a point. */
export const label = (ui, key, x, y, content, props = {}) => ui.text({ key, x, y, content: String(content), textAnchor: 'middle', dominantBaseline: 'middle', fill: '@surface', ...props });
/** A line of words that says what happens. */
export const note = (ui, content, [x, y] = [60, 350]) => ui.text({ key: 'note', x, y, content, fill: '@ink' });

/** Values in a row of memory. marks: pointers over it, { i: 3, j: 5 }. range: [from, to], the part worked on.
 *  Of several rows in a picture give each a `name`; a value that goes from one to another keeps its id. */
export const row = (ui, cells, { at: [x, y] = [60, 120], role = idle, marks = {}, range, name = '' } = {}) => {
  const X = (i) => x + i * 62;
  return [
    range?.[0] !== undefined && ui.rect({ key: name + 'range', x: X(range[0]) - 6, y: y - 6, width: (range[1] - range[0] + 1) * 62 + 2, height: 64, rx: 9, fill: '@grid' }),
    cells.map((c, i) => c !== undefined && c !== null && [
      ui.rect({ key: 'box' + id(c, i), x: X(i), y, pass: true, width: 52, height: 52, rx: 6, fill: colour(role(c, i)) }),
      label(ui, 'value' + id(c, i), X(i) + 26, y + 26, c.v ?? c, { pass: true }),
    ]),
    Object.entries(marks).map(([mark, i], m) => i !== undefined && label(ui, name + mark, X(i) + 18 + 16 * m, y - 18, mark + ' ▾', { fill: '@series-' + (m + 1) })),
  ];
};

/** Circles with a word in them, and one `below`, and lines between them.
 *  nodes: { id, at: [x, y], text, role?, below?, pass? }. edges: { id, from: [x, y], to: [x, y], text?, role? }. */
export const graph = (ui, nodes, edges = []) => [
  edges.map((e) => [
    ui.line({ key: 'edge' + e.id, x1: e.from[0], y1: e.from[1], x2: e.to[0], y2: e.to[1], stroke: colour(e.role ?? '@muted'), strokeWidth: e.role ? 5 : 2 }),
    e.text !== undefined && label(ui, 'weight' + e.id, (e.from[0] + e.to[0]) / 2, (e.from[1] + e.to[1]) / 2 - 9, e.text, { fill: '@muted' }),
  ]),
  nodes.map((n) => [
    ui.circle({ key: 'node' + n.id, cx: n.at[0], cy: n.at[1], r: 22, pass: n.pass, fill: colour(n.role ?? 'idle') }),
    label(ui, 'name' + n.id, ...n.at, n.text ?? n.id, { pass: n.pass }),
    n.below !== undefined && label(ui, 'below' + n.id, n.at[0], n.at[1] + 34, n.below, { fill: '@ink' }),
  ]),
];

/** A binary tree. root: { id, v, left?, right?, … } or null. `width` is that of its widest line. */
export const tree = (ui, root, { at: [x, y] = [60, 190], width = 500, drop = 58, role = idle } = {}) => {
  const nodes = [], edges = [];
  const walk = (n, depth, from, to, above) => {
    if (!n) return;
    const at = [(from + to) / 2, y + depth * drop];
    nodes.push({ id: n.id, at, text: n.v, pass: n.pass, role: role(n, depth) });
    if (above) edges.push({ id: n.place ?? n.id, from: above, to: at });
    walk(n.left, depth + 1, from, at[0], at); walk(n.right, depth + 1, at[0], to, at);
  };
  walk(root, 0, x, x + width);
  return graph(ui, nodes, edges);
};
/** The first `size` cells as the tree that a heap is: its places stand, and values change them. */
export const heap = (ui, cells, size, { role = idle, ...rest } = {}) => {
  const node = (i) => (i < size ? { id: id(cells[i], i), v: cells[i].v ?? cells[i], i, place: 'at' + i, pass: true, left: node(2 * i + 1), right: node(2 * i + 2) } : null);
  return tree(ui, node(0), { ...rest, role: (n) => role(cells[n.i], n.i) });
};

/** A stack or a queue, an entry a line, `up` or down from `at`. text(entry, i) is what stands on it. */
export const list = (ui, entries, { at: [x, y] = [740, 70], up = false, width = 150, text = String, role = () => '@muted' } = {}) => entries.map((e, i) => {
  const Y = y + (up ? -i : i) * 32, key = e?.id ?? e;
  return [ui.rect({ key: 'row' + key, x, y: Y, width, height: 27, rx: 5, fill: colour(role(e, i)) }), label(ui, 'entry' + key, x + width / 2, Y + 14, text(e, i))];
});
