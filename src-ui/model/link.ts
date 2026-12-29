/**
 * A program is an ES module (plans/specs/library-code.md): it may import what
 * others in the document's library export, or Iron's own. The engine finds them by
 * name and puts them before the source (`imports.rs`). Neither the worker nor
 * JavaScriptCore can load a module from a text, so each is run as a function here.
 */
import { parse, type Node, type Pattern } from 'acorn';

export const HEAD = '//@imports ';
type Exports = Record<string, unknown>;
/** What stands beside the source: the functions a program calls to say what it is. */
type Given = Record<string, unknown>;

/** Run `text`, and give what it exports. */
export function link(text: string, given: Given): Exports {
  let found: Record<string, string> = {};
  if (text.startsWith(HEAD)) {
    const end = text.indexOf('\n');
    found = JSON.parse(text.slice(HEAD.length, end)) as Record<string, string>;
    text = text.slice(end + 1);
  }
  const made = new Map<string, Exports>(), making: string[] = [];
  // What a module in the library makes of itself when it runs is nobody's here.
  const none = { defineModel: () => {}, defineFeed: () => {} };
  const load = (name: string): Exports => {
    const had = made.get(name);
    if (had) return had;
    if (making.includes(name)) throw new Error(`${[...making.slice(making.indexOf(name)), name].map((n) => `'${n}'`).join(' imports ')}: a circle`);
    if (!Object.hasOwn(found, name)) throw new Error(`there is no '${name}' in the library to import`);
    making.push(name);
    try { const out = run(found[name], none, load); made.set(name, out); return out; } catch (e) {
      if (e instanceof Error && !e.message.startsWith('\'')) e.message = `'${name}': ${e.message}`;
      throw e;
    } finally { making.pop(); }
  };
  return run(text, given, load);
}

/** What a text is as a function, and the names it imports from, in order. Kept, and not what it made: each program has a copy of its own. */
type Read = { wants: string[]; stars: number[]; own: [as: string, thing: string][]; through: [as: string, want: number, name: string][]; make: (...of: unknown[]) => Exports };
/** Which thing each export is, by whatever way it came: two modules may each have an `x` of 1, and those are two. */
const ORIGIN = Symbol('origin');
type Origins = Map<string, object | undefined>;
/** Not a name of one of them, but all that a module has: `* as`. */
const ALL = '*';
const originOf = (m: Exports) => (m as { [ORIGIN]?: Origins })[ORIGIN] ?? (new Map() as Origins);
const reads = new Map<string, Read>();

function run(text: string, given: Given, load: (name: string) => Exports): Exports {
  const names = Object.keys(given), key = `${names}\n${text}`;
  let it = reads.get(key);
  if (!it) {
    if (reads.size > 256) reads.clear();
    reads.set(key, (it = read(text, names)));
  }
  const of = it.wants.map((name) => asked(load(name), name)), passed = pass(it.stars.map((i) => of[i]));
  const out = it.make(of, passed, ...Object.values(given)) ?? {}, origin: Origins = new Map(originOf(passed));
  const things = new Map<string, object>();
  for (const [as, thing] of it.own) { if (!things.has(thing)) things.set(thing, {}); origin.set(as, things.get(thing)); }
  for (const [as, want, name] of it.through) origin.set(as, name === ALL ? originOf(of[want]) : originOf(of[want]).get(name));
  return Object.defineProperty(out, ORIGIN, { value: origin });
}

function read(text: string, given: string[]): Read {
  // Most have none, and need no reading.
  if (!/\b(import|export)\b/.test(text)) return { wants: [], stars: [], own: [], through: [], make: new Function('$from', '$passed', ...given, `"use strict"; ${text}\n`) as Read['make'] };
  const wants: string[] = [], names: string[] = [], stars: number[] = [], own: Read['own'] = [], through: Read['through'] = [], came = new Map<string, [want: number, name: string]>(), locals: [as: string, local: string][] = [], out: string[] = [], cuts: [from: number, to: number, put: string][] = [];
  const from = (source: { value?: unknown }) => { wants.push(String(source.value)); return `$from[${wants.length - 1}]`; };
  const give = (as: string, local: string) => { out.push(`get ${JSON.stringify(as)}() { return ${local}; }`); own.push([as, local]); };
  for (const s of parse(text, { ecmaVersion: 'latest', sourceType: 'module' }).body) {
    if (s.type === 'ImportDeclaration') {
      const of = from(s.source);
      for (const x of s.specifiers) {
        came.set(x.local.name, [wants.length - 1, x.type === 'ImportNamespaceSpecifier' ? ALL : x.type === 'ImportSpecifier' ? word(x.imported) : 'default']);
        names.push(`const ${x.local.name} = ${x.type === 'ImportNamespaceSpecifier' ? of : `${of}[${JSON.stringify(x.type === 'ImportSpecifier' ? word(x.imported) : 'default')}]`};`);
      }
      cuts.push([s.start, s.end, ';']);
    } else if (s.type === 'ExportAllDeclaration') {
      const of = from(s.source);
      // What a module exports itself goes before what it passes on, and `default` is never passed on.
      if (s.exported) { out.push(`${JSON.stringify(word(s.exported))}: ${of}`); through.push([word(s.exported), wants.length - 1, ALL]); } else stars.push(wants.length - 1);
      cuts.push([s.start, s.end, ';']);
    } else if (s.type === 'ExportDefaultDeclaration') {
      const named = 'id' in s.declaration && /Declaration$/.test(s.declaration.type) ? (s.declaration.id as { name: string } | null)?.name : undefined;
      cuts.push([s.start, s.start + (/^export(?:\s|\/\*[\s\S]*?\*\/|\/\/[^\n]*\n)+default\b/.exec(text.slice(s.start))?.[0].length ?? s.declaration.start - s.start), named ? '' : 'const $default = ']);
      if (!named) cuts.push([s.end, s.end, ';']);
      give('default', named ?? '$default');
    } else if (s.type === 'ExportNamedDeclaration') {
      if (s.declaration) {
        cuts.push([s.start, s.declaration.start, '']);
        for (const n of s.declaration.type === 'VariableDeclaration' ? s.declaration.declarations.flatMap((d) => bound(d.id)) : [s.declaration.id.name]) give(n, n);
      } else {
        const of = s.source ? from(s.source) : null;
        for (const x of s.specifiers) { give(word(x.exported), of ? `${of}[${JSON.stringify(word(x.local))}]` : word(x.local)); if (of) through.push([word(x.exported), wants.length - 1, word(x.local)]); else locals.push([word(x.exported), word(x.local)]); }
        cuts.push([s.start, s.end, ';']);
      }
    }
  }
  let body = '', at = 0;
  // A cut keeps its lines, so that what goes wrong is where it says.
  for (const [a, b, put] of cuts) { body += text.slice(at, a) + put + text.slice(a, b).replace(/[^\n]+/g, ''); at = b; }
  // An import that is exported again is still the other module's.
  for (const [as, local] of locals) { const from = came.get(local); if (from) through.push([as, ...from]); }
  return { wants, stars, own, through, make: new Function('$from', '$passed', ...given, `"use strict"; ${names.join(' ')} ${body}${text.slice(at)}\nreturn { ${['...$passed', ...out].join(', ')} };`) as Read['make'] };
}

/** What `export *` of these gives on: all but `default`, and not a name that two of them have for different things, as in ES modules. */
function pass(of: Exports[]): Exports {
  const out: Exports = {}, origin: Origins = new Map(), two = new Set(['default']);
  for (const m of of) for (const [k, o] of originOf(m)) if (origin.has(k) && origin.get(k) !== o) two.add(k); else { origin.set(k, o); if (k !== 'default') out[k] = m[k]; }
  for (const k of two) { delete out[k]; origin.delete(k); }
  return Object.defineProperty(out, ORIGIN, { value: origin });
}

/** Its exports, where one that it does not have is a mistake and not nothing. */
const asked = (exports: Exports, name: string): Exports => new Proxy(exports, {
  get(of, key) {
    if (typeof key === 'string' && !Object.hasOwn(of, key)) throw new Error(`'${name}' exports no ${key}; it has ${Object.keys(of).join(', ') || 'nothing'}`);
    return Reflect.get(of, key);
  },
});
const word = (n: Node & { name?: string; value?: unknown }) => n.name ?? String(n.value);
/** The names that a declaration binds. */
const bound = (p: Pattern | null): string[] => (p === null ? [] : p.type === 'Identifier' ? [p.name] : p.type === 'ObjectPattern' ? p.properties.flatMap((q) => bound(q.type === 'RestElement' ? q.argument : q.value as Pattern))
  : p.type === 'ArrayPattern' ? p.elements.flatMap(bound) : p.type === 'RestElement' ? bound(p.argument) : p.type === 'AssignmentPattern' ? bound(p.left) : []);
