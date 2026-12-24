defineModel(({ beam }, ui) => {                               // dragging the arrow moves a
  const W = () => ui.size().width || 584, H = () => ui.size().height || 676, L = () => beam().L, P = () => beam().P, a = () => beam().a, M0 = () => P() * a();
  const x0 = 64, x1 = () => W() - 22, perM = () => (x1() - x0) / L(), xa = ui.derived(() => x0 + a() * perM());
  const T = (key, x, y, content, o) => ui.text({ key, x, y, content, fontSize: 12, fill: '@muted', ...o });
  const heading = { fontSize: 15, fontWeight: 650, fill: '@ink', dominantBaseline: 'hanging' }, right = { textAnchor: 'end', dominantBaseline: 'hanging' }, bold = { fontSize: 12, fontWeight: 650 };
  const drag = { axis: 'x', drives: ui.input('a'), value: a, scale: () => 1 / perM(), min: 0.2, max: 2.0, snap: [0.5, 1, 1.5, 2] };

  // The beam and its load.
  const yb = 148, yd = yb + 26, tip = yb - 8, ytop = () => tip - 30 - 4 * P(), hy = () => ytop() - 14;
  const span = () => 'a = ' + a().toFixed(2) + ' m', fits = ui.derived(() => xa() - x0 > ui.measure(span(), { fontSize: 12 }).width + 16);
  const load = () => 'P = ' + P().toFixed(1) + ' kN', room = ui.derived(() => xa() + 34 + ui.measure(load(), { fontSize: 13, fontWeight: 650 }).width < W());
  const head = way => () => `M ${xa() + way * 7} ${hy() - 6} L ${xa() + way * 15} ${hy()} L ${xa() + way * 7} ${hy() + 6} Z`;

  // Shear over bending, on one axis along the beam.
  const top1 = 216, titleH = 30, gap = 26, ph = () => (H() - top1 - 2 * titleH - gap - 36) / 2, p1 = top1 + titleH, p2 = () => p1 + ph() + gap + titleH;
  const distance = { domain: () => [0, L()], step: 0.5, offset: 14 }, width = () => x1() - x0;
  const shear = ui.plot({ key: 'shear', box: () => [x0, p1, width(), ph()], x: { ...distance, labels: false }, y: { domain: [0, 10], step: 5, offset: 10 }, baseline: false });
  const bend = ui.plot({ key: 'bend', box: () => [x0, p2(), width(), ph()], x: { ...distance, label: 'distance from wall  x (m)' }, y: { domain: [-20, 0], step: 10, offset: 10 }, baseline: false });
  const V = () => 'V = +' + P().toFixed(1) + ' kN', inside = () => P() > 8, Mt = () => 'M = −' + M0().toFixed(2) + ' kN·m at x = 0';
  const guide = (i, y1, y2) => ui.line({ key: 'guide' + i, x1: xa, y1, x2: xa, y2, stroke: '@accent', strokeWidth: 1, strokeDasharray: '4 4', opacity: i ? 0.55 : 0.35, inert: true });

  return { scene: [
    T('t-load', 0, 0, 'Loading', heading),
    T('t-load-h', W, 2, 'drag the arrow along the beam', right),
    T('reac', 0, 24, () => 'Wall reactions:  R = ' + P().toFixed(1) + ' kN ↑    M₀ = ' + M0().toFixed(2) + ' kN·m', { dominantBaseline: 'hanging' }),
    ui.rect({ key: 'wall', x: x0 - 18, y: yb - 40, width: 18, height: 80, fill: '@grid', stroke: '@axis' }),
    [0, 1, 2, 3, 4].map(i => ui.line({ key: 'hatch' + i, x1: x0 - 18, y1: yb - 14 + i * 14, x2: x0 - 4, y2: yb - 28 + i * 14, stroke: '@axis' })),
    ui.rect({ key: 'beam', x: x0, y: yb - 7, width, height: 14, rx: 2, fill: '@steel' }),
    ui.line({ key: 'd-l', x1: x0, y1: yd, x2: xa, y2: yd, stroke: '@ink-2' }),
    ui.line({ key: 'd-t0', x1: x0, y1: yd - 5, x2: x0, y2: yd + 5, stroke: '@ink-2' }),
    ui.line({ key: 'd-t1', x1: xa, y1: yd - 5, x2: xa, y2: yd + 5, stroke: '@ink-2' }),
    T('d-txt', () => fits() ? (x0 + xa()) / 2 : xa() + 8, () => fits() ? yd - 5 : yd, span, { fill: '@ink-2', textAnchor: () => fits() ? 'middle' : 'start', dominantBaseline: () => fits() ? 'text-after-edge' : 'middle' }),
    ui.line({ key: 'ar-shaft', x1: xa, y1: ytop, x2: xa, y2: tip - 10, stroke: '@accent', strokeWidth: 3 }),
    ui.path({ key: 'ar-head', d: () => `M ${xa() - 8} ${tip - 12} L ${xa() + 8} ${tip - 12} L ${xa()} ${tip} Z`, fill: '@accent', drag }),
    ui.rect({ key: 'h-pill', x: () => xa() - 26, y: () => hy() - 14, width: 52, height: 28, rx: 14, fill: '@accent-soft', stroke: '@accent', strokeWidth: 1.5, drag }),
    ui.path({ key: 'h-l', d: head(-1), fill: '@accent', inert: true }), ui.path({ key: 'h-r', d: head(1), fill: '@accent', inert: true }),
    T('ar-lab', () => xa() + (room() ? 34 : -34), hy, load, { fontSize: 13, fontWeight: 650, fill: '@accent', textAnchor: () => room() ? 'start' : 'end', dominantBaseline: 'middle' }),

    T('t-v', 0, top1, 'Shear force  V', heading), T('t-vu', W, top1 + 2, 'kN  ·  constant from wall to load', right),
    shear.grid, shear.band('v-area', () => [0, a()], 0, () => [P(), P()], '@shear', 0.16), shear.curve('v-line', () => [0, 0, a(), a(), L()], () => [0, P(), P(), 0, 0], { stroke: '@shear' }),
    T('v-val', () => Math.max((x0 + xa()) / 2, x0 + ui.measure(V(), bold).width / 2 + 6), () => shear.Y(P()) + (inside() ? 8 : -6), V, { textAnchor: 'middle', dominantBaseline: () => inside() ? 'hanging' : 'alphabetic', fill: '@shear', fontWeight: 650 }),

    T('t-m', 0, () => p2() - titleH, 'Bending moment  M', heading), T('t-mu', W, () => p2() - titleH + 2, 'kN·m  ·  hogging (negative), peak at the wall', right),
    bend.grid, bend.band('m-area', () => [0, a()], 0, () => [-M0(), 0], '@moment', 0.16), bend.curve('m-line', () => [0, 0, a(), L()], () => [0, -M0(), 0, 0], { stroke: '@moment' }),
    T('m-val', () => Math.min(a() < 0.8 ? xa() + 10 : (x0 + xa()) / 2 + 8, W() - ui.measure(Mt(), bold).width), () => (bend.Y(0) + bend.Y(-M0())) / 2 + 6, Mt, { fill: '@moment', fontWeight: 650, dominantBaseline: 'hanging' }),
    guide(0, yd + 6, top1 - 8), guide(1, p1, () => p1 + ph()), guide(2, p2, () => p2() + ph()),
  ] };
});
