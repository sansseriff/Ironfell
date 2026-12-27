// Divides every token of three scenes among seven kinds. `cuts`: from the first place this text stands after the last cut, what follows is of that kind.
// A algorithm, R recording steps, M step to places and colours, E easing and what is between two steps, L layout, still drawing and text, C controls, X the rest.
import ts from '/Users/andrew/.t3/worktrees/iron/t3-5e00eb47-d8238be37cca058c/node_modules/typescript/lib/typescript.js';
import { readFileSync, writeFileSync } from 'node:fs';
const DIR = '/Users/andrew/.t3/worktrees/iron/t3-5e00eb47-d8238be37cca058c/benchmarks/pair/scenes/';
export const tokens = (src) => { const s = ts.createScanner(ts.ScriptTarget.Latest, true, ts.LanguageVariant.Standard, src), out = []; let depth = [], t;
  while ((t = s.scan()) !== ts.SyntaxKind.EndOfFileToken) {
    if (t === ts.SyntaxKind.TemplateHead) depth.push(0); else if (t === ts.SyntaxKind.OpenBraceToken && depth.length) depth[depth.length - 1]++;
    else if (t === ts.SyntaxKind.CloseBraceToken && depth.length) { if (depth.at(-1) === 0) { t = s.reScanTemplateToken(false); if (t === ts.SyntaxKind.TemplateTail) depth.pop(); } else depth[depth.length - 1]--; }
    out.push([s.getTokenStart(), s.getTokenText()]); } return out; };
const CUTS = {
  quicksort: [['defineModel', 'X'], ['const first', 'A'], [', W = 62', 'L'], ['const steps', 'R'], ['at = first', 'A'], [', done = []', 'R'],
    ['const swap', 'A'], ['if (x !== y)', 'R'], ['};', 'A'], ['const call =', 'R'], ['if (lo === hi)', 'A'], ['done.push', 'R'], ['return;', 'A'], ['say(1', 'R'], ['for (let j', 'A'], ['compares++', 'R'],
    ['if (yes)', 'A'], ['say(4', 'R'], ['}\n    }', 'A'], ['done.push', 'R'], ['sort(lo, i', 'A'], ['say(6', 'R'], ['const now', 'E'], ['const cell', 'L'], ['return {', 'X'], ['ui.text({ key: \'title', 'L'],
    ['x: between', 'M'], ['y: Y - 6', 'L'], ['width: between', 'M'], ['height: 68', 'L'], ['first.map((v, id)', 'M'], ['const from', 'E'], ['const color', 'M'], ['return [', 'L'], ['[[\'i\'', 'M'], ['return [', 'L'],
    ['ui.when(', 'M'], ['ui.rect({ key: \'ask-box', 'L'], ['fill: ()', 'M'], ['opacity: ()', 'E'], ['}),', 'L'], ['fill: () => (k()', 'M'], ['stroke:', 'L'], ['y: between', 'M'], ['width: 284', 'L'], ['fill: () =>', 'M'], ['dominantBaseline', 'L'], ['],\n  };', 'X']],
  mergesort: [['defineModel', 'X'], ['const first', 'A'], [', W = 64', 'L'], ['const steps', 'R'], ['let where', 'R'], ['row = 0', 'A'], ['reads = 0', 'R'], ['for (let size', 'A'], ['if (i < mid && j < hi) reads', 'R'],
    ['where = where', 'R'], ['out.push', 'A'], ['say({ size: n', 'R'], ['const now', 'E'], [', Yof', 'L'], ['return { scene', 'X'], ['ui.text({ key: \'title', 'L'], ['fill: () =>', 'M'], ['dominantBaseline', 'L'],
    ['x: () => X + step()', 'M'], ['height: 64', 'L'], ['first.map((v, id)', 'M'], ['const p =', 'E'], ['const color', 'M'], ['return [', 'L'], ['] };\n});', 'X']],
  paths: [['defineModel', 'X'], ['const C = 26', 'A'], [', S = 30', 'L'], ['start = 5', 'A'], [', steps = []', 'R'], ['while', 'A'], ['const near', 'R'], ['for (const [dx', 'A'], ['near.push', 'R'], ['}\n    }', 'A'], ['steps.push', 'R'], ['if (at === goal', 'A'],
    ['const settled', 'R'], ['const way', 'A'], ['const k =', 'E'], ['const mid', 'L'], ['return { scene', 'X'], ['Array.from', 'L'], ['fill: wall', 'M'], ['[...dist', 'L'], ['content: ()', 'M'], ['fontSize', 'L'], ['ui.when(', 'M'], ['xy: ()', 'E'], ['fill: \'none', 'L'],
    ['ui.each(', 'M'], ['ui.rect({ key: key', 'L'], ['y: ()', 'M'], ['height: 20', 'L'], ['y: ()', 'M'], ['content:', 'L'], ['] };\n});', 'X']],
};
const row = {}, KINDS = 'ARMELCX';
for (const [name, cuts] of Object.entries(CUTS)) {
  const src = readFileSync(DIR + name + '.js', 'utf8'); let at = 0;
  const marks = cuts.map(([t, k]) => { const i = src.indexOf(t, at); if (i < 0) throw new Error(`${name}: no "${t}"`); at = i + t.length; return [i, k]; });
  const n = Object.fromEntries([...KINDS].map((k) => [k, 0]));
  for (const [p] of tokens(src)) { let k = 'X'; for (const [i, q] of marks) if (i <= p) k = q; n[k]++; }
  row[name] = n; let out = '', last = 0; for (const [i, k] of marks) { out += src.slice(last, i) + `/*§${k}*/`; last = i; } writeFileSync(name + '.marked.js', out + src.slice(last));
}
if (import.meta.main) for (const [k, n] of Object.entries(row)) { const all = Object.values(n).reduce((a, b) => a + b); console.log(k, all, Object.entries(n).map(([a, b]) => `${a} ${b} (${Math.round(100 * b / all)}%)`).join('  ')); }
