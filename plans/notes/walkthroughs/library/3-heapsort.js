defineModel(({ at }, ui) => {
  const A = [4, 10, 3, 5, 1, 8, 7, 9].map((v, id) => ({ id, v })), n = A.length, say = trace({ A });
  let size = n;
  const swap = (a, b) => { [A[a], A[b]] = [A[b], A[a]]; };
  const sift = (i) => {
    for (;;) {
      const l = 2 * i + 1, r = l + 1;
      if (l >= size) return;
      const c = r < size && A[r].v > A[l].v ? r : l;
      say(`Is ${A[c].v}, the larger child, over ${A[i].v}?`, { size, parent: A[i].id, child: A[c].id });
      if (A[c].v <= A[i].v) return;
      swap(i, c);
      i = c;
    }
  };
  for (let i = (n >> 1) - 1; i >= 0; i--) sift(i);
  while (size > 1) {
    say(`${A[0].v} is the largest: it goes last.`, { size, child: A[0].id });
    swap(0, size - 1);
    say(`${A[size - 1].v} is settled: it leaves the tree.`, { size });
    size--;
    sift(0);
  }
  say('Sorted.', { size: 0 });
  const draw = (s) => {
    const role = ({ id }, i) => (s.parent === id ? 'refused' : s.child === id ? 'compared' : i >= s.size ? 'settled' : 'idle');
    return [row(ui, s.A, { at: [60, 70], role }), heap(ui, s.A, s.size, { role }), note(ui, s.note, [60, 30])];
  };
  return { outputs: { step: () => say.states[Math.floor(at())], last: say.states.length - 1 }, scene: steps(ui, say.states, at, draw) };
});
