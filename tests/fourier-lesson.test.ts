import { expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import { chapters, placeAt, script } from '../src-ui/demo/fourier/fourier';

const all = chapters(), saved = JSON.parse(readFileSync('src-ui/demo/fourier.json', 'utf8'));

test('the lesson in ?demo=fourier is made of its chapters as they are (else: bun src-ui/demo/fourier/fourier.ts)', () => {
  const { modules } = JSON.parse(script(all).match(/^const modules = (\{.*\}), chapters = /)![0].replace(/^const modules = /, '{"modules":').replace(/, chapters = $/, '}'));
  const sources = new Set(Object.values<any>(saved.facets.query).map((q) => q.source));
  expect([...Object.entries<string>(modules), ...all.map((c) => [c.page, c.source] as const)].filter(([, source]) => !sources.has(source)).map(([name]) => name)).toEqual([]);
  const plain = (t: string) => t.replace(/\{[^}]*\}/g, '').replace(/::?(?:go|step)|[#[\]*_\s]/g, ''), there = new Set(Object.values<any>(saved.facets.richtext).map((r) => plain(r.text)));
  expect(all.flatMap((c) => c.told.trim().split(/\n\n+/)).filter((p) => !p.startsWith('::view') && !there.has(plain(p))).map((p) => p.slice(0, 60))).toEqual([]);
});

test('the steps of every chapter follow one another in the film, and every name of a step is there once', () => {
  const times = all.flatMap((c) => c.times); expect(times.every(Boolean)).toBe(true);
  for (let i = 1; i < times.length; i++) expect(times[i]![0]).toBeGreaterThanOrEqual(times[i - 1]![1] - 1e-6);
  const names = all.flatMap((c) => [...c.told.matchAll(/\bas=([\w-]+)/g)].map((m) => m[1])); expect(new Set(names).size).toBe(names.length);
  const steps = times.map((time, i) => ({ id: `${i}`, time, words: '' }));
  expect(placeAt(steps, times[5]![0])).toMatchObject({ n: 5 }); expect(placeAt(steps, 1e6)).toMatchObject({ n: times.length - 1, far: 1 });
});
