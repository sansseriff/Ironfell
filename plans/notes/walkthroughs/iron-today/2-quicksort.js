defineModel(({ at }, ui) => {
  const first = [7, 2, 11, 8, 6, 3, 12, 5, 9, 1], n = first.length, X = (i) => 60 + i * 62, Y = 120;
  const A = first.map((v, id) => ({ id, v })), stack = [], done = [], steps = [];
  let calls = 0;
  const say = (note, now = {}) => steps.push(structuredClone({ note, A, stack, done, ...now }));
  const swap = (a, b) => { [A[a], A[b]] = [A[b], A[a]]; };
  const sort = (lo, hi) => {
    if (lo > hi) return;
    stack.push({ id: calls++, lo, hi });
    if (lo === hi) { done.push(A[lo].id); say('One value is sorted.', { lo, hi }); stack.pop(); return; }
    const pivot = A[hi];
    let i = lo;
    say(`The pivot is ${pivot.v}.`, { lo, hi, i, j: lo, pivot: pivot.id });
    for (let j = lo; j < hi; j++) {
      const { id, v } = A[j], yes = v <= pivot.v;
      say(`${v} ≤ ${pivot.v}? ${yes ? 'Yes: it goes left.' : 'No: it stays.'}`, { lo, hi, i, j, pivot: pivot.id, asked: id, yes });
      if (yes) { swap(i, j); i++; say(`${v} is left of i.`, { lo, hi, i, j, pivot: pivot.id }); }
    }
    swap(i, hi); done.push(pivot.id);
    say(`${pivot.v} goes between them.`, { lo, hi });
    sort(lo, i - 1);
    sort(i + 1, hi);
    stack.pop();
  };
  sort(0, n - 1);
  say('Sorted.');
  const k = ui.derived(() => Math.floor(at())), step = ui.derived(() => steps[k()]), next = ui.derived(() => steps[Math.min(k() + 1, steps.length - 1)]); /*!*/
  const u = ui.derived(() => { const f = Math.min(1, (at() - k()) / 0.6); return f * f * (3 - 2 * f); }); /*! !*/
  /** A number that may not be there in one of the two states: it stands where it is known. */
  const between = (f) => () => { const a = f(step()), b = f(next()); return a === undefined ? b ?? 0 : a + ((b ?? a) - a) * u(); }; /*!*/
  const there = (f) => () => (f(step()) ? 1 : 0) + ((f(next()) ? 1 : 0) - (f(step()) ? 1 : 0)) * u(); /*!*/
  return {
    outputs: { step, last: steps.length - 1 },
    scene: [
      ui.rect({ key: 'range', x: between((s) => s.lo !== undefined ? X(s.lo) - 6 : undefined), /*!*/ y: Y - 6, width: between((s) => s.lo !== undefined ? (s.hi - s.lo + 1) * 62 + 2 : undefined), /*!*/ height: 64, rx: 9, fill: '@grid', opacity: there((s) => s.lo !== undefined) /*!*/ }),
      first.map((v, id) => {
        const from = ui.derived(() => step().A.findIndex((c) => c.id === id)), to = ui.derived(() => next().A.findIndex((c) => c.id === id)); /*!*/
        const x = () => X(from() + (to() - from()) * u()), y = () => Y - Math.sin(Math.PI * u()) * Math.sign(to() - from()) * Math.min(48, Math.abs(to() - from()) * 62 / 4); /*! !*/
        return [
          ui.rect({ key: 'box' + id, x, y, width: 52, height: 52, rx: 6, fill: () => { const s = step(); return s.done.includes(id) ? '@series-3' : s.pivot === id ? '@series-4' : s.asked === id ? (s.yes ? '@series-1' : '@series-2') : '@ink-2'; } }),
          ui.text({ key: 'value' + id, x: () => x() + 26, y: () => y() + 26, content: String(v), textAnchor: 'middle', dominantBaseline: 'middle', fill: '@surface' }),
        ];
      }),
      ['i', 'j'].map((c, m) => ui.text({ key: c, x: between((s) => s[c] === undefined ? undefined : X(s[c]) + 18 + 16 * m), /*!*/ y: Y - 18, content: c + ' ▾', textAnchor: 'middle', fill: m ? '@series-2' : '@series-1', opacity: there((s) => s[c] !== undefined) /*!*/ })),
      ui.each(() => [...step().stack, ...next().stack.filter((c) => !step().stack.some((d) => d.id === c.id))], /*!*/ (c) => c.id, (c, key) => {
        const depth = () => { const i = step().stack.findIndex((d) => d.id === c().id); return i < 0 ? next().stack.findIndex((d) => d.id === c().id) : i; }; /*!*/
        const opacity = there((s) => s.stack.some((d) => d.id === c().id)); /*!*/
        return [
          ui.rect({ key: 'call' + key, x: 740, y: () => 320 - depth() * 30, width: 150, height: 26, rx: 5, fill: () => (step().stack.at(-1)?.id === c().id ? '@series-1' : '@muted'), opacity }),
          ui.text({ key: 'args' + key, x: 815, y: () => 333 - depth() * 30, content: () => `sort(${c().lo}, ${c().hi})`, textAnchor: 'middle', dominantBaseline: 'middle', fill: '@surface', opacity }),
        ];
      }),
      ui.text({ key: 'note', x: 60, y: 230, content: () => step().note, fill: '@ink' }),
    ],
  };
});
