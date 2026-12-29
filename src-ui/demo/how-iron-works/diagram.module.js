// diagram: blocks with rows, in lanes, joined by links that go round the blocks, and what happens in it, step by step.
//   const d = diagram(ui, { blocks, links, places, room }, { steps, at, place, press: 'about' });
//   return { outputs: { … }, scene: [d.scene, …] };
// blocks  [{ id, name, line, holds: { row: text } }]            a name, a line of what it is, its rows. '▦' at the end of a row is drawn
// links   [[from, to, 'both'?]]                                 routed here; name no points
// places  { web: { lanes, at, missing? }, … }                   lanes [{ id, name, line, foot?, box: [x, y, w, h], head?: how wide its words are }]; at { block: [x, y, w] }; missing [block]: drawn, but not there
// room    { block: n }                                          how many rows to leave it room for; without it, those it holds
// steps   a signal, or a list, of what holds in each step:      { rows: { block: { row: text } }, marked: ['block.row'], lit: [block], go?: [block, block, …], packet?, tag? }
//         `story` makes them, or your own code. go: the blocks that a packet goes through, over links that are there; tag: a word on the block at work
// at      a signal: how far along. 0 is steps[0]; from 2 to 3 the third step happens: its packet leaves, and what it reaches changes
// place   a signal, the name of a place. The blocks go there in `glide` seconds, and the links with them
// area    [left, top, right, bottom]: links stay in it
// press   the action to call when a block is pressed; `pressed` of what the action gets is the block
// It gives { scene, layout: () => ({ blocks: { id: { x, y, w, h } }, links }), packet: () => { from, to, x, y, w, h } or null, there: () => the place where the blocks are, once they have come, pressed }.
import { steps as moved } from 'std:motion';

const NAME = 17, WORDS = 13, ROW = 25, PAD = 12, SAID = { fontSize: WORDS, fontWeight: 500 };
const clamp = (x) => Math.min(1, Math.max(0, x)), smooth = (t) => t * t * (3 - 2 * t), mix = (a, b, u) => a + (b - a) * u, mixAll = (a, b, u) => a.map((x, i) => mix(x, b[i], u));

/** `text` in lines no wider than `width`. */
export const wrap = (ui, text, width, font = { fontSize: WORDS }) => text.split(' ').reduce((lines, word) => {
  const longer = lines.length ? `${lines.at(-1)} ${word}` : word;
  return lines.length && ui.measure(longer, font).width <= width ? [...lines.slice(0, -1), longer] : [...lines, word];
}, []);

/** Links from block to block, up, down and across, that keep clear of the blocks, of `words` and of each other: a path of least cost over a grid. */
export const routes = (blocks, links, words, [left, top, right, bottom]) => {
  const G = 12, cols = Math.floor(right / G) + 1, rows = Math.floor(bottom / G) + 1, X0 = Math.ceil(left / G), Y0 = Math.ceil(top / G), n = cols * rows, cost = new Float64Array(n).fill(1), used = [new Uint8Array(n), new Uint8Array(n)];
  const each = ({ x, y, w, h }, by, f) => { for (let j = Math.max(0, Math.ceil((y - by) / G)); j <= Math.min(rows - 1, (y + h + by) / G); j++) for (let i = Math.max(0, Math.ceil((x - by) / G)); i <= Math.min(cols - 1, (x + w + by) / G); i++) f(j * cols + i); };
  // Close to a block or to words there is little room for a packet.
  for (const b of Object.values(blocks)) { each(b, 36, (c) => { cost[c] += 1.5; }); each(b, 64, (c) => { cost[c] += 1.5; }); }
  for (const b of words) { each(b, 6, (c) => { cost[c] += 25; }); each(b, 56, (c) => { cost[c] += 1; }); }
  for (const b of Object.values(blocks)) each(b, 9, (c) => { cost[c] = Infinity; });
  // Where a link may leave a block: each line of the grid that meets a side, and what it costs not to be in the middle of it.
  const ports = ({ x, y, w, h }) => {
    const out = [], side = (from, to, make) => { for (let k = Math.ceil((from + 14) / G); k * G <= to - 14; k++) make(k, Math.abs(k * G - (from + to) / 2) / G * 0.6); };
    side(x, x + w, (i, c) => out.push([i, Math.ceil((y - 9) / G) - 1, 1, i * G, y, c], [i, Math.floor((y + h + 9) / G) + 1, 1, i * G, y + h, c]));
    side(y, y + h, (j, c) => out.push([Math.ceil((x - 9) / G) - 1, j, 0, x, j * G, c], [Math.floor((x + w + 9) / G) + 1, j, 0, x + w, j * G, c]));
    return out.filter(([i, j]) => i >= X0 && j >= Y0 && i < cols && j < rows && cost[j * cols + i] < Infinity);
  };
  const mark = (route, by) => route.cells.forEach(([c, way]) => { used[way][c] += by; });
  const find = ([from, to]) => {
    // A state is a cell and the way it was come to: 0 across, 1 up or down.
    const best = new Float64Array(2 * n).fill(Infinity), back = new Int32Array(2 * n).fill(-1), ends = new Map(), starts = new Map(), heap = [], b = blocks[to], [gx, gy] = [(b.x + b.w / 2) / G, (b.y + b.h / 2) / G];
    const near = (i, j) => Math.max(0, Math.abs(i - gx) - b.w / 2 / G) + Math.max(0, Math.abs(j - gy) - b.h / 2 / G);
    const push = (s, c, f) => { let k = heap.length; heap.push([f, s, c]); while (k && heap[(k - 1) >> 1][0] > f) { heap[k] = heap[(k - 1) >> 1]; k = (k - 1) >> 1; } heap[k] = [f, s, c]; };
    const pop = () => { const top = heap[0], last = heap.pop(); if (heap.length) { let k = 0; for (;;) { let c = 2 * k + 1; if (c >= heap.length) break; if (c + 1 < heap.length && heap[c + 1][0] < heap[c][0]) c++; if (heap[c][0] >= last[0]) break; heap[k] = heap[c]; k = c; } heap[k] = last; } return top; };
    const crowd = (c, way) => { const step = way ? 1 : cols; return 14 * (used[way][c] + (used[way][c - step] ?? 0) + (used[way][c + step] ?? 0)) + 5 * used[1 - way][c]; };
    for (const p of ports(b)) ends.set(2 * (p[1] * cols + p[0]) + p[2], p);
    for (const p of ports(blocks[from])) { const s = 2 * (p[1] * cols + p[0]) + p[2], c = p[5] + crowd(s >> 1, p[2]); if (c < best[s]) { best[s] = c; starts.set(s, p); push(s, c, c + near(p[0], p[1])); } }
    for (let end = -1, least = Infinity; heap.length;) {
      const [f, s, c] = pop();
      if (f >= least) {
        const cells = []; for (let t = end; t >= 0; t = back[t]) cells.unshift([t >> 1, t & 1]);
        const at = ([c]) => [(c % cols) * G, Math.floor(c / cols) * G], A = starts.get(2 * cells[0][0] + cells[0][1]), B = ends.get(end), all = [[A[3], A[4]], ...cells.map(at), [B[3], B[4]]];
        return { from, to, cells, points: all.filter(([x, y], k) => !k || k === all.length - 1 || !((x === all[k - 1][0] && x === all[k + 1][0]) || (y === all[k - 1][1] && y === all[k + 1][1]))) };
      }
      if (c > best[s]) continue;
      if (ends.has(s) && c + ends.get(s)[5] < least) { least = c + ends.get(s)[5]; end = s; }
      const cell = s >> 1, way = s & 1, i = cell % cols, j = (cell - i) / cols;
      for (const [di, dj] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) {
        const x = i + di, y = j + dj, to = y * cols + x, turn = dj ? 1 : 0; if (x < X0 || y < Y0 || x >= cols || y >= rows || cost[to] === Infinity) continue;
        const next = c + cost[to] + (turn === way ? 0 : 7) + crowd(to, turn); if (next < best[2 * to + turn]) { best[2 * to + turn] = next; back[2 * to + turn] = s; push(2 * to + turn, next, next + near(x, y)); }
      }
      if (!heap.length && end >= 0) heap.push([Infinity, s, c]);
    }
    throw new Error(`no way from ${from} to ${to}`);
  };
  // Each once, and then each again, now that it is known where the others go.
  const found = links.map((l) => { const r = find(l); mark(r, 1); return r; });
  return found.map((r, k) => { mark(r, -1); const again = find(links[k]); mark(again, 1); return again; }).map(({ from, to, points }) => ({ from, to, points }));
};

const lengths = (points) => points.reduce((sum, p, k) => [...sum, k ? sum[k - 1] + Math.hypot(p[0] - points[k - 1][0], p[1] - points[k - 1][1]) : 0], []);
/** The point so far along a line, in px. */
const along = (points, d, sum = lengths(points)) => { const k = Math.max(1, sum.findIndex((s) => s >= d)), i = d >= sum.at(-1) ? points.length - 1 : k, L = sum[i] - sum[i - 1]; return mixAll(points[i - 1], points[i], L ? clamp((d - sum[i - 1]) / L) : 0); };
/** A line on its way from one to another, with the corners of both. */
const between = (a, b, u) => {
  if (u === 0 || u === 1) return u ? b : a;
  const [A, B] = [lengths(a), lengths(b)], at = [...new Set([...A.map((s) => s / A.at(-1)), ...B.map((s) => s / B.at(-1))])].sort((x, y) => x - y);
  return at.map((t) => mixAll(along(a, t * A.at(-1), A), along(b, t * B.at(-1), B), u));
};
/** Its path, with round corners. */
const path = (points, r = 8) => points.map((p, k) => {
  if (!k || k === points.length - 1) return `${k ? 'L' : 'M'}${p.join(' ')}`;
  const near = (q) => { const L = Math.hypot(q[0] - p[0], q[1] - p[1]) || 1; return mixAll(p, q, Math.min(r, L / 2) / L).join(' '); };
  return `L${near(points[k - 1])}Q${p.join(' ')} ${near(points[k + 1])}`;
}).join('');
const head = (points, size) => { const [x, y] = points.at(-1), [a, b] = points.at(-2), t = Math.atan2(y - b, x - a), at = (q) => `${x - size * Math.cos(t + q)} ${y - size * Math.sin(t + q)}`; return `M${x} ${y}L${at(0.45)}L${at(-0.45)}Z`; };
/** A packet's text in one line, or in two if it is long. */
const label = (text) => { const cut = text.length > 17 ? text.search(/[:,] /) + 1 : 0; return cut ? [text.slice(0, cut), text.slice(cut + 1)] : [text]; };
const packetSize = (ui, text) => { const lines = text ? label(text) : []; return text ? { lines, w: Math.max(...lines.map((l) => ui.measure(l, SAID).width)) + 20, h: lines.length * 17 + 8 } : { lines, w: 12, h: 12 }; };

export const diagram = (ui, { blocks, links, places, room = {} }, { steps, at, place, press, area = [24, 52, 1580, 760], glide = 0.9 }) => {
  const all = typeof steps === 'function' ? steps : () => steps, byId = Object.fromEntries(blocks.map((b) => [b.id, b])), plans = {};
  /** Where everything is in a place: worked out once, when it is first asked for. */
  const plan = (name) => plans[name] ??= (() => {
    const p = places[name], where = {}, lanes = p.lanes.map((l) => {
      const [x, y, w, h] = l.box, lines = wrap(ui, l.line, (l.head ?? w) - 28), foot = l.foot ? wrap(ui, l.foot, w - 28) : [];
      return { ...l, box: l.box, lines, foot, words: [{ x: x + 14, y: y + 10, w: Math.max(...lines.map((t) => ui.measure(t, { fontSize: WORDS }).width)), h: 20 + 17 * lines.length }, ...(foot.length ? [{ x: x + 14, y: y + h - 12 - 17 * foot.length, w: w - 28, h: 17 * foot.length }] : [])] };
    });
    for (const b of blocks) { const [x, y, w] = p.at[b.id], lines = wrap(ui, b.line, w - 2 * PAD), top = 38 + 17 * lines.length, n = room[b.id] ?? Object.keys(b.holds ?? {}).length; where[b.id] = { x, y, w, h: top + (n ? 6 + ROW * n + 6 : 8), lines, top: top + 6 }; }
    return { lanes, blocks: where, links: routes(where, links, lanes.flatMap((l) => l.words), area), missing: new Set(p.missing) };
  })();

  // Between two places: from where it was to where it is to be. It moves only then.
  const from = ui.state(ui.untrack(place)), gone = ui.state(1), to = ui.derived(place), way = ui.derived(() => from() === to() ? 1 : smooth(gone()));
  ui.tick((dt) => { const next = Math.min(1, (gone() === 1 ? 0 : gone()) + dt / glide); if (next === 1) from.set(to()); gone.set(next); }, { while: () => from() !== to() });
  const u = ui.derived(() => from() === to() ? 1 : gone() === 1 ? 0 : way());
  const layout = ui.derived(() => {
    const a = plan(from()), b = plan(to()), t = u(); if (t === 1) return b;
    return { missing: t < 0.5 ? a.missing : b.missing, blocks: Object.fromEntries(blocks.map(({ id }) => { const [p, q] = [a.blocks[id], b.blocks[id]]; return [id, { ...(t < 0.5 ? p : q), ...Object.fromEntries(['x', 'y', 'w', 'h', 'top'].map((k) => [k, mix(p[k], q[k], t)])) }]; })),
      links: b.links.map((l, k) => ({ ...l, points: between(a.links[k].points, l.points, t) })), lanes: b.lanes.map((l) => { const was = a.lanes.find((m) => m.id === l.id) ?? l; return { ...(t < 0.5 ? was : l), box: mixAll(was.box, l.box, t) }; }) };
  });
  /** The line from one block to the next, whichever way its link was written. */
  const leg = (a, b) => { const l = layout().links.find((l) => (l.from === a && l.to === b) || (l.from === b && l.to === a)); if (!l) throw new Error(`no link between ${a} and ${b}`); return l.from === a ? l.points : [...l.points].reverse(); };
  const legs = (go) => go.slice(1).map((id, k) => [go[k], id]);

  // Colours of the theme's that every document has, and what lies between them. `moved` keeps a picture, so they come with each.
  const tones = ui.derived(() => ({ lane: ui.mix('@surface', '@grid', 0.55), work: ui.mix('@surface', '@accent', 0.1), row: ui.mix('@surface', '@grid', 0.6), mark: ui.mix('@surface', '@series-2', 0.2) }));
  /** A step's packet: its size, its way, and how far along that it goes, so that it is clear of the block it left and of the one it goes to. */
  const trip = ({ go, packet }) => {
    const size = packetSize(ui, packet), parts = legs(go).map(([a, b]) => leg(a, b)), points = parts.flat(), sum = lengths(points), L = sum.at(-1), ends = [go[0], go.at(-1)].map((id) => layout().blocks[id]);
    const hit = (d, { x, y, w, h }) => { const [X, Y] = along(points, d, sum); return Math.abs(X - x - w / 2) < (size.w + w) / 2 + 6 && Math.abs(Y - y - h / 2) < (size.h + h) / 2 + 6; };
    let a = 0, b = L, n = 0; while (a < L / 2 && hit(a, ends[0])) a += 2; while (b > L / 2 && hit(b, ends[1])) b -= 2;
    return { ...size, points, sum, a: Math.min(a, b), b, reached: parts.slice(0, -1).map((part) => sum[(n += part.length) - 1]) };
  };
  // A step has a picture for each block its packet has reached, the first at once: that block is lit then, and says what is new in it. `moved`
  // goes from one to the next. `when` tells at which part of the step the next one begins. One that stays in a block has two.
  const LEAVES = 0.08, comes = (s) => s.go?.length > 2 ? 0.8 : 0.62, unsmooth = (x) => 0.5 - Math.sin(Math.asin(1 - 2 * clamp(x)) / 3);
  const film = ui.derived(() => {
    const l = { ...layout(), tones: tones() }, pictures = [{ ...all()[0], l }], when = [[]];
    all().slice(1).forEach((s, k) => {
      const go = s.go ?? s.lit, t = s.go && trip(s), last = Math.max(1, go.length - 1), was = all()[k];
      when.push([{ f: 0, picture: pictures.length - 1 }, ...(t ? t.reached.map((d) => LEAVES + (comes(s) - LEAVES) * unsmooth((d - t.a) / (t.b - t.a || 1))) : []), comes(s), 1].map((f, j) => j ? { f, picture: pictures.length - 1 + j } : f));
      for (let j = 0; j <= last; j++) {
        const lit = s.go ? go.slice(0, j + 1) : s.lit, marked = s.marked.filter((m) => j === last || (s.go && lit.includes(m.split('.')[0])));
        // What the step before says once it is over: its `3 → 4` is a 4.
        const rows = Object.fromEntries(Object.entries(s.rows).map(([block, rows]) => [block, Object.fromEntries(Object.entries(rows).flatMap(([row, now]) => { const key = `${block}.${row}`, t = !s.marked.includes(key) || marked.includes(key) ? now : was.rows[block]?.[row]; return t === undefined ? [] : [[row, t]]; }))]));
        pictures.push({ ...s, rows, marked, lit, l });
      }
    });
    return { pictures, when };
  });
  const last = ui.derived(() => all().length - 1), p = ui.derived(() => Math.min(last(), Math.max(0, at()))), now = ui.derived(() => Math.max(1, Math.ceil(p()))), f = ui.derived(() => p() - now() + 1);
  const picture = ui.derived(() => { const w = film().when[now()], i = Math.max(1, w.findIndex((x) => x.f >= f())), [a, b] = [w[i - 1], w[i]]; return a.picture + (f() - a.f) / (b.f - a.f || 1); });

  const wide = (text, fontWeight = 500) => ui.measure(text, { fontSize: WORDS, fontWeight }).width;
  const text = (key, x, y, content, props) => ui.text({ key, x, y, content, fontSize: WORDS, fill: '@ink-2', dominantBaseline: 'middle', ...props });
  const ground = ({ l, go = [] }) => [
    l.lanes.map(({ id, name, lines, foot, box: [x, y, width, height] }) => [
      ui.rect({ key: `lane-${id}`, x, y, width, height, rx: 12, fill: l.tones.lane, stroke: '@grid', strokeWidth: 1 }), text(`lane-name-${id}`, x + 14, y + 19, name, { fontSize: 14, fontWeight: 600 }),
      lines.map((t, k) => text(`lane-line-${id}-${k}`, x + 14, y + 38 + 17 * k, t, { fill: '@muted' })), foot.map((t, k) => text(`lane-foot-${id}-${k}`, x + 14, y + height - 12 - 17 * (foot.length - k - 0.5), t, { fill: '@muted' })),
    ]),
    l.links.map(({ from, to, points }, k) => { const off = l.missing.has(from) || l.missing.has(to), opacity = off ? 0.5 : 1, both = links[k][2] === 'both'; return [
      ui.path({ key: `link-${from}-${to}`, d: path(points), fill: 'none', stroke: '@axis', strokeWidth: 1.5, opacity, strokeDasharray: off ? '4 4' : '' }), ui.path({ key: `head-${from}-${to}`, d: head(points, 9) + (both ? head([...points].reverse(), 9) : ''), fill: '@axis', stroke: 'none', opacity })]; }),
    // A packet may go the same way twice.
    legs(go).filter(([a, b], k, all) => all.findIndex((l) => l[0] === a && l[1] === b) === k).map(([a, b]) => { const points = leg(a, b); return [ui.path({ key: `lit-${a}-${b}`, d: path(points), fill: 'none', stroke: '@accent', strokeWidth: 2.5 }), ui.path({ key: `lit-head-${a}-${b}`, d: head(points, 11), fill: '@accent', stroke: 'none' })]; }),
  ];
  const figures = ({ l, rows, marked, lit, tag }) => blocks.map(({ id, name }) => {
    const { x, y, w, h, lines, top } = l.blocks[id], off = l.missing.has(id), on = lit.includes(id), inner = w - 2 * PAD, quiet = off ? { opacity: 0.55 } : {};
    return [
      ui.rect({ key: `block-${id}`, x, y, width: w, height: h, rx: 8, fill: on ? l.tones.work : '@surface', stroke: on ? '@accent' : '@axis', strokeWidth: on ? 2 : 1, strokeDasharray: off ? '5 4' : '' }),
      text(`name-${id}`, x + PAD, y + 21, name, { fontSize: NAME, fontWeight: 600, fill: on ? '@accent' : '@ink', ...quiet }), lines.map((t, k) => text(`line-${id}-${k}`, x + PAD, y + 43 + 17 * k, t, { fill: '@muted', ...quiet })),
      tag && on && [ui.rect({ key: `tag-${id}`, x: x + w - PAD - wide(tag) - 16, y: y + 10, width: wide(tag) + 16, height: 22, rx: 11, fill: '@accent' }), text(`tag-text-${id}`, x + w - PAD - 8, y + 21, tag, { textAnchor: 'end', fill: '@surface' })],
      !off && Object.entries(rows[id] ?? {}).map(([row, t], k) => {
        const Y = y + top + ROW * k, yes = marked.includes(`${id}.${row}`), grid = t.endsWith('▦'), said = grid ? t.slice(0, -2) : t, X = x + PAD + 8 + wide(said, yes ? 600 : 500) + 8, ink = yes ? '@ink' : '@ink-2';
        return [
          ui.rect({ key: `row-${id}-${row}`, x: x + PAD, y: Y, width: inner, height: ROW - 3, rx: 4, fill: yes ? l.tones.mark : on ? '@surface' : l.tones.row }), yes && ui.rect({ key: `mark-${id}-${row}`, x: x + PAD, y: Y, width: 3, height: ROW - 3, rx: 1, fill: '@series-2' }),
          text(`text-${id}-${row}`, x + PAD + 8, Y + 11, said, { fill: ink, fontWeight: yes ? 600 : 500 }), grid && ui.path({ key: `bytes-${id}-${row}`, d: [0, 1, 2, 3].map((i) => `M${X + 4 * i} ${Y + 5}v12M${X} ${Y + 5 + 4 * i}h12`).join(''), fill: 'none', stroke: ink, strokeWidth: 1 }),
        ];
      }),
    ];
  });

  /** The packet of step k, `f` through it. */
  const trips = ui.derived(() => all().map((s) => s.go && trip(s)));
  const packet = (k, f) => {
    const s = all()[k], t = trips()[k]; if (!t) return null;
    const [x, y] = along(t.points, mix(t.a, t.b, smooth(clamp((f - LEAVES) / (comes(s) - LEAVES)))), t.sum);
    return { from: s.go[0], to: s.go.at(-1), x, y, w: t.w, h: t.h, lines: t.lines };
  };
  // A thing that goes along a line is no matter of two pictures, so it is drawn here. The one before it fades as it leaves.
  const going = (key, which, shown) => {
    const it = ui.derived(which), n = (f, none = 0) => () => it() ? f(it()) : none, words = (k) => ui.text({ key: `${key}-text-${k}`, x: n((q) => q.x), y: n((q) => q.y + (k - (q.lines.length - 1) / 2) * 17), content: n((q) => q.lines[k] ?? '', ''), ...SAID, fill: '@surface', textAnchor: 'middle', dominantBaseline: 'middle', opacity: shown, inert: true });
    return ui.when(() => !!it() && shown() > 0, () => [ui.rect({ key, x: n((q) => q.x - q.w / 2), y: n((q) => q.y - q.h / 2), width: n((q) => q.w), height: n((q) => q.h), rx: 6, fill: '@accent', stroke: '@surface', strokeWidth: 2, opacity: shown, inert: true }), words(0), words(1)]);
  };
  const current = ui.derived(() => packet(now(), f()));
  return {
    layout, packet: current, there: from, pressed: ({ key }) => key.slice('press-'.length),
    scene: [
      moved(ui, () => film().pictures, picture, ground, { move: 0.35 }),
      going('left', () => packet(now() - 1, 1), () => 1 - clamp(f() / LEAVES)), going('packet', () => current(), () => clamp(f() / LEAVES)),
      // Under the blocks, and still what a press reaches: what is drawn over it takes none.
      press && blocks.map(({ id }) => ui.rect({ key: `press-${id}`, x: () => layout().blocks[id].x, y: () => layout().blocks[id].y, width: () => layout().blocks[id].w, height: () => layout().blocks[id].h, fill: '@surface', drag: { action: press } })),
      moved(ui, () => film().pictures, picture, figures, { move: 0.35 }),
    ].filter(Boolean),
  };
};
