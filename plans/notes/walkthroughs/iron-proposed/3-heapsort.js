defineModel(({ at }, ui) => {
  const first = [4, 10, 3, 5, 1, 8, 7, 9], n = first.length, X = (i) => 60 + i * 62, Y = 70;
  const T = (i) => { const d = Math.floor(Math.log2(i + 1)), p = i + 1 - 2 ** d; return { x: 60 + 500 * (p + 0.5) / 2 ** d, y: 190 + d * 58 }; };
  const A = first.map((v, id) => ({ id, v })), steps = [];
  let size = n;
  const say = (note, now = {}) => steps.push(structuredClone({ note, A, size, ...now }));
  const swap = (a, b) => { [A[a], A[b]] = [A[b], A[a]]; };
  const sift = (i) => {
    for (;;) {
      const l = 2 * i + 1, r = l + 1;
      if (l >= size) return;
      const c = r < size && A[r].v > A[l].v ? r : l;
      say(`Is ${A[c].v}, the larger child, over ${A[i].v}?`, { parent: A[i].id, child: A[c].id });
      if (A[c].v <= A[i].v) return;
      swap(i, c);
      i = c;
    }
  };
  for (let i = (n >> 1) - 1; i >= 0; i--) sift(i);
  while (size > 1) {
    say(`${A[0].v} is the largest: it goes last.`, { child: A[0].id });
    swap(0, size - 1);
    say(`${A[size - 1].v} is settled: it leaves the tree.`);
    size--;
    sift(0);
  }
  size = 0;
  say('Sorted.');
  const fill = (s, id, i) => (s.parent === id ? '@series-2' : s.child === id ? '@series-1' : i >= s.size ? '@series-3' : '@ink-2');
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
  return { outputs: { step: () => steps[Math.floor(at())], last: steps.length - 1 }, scene: ui.steps(steps, at, draw) }; /*!*/
});
