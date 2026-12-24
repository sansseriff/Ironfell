/**
 * The signal API's trial by agents (plans/specs/one-graph.md, `OG-2`): each task once in each style, by an
 * agent that starts fresh, has no tools and sees only the instructions, the task and what Iron would tell it.
 *
 *   bun trial.ts --agent ref                       the reference answers, free: is the trial itself sound?
 *   bun trial.ts --agent claude --tasks gauge,life  says what it would run; add --go to run it, which costs money
 *
 * Options: --model claude-opus-5-6, --effort high, --styles run,live, --rounds 3, --jobs 4, --budget 1 (dollars
 * a run at most), --rescore (score kept answers again, free), --out .agents/bench/signal-trial/<agent>. A finished run is kept: the same command goes on.
 */
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync, existsSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { ask, sourceIn, system } from './prompt';
import { feedback, score, type Score, type Style, type Task } from './subject';
import { TASKS } from './tasks';

type Round = { source: string; feedback: string[]; score: Score };
type Run = { task: string; style: Style; rounds: Round[]; cost: number; read: number; cached: number; wrote: number; seconds: number; error?: string };
const root = join(import.meta.dir, '../../../../..');

/** An agent's code runs in a process of its own, for half a minute at most, that can write no file, reach no network and start nothing. */
const BOX = ['sandbox-exec', '-p', '(version 1)(allow default)(deny network*)(deny file-write*)(allow file-write* (literal "/dev/null"))(deny process-fork)'];
async function judge(task: string, style: Style, source: string): Promise<Omit<Round, 'source'>> {
  const p = Bun.spawn([...BOX, process.execPath, import.meta.path, '--judge'], { stdin: new Blob([JSON.stringify({ task, style, source })]), stdout: 'pipe', stderr: 'pipe' });
  let late = false;
  const timer = setTimeout(() => { late = true; p.kill(9); }, 30_000);
  const [out, err] = await Promise.all([new Response(p.stdout).text(), new Response(p.stderr).text(), p.exited]);
  clearTimeout(timer);
  try { return JSON.parse(out.slice(out.lastIndexOf('\n{') + 1)); } catch {
    // The judge's own fault is no answer of the agent's: the run counts as not run.
    if (!late) throw new Error(`the judge failed: ${err.slice(0, 400)}`);
    const why = 'the model did not finish: a loop that never ends?'; return { feedback: [why], score: { ok: false, step: 0, why } };
  }
}
if (process.argv.includes('--judge')) {
  const { task: id, style, source } = JSON.parse(await Bun.stdin.text()), task = TASKS.find((t) => t.id === id)!;
  const said = feedback(task, style, source), got = score(task, style, source);
  process.stdout.write('\n' + JSON.stringify({ feedback: said, score: got }), () => process.exit(0));
  await new Promise(() => {});
}

const option = (k: string, d: string) => { const i = process.argv.indexOf('--' + k); return i < 0 ? d : process.argv[i + 1]; };
const agent = option('agent', 'ref'), model = option('model', 'claude-opus-5-6'), effort = option('effort', 'high'), rounds = +option('rounds', '3'), budget = option('budget', '1');
const wanted = option('tasks', '').split(',').filter(Boolean), styles = option('styles', 'run,live').split(',') as Style[];
for (const w of wanted) if (!TASKS.some((t) => t.id === w)) throw new Error(`no task "${w}": ${TASKS.map((t) => t.id).join(', ')}`);
const tasks = TASKS.filter((t) => !wanted.length || wanted.includes(t.id));
const out = join(root, option('out', `.agents/bench/signal-trial/${agent === 'ref' ? 'ref' : `${model}-${effort}`}`));
mkdirSync(out, { recursive: true });

type Reply = { text: string; cost: number; read: number; cached: number; wrote: number; session: string };
/** One turn of `claude -p`, in an empty folder, with no tools, settings or memory of its own. */
async function claude(style: Style, message: string, session: string | undefined, cwd: string): Promise<Reply> {
  const p = Bun.spawn(['claude', '-p', '--model', model, '--effort', effort, '--tools', '', '--strict-mcp-config', '--setting-sources', '', '--disable-slash-commands', '--output-format', 'json', '--max-budget-usd', budget,
    '--system-prompt', system(style), ...(session ? ['--resume', session] : [])], { cwd, stdin: new Blob([message]), stdout: 'pipe', stderr: 'pipe' });
  const [text, err] = await Promise.all([new Response(p.stdout).text(), new Response(p.stderr).text(), p.exited]);
  let r: any;
  try { r = JSON.parse(text); } catch { throw new Error(`claude: ${(err || text).slice(0, 300)}`); }
  if (r.is_error || typeof r.result !== 'string') throw new Error(`claude: ${r.result ?? r.subtype}`);
  const u = r.usage ?? {}, cached = u.cache_read_input_tokens ?? 0;
  return { text: r.result, cost: r.total_cost_usd ?? 0, read: (u.input_tokens ?? 0) + (u.cache_creation_input_tokens ?? 0) + cached, cached, wrote: u.output_tokens ?? 0, session: r.session_id };
}

async function attempt(task: Task, style: Style): Promise<Run> {
  const run: Run = { task: task.id, style, rounds: [], cost: 0, read: 0, cached: 0, wrote: 0, seconds: 0 }, start = Date.now(), cwd = mkdtempSync(join(tmpdir(), 'signal-trial-'));
  let message = ask(task, style), session: string | undefined;
  try {
    while (run.rounds.length < rounds) {
      let source = (task.lib ?? '') + task[style];
      if (agent !== 'ref') {
        const r = await claude(style, message, session, cwd);
        ({ session } = r);
        source = sourceIn(r.text);
        for (const k of ['cost', 'read', 'cached', 'wrote'] as const) run[k] += r[k];
      }
      const got = await judge(task.id, style, source);
      run.rounds.push({ source, ...got });
      // It hears what Iron would say, and never whether the hidden session was passed.
      if (!got.feedback.length || agent === 'ref') break;
      message = `Iron says, after running it:\n${got.feedback.slice(0, 6).map((f) => '- ' + f).join('\n')}\n\nReply with the whole source again, corrected, in one \`\`\`js block.`;
    }
  } catch (e) { run.error = e instanceof Error ? e.message : String(e); }
  run.seconds = Math.round((Date.now() - start) / 1000);
  return run;
}

function report(runs: Run[]): string {
  const sound = runs.filter((r) => !r.error && r.rounds.length), first = (r: Run) => r.rounds[0].score.ok, last = (r: Run) => r.rounds.at(-1)!;
  const silent = (r: Run) => !last(r).feedback.length && !last(r).score.ok;
  const row = (name: string, f: (rs: Run[]) => string | number) => `| ${name} | ${styles.map((s) => f(sound.filter((r) => r.style === s))).join(' | ')} |`;
  const of = (f: (r: Run) => boolean) => (rs: Run[]) => `${rs.filter(f).length} of ${rs.length}`, mean = (f: (r: Run) => number, d = 0) => (rs: Run[]) => (rs.length ? (rs.reduce((t, r) => t + f(r), 0) / rs.length).toFixed(d) : '–');
  const pair = (id: string) => styles.map((s) => sound.find((r) => r.task === id && r.style === s)), split = (a: boolean, b: boolean) => tasks.filter((t) => { const [x, y] = pair(t.id); return x && y && first(x) === a && first(y) === b; }).length;
  const wrong = sound.filter((r) => !last(r).score.ok || !first(r)).map((r) => { const s = (first(r) ? last(r) : r.rounds[0]).score; return `- **${r.task}**, ${r.style}: ${s.step ? `right for ${s.step} steps, then after ${s.after}` : `at the start (${s.after ?? ''})`}: ${s.why}. ${last(r).score.ok ? 'Mended in the end.' : silent(r) ? 'Never mended, and nothing told it so.' : 'Not mended.'}`; });
  return [`# Signal API trial: ${agent === 'ref' ? 'reference answers' : `${model}, ${effort} effort`}`, '', `| | ${styles.join(' | ')} |`, `|---|${styles.map(() => '---:|').join('')}`,
    row('Right at the first try', of(first)), row('Right in the end', of((r) => last(r).score.ok)), row('Wrong, and nothing told it so', of(silent)), row('Rounds', mean((r) => r.rounds.length, 2)),
    row('Tokens written', mean((r) => r.wrote)), row('Tokens read (cached too)', mean((r) => r.read)), row('Dollars', mean((r) => r.cost, 3)), row('Seconds', mean((r) => r.seconds)), '',
    ...(styles.length === 2 ? [`At the first try, only ${styles[0]} was right on ${split(true, false)} tasks, only ${styles[1]} on ${split(false, true)}.`, ''] : []),
    `Spent: $${runs.reduce((t, r) => t + r.cost, 0).toFixed(2)}, ${runs.reduce((t, r) => t + r.read, 0)} tokens read (${runs.reduce((t, r) => t + r.cached, 0)} from cache), ${runs.reduce((t, r) => t + r.wrote, 0)} written.`, '',
    ...(wrong.length ? ['## What was wrong', '', ...wrong, ''] : []), ...(runs.some((r) => r.error) ? ['## Runs that failed to run', '', ...runs.filter((r) => r.error).map((r) => `- ${r.task}, ${r.style}: ${r.error}`), ''] : [])].join('\n');
}

const file = (t: Task, s: Style) => join(out, `${t.id}.${s}.json`);
const kept = (t: Task, s: Style): Run | undefined => { if (agent === 'ref' || !existsSync(file(t, s))) return; const r = JSON.parse(readFileSync(file(t, s), 'utf8')) as Run; return r.error ? undefined : r; };
// Styles take turns, so that both meet the same hour of the service.
const todo = tasks.flatMap((t) => styles.map((s) => [t, s] as const)), left = todo.filter(([t, s]) => !kept(t, s));
if (agent !== 'ref' && agent !== 'claude') throw new Error('--agent is ref or claude');
if (agent === 'claude' && !process.argv.includes('--go')) {
  console.log(`${left.length} runs of ${model} at ${effort} effort, up to ${rounds} rounds each, ${todo.length - left.length} already done. At most $${(left.length * +budget * rounds).toFixed(0)} by the limit of $${budget} a round. Instructions: ${styles.map((s) => `${s} ${system(s).length}`).join(', ')} characters.\nNothing was run. Add --go to run them.`);
  process.exit(0);
}
let at = 0;
await Promise.all(Array.from({ length: +option('jobs', '4') }, async () => {
  while (at < left.length) {
    const [t, s] = left[at++], r = await attempt(t, s), l = r.rounds.at(-1);
    writeFileSync(file(t, s), JSON.stringify(r, null, 1));
    console.log(`${t.id.padEnd(11)} ${s.padEnd(4)} ${r.error ?? `${r.rounds[0].score.ok ? 'right at once' : l!.score.ok ? 'right in the end' : 'wrong'}, ${r.rounds.length} round${r.rounds.length > 1 ? 's' : ''}${r.cost ? `, $${r.cost.toFixed(3)}` : ''}`}`);
  }
}));
// Answers already paid for, scored again after a change to the tasks or the scoring.
if (process.argv.includes('--rescore')) await Promise.all(todo.map(async ([t, s]) => {
  const r = JSON.parse(readFileSync(file(t, s), 'utf8')) as Run;
  for (const x of r.rounds) x.score = (await judge(t.id, s, x.source)).score;
  writeFileSync(file(t, s), JSON.stringify(r, null, 1));
}));
const text = report(todo.map(([t, s]) => JSON.parse(readFileSync(file(t, s), 'utf8')) as Run));
writeFileSync(join(out, 'report.md'), text);
console.log('\n' + text);
