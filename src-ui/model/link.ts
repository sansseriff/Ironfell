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
type Read = { wants: string[]; make: (...of: unknown[]) => Exports };
const reads = new Map<string, Read>();

function run(text: string, given: Given, load: (name: string) => Exports): Exports {
  const names = Object.keys(given), key = `${names}\n${text}`;
  let it = reads.get(key);
  if (!it) {
    if (reads.size > 256) reads.clear();
    reads.set(key, (it = read(text, names)));
  }
  return it.make(it.wants.map((name) => asked(load(name), name)), pass, ...Object.values(given)) ?? {};
}

function read(text: string, given: string[]): Read {
  // Most have none, and need no reading.
  if (!/\b(import|export)\b/.test(text)) return { wants: [], make: new Function('$from', '$pass', ...given, `"use strict"; ${text}\n`) as Read['make'] };
  const wants: string[] = [], names: string[] = [], all: string[] = [], out: string[] = [], cuts: [from: number, to: number, put: string][] = [];
  const from = (source: { value?: unknown }) => { wants.push(String(source.value)); return `$from[${wants.length - 1}]`; };
  const give = (as: string, local: string) => out.push(`get ${JSON.stringify(as)}() { return ${local}; }`);
  for (const s of parse(text, { ecmaVersion: 'latest', sourceType: 'module' }).body) {
    if (s.type === 'ImportDeclaration') {
      const of = from(s.source);
      for (const x of s.specifiers) names.push(`const ${x.local.name} = ${x.type === 'ImportNamespaceSpecifier' ? of : `${of}[${JSON.stringify(x.type === 'ImportSpecifier' ? word(x.imported) : 'default')}]`};`);
      cuts.push([s.start, s.end, ';']);
    } else if (s.type === 'ExportAllDeclaration') {
      const of = from(s.source);
      // What a module exports itself goes before what it passes on, and `default` is never passed on.
      if (s.exported) out.push(`${JSON.stringify(word(s.exported))}: ${of}`); else all.push(of);
      cuts.push([s.start, s.end, ';']);
    } else if (s.type === 'ExportDefaultDeclaration') {
      const named = 'id' in s.declaration && /Declaration$/.test(s.declaration.type) ? (s.declaration.id as { name: string } | null)?.name : undefined;
      cuts.push([s.start, s.start + (/^export(?:\s|\/\*[\s\S]*?\*\/|\/\/.*\n)+default\b/.exec(text.slice(s.start))?.[0].length ?? s.declaration.start - s.start), named ? '' : 'const $default = ']);
      if (!named) cuts.push([s.end, s.end, ';']);
      give('default', named ?? '$default');
    } else if (s.type === 'ExportNamedDeclaration') {
      if (s.declaration) {
        cuts.push([s.start, s.declaration.start, '']);
        for (const n of s.declaration.type === 'VariableDeclaration' ? s.declaration.declarations.flatMap((d) => bound(d.id)) : [s.declaration.id.name]) give(n, n);
      } else {
        const of = s.source ? from(s.source) : null;
        for (const x of s.specifiers) give(word(x.exported), of ? `${of}[${JSON.stringify(word(x.local))}]` : word(x.local));
        cuts.push([s.start, s.end, ';']);
      }
    }
  }
  let body = '', at = 0;
  // A cut keeps its lines, so that what goes wrong is where it says.
  for (const [a, b, put] of cuts) { body += text.slice(at, a) + put + text.slice(a, b).replace(/[^\n]+/g, ''); at = b; }
  return { wants, make: new Function('$from', '$pass', ...given, `"use strict"; ${names.join(' ')} ${body}${text.slice(at)}\nreturn { ${[...(all.length ? [`...$pass([${all.join(', ')}])`] : []), ...out].join(', ')} };`) as Read['make'] };
}

/** What `export *` of these gives on: all but `default`, and not a name that two of them have for different things, as in ES modules. */
function pass(of: Exports[]): Exports {
  const out: Exports = {}, two = new Set(['default']);
  for (const m of of) for (const k of Object.keys(m)) if (k in out && out[k] !== m[k]) two.add(k); else out[k] = m[k];
  for (const k of two) delete out[k];
  return out;
}

/** Its exports, where one that it does not have is a mistake and not nothing. */
const asked = (exports: Exports, name: string): Exports => new Proxy(exports, {
  get(of, key) {
    if (typeof key === 'string' && !(key in of)) throw new Error(`'${name}' exports no ${key}; it has ${Object.keys(of).join(', ') || 'nothing'}`);
    return Reflect.get(of, key);
  },
});
const word = (n: Node & { name?: string; value?: unknown }) => n.name ?? String(n.value);
/** The names that a declaration binds. */
const bound = (p: Pattern | null): string[] => (p === null ? [] : p.type === 'Identifier' ? [p.name] : p.type === 'ObjectPattern' ? p.properties.flatMap((q) => bound(q.type === 'RestElement' ? q.argument : q.value as Pattern))
  : p.type === 'ArrayPattern' ? p.elements.flatMap(bound) : p.type === 'RestElement' ? bound(p.argument) : p.type === 'AssignmentPattern' ? bound(p.left) : []);
