// A cantilever of IPE 140 in steel, loaded with P kN at a metres from the wall.
const L = 2, E = 200e9, I = 541e-8, W = 77.3e-6, EI = E * I, fy = 250;
const defl = (Pn, a, x) => x <= a ? Pn * x * x * (3 * a - x) / (6 * EI) : Pn * a * a * (3 * x - a) / (6 * EI);

defineModel((inputs, ui) => {
  const P = ui.derived(() => Math.min(10, Math.max(0.5, +inputs.P()))), a = ui.derived(() => Math.min(L, Math.max(0.2, +inputs.a())));
  const Mmax = () => P() * a(), sigmaMax = ui.derived(() => Mmax() * 1e3 / W / 1e6);
  return { outputs: {
    L, E, I, W, EI, h: 0.14, b: 0.073, tf: 0.0069, tw: 0.0047, scale: 20, fy, P, a,
    tipMM: () => defl(P() * 1000, a(), L) * 1000, Mmax, sigmaMax, SF: () => fy / sigmaMax(),
    bands: [0, 30, 60, 100, 250 / 1.5, 250], section: 'IPE 140',
  } };
});
