import { packAnswer } from '../src-ui/runtime/columns';
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ModelLoader, type QueryRequest } from '../src-ui/runtime/model_loader';

/** A document replaced (`queries` with `reset`): what the old one asked is
 *  dropped, even an answer that comes back after the reset. */

const url = (node: string, seq: number): QueryRequest => ({ node, seq, model: 'https://model.test/', input: { k: seq } });
const code = (node: string, seq: number): QueryRequest => ({ node, seq, model: 'code:js', source: 'return 1', input: {} });
const tick = () => new Promise((r) => setTimeout(r, 0));

test('a reset drops a URL model answer in flight, even one that ignores the abort', async () => {
  const replies: (() => void)[] = [];
  const original = globalThis.fetch;
  // Answers only when told to, and ignores its abort signal, as a response
  // already read would.
  globalThis.fetch = (async (_url: string, init: { body: string }) => {
    await new Promise<void>((r) => replies.push(r));
    return new Response(init.body, { status: 200 });
  }) as typeof fetch;
  try {
    const answers: [string, number][] = [];
    const loader = new ModelLoader((node, seq) => answers.push([node, seq]));
    loader.request([url('#2', 1)]);
    loader.request([url('#2', 2)], true);
    for (const reply of replies) reply();
    await tick();
    assert.deepEqual(answers, [['#2', 2]], 'only the new document\'s answer');
    loader.dispose();
  } finally {
    globalThis.fetch = original;
  }
});

test('a reset replaces the code worker, busy or idle', async () => {
  const workers: { posted: { batch: number; jobs: { node: string }[] }[]; terminated: boolean; onmessage: ((e: { data: unknown }) => void) | null }[] = [];
  const original = (globalThis as { Worker?: unknown }).Worker;
  (globalThis as { Worker?: unknown }).Worker = class {
    posted: { batch: number; jobs: { node: string }[] }[] = [];
    terminated = false;
    onmessage: ((e: { data: unknown }) => void) | null = null;
    onerror = null;
    constructor() { workers.push(this); }
    postMessage(m: { batch: number; jobs: { node: string }[] }) { this.posted.push(m); }
    terminate() { this.terminated = true; }
  };
  try {
    const answers: [string, number, unknown][] = [];
    const loader = new ModelLoader((node, seq, _ok, payload) => answers.push([node, seq, payload]));
    loader.request([code('#2', 1)]);
    const [old] = workers;
    const oldBatch = old.posted[0].batch;
    loader.request([code('#2', 2)], true);
    assert.equal(old.terminated, true, 'the busy worker is stopped');
    assert.equal(workers.length, 2, 'the new document\'s job goes to a new worker');
    // The old worker's answer, already on its way, is dropped.
    old.onmessage?.({ data: { batch: oldBatch, result: { node: '#2', ok: true, payload: 'old' } } });
    const fresh = workers[1];
    fresh.onmessage?.({ data: { batch: fresh.posted[0].batch, result: { node: '#2', ok: true, payload: 'new' } } });
    assert.deepEqual(answers, [['#2', 2, 'new']]);
    // Idle, it is replaced too: it holds the old document's state and programs.
    loader.request([], true);
    assert.equal(fresh.terminated, true);
    loader.request([code('#2', 3)]);
    assert.equal(workers.length, 3, 'the next document\'s job starts a clean worker');
    loader.dispose();
  } finally {
    (globalThis as { Worker?: unknown }).Worker = original;
  }
});

test('worker startup failure completes each queued model once without a restart loop', () => {
  const original = globalThis.Worker;
  const workers: any[] = [];
  globalThis.Worker = class {
    constructor() { workers.push(this); }
    terminate() {}
    postMessage() {}
  } as any;
  const answers: unknown[] = [];
  const loader = new ModelLoader((node, seq, ok) => answers.push([node, seq, ok]));
  try {
    loader.request([code('#1', 1), code('#2', 2)]);
    const failed = workers[0].onerror;
    failed({ preventDefault() {}, message: 'startup failed' });
    failed({ preventDefault() {}, message: 'stale' });
    assert.equal(workers.length, 1);
    assert.deepEqual(answers, [['#1', 1, false], ['#2', 2, false]]);
    loader.request([code('#1', 3)]);
    assert.equal(workers.length, 2);
  } finally { loader.dispose(); globalThis.Worker = original; }
});

class ModelWorker {
  static made: ModelWorker[] = [];
  static failHandshake = false;
  onmessage?: (e: { data: unknown }) => void;
  onmessageerror?: () => void;
  terminated = 0;
  sent: number[] = [];
  posted: unknown[] = [];
  constructor() { ModelWorker.made.push(this); }
  postMessage(m: { shared?: SharedArrayBuffer; batch: number; jobs: { node: string }[] }) {
    if (m.shared) {
      if (ModelWorker.failHandshake) throw Error('handshake refused');
      return;
    }
    if (m.jobs.some(job => job.node === '#bad')) throw Error('send refused');
    this.sent.push(m.batch);
    this.posted.push(m.jobs);
  }
  finish(node: string, batch = this.sent[0]) {
    this.onmessage?.({ data: { batch, result: { node, ok: true, payload: 1 } } });
  }
  terminate() { this.terminated++; }
}

async function withRunner(run: (loader: ModelLoader, workers: ModelWorker[], answers: string[]) => Promise<void>) {
  const original = globalThis.Worker;
  globalThis.Worker = ModelWorker as unknown as typeof Worker;
  ModelWorker.made = [];
  const answers: string[] = [];
  const loader = new ModelLoader((node, seq, ok) => answers.push(node + '/' + seq + '/' + ok));
  try { await run(loader, ModelWorker.made, answers); }
  finally { loader.dispose(); globalThis.Worker = original; }
}

test('a refused shared buffer is never collected or reused, even before the failure callback', async () => {
  const keys = ['WorkerGlobalScope', 'crossOriginIsolated'];
  const old = keys.map(k => Object.getOwnPropertyDescriptor(globalThis, k));
  try {
    for (const key of keys) Object.defineProperty(globalThis, key, { configurable: true, value: true });
    await withRunner(async (loader, workers, answers) => {
      ModelWorker.failHandshake = true;
      loader.request([code('#1', 1)]);
      assert.equal(workers[0].terminated, 1);
      assert.deepEqual(loader.collect(performance.now() + 10), []);
      assert.deepEqual(answers, []);
      ModelWorker.failHandshake = false;
      loader.request([code('#2', 2)]);
      await tick();
      workers[1].finish('#2');
      assert.deepEqual(answers, ['#1/1/false', '#2/2/true']);
    });
  } finally {
    ModelWorker.failHandshake = false;
    keys.forEach((key, i) => old[i] ? Object.defineProperty(globalThis, key, old[i]!) : Reflect.deleteProperty(globalThis, key));
  }
});

test('a failed batch send leaves the running job and its worker intact', () => withRunner(async (loader, workers, answers) => {
  loader.request([code('#1', 1)]);
  const w = workers[0];
  w.onmessage?.({ data: { batch: w.sent[0], started: '#1' } });
  loader.request([code('#bad', 2)]);
  await tick();
  assert.deepEqual(answers, ['#bad/2/false']);
  assert.equal(w.terminated, 0);
  w.finish('#1');
  assert.deepEqual(answers, ['#bad/2/false', '#1/1/true']);
}));

test('silent startup expires once and the next request starts fresh', () => withRunner(async (loader, workers, answers) => {
  const real = globalThis.setTimeout;
  let expire: (() => void) | undefined;
  try {
    globalThis.setTimeout = ((fn: () => void) => { expire = fn; return 1; }) as unknown as typeof setTimeout;
    loader.request([code('#1', 1)]);
  } finally { globalThis.setTimeout = real; }
  assert.ok(expire);
  expire();
  loader.request([code('#2', 2)]);
  expire();
  workers[1].finish('#2');
  assert.deepEqual(answers, ['#1/1/false', '#2/2/true']);
}));

test('message decoding failure retires only the failed worker and stale events cannot answer twice', () => withRunner(async (loader, workers, answers) => {
  loader.request([code('#1', 1), code('#2', 2)]);
  const w = workers[0];
  const decode = w.onmessageerror;
  assert.ok(decode);
  decode();
  decode();
  assert.equal(w.terminated, 1);
  loader.request([code('#3', 3)]);
  workers[1].finish('#3');
  assert.deepEqual(answers, ['#1/1/false', '#2/2/false', '#3/3/true']);
}));

test('reset and disposal suppress deferred send failures and prevent worker resurrection', () => withRunner(async (loader, workers, answers) => {
  loader.request([code('#bad', 1)]);
  loader.request([code('#bad', 2)], true);
  loader.dispose();
  loader.request([code('#3', 3)]);
  await tick();
  assert.deepEqual(answers, []);
  assert.deepEqual(workers.map(w => w.terminated), [1, 1]);
}));

test('an error from a superseded job cannot fail the next run of the same node', () => withRunner(async (loader, workers, answers) => {
  loader.request([code('#1', 1)]);
  const first = workers[0];
  first.onmessage?.({ data: { batch: first.sent[0], started: '#1' } });
  loader.request([code('#1', 2)]);
  (first as any).onerror({ preventDefault() {}, message: 'failed' });
  workers[1].finish('#1');
  assert.deepEqual(answers, ['#1/2/true']);
}));

test('a release in the same batch as the last move, or passed by later requests, still answers', () => withRunner(async (loader, workers, answers) => {
  const act = (seq: number, preview: boolean): QueryRequest => ({ ...code('#2', seq), action: { name: 'drag', args: null, preview } });
  loader.request([act(1, true), act(2, false)]);
  loader.request([code('#2', 3)]);
  const [both, later] = workers[0].sent;
  for (const batch of [both, both, later]) workers[0].finish('#2', batch);
  assert.deepEqual(answers, ['#2/2/true', '#2/3/true'], 'the move is passed, the release is not');
}));

test('restarting midway preserves linked inputs and batch boundaries', () => withRunner(async (loader, workers) => {
  const linked = { ...code('#3', 3), links: [{ node: '#1', field: 'x', path: ['n'] }, { node: '#1', field: 'y', path: ['samples'] }] };
  loader.request([code('#1', 1), code('#2', 2), linked]);
  loader.request([code('#4', 4)]);
  const w = workers[0], batch = w.sent[0];
  w.onmessage?.({ data: { batch, result: { node: '#1', ok: true, payload: packAnswer({ data: { n: 42, samples: new Uint32Array([1,2]) }, scene: [] }).payload } } });
  w.onmessage?.({ data: { batch, started: '#2' } });
  (w as any).onerror({ preventDefault() {}, message: 'failed' });
  assert.equal(workers[1].posted.length, 2);
  assert.deepEqual((workers[1].posted[0] as QueryRequest[])[0].input, { x: 42, y: [1,2] });
  assert.deepEqual(linked.input, {});
}));
