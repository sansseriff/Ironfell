const SANS = 'Inter, "SF Pro Text", system-ui, sans-serif';
const fix3 = v => { const a = Math.abs(v); return a >= 100 ? v.toFixed(0) : a >= 10 ? v.toFixed(1) : v.toFixed(2); };
const fmtHz = f => f >= 999.5 ? fix3(f / 1000) + ' kHz' : fix3(f) + ' Hz';
const SNAPF = [100, 150, 200, 300, 500, 1000, 1500, 2000, 3000, 5000, 10000, 15000, 20000], SNAPQ = [0.5, 0.577, 0.707, 1, 1.5, 2];

defineModel(({ fc, Q, L }, ui) => {
  const active = ui.state(null);                              // which of the two is held
  const xOf = f => L().mag[0] + (Math.log10(f) - 1) / 4 * L().mag[2];
  const pull = {
    fc(delta, shift) {
      let f = Math.min(20000, Math.max(100, Math.pow(10, Math.log10(fc()) + delta[0] * (shift ? 0.25 : 1) / L().mag[2] * 4)));
      for (const c of SNAPF) if (Math.abs(xOf(c) - xOf(f)) < 5) f = c;
      return Number(f.toPrecision(3));
    },
    Q(delta, shift) {
      let q = Math.min(2, Math.max(0.5, Q() + (delta[0] - delta[1]) * (shift ? 0.001 : 0.004)));
      for (const c of SNAPQ) if (Math.abs(c - q) < (shift ? 0.002 : 0.012)) q = c;
      return Math.round(q * 1000) / 1000;
    },
  };
  const action = { action: 'drag' }, middle = { textAnchor: 'middle', dominantBaseline: 'middle', inert: true };
  // A pill with a value between two chevrons, brighter and in a halo while it is held.
  const pill = (key, on, x, cy, w, h, inset, content, size, chevron, tip) => {
    const color = () => on() ? '@surface' : '@accent', y = () => cy() - h() / 2;
    const mark = (k, at, c) => ui.text({ key: key + k, x: at, y: cy, content: c, fontSize: chevron, fontWeight: 700, fill: color, ...middle });
    return [
      ui.when(on, () => ui.rect({ key: key + '-halo', x: () => x() - 4, y: () => y() - 4, width: () => w() + 8, height: () => h() + 8, rx: () => (h() + 8) / 2, fill: '@accent', opacity: 0.2, inert: true })),
      tip,
      ui.rect({ key: key + (key === 'q' ? '-chip' : '-pill'), x, y, width: w, height: h, rx: () => h() / 2, fill: () => on() ? '@accent' : '@accent-soft', stroke: '@accent', strokeWidth: 1.25, drag: action }),
      mark('-l', () => x() + inset, '‹'), mark('-r', () => x() + w() - inset, '›'),
      ui.text({ key: key + '-t', x: () => x() + w() / 2, y: cy, content, fontSize: size, fontWeight: 650, fill: color, fontFamily: SANS, ...middle }),
    ];
  };
  // f0: a line across both plots under its pill, which stays inside them.
  const on = () => active() === 'fc', x = ui.derived(() => xOf(fc())), top = () => L().mag[1], bottom = () => L().phase[1] + L().phase[3], cy = () => top() - 22;
  const label = () => 'f₀  ' + fmtHz(fc()), w = ui.derived(() => ui.measure(label(), { fontSize: 13, fontWeight: 650 }).width + 46);
  const x0 = () => Math.max(L().mag[0] - 20, Math.min(L().mag[0] + L().mag[2] + 20 - w(), x() - w() / 2));
  const chip = () => L().qChip, value = () => Q().toFixed(3), qw = ui.derived(() => ui.measure(value(), { fontSize: chip().fs, fontWeight: 650 }).width + 64);
  return {
    outputs: { fc, Q, active },
    actions: {
      drag({ key, delta, shift, phase }) {
        const which = key.startsWith('fc') ? 'fc' : 'Q';
        active.set(phase === 'move' ? (which === 'fc' ? 'fc' : 'q') : null);
        if (phase !== 'cancel') return { set: { [which]: pull[which](delta, shift) } };
      },
    },
    scene: [
      ui.rect({ key: 'fc-band', x: () => x() - 7, y: top, width: 14, height: () => bottom() - top(), fill: '@accent', opacity: () => on() ? 0.14 : 0.06, inert: true }),
      ui.line({ key: 'fc-line', x1: x, y1: () => top() - 6, x2: x, y2: bottom, stroke: '@accent', strokeWidth: () => on() ? 2 : 1.5, inert: true }),
      ui.rect({ key: 'fc-hit', x: () => x() - 9, y: top, width: 18, height: () => bottom() - top(), fill: '@accent', opacity: 0.001, drag: action }),
      pill('fc', on, x0, cy, w, () => 26, 12, label, 13, 16,
        ui.polyline({ key: 'fc-tip', points: () => [[x() - 5, cy() + 12], [x() + 5, cy() + 12], [x(), cy() + 18]], closed: true, fill: '@accent', inert: true })),
      pill('q', () => active() === 'q', () => chip().x, () => chip().cy, qw, () => chip().fs + 16, 18, value, () => chip().fs, () => chip().fs * 0.7, null),
    ],
  };
});
