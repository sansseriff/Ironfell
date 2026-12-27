// Merge sort from the bottom up. Values are moved from the array into a second stretch of memory, the smaller of two heads
// each time, and the two stretches change places after each pass.
/*§X*/defineModel(({ a }, ui) => {
  /*§A*/const first = [38, 27, 43, 3, 9, 82, 10, 64, 21, 55, 17, 70, 5, 31, 48, 12], n = first.length/*§L*/, W = 64, X = 66, top = 96, low = 262;
  /*§R*/const steps = [];
  /*§R*/let where = first.map((_, i) => [0, i]), /*§A*/row = 0, order = first.map((_, i) => i), /*§R*/reads = 0, writes = 0;
  const say = (o) => steps.push({ where: where.map((w) => [...w]), row, reads, writes, ...o });
  say({ size: 1, lo: 0, hi: 0, note: 'Runs of 1 are sorted already.' });
  /*§A*/for (let size = 1; size < n; size *= 2) {
    const out = [];
    for (let lo = 0; lo < n; lo += 2 * size) {
      const mid = Math.min(lo + size, n), hi = Math.min(lo + 2 * size, n);
      let i = lo, j = mid;
      while (i < mid || j < hi) {
        const left = j >= hi || (i < mid && first[order[i]] <= first[order[j]]), id = left ? order[i] : order[j];
        /*§R*/if (i < mid && j < hi) reads += 2;
        say({ size, lo, hi, heads: [i < mid ? order[i] : -1, j < hi ? order[j] : -1], take: id, note: i < mid && j < hi ? `${first[order[i]]} or ${first[order[j]]}? Take ${first[id]}.` : `The rest follows: ${first[id]}.` });
        /*§R*/where = where.map((w, m) => (m === id ? [1 - row, out.length] : w)); writes++;
        /*§A*/out.push(id); if (left) i++; else j++;
      }
    }
    order = out; row = 1 - row;
  }
  /*§R*/say({ size: n, lo: 0, hi: n, note: 'One run: sorted.' });
  /*§E*/const now = ui.derived(() => a() * (steps.length - 1)), k = ui.derived(() => Math.floor(now())), step = ui.derived(() => steps[k()]), next = ui.derived(() => steps[Math.min(k() + 1, steps.length - 1)]);
  const u = ui.derived(() => { const f = Math.min(1, (now() - k()) * 1.4); return f * f * (3 - 2 * f); })/*§L*/, Yof = (r) => (r ? low : top);
  /*§X*/return { scene: [
    /*§L*/ui.text({ key: 'title', x: X, y: 28, content: 'Merge sort', fontSize: 24, fontWeight: 700, fill: '#0f172a', dominantBaseline: 'middle' }),
    ui.text({ key: 'count', x: X + n * W - 4, y: 28, textAnchor: 'end', content: () => `${step().reads} values compared · ${step().writes} moved`, fontSize: 14, fill: '#475569', dominantBaseline: 'middle' }),
    [['array', top], ['scratch', low]].map(([name, y], r) => [
      ui.text({ key: name, x: X, y: y - 16, content: name, fontSize: 13, fontWeight: 600, /*§M*/fill: () => (step().row === r ? '#0f172a' : '#94a3b8'), /*§L*/dominantBaseline: 'middle' }),
      first.map((_, i) => ui.rect({ key: name + i, x: X + i * W, y, width: W - 6, height: 54, rx: 6, fill: '#f8fafc', stroke: '#cbd5e1', strokeWidth: 1.5 })),
      first.map((_, i) => ui.text({ key: name + '-at' + i, x: X + i * W + W / 2 - 3, y: y + 68, textAnchor: 'middle', content: '0x' + (r * 64 + i * 4).toString(16).padStart(2, '0'), fontSize: 10, fill: '#94a3b8', dominantBaseline: 'middle' })),
    ]),
    // The two runs being merged.
    ui.rect({ key: 'runs', /*§M*/x: () => X + step().lo * W - 5, y: () => Yof(step().row) - 5, width: () => Math.max(0, (step().hi - step().lo) * W + 4), /*§L*/height: 64, rx: 9, fill: 'none', stroke: '#0284c7', strokeWidth: 2 }),
    /*§M*/first.map((v, id) => {
      /*§E*/const p = ui.derived(() => { const [r, i] = step().where[id], [s, j] = next().where[id], f = u(); return [X + (i + (j - i) * f) * W + W / 2 - 3, Yof(r) + (Yof(s) - Yof(r)) * f + 27]; });
      /*§M*/const color = () => (step().take === id ? '#16a34a' : step().heads?.includes(id) ? '#ea580c' : '#1d4ed8');
      /*§L*/return [
        ui.rect({ key: 'box' + id, x: () => p()[0] - 24, y: () => p()[1] - 21, width: 48, height: 42, rx: 6, fill: color }),
        ui.text({ key: 'value' + id, x: () => p()[0], y: () => p()[1], textAnchor: 'middle', content: String(v), fontSize: 17, fontWeight: 700, fill: '#ffffff', dominantBaseline: 'middle' }),
      ];
    }),
    ui.text({ key: 'note', x: X, y: 392, content: () => step().note, fontSize: 16, fill: '#334155', dominantBaseline: 'middle' }),
    ui.text({ key: 'size', x: X + n * W - 4, y: 392, textAnchor: 'end', content: () => `runs of ${step().size}`, fontSize: 14, fill: '#64748b', dominantBaseline: 'middle' }),
  /*§X*/] };
});
