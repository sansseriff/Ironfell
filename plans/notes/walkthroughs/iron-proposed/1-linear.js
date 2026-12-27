defineModel(({ at }, ui) => {
  const A = [7, 2, 11, 8, 6, 3, 9, 5], want = 9, steps = [], X = (i) => 60 + i * 62, Y = 120;
  const say = (i, note, found) => steps.push({ i, note, found });
  for (let i = 0; i < A.length; i++) {
    if (A[i] === want) { say(i, `Found ${want} at ${i}.`, true); break; }
    say(i, `Is ${A[i]} what we look for (${want})? No.`);
  }
  const draw = (s) => [
    A.map((v, i) => [
      ui.rect({ key: 'box' + i, x: X(i), y: Y, width: 52, height: 52, rx: 6, fill: s.i === i ? (s.found ? '@series-3' : '@series-2') : i < s.i ? '@muted' : '@ink-2' }),
      ui.text({ key: 'value' + i, x: X(i) + 26, y: Y + 26, content: String(v), textAnchor: 'middle', dominantBaseline: 'middle', fill: '@surface' }),
    ]),
    ui.text({ key: 'i', x: X(s.i) + 26, y: Y - 18, content: 'i ▾', textAnchor: 'middle', fill: '@series-1' }),
    ui.text({ key: 'note', x: 60, y: 230, content: s.note, fill: '@ink' }),
  ];
  return { outputs: { step: () => steps[Math.floor(at())], last: steps.length - 1 }, scene: ui.steps(steps, at, draw) }; /*!*/
});
