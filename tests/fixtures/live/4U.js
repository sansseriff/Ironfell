const SANS = 'Inter, "SF Pro Text", system-ui, sans-serif', MONO = '"SF Mono", "JetBrains Mono", ui-monospace, Menlo, monospace';
const trim = v => { const a = Math.abs(v), s = v.toFixed(a >= 100 ? 0 : a >= 10 ? 1 : 2); return s.includes('.') ? s.replace(/\.?0+$/, '') : s; };
const fix3 = v => { const a = Math.abs(v); return a >= 100 ? v.toFixed(0) : a >= 10 ? v.toFixed(1) : v.toFixed(2); };
const fmtHz = f => f >= 999.5 ? fix3(f / 1000) + ' kHz' : fix3(f) + ' Hz', fmtR = r => r >= 1e6 ? trim(r / 1e6) + ' MΩ' : r >= 1e3 ? trim(r / 1e3) + ' kΩ' : trim(r) + ' Ω';
const fmtC = c => { const n = c * 1e9; return n >= 1000 ? trim(n / 1000) + ' µF' : trim(n) + ' nF'; };
const error = (a, b) => { const x = (a / b - 1) * 100; return ((x >= 0 ? '+' : '') + x.toFixed(1) + ' %').replace(/^-/, '−'); };
function wrap(ui, text, width, fontSize) {
  const lines = [];
  let line = '';
  for (const w of text.split(' ')) { const next = line ? line + ' ' + w : w; if (line && ui.measure(next, { fontSize }).width > width) { lines.push(line); line = w; } else line = next; }
  return line ? [...lines, line] : lines;
}
const ROW = 25, NOTE = 12.5;

defineModel(({ d, L }, ui) => {
  const middle = { fontFamily: SANS, dominantBaseline: 'middle', inert: true }, bold = { fill: '@ink', fontWeight: 650, fontFamily: MONO };
  // The drawing has its own units, scaled to the card.
  const at = ui.derived(() => { const [x, y, , h] = L().cards.schematic, k = Math.min(1, (h - 60) / 250); return { ox: x + 20, oy: y + 44, k, small: Math.max(11.5, 12.5 * k), value: Math.max(12.5, 14 * k) }; });
  const X = x => at().ox + x * at().k, Y = y => at().oy + y * at().k;
  const label = (key, x, y, content, o) => ui.text({ key, x: () => X(x), y: () => Y(y), content, fontSize: () => at().small, fill: '@muted', textAnchor: 'middle', ...middle, ...o });
  const value = (key, x, y, content, o) => label(key, x, y, content, { fontSize: () => at().value, ...bold, ...o });
  const path = (key, points, o) => ui.polyline({ key, points: () => points.map(([x, y]) => [X(x), Y(y)]), fill: 'none', inert: true, ...o });
  const line = (key, x1, y1, x2, y2, o) => ui.line({ key, x1: () => X(x1), y1: () => Y(y1), x2: () => X(x2), y2: () => Y(y2), stroke: '@ink', strokeWidth: 2.2, inert: true, ...o });
  let n = 0;
  const wire = (...points) => path('w' + n++, points, { stroke: '@ink-2', strokeWidth: 1.6 }), dot = (x, y) => ui.circle({ key: 'd' + n++, cx: () => X(x), cy: () => Y(y), r: 3.2, fill: '@ink', inert: true });
  const resistor = (key, x1, x2, y) => path(key, [[x1, y], ...[1, 3, 5, 7, 9, 11].map(i => [x1 + (x2 - x1) / 12 * i, y + (i % 4 === 1 ? -7 : 7)]), [x2, y]], { stroke: '@ink', strokeWidth: 1.8 });
  const capacitor = (key, x, ya, yb) => [line(key + 'a', x - 14, ya, x + 14, ya), line(key + 'b', x - 14, yb, x + 14, yb)];
  const terminal = (key, x, y) => ui.circle({ key, cx: () => X(x), cy: () => Y(y), r: 5, fill: '@surface', stroke: '@ink', strokeWidth: 1.6, inert: true });
  const sign = { fontSize: () => at().small + 3, fill: '@ink' }, port = { fill: '@ink-2', fontWeight: 600 }, stepped = () => d().capStepped;

  // The parts' table, on the right.
  const left = () => X(600) + 44, right = () => L().cards.schematic[0] + L().cards.schematic[2] - 20, columns = [left, () => left() + 56, () => left() + 170, right];
  const cell = (key, i, y, content, o) => ui.text({ key, x: columns[i], y, content, fontSize: 13, textAnchor: i === 3 ? 'end' : 'start', ...middle, ...o });
  const top = () => at().oy + 8, rule = () => top() + ROW * 0.75, last = () => rule() + 6 * ROW;
  const separator = (key, y) => ui.line({ key, x1: left, y1: y, x2: right, y2: y, stroke: '@line', strokeWidth: 1, inert: true });
  const row = (j, part, built, ideal, err, color = '@ink') => {
    const y = () => rule() + (j + 1) * ROW + (j >= 4 ? 2 : 0) - ROW * 0.15;
    return [
      j === 4 ? separator('tsep', () => rule() + 4.5 * ROW) : null,
      cell('tp' + j, 0, y, part, { fontWeight: 600, fill: '@ink-2' }), cell('tb' + j, 1, y, built, { ...bold, fill: color }),
      cell('ti' + j, 2, y, ideal, { fill: '@muted', fontFamily: MONO }), cell('te' + j, 3, y, err, { fill: '@ink-2', fontFamily: MONO }),
    ];
  };
  const nearest = r => fmtR(Number(r.toPrecision(3)));
  const note = () => stepped() ? 'Unity gain with C1 = C2 caps Q at 0.5, so C1 steps up to ' + fmtC(d().C1) + ' (E6, ≥ 4Q²·C2). C2 stays 10 nF.' : 'Q = 0.5 is the unity-gain limit with C1 = C2 = 10 nF (R1 ≈ R2).';
  const lines = ui.derived(() => wrap(ui, note(), right() - left() - 18, NOTE)), ny = () => last() + 22;

  return { scene: [
    wire([27, 140], [60, 140]), resistor('R1', 60, 130, 140), wire([130, 140], [240, 140]), resistor('R2', 240, 310, 140), wire([310, 140], [380, 140]), dot(200, 140), dot(340, 140),
    wire([200, 140], [200, 92]), capacitor('C1', 200, 92, 84), wire([200, 84], [200, 34], [540, 34], [540, 118]),
    wire([340, 140], [340, 178]), capacitor('C2', 340, 178, 186), wire([340, 186], [340, 206]),
    [14, 9, 4].map((w, i) => line('gnd' + i, 340 - w, 206 + i * 5, 340 + w, 206 + i * 5, { stroke: '@ink-2', strokeWidth: 1.6 })),
    path('opamp', [[380, 70], [380, 166], [468, 118]], { closed: true, fill: '@surface', stroke: '@ink', strokeWidth: 1.8 }), label('minus', 392, 96, '−', sign), label('plus', 392, 140, '+', sign),
    wire([380, 96], [364, 96], [364, 58], [540, 58]), dot(540, 58), wire([468, 118], [572, 118]), dot(540, 118),
    terminal('tin', 22, 140), terminal('tout', 577, 118), label('vin', 22, 162, 'Vin', port), label('vout', 577, 140, 'Vout', port),
    label('R1n', 95, 98, 'R1'), value('R1v', 95, 117, () => fmtR(d().R1)), label('R2n', 275, 98, 'R2'), value('R2v', 275, 117, () => fmtR(d().R2)),
    label('C1n', 182, 74, 'C1', { textAnchor: 'end' }), value('C1v', 182, 93, () => fmtC(d().C1), { textAnchor: 'end', fill: () => stepped() ? '@warning' : '@ink' }),
    label('C2n', 358, 172, 'C2', { textAnchor: 'start' }), value('C2v', 358, 191, () => fmtC(d().C2), { textAnchor: 'start' }),
    ['Part', 'Built', 'Ideal', 'Error'].map((h, i) => cell('th' + i, i, top, h, { fontSize: 11.5, fontWeight: 600, fill: '@muted' })), separator('thr', rule),
    row(0, 'R1', () => fmtR(d().R1), () => nearest(d().R1i), () => error(d().R1, d().R1i)),
    row(1, 'R2', () => fmtR(d().R2), () => nearest(d().R2i), () => error(d().R2, d().R2i)),
    row(2, 'C1', () => fmtC(d().C1), () => 'm = ' + d().m.toFixed(1) + ' × C2', () => stepped() ? 'stepped' : 'fixed', () => stepped() ? '@warning' : '@ink'),
    row(3, 'C2', () => fmtC(d().C2), '10 nF', 'fixed'),
    row(4, 'f₀', () => fmtHz(d().f0b), () => fmtHz(d().fc), () => error(d().f0b, d().fc)),
    row(5, 'Q', () => d().Qb.toFixed(3), () => d().Q.toFixed(3), () => error(d().Qb, d().Q)),
    ui.rect({ key: 'note-bar', x: left, y: () => ny() - 2, width: 3, height: () => lines().length * (NOTE + 5), rx: 1.5, fill: '@warning', inert: true }),
    ui.each(lines, (_, i) => i, (line, key, i) => ui.text({ key: 'note' + key, x: () => left() + 12, y: () => ny() + i() * (NOTE + 5), content: line, fontSize: NOTE, fill: '@ink-2', fontFamily: SANS, dominantBaseline: 'hanging', inert: true })),
  ] };
});
