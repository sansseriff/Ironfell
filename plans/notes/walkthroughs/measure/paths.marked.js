// Dijkstra's shortest path over a grid with slow ground and walls. The queue at the right is the real one: what is found
// joins it, and the nearest leaves.
/*§X*/defineModel(({ a }, ui) => {
  /*§A*/const C = 26, R = 12/*§L*/, S = 30, X = 40, Y = 40, /*§A*/start = 5 * C + 2, goal = 6 * C + 23, seed = (i) => { const v = Math.sin(i * 127.1 + 3) * 43758.5; return v - Math.floor(v); };
  const wall = (i) => i !== start && i !== goal && (seed(i) < 0.17 || (i % C === 13 && Math.floor(i / C) > 1 && Math.floor(i / C) < 10)), cost = (i) => (seed(i + 900) < 0.22 ? 4 : 1);
  const dist = new Map([[start, 0]]), from = new Map(), seen = new Set(), queue = [start]/*§R*/, steps = [];
  /*§A*/while (queue.length) {
    queue.sort((p, q) => dist.get(p) - dist.get(q) || p - q);
    const at = queue.shift();
    seen.add(at);
    /*§R*/const near = [];
    /*§A*/for (const [dx, dy] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) {
      const x = at % C + dx, y = Math.floor(at / C) + dy, i = y * C + x;
      if (x < 0 || y < 0 || x >= C || y >= R || wall(i) || seen.has(i)) continue;
      const d = dist.get(at) + cost(i);
      if (d < (dist.get(i) ?? Infinity)) { dist.set(i, d); from.set(i, at); if (!queue.includes(i)) queue.push(i); /*§R*/near.push(i); /*§A*/}
    }
    /*§R*/steps.push({ at, near, queue: queue.slice(0, 14).map((i) => ({ i, d: dist.get(i) })), size: queue.length });
    /*§A*/if (at === goal) break;
  }
  /*§R*/const settled = new Map(steps.map((s, k) => [s.at, k])), found = new Map();
  steps.forEach((s, k) => s.near.forEach((i) => { if (!found.has(i)) found.set(i, k); }));
  /*§A*/const way = []; for (let i = goal; i !== undefined; i = from.get(i)) way.unshift(i);
  /*§E*/const k = ui.derived(() => Math.floor(a() * (steps.length + 20))), step = ui.derived(() => steps[Math.min(k(), steps.length - 1)]), arrived = ui.derived(() => k() >= steps.length);
  /*§L*/const mid = (i) => [X + (i % C) * S + S / 2 - 1, Y + Math.floor(i / C) * S + S / 2 - 1];
  /*§X*/return { scene: [
    /*§L*/Array.from({ length: C * R }, (_, i) => ui.rect({ key: 'c' + i, x: X + (i % C) * S, y: Y + Math.floor(i / C) * S, width: S - 2, height: S - 2, rx: 4,
      /*§M*/fill: wall(i) ? '#1e293b' : () => (step().at === i ? '#f59e0b' : k() >= (settled.get(i) ?? Infinity) ? '#7dd3fc' : k() >= (found.get(i) ?? Infinity) ? '#bbf7d0' : cost(i) > 1 ? '#e7d8c5' : '#f1f5f9') })),
    /*§L*/[...dist.keys()].map((i) => ui.text({ key: 'd' + i, x: mid(i)[0], y: mid(i)[1], textAnchor: 'middle', /*§M*/content: () => (k() >= (found.get(i) ?? 0) ? String(dist.get(i)) : ''), /*§L*/fontSize: 11, fill: '#0f172a', dominantBaseline: 'middle' })),
    /*§M*/ui.when(arrived, () => ui.path({ key: 'way', /*§E*/xy: () => { const n = Math.max(2, Math.min(way.length, Math.ceil((k() - steps.length + 1) / 20 * way.length))); return Float32Array.from(way.slice(0, n).flatMap(mid)); }, /*§L*/fill: 'none', stroke: '#dc2626', strokeWidth: 5 })),
    [['start', start], ['goal', goal]].map(([name, i]) => ui.circle({ key: name, cx: mid(i)[0], cy: mid(i)[1], r: 12, fill: 'none', stroke: '#dc2626', strokeWidth: 3 })),
    ui.text({ key: 'queue', x: 850, y: 50, content: () => `Queue: ${step().size} waiting`, fontSize: 16, fontWeight: 700, fill: '#0f172a', dominantBaseline: 'middle' }),
    /*§M*/ui.each(() => step().queue, (q) => q.i, (q, key, i) => [
      /*§L*/ui.rect({ key: key + '-box', x: 850, /*§M*/y: () => 70 + i() * 24, width: () => 60 + q().d * 5, /*§L*/height: 20, rx: 4, fill: '#bbf7d0' }),
      ui.text({ key: key + '-text', x: 858, /*§M*/y: () => 80 + i() * 24, /*§L*/content: () => `${q().d} at (${q().i % C}, ${Math.floor(q().i / C)})`, fontSize: 12, fill: '#14532d', dominantBaseline: 'middle' }),
    ]),
    ui.text({ key: 'note', x: X, y: 412, content: () => (arrived() ? `Found: ${dist.get(goal)} steps of cost, ${way.length} cells.` : `Settle the nearest, ${dist.get(step().at)} away, and look at its neighbours.`), fontSize: 14, fill: '#334155', dominantBaseline: 'middle' }),
  /*§X*/] };
});
