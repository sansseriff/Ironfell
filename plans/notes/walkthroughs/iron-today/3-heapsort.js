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
  const k = ui.derived(() => Math.floor(at())), step = ui.derived(() => steps[k()]), next = ui.derived(() => steps[Math.min(k() + 1, steps.length - 1)]); /*!*/
  const u = ui.derived(() => { const f = Math.min(1, (at() - k()) / 0.6); return f * f * (3 - 2 * f); }); /*! !*/
  const mix = (a, b) => a + (b - a) * u();
  return {
    outputs: { step, last: steps.length - 1 },
    scene: [
      first.map((_, i) => i > 0 && ui.line({ key: 'edge' + i, x1: T(i).x, y1: T(i).y, x2: T((i - 1) >> 1).x, y2: T((i - 1) >> 1).y, stroke: '@muted', opacity: () => mix(i < step().size ? 1 : 0, i < next().size ? 1 : 0) /*!*/ })),
      first.map((v, id) => {
        const from = ui.derived(() => step().A.findIndex((c) => c.id === id)), to = ui.derived(() => next().A.findIndex((c) => c.id === id)); /*!*/
        const x = () => mix(X(from()), X(to())), y = () => Y - Math.sin(Math.PI * u()) * Math.sign(to() - from()) * Math.min(48, Math.abs(to() - from()) * 62 / 4); /*! !*/
        const tx = () => mix(T(from()).x, T(to()).x), ty = () => mix(T(from()).y, T(to()).y); /*! !*/
        const opacity = () => mix(from() < step().size ? 1 : 0, to() < next().size ? 1 : 0); /*!*/
        const fill = () => { const s = step(); return s.parent === id ? '@series-2' : s.child === id ? '@series-1' : from() >= s.size ? '@series-3' : '@ink-2'; };
        return [
          ui.rect({ key: 'box' + id, x, y, width: 52, height: 52, rx: 6, fill }),
          ui.text({ key: 'value' + id, x: () => x() + 26, y: () => y() + 26, content: String(v), textAnchor: 'middle', dominantBaseline: 'middle', fill: '@surface' }),
          ui.circle({ key: 'node' + id, cx: tx, cy: ty, r: 21, fill, opacity }),
          ui.text({ key: 'name' + id, x: tx, y: ty, content: String(v), textAnchor: 'middle', dominantBaseline: 'middle', fill: '@surface', opacity }),
        ];
      }),
      ui.text({ key: 'note', x: 60, y: 30, content: () => step().note, fill: '@ink' }),
    ],
  };
});
