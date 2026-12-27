// A board's layout, worked out once for the flat view, the table and the solid one.
defineModel(({ a }, ui) => {
  const pitch = ui.derived(() => 40 + 22 * a()), ROWS = 5, COLS = 14;
  const pads = ui.derived(() => Array.from({ length: ROWS * COLS }, (_, i) => { const r = Math.floor(i / COLS); return { x: 60 + (i % COLS + (r % 2) / 2) * pitch(), y: 60 + r * 56, r }; }));
  const vias = ui.derived(() => pads().map((p, i) => ({ x: p.x + pitch() / 2, y: p.y + 26 + 5 * Math.sin(i + pitch() / 6), ground: i % 5 === 0 })));
  const gaps = ui.derived(() => Array.from({ length: ROWS }, (_, r) => { let least = Infinity; for (let i = r * COLS; i < (r + 1) * COLS; i++) for (let j = Math.max(0, i - COLS - 1); j < Math.min(pads().length, i + COLS + 2); j++) least = Math.min(least, Math.hypot(vias()[i].x - pads()[j].x, vias()[i].y - pads()[j].y) - 19); return least; }));
  return { outputs: { pads, vias, gaps, pitch } };
});
