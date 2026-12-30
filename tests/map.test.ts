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
// In a process of its own, for it watches the signals of the worker's code, which other tests here have loaded without.
const made = Bun.spawnSync([process.execPath, '-e', `const { tales, insides, MODULES } = await import('${root}src-ui/demo/how-iron-works/iron.ts'); process.stdout.write(JSON.stringify({ tales, insides, MODULES }))`]);
if (made.exitCode) throw new Error(made.stderr.toString());
const { tales, insides, MODULES } = JSON.parse(made.stdout.toString()) as { insides: { name: string; end: number; clips: { name: string; from: number; to: number }[]; events: { t: number; d: number }[] }[]; tales: { name: string; end: number; clips: { name: string; from: number; to: number }[]; events: { t: number; d: number }[]; signals?: unknown; edges: unknown[] }[]; MODULES: Record<string, string> };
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

test('the stories: the worker answers what Rust was told, each moment begins where the one before it ended, and the texts go through them all', () => {
  for (const s of tales) expect(s.edges.map((e) => (e as string[]).join(' > '))).toEqual(['A.pitch > A.v', 'A.gap > A.v', 'A.clicks > A.v', 'A.v > A.width', 'A.width > A.bar', 'A.width > A.bar2', 'A.v > A.out.v', 'B.u > B.w', 'B.u > B.label', 'B.w > B.out.w']);
  const clips = [...tales, ...insides].flatMap((s) => {
    s.clips.forEach((c, i) => expect(c.from).toBe(i ? s.clips[i - 1].to : 0));
    expect([s.clips.at(-1)!.to, s.events.every((e) => e.t + e.d <= s.end + 1e-6)]).toEqual([s.end, true]);
    return s.clips.map((c) => `${s.name}: ${c.name}`);
  });
  const told = readdirSync(root + 'map/stories').sort().flatMap((f) => [...read(`map/stories/${f}`).matchAll(/:go\[[^\]]+\]\{(\w+)=(?:"([^"]+)"|(\S+))/g)].map((m) => `${m[1]}: ${m[2] ?? m[3]}`));
  expect(told).toEqual(clips);
});

test('the canvas in the demo is made of the source as it is now (else: bun src-ui/demo/how-iron-works/iron.ts)', () => {
  const { facets } = JSON.parse(read('src-ui/demo/demo.json'));
  for (const [name, text] of Object.entries(MODULES)) {
    const id = Object.keys(facets.query).find((k) => facets.name[k]?.text === name);
    expect([name, facets.query[id!]?.source === text]).toEqual([name, true]);
  }
});
