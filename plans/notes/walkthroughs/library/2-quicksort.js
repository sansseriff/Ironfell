defineModel(({ at }, ui) => {
  const A = [7, 2, 11, 8, 6, 3, 12, 5, 9, 1].map((v, id) => ({ id, v })), stack = [], done = [], say = trace({ A, stack, done });
  let calls = 0;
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
  sort(0, A.length - 1);
  say('Sorted.');
  const draw = (s) => [
    row(ui, s.A, { range: [s.lo, s.hi], marks: { i: s.i, j: s.j }, role: ({ id }) => (s.done.includes(id) ? 'settled' : s.pivot === id ? 'pivot' : s.asked === id ? (s.yes ? 'compared' : 'refused') : 'idle') }),
    list(ui, s.stack, { at: [740, 320], up: true, text: (c) => `sort(${c.lo}, ${c.hi})`, role: (c, i) => (i === s.stack.length - 1 ? 'compared' : '@muted') }),
    note(ui, s.note, [60, 230]),
  ];
  return { outputs: { step: () => say.states[Math.floor(at())], last: say.states.length - 1 }, scene: steps(ui, say.states, at, draw) };
});
