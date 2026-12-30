// rooms of iron: where the things of the second region stand, the inside of `reactive`. Columns are heights: a cell stands over the bucket it goes into.
export const W = 196, H = 62;
export const ROOM = { graph: [40, 1700, 2460, 1330], another: [452, 2235, 710, 130], buckets: [440, 2430, 1660, 190], cells: [70, 2700, 2400, 300] };
/** Over a height: the middle of its column. */
export const column = (h) => 560 + 490 * h;
// A param has no formula, so nothing ever runs it: it stands before the columns. The others: how far down.
export const ROW = { a: 1960, b: 2130, big: 1880, colour: 1880, twice: 1990, both: 2060, sum: 2130, far: 2305, further: 2305 };
export const PARAM = 200;
export const bucket = (h) => [column(h) - 110, 2455, 220, 140];
export const slot = (i) => [90 + 264 * i, 2745, 250, 235];
/** The order of the cells in the list, and each one's number there. */
export const numbers = { sum: 0, a: 1, b: 2, twice: 3, both: 4, big: 5, colour: 6, far: 7, further: 8 };
const START = { sum: 0, twice: 0, both: 1, big: 0, colour: 1, far: 0, further: 1 };
const cells = Object.fromEntries(Object.entries(ROW).map(([k, y]) => { const x = k in START ? column(START[k]) : PARAM; return [`graph.${k}`, [x - W / 2, y - H / 2, W, H]]; }));
/** Every thing by its name: [x, y, width, height]. A text that moves cells up points at `graph.up`, where they are then. */
export const rooms = { 'inside.graph': ROOM.graph, 'graph.buckets': ROOM.buckets, 'graph.cells': ROOM.cells, 'graph.another': ROOM.another, 'graph.up': [column(1) - W / 2, 1850, column(3) - column(1) + W, 320], ...cells, ...Object.fromEntries(Object.entries(numbers).map(([k, i]) => [`slot.${k}`, slot(i)])) };
