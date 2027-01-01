// places of iron: where the things of the canvas stand. The page draws them, and each is a shape of the document too, so that a text can point at it.
export const W = 164, H = 56;
// The things: [x, y, w, h], drawn from the outside in.
export const BOX = {
  StoreCore: [40, 70, 2460, 900], Document: [70, 140, 330, 330], History: [70, 500, 330, 130], Reactive: [430, 140, 1660, 600], Programs: [430, 770, 1660, 170],
  LiveModels: [430, 1110, 1660, 450], HeldA: [460, 1190, 640, 340], HeldB: [1290, 1190, 470, 340], Canvas: [2120, 140, 350, 470],
};
// The cells of `reactive`: [middle x, middle y, name, formula, made by a program].
export const CELL = {
  'pitch.let.value': [545, 330, 'pitch'], 'gap.let.value': [545, 440, 'gap'],
  'ruler.size.w': [800, 240, 'ruler.size.w', '40 * pitch'], 'A.query.input': [800, 385, 'A.query.input', 'record(pitch, gap)'],
  'A.query.value': [1060, 385, 'A.query.value', '', 1], 'bar.size.w': [1060, 520, 'bar.size.w', '', 1],
  'B.query.input': [1330, 385, 'B.query.input', 'record(u: A.v)'], 'B.query.value': [1590, 385, 'B.query.value', '', 1], 'label.text.content': [1590, 520, 'label.text.content', '', 1],
  'total.let.value': [1800, 280, 'total', '2 * B.w'], 'dot.transform2d.x': [1990, 385, 'dot.x', 'total'],
};
// Those of the two programs: [x, y, name, what it is, width].
export const SIGNAL = {
  'A.pitch': [545, 1290, 'pitch', 'signal'], 'A.gap': [685, 1290, 'gap', 'signal'], 'A.clicks': [825, 1290, 'clicks', 'signal'], 'A.v': [685, 1395, 'v', 'computed'], 'A.width': [685, 1478, 'bar.width', 'computed'],
  'A.bar': [900, 1456, 'bar', 'effect'], 'A.bar2': [900, 1500, 'bar', 'effect'], 'A.out.v': [900, 1395, 'outputs.v', 'computed'],
  'B.u': [1375, 1395, 'u', 'signal'], 'B.w': [1560, 1395, 'w', 'computed'], 'B.out.w': [1560, 1290, 'outputs.w', 'computed'], 'B.label': [1560, 1486, 'label', 'effect'],
};
export const SIZE = { signal: [124, 52], computed: [130, 52], effect: [72, 36] };
export const size = (id) => CELL[id] ? [W, H] : SIGNAL[id] ? SIZE[SIGNAL[id][3]] : null;
export const mid = (id) => (CELL[id] ?? SIGNAL[id]);
/** Every thing by its name: [x, y, width, height]. */
export const places = { ...Object.fromEntries(Object.entries(BOX)), ...Object.fromEntries([...Object.keys(CELL), ...Object.keys(SIGNAL)].map((id) => { const [x, y] = mid(id), [w, h] = size(id); return [id, [x - w / 2, y - h / 2, w, h]]; })), given: [1110, 1376, 170, 38] };
