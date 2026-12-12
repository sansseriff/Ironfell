/**
 * The SDK's self-description in code mode (`iron.help`, `capabilities`, `search`,
 * `describe`, `examples`), read from the contract the prompt sends (IRON_D_TS,
 * IDIOMS) so it can never disagree with it. Entries: each top-level declaration;
 * each member of `iron` (nested ones such as `iron.library.list` too), `Tx` and
 * `ui`, with the doc comment written above it; and `ui.<kind>` for every
 * SceneItem kind, with that kind's fields.
 */
import { IDIOMS, IRON_D_TS } from './code-prompt';

const entries = new Map<string, string>();
const sections = IRON_D_TS.split(/\n(?=interface |type |declare const |\/\/ ---- )/);

/** The members `indent` spaces in, each with the comments above it (those before the first member are the owner's). */
function addMembers(owner: string, lines: string[], indent: number) {
  const pad = ' '.repeat(indent);
  const memberLine = new RegExp(`^${pad}(\\w+)\\??[(:]`), docLine = new RegExp(`^${pad}( \\*|/)`);
  let name = '', body: string[] = [], pending: string[] = [];
  const flush = () => {
    if (!name) return;
    entries.set(name, body.map((l) => (l.startsWith(pad) ? l.slice(indent) : l)).join('\n').trim());
    const head = body.findIndex((l) => memberLine.test(l));
    if (/\{\s*(\/\/.*)?$/.test(body[head])) addMembers(name, body.slice(head + 1), indent + 2);
  };
  for (const line of lines) {
    if (!line.trim()) continue;
    if (!line.startsWith(pad)) break;
    const member = memberLine.exec(line)?.[1];
    if (member) {
      flush();
      [name, body, pending] = [`${owner}.${member}`, [...(name ? pending : []), line], []];
    } else if (docLine.test(line)) pending.push(line);
    else body.push(...pending.splice(0), line);
  }
  flush();
}

for (const section of sections) {
  const name = /^(?:interface|type|declare const) (\w+)/.exec(section)?.[1];
  if (!name) continue;
  entries.set(name, section.trim());
  if (['iron', 'Tx', 'ui'].includes(name)) addMembers(name.toLowerCase(), section.split('\n').slice(1), 2);
}

// ui.<kind> for every SceneItem kind: ui.circle's signature with the kind swapped in, then the variant(s).
const signature = entries.get('ui.circle')?.split('\n').find((l) => l.startsWith('circle('))?.replace(/\s*\/\/.*$/, '');
const variants = (entries.get('SceneItem') ?? '').split(/\n(?=\s*\| \{)/).slice(1);
for (const kind of new Set(variants.map((v) => /kind: '(\w+)'/.exec(v)?.[1]).filter((k) => k !== undefined))) {
  const own = variants.filter((v) => v.includes(`kind: '${kind}'`)).map((v) => v.replace(/^\s*/, '').replace(/\n {4}/g, '\n'));
  if (signature) entries.set(`ui.${kind}`, [signature.replaceAll('circle', kind), ...own].join('\n'));
}

function search(query: string) {
  const words = query.trim().toLowerCase().split(/\s+/);
  return [...entries].filter(([name, text]) => words.every((word) => `${name} ${text}`.toLowerCase().includes(word)))
    .map(([name]) => name);
}

export const discovery = {
  help: () => 'Use iron.index() for roots, await iron.view(id) for structure, iron.search(topic) for names, iron.describe(name) for signatures, iron.examples(topic) for idioms. Write via await iron.tx() and await tx.commit().',
  capabilities: () => [...entries.keys()],
  search,
  describe: (name: string) => entries.get(name) ?? `Unknown SDK entry: ${name}. Matches: ${search(name).join(', ') || 'none'}`,
  examples: (topic = '') => IDIOMS.split(/\n(?=\/\/ ---- IDIOM )/).filter((example) => example.toLowerCase().includes(topic.toLowerCase())),
};
