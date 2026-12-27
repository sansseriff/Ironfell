import { test } from 'node:test';
import assert from 'node:assert/strict';
import { PendingRequests } from '../src-ui/runtime/pending_requests';
import { QuerySubscriptions, type StateChange } from '../src-ui/runtime/query_subscriptions';
const tick = () => new Promise(resolve => setTimeout(resolve, 0));
const change = (nodes: string[], extra = {}): StateChange => ({ version: 1, sessionVersion: 0, resolvedVersion: 1, expressions: [], nodes, authored: true, structure: false, compositions: false, narratives: false, entities: false, reset: false, moving: false, canUndo: true, canRedo: false, ...extra });
test('replacement, failed sends, timeouts and disposal settle promises; stale sessions cannot reply', async () => {
  const requests = new PendingRequests(); requests.attach(1);
  const replaced = requests.request(() => {}); const check = assert.rejects(replaced, /session replaced/);
  requests.attach(2); await check;
  let id = 0;
  const current = requests.request((next) => { id = next; });
  requests.settle(id, 1, 'stale'); assert.equal(requests.size, 1);
  requests.settle(id, 2, 'current'); assert.equal(await current, 'current');
  await assert.rejects(requests.request(() => { throw new Error('send failed'); }), /send failed/);
  await assert.rejects(requests.request(() => {}, 1), /timed out/);
  const pending = requests.request(() => {}); const disposed = assert.rejects(pending, /disposed/);
  requests.dispose(); await disposed; assert.equal(requests.size, 0);
  await assert.rejects(requests.request(() => {}), /no session/);
});
test('scoped reads coalesce, ignore unrelated changes, keep identity, and observe resolved-only changes', async () => {
  let value = 1; const output: unknown[] = []; const counts: Record<string, number> = {};
  const queries = new QuerySubscriptions(async command => {
    const key = JSON.stringify(command); counts[key] = (counts[key] ?? 0) + 1;
    return JSON.stringify(command.op === 'compositions' ? [] : { node: '#a', value });
  });
  const inspect = { op: 'inspect', node: '#a' } as const;
  const stop = queries.subscribe(inspect, data => output.push(data));
  const other = queries.subscribe(inspect, () => {});
  const stopCompositions = queries.subscribe({ op: 'compositions' }, () => {});
  queries.start(); await tick();
  assert.equal(counts[JSON.stringify(inspect)], 1);
  queries.invalidate(change(['#b'])); await tick(); assert.equal(counts[JSON.stringify(inspect)], 1);
  queries.invalidate(change(['#a'])); queries.invalidate(change(['#a'])); await tick();
  assert.equal(counts[JSON.stringify(inspect)], 2); assert.equal(output.length, 1);
  value = 2; queries.invalidate(change(['#a'], { resolvedVersion: 2 })); await tick();
  assert.deepEqual(output, [{ node: '#a', value: 1 }, { node: '#a', value: 2 }]);
  assert.equal(counts['{"op":"compositions"}'], 1);
  stop(); other(); stopCompositions(); assert.equal(queries.stats().active, 0);
});
test('unmounted or superseded asynchronous queries cannot publish old results', async () => {
  const resolve: ((value: string) => void)[] = []; const values: unknown[] = [];
  const queries = new QuerySubscriptions(() => new Promise(done => resolve.push(done)));
  const stop = queries.subscribe({ op: 'inspect', node: '#a' }, value => values.push(value));
  queries.start(); await tick();
  queries.invalidate(change(['#a'])); resolve.shift()!('{"old":true}'); await tick();
  assert.deepEqual(values, []);
  resolve.shift()!('{"current":true}'); await tick(); assert.deepEqual(values, [{ current: true }]);
  queries.invalidate(change(['#a'])); await tick(); stop(); resolve.shift()!('{"unmounted":true}'); await tick();
  assert.equal(values.length, 1);
  queries.subscribe({ op: 'inspect', node: '#b' }, value => values.push(value)); await tick();
  queries.dispose(); resolve.shift()!('{"disposed":true}'); await tick(); assert.equal(values.length, 1);
});

test('whole-document readers watch authored changes without mirroring every node id or following Stats', async () => {
  let reads = 0; const interests: unknown[] = [];
  const queries = new QuerySubscriptions(async () => { reads++; return '<document><rect id="#a"/></document>'; }, interest => interests.push(interest));
  queries.subscribe({ op: 'view', query_json: '{"scope":null,"fidelity":"full"}' }, () => {});
  queries.start(); await tick();
  queries.invalidate(change([], { reset: true })); await tick();
  const before = reads;
  queries.invalidate(change(['#session'], { authored: false, sessionVersion: 2, resolvedVersion: 9 })); await tick();
  assert.equal(reads, before);
  assert.deepEqual(interests.at(-1), { all: true, compositions: false, expressions: [], nodes: [], live: { all: false, expressions: false, nodes: [] } });
  // A commit (a new authored version) reads at once.
  queries.invalidate(change(['#a'], { version: 2, resolvedVersion: 20 })); await tick();
  assert.equal(reads, before + 1);
  queries.dispose();
});

test('while something moves only the panel in use and agents\' waits read, and the rest catch up once', async () => {
  const reads: Record<string, number> = {}; let live: unknown;
  const queries = new QuerySubscriptions(async c => { reads[c.op] = (reads[c.op] ?? 0) + 1; return JSON.stringify({ n: reads[c.op] }); }, interest => { live = interest.live; });
  queries.subscribe({ op: 'inspect_nodes', nodes: ['#a'] }, () => {}, undefined, 'inspector');
  queries.subscribe({ op: 'layers', source: '#p', open_json: '[]' }, () => {}, undefined, 'layers');
  queries.subscribe({ op: 'settled', nodes: ['#a'] }, () => {});
  queries.start(); await tick();
  assert.deepEqual(reads, { inspect_nodes: 1, layers: 1, settled: 1 });
  assert.deepEqual(live, { all: false, expressions: false, nodes: ['#a'] });
  const moving = () => queries.invalidate(change(['#a'], { moving: true, authored: false, structure: true }));
  for (let i = 0; i < 5; i++) { moving(); await tick(); }
  assert.deepEqual(reads, { inspect_nodes: 1, layers: 1, settled: 6 });
  // Taking up a panel shows it as it is now, then it follows.
  queries.use('inspector'); await tick(); moving(); await tick();
  assert.deepEqual(reads, { inspect_nodes: 3, layers: 1, settled: 8 });
  queries.invalidate(change(['#a'], { authored: false, structure: true })); await tick();
  assert.deepEqual(reads, { inspect_nodes: 4, layers: 2, settled: 9 });
  queries.dispose();
});

test('idle workspace and narrative panels do not observe or reread every animated node', async () => {
  let reads = 0, all = false;
  const queries = new QuerySubscriptions(async () => { reads++; return '{}'; }, interest => { all = interest.all; });
  queries.subscribe({ op: 'workspace_strip' }, () => {});
  queries.subscribe({ op: 'narrative_list' }, () => {});
  queries.start();
  await tick();
  assert.equal(all, false);
  queries.invalidate(change([], { reset: true }));
  await tick();
  const baseline = reads;
  for (let i = 0; i < 10; i++) {
    queries.invalidate(change(['#animated'], { authored: false, resolvedVersion: i + 2 }));
    await tick();
  }
  assert.equal(reads, baseline);
  queries.invalidate(change([], { version: 2 }));
  await tick();
  assert.equal(reads, baseline + 1);
  queries.invalidate(change([], {version: 2, authored: false, narratives: true}));
  await tick();
  assert.equal(reads, baseline + 2);
  queries.dispose();
});

test('a new subscriber cannot consume the previous document at the same version', async () => {
  let source = 'first';
  const queries = new QuerySubscriptions(async () => JSON.stringify(source));
  const command = { op: 'inspect', node: '#1' } as const;
  queries.start();
  queries.subscribe(command, () => {});
  await tick();
  source = 'second';
  queries.invalidate(change([], { reset: true }));
  const answers: unknown[] = [];
  queries.subscribe(command, value => answers.push(value));
  assert.deepEqual(answers, []);
  await tick();
  assert.deepEqual(answers, ['second']);
  queries.dispose();
});

test('an apply acknowledgement retires cached readiness before the frame arrives', async () => {
  let seq = 1;
  const queries = new QuerySubscriptions(async () => JSON.stringify({ seq }));
  const command = { op: 'settled' as const, nodes: [] };
  queries.start();
  queries.subscribe(command, () => {});
  await tick();
  seq++;
  queries.applied();
  const seen: unknown[] = [];
  queries.subscribe(command, value => seen.push(value));
  assert.deepEqual(seen, []);
  await tick();
  assert.deepEqual(seen, [{ seq: 2 }]);
  queries.dispose();
});

test('a visible mark follows only its recorded reads and shares one watch', async () => {
  const expression = 'fmt(#a.size.w)';
  const observed: string[][] = [];
  let reads = 0;
  const queries = new QuerySubscriptions(async () => JSON.stringify({ text: String(++reads) }),
    interest => observed.push(interest.expressions));
  queries.start();
  const mark = { op: 'narrative_value', expression } as const;
  const first = queries.subscribe(mark, () => {});
  const second = queries.subscribe(mark, () => {});
  await tick();
  assert.deepEqual(observed, [[expression]]);
  queries.invalidate(change(['#a'], { structure: true, version: 2 }));
  await tick();
  assert.equal(reads, 1);
  queries.invalidate(change([], { authored: false, expressions: [expression] }));
  await tick();
  assert.equal(reads, 2);
  first(); await tick();
  assert.deepEqual(observed, [[expression]]);
  second(); await tick();
  assert.deepEqual(observed, [[expression], []]);
  queries.dispose();
});

test('dock and entity lists only refresh for their own metadata, even when empty', async () => {
  const calls: string[] = [], interests: unknown[] = [];
  const queries = new QuerySubscriptions(async c => {
    calls.push(c.op);
    return c.op === 'compositions' ? '[{"id":"#7"}]' : '{}';
  }, interest => interests.push(interest));
  for (const op of ['entities', 'compositions', 'narrative_list'] as const) queries.subscribe({op}, () => {});
  queries.start(); await tick();
  assert.deepEqual(interests.at(-1), {all:false, compositions:true, nodes:[], expressions:[], live:{all:false, expressions:false, nodes:[]}});
  calls.length = 0;
  queries.invalidate(change(['#7'], {version:2, structure:true})); await tick();
  assert.deepEqual(calls, []);
  queries.invalidate(change([], {version:2, entities:true})); await tick();
  assert.deepEqual(calls.splice(0), ['entities']);
  queries.invalidate(change([], {version:3, compositions:true})); await tick();
  assert.deepEqual(calls.splice(0), ['compositions']);
  queries.invalidate(change([], {version:4, narratives:true})); await tick();
  assert.deepEqual(calls, ['narrative_list']);
  queries.dispose();
});
