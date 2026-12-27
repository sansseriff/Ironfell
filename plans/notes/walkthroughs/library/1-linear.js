defineModel(({ at }, ui) => {
  const A = [7, 2, 11, 8, 6, 3, 9, 5], want = 9, say = trace({ A });
  for (let i = 0; i < A.length; i++) {
    say(`Is ${A[i]} what we look for (${want})? ${A[i] === want ? 'Yes.' : 'No.'}`, { i, yes: A[i] === want });
    if (A[i] === want) break;
  }
  const draw = (s) => [
    row(ui, s.A, { marks: { i: s.i }, role: (c, i) => (i === s.i ? (s.yes ? 'settled' : 'refused') : i < s.i ? '@muted' : 'idle') }),
    note(ui, s.note, [60, 230]),
  ];
  return { outputs: { step: () => say.states[Math.floor(at())], last: say.states.length - 1 }, scene: steps(ui, say.states, at, draw) };
});
