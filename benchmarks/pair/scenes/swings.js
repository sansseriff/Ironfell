// A row of pendulums, each a little slower than the last: solid, and as a wave and a phase portrait.
defineModel(({ a }, ui) => {
  const t = ui.state(0), N = 18;
  ui.tick((dt) => t.update((x) => x + dt));
  const angle = (i, T) => (0.35 + 0.35 * a()) * Math.cos(2 * Math.PI * (0.5 + 0.02 * i) * T), speed = (i, T) => -(0.35 + 0.35 * a()) * Math.sin(2 * Math.PI * (0.5 + 0.02 * i) * T);
  return { outputs: { swing: () => Array.from({ length: N }, (_, i) => [angle(i, t()), speed(i, t())]), time: t } };
});
