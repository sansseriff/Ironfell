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
  const draw = (s) => [
    E.map(([a, b, w]) => {
      const tree = s.done.includes(a) && s.done.includes(b) && (s.from[a] === b || s.from[b] === a), look = s.look === a + b;
      return [
        ui.line({ key: 'edge' + a + b, x1: P[a][0], y1: P[a][1], x2: P[b][0], y2: P[b][1], stroke: look ? (s.better ? '@series-1' : '@series-2') : tree ? '@series-3' : '@grid', strokeWidth: look || tree ? 5 : 2 }),
        ui.text({ key: 'weight' + a + b, x: (P[a][0] + P[b][0]) / 2, y: (P[a][1] + P[b][1]) / 2 - 9, content: String(w), textAnchor: 'middle', dominantBaseline: 'middle', fill: '@muted' }),
      ];
    }),
    Object.entries(P).map(([id, [x, y]]) => [
      ui.circle({ key: 'node' + id, cx: x, cy: y, r: 22, fill: s.here === id ? '@series-4' : s.done.includes(id) ? '@series-3' : s.queue.includes(id) ? '@series-1' : '@ink-2' }),
      ui.text({ key: 'name' + id, x, y, content: id, textAnchor: 'middle', dominantBaseline: 'middle', fill: '@surface' }),
      ui.text({ key: 'dist' + id, x, y: y + 34, content: String(s.dist[id] ?? '∞'), textAnchor: 'middle', dominantBaseline: 'middle', fill: '@ink' }),
    ]),
    s.queue.map((id, i) => [
      ui.rect({ key: 'row' + id, x: 720, y: 70 + i * 32, width: 120, height: 27, rx: 5, fill: '@grid' }),
      ui.text({ key: 'entry' + id, x: 780, y: 84 + i * 32, content: `${id}: ${s.dist[id]}`, textAnchor: 'middle', dominantBaseline: 'middle', fill: '@ink' }),
    ]),
    ui.text({ key: 'note', x: 60, y: 350, content: s.note, fill: '@ink' }),
  ];
  return { outputs: { step: () => steps[Math.floor(at())], last: steps.length - 1 }, scene: ui.steps(steps, at, draw) }; /*!*/
});
