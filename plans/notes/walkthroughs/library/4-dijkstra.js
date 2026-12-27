defineModel(({ at }, ui) => {
  const P = { A: [80, 180], B: [210, 80], C: [210, 280], D: [350, 180], E: [480, 80], F: [480, 280], G: [610, 180] };
  const E = [['A', 'B', 4], ['A', 'C', 1], ['C', 'B', 2], ['B', 'D', 5], ['C', 'D', 8], ['C', 'F', 10], ['B', 'E', 9], ['D', 'E', 2], ['D', 'F', 3], ['E', 'G', 4], ['F', 'G', 1]];
  const dist = { A: 0 }, from = {}, done = [], queue = ['A'], say = trace({ dist, from, done, queue });
  say('Only the start is known.');
  while (queue.length) {
    const here = queue.shift();
    done.push(here);
    say(`${here} is nearest, ${dist[here]} away: it is settled.`, { here });
    for (const [a, b, w] of E) {
      const to = a === here ? b : b === here ? a : null;
      if (!to || done.includes(to)) continue;
      const d = dist[here] + w, better = d < (dist[to] ?? Infinity);
      say(`${to} by way of ${here}: ${d}. ${better ? 'Shorter.' : 'No better.'}`, { here, look: a + b, better });
      if (better) { dist[to] = d; from[to] = here; if (!queue.includes(to)) queue.push(to); queue.sort((p, q) => dist[p] - dist[q]); }
    }
  }
  say('Every shortest way is known.');
  const draw = (s) => [
    tree(ui, Object.entries(P).map(([id, at]) => ({ id, at, text: id, below: s.dist[id] ?? '∞', role: s.here === id ? 'pivot' : s.done.includes(id) ? 'settled' : s.queue.includes(id) ? 'compared' : 'idle' })),
      E.map(([a, b, w]) => ({ id: a + b, from: P[a], to: P[b], text: w, role: s.look === a + b ? (s.better ? 'compared' : 'refused') : s.done.includes(a) && s.done.includes(b) && (s.from[a] === b || s.from[b] === a) ? 'settled' : undefined }))),
    list(ui, s.queue, { at: [720, 70], text: (id) => `${id}: ${s.dist[id]}` }),
    note(ui, s.note),
  ];
  return { outputs: { step: () => say.states[Math.floor(at())], last: say.states.length - 1 }, scene: steps(ui, say.states, at, draw) };
});
