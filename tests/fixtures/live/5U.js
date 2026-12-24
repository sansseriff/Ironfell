// A day in quarter hours: solar and load, what the battery takes and gives, and the bill.
const TARIFF_IN = 0.30, TARIFF_OUT = 0.08, N = 96, dt = 0.25, eff = 0.95, pmax = 5, reserve = 0.10;
const bell = (t, mu, sd) => Math.exp(-0.5 * Math.pow((t - mu) / sd, 2)), hours = Array.from({ length: N }, (_, i) => (i + 0.5) * dt), sum = a => a.reduce((s, v) => s + v * dt, 0);
const load = hours.map(t => 0.32 + 1.5 * bell(t, 7.4, 0.7) + 0.45 * bell(t, 12.6, 1.2) + 2.4 * bell(t, 19.0, 1.1) + 0.9 * bell(t, 18.2, 0.35) + 0.5 * bell(t, 21.6, 0.9)), loadKwh = sum(load);
const sun = hours.map(t => t > 6 && t < 20 ? Math.pow(Math.sin(Math.PI * (t - 6) / 14), 1.5) * (1 - 0.18 * bell(t, 15.6, 0.4)) : 0);
function run(solar, cap) {
  let E = cap * 0.3, day;
  for (let pass = 0; pass < 2; pass++) {                      // twice, so that the day starts as it ends
    day = { soc0: E / cap, solarHome: [], charge: [], discharge: [], imp: [], exp: [], soc: [] };
    for (let j = 0; j < N; j++) {
      const net = solar[j] - load[j];
      let charge = 0, discharge = 0, imp = 0, exp = 0;
      if (net >= 0) { charge = Math.max(0, Math.min(net, pmax, (cap - E) / (dt * eff))); E += charge * dt * eff; exp = net - charge; }
      else { discharge = Math.max(0, Math.min(-net, pmax, (E - cap * reserve) / dt)); E -= discharge * dt; imp = -net - discharge; }
      const now = { solarHome: Math.min(solar[j], load[j]), charge, discharge, imp, exp, soc: E / cap };
      for (const k in now) day[k].push(now[k]);
    }
  }
  return day;
}

defineModel(({ peak, cap }, ui) => {
  const solar = ui.derived(() => sun.map(s => peak() * s)), day = ui.derived(() => run(solar(), cap())), of = k => () => day()[k];
  const totals = () => {
    const solarKwh = sum(solar()), impKwh = sum(day().imp), expKwh = sum(day().exp), soc = day().soc, before = i => i ? soc[i - 1] : day().soc0;
    const first = test => { const i = soc.findIndex((v, i) => test(v, i)); return i < 0 ? null : (i + 1) * dt; };
    return { solarKwh, loadKwh, impKwh, expKwh, selfUseKwh: solarKwh - expKwh, selfPct: solarKwh > 0 ? 100 * (solarKwh - expKwh) / solarKwh : 0,
      cost: impKwh * TARIFF_IN - expKwh * TARIFF_OUT, gridOnly: loadKwh * TARIFF_IN, socEnd: soc[N - 1],
      fullAt: first((v, i) => v >= 0.999 && before(i) < 0.999), emptyAt: first((v, i) => i > 48 && v <= reserve + 0.001 && before(i) > reserve + 0.001) };
  };
  return { outputs: { soc0: of('soc0'), solarHome: of('solarHome'), charge: of('charge'), discharge: of('discharge'), imp: of('imp'), exp: of('exp'), soc: of('soc'), solar, load, peak, cap, reserve, totals } };
});
