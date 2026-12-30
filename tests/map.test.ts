// The map of Iron (map/README.md) says what the code has: every place it names exists, and a struct it describes whole has no field it leaves out.
import { expect, test } from 'bun:test';
import { existsSync, readFileSync, readdirSync } from 'node:fs';
// @ts-ignore: plain JavaScript, so that a program in a document can import it too
import { fieldsOf, lineOf } from '../map/code.js';
// @ts-ignore
import { systems } from '../map/whole.js';

type Part = { id: string; code: string; native?: string; all?: boolean; holds?: Record<string, string>; thread: string; what: string; why: string };
type Rule = { id: string; is: string; says: string; because: string; code?: string[]; test?: string[] };
const root = new URL('../', import.meta.url).pathname, texts = new Map<string, string>();
const read = (file: string) => texts.get(file) ?? (texts.set(file, readFileSync(root + file, 'utf8')), texts.get(file)!);
const wrong = (ref: string) => { const [file, name] = ref.split('#'); return !existsSync(root + file) ? `${ref}: no such file` : lineOf(file, read(file), name) === null ? `${ref}: ${file} has no ${name}` : null; };
const { story } = await import('../map/told');
const files = readdirSync(root + 'map').filter((f) => f.endsWith('.js') && !['code.js', 'whole.js'].includes(f));

test('every place that the subsystems name is there, and each that is said to be described is', () => {
  expect(systems.map((s: { code?: string }) => s.code && wrong(s.code)).filter(Boolean)).toEqual([]);
  expect(systems.flatMap((s: { file?: string }) => s.file ?? []).sort()).toEqual(files.sort());
  const ids = systems.map((s: { id: string }) => s.id);
  expect([new Set(ids).size, systems.filter((s: { in?: string }) => s.in && !ids.includes(s.in))]).toEqual([ids.length, []]);
});

for (const file of files) test(`${file}: places, fields, links and rules`, async () => {
  const { parts, links, rules, threads } = await import(`../map/${file}`) as { parts: Part[]; links: { from: string; to: string; code: string }[]; rules: Rule[]; threads: Record<string, unknown> };
  const ids = parts.map((p) => p.id), out: (string | null)[] = [];
  for (const p of parts) {
    out.push(wrong(p.code), p.native ? wrong(p.native) : null, p.thread in threads ? null : `${p.id}: no thread ${p.thread}`, p.what && p.why ? null : `${p.id}: what it is and why`);
    const [at, name] = p.code.split('#'), said = Object.keys(p.holds ?? {});
    if (p.all) {
      const has = fieldsOf(read(at), name) as string[];
      for (const f of has) if (!said.includes(f)) out.push(`${name}.${f} is new in ${at}: say in ${file} what it is`);
      for (const f of said) if (!has.includes(f)) out.push(`${name}.${f} is gone from ${at}`);
    } else for (const f of said) out.push(wrong(p.code.endsWith('#write') ? `${at}#${f}` : `${p.code}.${f}`));
  }
  for (const l of links) out.push(wrong(l.code), ...[l.from, l.to].map((id) => (ids.includes(id) ? null : `a link of ${id}, which is no part`)));
  for (const r of rules) {
    if (r.is === 'built' && !(r.code?.length && r.test?.length)) out.push(`${r.id} is built: which code, and which test?`);
    if (!['built', 'agreed', 'open'].includes(r.is)) out.push(`${r.id} is ${r.is}?`);
    out.push(...[...(r.code ?? []), ...(r.test ?? [])].map(wrong));
  }
  expect(new Set([...ids, ...rules.map((r) => r.id)]).size).toBe(ids.length + rules.length);
  expect(out.filter(Boolean)).toEqual([]);
});

test('the stories: the worker answers what Rust was told, each clip begins where the one before it ended, and the texts play them all', () => {
  const clips = ['drag', 'late', 'click'].flatMap((name) => {
    const s = story(name);
    s.clips.forEach((c, i) => expect(c.from).toBe(i ? s.clips[i - 1].to : 0));
    expect([s.clips.at(-1)!.to, s.events.every((e) => e.t + e.d <= s.end + 1e-6)]).toEqual([s.end, true]);
    return s.clips.map((c) => c.name);
  });
  const told = readdirSync(root + 'map/stories').sort().flatMap((f) => [...read(`map/stories/${f}`).matchAll(/\{clip="([^"]+)"/g)].map((m) => m[1]));
  expect(told).toEqual(clips);
});

test('the canvas in the demo is made of the source as it is now (else: bun src-ui/demo/how-iron-works/iron.ts)', async () => {
  const { MODULES } = await import('../src-ui/demo/how-iron-works/iron'), { facets } = JSON.parse(read('src-ui/demo/demo.json'));
  for (const [name, text] of Object.entries(MODULES)) {
    const id = Object.keys(facets.query).find((k) => facets.name[k]?.text === name);
    expect([name, facets.query[id!]?.source === text]).toEqual([name, true]);
  }
});
