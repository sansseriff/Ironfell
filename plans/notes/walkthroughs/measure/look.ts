// The leaves Iron would be given, drawn as SVG: to look at, not Iron's own drawing.
import { NAMES, open, picture } from './run';
import { writeFileSync } from 'node:fs';
const AT: Record<string, number> = { '1-linear': 2.3, '2-quicksort': 9.25, '3-heapsort': 1.3, '4-dijkstra': 5.3 };
let y = 0, all = '';
for (const n of NAMES) {
  const m = open('iron-proposed/' + n + '.js'); let s = '';
  for (const r of picture(m, AT[n]).values()) {
    const X = r['transform2d.x'], Y = r['transform2d.y'], paint = `fill="${r['fill.color'] ?? 'none'}" stroke="${r['stroke.color'] ?? 'none'}" stroke-width="${r['stroke.width'] ?? 1}" opacity="${r['appearance.opacity'] ?? 1}"`;
    if (r['text.content'] !== undefined) s += `<text x="${X}" y="${Y}" ${paint} font-size="${r['font.size'] ?? 14}" text-anchor="${r['text.anchor'] ?? 'start'}" ${r['text.baseline'] === 'middle' ? 'dominant-baseline="middle"' : ''}>${r['text.content'].replace(/</g, '&lt;')}</text>`;
    else if (r['size.w'] !== undefined) s += `<rect x="${X}" y="${Y}" width="${r['size.w']}" height="${r['size.h']}" rx="${r['corners.tl'] ?? 0}" ${paint}/>`;
    else if (r['radius.rx'] !== undefined) s += `<circle cx="${X}" cy="${Y}" r="${r['radius.rx']}" ${paint}/>`;
    else s += `<line x1="${X}" y1="${Y}" x2="${X + r['path.d'][2]}" y2="${Y + r['path.d'][3]}" ${paint}/>`;
  }
  all += `<g transform="translate(0 ${y})">${s}</g>`; y += 390;
}
writeFileSync('/tmp/council59/scaling/pictures/ladder.svg', `<svg xmlns="http://www.w3.org/2000/svg" width="940" height="${y}" font-family="Helvetica"><rect width="940" height="${y}" fill="white"/>${all}</svg>`);
