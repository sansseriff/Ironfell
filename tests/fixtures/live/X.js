const K = { d: 0.003, H: 0.025, tb: 0.005, W: 0.06, src: 0.02, kAl: 200, kA: 0.0263, nu: 1.6e-5, Pr: 0.71, rho: 1.16, cp: 1007, Q: 40, Ta: 25, target: 0.8 };
function solve(V, N) {
  const { d, H, tb, W, kAl, rho, Q } = K;
  const p = W / N, Vmax = V * p / (p - d), Re = Vmax * d / K.nu;
  const C2 = 1 - 0.3 * Math.exp(-(N - 1) / 3);                      // few-row correction
  const Nu = C2 * 0.27 * Math.pow(Re, 0.63) * Math.pow(K.Pr, 0.36);   // Zukauskas, in-line bank
  const h = Nu * K.kA / d;
  const m = Math.sqrt(4 * h / (kAl * d)), Lc = H + d / 4;
  const eta = Math.tanh(m * Lc) / (m * Lc);
  const Af = N * N * Math.PI * d * Lc, Ab = W * W - N * N * Math.PI * d * d / 4;
  const hA = h * (eta * Af + Ab);
  const Cair = rho * V * W * H * K.cp;
  const eps = 1 - Math.exp(-hA / Cair);                               // e-NTU, air heating included
  const Rconv = 1 / (Cair * eps);
  const R1d = tb / (kAl * W * W);
  const a = K.src / Math.sqrt(Math.PI), b = W / Math.sqrt(Math.PI);   // Lee spreading resistance
  const e = a / b, tau = tb / b, Bi = (1 / (Rconv * W * W)) * b / kAl;
  const lam = Math.PI + 1 / (Math.sqrt(Math.PI) * e), th = Math.tanh(lam * tau);
  const Phi = (th + lam / Bi) / (1 + (lam / Bi) * th);
  const psi = e * tau / Math.sqrt(Math.PI) + (1 - e) * Phi / Math.sqrt(Math.PI);
  const Rsp = psi / (kAl * a * Math.sqrt(Math.PI));
  const sd = p / d;
  const f = (0.044 + 0.08 * sd / Math.pow(sd - 1, 0.43 + 1.13 / sd)) * Math.pow(Re, -0.15);  // Jakob, in-line
  const dP = 4 * f * N * rho * Vmax * Vmax / 2;
  return { p, Vmax, Re, h, m, Lc, eta, Cair, Rconv, R1d, Rsp, R: Rconv + R1d + Rsp, dP, dTair: Q / Cair };
}
// The hot spot's shape over the base, and its mean.
const SIGMA = 14;
const GMEAN = (() => { let sum = 0; for (let i = 0; i < 30; i++) for (let j = 0; j < 30; j++) { const x = -30 + (i + 0.5) * 2, z = -30 + (j + 0.5) * 2; sum += Math.exp(-(x * x + z * z) / (2 * SIGMA * SIGMA)); } return sum / 900; })();
/** Resistance and pressure drop over the fan's range, and the airflow that meets the target. */
function sweep(N) {
  const V = [], R = [], dP = [];
  let vTarget = null, was = null, at = null;
  for (let v = 0.5; v <= 5.0001; v += 0.05) {
    const c = solve(v, N);
    V.push(+v.toFixed(2)); R.push(c.R); dP.push(c.dP);
    if (vTarget === null && c.R <= K.target) vTarget = was === null ? v : at + (v - at) * (was - K.target) / (was - c.R);
    was = c.R; at = v;
  }
  return { curve: { V, R, dP }, vTarget };
}

defineModel(({ airflow, pins }, ui) => {
  const V = ui.derived(() => Math.min(5, Math.max(0.5, airflow()))), N = ui.derived(() => Math.round(Math.min(12, Math.max(4, pins()))));
  const now = ui.derived(() => solve(V(), N())), range = ui.derived(() => sweep(N()));   // the curves move with the pins alone
  const Tpeak = () => K.Ta + K.Q * now().R;
  const field = ui.derived(() => {
    const s = now(), spread = K.Q * (s.R1d + s.Rsp), dThick = Math.min(K.Q * K.tb / (K.kAl * K.src * K.src), 0.4 * spread);
    return { Ta: K.Ta, dTair: s.dTair, Tbm: K.Ta + K.Q * s.Rconv, Asp: Math.max(0, (spread - dThick) / (1 - GMEAN)), gmean: GMEAN, sigma: SIGMA,
      dThick, srcHalf: 10, beta: 0.5, tb: 5, H: 25, d: 3, m: s.m, mLc: s.m * s.Lc, Lc: s.Lc };
  });
  const scale = ui.derived(() => {
    const s = now(), chL = Math.cosh(s.m * s.Lc), sag = (K.Q * (s.R1d + s.Rsp) - field().dThick) / (1 - GMEAN) * GMEAN;
    let Tmin = 1e9;
    for (let i = 0; i < N(); i++) {
      const xp = -30 + (i + 0.5) * s.p * 1000, air = K.Ta + s.dTair * (xp + 30) / 60;
      const top = K.Ta + K.Q * s.Rconv + 0.5 * s.dTair * ((xp + 30) / 60 - 0.5) - sag;
      Tmin = Math.min(Tmin, air + (top - air) / chL);
    }
    const lo = Math.floor(Tmin), hi = Math.ceil(Tpeak());
    return { lo: hi - lo < 6 ? hi - 6 : lo, hi };
  });
  const of = k => () => now()[k];
  return { outputs: {
    V, N, pitch: () => now().p * 1000, R: of('R'), Rconv: of('Rconv'), Rsp: of('Rsp'), R1d: of('R1d'), dP: of('dP'), h: of('h'), eta: of('eta'), Re: of('Re'),
    Tpeak, Ta: K.Ta, Q: K.Q, dTair: of('dTair'), Tout: () => K.Ta + now().dTair, target: K.target, vTarget: () => range().vTarget,
    curve: () => range().curve, scale, field,
  } };
});
