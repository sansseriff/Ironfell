// Quicksort (Lomuto): every comparison and swap is a step, and `a` is how far along they are. Memory is a row of numbered
// cells; the values are apart from it, and go over each other when they swap.
/*§X*/defineModel(({ a }, ui) => {
  /*§A*/const first = [7, 2, 11, 8, 6, 3, 12, 5, 9, 1, 10, 4], n = first.length/*§L*/, W = 62, X = 60, Y = 120;
  const CODE = ['sort(lo, hi):', '  pivot = A[hi], i = lo', '  for j = lo … hi - 1:', '    if A[j] ≤ pivot:', '      swap A[i], A[j]; i++', '  swap A[i], A[hi]', '  sort(lo, i - 1), sort(i + 1, hi)'];
  /*§R*/const steps = [], calls = [], /*§A*/at = first.map((_, i) => i)/*§R*/, done = [];
  const say = (line, o) => steps.push({ line, at: [...at], done: [...done], i: 0, j: 0, lo: 0, hi: 0, pivot: -1, ...o });
  let compares = 0, swaps = 0;
  /*§A*/const swap = (x, y) => { [at[x], at[y]] = [at[y], at[x]]; /*§R*/if (x !== y) swaps++; /*§A*/};
  const sort = (lo, hi, depth) => {
    if (lo > hi) return;
    /*§R*/const call = calls.push({ lo, hi, depth, from: steps.length }) - 1, on = { lo, hi, call };
    /*§A*/if (lo === hi) { /*§R*/done.push(at[lo]); say(0, { ...on, i: lo, j: lo, compares, swaps }); calls[call].to = steps.length; /*§A*/return; }
    let i = lo;
    const pivot = at[hi];
    /*§R*/say(1, { ...on, i, j: lo, pivot, compares, swaps });
    /*§A*/for (let j = lo; j < hi; j++) {
      const yes = first[at[j]] <= first[pivot];
      /*§R*/compares++;
      say(3, { ...on, i, j, pivot, ask: `${first[at[j]]} ≤ ${first[pivot]} ? ${yes ? 'yes' : 'no'}`, yes, compares, swaps });
      /*§A*/if (yes) { swap(i, j); i++; /*§R*/say(4, { ...on, i, j, pivot, compares, swaps }); /*§A*/}
    }
    swap(i, hi); /*§R*/done.push(pivot);
    say(5, { ...on, i, j: hi, pivot, compares, swaps });
    calls[call].to = steps.length;
    /*§A*/sort(lo, i - 1, depth + 1);
    sort(i + 1, hi, depth + 1);
  };
  sort(0, n - 1, 0);
  /*§R*/say(6, { i: n, j: n, hi: n - 1, call: 0, compares, swaps });
  /*§E*/const now = ui.derived(() => a() * (steps.length - 1)), k = ui.derived(() => Math.floor(now())), step = ui.derived(() => steps[k()]), next = ui.derived(() => steps[Math.min(k() + 1, steps.length - 1)]);
  const u = ui.derived(() => { const f = Math.min(1, (now() - k()) * 1.6); return f * f * (3 - 2 * f); });
  const between = (f) => () => f(step()) + (f(next()) - f(step())) * u();
  /*§L*/const cell = (i) => X + i * W;
  /*§X*/return {
    outputs: { step: () => k() },
    scene: [
      /*§L*/ui.text({ key: 'title', x: X, y: 28, content: 'Quicksort', fontSize: 24, fontWeight: 700, fill: '#0f172a', dominantBaseline: 'middle' }),
      ui.text({ key: 'count', x: X + n * W, y: 28, textAnchor: 'end', content: () => `${step().compares} comparisons · ${step().swaps} swaps`, fontSize: 14, fill: '#475569', dominantBaseline: 'middle' }),
      ui.rect({ key: 'range', /*§M*/x: between((s) => cell(s.lo) - 6), /*§L*/y: Y - 6, /*§M*/width: between((s) => (s.hi - s.lo + 1) * W + 8), /*§L*/height: 68, rx: 10, fill: '#e0f2fe', stroke: '#0284c7', strokeWidth: 1.5 }),
      first.map((_, i) => [
        ui.rect({ key: 'cell' + i, x: cell(i), y: Y, width: W - 4, height: 56, rx: 6, fill: '#ffffff', stroke: '#cbd5e1', strokeWidth: 1.5 }),
        ui.text({ key: 'at' + i, x: cell(i) + W / 2 - 2, y: Y + 72, textAnchor: 'middle', content: String(i), fontSize: 11, fill: '#94a3b8', dominantBaseline: 'middle' }),
      ]),
      /*§M*/first.map((v, id) => {
        /*§E*/const from = ui.derived(() => step().at.indexOf(id)), to = ui.derived(() => next().at.indexOf(id));
        const x = () => cell(from() + (to() - from()) * u()) + W / 2 - 2, y = () => Y + 28 - Math.sin(Math.PI * u()) * Math.sign(from() - to()) * Math.min(52, 14 * Math.abs(from() - to()));
        /*§M*/const color = () => (step().done.includes(id) ? '#16a34a' : step().pivot === id ? '#7c3aed' : step().ask && step().at[step().j] === id ? (step().yes ? '#0284c7' : '#ea580c') : '#334155');
        /*§L*/return [
          ui.rect({ key: 'box' + id, x: () => x() - 22, y: () => y() - 21, width: 44, height: 42, rx: 6, fill: color }),
          ui.text({ key: 'value' + id, x, y, textAnchor: 'middle', content: String(v), fontSize: 19, fontWeight: 700, fill: '#ffffff', dominantBaseline: 'middle' }),
        ];
      }),
      /*§M*/[['i', '#0284c7', (s) => s.i], ['j', '#ea580c', (s) => s.j]].map(([name, color, f], m) => { const x = between((s) => cell(Math.min(f(s), n)) + W / 2 - 2 + (m ? 9 : -9)); /*§L*/return [
        ui.path({ key: name + '-head', x, y: Y - 14, d: 'M-6 -8L6 -8L0 0Z', fill: color }),
        ui.text({ key: name, x, y: Y - 32, textAnchor: 'middle', content: name, fontSize: 15, fontWeight: 700, fill: color, dominantBaseline: 'middle' }),
      ]; }),
      /*§M*/ui.when(() => step().ask !== undefined, () => [
        /*§L*/ui.rect({ key: 'ask-box', x: X + 250, y: 12, width: 130, height: 32, rx: 16, /*§M*/fill: () => (step().yes ? '#0284c7' : '#ea580c'), /*§E*/opacity: () => 1 - 0.7 * u() /*§L*/}),
        ui.text({ key: 'ask', x: X + 315, y: 28, textAnchor: 'middle', content: () => step().ask ?? '', fontSize: 14, fontWeight: 600, fill: '#ffffff', dominantBaseline: 'middle' }),
      ]),
      // Every call, under the part of memory it sorts.
      calls.map((c, i) => ui.rect({ key: 'call' + i, x: cell(c.lo), y: 214 + c.depth * 22, width: (c.hi - c.lo + 1) * W - 6, height: 16, rx: 5, /*§M*/fill: () => (k() < c.from ? '#f1f5f9' : k() < c.to ? '#0284c7' : '#bbf7d0'), /*§L*/stroke: '#cbd5e1', strokeWidth: 1 })),
      ui.rect({ key: 'code', x: 838, y: 90, width: 296, height: 196, rx: 10, fill: '#0f172a' }),
      ui.rect({ key: 'line', x: 844, /*§M*/y: between((s) => 100 + s.line * 26), /*§L*/width: 284, height: 25, rx: 5, fill: '#334155' }),
      CODE.map((c, i) => ui.text({ key: 'code' + i, x: 856 + 12 * (c.length - c.trimStart().length) / 2, y: 112 + i * 26, content: c.trimStart(), fontSize: 13, /*§M*/fill: () => (step().line === i ? '#fde68a' : '#cbd5e1'), /*§L*/dominantBaseline: 'middle' })),
      ui.text({ key: 'foot', x: X, y: 392, content: () => (step().pivot < 0 ? 'Sorted parts stay where they are.' : `Pivot ${first[step().pivot]}: what is no larger goes left of i.`), fontSize: 15, fill: '#334155', dominantBaseline: 'middle' }),
    /*§X*/],
  };
});
