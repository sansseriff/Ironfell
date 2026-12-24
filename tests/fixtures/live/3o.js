// The page: its cards, titles and the places the other models draw in. Nothing here changes.
const SANS = 'Inter, "SF Pro Text", system-ui, sans-serif';
const W = 1600, H = 1000, P = 32, cards = { bode: [32, 96, 1040, 548], readouts: [1088, 96, 480, 548], schematic: [32, 660, 1040, 308], step: [1088, 660, 480, 308] };
const titles = { bode: 'Frequency response', readouts: 'Design readouts', schematic: 'Schematic · E24 build', step: 'Step response' };
const [bx, by, bw, bh] = cards.bode, plotW = bw - 96, room = bh - 142, magH = Math.round(room * 0.63);
const mag = [bx + 66, by + 80, plotW, magH], phase = [bx + 66, by + 80 + magH + 28, plotW, room - magH];
const [rx, ry, rw, rh] = cards.readouts, gap = 12, tw = (rw - 40 - gap) / 2, th = (rh - 70 - 2 * gap) / 3;
const tiles = Array.from({ length: 6 }, (_, i) => [rx + 20 + (i % 2) * (tw + gap), ry + 50 + Math.floor(i / 2) * (th + gap), tw, th]);
const style = { labY: 26, valY: 70, subY: 112, sub2Y: 131, vfs: 32, lfs: 12.5, sfs: 12.5 };
const qChip = { x: tiles[1][0] + 10, cy: tiles[1][1] + style.valY, fs: style.vfs };

defineModel((_, ui) => {
  const text = (key, x, y, content, o) => ui.text({ key, x, y, content, fontSize: 12.5, fill: '@muted', fontFamily: SANS, dominantBaseline: 'middle', inert: true, ...o });
  const rect = o => ui.rect({ inert: true, ...o }), y = 42, hint = 'the accent pills to set f₀ on the plot and Q in the readouts', cue = { fontWeight: 650, fill: '@accent', textAnchor: 'middle' };
  const hx = W - P - ui.measure(hint, { fontSize: 12.5 }).width, pw = Math.ceil(ui.measure('drag', { fontSize: 12.5, fontWeight: 650 }).width) + 40, px = hx - 10 - pw;
  const chevron = (key, x, content) => ui.text({ key, x, y, content, fontSize: 15, fontWeight: 700, fill: '@accent', textAnchor: 'middle', dominantBaseline: 'middle', inert: true });
  return {
    outputs: { W, H, P, cards, mag, phase, tiles, style, qChip },
    scene: [
      rect({ key: 'bg', x: 0, y: 0, width: W, height: H, fill: '@bg' }),
      text('title', P, y, 'Sallen–Key Low-Pass Designer', { fontSize: 24, fontWeight: 700, fill: '@ink' }),
      text('subtitle', P, y + 28, 'Unity-gain 2nd-order stage · E24 resistors · C2 = 10 nF', { fontSize: 13 }),
      text('hint', hx, y, hint),
      rect({ key: 'hint-pill', x: px, y: y - 12, width: pw, height: 24, rx: 12, fill: '@accent-soft', stroke: '@accent', strokeWidth: 1.25 }),
      chevron('hint-l', px + 11, '‹'), chevron('hint-r', px + pw - 11, '›'), text('hint-t', px + pw / 2, y, 'drag', cue),
      Object.entries(cards).map(([k, [x, y, width, height]]) => [
        rect({ key: 'card-' + k, x, y, width, height, rx: 14, fill: '@surface', stroke: '@line', strokeWidth: 1 }),
        text('cardt-' + k, x + 20, y + 28, titles[k], { fontSize: 14, fontWeight: 650, fill: '@ink' }),
      ]),
      tiles.map(([x, y, width, height], i) => rect({ key: 'tile' + i, x, y, width, height, rx: 10, fill: '@bg' })),
    ],
  };
});
