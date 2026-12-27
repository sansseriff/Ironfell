defineModel(({ at }, ui) => {
  const A = [7, 2, 11, 8, 6, 3, 9, 5], want = 9, steps = [], X = (i) => 60 + i * 62, Y = 120;
  const say = (i, note, found) => steps.push({ i, note, found });
  for (let i = 0; i < A.length; i++) {
    if (A[i] === want) { say(i, `Found ${want} at ${i}.`, true); break; }
    say(i, `Is ${A[i]} what we look for (${want})? No.`);
  }
  const k = ui.derived(() => Math.floor(at())), step = ui.derived(() => steps[k()]), next = ui.derived(() => steps[Math.min(k() + 1, steps.length - 1)]); /*!*/
  const u = ui.derived(() => { const f = Math.min(1, (at() - k()) / 0.6); return f * f * (3 - 2 * f); }); /*! !*/
  const between = (f) => () => f(step()) + (f(next()) - f(step())) * u();
  return {
    outputs: { step, last: steps.length - 1 },
    scene: [
      A.map((v, i) => [
        ui.rect({ key: 'box' + i, x: X(i), y: Y, width: 52, height: 52, rx: 6, fill: () => (step().i === i ? (step().found ? '@series-3' : '@series-2') : i < step().i ? '@muted' : '@ink-2') }),
        ui.text({ key: 'value' + i, x: X(i) + 26, y: Y + 26, content: String(v), textAnchor: 'middle', dominantBaseline: 'middle', fill: '@surface' }),
      ]),
      ui.text({ key: 'i', x: between((s) => X(s.i) + 26), /*!*/ y: Y - 18, content: 'i ▾', textAnchor: 'middle', fill: '@series-1' }),
      ui.text({ key: 'note', x: 60, y: 230, content: () => step().note, fill: '@ink' }),
    ],
  };
});
