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
