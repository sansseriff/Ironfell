// Time as a program of its own: 0 to 1 and back, for those that read it.
defineModel(({ period }, ui) => {
  const t = ui.state(0);
  ui.tick((dt) => t.update((x) => x + dt / period()));
  return { outputs: { t: () => { const u = t() % 2; return u < 1 ? u : 2 - u; } } };
});
