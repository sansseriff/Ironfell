// The real mergesort.js with its between-steps code taken out and `ui.steps` put in: what goes, and whether the values still move as they did.
import { compile, wire } from '/Users/andrew/.t3/worktrees/iron/t3-5e00eb47-d8238be37cca058c/src-ui/model/live';
import { readFileSync, writeFileSync } from 'node:fs';
import { tokens } from './scenes.mjs';
const src = readFileSync('/Users/andrew/.t3/worktrees/iron/t3-5e00eb47-d8238be37cca058c/benchmarks/pair/scenes/mergesort.js', 'utf8'), lines = src.split('\n');
const put = (i: number, has: string, t: string | null) => { if (!lines[i - 1].includes(has)) throw new Error(i + ' has no ' + has); lines[i - 1] = t as any; };
put(25, 'const now', null); put(26, 'const u', '  const Yof = (r) => (r ? low : top), at = ui.derived(() => a() * (steps.length - 1));');
put(27, 'return { scene', '  return { scene: ui.steps(steps, at, (s) => [');
put(37, 'first.map((v, id)', '    first.map((v, id) => {'); put(38, 'const p', '      const [r, i] = s.where[id], x = X + i * W + W / 2 - 3, y = Yof(r) + 27;');
put(39, 'const color', "      const fill = s.take === id ? '#16a34a' : s.heads?.includes(id) ? '#ea580c' : '#1d4ed8';");
put(41, "'box'", "        ui.rect({ key: 'box' + id, x: x - 24, y: y - 21, width: 48, height: 42, rx: 6, fill }),");
put(42, "'value'", lines[41].replace('x: () => p()[0], y: () => p()[1]', 'x, y')); put(47, '] };', '  ], { move: 1 / 1.4 }) };');
const next = lines.filter((l) => l !== null).map((l) => l.replace(/\(\) => /g, (m, at, all) => (/const at = |, at = ui/.test(all) ? m : '')).replace(/step\(\)/g, 's')).join('\n');
writeFileSync('/tmp/council59/scaling/ladder/mergesort-rewritten.js', next);
const mk = new Function(readFileSync('/tmp/council59/scaling/ladder/iron-proposed/steps.js', 'utf8') + 'return makeSteps;')();
const old: any = wire(compile(src), { a: 0 }), s = compile(next), now: any = wire(((i: any, ui: any) => s(i, { ...ui, steps: mk(ui) })) as any, { a: 0 });
let worst = 0, colours = 0, n = 0; for (let k = 0; k <= 800; k++) { for (const m of [old, now]) { m.set({ a: k / 800 }); const f = m.flush(); if (f.errors) throw new Error(f.errors[0]); } const p = old.records, q = now.records; for (const [id, r] of p) { if (id === 'runs') continue; const o = q.get(id); n++; for (const l of ['transform2d.x', 'transform2d.y']) worst = Math.max(worst, Math.abs(r[l] - o[l])); if (r['fill.color'] !== o['fill.color'] || r['text.content'] !== o['text.content']) colours++; } }
console.log({ was: tokens(src).length, is: tokens(next).length, lines: [src.trim().split('\n').length, next.trim().split('\n').length], compared: n, farthestApart: worst, otherDifferences: colours });
