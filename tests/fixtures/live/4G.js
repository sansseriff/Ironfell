const SANS = 'Inter, "SF Pro Text", system-ui, sans-serif';
const fix3 = v => { const a = Math.abs(v); return a >= 100 ? v.toFixed(0) : a >= 10 ? v.toFixed(1) : v.toFixed(2); };
const fmtHz = f => f >= 999.5 ? fix3(f / 1000) + ' kHz' : fix3(f) + ' Hz', fmtT = t => t < 1e-3 ? fix3(t * 1e6) + ' µs' : fix3(t * 1e3) + ' ms';
const minus = s => s.replace(/^-/, '−'), error = (a, b) => { const x = (a / b - 1) * 100; return minus((x >= 0 ? '+' : '') + x.toFixed(1) + ' %'); };
const near = (q, at) => Math.abs(q - at) < 0.004;
const nameOf = q => near(q, 0.5) ? 'critically damped' : near(q, 0.577) ? 'Bessel · flattest delay' : near(q, 0.707) ? 'Butterworth · flattest gain' : q < 0.707 ? 'soft knee, no peaking' : 'peaking, Chebyshev-like';

defineModel(({ d, L }, ui) => {
  const xr = () => d().f3 / d().f0b, ph3 = () => -Math.atan2(xr() / d().Qb, 1 - xr() * xr()) * 180 / Math.PI, loud = () => d().peakDb > 3, rings = () => d().overshoot > 20;
  const tile = (i, label, value, sub, sub2, warn = () => false) => {
    const text = (key, dy, size, content, o) => ui.text({ key: key + i, x: () => L().tiles[i][0] + 14, y: () => L().tiles[i][1] + L().style[dy], content, fontSize: size, fontFamily: SANS, dominantBaseline: 'middle', inert: true, ...o });
    const small = () => L().style.sfs;
    return [
      text('lab', 'labY', () => L().style.lfs, label, { fontWeight: 600, fill: '@muted' }),
      value && text('val', 'valY', () => L().style.vfs, value, { fontWeight: 650, fill: () => warn() ? '@warning' : '@ink' }),
      text('sub', 'subY', small, sub, { fill: () => warn() ? '@warning' : '@ink-2' }),
      text('sub2', 'sub2Y', () => small() - 0.5, sub2, { fill: '@muted' }),
    ];
  };
  return { scene: [
    tile(0, 'Cutoff f₀', () => fmtHz(d().fc), () => 'E24 build ' + fmtHz(d().f0b) + ' (' + error(d().f0b, d().fc) + ')', 'drag the f₀ handle on the plot'),
    tile(1, 'Q', null, () => nameOf(d().Q), () => 'E24 build Q = ' + d().Qb.toFixed(3) + ' (' + error(d().Qb, d().Q) + ')'),
    tile(2, '−3 dB point', () => fmtHz(d().f3), () => 'f₋₃ / f₀ = ' + xr().toFixed(3), () => 'phase there ' + minus(ph3().toFixed(1)) + '°'),
    tile(3, 'Peaking', () => minus((d().peakDb > 0.005 ? '+' : '') + d().peakDb.toFixed(2) + ' dB'), () => d().peakF ? 'at ' + fmtHz(d().peakF) : 'none: Q ≤ 0.707', () => loud() ? 'above 3 dB: expect ringing' : 'passband flat within 3 dB', loud),
    tile(4, 'Group delay @ 100 Hz', () => fmtT(d().gd100), () => 'DC ' + fmtT(d().gd0), 'τ = −dφ/dω of the E24 build'),
    tile(5, 'Step overshoot', () => d().overshoot.toFixed(1) + ' %', () => 'settles ±2 % in ' + fmtT(d().settle), 'unit step, see plot', rings),
  ] };
});
