// Tokens (not lines, which depend on how they are broken), lines, and decisions about animation: each `!` in a /*! !*/ mark.
import { tokens } from './scenes.mjs';
import { readFileSync } from 'node:fs';
const D = '/tmp/council59/scaling/ladder/', NAMES = ['1-linear', '2-quicksort', '3-heapsort', '4-dijkstra'];
const read = (f) => readFileSync(D + f, 'utf8'), algo = Object.fromEntries(read('algorithms.js').split(/^\/\/ (?=\d-)/m).slice(1).map((t) => [t.slice(0, t.indexOf('\n')).trim(), t.slice(t.indexOf('\n'))]));
const marks = (t) => [...t.matchAll(/\/\*([! ]+)\*\//g)].reduce((n, m) => n + m[1].split('!').length - 1, 0);
const measure = (t) => ({ tokens: tokens(t).length, lines: t.trim().split('\n').length, decisions: marks(t) });
const seg = (t, a, b) => tokens(t.slice(t.indexOf(a), b ? t.indexOf(b) : undefined)).length;
console.log('rung'.padEnd(12), 'algo', '| svg t/l/d', '| today', '| proposed');
for (const n of NAMES) { const a = tokens(algo[n]).length; console.log(n.padEnd(12), a, ...['svg', 'iron-today', 'iron-proposed'].map((k) => { const m = measure(read(`${k}/${n}.js`)); return `| ${m.tokens} (×${((m.tokens - a) / a).toFixed(1)} beside the algorithm) ${m.lines}l ${m.decisions}d`; })); }
for (const n of NAMES) { // where the tokens of the two Irons are
  const b = read(`iron-today/${n}.js`), c = read(`iron-proposed/${n}.js`), cut = '  const k = ui.derived'; const rec = tokens(b.slice(0, b.indexOf(cut))).length;
  console.log(n, 'algorithm + its data + layout constants + record:', rec, '| today: rest', measure(b).tokens - rec, '| proposed: rest', measure(c).tokens - rec);
}
console.log('paid once: svg/lib.js', measure(read('svg/lib.js')), 'iron-proposed/steps.js', measure(read('iron-proposed/steps.js')));
// The second view: heapsort without its tree.
const drop = (f, cuts) => { let t = read(f); for (const [a, b = ''] of cuts) { if (!t.includes(a)) throw new Error(f + ': ' + a); t = t.replaceAll(a, b); } return t; };
const line = (f, has) => read(f).split('\n').filter((l) => has.some((h) => l.includes(h))).map((l) => [l + '\n']);
const one = {
  svg: drop('svg/3-heapsort.js', [...line('svg/3-heapsort.js', ['const T =', 'const edges', 'const nodes', "await tween([[tree[size]", "await tween([[tree[0]"]), [', tree = [...nodes]'], [' set(tree[i].firstChild, { fill });'], [' [tree[a], tree[b]] = [tree[b], tree[a]];'], [', tree[a], tree[b]);', ');'], [', [tree[a], T(a)], [tree[b], T(b)]'], ['if (from.y === to.y && to.y === Y) '], ['/*! ! ! ! ! !*/', '/*! ! ! !*/']]),
  'iron-today': drop('iron-today/3-heapsort.js', line('iron-today/3-heapsort.js', ['const T =', "key: 'edge'", 'const tx =', 'const opacity =', "key: 'node'", "key: 'name'"])),
  'iron-proposed': drop('iron-proposed/3-heapsort.js', line('iron-proposed/3-heapsort.js', ['const T =', "key: 'edge'", "key: 'node'", "key: 'name'"])),
};
for (const [k, t] of Object.entries(one)) { const a = measure(t), b = measure(read(k + '/3-heapsort.js')); console.log('the tree as a second view costs', k, b.tokens - a.tokens, 'tokens', b.decisions - a.decisions, 'decisions'); }
