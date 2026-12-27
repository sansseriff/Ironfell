// A drum skin that waves: a surface in space, the same heights as a map, and a cut through them.
defineModel(({ a }, ui) => {
  const t = ui.state(0), N = 40;
  ui.tick((dt) => t.update((x) => x + dt));
  const heights = ui.derived(() => { const T = t(), k = 2 + 4 * a(), out = new Float32Array(N * N); for (let j = 0; j < N; j++) for (let i = 0; i < N; i++) { const x = i / (N - 1) - 0.5, y = j / (N - 1) - 0.5; out[j * N + i] = Math.sin(k * Math.PI * (x + 0.5)) * Math.sin(2 * Math.PI * (y + 0.5)) * Math.cos(3 * T) * 0.6 + 0.4 * Math.sin(9 * Math.hypot(x, y) - 4 * T); } return out; });
  return { outputs: { heights } };
});
