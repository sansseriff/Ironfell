// A program that imports (src-ui/model/link.ts): what every form of import and export gives, and what is said when it cannot.
import { expect, test } from 'bun:test';
import { link } from '../src-ui/model/link';
import { compile, wire } from '../src-ui/model/live';

const bundle = (source: string, found: Record<string, string> = {}) => `//@imports ${JSON.stringify(found)}\n${source}`;
const run = (source: string, found = {}) => link(bundle(source, found), {});

test('each form of export, and of import', () => {
  const lib = `export const a = 1, { b, c: [d, ...e], f = 6 } = { b: 2, c: [4, 5] };
export let g = 0; export function up() { g++; return h; } export async function later() {} export class K {}
const h = 8, long = 9; export { h, long as 'a name' };
export default (x) => x + a;`;
  expect(run(`import plus, { a, b as two, d, e, f, g, up, later, K, h, 'a name' as n } from 'lib';
import * as all from "lib"; import { default as again } from 'lib'; import 'lib';
export const out = [plus(1), a, two, d, e, f, up(), all.g, typeof later, new K() instanceof all.K, h, n, again === plus];`, { lib }).out).toEqual([2, 1, 2, 4, [5], 6, 8, 1, 'function', true, 8, 9, true]);
  const over = { lib, more: `export * from 'lib'; export * as inner from 'lib'; export { a as one, default } from 'lib'; export const b = 'mine';` };
  expect(run(`import plus, { one, inner, h, b } from 'more'; export const out = [plus(1), one, inner.b, h, b];`, over).out).toEqual([2, 1, 2, 8, 'mine']);
});

test('a module runs once in a program, before it, wherever the import stands', () => {
  const found = { count: 'let n = 0; export const next = () => ++n;', one: `import { next } from 'count'; export const x = next();`, two: `import { next } from 'count'; export const y = next();` };
  expect(run(`export const out = [x, y, next()]; import { x } from 'one'; import { y } from 'two'; import { next } from 'count';`, found).out).toEqual([1, 2, 3]);
  expect(run(`import { next } from 'count'; export const out = next();`, found).out).toBe(1);
});

test('what cannot be is said, and by whom', () => {
  expect(() => run(`import { a } from 'nowhere'`)).toThrow("there is no 'nowhere' in the library to import");
  expect(() => run(`import { sqare } from 'lib'`, { lib: 'export const square = 1, cube = 2;' })).toThrow("'lib' exports no sqare; it has square, cube");
  expect(() => run(`import 'a'`, { a: `import 'b'`, b: `import 'a'` })).toThrow("'a' imports 'b' imports 'a': a circle");
  expect(() => run(`import 'a'`, { a: '\nexport const x = ;' })).toThrow("'a': Unexpected token (2:17)");
  expect(() => run(`import { a } from 'b';\n\nlet c = )`, { b: 'export const a = 1' })).toThrow('(3:8)');
});

test('a component\'s program can be imported, and is not that program', () => {
  const lens = 'export const focal = (r) => r / 2; defineModel(() => ({ outputs: { f: 1 } }));';
  const m = wire(compile(bundle(`import { focal } from 'Lens'; export default defineModel(({ r }) => ({ outputs: { f: () => focal(r()) } }))`, { Lens: lens })), { r: 10 });
  m.flush();
  expect((m.outputs as { f: number }).f).toBe(5);
  // A word in a comment or a text is no import.
  expect(compile(`// import what you need from 'nowhere'\nconst t = "export const x from 'nowhere'"; defineModel(() => ({ outputs: { t } }))`)).toBeFunction();
});

test('each program has its own copy of what it imports, and of what stands beside its setup', () => {
  const text = bundle(`import { next } from 'count'; let own = 0; export default defineModel(() => { const n = next(), o = ++own; return { outputs: { n, o } }; })`, { count: 'let n = 0; export const next = () => ++n;' });
  const gives = () => { const m = wire(compile(text), {}); m.flush(); return { ...m.outputs }; };
  expect([gives(), gives()]).toEqual([{ n: 1, o: 1 }, { n: 1, o: 1 }]);
});

test('what a module passes on', () => {
  const found = { a: 'export const x = 1, y = 2; export default 3;', b: `export const x = 'mine'; export * from 'a';`, c: 'export default ({ n: 1 })', d: 'export default (1, 2)' };
  expect(run(`import * as b from 'b'; import c from 'c'; import d from 'd'; export const out = [Object.keys(b).sort(), b.x, b.y, c.n, d];`, found).out).toEqual([['x', 'y'], 'mine', 2, 1, 2]);
  // A name that two modules have for different things is nobody's; one and the same thing by two ways is that thing.
  const two = { a: 'export const x = 1, y = 2', b: 'export const x = 3', c: `export { y } from 'a'`, all: `export * from 'a'; export * from 'b'; export * from 'c'`, d: 'export /* the sum */ default (2 + 3)' };
  expect(() => run(`import { x } from 'all'`, two)).toThrow("'all' exports no x; it has y");
  expect(run(`import { y } from 'all'; import d from 'd'; export const out = [y, d];`, two).out).toEqual([2, 5]);
});

test('an import or an export ends a line', () => {
  expect(run(`const f = 5\nexport { f }\n[1].map(String)\nconst g = f\nimport 'a'\n[2].map(String)\nexport default function () { return g }\n[3].map(String)`, { a: '' }).f).toBe(5);
});

test('a name is a thing and not a value, by whatever way it comes', () => {
  const found = { a: 'export const x = 1, y = 2; export function toString() { return "mine"; }', b: 'export const x = 1', c: `import { y } from 'a'; export { y }`, all: `export * from 'a'; export * from 'b'; export * from 'c'`, d: 'export // the sum\r\ndefault (2+3)' };
  expect(() => run(`import { x } from 'all'`, found)).toThrow("'all' exports no x; it has y, toString");
  expect(run(`import { y, toString as s } from 'all'; import d from 'd'; export const out = [y, s(), d];`, found).out).toEqual([2, 'mine', 5]);
  expect(() => run(`import { toString } from 'b'`, found)).toThrow("'b' exports no toString");
});

test('one thing by two names, and a whole module by two ways, are still one', () => {
  const found = { a: 'export const x = 1; export { x as y }; export default function f() {} export { f }', b: `export { y as x, default as f } from 'a'; export * as all from 'a'`, c: `import * as all from 'a'; export { all }`, d: `export * from 'a'; export * from 'b'; export * from 'c'` };
  expect(run(`import * as d from 'd'; export const out = [d.x, d.y, d.f.name, d.all.x];`, found).out).toEqual([1, 1, 'f', 1]);
});
