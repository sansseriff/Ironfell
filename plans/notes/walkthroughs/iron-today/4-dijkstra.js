defineModel(({ at }, ui) => {
  const P = { A: [80, 180], B: [210, 80], C: [210, 280], D: [350, 180], E: [480, 80], F: [480, 280], G: [610, 180] };
  const E = [['A', 'B', 4], ['A', 'C', 1], ['C', 'B', 2], ['B', 'D', 5], ['C', 'D', 8], ['C', 'F', 10], ['B', 'E', 9], ['D', 'E', 2], ['D', 'F', 3], ['E', 'G', 4], ['F', 'G', 1]];
  const dist = { A: 0 }, from = {}, done = [], queue = ['A'], steps = [];
  const say = (note, now = {}) => steps.push(structuredClone({ note, dist, from, done, queue, ...now }));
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
  const k = ui.derived(() => Math.floor(at())), step = ui.derived(() => steps[k()]), next = ui.derived(() => steps[Math.min(k() + 1, steps.length - 1)]); /*!*/
  const u = ui.derived(() => { const f = Math.min(1, (at() - k()) / 0.6); return f * f * (3 - 2 * f); }); /*! !*/
  const mix = (a, b) => a + (b - a) * u();
  return {
    outputs: { step, last: steps.length - 1 },
    scene: [
      E.map(([a, b, w]) => {
        const tree = () => step().done.includes(a) && step().done.includes(b) && (step().from[a] === b || step().from[b] === a), look = () => step().look === a + b;
        return [
          ui.line({ key: 'edge' + a + b, x1: P[a][0], y1: P[a][1], x2: P[b][0], y2: P[b][1], stroke: () => (look() ? (step().better ? '@series-1' : '@series-2') : tree() ? '@series-3' : '@grid'), strokeWidth: () => (look() || tree() ? 5 : 2) }),
          ui.text({ key: 'weight' + a + b, x: (P[a][0] + P[b][0]) / 2, y: (P[a][1] + P[b][1]) / 2 - 9, content: String(w), textAnchor: 'middle', dominantBaseline: 'middle', fill: '@muted' }),
        ];
      }),
      Object.entries(P).map(([id, [x, y]]) => [
        ui.circle({ key: 'node' + id, cx: x, cy: y, r: 22, fill: () => (step().here === id ? '@series-4' : step().done.includes(id) ? '@series-3' : step().queue.includes(id) ? '@series-1' : '@ink-2') }),
        ui.text({ key: 'name' + id, x, y, content: id, textAnchor: 'middle', dominantBaseline: 'middle', fill: '@surface' }),
        ui.text({ key: 'dist' + id, x, y: y + 34, content: () => String(step().dist[id] ?? '∞'), textAnchor: 'middle', dominantBaseline: 'middle', fill: '@ink' }),
      ]),
      ui.each(() => [...step().queue, ...next().queue.filter((q) => !step().queue.includes(q))], /*!*/ String, (q, key) => {
        const from = () => step().queue.indexOf(q()), to = () => next().queue.indexOf(q()); /*!*/
        const y = () => 70 + 32 * mix(from() < 0 ? to() : from(), to() < 0 ? from() : to()); /*! !*/
        const opacity = () => mix(from() < 0 ? 0 : 1, to() < 0 ? 0 : 1); /*!*/
        return [
          ui.rect({ key: 'row' + key, x: 720, y, width: 120, height: 27, rx: 5, fill: '@grid', opacity }),
          ui.text({ key: 'entry' + key, x: 780, y: () => y() + 14, content: () => `${q()}: ${step().dist[q()] ?? next().dist[q()]}`, /*!*/ textAnchor: 'middle', dominantBaseline: 'middle', fill: '@ink', opacity }),
        ];
      }),
      ui.text({ key: 'note', x: 60, y: 350, content: () => step().note, fill: '@ink' }),
    ],
  };
});
