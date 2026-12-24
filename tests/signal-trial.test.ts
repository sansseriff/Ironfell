// The signal API's trial by agents (OG-2) is itself sound: every task can be done in both styles, the hidden
// session notices each thing a task names, both arms are shown the same examples, and the runner asks, corrects,
// counts and resumes. `claude` here is a stand-in: nothing is spent.
import { expect, test } from 'bun:test';
import { chmodSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { LIVE_EXAMPLES } from '../src-ui/model/live-prompt';
import { RUN_EXAMPLES, sourceIn, system } from '../.claude/skills/run-iron/code-bench/signal-trial/prompt';
import { feedback, score, type Task } from '../.claude/skills/run-iron/code-bench/signal-trial/subject';
import { TASKS } from '../.claude/skills/run-iron/code-bench/signal-trial/tasks';

const trial = join(import.meta.dir, '../.claude/skills/run-iron/code-bench/signal-trial/trial.ts');

test('both references of every task pass, and Iron finds nothing to say of them', () => {
  expect(TASKS.length).toBe(30);
  for (const t of TASKS) for (const s of ['run', 'live'] as const) {
    const source = (t.lib ?? '') + t[s];
    expect([t.id, s, score(t, s, source).why, feedback(t, s, source)]).toEqual([t.id, s, undefined, []]);
  }
});

test('leaving out anything a task names is noticed', () => {
  const unseen: string[] = [];
  for (const t of TASKS) for (const [keys] of t.contract) {
    const source = (t.lib ?? '') + t.run, without = `const without = f => function (...a) { const r = f.apply(this, a); return { ...r, scene: r.scene.flat(9).filter(x => !x || !${keys}.test(x.key)) }; };\n`;
    const less = source.includes('function run(') ? `${without}${source}\nrun = without(run);` : `${without}const given = defineModel; defineModel = m => given({ ...m, run: without(m.run) });\n${source}`;
    if (!/is missing|has no drag/.test(score(t, 'run', less).why ?? '')) unseen.push(`${t.id} ${keys}`);
  }
  expect(unseen).toEqual([]);
});

test('both arms see the same three examples', () => {
  LIVE_EXAMPLES.forEach((e, i) => {
    const vary = { gap: () => 25, n: (r: any) => Math.floor(r() * 9), ov: (r: any) => ({ dot1: { y: r() * 90 } }), count: () => 12, speed: (r: any) => r() * 90, seed: (r: any) => 1 + Math.floor(r() * 9), running: (_: any, now: any) => !now.running, tilt: (r: any) => r() * 3, roll: (r: any) => r() * 3 } as Task['vary'];
    const t: Task = { id: 'e', title: '', brief: '', inputs: e.inputs, vary: Object.fromEntries(Object.entries(vary).filter(([k]) => k in e.inputs)), clock: 'running' in e.inputs, drag: /^(tilt|roll|dot\d)$/, press: 'running' in e.inputs ? ['toggle', 'stop'] : undefined, contract: [[/^(dot|rest|box|particles|hits|curve|tilt|roll)/, 'box fill stroke text']], run: RUN_EXAMPLES[i], live: e.source };
    expect([e.title, score(t, 'live', e.source).why]).toEqual([e.title, undefined]);
  });
  for (const s of ['run', 'live'] as const) expect(system(s)).toContain('declare const ui');
  expect(system('live')).not.toContain('run(inputs');
  expect(sourceIn('Here:\n```js\nfunction run() {}\n```\n')).toBe('function run() {}\n');
});

test('the runner asks, corrects, counts, and goes on where it stopped', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'trial-')), log = join(dir, 'log'), out = join(dir, 'out');
  // Wrong at first and told so; right when it goes on with its session. The run arm answers a silent mistake.
  const good = TASKS.find((t) => t.id === 'tower')!;
  writeFileSync(join(dir, 'live.txt'), good.live);
  writeFileSync(join(dir, 'claude'), `#!/usr/bin/env bun
import { appendFileSync, readFileSync } from 'node:fs';
const a = process.argv, more = a.includes('--resume'), live = a[a.indexOf('--system-prompt') + 1].includes('SIGNALS'), said = await Bun.stdin.text();
appendFileSync(${JSON.stringify(log)}, JSON.stringify({ more, live, said, tools: a[a.indexOf('--tools') + 1] }) + '\\n');
if (process.env.DOWN) { console.log(JSON.stringify({ is_error: true, result: 'overloaded' })); process.exit(1); }
const source = !live ? 'function run() { return { data: { top: 1 }, scene: [] }; }' : more ? readFileSync(${JSON.stringify(join(dir, 'live.txt'))}, 'utf8') : 'defineModel(({ floors }) => ({ outputs: { top: floors() } }));';
console.log(JSON.stringify({ result: '\`\`\`js\\n' + source + '\\n\`\`\`', session_id: 's1', total_cost_usd: 0.25, usage: { input_tokens: 10, cache_read_input_tokens: 90, output_tokens: 7 } }));
`);
  chmodSync(join(dir, 'claude'), 0o755);
  const run = async (env: Record<string, string>, ...more: string[]) => { const p = Bun.spawn(['bun', trial, '--agent', 'claude', '--tasks', 'tower', '--out', '../'.repeat(20) + out.slice(1), ...more], { env: { ...process.env, PATH: `${dir}:${process.env.PATH}`, ...env }, stdout: 'pipe', stderr: 'pipe' }); const t = await new Response(p.stdout).text(); await p.exited; return t; };
  const asked = () => { try { return readFileSync(log, 'utf8').trim().split('\n').map((l) => JSON.parse(l)); } catch { return []; } };
  expect(await run({})).toMatch(/2 runs of claude-opus-5-6.*\n?.*Nothing was run/s);
  expect(asked().length).toBe(0);
  // A service that is down is no mistake of the agent's.
  expect(await run({ DOWN: '1' }, '--go')).toMatch(/0 of 0[\s\S]*Runs that failed to run[\s\S]*overloaded/);
  const said = await run({}, '--go');
  expect(said).toMatch(/Right at the first try \| 0 of 1 \| 0 of 1/);
  expect(said).toMatch(/Right in the end \| 0 of 1 \| 1 of 1/);
  expect(said).toMatch(/nothing told it so \| 1 of 1 \| 0 of 1/);
  expect(said).toMatch(/Spent: \$0\.75, 300 tokens read \(270 from cache\), 21 written/);
  const live = asked().slice(2).filter((x) => x.live);
  expect(live.map((x) => [x.more, x.tools])).toEqual([[false, ''], [true, '']]);
  expect(live[0].said).toContain('Twisted tower');
  expect(live[1].said).toMatch(/Iron says[\s\S]*floors is read while the model is set up/);
  // Nothing of the hidden session reaches it.
  expect(asked().every((x) => !/should be|missing/.test(x.said))).toBe(true);
  const before = asked().length;
  await run({}, '--go');
  expect(asked().length).toBe(before);
  expect(readdirSync(out).sort()).toEqual(['report.md', 'tower.live.json', 'tower.run.json']);
}, 60_000);
