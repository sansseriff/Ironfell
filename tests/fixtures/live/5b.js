
var TARIFF_IN = 0.30, TARIFF_OUT = 0.08;
function simulate(peak, cap) {
  var N = 96, dt = 0.25, eff = 0.95, pmax = 5, reserve = 0.10;
  function g(t, mu, sd) { return Math.exp(-0.5 * Math.pow((t - mu) / sd, 2)); }
  var solar = [], load = [];
  for (var i = 0; i < N; i++) {
    var t = (i + 0.5) * dt, s = 0;
    if (t > 6 && t < 20) s = peak * Math.pow(Math.sin(Math.PI * (t - 6) / 14), 1.5) * (1 - 0.18 * g(t, 15.6, 0.4));
    solar.push(s);
    load.push(0.32 + 1.5 * g(t, 7.4, 0.7) + 0.45 * g(t, 12.6, 1.2) + 2.4 * g(t, 19.0, 1.1) + 0.9 * g(t, 18.2, 0.35) + 0.5 * g(t, 21.6, 0.9));
  }
  var E = cap * 0.3, out;
  for (var pass = 0; pass < 2; pass++) {
    out = { soc0: E / cap, solarHome: [], charge: [], discharge: [], imp: [], exp: [], soc: [] };
    for (var j = 0; j < N; j++) {
      var net = solar[j] - load[j], ch = 0, dis = 0, im = 0, ex = 0;
      if (net >= 0) { ch = Math.max(0, Math.min(net, pmax, (cap - E) / (dt * eff))); E += ch * dt * eff; ex = net - ch; }
      else { var need = -net; dis = Math.max(0, Math.min(need, pmax, (E - cap * reserve) / dt)); E -= dis * dt; im = need - dis; }
      out.solarHome.push(Math.min(solar[j], load[j])); out.charge.push(ch); out.discharge.push(dis);
      out.imp.push(im); out.exp.push(ex); out.soc.push(E / cap);
    }
  }
  var sum = function (a) { var s = 0; for (var k = 0; k < a.length; k++) s += a[k] * dt; return s; };
  var solarKwh = sum(solar), loadKwh = sum(load), impKwh = sum(out.imp), expKwh = sum(out.exp);
  var fullAt = null, emptyAt = null;
  for (var m = 0; m < N; m++) {
    var prev = m === 0 ? out.soc0 : out.soc[m - 1];
    if (fullAt === null && out.soc[m] >= 0.999 && prev < 0.999) fullAt = (m + 1) * dt;
    if (emptyAt === null && m > 48 && out.soc[m] <= reserve + 0.001 && prev > reserve + 0.001) emptyAt = (m + 1) * dt;
  }
  out.solar = solar; out.load = load; out.peak = peak; out.cap = cap; out.reserve = reserve;
  out.totals = { solarKwh: solarKwh, loadKwh: loadKwh, impKwh: impKwh, expKwh: expKwh,
    selfUseKwh: solarKwh - expKwh, selfPct: solarKwh > 0 ? 100 * (solarKwh - expKwh) / solarKwh : 0,
    cost: impKwh * TARIFF_IN - expKwh * TARIFF_OUT, gridOnly: loadKwh * TARIFF_IN,
    socEnd: out.soc[N - 1], fullAt: fullAt, emptyAt: emptyAt };
  return out;
}

function clamp(v, a, b) { return Math.max(a, Math.min(b, v)); }
function money(v) { return (v < -0.004 ? '\u2212' : '') + '$' + Math.abs(v).toFixed(2); }
function hhmm(t) { var m = Math.round(t * 60), h = Math.floor(m / 60) % 24, mm = m % 60; return (h < 10 ? '0' : '') + h + ':' + (mm < 10 ? '0' : '') + mm; }

function floorFor(sim) {
  if (!sim || !sim.imp) return -8;
  var m = 0; for (var i = 0; i < sim.imp.length; i++) m = Math.max(m, sim.imp[i], sim.exp[i]);
  return -Math.max(4, 2 * Math.ceil((m + 0.4) / 2));
}
function geom(bot) {
  var M = 32, g = { W: 1600, M: M };
  var cx = 1600 - M - 360;
  g.chart = { x: M, y: 104, w: cx - 24 - M, h: 824 };
  g.cards = [0, 1, 2, 3].map(function (i) { return { x: cx, y: 104 + i * 142, w: 360, h: 128 }; });
  g.legend = { x: cx, y: 104 + 4 * 142, w: 360, h: 928 - (104 + 4 * 142) };
  var c = g.chart;
  g.plot = { x0: c.x + 60, x1: c.x + c.w - 64, y0: c.y + 124, y1: c.y + c.h - 44 };
  g.kwTop = 9; g.kwBot = bot === undefined ? -8 : bot;
  return g;
}
function yOf(g, kw) { var p = g.plot; return p.y0 + (g.kwTop - kw) / (g.kwTop - g.kwBot) * (p.y1 - p.y0); }
function kwOf(g, y) { var p = g.plot; return g.kwTop - (y - p.y0) / (p.y1 - p.y0) * (g.kwTop - g.kwBot); }
function xOf(g, t) { var p = g.plot; return p.x0 + t / 24 * (p.x1 - p.x0); }
function socY(g, s) { return yOf(g, s * g.kwTop); }
function scrubPos(g) {
  var c = g.chart, right = c.x + c.w - 24;
  var capW = 156, peakW = 136;
  return { cap: { x: right - capW, y: c.y + 42, w: capW, h: 38 }, peak: { x: right - capW - 20 - peakW, y: c.y + 42, w: peakW, h: 38 } };
}

const EVENT = { full: ['Full ', '@soc'], empty: ['Reserve ', '@warn'] };
defineModel(({ sim, peak: peakIn, cap: capIn }, ui) => {
  const drag = ui.state(null);                                        // { key, base, field, value } while one is on
  const field = (name, input) => () => drag()?.field === name ? drag().value : input();
  const peak = field('peak', peakIn), cap = field('cap', capIn);
  const S = ui.derived(() => sim()?.totals && peak() === peakIn() && cap() === capIn() ? sim() : simulate(peak(), cap()));
  const T = () => S().totals;
  const g = ui.derived(() => geom(floorFor(sim())));                  // only the axis's floor moves
  const { chart: c, cards, legend: L, plot: p, M } = geom();          // the rest of the page stands still
  const measure = (content, fontSize, fontWeight) => ui.measure(content, { fontSize, fontWeight }).width;
  const text = (key, x, y, content, o) => ui.text({ key, x, y, content, fontSize: 13, dominantBaseline: 'hanging', ...o });
  const middle = { dominantBaseline: 'middle' }, inert = { inert: true };

  const share = (a, b) => b > 0 ? a / b : 0, percent = v => Math.round(100 * v) + '%';
  const summary = [
    { key: 'self', label: 'Self-consumption', color: '@solar', value: () => Math.round(T().selfPct) + '', unit: () => '%', frac: () => T().selfPct / 100,
      sub: () => T().selfUseKwh.toFixed(1) + ' of ' + T().solarKwh.toFixed(1) + ' kWh solar used at home', short: () => T().selfUseKwh.toFixed(1) + ' of ' + T().solarKwh.toFixed(1) + ' kWh used' },
    { key: 'imp', label: 'Grid import', color: '@import', value: () => T().impKwh.toFixed(1), unit: () => 'kWh', frac: () => T().impKwh / T().loadKwh,
      sub: () => percent(T().impKwh / T().loadKwh) + ' of ' + T().loadKwh.toFixed(1) + ' kWh household load', short: () => percent(T().impKwh / T().loadKwh) + ' of ' + T().loadKwh.toFixed(1) + ' kWh load' },
    { key: 'exp', label: 'Grid export', color: '@export', value: () => T().expKwh.toFixed(1), unit: () => 'kWh', frac: () => share(T().expKwh, T().solarKwh),
      sub: () => percent(share(T().expKwh, T().solarKwh)) + ' of solar \u00b7 earns ' + money(T().expKwh * TARIFF_OUT), short: () => 'earns ' + money(T().expKwh * TARIFF_OUT) },
    { key: 'cost', label: 'Net cost \u00b7 0.30 in / 0.08 out', labelShort: 'Net cost', color: '@warn', value: () => money(T().cost), unit: () => T().cost < -0.004 ? 'credit / day' : 'per day', frac: () => clamp(T().cost / T().gridOnly, 0, 1),
      sub: () => 'grid-only ' + money(T().gridOnly) + ' \u00b7 saves ' + money(T().gridOnly - T().cost), short: () => 'saves ' + money(T().gridOnly - T().cost) + ' / day' },
  ];
  const card = (o, i) => {
    const r = cards[i], k = 'card-' + o.key, inner = r.w - 40, by = r.y + 90, vy = r.y + 44;
    const label = o.labelShort && measure(o.label, 13, 500) > inner - 14 ? o.labelShort : o.label;
    const end = ui.derived(() => 20 + measure(o.value(), 34, 650) + 6); // where the value ends and its unit starts
    const unit = () => end() + measure(o.unit(), 14) <= r.w - 14 ? o.unit() : o.unit().startsWith('credit') ? 'credit' : '/ day';
    return [
      ui.rect({ key: k, x: r.x, y: r.y, width: r.w, height: r.h, rx: 14, fill: '@surface', stroke: '@grid', strokeWidth: 1, inert: true }),
      ui.circle({ key: k + '-dot', cx: r.x + 24, cy: r.y + 28, r: 5, fill: o.color }),
      text(k + '-label', r.x + 36, r.y + 28, label, { fontWeight: 500, fill: '@ink-2', ...middle }),
      text(k + '-value', r.x + 20, vy, o.value, { fontSize: 34, fontWeight: 650, fill: '@ink' }),
      text(k + '-unit', () => r.x + end(), vy + 34 * 0.42, unit, { fontSize: 14, fill: '@muted' }),
      ui.rect({ key: k + '-track', x: r.x + 20, y: by, width: inner, height: 6, rx: 3, fill: '@grid' }),
      ui.rect({ key: k + '-bar', x: r.x + 20, y: by, width: () => inner * clamp(o.frac(), 0, 1), height: 6, rx: 3, fill: o.color, opacity: () => o.frac() > 0.002 ? 1 : 0 }),
      text(k + '-sub', r.x + 20, by + 16, () => measure(o.sub(), 13) <= inner ? o.sub() : o.short(), { fill: '@muted' }),
    ];
  };

  const plot = ui.plot({ key: 'day', box: [p.x0, p.y0, p.x1 - p.x0, p.y1 - p.y0], baseline: false,
    x: { domain: [0, 24], step: 3, format: hhmm, fontSize: 12, offset: 20 },
    y: { domain: () => [g().kwBot, g().kwTop], step: 2, fontSize: 12, offset: 12 },
    right: { domain: () => [100 * g().kwBot / g().kwTop, 100], ticks: [0, 25, 50, 75, 100], fontSize: 12, offset: 12, format: v => v + '%' } });
  // Interval midpoints, held flat to the day's edges.
  const N = 96, xs = [0, ...Array.from({ length: N }, (_, i) => (i + 0.5) * 0.25), 24], edges = Array.from({ length: N + 1 }, (_, i) => i * 0.25);
  const ext = a => [a[0], ...a, a[N - 1]], across = name => () => ext(S()[name]), below = name => () => ext(S()[name]).map(v => Math.max(g().kwBot, -v));

  // peak-solar handle (drag cue: accent, dashed ring, up/down chevrons)
  const hx = xOf(geom(), 13), hy = ui.derived(() => yOf(g(), peak())), act = () => drag()?.key === 'peak-handle';
  const pill = () => 'Peak solar ' + peak().toFixed(1) + ' kW', pw = ui.derived(() => measure(pill(), 13, 600) + 24), px = hx + 30;
  const chevron = (key, dy, tip) => ui.path({ key, d: () => 'M' + (hx - 5) + ' ' + (hy() + dy) + 'L' + hx + ' ' + (hy() + tip) + 'L' + (hx + 5) + ' ' + (hy() + dy), stroke: '@accent', strokeWidth: 2, fill: 'none', inert: true });

  // battery events on the SoC line: the labels keep clear of the handle and its pill
  const events = ui.derived(() => [['full', T().fullAt, 1], ['empty', T().emptyAt, S().reserve]].filter(e => e[1] !== null)
    .map(([k, t, s]) => ({ key: 'ev-' + k, x: xOf(g(), t), y: socY(g(), s), content: EVENT[k][0] + hhmm(t), fill: EVENT[k][1] })));
  const labels = ui.derived(() => ui.labels(events().map(e => ({ ...e, key: e.key + '-t', fontSize: 12, fontWeight: 600 })),
    { avoid: [[hx - 30, hy() - 30, hx + 30, hy() + 30], [px - 4, hy() - 18, px + pw() + 4, hy() + 18]], gap: 7, within: [p.x0, p.y0 - 4, p.x1, p.y1] }));

  const spots = scrubPos(geom());
  const scrubber = (name, label, value, range) => {
    const r = spots[name], k = name + '-pill', on = () => drag()?.key === k, col = () => on() ? '@surface' : '@accent';
    const inside = (key, x, content, fontSize, fontWeight) => ui.text({ key: k + key, x, y: r.y + r.h / 2, content, fontSize, fontWeight, fill: col, textAnchor: 'middle', dominantBaseline: 'middle', inert: true });
    return [
      text(k + '-label', r.x + 2, r.y - 20, label, { fontSize: 12, fontWeight: 600, fill: '@ink-2' }),
      text(k + '-range', r.x + r.w - 2, r.y - 20, range, { fontSize: 12, fill: '@muted', textAnchor: 'end' }),
      ui.rect({ key: k, x: r.x, y: r.y, width: r.w, height: r.h, rx: r.h / 2, fill: () => on() ? '@accent' : '@surface', stroke: '@accent', strokeWidth: 1.5,
        strokeDasharray: () => on() ? '' : '4 3', drag: { action: 'scrub' }, meta: { drives: name } }),
      inside('-lt', r.x + 16, '\u2039', 20, 600), inside('-gt', r.x + r.w - 16, '\u203a', 20, 600), inside('-v', r.x + r.w / 2, value, 17, 650),
    ];
  };

  const swatch = (key, kind, col, x, y) =>
    kind === 'area' ? ui.rect({ key, x, y: y - 6, width: 16, height: 12, rx: 3, fill: col, opacity: 0.85 })
      : kind === 'drag' ? ui.rect({ key, x: x - 2, y: y - 7, width: 20, height: 14, rx: 7, fill: '@surface', stroke: col, strokeWidth: 1.5, strokeDasharray: '3 2' })
      : ui.line({ key, x1: x, y1: y, x2: x + 16, y2: y, stroke: col, ...(kind === 'dash' ? { strokeWidth: 2, strokeDasharray: '4 3' } : { strokeWidth: 2.5 }) });
  const entries = [
    ['Solar \u2192 home', 'area', '@solar'], ['Solar \u2192 battery', 'area', '@charge'], ['Battery \u2192 home', 'area', '@discharge'],
    ['Grid import', 'area', '@import'], ['Grid export', 'area', '@export'], ['Household load', 'line', '@load'],
    ['Solar generation', 'dash', '@solar'], ['State of charge (right axis)', 'line', '@soc'], ['Drag to adjust', 'drag', '@accent']];

  return {
    outputs: { layout: 1600, peak, cap },
    actions: {
      scrub({ key: k, phase, current, delta }) {
        if (phase === 'cancel') return drag.set(null);
        const field = k === 'cap-pill' ? 'cap' : 'peak', base = drag()?.key === k ? drag().base : (field === 'cap' ? capIn : peakIn)();
        let v = k === 'peak-handle' ? kwOf(g(), current[1]) : base + delta[0] * (field === 'cap' ? 0.05 : 0.02);
        v = field === 'cap' ? clamp(Math.round(v * 2) / 2, 5, 20) : clamp(Math.round(v * 10) / 10, 2, 8);
        drag.set(phase === 'end' ? null : { key: k, base, field, value: v });
        if (phase === 'end') return { set: { [field]: v } };
      },
    },
    scene: [
      ui.rect({ key: 'bg', x: 0, y: 0, width: 1600, height: 1000, fill: '@bg', inert: true }),
      text('title', M, 28, 'Solar + battery day planner', { fontSize: 26, fontWeight: 650, fill: '@ink' }),
      text('subtitle', M, 64, 'A typical summer weekday, simulated in 15-minute steps \u00b7 5 kW inverter \u00b7 10% battery reserve', { fontSize: 14, fill: '@muted' }),
      text('daynote', 1600 - M, 64, () => ['Battery ends the day at ' + percent(T().socEnd), T().fullAt !== null && 'full at ' + hhmm(T().fullAt), T().emptyAt !== null && 'at reserve from ' + hhmm(T().emptyAt)].filter(Boolean).join(' \u00b7 '),
        { fontSize: 14, fill: '@ink-2', textAnchor: 'end' }),
      summary.map(card),

      ui.rect({ key: 'chart-card', x: c.x, y: c.y, width: c.w, height: c.h, rx: 16, fill: '@surface', stroke: '@grid', strokeWidth: 1, inert: true }),
      text('chart-title', c.x + 24, c.y + 24, 'Power flows across the day', { fontSize: 18, fontWeight: 620, fill: '@ink' }),
      text('chart-sub', c.x + 24, c.y + 52, 'kW \u00b7 supply above the axis, grid below \u00b7 charge on the right axis', { fill: '@muted' }),
      [[0, 6], [20, 24]].map(([a, b], i) => ui.rect({ key: 'night' + i, x: xOf(geom(), a), y: p.y0, width: xOf(geom(), b) - xOf(geom(), a), height: p.y1 - p.y0, fill: '@grid', opacity: 0.5, inert: true })),
      plot.grid,
      text('ly-unit', p.x0 - 12, p.y0 - 18, 'kW', { fontSize: 12, fontWeight: 600, fill: '@ink-2', textAnchor: 'end', ...middle }),
      text('lr-unit', p.x1 + 12, p.y0 - 18, 'SoC', { fontSize: 12, fontWeight: 600, fill: '@soc', ...middle }),
      plot.band('area-imp', xs, 0, below('imp'), '@import'), plot.band('area-exp', xs, 0, below('exp'), '@export'),
      plot.stack(xs, [['area-solarhome', across('solarHome'), '@solar'], ['area-discharge', across('discharge'), '@discharge'], ['area-charge', across('charge'), '@charge']]),
      plot.reference('zero', 'y', 0, { stroke: '@ink-2', strokeWidth: 1.25, strokeDasharray: '' }),
      plot.curve('line-solar', xs, across('solar'), { stroke: '@solar', strokeWidth: 2, strokeDasharray: '6 4' }),
      plot.curve('line-load', xs, across('load'), { stroke: '@load', strokeWidth: 2 }),
      plot.curve('line-soc', edges, () => [S().soc0, ...S().soc].map(v => v * 100), { stroke: '@soc' }, true),
      plot.reference('reserve', 'y', () => S().reserve * g().kwTop, { stroke: '@soc', strokeWidth: 1, strokeDasharray: '2 4', opacity: 0.8 }),

      ui.when(act, () => ui.line({ key: 'handle-guide', x1: p.x0, y1: hy, x2: hx, y2: hy, stroke: '@accent', strokeWidth: 1.25, strokeDasharray: '4 4' })),
      plot.point('peak-handle', 13, peak, { stroke: 'none', r: () => act() ? 22 : 18, fill: '@accent', opacity: () => act() ? 0.26 : 0.14, drag: { action: 'scrub' }, meta: { drives: 'peak', range: [2, 8] } }),
      ui.circle({ key: 'handle-ring', cx: hx, cy: hy, r: () => act() ? 15 : 13, stroke: '@accent', strokeWidth: 1.5, strokeDasharray: () => act() ? '' : '4 3', fill: 'none', inert: true }),
      ui.circle({ key: 'handle-dot', cx: hx, cy: hy, r: 6.5, fill: () => act() ? '@accent' : '@surface', stroke: '@accent', strokeWidth: 2.5, inert: true }),
      chevron('handle-up', -20, -26), chevron('handle-down', 20, 26),
      ui.rect({ key: 'handle-pill', x: px, y: () => hy() - 14, width: pw, height: 28, rx: 8, fill: '@surface', stroke: '@axis', strokeWidth: 1, inert: true }),
      text('handle-pill-t', () => px + pw() / 2, hy, pill, { fontWeight: 600, fill: '@ink', textAnchor: 'middle', ...middle, ...inert }),

      ui.each(events, e => e.key, (e, key) => ui.circle({ key: key + '-dot', cx: () => e().x, cy: () => e().y, r: 4.5, fill: '@surface', stroke: () => e().fill, strokeWidth: 2 })),
      ui.each(labels, t => t.key, (t, key) => {
        const m = ui.derived(() => ui.measure(t().content, { fontSize: 12, fontWeight: 600 }));
        return [
          ui.rect({ key: key + '-bg', x: () => t().x - 5, y: () => t().y - 3, width: () => m().width + 10, height: () => m().height + 6, rx: 5, fill: '@surface', opacity: 0.92 }),
          text(key, () => t().x, () => t().y, () => t().content, { fontSize: 12, fontWeight: 600, fill: () => t().fill }),
        ];
      }),

      scrubber('peak', 'Peak solar', () => peak().toFixed(1) + ' kW', '2\u20138'), scrubber('cap', 'Battery capacity', () => cap().toFixed(1) + ' kWh', '5\u201320'),

      ui.rect({ key: 'legend-card', x: L.x, y: L.y, width: L.w, height: L.h, rx: 14, fill: '@surface', stroke: '@grid', strokeWidth: 1, inert: true }),
      text('legend-title', L.x + 20, L.y + 20, 'Legend', { fontWeight: 600, fill: '@ink-2' }),
      entries.map(([name, kind, col], i) => [swatch('lg-s' + i, kind, col, L.x + 20, L.y + 56 + i * 22), text('lg-t' + i, L.x + 46, L.y + 56 + i * 22, name, { fill: '@ink', ...middle })]),
    ],
  };
});
