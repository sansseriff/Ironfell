import { readFileSync, writeFileSync } from 'node:fs';
const D = '/tmp/council59/scaling/ladder/', head = (f) => { const t = readFileSync(D + 'iron-today/' + f, 'utf8'); return t.slice(0, t.indexOf('  const k = ui.derived')); };
const end = `  return { outputs: { step: () => steps[Math.floor(at())], last: steps.length - 1 }, scene: ui.steps(steps, at, draw) }; /*!*/\n});\n`;
writeFileSync(D + 'iron-proposed/3-heapsort.js', head('3-heapsort.js') + `  const fill = (s, id, i) => (s.parent === id ? '@series-2' : s.child === id ? '@series-1' : i >= s.size ? '@series-3' : '@ink-2');
  const draw = (s) => [
    s.A.map((_, i) => i > 0 && i < s.size && ui.line({ key: 'edge' + i, x1: T(i).x, y1: T(i).y, x2: T((i - 1) >> 1).x, y2: T((i - 1) >> 1).y, stroke: '@muted' })),
    s.A.map(({ id, v }, i) => [
      ui.rect({ key: 'box' + id, x: X(i), y: Y, pass: true, /*!*/ width: 52, height: 52, rx: 6, fill: fill(s, id, i) }),
      ui.text({ key: 'value' + id, x: X(i) + 26, y: Y + 26, pass: true, content: String(v), textAnchor: 'middle', dominantBaseline: 'middle', fill: '@surface' }),
      i < s.size && ui.circle({ key: 'node' + id, cx: T(i).x, cy: T(i).y, r: 21, fill: fill(s, id, i) }),
      i < s.size && ui.text({ key: 'name' + id, ...T(i), content: String(v), textAnchor: 'middle', dominantBaseline: 'middle', fill: '@surface' }),
    ]),
    ui.text({ key: 'note', x: 60, y: 30, content: s.note, fill: '@ink' }),
  ];
` + end);
writeFileSync(D + 'iron-proposed/4-dijkstra.js', head('4-dijkstra.js') + `  const draw = (s) => [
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
      ui.text({ key: 'entry' + id, x: 780, y: 84 + i * 32, content: \`\${id}: \${s.dist[id]}\`, textAnchor: 'middle', dominantBaseline: 'middle', fill: '@ink' }),
    ]),
    ui.text({ key: 'note', x: 60, y: 350, content: s.note, fill: '@ink' }),
  ];
` + end);
