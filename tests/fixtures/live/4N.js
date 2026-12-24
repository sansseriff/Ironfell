const SANS = 'Inter, "SF Pro Text", system-ui, sans-serif';
const trim = v => { const a = Math.abs(v), s = v.toFixed(a >= 100 ? 0 : a >= 10 ? 1 : 2); return s.includes('.') ? s.replace(/\.?0+$/, '') : s; };
const nice = x => { const e = Math.pow(10, Math.floor(Math.log10(x))), f = x / e; return (f < 1.5 ? 1 : f < 3 ? 2 : f < 7 ? 5 : 10) * e; };

defineModel(({ d, L }, ui) => {
  const text = (key, x, y, content, o) => ui.text({ key, x, y, content, fontSize: 12, fill: '@muted', fontFamily: SANS, dominantBaseline: 'middle', inert: true, ...o });
  const step = ui.derived(() => d().step), tmax = () => step().tmax, short = () => tmax() < 1e-3, k = () => short() ? 1e6 : 1e3, box = () => L().cards.step;
  const plot = ui.plot({ key: 'step', box: () => { const [x, y, w, h] = box(); return [x + 52, y + 58, w - 76, h - 96]; }, baseline: false,
    x: { domain: () => [0, tmax()], step: () => nice(tmax() * k() / 4) / k(), format: t => trim(t * k()), grid: '@rule', edge: true, offset: 16, fontSize: 11.5 },
    y: { domain: [0, 1.5], step: 0.5, grid: '@rule', zero: '@rule-strong', offset: 10, fontSize: 11.5 } });
  const time = i => tmax() * i / (step().y.length - 1), xp = () => plot.X(time(step().imax)), yp = () => plot.Y(step().y[step().imax]), high = () => d().overshoot > 20;
  return { scene: [
    text('cap', () => box()[0] + box()[2] - 20, () => box()[1] + 28, () => 'unit step · time in ' + (short() ? 'µs' : 'ms'), { textAnchor: 'end' }),
    plot.grid, plot.reference('final', 'y', 1, { stroke: '@ink-2', strokeWidth: 1, inert: true }), plot.curve('curve', () => step().y.map((_, i) => time(i)), () => step().y, { stroke: '@series-step' }),
    ui.when(() => d().overshoot > 0.3, () => [
      ui.circle({ key: 'pk', cx: xp, cy: yp, r: 4, fill: '@surface', stroke: () => high() ? '@warning' : '@series-step', strokeWidth: 2, inert: true }),
      text('pk-l', xp, () => yp() - 14, () => '+' + d().overshoot.toFixed(1) + ' %', { fontWeight: 650, fill: () => high() ? '@warning' : '@ink-2', textAnchor: 'middle' }),
    ]),
  ] };
});
