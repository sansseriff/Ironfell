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
  const draw = (s) => [
    s.lo !== undefined && ui.rect({ key: 'range', x: X(s.lo) - 6, y: Y - 6, width: (s.hi - s.lo + 1) * 62 + 2, height: 64, rx: 9, fill: '@grid' }),
    s.A.map(({ id, v }, i) => [
      ui.rect({ key: 'box' + id, x: X(i), y: Y, pass: true, /*!*/ width: 52, height: 52, rx: 6, fill: s.done.includes(id) ? '@series-3' : s.pivot === id ? '@series-4' : s.asked === id ? (s.yes ? '@series-1' : '@series-2') : '@ink-2' }),
      ui.text({ key: 'value' + id, x: X(i) + 26, y: Y + 26, pass: true, content: String(v), textAnchor: 'middle', dominantBaseline: 'middle', fill: '@surface' }),
    ]),
    ['i', 'j'].map((c, m) => s[c] !== undefined && ui.text({ key: c, x: X(s[c]) + 18 + 16 * m, y: Y - 18, content: c + ' ▾', textAnchor: 'middle', fill: m ? '@series-2' : '@series-1' })),
    s.stack.map(({ id, lo, hi }, i) => [
      ui.rect({ key: 'call' + id, x: 740, y: 320 - i * 30, width: 150, height: 26, rx: 5, fill: i === s.stack.length - 1 ? '@series-1' : '@muted' }),
      ui.text({ key: 'args' + id, x: 815, y: 333 - i * 30, content: `sort(${lo}, ${hi})`, textAnchor: 'middle', dominantBaseline: 'middle', fill: '@surface' }),
    ]),
    ui.text({ key: 'note', x: 60, y: 230, content: s.note, fill: '@ink' }),
  ];
  return { outputs: { step: () => steps[Math.floor(at())], last: steps.length - 1 }, scene: ui.steps(steps, at, draw) }; /*!*/
});
